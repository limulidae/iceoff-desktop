//! What shapes are filled with, their lines, and what they throw on the ground.

use std::sync::Arc;

use crate::colour::Colour;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Fill {
    #[default]
    None,
    Solid(Colour),
    Blend(Arc<Blend>),
    Picture(Arc<Tile>),
    /// The name of a pattern, its lines, and what is behind them.
    Pattern(Arc<str>, Colour, Colour),
    /// What the group has.
    Group,
}

/// Colours that go over into one another.
#[derive(Clone, Debug, PartialEq)]
pub struct Blend {
    /// Where each is, from 0 to 1.
    pub stops: Vec<(f32, Colour)>,
    pub how: How,
    /// It turns with the shape.
    pub turns: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// In a direction, clockwise from the right in degrees, and whether that is bent to the shape's own corners.
    Line(f32, bool),
    /// Around a place: left, top, right and bottom of it as parts of the shape.
    Round([f32; 4]),
    Square([f32; 4]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub file: Arc<Vec<u8>>,
    /// How much of it is left away on each side, as a part of it: left, top, right, bottom.
    pub crop: [f32; 4],
    /// How far from the shape's sides it stands, where it is stretched.
    pub inset: [f32; 4],
    /// Laid side by side: how far off, how large, and which sides are turned over.
    pub laid: Option<Laid>,
    pub cover: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    pub off: (f32, f32),
    pub size: (f32, f32),
    pub turned: (bool, bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dash {
    #[default]
    Solid,
    Dot,
    Dash,
    Long,
    DashDot,
    LongDot,
    LongDotDot,
    /// The finer kind.
    SmallDot,
    SmallDash,
    SmallDashDot,
    SmallDashDotDot,
}

impl Dash {
    /// How long each piece and each gap is, in widths of the line.
    pub fn pieces(self) -> &'static [f32] {
        match self {
            Self::Solid => &[],
            Self::Dot => &[1., 3.],
            Self::Dash => &[4., 3.],
            Self::Long => &[8., 3.],
            Self::DashDot => &[4., 3., 1., 3.],
            Self::LongDot => &[8., 3., 1., 3.],
            Self::LongDotDot => &[8., 3., 1., 3., 1., 3.],
            Self::SmallDot => &[1., 1.],
            Self::SmallDash => &[3., 1.],
            Self::SmallDashDot => &[3., 1., 1., 1.],
            Self::SmallDashDotDot => &[3., 1., 1., 1., 1., 1.],
        }
    }
}

/// What a line ends with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tip {
    #[default]
    None,
    Arrow,
    /// An arrow that is only two strokes.
    Open,
    Stealth,
    Diamond,
    Oval,
}

/// A tip, how wide and how long it is: 0, 1 or 2.
pub type End = (Tip, u8, u8);

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub wide: f32,
    pub fill: Fill,
    pub dash: Dash,
    pub round: bool,
    pub ends: [End; 2],
    /// Two or three lines beside each other.
    pub double: bool,
}

impl Default for Line {
    fn default() -> Self {
        Self { dash: Dash::Solid, double: false, ends: [(Tip::None, 1, 1); 2], fill: Fill::None, round: false, wide: 0.75 }
    }
}

impl Line {
    pub fn of(wide: f32, ink: Colour) -> Self {
        Self { fill: Fill::Solid(ink), wide, ..Self::default() }
    }

    pub fn is_seen(&self) -> bool {
        self.fill != Fill::None
    }
}

/// A soft copy of the shape behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub blur: f32,
    pub by: (f32, f32),
    pub ink: Colour,
    /// As large as the shape, where it is 1.
    pub size: (f32, f32),
}
