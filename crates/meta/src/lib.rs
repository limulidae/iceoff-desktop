//! The drawings that Windows programs leave in documents: WMF and EMF. Each is a list of orders to a pen and a brush, and becomes here a list of
//! shapes, words and pictures in one measure.
//!
//! What stands in a file is not to be trusted: every length is looked at before it is used, and no order can make it go on for ever.

mod dib;
mod emf;
mod hand;
mod letters;
#[cfg(test)]
mod tests;
mod wmf;

pub use iceoff_chart::Step;

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Fill {
        steps: Vec<Step>,
        ink: Rgb,
        /// Where two parts lie on each other there is a hole.
        even: bool,
    },
    Line {
        steps: Vec<Step>,
        ink: Rgb,
        /// Nothing is as thin as can be seen.
        wide: f32,
        dash: Vec<f32>,
        round: bool,
    },
    Words(Words),
    Image {
        points: Points,
        /// From a square of one by one to where it goes.
        to: [f32; 6],
    },
    /// From here on only what is in this is seen, or all of it.
    Clip(Option<Vec<Step>>),
}

/// Letters in a row. Each stands at its own place along a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    /// Where the foot of the first one is.
    pub at: (f32, f32),
    /// Clockwise, in degrees.
    pub angle: f32,
    /// How large the letters are, and how much wider than they were made.
    pub size: f32,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    pub ink: Rgb,
    pub text: String,
    /// How far it is from each to the next one, if the file says so.
    pub steps: Vec<f32>,
    /// The place is that of the beginning (0), the middle (0.5) or the end (1).
    pub side: f32,
    /// The place is this much of the size above the foot of the letters.
    pub above: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Points {
    /// Red, green, blue and cover.
    Plain { wide: u32, high: u32, all: Vec<u8> },
    /// A JPEG or a PNG as it is.
    File(Vec<u8>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// Left, top, width and height of what is seen, in the measure of the shapes.
    pub frame: [f32; 4],
    /// How large it wants to be, in points of a page.
    pub size: (f32, f32),
    pub ops: Vec<Op>,
}

pub fn is_drawing(file: &[u8]) -> bool {
    is_emf(file) || is_wmf(file)
}

fn is_emf(file: &[u8]) -> bool {
    file.starts_with(&[1, 0, 0, 0]) && file.get(40..44) == Some(b" EMF")
}

fn is_wmf(file: &[u8]) -> bool {
    file.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) || matches!(file, [1 | 2, 0, 9, 0, 0, 1 | 3, ..])
}

/// Only how large it wants to be.
pub fn size_of(file: &[u8]) -> Option<(f32, f32)> {
    if is_emf(file) { emf::frame(file).map(|f| f.1) } else { wmf::size(file) }
}

pub fn read(file: &[u8]) -> Option<Drawing> {
    if is_emf(file) {
        emf::read(file)
    } else if is_wmf(file) {
        wmf::read(file)
    } else {
        None
    }
}

/// Numbers from a stretch of a file. Beyond its end there is nothing.
#[derive(Clone, Copy)]
pub(crate) struct Bytes<'a>(pub &'a [u8]);

impl<'a> Bytes<'a> {
    pub fn u16(self, at: usize) -> u16 {
        self.0.get(at..at.saturating_add(2)).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16(self, at: usize) -> i16 {
        self.u16(at) as i16
    }

    pub fn u32(self, at: usize) -> u32 {
        self.0.get(at..at.saturating_add(4)).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i32(self, at: usize) -> i32 {
        self.u32(at) as i32
    }

    pub fn f32(self, at: usize) -> f32 {
        let v = f32::from_bits(self.u32(at));
        if v.is_finite() { v } else { 0. }
    }

    pub fn rgb(self, at: usize) -> Rgb {
        let n = self.u32(at);
        [n as u8, (n >> 8) as u8, (n >> 16) as u8]
    }

    pub fn from(self, at: usize) -> &'a [u8] {
        self.0.get(at..).unwrap_or_default()
    }

    pub fn part(self, at: usize, long: usize) -> &'a [u8] {
        let from = self.from(at);
        &from[..long.min(from.len())]
    }
}
