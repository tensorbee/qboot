//! Development aid: draw diagram IR files as text (spec/12 M6 demo).
//! `cargo run -p qboot-diagram --example render -- [--ascii] [--width N] <file.json>…`
//! A file holds a diagram, an envelope (`{"qboot_diagram":1,…}`) or a
//! `diagram_set` (`{"diagrams":[…]}`). Legend texts come from a `tags.json`
//! (`{"R-VIS-001": "…"}`) next to the first file, when there is one.
#![allow(clippy::print_stdout)]

use qboot_diagram::{Charset, Diagram, Envelope, LayoutOpts, layout, render_text};

fn diagrams(text: &str) -> Result<Vec<Diagram>, serde_json::Error> {
    if let Ok(e) = serde_json::from_str::<Envelope>(text) {
        return Ok(vec![e.diagram]);
    }
    #[derive(serde::Deserialize)]
    struct Set {
        diagrams: Vec<Diagram>,
    }
    if let Ok(s) = serde_json::from_str::<Set>(text) {
        return Ok(s.diagrams);
    }
    serde_json::from_str::<Diagram>(text).map(|d| vec![d])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut charset = Charset::Unicode;
    let mut opts = LayoutOpts::default();
    let mut args = std::env::args().skip(1);
    let mut files = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--ascii" => charset = Charset::Ascii,
            "--width" => opts.width = args.next().ok_or("--width needs a number")?.parse()?,
            _ => files.push(a),
        }
    }
    if let Some(dir) = files.first().and_then(|f| std::path::Path::new(f).parent())
        && let Ok(text) = std::fs::read_to_string(dir.join("tags.json"))
    {
        opts.tag_text = serde_json::from_str(&text)?;
    }
    for f in files.iter().filter(|f| !f.ends_with("tags.json")) {
        for d in diagrams(&std::fs::read_to_string(f)?)? {
            let problems = qboot_diagram::validate::check(&d);
            for p in &problems {
                println!("! {f} {}: {}", p.path, p.message);
            }
            let l = layout(&d, &opts)?;
            let t = render_text(&l, charset);
            println!(
                "── {f} · {} · {:?} · {}×{} ──",
                d.name, l.form, t.width, t.lines
            );
            print!("{}", t.text);
            println!();
        }
    }
    Ok(())
}
