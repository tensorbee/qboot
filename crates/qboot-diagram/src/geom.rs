//! The laid-out diagram (spec/07 §2): items on an integer cell grid. One layout
//! is drawn as text (`.txt` files, G7) and as a vector scene (the app).

use serde::{Deserialize, Serialize};

/// `node:<id>`, `edge:<id>`, `part:<id>`, … (spec/07 §9).
pub type ElementId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GridPoint {
    pub x: u16,
    pub y: u16,
}

impl GridPoint {
    pub const fn new(x: u16, y: u16) -> GridPoint {
        GridPoint { x, y }
    }
}

/// A rectangle of cells: columns `x..x + w`, rows `y..y + h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GridRect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl GridRect {
    pub const fn new(x: u16, y: u16, w: u16, h: u16) -> GridRect {
        GridRect { x, y, w, h }
    }

    pub fn right(&self) -> u16 {
        self.x + self.w
    }

    pub fn bottom(&self) -> u16 {
        self.y + self.h
    }

    /// The rectangles share at least one cell.
    pub fn overlaps(&self, o: &GridRect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }

    /// The point is on the rectangle's border cells.
    pub fn on_border(&self, p: GridPoint) -> bool {
        let inside_x = p.x >= self.x && p.x < self.right();
        let inside_y = p.y >= self.y && p.y < self.bottom();
        inside_x
            && inside_y
            && (p.x == self.x
                || p.x + 1 == self.right()
                || p.y == self.y
                || p.y + 1 == self.bottom())
    }
}

/// How a box is drawn (spec/07 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Shape {
    /// `╭╮╰╯`: systems, containers, components, screens, states.
    Rounded,
    /// `═` top line: data stores.
    Store,
    /// A queue: rounded with a double bottom line.
    Queue,
    /// External systems: square corners `┌┐└┘`.
    External,
    /// `◉ name`, no box.
    Actor,
    /// `╔╗╚╝`: terminal states.
    Double,
    /// Entities: square, title row separated from the fields.
    Entity,
    /// Sequence participants: square.
    Participant,
    /// Wireframe frame, screen name in the top border.
    Frame,
}

/// An arrow head at the end of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Head {
    None,
    /// `▶`: calls, sync and data edges, transitions.
    Solid,
    /// `▷`: async messages and edges.
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Tag {
    pub text: String,
    /// `?Q-…` / `?tmp:N`: drawn in the warning colour.
    pub open: bool,
}

impl Tag {
    pub fn new(text: &str) -> Tag {
        Tag {
            text: text.to_string(),
            open: crate::ir::is_open_tag(text),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Label {
    /// The first cell of the text.
    pub at: GridPoint,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum WidgetKind {
    Button,
    Input,
    Checkbox,
    Radio,
    RadioOn,
    Select,
    Table,
    Value,
    Error,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", content = "widget", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StyleClass {
    Border,
    Text,
    TextDim,
    Arrow,
    Tag,
    TagOpen,
    Title,
    Group,
    Lifeline,
    Widget(WidgetKind),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Item {
    Box {
        element: ElementId,
        rect: GridRect,
        shape: Shape,
        title: String,
        /// Printed inside under the title (Full form), or as a `+N` count (Compact).
        tags: Vec<Tag>,
    },
    Edge {
        element: ElementId,
        /// Orthogonal: consecutive points share x or y.
        path: Vec<GridPoint>,
        head: Head,
        dashed: bool,
        label: Option<Label>,
    },
    Group {
        element: ElementId,
        rect: GridRect,
        label: String,
    },
    Lifeline {
        element: ElementId,
        x: u16,
        y0: u16,
        y1: u16,
    },
    Text {
        element: Option<ElementId>,
        at: GridPoint,
        text: String,
        class: StyleClass,
    },
}

impl Item {
    pub fn element(&self) -> Option<&str> {
        match self {
            Item::Box { element, .. }
            | Item::Edge { element, .. }
            | Item::Group { element, .. }
            | Item::Lifeline { element, .. } => Some(element),
            Item::Text { element, .. } => element.as_deref(),
        }
    }
}

/// How much of the diagram fits the target width (spec/07 §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Form {
    Full,
    /// Tags collapsed to a count badge; full tags in the legend by element.
    Compact,
    /// An indented outline: too wide to draw.
    List,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LegendLine {
    pub tag: String,
    pub text: String,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Layout {
    pub title: String,
    pub width: u16,
    pub height: u16,
    pub items: Vec<Item>,
    pub legend: Vec<LegendLine>,
    pub form: Form,
    /// Set when a fallback was used ("shown as list: too wide to draw").
    pub note: Option<String>,
}
