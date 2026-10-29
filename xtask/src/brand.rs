//! `cargo xtask brand` (spec/09 §4.1): turn the user-supplied TensorBee logo into
//! the app's assets. Outputs are committed.
//!
//! 1. Themable SVGs for the front end: live `<text>` converted to outlines (so
//!    rendering never depends on installed fonts), cropped to the drawn content
//!    (the wordmark overflows the supplied viewBox), and every colour replaced by
//!    `currentColor` so the logo takes the theme's `text` colour.
//! 2. The app icon set, generated from the mark on a neutral tile by `tauri icon`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use resvg::{tiny_skia, usvg};

const SVG_OUT: &str = "app/src/brand";
const ICON_OUT: &str = "crates/qboot-app/icons";
const ICON_SOURCE: &str = "target/brand/icon-1024.png";

/// Icon tile: neutral `surface` with the mark in `text` (dark theme tokens).
const TILE: (u8, u8, u8) = (0x17, 0x17, 0x1A);
const MARK: (u8, u8, u8) = (0xF5, 0xF3, 0xF0);

pub fn run(root: &Path) -> Result<()> {
    let brand = root.join("assets/brand");
    let logo = brand.join("tensorbee-logo.svg");
    let mark = brand.join("tensorbee-mark.svg");
    if !logo.is_file() || !mark.is_file() {
        eprintln!(
            "Missing logo files in {}.\n\
             Add tensorbee-logo.svg (full logo) and tensorbee-mark.svg (symbol only),\n\
             then run `cargo xtask brand` again. qboot never draws an invented logo.",
            brand.display()
        );
        return Ok(());
    }

    let out = root.join(SVG_OUT);
    fs::create_dir_all(&out)?;
    let logo_tree = load(&logo)?;
    let mark_tree = load(&mark)?;
    fs::write(out.join("logo.svg"), themable_svg(&logo_tree))?;
    fs::write(out.join("mark.svg"), themable_svg(&mark_tree))?;

    let source = root.join(ICON_SOURCE);
    if let Some(dir) = source.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&source, icon_png(&mark_tree, 1024)?)?;
    let status = Command::new("pnpm")
        .args(["tauri", "icon"])
        .arg(&source)
        .arg("--output")
        .arg(root.join(ICON_OUT))
        .current_dir(root)
        .status()
        .context("running `pnpm tauri icon` (run `pnpm install` first)")?;
    if !status.success() {
        bail!("`pnpm tauri icon` failed ({status})");
    }
    prune_icons(&root.join(ICON_OUT))?;
    eprintln!("brand: wrote {SVG_OUT}/{{logo,mark}}.svg and {ICON_OUT}/");
    Ok(())
}

fn load(path: &Path) -> Result<usvg::Tree> {
    let data = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let mut options = usvg::Options::default();
    // The wordmark is live <text>; fonts are needed once, to outline it.
    options.fontdb_mut().load_system_fonts();
    usvg::Tree::from_data(&data, &options).with_context(|| format!("parsing {}", path.display()))
}

/// Outlined, cropped, `currentColor` SVG.
fn themable_svg(tree: &usvg::Tree) -> String {
    let svg = tree.to_string(&usvg::WriteOptions {
        preserve_text: false,
        ..usvg::WriteOptions::default()
    });
    // usvg writes no viewBox; bounds are in the written (canvas) coordinates.
    let b = tree.root().abs_stroke_bounding_box();
    let view_box = format!(
        "<svg viewBox=\"{} {} {} {}\"",
        fmt(b.x()),
        fmt(b.y()),
        fmt(b.width()),
        fmt(b.height())
    );
    let svg = svg.replacen("<svg", &view_box, 1);
    let svg = replace_attr(&svg, "width", &format!("width=\"{}\"", fmt(b.width())));
    let svg = replace_attr(&svg, "height", &format!("height=\"{}\"", fmt(b.height())));
    recolour(&svg)
}

fn fmt(v: f32) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Replace the first `name="…"` attribute (on the root element).
fn replace_attr(svg: &str, name: &str, replacement: &str) -> String {
    let needle = format!(" {name}=\"");
    let Some(start) = svg.find(&needle) else {
        return svg.to_string();
    };
    let value_start = start + needle.len();
    let Some(len) = svg[value_start..].find('"') else {
        return svg.to_string();
    };
    format!(
        "{} {}{}",
        &svg[..start],
        replacement,
        &svg[value_start + len + 1..]
    )
}

/// Colour values of every `fill="#…"` / `stroke="#…"`.
fn colours(svg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(i) = rest.find("=\"#") {
        let after = &rest[i + 2..];
        let end = after.find('"').unwrap_or(after.len());
        let attr_start = rest[..i].rfind(' ').map_or(0, |s| s + 1);
        if matches!(&rest[attr_start..i], "fill" | "stroke")
            && !out.contains(&after[..end].to_string())
        {
            out.push(after[..end].to_string());
        }
        rest = &after[end..];
    }
    out
}

fn luminance(hex: &str) -> f32 {
    let h = hex.trim_start_matches('#');
    let h = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        h.to_string()
    };
    let c = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f32;
    0.2126 * c(0) + 0.7152 * c(2) + 0.0722 * c(4)
}

/// The darkest colour is the ink; any other colour is a "cut" (an outline that
/// separates shapes, drawn in the background colour).
fn ink_of(svg: &str) -> Option<String> {
    colours(svg)
        .into_iter()
        .min_by(|a, b| luminance(a).total_cmp(&luminance(b)))
}

/// Rewrite every fill/stroke colour: ink → `ink`, others → `cut(attr)`.
fn map_colours(svg: &str, ink: &str, cut: &dyn Fn(&str) -> String) -> String {
    let ink_colour = ink_of(svg).unwrap_or_default();
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find("=\"#") {
        let attr_start = rest[..i].rfind(' ').map_or(0, |s| s + 1);
        let attr = &rest[attr_start..i];
        let after = &rest[i + 2..];
        let end = after.find('"').map_or(after.len(), |e| e + 1);
        let value = &after[..end.saturating_sub(1)];
        out.push_str(&rest[..i]);
        if attr == "fill" || attr == "stroke" {
            if value == ink_colour {
                out.push_str(&format!("=\"{ink}\""));
            } else {
                out.push_str(&cut(attr));
            }
        } else {
            out.push_str(&rest[i..i + 2 + end]);
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// Ink becomes `currentColor` (the theme's text colour); cuts are marked
/// `data-cut` so CSS paints them in the colour behind the logo.
fn recolour(svg: &str) -> String {
    map_colours(svg, "currentColor", &|attr| {
        format!("=\"currentColor\" data-cut=\"{attr}\"")
    })
}

/// macOS-style icon: rounded neutral tile, mark centred at ~56% of the tile.
fn icon_png(mark: &usvg::Tree, size: u32) -> Result<Vec<u8>> {
    let s = size as f32;
    let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or_else(|| anyhow!("icon size"))?;
    // Apple icon grid: 824/1024 tile with ~185/1024 corner radius.
    let tile = s * 824.0 / 1024.0;
    let inset = (s - tile) / 2.0;
    let radius = s * 185.0 / 1024.0;
    let path =
        rounded_rect(inset, inset, tile, tile, radius).ok_or_else(|| anyhow!("tile path"))?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(TILE.0, TILE.1, TILE.2, 255);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path,
        &paint,
        tiny_skia::FillRule::Winding,
        tiny_skia::Transform::identity(),
        None,
    );

    // Render the mark in the tile's colours: ink light, cuts in the tile colour.
    let hex = |c: (u8, u8, u8)| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
    let outlined = mark.to_string(&usvg::WriteOptions::default());
    let tile_colour = hex(TILE);
    let coloured = map_colours(&outlined, &hex(MARK), &|_| format!("=\"{tile_colour}\""));
    let mark = usvg::Tree::from_str(&coloured, &usvg::Options::default())
        .context("re-reading the recoloured mark")?;
    let b = mark.root().abs_stroke_bounding_box();
    let scale = tile * 0.56 / b.width().max(b.height());
    let dx = (s - b.width() * scale) / 2.0 - b.x() * scale;
    let dy = (s - b.height() * scale) / 2.0 - b.y() * scale;
    resvg::render(
        &mark,
        tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap.encode_png()?)
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    // Cubic approximation of quarter circles.
    let k = 0.552_284_8 * r;
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// `tauri icon` also writes Windows Store and mobile sizes; keep the desktop set.
fn prune_icons(dir: &Path) -> Result<()> {
    for sub in ["android", "ios"] {
        let p = dir.join(sub);
        if p.is_dir() {
            fs::remove_dir_all(p)?;
        }
    }
    let keep: Vec<PathBuf> = [
        "32x32.png",
        "64x64.png",
        "128x128.png",
        "128x128@2x.png",
        "icon.icns",
        "icon.ico",
        "icon.png",
    ]
    .iter()
    .map(|f| dir.join(f))
    .collect();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() && !keep.contains(&path) {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recolours_fill_and_stroke_only() {
        let svg = r##"<svg id="a"><path fill="#333" stroke="#a5a5a5" d="M0"/><stop stop-color="#fff"/></svg>"##;
        assert_eq!(
            recolour(svg),
            r##"<svg id="a"><path fill="currentColor" stroke="currentColor" data-cut="stroke" d="M0"/><stop stop-color="#fff"/></svg>"##
        );
    }

    #[test]
    fn replaces_root_attribute() {
        let svg = r#"<svg width="10" height="5" viewBox="0 0 10 5"><g width="3"/></svg>"#;
        assert_eq!(
            replace_attr(svg, "width", r#"width="7""#),
            r#"<svg width="7" height="5" viewBox="0 0 10 5"><g width="3"/></svg>"#
        );
    }
}
