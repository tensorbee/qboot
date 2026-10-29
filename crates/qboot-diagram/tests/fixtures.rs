//! Text and scene snapshots for every fixture (spec/12 M6): small, max-size and
//! overflow cases per kind.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use qboot_diagram::{Charset, Diagram, LayoutOpts, layout, render_scene, render_text};

pub fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

/// Every fixture file name without `.json`, sorted.
pub fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixture_dir())
        .expect("fixtures")
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (name.ends_with(".json") && name != "tags.json")
                .then(|| name.trim_end_matches(".json").to_string())
        })
        .collect();
    names.sort();
    names
}

pub fn load(name: &str) -> Diagram {
    let text = std::fs::read_to_string(fixture_dir().join(format!("{name}.json"))).expect("read");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Legend text: the fixtures' small store.
pub fn opts() -> LayoutOpts {
    let text = std::fs::read_to_string(fixture_dir().join("tags.json")).expect("tags");
    let tag_text: BTreeMap<String, String> = serde_json::from_str(&text).expect("tags json");
    LayoutOpts {
        tag_text,
        ..LayoutOpts::default()
    }
}

#[test]
fn every_kind_has_small_max_and_overflow_fixtures() {
    let names = fixture_names();
    for kind in ["graph", "sequence", "state", "er", "wireframe"] {
        for case in ["small", "max", "overflow"] {
            let name = format!("{kind}-{case}");
            assert!(names.contains(&name), "missing fixture {name}");
            assert_eq!(load(&name).kind.as_str(), kind);
        }
    }
}

#[test]
fn fixtures_are_valid() {
    for name in fixture_names() {
        let problems = qboot_diagram::validate::check(&load(&name));
        assert!(problems.is_empty(), "{name}: {problems:?}");
    }
}

#[test]
fn text_snapshots() {
    let opts = opts();
    for name in fixture_names() {
        let l = layout(&load(&name), &opts).expect("layout");
        let t = render_text(&l, Charset::Unicode);
        // G7: the text fits the file width (the list form always does).
        assert!(t.width <= opts.width, "{name} is {} wide", t.width);
        insta::assert_snapshot!(format!("text-{name}"), t.text);
    }
}

#[test]
fn ascii_snapshots_of_the_small_fixtures() {
    let opts = opts();
    for name in fixture_names().iter().filter(|n| n.ends_with("-small")) {
        let l = layout(&load(name), &opts).expect("layout");
        let t = render_text(&l, Charset::Ascii);
        assert!(t.text.is_ascii(), "{name}: not ASCII:\n{}", t.text);
        insta::assert_snapshot!(format!("ascii-{name}"), t.text);
    }
}

#[test]
fn scene_snapshots() {
    let opts = opts();
    for name in fixture_names() {
        let l = layout(&load(&name), &opts).expect("layout");
        insta::assert_json_snapshot!(format!("scene-{name}"), render_scene(&l));
    }
}

#[test]
fn overflow_fixtures_fall_back() {
    let opts = opts();
    for name in fixture_names().iter().filter(|n| n.ends_with("-overflow")) {
        let d = load(name);
        let l = layout(&d, &opts).expect("layout");
        if d.kind == qboot_diagram::Kind::Wireframe {
            // Wireframes fall back inside their own layout: gutter → numbered list.
            assert!(l.note.is_some(), "{name} kept its gutter");
            continue;
        }
        let full = qboot_diagram::layout::layout_as(&d, true, &opts).expect("full");
        assert!(
            render_text(&full, Charset::Unicode).width > opts.width,
            "{name} must not fit in its full form"
        );
        assert_ne!(l, full, "{name} used no fallback");
    }
}
