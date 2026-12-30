//! Pen, brush, typeface and paper: what both kinds of files have in common.

use iceoff_chart::Step;

use crate::{Drawing, Op, Points, Rgb, Words, dib, letters};

#[derive(Clone, Debug)]
pub enum Thing {
    Pen {
        ink: Option<Rgb>,
        wide: f32,
        dash: Vec<f32>,
        round: bool,
        is_own: bool,
    },
    Brush(Option<Rgb>),
    Font(Font),
    /// Something that is only counted.
    Other,
}

#[derive(Clone, Debug)]
pub struct Font {
    /// Less than nothing is how large the letters are, more is how high a line of them is.
    pub high: f32,
    /// Against the clock, in degrees.
    pub angle: f32,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    pub set: u8,
    pub name: String,
}

impl Default for Font {
    fn default() -> Self {
        Self { angle: 0., bold: false, high: -12., italic: false, name: "Arial".into(), set: 0, strike: false, under: false }
    }
}

/// `x * a + y * c + e`, `x * b + y * d + f`
pub type By = [f32; 6];

pub fn then(a: By, b: By) -> By {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

#[derive(Clone)]
pub struct State {
    pub pen: Thing,
    pub brush: Option<Rgb>,
    pub font: Font,
    pub ink: Rgb,
    pub back: Rgb,
    pub is_filled: bool,
    pub align: u32,
    pub even: bool,
    pub at: (f32, f32),
    /// Where the window and the picture begin, and how large they are.
    pub window: [f32; 4],
    pub view: [f32; 4],
    pub mode: u32,
    pub world: By,
    pub clips: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            align: 0,
            at: (0., 0.),
            back: [255; 3],
            brush: Some([255; 3]),
            clips: false,
            even: true,
            font: Font::default(),
            ink: [0; 3],
            is_filled: true,
            mode: 1,
            pen: Thing::Pen { dash: vec![], ink: Some([0; 3]), is_own: false, round: true, wide: 0. },
            view: [0., 0., 1., 1.],
            window: [0., 0., 1., 1.],
            world: [1., 0., 0., 1., 0., 0.],
        }
    }
}

pub struct Hand {
    pub s: State,
    pub saved: Vec<State>,
    pub things: Vec<Option<Thing>>,
    pub made: Drawing,
    /// Steps between the order to begin a path and the one to end it.
    pub path: Option<Vec<Step>>,
    pub last: Vec<Step>,
    /// Points that say where something will be seen, and where they are.
    mask: Option<(Points, By)>,
}

/// More than this is no drawing.
const MOST: usize = 400_000;

impl Hand {
    pub fn new() -> Self {
        Self { last: vec![], made: Drawing::default(), mask: None, path: None, s: State::default(), saved: vec![], things: vec![] }
    }

    pub fn is_full(&self) -> bool {
        self.made.ops.len() > MOST
    }

    /// From the measure of the orders to that of the shapes.
    pub fn by(&self) -> By {
        let ([wx, wy, ww, wh], [vx, vy, vw, vh]) = (self.s.window, self.s.view);
        // One to one is one to one, whatever is said of windows.
        let part = |v: f32, w: f32| if self.s.mode == 1 || w == 0. { 1. } else { v / w };
        let (x, y) = (part(vw, ww), part(vh, wh));
        then(self.s.world, [x, 0., 0., y, vx - wx * x, vy - wy * y])
    }

    pub fn to(&self, x: f32, y: f32) -> (f32, f32) {
        let b = self.by();
        (x * b[0] + y * b[2] + b[4], x * b[1] + y * b[3] + b[5])
    }

    /// How much larger things get.
    pub fn size(&self) -> f32 {
        let b = self.by();
        (b[0] * b[3] - b[1] * b[2]).abs().sqrt()
    }

    pub fn push(&mut self, op: Op) {
        self.settle();
        self.made.ops.push(op);
    }

    fn settle(&mut self) {
        // Points that nothing came after are what they are: black where they are dark.
        if let Some((p, to)) = self.mask.take()
            && let Points::Plain { wide, high, mut all } = p
        {
            all.as_chunks_mut::<4>().0.iter_mut().for_each(|c| c[3] = 255 - c[0].max(c[1]).max(c[2]));
            self.made.ops.push(Op::Image { points: Points::Plain { all, high, wide }, to });
        }
    }

    pub fn save(&mut self) {
        if self.saved.len() < 1000 {
            self.saved.push(self.s.clone());
        }
    }

    pub fn restore(&mut self, to: i32) {
        let n = if to < 0 { self.saved.len().checked_sub(to.unsigned_abs() as usize) } else { usize::try_from(to - 1).ok() };
        let Some(s) = n.and_then(|n| self.saved.get(n).cloned()) else { return };
        self.saved.truncate(n.unwrap_or(0));
        let clipped = self.s.clips;
        self.s = s;
        if clipped && !self.s.clips {
            self.push(Op::Clip(None));
        }
    }

    pub fn select(&mut self, t: Thing) {
        match t {
            Thing::Brush(b) => self.s.brush = b,
            Thing::Font(f) => self.s.font = f,
            Thing::Pen { .. } => self.s.pen = t,
            Thing::Other => {}
        }
    }

    /// Something every computer has: brushes, pens and typefaces by their number.
    pub fn stock(&mut self, n: u32) {
        let grey = |v: u8| Thing::Brush(Some([v; 3]));
        let pen = |ink| Thing::Pen { dash: vec![], ink, is_own: false, round: true, wide: 0. };
        self.select(match n {
            0 => grey(255),
            1 => grey(192),
            2 => grey(128),
            3 => grey(64),
            4 => grey(0),
            5 => Thing::Brush(None),
            6 => pen(Some([255; 3])),
            7 => pen(Some([0; 3])),
            8 => pen(None),
            10..=17 => Thing::Font(Font { name: if n == 10 || n == 11 { "Courier New" } else { "Arial" }.into(), ..Font::default() }),
            _ => return,
        });
    }

    /// Fills and draws what the orders have made, or keeps it for the path that is being made.
    pub fn shape(&mut self, steps: Vec<Step>, fills: bool, draws: bool) {
        if steps.is_empty() {
            return;
        }
        if let Some(p) = &mut self.path {
            if p.len() < MOST {
                p.extend(steps);
            }
            return;
        }
        if let (true, Some(ink)) = (fills, self.s.brush) {
            self.push(Op::Fill { even: self.s.even, ink, steps: steps.clone() });
        }
        if let (true, Thing::Pen { ink: Some(ink), wide, dash, round, is_own }) = (draws, self.s.pen.clone()) {
            let wide = if is_own { wide } else { wide * self.size() };
            self.push(Op::Line { dash, ink, round, steps, wide });
        }
    }

    pub fn line(&mut self, points: &[(f32, f32)], closes: bool) -> Vec<Step> {
        let mut s: Vec<Step> = points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let q = self.to(p.0, p.1);
                if i == 0 { Step::Go(q.0, q.1) } else { Step::Line(q.0, q.1) }
            })
            .collect();
        if closes && !s.is_empty() {
            s.push(Step::Close);
        }
        s
    }

    pub fn curve(&mut self, points: &[(f32, f32)]) -> Vec<Step> {
        let Some(first) = points.first() else { return vec![] };
        let q = self.to(first.0, first.1);
        let mut s = vec![Step::Go(q.0, q.1)];
        for c in points[1..].as_chunks::<3>().0 {
            let [a, b, d] = c.map(|p| self.to(p.0, p.1));
            s.push(Step::Curve([a.0, a.1, b.0, b.1, d.0, d.1]));
        }
        s
    }

    /// From where the pen is, which goes there too.
    pub fn onward(&mut self, points: &[(f32, f32)], curves: bool) {
        let Some(last) = points.last().copied() else { return };
        let all: Vec<_> = std::iter::once(self.s.at).chain(points.iter().copied()).collect();
        let mut s = if curves { self.curve(&all) } else { self.line(&all, false) };
        // A path goes on where it is.
        if self.path.as_ref().is_some_and(|p| !p.is_empty() && !matches!(p.last(), Some(Step::Close))) {
            s.remove(0);
        }
        self.s.at = last;
        self.shape(s, false, true);
    }

    pub fn go(&mut self, x: f32, y: f32) {
        self.s.at = (x, y);
        let q = self.to(x, y);
        if let Some(p) = &mut self.path {
            p.push(Step::Go(q.0, q.1));
        }
    }

    pub fn rect(&mut self, [l, t, r, b]: [f32; 4]) -> Vec<Step> {
        self.line(&[(l, t), (r, t), (r, b), (l, b)], true)
    }

    /// A part of an oval in a box, from one angle to another, in degrees with the clock from the right.
    fn round(&self, [l, t, r, b]: [f32; 4], from: f32, by: f32) -> Vec<Step> {
        let (cx, cy, rx, ry) = (f32::midpoint(l, r), f32::midpoint(t, b), (r - l) / 2., (b - t) / 2.);
        let n = ((by.abs() / 90.).ceil() as usize).clamp(1, 8);
        let one = by.to_radians() / n as f32;
        let k = 4. / 3. * (one / 4.).tan();
        let at = |a: f32| (cx + rx * a.cos(), cy + ry * a.sin());
        let first = from.to_radians();
        let p = at(first);
        let q = self.to(p.0, p.1);
        let mut s = vec![Step::Go(q.0, q.1)];
        for i in 0..n {
            let (a, z) = (first + one * i as f32, first + one * (i + 1) as f32);
            let (p, e) = (at(a), at(z));
            let c = self.to(p.0 - k * rx * a.sin(), p.1 + k * ry * a.cos());
            let d = self.to(e.0 + k * rx * z.sin(), e.1 - k * ry * z.cos());
            let e = self.to(e.0, e.1);
            s.push(Step::Curve([c.0, c.1, d.0, d.1, e.0, e.1]));
        }
        s
    }

    pub fn oval(&self, b: [f32; 4]) -> Vec<Step> {
        let mut s = self.round(b, 0., 360.);
        s.push(Step::Close);
        s
    }

    pub fn round_rect(&self, [l, t, r, b]: [f32; 4], w: f32, h: f32) -> Vec<Step> {
        let (w, h) = (w.abs().min((r - l).abs()), h.abs().min((b - t).abs()));
        let (l, t, r, b) = (l.min(r), t.min(b), l.max(r), t.max(b));
        let mut s = vec![];
        let corners = [([r - w, t, r, t + h], -90.), ([r - w, b - h, r, b], 0.), ([l, b - h, l + w, b], 90.), ([l, t, l + w, t + h], 180.)];
        for (i, (c, from)) in corners.into_iter().enumerate() {
            let mut one = self.round(c, from, 90.);
            if i > 0
                && let Step::Go(x, y) = one[0]
            {
                one[0] = Step::Line(x, y);
            }
            s.extend(one);
        }
        s.push(Step::Close);
        s
    }

    /// Between two rays, against the clock as it is seen. `kind` is an arc, a chord or a slice.
    pub fn arc(&self, b: [f32; 4], from: (f32, f32), to: (f32, f32), kind: Arc, clockwise: bool) -> Vec<Step> {
        let (cx, cy) = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
        let (rx, ry) = (((b[2] - b[0]) / 2.).abs().max(1e-6), ((b[3] - b[1]) / 2.).abs().max(1e-6));
        let angle = |p: (f32, f32)| ((p.1 - cy) / ry).atan2((p.0 - cx) / rx).to_degrees();
        let (a, z) = (angle(from), angle(to));
        let by = if clockwise { (z - a).rem_euclid(360.) } else { -(a - z).rem_euclid(360.) };
        let by = if by == 0. { 360. } else { by };
        let mut s = self.round([b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])], a, by);
        match kind {
            Arc::Open => {}
            Arc::Chord => s.push(Step::Close),
            Arc::Slice => {
                let c = self.to(cx, cy);
                s.push(Step::Line(c.0, c.1));
                s.push(Step::Close);
            }
        }
        s
    }

    /// `steps` are in the measure of the orders.
    pub fn words(&mut self, x: f32, y: f32, text: String, steps: &[f32]) {
        let goes_on = self.s.align & 1 != 0;
        let (x, y) = if goes_on { self.s.at } else { (x, y) };
        let b = self.by();
        let (high, wide) = ((b[2] * b[2] + b[3] * b[3]).sqrt(), (b[0] * b[0] + b[1] * b[1]).sqrt());
        let f = self.s.font.clone();
        let size = if f.high == 0. {
            12.
        } else if f.high < 0. {
            -f.high * high
        } else {
            f.high * high / 1.17
        };
        let (at, turned) = (self.to(x, y), b[1].atan2(b[0]).to_degrees());
        let sum: f32 = steps.iter().sum();
        if goes_on {
            let (sin, cos) = f.angle.to_radians().sin_cos();
            self.s.at = (x + sum * cos, y - sum * sin);
        }
        if text.trim().is_empty() || self.path.is_some() {
            return;
        }
        let side = match self.s.align & 6 {
            6 => 0.5,
            2 => 1.,
            _ => 0.,
        };
        let above = match self.s.align & 24 {
            24 => 0.,
            8 => -0.22,
            _ => 0.92,
        };
        // Upside down measures turn nothing that is read.
        let turned = if b[0] < 0. && b[1].abs() < 1e-6 { 0. } else { turned };
        self.push(Op::Words(Words {
            above,
            angle: turned - f.angle,
            at,
            bold: f.bold,
            font: f.name,
            ink: self.s.ink,
            italic: f.italic,
            side,
            size,
            steps: steps.iter().map(|s| s * wide).collect(),
            strike: f.strike,
            text,
            under: f.under,
        }));
    }

    pub fn bytes_as_words(&mut self, x: f32, y: f32, bytes: &[u8], steps: &[f32]) {
        let text = letters::read(bytes, self.s.font.set, &self.s.font.name);
        let mut made = vec![];
        let mut from = 0;
        for n in letters::lengths(&text, bytes.len()) {
            made.push(steps.iter().skip(from).take(n).sum());
            from += n;
        }
        self.words(x, y, text, if steps.is_empty() { &[] } else { &made });
    }

    /// A part of a picture, laid into a box. `rop` says what happens with what is there.
    pub fn image(&mut self, points: Points, from: [f32; 4], [x, y, w, h]: [f32; 4], rop: u32) {
        let points = cut(points, from);
        let (p, q, r) = (self.to(x, y), self.to(x + w, y), self.to(x, y + h));
        let to = [q.0 - p.0, q.1 - p.1, r.0 - p.0, r.1 - p.1, p.0, p.1];
        let same = |a: &By| a.iter().zip(&to).all(|(a, b)| (a - b).abs() < 1.5);
        match (rop, self.mask.take()) {
            // What is black in the first stays free for the second.
            (0x00ee_0086 | 0x0066_0046, Some((m, at))) if same(&at) => {
                self.made.ops.push(Op::Image { points: covered(points, &m), to });
            }
            (0x0088_00c6, before) => {
                self.mask = before;
                self.settle();
                self.mask = Some((points, to));
            }
            // Turns all colours into others: nobody means that on paper.
            (0x0055_0009, before) => self.mask = before,
            (_, before) => {
                self.mask = before;
                self.push(Op::Image { points, to });
            }
        }
    }

    /// A box filled with the brush, or black or white.
    pub fn paint(&mut self, [x, y, w, h]: [f32; 4], rop: u32) {
        let ink = match rop {
            0x0000_0042 => Some([0; 3]),
            0x00ff_0062 => Some([255; 3]),
            0x00f0_0021 => self.s.brush,
            _ => None,
        };
        let steps = self.rect([x, y, x + w, y + h]);
        if let Some(ink) = ink {
            self.push(Op::Fill { even: false, ink, steps });
        }
    }

    pub fn clip(&mut self, steps: Option<Vec<Step>>) {
        self.s.clips = steps.is_some();
        self.push(Op::Clip(steps));
    }

    /// What was still waiting is put down.
    pub fn done(mut self) -> Drawing {
        self.settle();
        self.made
    }

    pub fn pattern(p: Option<Points>) -> Thing {
        Thing::Brush(p.map(|p| dib::mean(&p)))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Arc {
    Open,
    Chord,
    Slice,
}

/// Only a part of the points: left, top, width, height.
fn cut(p: Points, [x, y, w, h]: [f32; 4]) -> Points {
    let Points::Plain { wide, high, all } = p else { return p };
    let (l, t) = (x.min(x + w).max(0.) as u32, y.min(y + h).max(0.) as u32);
    let (nw, nh) = ((w.abs() as u32).min(wide.saturating_sub(l)), (h.abs() as u32).min(high.saturating_sub(t)));
    if (l, t, nw, nh) == (0, 0, wide, high) || nw == 0 || nh == 0 {
        return Points::Plain { all, high, wide };
    }
    let mut made = Vec::with_capacity(nw as usize * nh as usize * 4);
    for row in t..t + nh {
        let from = (row as usize * wide as usize + l as usize) * 4;
        made.extend_from_slice(&all[from..from + nw as usize * 4]);
    }
    Points::Plain { all: made, high: nh, wide: nw }
}

/// Seen only where the mask is black.
fn covered(p: Points, mask: &Points) -> Points {
    let (Points::Plain { wide, high, mut all }, Points::Plain { wide: mw, high: mh, all: m }) = (p.clone(), mask) else { return p };
    for y in 0..high {
        for x in 0..wide {
            let (u, v) = (x * mw / wide, y * mh / high);
            let dark = m[(v as usize * *mw as usize + u as usize) * 4];
            all[(y as usize * wide as usize + x as usize) * 4 + 3] = 255 - dark;
        }
    }
    Points::Plain { all, high, wide }
}

/// How a line is broken, in its own width.
pub fn dash(style: u32) -> Vec<f32> {
    match style & 15 {
        1 => vec![6., 3.],
        2 => vec![2., 2.],
        3 => vec![6., 2., 2., 2.],
        4 => vec![6., 2., 2., 2., 2., 2.],
        _ => vec![],
    }
}
