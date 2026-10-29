//! Engine integration tests on temp projects written by the testkit builders
//! (spec/13 §1, spec/12 M3).

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use qboot_core::engine::{ChangeOrigin, Command, Engine, Event, Outcome};
use qboot_core::formats::doc::{DocFile, DocKind};
use qboot_core::formats::round::RoundFile;
use qboot_core::project::FileBadge;
use qboot_core::{Layer, LayerState};
use qboot_testkit::builder::ProjectBuilder;
use qboot_testkit::demo;

const ARCH: &str = "<!-- qboot:doc layer=architecture version=1 -->\n# Architecture\n\n## Containers\n- One web service handles submissions [R-ARC-001, R-VIS-002].\n- Unrelated line [R-ARC-002].\n";

/// Vision and architecture approved, contracts not started.
fn two_approved(root: &Path) {
    ProjectBuilder::new(root, "p")
        .file("docs/vision.md", "<!-- qboot:doc layer=vision version=1 -->\n# Vision\n\n## Purpose\nAuthors submit [R-VIS-002].\n")
        .file("docs/architecture.md", ARCH)
        .requirement("R-VIS-002", Layer::Vision, "Authors submit documents.", &["Q-VIS-001"])
        .requirement("R-ARC-001", Layer::Architecture, "One web service.", &["Q-ARC-001"])
        .requirement("R-ARC-002", Layer::Architecture, "Postgres.", &["Q-ARC-002"])
        .approved(Layer::Vision, 3, "2026-10-24T10:12:00Z")
        .approved(Layer::Architecture, 2, "2026-10-25T10:12:00Z")
        .build()
        .expect("build");
}

fn state(engine: &Engine, layer: Layer) -> LayerState {
    engine
        .snapshot()
        .layer(layer)
        .map(|l| l.state)
        .expect("layer")
}

fn wait_for(engine: &Engine, layer: Layer, want: LayerState, limit: Duration) -> Duration {
    let start = Instant::now();
    while state(engine, layer) != want {
        assert!(
            start.elapsed() < limit,
            "{layer} did not become {want:?} within {limit:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    start.elapsed()
}

#[tokio::test(flavor = "multi_thread")]
async fn external_edit_moves_layers_within_one_second() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("p");
    two_approved(&root);
    let engine = Engine::open(&root, false).expect("open");
    assert!(!engine.read_only());
    assert_eq!(state(&engine, Layer::Vision), LayerState::Approved);
    let mut events = engine.subscribe();
    engine.watch().expect("watch");
    tokio::time::sleep(Duration::from_millis(300)).await;

    let vision = root.join("docs/vision.md");
    let mut text = fs::read_to_string(&vision).expect("read");
    text.push_str("One more sentence [R-VIS-002].\n");
    fs::write(&vision, text).expect("edit");

    let took = wait_for(
        &engine,
        Layer::Vision,
        LayerState::Review,
        Duration::from_secs(1),
    );
    wait_for(
        &engine,
        Layer::Architecture,
        LayerState::Stale,
        Duration::from_secs(1),
    );
    eprintln!("G11 applied {took:?} after the edit");

    let snap = engine.snapshot();
    let vis = snap.layer(Layer::Vision).expect("vis");
    assert_eq!(vis.changed, vec!["docs/vision.md"]);
    // The impact list names the architecture line citing R-VIS-002, not the other.
    let arc = snap.layer(Layer::Architecture).expect("arc");
    let impact: Vec<(&str, u32, Vec<String>)> = arc
        .impact
        .iter()
        .map(|i| (i.path.as_str(), i.line, i.ids.clone()))
        .collect();
    assert_eq!(
        impact,
        vec![("docs/architecture.md", 5, vec!["R-VIS-002".to_string()])]
    );
    let badge = |p: &str| snap.files.iter().find(|f| f.path == p).map(|f| f.badge);
    assert_eq!(badge("docs/vision.md"), Some(FileBadge::Review));
    assert_eq!(badge("docs/architecture.md"), Some(FileBadge::Stale));
    // Written to state.toml, tagged as qboot's own write.
    let on_disk = fs::read_to_string(root.join(".qboot/state.toml")).expect("state");
    assert!(on_disk.contains("state = \"stale\""), "{on_disk}");

    let mut saw = Vec::new();
    while let Ok(e) = events.try_recv() {
        saw.push(e);
    }
    assert!(saw.contains(&Event::FileChanged {
        path: "docs/vision.md".into(),
        origin: ChangeOrigin::External
    }));
    assert!(saw.contains(&Event::StateChanged {
        layer: Layer::Architecture,
        from: LayerState::Approved,
        to: LayerState::Stale
    }));
    // Activity records the outside edit.
    assert!(
        snap.activity
            .iter()
            .any(|a| a.text == "docs/vision.md edited outside qboot")
    );

    // Recheck acknowledges the upstream change.
    engine
        .run(Command::Recheck {
            layer: Layer::Architecture,
        })
        .await
        .expect("recheck");
    assert_eq!(state(&engine, Layer::Architecture), LayerState::Review);
    assert!(
        engine
            .run(Command::Recheck {
                layer: Layer::Architecture
            })
            .await
            .is_err(),
        "review cannot be rechecked"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn qboot_writes_are_tagged_and_check_writes_a_report() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("p");
    two_approved(&root);
    let engine = Engine::open(&root, false).expect("open");
    let mut events = engine.subscribe();
    engine.watch().expect("watch");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let Outcome::Checked {
        reports,
        report_path,
    } = engine.run(Command::Check).await.expect("check")
    else {
        panic!("expected a check outcome");
    };
    assert!(reports.iter().all(|r| r.passed), "{reports:?}");
    let path = report_path.expect("report written");
    assert!(
        path.starts_with("docs/reports/") && path.ends_with("-check.md"),
        "{path}"
    );
    let text = fs::read_to_string(root.join(&path)).expect("report");
    assert!(text.contains("Result: passed"));
    // The watcher sees the report as qboot's write; nothing moves.
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut origin = None;
    while Instant::now() < deadline && origin.is_none() {
        match events.try_recv() {
            Ok(Event::FileChanged { path: p, origin: o }) if p == path => origin = Some(o),
            Ok(_) => {}
            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    }
    assert_eq!(origin, Some(ChangeOrigin::Qboot));
    assert_eq!(state(&engine, Layer::Vision), LayerState::Approved);
    let activity = engine.snapshot().activity;
    assert!(
        activity.iter().any(|a| a.text.contains("Check gates")),
        "{activity:?}"
    );
}

#[test]
fn a_second_open_is_read_only_until_the_first_closes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("p");
    two_approved(&root);
    let first = Engine::open(&root, false).expect("first");
    let second = Engine::open(&root, false).expect("second");
    assert!(!first.read_only());
    assert!(second.read_only());
    let rt = tokio::runtime::Runtime::new().expect("rt");
    let err = rt
        .block_on(second.run(Command::Recheck {
            layer: Layer::Vision,
        }))
        .expect_err("read-only");
    assert_eq!(err.code(), "store.read_only");
    drop(first);
    drop(second);
    assert!(!Engine::open(&root, false).expect("third").read_only());
}

#[test]
fn parse_errors_are_reported_with_file_and_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("p");
    two_approved(&root);
    fs::create_dir_all(root.join("docs/interview/vision")).expect("mkdir");
    fs::write(
        root.join("docs/interview/vision/round-01.md"),
        "# Vision · Round 01\n\n<!-- qboot:round layer=vision number=1 -->\n\n<!-- qboot:answr id=Q-VIS-001 -->\n",
    )
    .expect("write");
    fs::write(root.join("docs/requirements.toml"), "[[requirement]]\nid = \"R-VIS-002\"\nlayer = \"vision\"\ntext = \"t\"\nstatus = \"done\"\n").expect("write");
    let engine = Engine::open(&root, true).expect("open");
    let snap = engine.snapshot();
    let found: Vec<(String, u32, String)> = snap
        .problems
        .iter()
        .map(|p| (p.path.clone(), p.line, p.code.clone()))
        .collect();
    assert!(
        found.contains(&(
            "docs/interview/vision/round-01.md".into(),
            5,
            "store.parse.unknown_marker".into()
        )),
        "{found:?}"
    );
    assert!(
        found.contains(&(
            "docs/requirements.toml".into(),
            5,
            "store.parse.value".into()
        )),
        "{found:?}"
    );
    let view = engine
        .view("docs/interview/vision/round-01.md")
        .expect("view");
    assert_eq!(view.problem.map(|p| p.line), Some(5));
    assert!(view.blocks.is_none());
    assert!(engine.view("../outside.md").is_err());
    assert!(engine.view("/etc/passwd").is_err());
}

/// Parse → write → parse is identity for every human-edited file of the demo,
/// and writing reproduces the bytes exactly.
#[test]
fn demo_files_round_trip_byte_for_byte() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = demo::write_demo(&dir.path().join("demo")).expect("demo");
    let round =
        fs::read_to_string(root.join("docs/interview/architecture/round-03.md")).expect("round");
    let r = RoundFile::parse("round-03.md", &round).expect("parse");
    assert_eq!(r.write(), round);
    assert_eq!(RoundFile::parse("x", &r.write()).expect("again"), r);
    let vision = fs::read_to_string(root.join("docs/vision.md")).expect("vision");
    let d = DocFile::parse("vision.md", &vision, DocKind::Layer).expect("doc");
    assert_eq!(d.write(), vision);
}
