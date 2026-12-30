//! How cells look.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Red, green, blue.
pub type Ink = [u8; 3];

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Across {
    /// Numbers on the right, words on the left.
    #[default]
    ByKind,
    Left,
    Middle,
    Right,
    /// Repeated as often as there is room.
    Fill,
    /// Over all empty cells to the right.
    Over,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Down {
    Top,
    Middle,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Stroke {
    #[default]
    None,
    Hair,
    Thin,
    Medium,
    Thick,
    Dashed,
    Dotted,
    Double,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct Edge {
    pub stroke: Stroke,
    pub ink: Option<Ink>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(default)]
pub struct Style {
    /// The pattern a number is shown with. Nothing for no pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<Arc<str>>,
    #[serde(skip_serializing_if = "is_not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_not")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_not")]
    pub strike: bool,
    /// In tenths of a point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink: Option<Ink>,
    /// The name of the letters, if not the usual ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letters: Option<Arc<str>>,
    /// Behind the words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Ink>,
    pub across: Across,
    pub down: Down,
    #[serde(skip_serializing_if = "is_not")]
    pub wraps: bool,
    /// Made smaller until it fits.
    #[serde(skip_serializing_if = "is_not")]
    pub shrinks: bool,
    /// Turned by so many degrees against the clock. 255 for letters one under the other.
    pub turn: i16,
    pub indent: u8,
    /// Left, right, top, bottom.
    pub edges: [Edge; 4],
    /// In a file of Excel's, the number of the style this one is or came from. What it says that is not said here is kept that way.
    #[serde(skip)]
    pub from: Option<u32>,
    /// Whether it is still what it was in the file.
    #[serde(skip)]
    pub same: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_not(b: &bool) -> bool {
    !b
}
