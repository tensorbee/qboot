//! Developer scale fixture and CPU-side snapshot/serialization benchmark.
//! This is not a measurement of native IPC transport or WebView memory.
#![allow(clippy::print_stdout)]
use qboot_core::{Layer, LayerState, ProjectView, engine::Engine, project::Project};
use qboot_testkit::builder::ProjectBuilder;
use std::{path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("fresh fixture path required")?,
    );
    if root.exists() {
        return Err("refusing to overwrite an existing folder".into());
    }
    let mut builder = ProjectBuilder::new(&root, "qboot-scale");
    for layer in Layer::ALL {
        for n in 1..=250 {
            builder = builder.requirement(
                &format!("R-{}-{n:03}", layer.code()),
                layer,
                &format!("Scale fixture requirement {n} for {layer}."),
                &[],
            );
        }
        if layer != Layer::Backlog {
            builder = builder.approved(layer, 1, "2026-11-05T00:00:00Z");
        }
    }
    builder = builder.layer(Layer::Backlog, LayerState::Drafting, 1);
    let mut backlog = String::from("[[epic]]\nid='E-001'\ntitle='Scale fixture'\n");
    for n in 1..=200 {
        let id = format!("STORY-{n:03}");
        backlog.push_str(&format!(
            "\n[[story]]\nid='{id}'\nepic='E-001'\ntitle='Scale story {n}'\npriority=3\nrank={}\n",
            n - 1
        ));
        let text = format!(
            "<!-- qboot:story id={id} epic=E-001 -->\n# {id} Scale story {n}\n\n## Acceptance criteria\n- AC1 The scale fixture remains readable. [R-BLG-{n:03}]\n\n## Screens\n\n## Test list\n\n## Out of scope\n\n## Open questions\n\n## Tasks\n"
        );
        builder = builder.file(&format!("backlog/stories/{id}.md"), &text);
    }
    builder.file("backlog/backlog.toml", &backlog).build()?;
    let project = Project::load(&root)?;
    let engine = Engine::open(&root, true)?;
    let mut cached = Vec::new();
    let mut updated = Vec::new();
    let mut bytes = 0;
    engine.snapshot();
    for version in 1..=110 {
        let t = Instant::now();
        let view = ProjectView::from(engine.snapshot());
        let json = serde_json::to_vec(&view)?;
        let cache_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let view = ProjectView::from(project.snapshot(version, &[]));
        bytes = serde_json::to_vec(&view)?.len();
        let update_ms = t.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(json);
        if version > 10 {
            cached.push(cache_ms);
            updated.push(update_ms);
        }
    }
    cached.sort_by(f64::total_cmp);
    updated.sort_by(f64::total_cmp);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "fixture":root,"requirements":project.requirements.items.len(),"stories":project.backlog.stories.len(),"samples":cached.len(),"snapshotBytes":bytes,
            "cachedSnapshotAndSerializationP95Ms":cached[95],"uncachedSnapshotAndSerializationP95Ms":updated[95],
            "limitation":"CPU-side measurement only; native IPC transport and WebView memory require separate measurement."
        }))?
    );
    Ok(())
}
