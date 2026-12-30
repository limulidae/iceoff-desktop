//! Charts: what is in one, and where each line, bar and word of it goes.
//!
//! Nothing here knows of a screen or a page. A chart becomes a list of shapes, and whoever has something to draw on draws them.

pub mod dressed;
mod round;
mod scale;
mod square;
#[cfg(test)]
mod tests;

pub use scale::{Scale, short};

/// Somebody's own colour.
pub type Rgb = [u8; 3];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub title: Option<String>,
    /// What stands under each group, or beside each part.
    pub labels: Vec<String>,
    pub series: Vec<Series>,
    pub stack: Stack,
    /// Bars that lie, and whether the first of them is at the bottom.
    pub lies: bool,
    pub climbs: bool,
    /// Each bar in a colour of its own.
    pub varies: bool,
    /// Who is who. One alone needs none.
    pub legend: bool,
    /// The numbers themselves beside what stands for them.
    pub values: bool,
    /// Where the axis of the values begins and ends, if somebody has said so, and that of the numbers under a cloud of dots.
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub from_x: Option<f64>,
    pub to_x: Option<f64>,
    /// Under the groups, and beside the values.
    pub names: (Option<String>, Option<String>),
    /// How much of a ring is hole, from 0 to 1.
    pub hole: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Stack {
    #[default]
    Beside,
    /// One on top of the other.
    Up,
    /// So much out of a hundred.
    Whole,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Kind {
    #[default]
    Bars,
    Line,
    Area,
    Pie,
    Dots,
    Web,
    /// The highest, the lowest and the last of each day.
    Range,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub name: String,
    pub kind: Kind,
    pub values: Vec<Option<f64>>,
    /// For dots, how far to the right each is.
    pub along: Vec<Option<f64>>,
    pub ink: Option<Colour>,
    /// Single parts in colours of their own.
    pub inks: Vec<(usize, Colour)>,
    /// Measured on the right.
    pub second: bool,
    /// Without corners.
    pub smooth: bool,
    /// Dots on the line, or a line through the dots.
    pub dots: bool,
    pub line: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colour {
    /// The first, the second and so on of eight that can be told apart.
    Nth(usize),
    Own(Rgb),
    Ink,
    Soft,
    Faint,
    Line,
    /// What the chart is drawn on.
    Back,
    /// White or black, whichever is read better on this one.
    On(usize),
    OnOwn(Rgb),
}

/// A colour, and how much of it covers what is behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint(pub Colour, pub f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Go(f32, f32),
    Line(f32, f32),
    Curve([f32; 6]),
    Close,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Fill(Vec<Step>, Paint),
    Stroke {
        steps: Vec<Step>,
        wide: f32,
        paint: Paint,
    },
    /// Words, with the middle of their height at a place. Turned ones are read from below.
    Words {
        at: (f32, f32),
        text: String,
        size: f32,
        bold: bool,
        paint: Paint,
        side: Side,
        turned: bool,
    },
}

/// Something that says more when the mouse is on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub series: usize,
    pub nth: usize,
    /// Left, top, width and height.
    pub area: [f32; 4],
    /// Where the thing itself is.
    pub at: (f32, f32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub shapes: Vec<Shape>,
    pub hits: Vec<Hit>,
    /// Where the data are: left, top, width and height.
    pub plot: [f32; 4],
}

/// What a chart needs from whoever draws it.
pub struct Pen<'a> {
    /// How wide words are in a size.
    pub wide: &'a dyn Fn(&str, f32, bool) -> f32,
    /// A value as it is written along the axis, given how far one mark is from the next.
    pub axis: &'a dyn Fn(f64, f64) -> String,
    /// A value as it is written beside its bar.
    pub value: &'a dyn Fn(f64) -> String,
    /// How large the letters are.
    pub size: f32,
}

pub(crate) const HALF: f32 = 0.552_284_8;

impl Pen<'_> {
    /// As much of some words as there is room for.
    pub(crate) fn cut(&self, text: &str, size: f32, room: f32) -> String {
        if (self.wide)(text, size, false) <= room {
            return text.to_owned();
        }
        let mut made: String = text.to_owned();
        while made.pop().is_some() {
            let with = format!("{}…", made.trim_end());
            if (self.wide)(&with, size, false) <= room {
                return if made.is_empty() { String::new() } else { with };
            }
        }
        String::new()
    }
}

impl Chart {
    pub fn is_round(&self) -> bool {
        self.series.first().is_some_and(|s| s.kind == Kind::Pie)
    }

    pub fn is_empty(&self) -> bool {
        self.series.iter().all(|s| s.values.iter().all(Option::is_none))
    }

    pub(crate) fn colour(&self, series: usize, nth: usize) -> Colour {
        let s = &self.series[series];
        if let Some((_, c)) = s.inks.iter().find(|i| i.0 == nth) {
            return *c;
        }
        match s.ink {
            _ if s.kind == Kind::Pie || self.varies && nth != usize::MAX => Colour::Nth(nth),
            Some(c) => c,
            None => Colour::Nth(series),
        }
    }

    /// Draws it into so much room.
    pub fn draw(&self, wide: f32, high: f32, pen: &Pen) -> Drawing {
        let mut d = Drawing::default();
        let em = pen.size;
        let pad = (em * 1.1).min(wide * 0.05);
        let mut top = pad * 0.9;
        if let Some(t) = self.title.as_ref().filter(|t| !t.trim().is_empty()) {
            let size = em * 1.18;
            for line in t.lines().take(2) {
                let text = pen.cut(line.trim(), size * 1.04, wide - 2. * pad);
                d.shapes.push(words((pad, top + size * 0.62), text, size, Paint(Colour::Ink, 1.), Side::Left).bold());
                top += size * 1.35;
            }
            top += em * 0.35;
        }
        if self.is_empty() {
            return d;
        }
        if self.is_round() {
            round::pie(self, [pad, top, wide - 2. * pad, high - top - pad], pen, &mut d);
            return d;
        }
        if self.legend && self.series.len() > 1 && !self.names_at_ends(wide) {
            top += self.names_of_all(pad, top, wide - 2. * pad, pen, &mut d) + em * 0.4;
        } else if top > pad {
            top += em * 0.4;
        }
        let room = [pad, top, wide - 2. * pad, high - top - pad * 0.8];
        if self.series.first().is_some_and(|s| s.kind == Kind::Web) {
            round::web(self, room, pen, &mut d);
        } else {
            square::draw(self, room, pen, &mut d);
        }
        d
    }

    /// A few lines have their names where they end, so that nobody has to look for them in a list.
    pub(crate) fn names_at_ends(&self, wide: f32) -> bool {
        let is = |s: &Series| s.kind == Kind::Line && !s.second && !s.name.is_empty() && s.values.iter().rev().take(1).all(Option::is_some);
        self.legend && (2..=5).contains(&self.series.len()) && wide > 260. && self.stack == Stack::Beside && self.series.iter().all(is)
    }

    /// The legend, in as many lines as it needs. Gives how high it is.
    fn names_of_all(&self, left: f32, top: f32, room: f32, pen: &Pen, d: &mut Drawing) -> f32 {
        let size = pen.size * 0.94;
        let line = size * 1.75;
        let (mut x, mut y) = (left, top + line / 2.);
        for (i, s) in self.series.iter().enumerate().take(24) {
            let text = pen.cut(&s.name, size, room - size * 2.);
            let long = size * 1.15 + (pen.wide)(&text, size, false);
            if x > left && x + long > left + room {
                (x, y) = (left, y + line);
            }
            let paint = Paint(self.colour(i, usize::MAX), 1.);
            if matches!(s.kind, Kind::Line | Kind::Web) && !s.dots {
                let r = size * 0.42;
                d.shapes.push(Shape::Stroke { steps: vec![Step::Go(x, y), Step::Line(x + 2. * r, y)], wide: 2.4, paint });
            } else {
                d.shapes.push(Shape::Fill(dot(x + size * 0.38, y, size * 0.36), paint));
            }
            d.shapes.push(words((x + size * 1.15, y), text, size, Paint(Colour::Soft, 1.), Side::Left));
            x += long + size * 1.4;
        }
        y + line / 2. - top
    }
}

pub(crate) fn words(at: (f32, f32), text: impl Into<String>, size: f32, paint: Paint, side: Side) -> Shape {
    Shape::Words { at, bold: false, paint, side, size, text: text.into(), turned: false }
}

impl Shape {
    pub(crate) fn bold(mut self) -> Self {
        if let Shape::Words { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }
}

pub(crate) fn dot(x: f32, y: f32, r: f32) -> Vec<Step> {
    let k = r * HALF;
    vec![
        Step::Go(x + r, y),
        Step::Curve([x + r, y + k, x + k, y + r, x, y + r]),
        Step::Curve([x - k, y + r, x - r, y + k, x - r, y]),
        Step::Curve([x - r, y - k, x - k, y - r, x, y - r]),
        Step::Curve([x + k, y - r, x + r, y - k, x + r, y]),
        Step::Close,
    ]
}

/// Eight colours that can be told apart, also by those who see few of them, in the order in which they are given out: by day, and by night.
pub const DAY: [Rgb; 8] = [
    [0x25, 0x7d, 0xe0],
    [0xf4, 0x72, 0x30],
    [0x00, 0xb8, 0x94],
    [0xf2, 0xa6, 0x00],
    [0xee, 0x7f, 0xac],
    [0x00, 0x8a, 0x17],
    [0x6a, 0x4c, 0xe2],
    [0xec, 0x46, 0x47],
];
pub const NIGHT: [Rgb; 8] = [
    [0x33, 0x8c, 0xed],
    [0xe7, 0x66, 0x24],
    [0x00, 0xa8, 0x88],
    [0xd2, 0x8e, 0x05],
    [0xe2, 0x4d, 0x8b],
    [0x0a, 0xac, 0x23],
    [0x98, 0x87, 0xef],
    [0xeb, 0x62, 0x63],
];
