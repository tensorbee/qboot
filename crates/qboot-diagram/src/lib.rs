//! Diagram IR, layout and rendering (spec/07). The model writes the IR; qboot
//! lays it out once on an integer grid and draws that one layout as text
//! (`.txt` files, G7), as a vector scene (the app) and as DOT/Mermaid (export).

pub mod diff;
pub mod export;
pub mod geom;
mod graph;
pub mod ir;
pub mod layout;
pub mod legend;
pub mod sequence;
pub mod text;
pub mod validate;
pub mod widgets;
pub mod wireframe;

pub use geom::{Form, GridPoint, GridRect, Head, Item, Layout, LegendLine, Shape, StyleClass, Tag};
pub use ir::{Diagram, Envelope, Kind};
pub use layout::layout;
pub use text::{Charset, TextRender, render_text};

/// What the app draws (spec/07 §2): the layout itself, serialised as-is.
pub type Scene = Layout;

/// The layout as a scene for the front end's SVG renderer.
pub fn render_scene(l: &Layout) -> Scene {
    l.clone()
}

use std::collections::BTreeMap;

/// What the layout needs besides the IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutOpts {
    /// `[diagrams].file_width` (default 78): the text width overflow aims for.
    pub width: u16,
    /// The form to draw in (the overflow fallback picks a smaller one).
    pub form: Form,
    /// Legend text per tag, from the requirement, assumption and question stores.
    pub tag_text: BTreeMap<String, String>,
}

impl Default for LayoutOpts {
    fn default() -> Self {
        LayoutOpts {
            width: 78,
            form: Form::Full,
            tag_text: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LayoutError {
    #[error("diagram `{name}` has kind {kind} but no `{kind}` body")]
    MissingBody { name: String, kind: &'static str },
    #[error("diagram `{name}`: {message}")]
    Invalid { name: String, message: String },
}
