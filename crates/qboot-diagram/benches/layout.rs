//! Layout time at the maximum IR size (spec/07 §4: < 20 ms per diagram).
//! `cargo bench -p qboot-diagram`

use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use qboot_diagram::{Charset, Diagram, LayoutOpts, layout, render_text};

fn load(name: &str) -> Diagram {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn bench(c: &mut Criterion) {
    let opts = LayoutOpts::default();
    for name in [
        "graph-max",
        "state-max",
        "er-max",
        "sequence-max",
        "wireframe-max",
    ] {
        let d = load(name);
        c.bench_function(&format!("layout {name}"), |b| {
            b.iter(|| layout(std::hint::black_box(&d), &opts));
        });
        let l = layout(&d, &opts).unwrap_or_else(|e| panic!("{e}"));
        c.bench_function(&format!("text {name}"), |b| {
            b.iter(|| render_text(std::hint::black_box(&l), Charset::Unicode));
        });
    }
}

criterion_group!(benches, bench);
criterion_main!(benches);
