//! A chart as somebody else has made it look: their places, their lines, their letters and their colours.
//!
//! What iceoff draws of its own accord is in the other files. This one takes no decision that whoever made the chart has taken already.

use std::f32::consts::{PI, TAU};

use crate::square::{line, parts};
use crate::{Chart, HALF, Hit, Kind, Side, Stack, Step, dot, round::arc};

#[derive(Clone, Debug, PartialEq)]
pub struct Letters<C> {
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub ink: C,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke<C> {
    pub ink: C,
    pub wide: f32,
    /// How long it is there and how long it is not, in its own widths.
    pub dash: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame<C> {
    pub fill: Option<C>,
    pub edge: Option<Stroke<C>>,
}

impl<C> Default for Frame<C> {
    fn default() -> Self {
        Self { edge: None, fill: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Title<C> {
    pub lines: Vec<String>,
    pub letters: Letters<C>,
    /// Left and top, as parts of the whole.
    pub at: Option<(f32, f32)>,
    /// It takes no room from the rest.
    pub over: bool,
    /// How far it is turned, in degrees with the clock.
    pub angle: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
    Corner,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Legend<C> {
    pub side: Edge,
    /// Left, top, width and height, as parts of the whole.
    pub at: Option<[Option<f32>; 4]>,
    pub letters: Letters<C>,
    pub over: bool,
    /// Those that are left out.
    pub without: Vec<usize>,
    pub frame: Frame<C>,
}

/// Where one axis meets the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cross {
    /// At nothing, or where the other begins.
    Zero,
    Least,
    Most,
    At(f64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Labels {
    None,
    Next,
    Low,
    High,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Axis<C> {
    pub gone: bool,
    pub letters: Letters<C>,
    pub line: Option<Stroke<C>>,
    pub grid: Option<Stroke<C>>,
    pub code: Option<String>,
    pub labels: Labels,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub step: Option<f64>,
    /// The largest comes first.
    pub back: bool,
    pub log: Option<f64>,
    pub title: Option<Title<C>>,
    /// How far its labels are turned, if somebody has said so.
    pub angle: Option<f32>,
    /// Short lines at the marks, inside and outside.
    pub ticks: (bool, bool),
    pub cross: Cross,
    /// Each label, each second one, and so on.
    pub every: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sign {
    Round,
    Square,
    Diamond,
    Triangle,
    Cross,
    Plus,
    Star,
    Dash,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark<C> {
    pub sign: Sign,
    pub size: f32,
    pub frame: Frame<C>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Spot {
    /// Wherever it is best.
    Best,
    Middle,
    Inside,
    Foot,
    Outside,
    Above,
    Below,
    Left,
    Right,
}

/// What stands beside a bar, a dot or a slice.
#[derive(Clone, Debug, PartialEq)]
pub struct Says<C> {
    pub value: bool,
    pub share: bool,
    pub group: bool,
    pub series: bool,
    pub between: String,
    pub code: Option<String>,
    pub spot: Spot,
    pub letters: Letters<C>,
    /// Words somebody wrote in its place.
    pub text: Option<String>,
    /// How far somebody has moved it, as parts of the whole.
    pub by: (f32, f32),
}

/// How one series looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn<C> {
    pub frame: Frame<C>,
    pub line: Option<Stroke<C>>,
    pub mark: Option<Mark<C>>,
    pub parts: Vec<(usize, Frame<C>)>,
    pub says: Option<Says<C>>,
    /// Single ones that say something else, or nothing.
    pub own: Vec<(usize, Option<Says<C>>)>,
    /// For bubbles.
    pub sizes: Vec<Option<f64>>,
    /// How far the slices are out of the middle, as parts of its half.
    pub out: f32,
    pub outs: Vec<(usize, f32)>,
    pub smooth: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dress<C> {
    pub ground: Frame<C>,
    pub plot: Frame<C>,
    /// Where the data are, as parts of the whole, and whether the labels beside them are inside of that.
    pub place: Option<([f32; 4], bool)>,
    pub title: Option<Title<C>>,
    pub legend: Option<Legend<C>>,
    /// Under the groups and beside the values, and the second ones of both.
    pub axes: [Option<Axis<C>>; 4],
    pub worn: Vec<Worn<C>>,
    /// Between two groups, and how much the bars of one cover each other, as parts of the width of a bar.
    pub gap: f32,
    pub overlap: f32,
    pub hole: f32,
    /// Where the first slice begins, in degrees.
    pub starts: f32,
    /// The groups stand between the marks of their axis and not on them.
    pub between: bool,
    /// From the highest to the lowest of each group.
    pub high_low: Option<Stroke<C>>,
    /// From the first to the last of each group: those that went up, those that went down, and the gap between two.
    pub up_down: Option<(Frame<C>, Frame<C>, f32)>,
    /// How large the largest bubble is.
    pub bubble: f32,
    /// Seen from above and from the side, in degrees: it has a third side.
    pub deep: Option<(f32, f32)>,
    /// Names over several groups, from the nearest to the farthest: where each begins, and what it is.
    pub levels: Vec<Vec<(usize, String)>>,
}

/// Signs in the words of a label that stand for the value, the group, the series and the share.
pub const FIELDS: [char; 4] = ['\u{e000}', '\u{e001}', '\u{e002}', '\u{e003}'];

#[derive(Clone, Debug, PartialEq)]
pub enum Piece<C> {
    Fill(Vec<Step>, C),
    Line(Vec<Step>, Stroke<C>),
    /// So much darker, or lighter if it is less than nothing, than what is there.
    Shade(Vec<Step>, f32),
    /// Words, with the middle of their height at a place, turned about it.
    Words {
        at: (f32, f32),
        text: String,
        letters: Letters<C>,
        side: Side,
        angle: f32,
    },
}

/// What is needed from whoever draws it.
pub struct Tools<'a, C> {
    pub wide: &'a dyn Fn(&str, &Letters<C>) -> f32,
    pub write: &'a dyn Fn(Option<&str>, f64) -> String,
}

pub struct Made<C> {
    pub pieces: Vec<Piece<C>>,
    pub hits: Vec<Hit>,
}

/// How much room names over several groups take.
const OVER: f32 = 1.4;
/// How high a line of letters is.
const LINE: f32 = 1.2;

/// Where a value is on its axis.
#[derive(Clone, Copy)]
struct Scale {
    from: f64,
    to: f64,
    step: f64,
    log: Option<f64>,
}

impl Scale {
    fn part(&self, v: f64) -> f32 {
        match self.log {
            Some(b) => ((v.max(1e-300).log(b) - self.from.log(b)) / (self.to.log(b) - self.from.log(b))) as f32,
            None => ((v - self.from) / (self.to - self.from)) as f32,
        }
    }

    fn marks(&self) -> Vec<f64> {
        if let Some(b) = self.log {
            let first = self.from.log(b).round() as i32;
            return (first..first + 40).map(|n| b.powi(n)).take_while(|n| *n <= self.to * 1.000_001).collect();
        }
        let first = if (self.from / self.step).fract().abs() < 1e-9 { (self.from / self.step).round() * self.step } else { self.from };
        let made = (0..400).map(|i| first + f64::from(i) * self.step).take_while(|n| *n <= self.to + self.step * 1e-6);
        made.map(|n| if n.abs() < self.step * 1e-6 { 0. } else { n }).collect()
    }

    /// As everybody else does it: a little room above the largest, and nothing as the beginning unless all are far from it.
    fn new<C>(least: f64, most: f64, a: &Axis<C>, lines: f32) -> Self {
        let (least, most) = if least.is_finite() && most.is_finite() { (least, most) } else { (0., 1.) };
        if let Some(b) = a.log {
            let low = a.from.unwrap_or_else(|| b.powf(least.max(1e-12).log(b).floor())).max(1e-300);
            let high = a.to.unwrap_or_else(|| b.powf(most.max(low * b).log(b).ceil()));
            return Self { from: low, log: Some(b), step: 1., to: high.max(low * b) };
        }
        let (mut low, mut high) = (least, most);
        if low >= 0. && (high - low) > high * (1. / 6.) || low == high && low > 0. {
            low = 0.;
        } else if high <= 0. && (high - low) > low.abs() * (1. / 6.) || low == high && low < 0. {
            high = 0.;
        }
        let whole = high - low;
        let (is_low, is_high) = (low == 0., high == 0.);
        if whole == 0. {
            high = low + 1.;
        } else {
            if !is_high {
                high += whole * 0.05;
            }
            if !is_low {
                low -= whole * if least >= 0. { 0.5 } else { 0.05 };
            }
        }
        let (low, high) = (a.from.unwrap_or(low), a.to.unwrap_or(high));
        let (low, high) = if high > low {
            (low, high)
        } else if a.to.is_some() {
            (high - 1., high)
        } else {
            (low, low + 1.)
        };
        let step = a.step.filter(|s| *s > 0. && (high - low) / s < 300.).unwrap_or_else(|| {
            let least = (high - low) / f64::from(lines.max(1.));
            let power = 10f64.powf(least.log10().floor());
            [1., 2., 5., 10.].into_iter().find(|s| s * power >= least * 0.999).unwrap_or(10.) * power
        });
        let from = a.from.unwrap_or_else(|| (low / step + 1e-9).floor() * step);
        let to = a.to.unwrap_or_else(|| {
            let base = if a.from.is_some() { from } else { 0. };
            base + ((high - base) / step - 1e-9).ceil() * step
        });
        Self { from, log: None, step, to: if to > from { to } else { from + step } }
    }
}

/// Where the data are, and which way they go.
#[derive(Clone, Copy)]
struct Field {
    b: [f32; 4],
    lies: bool,
    /// The groups and the values come the other way about.
    back: (bool, bool),
}

impl Field {
    fn at(&self, along: f32, value: f32) -> (f32, f32) {
        let [l, t, w, h] = self.b;
        let (a, v) = (if self.back.0 { 1. - along } else { along }, if self.back.1 { 1. - value } else { value });
        if self.lies { (l + w * v, t + h * (1. - a)) } else { (l + w * a, t + h * (1. - v)) }
    }

    fn long(&self) -> f32 {
        if self.lies { self.b[3] } else { self.b[2] }
    }
}

fn rect((x, y): (f32, f32), (u, v): (f32, f32)) -> Vec<Step> {
    vec![Step::Go(x, y), Step::Line(u, y), Step::Line(u, v), Step::Line(x, v), Step::Close]
}

fn segment(a: (f32, f32), b: (f32, f32)) -> Vec<Step> {
    vec![Step::Go(a.0, a.1), Step::Line(b.0, b.1)]
}

fn many(points: &[(f32, f32)]) -> Vec<Step> {
    let mut s: Vec<Step> = points.iter().enumerate().map(|(i, p)| if i == 0 { Step::Go(p.0, p.1) } else { Step::Line(p.0, p.1) }).collect();
    s.push(Step::Close);
    s
}

/// Words that are painted over all else: how they look, where, and from which side.
type Later<C> = (Vec<String>, Says<C>, (f32, f32), Side);

struct Hand<'a, C> {
    c: &'a Chart,
    d: &'a Dress<C>,
    t: &'a Tools<'a, C>,
    size: (f32, f32),
    out: Made<C>,
}

/// Draws it into so much room.
pub fn draw<C: Clone + PartialEq>(c: &Chart, d: &Dress<C>, (w, h): (f32, f32), t: &Tools<C>) -> Made<C> {
    let mut hand = Hand { c, d, out: Made { hits: vec![], pieces: vec![] }, size: (w, h), t };
    hand.all();
    hand.out
}

impl<C: Clone + PartialEq> Hand<'_, C> {
    fn frame(&mut self, steps: &[Step], f: &Frame<C>) {
        if let Some(c) = &f.fill {
            self.out.pieces.push(Piece::Fill(steps.to_vec(), c.clone()));
        }
        if let Some(e) = &f.edge {
            self.line(steps.to_vec(), e);
        }
    }

    fn line(&mut self, steps: Vec<Step>, s: &Stroke<C>) {
        self.out.pieces.push(Piece::Line(steps, s.clone()));
    }

    fn says(&mut self, at: (f32, f32), text: impl Into<String>, letters: &Letters<C>, side: Side, angle: f32) {
        let text = text.into();
        if !text.trim().is_empty() {
            self.out.pieces.push(Piece::Words { angle, at, letters: letters.clone(), side, text });
        }
    }

    fn wide(&self, text: &str, l: &Letters<C>) -> f32 {
        (self.t.wide)(text, l)
    }

    /// Words in as many lines as they need. One that is longer than a line stands alone.
    fn fold(&self, text: &str, room: f32, l: &Letters<C>) -> Vec<String> {
        let mut made = vec![];
        for part in text.lines() {
            let mut now = String::new();
            // Chinese may go on in the next line after each sign.
            for word in pieces(part) {
                if !now.is_empty() && self.wide(&format!("{now}{}", word.trim_end()), l) > room {
                    made.push(std::mem::take(&mut now).trim_end().to_owned());
                }
                now.push_str(word);
            }
            made.push(now.trim_end().to_owned());
        }
        made
    }

    fn cut(&self, text: &str, room: f32, l: &Letters<C>) -> String {
        if self.wide(text, l) <= room {
            return text.to_owned();
        }
        let mut made = text.to_owned();
        while made.pop().is_some() {
            let with = format!("{}…", made.trim_end());
            if self.wide(&with, l) <= room {
                return with;
            }
        }
        String::new()
    }

    fn all(&mut self) {
        let (w, h) = self.size;
        let d = self.d;
        self.frame(&rect((0., 0.), (w, h)), &d.ground);
        let pad = 7f32.min(w * 0.03).min(h * 0.03);
        let mut free = [pad, pad, w - pad, h - pad];
        if let Some(t) = d.title.clone() {
            let lines: Vec<String> = t.lines.iter().flat_map(|l| self.fold(l, w * 0.86, &t.letters)).collect();
            let line = t.letters.size * LINE;
            let high = lines.len() as f32 * line;
            let wide = lines.iter().map(|l| self.wide(l, &t.letters)).fold(0., f32::max);
            let (x, y) = match t.at {
                Some((x, y)) => (x * w + 3. + wide / 2., y * h + 3.),
                None => (w / 2., pad + 2.),
            };
            for (i, l) in lines.iter().enumerate() {
                self.says((x, y + (i as f32 + 0.5) * line), l, &t.letters, Side::Middle, t.angle);
            }
            if !t.over {
                free[1] = (pad + 2. + high + t.letters.size * 0.4).min(h * 0.6);
            }
        }
        if let Some(l) = d.legend.clone() {
            self.legend(&l, &mut free, pad);
        }
        if self.c.is_empty() {
            return;
        }
        match self.c.series.first().map(|s| s.kind) {
            Some(Kind::Pie) => self.pie(free),
            Some(Kind::Web) => self.web(free),
            _ => self.square(free),
        }
    }

    /// Who is who: a number, a name, and how it looks.
    fn entries(&self) -> Vec<(usize, String)> {
        let c = self.c;
        let by_group = c.is_round() || c.varies && c.series.len() == 1;
        if by_group {
            let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0).max(c.labels.len());
            return (0..n).map(|i| (i, c.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string()))).collect();
        }
        let name = |i: usize| c.series[i].name.clone();
        (0..c.series.len()).map(|i| (i, if name(i).is_empty() { format!("Series{}", i + 1) } else { name(i) })).collect()
    }

    fn legend(&mut self, l: &Legend<C>, free: &mut [f32; 4], pad: f32) {
        let (w, h) = self.size;
        let by_group = self.c.is_round() || self.c.varies && self.c.series.len() == 1;
        let mut all: Vec<(usize, String)> = self.entries().into_iter().filter(|e| !l.without.contains(&e.0)).collect();
        let is_up = matches!(l.side, Edge::Left | Edge::Right | Edge::Corner);
        // What lies on top comes first.
        let is_pile = self.c.stack != Stack::Beside && !self.c.lies && self.c.series.iter().any(|s| s.kind == Kind::Bars || s.kind == Kind::Area);
        // Bars beside each other begin at the bottom.
        let is_heap = self.c.lies && self.c.stack == Stack::Beside && !self.d.axes[0].as_ref().is_some_and(|a| a.back);
        if is_up && (is_pile || is_heap && !by_group) {
            all.reverse();
        }
        let em = l.letters.size;
        let is_line = !by_group && self.c.series.iter().any(|s| matches!(s.kind, Kind::Line | Kind::Web) || s.kind == Kind::Dots && s.line);
        let key = if is_line { (em * 1.9).clamp(12., 28.) } else { em * 0.5 };
        let (gap, line) = (em * 0.4, em * 1.32);
        let most = if is_up { w * 0.42 } else { w * 0.94 };
        let most = l.at.and_then(|a| a[2]).map_or(most, |x| x * w);
        let names: Vec<(usize, Vec<String>)> = all.iter().map(|(i, n)| (*i, self.fold(n, most - key - gap - em * 0.6, &l.letters))).collect();
        let long = |n: &[String]| n.iter().map(|n| self.wide(n, &l.letters)).fold(0., f32::max) + key + gap;
        let longest = names.iter().map(|n| long(&n.1)).fold(0., f32::max);
        // In one line if there is room, and else in columns.
        let across: f32 = names.iter().map(|n| long(&n.1) + em).sum::<f32>();
        let given = l.at.unwrap_or_default();
        let room = given[2].map_or(if is_up { longest + em } else { across.min(most) }, |v| v * w);
        let columns = if is_up && given[2].is_none() { 1 } else { ((room / (longest + em * 0.6)) as usize).max(1) };
        let is_row = !is_up && across <= room + 1. || given[2].is_some() && across <= room + 1. && given[3].is_none_or(|v| v * h < line * 1.9);
        let deep = |n: &[String]| line + (n.len().max(1) - 1) as f32 * em * LINE;
        let rows: Vec<f32> =
            if is_row { vec![line] } else { names.chunks(columns).map(|r| r.iter().map(|n| deep(&n.1)).fold(0., f32::max)).collect() };
        let needs = rows.iter().sum::<f32>();
        let high = given[3].map_or(needs + em * 0.3, |v| v * h);
        let (x, y) = match l.side {
            Edge::Left => (pad, (h - high) / 2.),
            Edge::Right => (w - pad - room, ((free[1] - pad) + h - high) / 2.),
            Edge::Corner => (w - pad - room, free[1]),
            Edge::Top => ((w - room) / 2., free[1]),
            Edge::Bottom => ((w - room) / 2., h - pad - high),
        };
        let (x, y) = (given[0].map_or(x, |v| v * w), given[1].map_or(y.max(pad), |v| v * h));
        self.frame(&rect((x, y), (x + room, y + high)), &l.frame);
        let spare = ((high - needs) / (rows.len() as f32 + 1.)).clamp(0., em * 1.2);
        let mut top = y + ((high - needs - spare * (rows.len() as f32 - 1.)) / 2.).max(0.);
        let mut left = x + if is_row { ((room - across + em) / 2.).max(em * 0.3) } else { em * 0.3 };
        let wide = if is_row { 0. } else { room / columns as f32 };
        for (k, (i, name)) in names.iter().enumerate() {
            let (row, column) = if is_row { (0, k) } else { (k / columns, k % columns) };
            if !is_row {
                left = x + em * 0.3 + wide * column as f32;
            }
            let mid = top + line / 2.;
            self.key(*i, by_group, (left, mid), key);
            for (n, text) in name.iter().enumerate() {
                self.says((left + key + gap, mid + n as f32 * em * LINE), text, &l.letters, Side::Left, 0.);
            }
            if is_row {
                left += long_of(self, name, &l.letters) + key + gap + em;
            } else if column + 1 == columns {
                top += rows[row] + spare;
            }
        }
        if l.over {
            return;
        }
        let far = em * 0.5;
        match l.side {
            Edge::Left => free[0] = free[0].max(x + room + far),
            Edge::Right | Edge::Corner => free[2] = free[2].min(x - far),
            Edge::Top => free[1] = free[1].max(y + high + far * 0.5),
            Edge::Bottom => free[3] = free[3].min(y - far * 0.5),
        }
    }

    /// The small sign beside a name.
    fn key(&mut self, i: usize, by_group: bool, (x, y): (f32, f32), key: f32) {
        let d = self.d;
        let (k, nth) = if by_group { (0, Some(i)) } else { (i, None) };
        let Some(worn) = d.worn.get(k) else { return };
        let kind = self.c.series.get(k).map_or(Kind::Bars, |s| s.kind);
        if matches!(kind, Kind::Line | Kind::Web | Kind::Dots) && (worn.line.is_some() || worn.mark.is_some()) {
            if let Some(l) = &worn.line {
                self.line(segment((x, y), (x + key, y)), l);
            }
            if let Some(m) = &worn.mark {
                self.mark((x + key / 2., y), m);
            }
            return;
        }
        let r = key.min(9.) / 2.;
        let frame = nth.and_then(|n| worn.parts.iter().find(|p| p.0 == n)).map_or(&worn.frame, |p| &p.1).clone();
        self.frame(&rect((x + key / 2. - r, y - r), (x + key / 2. + r, y + r)), &frame);
    }

    /// A bar with a top and a side.
    fn block(&mut self, p: (f32, f32), q: (f32, f32), back: (f32, f32), frame: &Frame<C>) {
        // It stands in the middle of the floor.
        let (off, to) = ((back.0 * 0.19, back.1 * 0.19), (back.0 * 0.62, back.1 * 0.62));
        let (l, r) = (p.0.min(q.0) + off.0, p.0.max(q.0) + off.0);
        let (t, b) = (p.1.min(q.1) + off.1, p.1.max(q.1) + off.1);
        let top = many(&[(l, t), (l + to.0, t + to.1), (r + to.0, t + to.1), (r, t)]);
        let side = many(&[(r, t), (r + to.0, t + to.1), (r + to.0, b + to.1), (r, b)]);
        for (steps, dark) in [(top, 0.12), (side, 0.28)] {
            self.frame(&steps, frame);
            self.out.pieces.push(Piece::Shade(steps, dark));
        }
        self.frame(&rect((l, t), (r, b)), frame);
    }

    fn mark(&mut self, (x, y): (f32, f32), m: &Mark<C>) {
        let r = m.size / 2.;
        let k = r * HALF;
        let steps = match m.sign {
            Sign::Round => dot(x, y, r),
            Sign::Square => rect((x - r * 0.9, y - r * 0.9), (x + r * 0.9, y + r * 0.9)),
            Sign::Diamond => many(&[(x, y - r), (x + r, y), (x, y + r), (x - r, y)]),
            Sign::Triangle => many(&[(x, y - r), (x + r, y + r * 0.9), (x - r, y + r * 0.9)]),
            Sign::Dash => rect((x - r, y - r * 0.25), (x + r, y + r * 0.25)),
            Sign::Cross | Sign::Plus | Sign::Star => {
                let mut s = vec![];
                if m.sign != Sign::Plus {
                    s.extend(segment((x - r + k * 0.2, y - r + k * 0.2), (x + r - k * 0.2, y + r - k * 0.2)));
                    s.extend(segment((x + r - k * 0.2, y - r + k * 0.2), (x - r + k * 0.2, y + r - k * 0.2)));
                }
                if m.sign != Sign::Cross {
                    s.extend(segment((x, y - r), (x, y + r)));
                    if m.sign == Sign::Plus {
                        s.extend(segment((x - r, y), (x + r, y)));
                    }
                }
                let edge = m.frame.edge.clone().or_else(|| Some(Stroke { dash: vec![], ink: m.frame.fill.clone()?, wide: 1. }));
                if let Some(e) = edge {
                    self.line(s, &e);
                }
                return;
            }
        };
        self.frame(&steps, &m.frame);
    }

    fn worn(&self, k: usize, i: usize) -> Frame<C> {
        let Some(w) = self.d.worn.get(k) else { return Frame::default() };
        w.parts.iter().find(|p| p.0 == i).map_or(&w.frame, |p| &p.1).clone()
    }

    /// What stands beside one of them, and how.
    fn label(&self, k: usize, i: usize, value: f64, all: f64) -> Option<(Vec<String>, Says<C>)> {
        let w = self.d.worn.get(k)?;
        let s = match w.own.iter().find(|o| o.0 == i) {
            Some((_, s)) => s.as_ref(),
            None => w.says.as_ref(),
        }?;
        let is_share = |c: &Option<String>| c.as_ref().is_some_and(|c| c.contains('%'));
        let field = |n: usize| match n {
            0 => (self.t.write)(if s.share && is_share(&s.code) { None } else { s.code.as_deref() }, value),
            1 => self.c.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string()),
            2 => self.c.series[k].name.clone(),
            _ => (self.t.write)(Some(if is_share(&s.code) { s.code.as_deref().unwrap_or("0%") } else { "0%" }), value / all.max(1e-300)),
        };
        if let Some(t) = &s.text {
            let mut t = t.clone();
            for (n, sign) in FIELDS.into_iter().enumerate().filter(|f| s.text.as_ref().is_some_and(|t| t.contains(f.1))) {
                t = t.replace(sign, &field(n));
            }
            return Some((t.lines().map(str::to_owned).collect(), s.clone()));
        }
        let made: Vec<String> = [(s.series, 2), (s.group, 1), (s.value, 0), (s.share, 3)].into_iter().filter(|f| f.0).map(|f| field(f.1)).collect();
        if made.iter().all(String::is_empty) {
            return None;
        }
        Some((made.join(&s.between).lines().map(str::to_owned).collect(), s.clone()))
    }

    /// Lines of words about a place, moved as somebody moved them.
    fn lines(&mut self, (x, y): (f32, f32), text: &[String], s: &Says<C>, side: Side) {
        let line = s.letters.size * LINE;
        let (x, y) = (x + s.by.0 * self.size.0, y + s.by.1 * self.size.1);
        for (n, t) in text.iter().enumerate() {
            self.says((x, y + (n as f32 - (text.len() - 1) as f32 / 2.) * line), t, &s.letters, side, 0.);
        }
    }

    fn square(&mut self, free: [f32; 4]) {
        let (c, d, t) = (self.c, self.d, self.t);
        let (w, h) = self.size;
        let is_cloud = c.series.iter().all(|s| s.kind == Kind::Dots);
        let lies = c.lies && !is_cloud;
        let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0).max(if is_cloud { 0 } else { c.labels.len() });
        if n == 0 || free[2] - free[0] < 8. || free[3] - free[1] < 8. {
            return;
        }
        let mut all = parts(c, n);
        if c.stack == Stack::Whole {
            for (k, p) in all.iter_mut().enumerate() {
                if matches!(c.series[k].kind, Kind::Bars | Kind::Area | Kind::Line) {
                    p.iter_mut().flatten().for_each(|v| *v = (v.0 / 100., v.1 / 100.));
                }
            }
        }
        let usual = || -> Option<&Axis<C>> { d.axes.iter().flatten().next() };
        let Some(any) = usual() else { return };
        let (groups, values) = (d.axes[0].as_ref().unwrap_or(any), d.axes[1].as_ref().unwrap_or(any));
        let second = d.axes[3].as_ref();
        let ends = |is_second: bool| {
            let own = || {
                let own = c.series.iter().zip(&all).filter(move |(s, _)| s.second == is_second);
                own.flat_map(|(_, p)| p.iter().flatten().flat_map(|v| [v.0, v.1]))
            };
            // Where a bar begins says nothing, unless it lies on another.
            let own: Vec<f64> = own().filter(|v| *v != 0.).collect();
            let has_zero = own.is_empty();
            let (a, b) = (own.iter().copied().fold(f64::INFINITY, f64::min), own.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            if has_zero { (0., 0.) } else { (a, b) }
        };
        let place = |b: [f32; 4]| Field { b, back: (groups.back, values.back), lies };
        let lines_in =
            |a: &Axis<C>, b: [f32; 4]| if lies { b[2] / (a.letters.size * 3.4).max(8.) } else { b[3] / (a.letters.size * 2.1).max(8.) }.min(12.);
        let has_first = c.series.iter().any(|s| !s.second);
        let scales = |b: [f32; 4]| {
            let (a, z) = ends(!has_first);
            let mut first = Scale::new(a, z, values, lines_in(values, b));
            // Nothing is more than all of it.
            if c.stack == Stack::Whole && values.to.is_none() && values.log.is_none() && c.series.iter().any(|s| !s.second && s.kind != Kind::Dots) {
                first.to = first.to.min(1.);
            }
            let second = second.filter(|_| has_first && c.series.iter().any(|s| s.second)).map(|x| {
                let (a, z) = ends(true);
                Scale::new(a, z, x, lines_in(x, b))
            });
            (first, second)
        };
        let along = |b: [f32; 4]| {
            is_cloud.then(|| {
                let given = c.series.iter().flat_map(|s| s.along.iter().flatten().copied());
                let xs: Vec<f64> = given.chain(c.series.iter().any(|s| s.along.iter().all(Option::is_none)).then_some(n as f64)).collect();
                let xs = || xs.iter().copied();
                Scale::new(
                    xs().fold(f64::INFINITY, f64::min),
                    xs().fold(f64::NEG_INFINITY, f64::max),
                    groups,
                    b[2] / (groups.letters.size * 3.4).max(8.),
                )
            })
        };
        let widest = |s: &Scale, a: &Axis<C>| s.marks().iter().map(|m| self.wide(&(t.write)(a.code.as_deref(), *m), &a.letters)).fold(0., f32::max);
        let shown = |a: &Axis<C>| !a.gone && a.labels != Labels::None;
        let titled = |a: &Axis<C>| a.title.as_ref().filter(|t| !t.over).map_or(0., |t| t.letters.size * LINE * t.lines.len() as f32 + 6.);

        // The room of the data themselves
        let names: Vec<String> =
            if is_cloud { vec![] } else { (0..n).map(|i| c.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string())).collect() };
        let inner = match d.place {
            Some(([x, y, pw, ph], true)) => [x * w, y * h, pw * w, ph * h],
            _ => {
                let mut b = match d.place {
                    Some(([x, y, pw, ph], _)) => [x * w, y * h, pw * w, ph * h],
                    None => [free[0] + 2., free[1] + 4., free[2] - free[0] - 6., free[3] - free[1] - 6.],
                };
                let (one, two) = scales(b);
                let mut beside = [0f32; 4];
                // Labels at nothing need no room below, unless nothing is where the axis begins.
                let is_inside = |a: &Axis<C>, s: &Scale| a.labels == Labels::Next && a.cross == Cross::Zero && s.from < 0. && s.to > 0.;
                let value_side = |a: &Axis<C>, is_second: bool| {
                    (a.cross == Cross::Most) ^ groups.back ^ (is_second && a.cross != Cross::Most && a.cross != Cross::Least)
                };
                for (a, s, is_second) in [(Some(values), Some(one), false), (second, two, true)] {
                    let (Some(a), Some(s)) = (a, s) else { continue };
                    let deep = if lies { a.letters.size * LINE + 4. } else { widest(&s, a) + 6. };
                    let deep = if shown(a) { deep } else { 0. } + if a.gone { 0. } else { titled(a) };
                    let far = value_side(a, is_second) ^ (a.labels == Labels::High);
                    let k = if lies {
                        if far { 1 } else { 3 }
                    } else if far {
                        2
                    } else {
                        0
                    };
                    beside[k] += deep;
                    // Half of a number stands over the edge.
                    if lies && shown(a) {
                        beside[2] = beside[2].max(widest(&s, a) / 2. - 2.);
                    } else if shown(a) {
                        beside[1] = beside[1].max(a.letters.size * 0.45);
                    }
                }
                if !groups.gone {
                    beside[if lies { 0 } else { 3 }] += titled(groups);
                }
                if shown(groups) && !is_inside(groups, &one) {
                    let far = (groups.cross == Cross::Most) ^ values.back ^ (groups.labels == Labels::High);
                    let deep = if is_cloud {
                        groups.letters.size * LINE + 4.
                    } else if lies {
                        names
                            .iter()
                            .flat_map(|l| self.fold(l, b[2] * 0.3, &groups.letters))
                            .map(|l| self.wide(&l, &groups.letters))
                            .fold(0., f32::max)
                            .min(b[2] * 0.42)
                            + 6.
                    } else {
                        self.under(&names, (b[2] - beside[0] - beside[2]) / n as f32, b[3] * 0.4, groups).1 + 4.
                    } + d.levels.len() as f32 * groups.letters.size * OVER;
                    beside[if lies {
                        if far { 2 } else { 0 }
                    } else if far {
                        1
                    } else {
                        3
                    }] += deep;
                }
                b[0] += beside[0];
                b[1] += beside[1];
                b[2] = (b[2] - beside[0] - beside[2]).max(6.);
                b[3] = (b[3] - beside[1] - beside[3]).max(6.);
                b
            }
        };
        // A third side goes to the right and up, and takes its room from the others.
        let is_deep = d.deep.filter(|_| c.series.iter().all(|s| s.kind == Kind::Bars));
        let (mut inner, mut back) = (inner, (0f32, 0f32));
        if let Some((up, aside)) = is_deep {
            let slots = if c.stack == Stack::Beside { c.series.len() } else { 1 } as f32;
            let thick = if lies { inner[3] } else { inner[2] } / n as f32 / (slots + d.gap);
            let far = thick.min(inner[2].min(inner[3]) * 0.2) * 1.6;
            back = (far * aside.to_radians().sin().clamp(0.1, 0.6), -far * up.to_radians().sin().clamp(0.1, 0.6));
            inner = [inner[0], inner[1] - back.1, inner[2] - back.0, inner[3] + back.1];
        }
        let f = place(inner);
        let [l, u, pw, ph] = inner;
        let (one, two) = scales(inner);
        let x_scale = along(inner);
        self.frame(&rect((l + back.0, u + back.1), (l + pw + back.0, u + ph + back.1)), &d.plot);
        let behind = |p: (f32, f32)| (p.0 + back.0, p.1 + back.1);

        // Lines behind all
        if let Some(g) = values.grid.as_ref() {
            for m in one.marks() {
                let v = one.part(m);
                let (from, to) = (f.at(0., v), f.at(1., v));
                self.line(segment(behind(from), behind(to)), g);
                if is_deep.is_some() {
                    self.line(segment(from, behind(from)), g);
                }
            }
        }
        let is_on_marks = !d.between && !is_cloud && !c.series.iter().any(|s| s.kind == Kind::Bars) && n > 1;
        let step = if is_on_marks { 1. / (n - 1) as f32 } else { 1. / n as f32 };
        let group = |i: usize| if is_on_marks { i as f32 * step } else { (i as f32 + 0.5) * step };
        if let Some(g) = groups.grid.as_ref() {
            let all: Vec<f32> = match &x_scale {
                Some(x) => x.marks().iter().map(|m| x.part(*m)).collect(),
                None => (0..=if is_on_marks { n - 1 } else { n }).map(|i| i as f32 * step).collect(),
            };
            for a in all {
                self.line(segment(f.at(a, 0.), f.at(a, 1.)), g);
            }
        }

        // What it is all about
        let of = |k: usize| if c.series[k].second { two.unwrap_or(one) } else { one };
        let base = |s: &Scale| s.part(if s.log.is_some() { s.from } else { 0f64.clamp(s.from, s.to) });
        let spot = |k: usize, i: usize| -> Option<(f32, f32)> {
            let v = of(k).part(all[k][i]?.1);
            let a = match &x_scale {
                Some(x) => x.part(
                    c.series[k].along.get(i).copied().flatten().or_else(|| c.series[k].along.iter().all(Option::is_none).then_some(i as f64 + 1.))?,
                ),
                None => group(i),
            };
            Some(f.at(a, v))
        };
        for (k, s) in c.series.iter().enumerate().filter(|s| s.1.kind == Kind::Area) {
            let own = of(k);
            let up: Vec<_> = all[k].iter().enumerate().map(|(i, v)| f.at(group(i), own.part(v.map_or(0., |v| v.1)).clamp(0., 1.))).collect();
            let down: Vec<_> = all[k].iter().enumerate().rev().map(|(i, v)| f.at(group(i), own.part(v.map_or(0., |v| v.0)).clamp(0., 1.))).collect();
            let mut steps = line(&up, s.smooth);
            steps.extend(down.iter().map(|q| Step::Line(q.0, q.1)));
            steps.push(Step::Close);
            let frame = self.worn(k, usize::MAX);
            self.frame(&steps, &frame);
        }
        let mut later: Vec<Later<C>> = vec![];
        for is_second in [false, true] {
            let bars: Vec<usize> = (0..c.series.len()).filter(|k| c.series[*k].kind == Kind::Bars && c.series[*k].second == is_second).collect();
            if bars.is_empty() {
                continue;
            }
            let slots = if c.stack == Stack::Beside { bars.len() } else { 1 } as f32;
            let over = if c.stack == Stack::Beside { d.overlap.clamp(-1., 1.) } else { 0. };
            let thick = f.long() * step / (slots - (slots - 1.) * over + d.gap);
            for (nth, k) in bars.iter().copied().enumerate() {
                let own = of(k);
                let slot = if c.stack == Stack::Beside { nth as f32 } else { 0. };
                let from_edge = thick * (d.gap / 2. + slot * (1. - over));
                for (i, v) in all[k].iter().enumerate() {
                    let Some((from, to)) = *v else { continue };
                    let a = i as f32 * step + from_edge / f.long();
                    let b = a + thick / f.long();
                    let foot = if c.stack == Stack::Beside { base(&own) } else { own.part(from).clamp(0., 1.) };
                    let head = own.part(to).clamp(0., 1.);
                    let (p, q) = (f.at(a, foot), f.at(b, head));
                    let frame = self.worn(k, i);
                    if is_deep.is_some() {
                        self.block(p, q, back, &frame);
                    } else {
                        self.frame(&rect(p, q), &frame);
                    }
                    let area = [p.0.min(q.0), p.1.min(q.1), (p.0 - q.0).abs(), (p.1 - q.1).abs()];
                    let tip = f.at(f32::midpoint(a, b), head);
                    self.out.hits.push(Hit { area, at: tip, nth: i, series: k });
                    let Some((text, s)) = self.label(k, i, c.series[k].values[i].unwrap_or(0.), 1.) else { continue };
                    let em = s.letters.size;
                    let half = text.len() as f32 * em * LINE / 2.;
                    let long = text.iter().map(|t| self.wide(t, &s.letters)).fold(0., f32::max) / 2.;
                    let spot = match s.spot {
                        Spot::Best | Spot::Above | Spot::Below | Spot::Left | Spot::Right if c.stack == Stack::Beside => Spot::Outside,
                        Spot::Outside if c.stack != Stack::Beside => Spot::Inside,
                        Spot::Best => Spot::Middle,
                        s => s,
                    };
                    let foot = f.at(f32::midpoint(a, b), foot);
                    // From the foot to the head, as a way on the page.
                    let way = if lies {
                        (if (to < 0.) ^ values.back { -1. } else { 1. }, 0.)
                    } else {
                        (0., if (to < 0.) ^ values.back { 1. } else { -1. })
                    };
                    let far = if lies { long + em * 0.35 } else { half + em * 0.1 };
                    let at = match spot {
                        Spot::Outside => (tip.0 + way.0 * far, tip.1 + way.1 * far),
                        Spot::Inside => (tip.0 - way.0 * far, tip.1 - way.1 * far),
                        Spot::Foot => (foot.0 + way.0 * far, foot.1 + way.1 * far),
                        _ => (f32::midpoint(tip.0, foot.0), f32::midpoint(tip.1, foot.1)),
                    };
                    later.push((text, s, at, Side::Middle));
                }
            }
        }
        // Days: from the highest to the lowest, and from the first to the last
        let of_days: Vec<usize> = (0..c.series.len()).filter(|k| matches!(c.series[*k].kind, Kind::Line | Kind::Range)).collect();
        if d.high_low.is_some() || d.up_down.is_some() {
            let of_day = |i: usize| -> Vec<f32> { of_days.iter().filter_map(|k| Some(of(*k).part(all[*k][i]?.1))).collect() };
            for i in 0..n {
                let own = of_day(i);
                let (Some(first), Some(last)) = (own.first(), own.last()) else { continue };
                let (low, high) = (own.iter().copied().fold(f32::MAX, f32::min), own.iter().copied().fold(f32::MIN, f32::max));
                if let Some(s) = &d.high_low {
                    self.line(segment(f.at(group(i), low), f.at(group(i), high)), s);
                }
                if let Some((up, down, gap)) = &d.up_down {
                    let half = step / (1. + gap) / 2.;
                    self.frame(&rect(f.at(group(i) - half, *first), f.at(group(i) + half, *last)), if last >= first { up } else { down });
                }
            }
        }
        // The largest bubble is a quarter as wide as the data have room.
        let largest = d.worn.iter().flat_map(|w| w.sizes.iter().flatten().copied()).fold(0., f64::max);
        let widest_dot = pw.min(ph) * 0.25 * d.bubble;
        for (k, s) in c.series.iter().enumerate().filter(|s| matches!(s.1.kind, Kind::Line | Kind::Dots | Kind::Range)) {
            let Some(worn) = d.worn.get(k) else { continue };
            let points: Vec<Option<(f32, f32)>> = (0..n.min(s.values.len())).map(|i| spot(k, i)).collect();
            if let Some(l) = worn.line.as_ref() {
                for run in points.split(Option::is_none).filter(|r| r.len() > 1) {
                    let run: Vec<(f32, f32)> = run.iter().flatten().copied().collect();
                    self.line(line(&run, worn.smooth && run.windows(2).all(|w| w[1].0 > w[0].0)), l);
                }
            }
            for (i, q) in points.iter().enumerate().filter_map(|(i, q)| Some((i, (*q)?))) {
                let mut r = worn.mark.as_ref().map_or(2., |m| m.size / 2.);
                if let Some(v) = worn.sizes.get(i).copied().flatten().filter(|_| largest > 0.) {
                    r = ((v.abs() / largest).sqrt() as f32) * widest_dot / 2.;
                    let frame = self.worn(k, i);
                    self.frame(&dot(q.0, q.1, r), &frame);
                } else if let Some(m) = &worn.mark {
                    let own = worn.parts.iter().find(|p| p.0 == i).map(|p| Mark { frame: p.1.clone(), ..m.clone() });
                    self.mark(q, &own.unwrap_or_else(|| m.clone()));
                }
                let reach = r.max(6.);
                self.out.hits.push(Hit { area: [q.0 - reach, q.1 - reach, 2. * reach, 2. * reach], at: q, nth: i, series: k });
                let Some((text, s)) = self.label(k, i, c.series[k].values[i].unwrap_or(0.), 1.) else { continue };
                let em = s.letters.size;
                let high = text.len() as f32 * em * LINE / 2. + r;
                let is_round = !worn.sizes.is_empty();
                later.push(match s.spot {
                    Spot::Above | Spot::Outside => (text, s, (q.0, q.1 - high), Side::Middle),
                    Spot::Below => (text, s, (q.0, q.1 + high), Side::Middle),
                    Spot::Left => (text, s, (q.0 - r - em * 0.3, q.1), Side::Right),
                    Spot::Middle | Spot::Inside | Spot::Foot => (text, s, q, Side::Middle),
                    Spot::Best if is_round => (text, s, q, Side::Middle),
                    Spot::Best | Spot::Right => (text, s, (q.0 + r + em * 0.3, q.1), Side::Left),
                });
            }
        }

        // The axes over it, with what stands beside them
        let cross = |a: Cross, s: &Scale| match a {
            Cross::Zero => base(s),
            Cross::Least => 0.,
            Cross::Most => 1.,
            Cross::At(v) => s.part(v).clamp(0., 1.),
        };
        let level = cross(groups.cross, &one);
        for (a, s, is_second) in [(Some(values), Some(one), false), (second, two, true)] {
            let (Some(a), Some(s)) = (a, s) else { continue };
            if a.gone {
                continue;
            }
            let at = match (a.cross, &x_scale) {
                (Cross::Most, _) => 1.,
                (Cross::Least, _) => 0.,
                (_, _) if is_second => 1.,
                (Cross::Zero, Some(x)) => base(x),
                (Cross::At(v), Some(x)) => x.part(v).clamp(0., 1.),
                (Cross::At(v), None) => ((v as f32 - 1.) * step).clamp(0., 1.),
                (Cross::Zero, None) => 0.,
            };
            self.axis(a, f, at, true, &s.marks().iter().map(|m| (s.part(*m), (t.write)(a.code.as_deref(), *m))).collect::<Vec<_>>());
        }
        if !groups.gone {
            if let Some(x) = &x_scale {
                let marks: Vec<_> = x.marks().iter().map(|m| (x.part(*m), (t.write)(groups.code.as_deref(), *m))).collect();
                self.axis(groups, f, level, false, &marks);
            } else {
                self.groups(groups, f, level, &names, (step, is_on_marks), if d.place.is_some_and(|p| p.1) { None } else { Some(free) });
            }
        }
        for (text, s, at, side) in later {
            self.lines(at, &text, &s, side);
        }
        self.axis_titles(f, [groups, values], second.filter(|_| two.is_some()), free);
    }

    /// A line with numbers along it. It stands across the other at `at`.
    fn axis(&mut self, a: &Axis<C>, f: Field, at: f32, is_values: bool, marks: &[(f32, String)]) {
        let place = |x: f32, along: f32| if is_values { f.at(x, along) } else { f.at(along, x) };
        if let Some(s) = &a.line {
            self.line(segment(place(at, 0.), place(at, 1.)), s);
        }
        let side_of = |x: f32| {
            let (p, m) = (place(x, 0.5), place(0.5, 0.5));
            let is_up = is_values != f.lies;
            // Out of the data: to the left or the right, or up or down.
            if is_up { (if p.0 > m.0 + 0.5 { 1. } else { -1. }, 0.) } else { (0., if p.1 < m.1 - 0.5 { -1. } else { 1. }) }
        };
        let out = side_of(at);
        if let (Some(s), (inside, outside)) = (&a.line, a.ticks)
            && (inside || outside)
        {
            for (v, _) in marks {
                let p = place(at, *v);
                let (i, o) = (if inside { 3. } else { 0. }, if outside { 3. } else { 0. });
                self.line(segment((p.0 - out.0 * i, p.1 - out.1 * i), (p.0 + out.0 * o, p.1 + out.1 * o)), s);
            }
        }
        let x = match a.labels {
            Labels::None => return,
            Labels::Next => at,
            Labels::Low => 0.,
            Labels::High => 1.,
        };
        let out = side_of(x);
        let em = a.letters.size;
        for (v, text) in marks {
            let p = place(x, *v);
            if out.0 != 0. {
                self.says((p.0 + out.0 * 5., p.1), text, &a.letters, if out.0 < 0. { Side::Right } else { Side::Left }, 0.);
            } else {
                self.says((p.0, p.1 + out.1 * (em * 0.6 + 4.)), text, &a.letters, Side::Middle, 0.);
            }
        }
    }

    /// The names under the groups: how they are turned, how deep they are, and how many are left out.
    fn under(&self, names: &[String], band: f32, room: f32, a: &Axis<C>) -> (f32, f32, usize) {
        let em = a.letters.size;
        let longest = names.iter().map(|l| self.wide(l, &a.letters)).fold(0., f32::max);
        let is_even = |every: usize| names.iter().step_by(every).all(|l| self.wide(l, &a.letters) <= band * every as f32 - em * 0.2);
        let lying = |every: usize| {
            let rows = names.iter().step_by(every).map(|l| self.fold(l, band * every as f32 - em * 0.2, &a.letters).len()).max().unwrap_or(1);
            (0., rows as f32 * em * LINE, every)
        };
        if let Some(angle) = a.angle {
            let (sin, cos) = angle.to_radians().sin_cos();
            let every = a.every.unwrap_or_else(|| ((em * 1.05 / (band * sin.abs().max(0.2))).ceil() as usize).max(1));
            if angle.abs() < 1. {
                let every = a.every.unwrap_or_else(|| (1..names.len()).find(|e| is_even(*e)).unwrap_or(1));
                return lying(every);
            }
            return (angle, (longest * sin.abs() + em * cos.abs()).min(room), every);
        }
        let every = a.every.unwrap_or(1);
        // A word is not cut in two, so that it has to fit.
        let words = names.iter().step_by(every).flat_map(|l| pieces(l)).map(|p| self.wide(p.trim_end(), &a.letters)).fold(0., f32::max);
        let made = lying(every);
        if is_even(every) || words <= band * every as f32 && made.1 <= room.min(em * LINE * 5.) {
            return made;
        }
        if band * every as f32 >= em * 1.5 {
            return (-45., ((longest + em) * 0.707).min(room), every);
        }
        let every = a.every.unwrap_or_else(|| ((em * 1.05 / band).ceil() as usize).max(1));
        (-90., longest.min(room), every)
    }

    fn groups(&mut self, a: &Axis<C>, f: Field, level: f32, names: &[String], (step, on_marks): (f32, bool), free: Option<[f32; 4]>) {
        if let Some(s) = &a.line {
            self.line(segment(f.at(0., level), f.at(1., level)), s);
        }
        let (inside, outside) = a.ticks;
        let n = names.len();
        let is_far = |v: f32| (v > 0.999) ^ f.back.1;
        let way = |v: f32| if f.lies { (if is_far(v) { 1. } else { -1. }, 0.) } else { (0., if is_far(v) { -1. } else { 1. }) };
        if let Some(s) = a.line.as_ref().filter(|_| (inside || outside) && n <= 300) {
            let out = way(level);
            for i in 0..=if on_marks { n - 1 } else { n } {
                let p = f.at(i as f32 * step, level);
                let (i, o) = (if inside { 3. } else { 0. }, if outside { 3. } else { 0. });
                self.line(segment((p.0 - out.0 * i, p.1 - out.1 * i), (p.0 + out.0 * o, p.1 + out.1 * o)), s);
            }
        }
        let v = match a.labels {
            Labels::None => return,
            Labels::Next => level,
            Labels::Low => 0.,
            Labels::High => 1.,
        };
        let out = way(v);
        let em = a.letters.size;
        let band = f.long() * step;
        let near = if f.lies {
            names.iter().map(|n| self.wide(n, &a.letters)).fold(0., f32::max).min(self.size.0 * 0.3) + 6.
        } else {
            self.under(names, band, self.size.1 * 0.45, a).1 + 4.
        };
        for (k, names) in self.d.levels.clone().iter().enumerate() {
            let (from, to) = (near + k as f32 * em * OVER, near + (k as f32 + 1.) * em * OVER);
            for (i, (first, name)) in names.iter().enumerate() {
                let last = names.get(i + 1).map_or(n, |n| n.0);
                let (p, q) = (f.at(*first as f32 * step, v), f.at(last as f32 * step, v));
                let m = (f32::midpoint(p.0, q.0) + out.0 * f32::midpoint(from, to), f32::midpoint(p.1, q.1) + out.1 * f32::midpoint(from, to));
                let room = (q.0 - p.0).abs() + (q.1 - p.1).abs();
                let name = self.cut(name, room, &a.letters);
                self.says(m, name, &a.letters, Side::Middle, if f.lies { -90. } else { 0. });
                if let Some(s) = &a.line {
                    for p in [p, q] {
                        self.line(segment(p, (p.0 + out.0 * to, p.1 + out.1 * to)), s);
                    }
                }
            }
        }
        let middle = |i: usize| f.at(if on_marks { i as f32 * step } else { (i as f32 + 0.5) * step }, v);
        if f.lies {
            let every = a.every.unwrap_or_else(|| ((em * 1.05 / band).ceil() as usize).max(1));
            let p = middle(0);
            let room = if out.0 < 0. { p.0 - free.map_or(2., |f| f[0]) } else { free.map_or(self.size.0 - 2., |f| f[2]) - p.0 };
            let room = (room - 4. - self.d.levels.len() as f32 * em * OVER).max(em * 2.);
            for (i, name) in names.iter().enumerate().step_by(every) {
                let p = middle(i);
                let lines = self.fold(name, room, &a.letters);
                let most = ((band * every as f32 / (em * LINE)) as usize).max(1);
                let lines: Vec<String> = if lines.len() > most { vec![self.cut(name, room, &a.letters)] } else { lines };
                let mid = (lines.len() - 1) as f32 / 2.;
                for (k, l) in lines.iter().enumerate() {
                    let side = if out.0 < 0. { Side::Right } else { Side::Left };
                    self.says((p.0 + out.0 * 5., p.1 + (k as f32 - mid) * em * LINE), l, &a.letters, side, 0.);
                }
            }
            return;
        }
        let room = self.size.1 * 0.45;
        let (angle, _, every) = self.under(names, band, room, a);
        for (i, name) in names.iter().enumerate().step_by(every.max(1)) {
            let p = middle(i);
            if angle == 0. {
                let lines = self.fold(name, band * every as f32 - em * 0.2, &a.letters);
                let first = if out.1 > 0. { p.1 + em * 0.6 + 4. } else { p.1 - em * 0.6 - 4. - (lines.len() - 1) as f32 * em * LINE };
                for (k, l) in lines.iter().enumerate() {
                    self.says((p.0, first + k as f32 * em * LINE), l, &a.letters, Side::Middle, 0.);
                }
                continue;
            }
            let text = self.cut(name, room / angle.to_radians().sin().abs().max(0.3), &a.letters);
            // Turned against the clock, the end of the name is at its group.
            let side = if (angle < 0.) == (out.1 > 0.) { Side::Right } else { Side::Left };
            self.says((p.0, p.1 + out.1 * (4. + em * 0.4 * angle.to_radians().cos())), text, &a.letters, side, angle);
        }
    }

    fn axis_titles(&mut self, f: Field, [groups, values]: [&Axis<C>; 2], second: Option<&Axis<C>>, free: [f32; 4]) {
        let (w, h) = self.size;
        let [l, u, pw, ph] = f.b;
        for (a, is_values, is_second) in [(Some(groups), false, false), (Some(values), true, false), (second, true, true)] {
            let Some((a, t)) = a.and_then(|a| Some((a, a.title.clone()?))).filter(|x| !x.0.gone) else { continue };
            let is_up = is_values != f.lies;
            let line = t.letters.size * LINE;
            let deep = line * t.lines.len() as f32;
            let long = t.lines.iter().map(|x| self.wide(x, &t.letters)).fold(0., f32::max);
            let (sin, cos) = t.angle.to_radians().sin_cos();
            let far = is_second || a.cross == Cross::Most;
            let (x, y) = match t.at {
                Some((x, y)) => {
                    let (bw, bh) = (long * cos.abs() + deep * sin.abs(), long * sin.abs() + deep * cos.abs());
                    (x * w + 3. + bw / 2., y * h + 3. + bh / 2.)
                }
                None if is_up => {
                    let half = if sin.abs() > 0.5 { deep } else { long } / 2.;
                    (if far { free[2] - half - 2. } else { free[0] + half + 2. }, u + ph / 2.)
                }
                None => (l + pw / 2., if far { free[1] + deep / 2. } else { free[3] - deep / 2. - 1. }),
            };
            for (k, text) in t.lines.iter().enumerate() {
                let by = (k as f32 - (t.lines.len() - 1) as f32 / 2.) * line;
                self.says((x - by * sin, y + by * cos), text, &t.letters, Side::Middle, t.angle);
            }
        }
    }

    fn pie(&mut self, free: [f32; 4]) {
        let (c, d) = (self.c, self.d);
        let (w, h) = self.size;
        let b = match d.place {
            Some(([x, y, pw, ph], _)) => [x * w, y * h, pw * w, ph * h],
            None => [free[0], free[1], free[2] - free[0], free[3] - free[1]],
        };
        let rings = c.series.len();
        let hole = d.hole.clamp(0., 0.95);
        // Words outside need room of their own.
        let mut room = 0f32;
        for (k, s) in c.series.iter().enumerate() {
            let all: f64 = s.values.iter().flatten().map(|v| v.abs()).sum();
            for (i, v) in s.values.iter().enumerate() {
                let Some((text, s)) = v.and_then(|v| self.label(k, i, v, all)) else { continue };
                if s.spot == Spot::Outside && hole == 0. {
                    room = room.max(text.len() as f32 * s.letters.size * LINE);
                }
            }
        }
        let most = d.worn.iter().flat_map(|w| w.outs.iter().map(|o| o.1).chain([w.out])).fold(0., f32::max);
        let room = if matches!(d.place, Some((_, true))) { 0. } else { room };
        // One that lies is as wide as before, and less high.
        let lean = d.deep.filter(|_| hole == 0.).map_or(1., |d| (d.0.clamp(12., 90.)).to_radians().sin().max(0.3));
        let thick = if lean < 1. { 0.22 * (1. - lean * lean).sqrt() } else { 0. };
        let half = (b[2] / 2. - room).min((b[3] / 2. - room) / (lean + thick / 2.)).max(4.);
        let r = half / (1. + most);
        let thick = thick * r;
        let centre = (b[0] + b[2] / 2., b[1] + b[3] / 2. - thick / 2.);
        let laid = |p: (f32, f32)| (p.0, centre.1 + (p.1 - centre.1) * lean);
        let lay = |steps: Vec<Step>, down: f32| -> Vec<Step> {
            let to = |x: f32, y: f32| (x, centre.1 + (y - centre.1) * lean + down);
            let all = steps.into_iter().map(|s| match s {
                Step::Go(x, y) => Step::Go(to(x, y).0, to(x, y).1),
                Step::Line(x, y) => Step::Line(to(x, y).0, to(x, y).1),
                Step::Curve([a, b, c, d, e, f]) => Step::Curve([a, to(a, b).1, c, to(c, d).1, e, to(e, f).1]),
                Step::Close => Step::Close,
            });
            all.collect()
        };
        let mut tops = vec![];
        let mut later = vec![];
        for (k, s) in c.series.iter().enumerate() {
            let all: f64 = s.values.iter().flatten().map(|v| v.abs()).sum();
            if all <= 0. {
                continue;
            }
            // The first ring is the innermost.
            let deep = r * (1. - hole) / rings as f32;
            let (inner, outer) = if hole > 0. { (r * hole + deep * k as f32, r * hole + deep * (k + 1) as f32) } else { (0., r) };
            if hole == 0. && k > 0 {
                break;
            }
            let mut from = d.starts.to_radians() - PI / 2.;
            for (i, v) in s.values.iter().enumerate() {
                let Some(v) = v.map(f64::abs).filter(|v| *v > 0.) else { continue };
                let to = from + (v / all) as f32 * TAU;
                let mid = f32::midpoint(from, to);
                let worn = d.worn.get(k);
                let out = worn.map_or(0., |w| w.outs.iter().find(|o| o.0 == i).map_or(w.out, |o| o.1)) * outer;
                let m = (centre.0 + out * mid.cos(), centre.1 + out * mid.sin());
                let at = |a: f32, r: f32| (m.0 + r * a.cos(), m.1 + r * a.sin());
                let p = at(from, outer);
                let mut steps = vec![Step::Go(p.0, p.1)];
                arc(m, outer, from, to, &mut steps);
                let is_whole = to - from > TAU - 1e-3;
                if inner > 0. {
                    let q = at(to, inner);
                    steps.push(if is_whole { Step::Go(q.0, q.1) } else { Step::Line(q.0, q.1) });
                    arc(m, inner, to, from, &mut steps);
                } else if !is_whole {
                    steps.push(Step::Line(m.0, m.1));
                }
                steps.push(Step::Close);
                let frame = self.worn(k, i);
                if thick > 0. {
                    // The edge that is seen from the front, and the cut where it is out of the middle.
                    let turn = |a: f32| (a + PI / 2.).rem_euclid(TAU) - PI / 2.;
                    let first = turn(from);
                    for shift in [0., TAU] {
                        let (a, b) = ((first - shift).max(0.), (first - shift + to - from).min(PI));
                        if b > a {
                            let (mut wall, p) = (vec![], at(a, outer));
                            wall.push(Step::Go(p.0, p.1));
                            arc(m, outer, a, b, &mut wall);
                            let mut under = vec![];
                            arc(m, outer, b, a, &mut under);
                            let mut wall = lay(wall, 0.);
                            let q = laid(at(b, outer));
                            wall.push(Step::Line(q.0, q.1 + thick));
                            wall.extend(lay(under, thick));
                            wall.push(Step::Close);
                            self.frame(&wall, &frame);
                            self.out.pieces.push(Piece::Shade(wall, 0.25));
                        }
                    }
                    if out > 0. {
                        for a in [from, to] {
                            let (c, e) = (laid(m), laid(at(a, outer)));
                            let cut = many(&[c, e, (e.0, e.1 + thick), (c.0, c.1 + thick)]);
                            self.frame(&cut, &frame);
                            self.out.pieces.push(Piece::Shade(cut, 0.32));
                        }
                    }
                }
                tops.push((lay(steps, 0.), frame, laid(at(mid, outer)).1));
                let q = laid(at(mid, f32::midpoint(inner, outer).max(outer * 0.6)));
                self.out.hits.push(Hit { area: [q.0 - 8., q.1 - 8., 16., 16.], at: q, nth: i, series: k });
                if let Some((text, s)) = self.label(k, i, v, all) {
                    let em = s.letters.size;
                    let long = text.iter().map(|t| self.wide(t, &s.letters)).fold(0., f32::max);
                    let high = text.len() as f32 * em * LINE;
                    // How far its box reaches along the way out.
                    let reach = (long / 2. * mid.cos().abs() + high / 2. * mid.sin().abs()).min(long.hypot(high) / 2.);
                    let fits = (to - from).min(PI) * outer * 0.62 > long.min(high * 1.6) && long < outer * 0.8;
                    let at = match s.spot {
                        _ if hole > 0. => at(mid, f32::midpoint(inner, outer)),
                        Spot::Middle => at(mid, outer * 0.55),
                        Spot::Inside => at(mid, outer - reach - em * 0.3),
                        Spot::Best if fits => at(mid, (outer - reach - em * 0.3).max(outer * 0.55)),
                        _ => at(mid, outer + reach + em * 0.35),
                    };
                    let p = laid(at);
                    later.push((if thick > 0. && at.1 > centre.1 + outer * 0.5 && s.spot != Spot::Middle { (p.0, p.1 + thick) } else { p }, text, s));
                }
                from = to;
            }
            // Those in front come last.
            tops.sort_by(|a, b| a.2.total_cmp(&b.2));
            for (steps, frame, _) in tops.drain(..) {
                self.frame(&steps, &frame);
            }
        }
        for (at, text, s) in later {
            self.lines(at, &text, &s, Side::Middle);
        }
    }

    fn web(&mut self, free: [f32; 4]) {
        let (c, d) = (self.c, self.d);
        let (w, h) = self.size;
        let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0).max(c.labels.len());
        let Some(any) = d.axes.iter().flatten().next() else { return };
        let (groups, values) = (d.axes[0].as_ref().unwrap_or(any), d.axes[1].as_ref().unwrap_or(any));
        if n < 2 {
            return;
        }
        let b = match d.place {
            Some(([x, y, pw, ph], _)) => [x * w, y * h, pw * w, ph * h],
            None => [free[0], free[1], free[2] - free[0], free[3] - free[1]],
        };
        let shown = !groups.gone && groups.labels != Labels::None;
        let em = groups.letters.size;
        let name = |i: usize| c.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
        let is_inner = matches!(d.place, Some((_, true)));
        let widest = (0..n).map(|i| self.wide(&name(i), &groups.letters)).fold(0., f32::max);
        let (over, beside) = if shown && !is_inner { (em * 1.5, widest + em * 0.5) } else { (0., 0.) };
        let r = ((b[2] / 2. - beside).min(b[3] / 2. - over)).max(b[2].min(b[3]) * 0.22);
        let m = (b[0] + b[2] / 2., b[1] + b[3] / 2.);
        let ends = || c.series.iter().flat_map(|s| s.values.iter().flatten().copied());
        let s = Scale::new(
            ends().fold(f64::INFINITY, f64::min),
            ends().fold(f64::NEG_INFINITY, f64::max),
            values,
            r / (values.letters.size * 1.6).max(6.),
        );
        let at = |i: usize, v: f32| {
            let a = i as f32 / n as f32 * TAU - PI / 2.;
            (m.0 + r * v * a.cos(), m.1 + r * v * a.sin())
        };
        for v in s.marks() {
            if let Some(g) = values.grid.as_ref() {
                self.line(many(&(0..n).map(|i| at(i, s.part(v))).collect::<Vec<_>>()), g);
            }
        }
        if let Some(l) = values.line.as_ref().filter(|_| !values.gone) {
            for i in 0..n {
                self.line(segment(m, at(i, 1.)), l);
            }
        }
        for (k, one) in c.series.iter().enumerate() {
            let Some(worn) = d.worn.get(k) else { continue };
            let points: Vec<(f32, f32)> =
                (0..n).map(|i| at(i, s.part(one.values.get(i).copied().flatten().unwrap_or(s.from)).clamp(0., 1.))).collect();
            if let Some(c) = &worn.frame.fill {
                self.out.pieces.push(Piece::Fill(many(&points), c.clone()));
            }
            if let Some(l) = &worn.line {
                self.line(many(&points), l);
            }
            for (i, p) in points.iter().enumerate() {
                if let Some(m) = &worn.mark {
                    self.mark(*p, m);
                }
                self.out.hits.push(Hit { area: [p.0 - 7., p.1 - 7., 14., 14.], at: *p, nth: i, series: k });
            }
        }
        if !values.gone && values.labels != Labels::None {
            for v in s.marks() {
                let p = at(0, s.part(v));
                self.says((p.0 - 4., p.1), (self.t.write)(values.code.as_deref(), v), &values.letters, Side::Right, 0.);
            }
        }
        if shown {
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU - PI / 2.;
                let p = (m.0 + (r + em * 0.4) * a.cos(), m.1 + (r + em * 0.8) * a.sin());
                let side = if a.cos().abs() < 0.05 {
                    Side::Middle
                } else if a.cos() > 0. {
                    Side::Left
                } else {
                    Side::Right
                };
                self.says(p, name(i), &groups.letters, side, 0.);
            }
        }
    }
}

fn long_of<C: Clone + PartialEq>(h: &Hand<C>, name: &[String], l: &Letters<C>) -> f32 {
    name.iter().map(|n| h.wide(n, l)).fold(0., f32::max)
}

/// Where words may go on in the next line: after a space, and between two signs that need none.
fn pieces(text: &str) -> Vec<&str> {
    let is_wide = |c: char| matches!(c as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xff60 | 0x20000..=0x3ffff);
    let mut made = vec![];
    let mut from = 0;
    let mut last: Option<char> = None;
    for (i, c) in text.char_indices() {
        let breaks = last.is_some_and(|l| {
            (l == ' ' || l == '-') && c != ' ' || is_wide(l) && c != ' ' && !matches!(c, '，' | '。' | '、' | '）' | '」' | '：') || is_wide(c)
        });
        if breaks && i > from {
            made.push(&text[from..i]);
            from = i;
        }
        last = Some(c);
    }
    if from < text.len() {
        made.push(&text[from..]);
    }
    made
}
