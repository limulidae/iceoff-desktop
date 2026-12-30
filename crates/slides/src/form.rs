//! What shapes there are: the ones PowerPoint knows by name, and those somebody drew.

use std::collections::HashMap;
use std::sync::Arc;

use crate::pen::{Pen, Step};

/// How a part of a shape is filled, beside the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shade {
    #[default]
    Plain,
    None,
    Lighter,
    Light,
    Dark,
    Darker,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub steps: Vec<Step>,
    pub shade: Shade,
    /// Without the line around it.
    pub bare: bool,
}

/// A shape so wide and so high.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub parts: Vec<Part>,
    /// Where its words go: left, top, right, bottom.
    pub words: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// Its name, and how far its yellow points were pulled.
    Named(Arc<str>, Vec<(Arc<str>, f32)>),
    Own(Arc<Own>),
}

impl Default for Form {
    fn default() -> Self {
        Self::named("rect")
    }
}

/// A shape that was drawn by hand. Its places are reckoned from how large it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    /// Names, and what each is, in the order in which they are reckoned.
    pub guides: Vec<(Arc<str>, Arc<str>)>,
    pub paths: Vec<OwnPath>,
    pub words: Option<[Arc<str>; 4]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnPath {
    /// How large the paper was it was drawn on.
    pub size: (f32, f32),
    pub shade: Shade,
    pub bare: bool,
    pub steps: Vec<OwnStep>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OwnStep {
    Go([Arc<str>; 2]),
    Line([Arc<str>; 2]),
    Bend([Arc<str>; 4]),
    Curve([Arc<str>; 6]),
    Arc([Arc<str>; 4]),
    Close,
}

/// As many of a file's units as one point.
const EMU: f64 = 12700.;

impl Own {
    fn draw(&self, w: f32, h: f32) -> Drawn {
        let (we, he) = (f64::from(w) * EMU, f64::from(h) * EMU);
        let (long, short) = (we.max(he), we.min(he));
        let mut known: HashMap<&str, f64> = HashMap::new();
        for (n, v) in
            [("w", we), ("h", he), ("r", we), ("b", he), ("l", 0.), ("t", 0.), ("ls", long), ("ss", short), ("hc", we / 2.), ("vc", he / 2.)]
        {
            known.insert(n, v);
        }
        for (n, d) in [("wd2", 2.), ("wd3", 3.), ("wd4", 4.), ("wd5", 5.), ("wd6", 6.), ("wd8", 8.), ("wd10", 10.), ("wd12", 12.), ("wd32", 32.)] {
            known.insert(n, we / d);
        }
        for (n, d) in [("hd2", 2.), ("hd3", 3.), ("hd4", 4.), ("hd5", 5.), ("hd6", 6.), ("hd8", 8.), ("hd10", 10.), ("hd12", 12.), ("hd32", 32.)] {
            known.insert(n, he / d);
        }
        for (n, d) in [("ssd2", 2.), ("ssd4", 4.), ("ssd6", 6.), ("ssd8", 8.), ("ssd16", 16.), ("ssd32", 32.)] {
            known.insert(n, short / d);
        }
        for (n, v) in [
            ("cd2", 10_800_000.),
            ("cd4", 5_400_000.),
            ("cd8", 2_700_000.),
            ("3cd4", 16_200_000.),
            ("3cd8", 8_100_000.),
            ("5cd8", 13_500_000.),
            ("7cd8", 18_900_000.),
        ] {
            known.insert(n, v);
        }
        for (name, says) in &self.guides {
            let v = reckon(says, &known);
            known.insert(name, v);
        }
        let of = |s: &Arc<str>| s.parse().ok().or_else(|| known.get(&**s).copied()).unwrap_or(0.);
        let parts = self.paths.iter().map(|p| {
            // Without a paper of its own it is drawn in a file's units.
            let (kx, ky) = (
                if p.size.0 > 0. { f64::from(w) / f64::from(p.size.0) } else { 1. / EMU },
                if p.size.1 > 0. { f64::from(h) / f64::from(p.size.1) } else { 1. / EMU },
            );
            let x = |s: &Arc<str>| (of(s) * kx) as f32;
            let y = |s: &Arc<str>| (of(s) * ky) as f32;
            let mut pen = Pen::default();
            for s in &p.steps {
                match s {
                    OwnStep::Go([a, b]) => pen.go(x(a), y(b)),
                    OwnStep::Line([a, b]) => pen.line(x(a), y(b)),
                    OwnStep::Bend([a, b, c, d]) => pen.bend([x(a), y(b), x(c), y(d)]),
                    OwnStep::Curve([a, b, c, d, e, f]) => pen.curve([x(a), y(b), x(c), y(d), x(e), y(f)]),
                    OwnStep::Arc([a, b, c, d]) => pen.arc(x(a), y(b), (of(c) / 60000.) as f32, (of(d) / 60000.) as f32),
                    OwnStep::Close => pen.close(),
                };
            }
            Part { bare: p.bare, shade: p.shade, steps: pen.steps }
        });
        let parts = parts.collect();
        let words = self.words.as_ref().map_or([0., 0., w, h], |r| [0, 1, 2, 3].map(|i| (of(&r[i]) / EMU) as f32));
        Drawn { parts, words }
    }
}

/// What a guide is, as a file says it: `*/ w 1 2`.
fn reckon(says: &str, known: &HashMap<&str, f64>) -> f64 {
    let mut all = says.split_whitespace();
    let op = all.next().unwrap_or("val");
    let n: Vec<f64> = all.map(|s| s.parse().ok().or_else(|| known.get(s).copied()).unwrap_or(0.)).collect();
    let g = |i: usize| n.get(i).copied().unwrap_or(0.);
    let (x, y, z) = (g(0), g(1), g(2));
    let rad = |a: f64| (a / 60000.).to_radians();
    let deg = |a: f64| a.to_degrees() * 60000.;
    let made = match op {
        "*/" => x * y / z,
        "+-" => x + y - z,
        "+/" => (x + y) / z,
        "?:" => return if x > 0. { y } else { z },
        "abs" => x.abs(),
        "at2" => deg(y.atan2(x)),
        "cat2" => x * z.atan2(y).cos(),
        "sat2" => x * z.atan2(y).sin(),
        "cos" => x * rad(y).cos(),
        "sin" => x * rad(y).sin(),
        "tan" => x * rad(y).tan(),
        "max" => x.max(y),
        "min" => x.min(y),
        "mod" => (x * x + y * y + z * z).sqrt(),
        "pin" => y.clamp(x.min(z), z.max(x)),
        "sqrt" => x.max(0.).sqrt(),
        _ => x,
    };
    if made.is_finite() { made } else { 0. }
}

impl Form {
    pub fn named(name: &str) -> Self {
        Self::Named(name.into(), vec![])
    }

    pub fn with(name: &str, by: &[(&str, f32)]) -> Self {
        Self::Named(name.into(), by.iter().map(|(n, v)| ((*n).into(), *v)).collect())
    }

    pub fn is_line(&self) -> bool {
        matches!(self, Self::Named(n, _) if matches!(&**n, "line" | "lineInv") || n.contains("Connector"))
    }

    pub fn draw(&self, w: f32, h: f32) -> Drawn {
        match self {
            Self::Own(o) => o.draw(w, h),
            Self::Named(name, by) => {
                let mut s = Maker { by, h, made: Drawn { parts: vec![], words: [0., 0., w, h] }, ss: w.min(h), w };
                s.make(name);
                s.made
            }
        }
    }
}

struct Maker<'a> {
    by: &'a [(Arc<str>, f32)],
    w: f32,
    h: f32,
    /// The shorter side.
    ss: f32,
    made: Drawn,
}

/// How much of a circle's half is outside its largest square.
const OUT: f32 = 0.292_893_2;

impl Maker<'_> {
    /// How far a point was pulled, as a part of one, kept between two ends.
    fn a(&self, name: &str, usual: f32, least: f32, most: f32) -> f32 {
        let v = self.by.iter().find(|b| &*b.0 == name).map_or(usual, |b| b.1);
        (v / 100_000.).min(most).max(least)
    }

    /// The same, for an angle in degrees.
    fn deg(&self, name: &str, usual: f32) -> f32 {
        self.by.iter().find(|b| &*b.0 == name).map_or(usual, |b| b.1) / 60000.
    }

    fn put(&mut self, pen: &Pen) -> &mut Part {
        self.part(pen, Shade::Plain, false)
    }

    fn part(&mut self, pen: &Pen, shade: Shade, bare: bool) -> &mut Part {
        self.made.parts.push(Part { bare, shade, steps: pen.steps.clone() });
        let last = self.made.parts.len() - 1;
        &mut self.made.parts[last]
    }

    fn poly(&mut self, points: &[(f32, f32)]) {
        let mut p = Pen::default();
        p.all(points);
        self.put(&p);
    }

    fn words(&mut self, l: f32, t: f32, r: f32, b: f32) {
        self.made.words = [l, t, r, b];
    }

    /// Lines without anything inside.
    fn open(&mut self, pen: &Pen) {
        self.part(pen, Shade::None, false);
    }

    /// Filled without its line, and then the line alone.
    fn both(&mut self, fill: &Pen, line: &Pen) {
        self.part(fill, Shade::Plain, true);
        self.open(line);
    }

    fn star(&mut self, points: usize, usual: f32, wide: f32, high: f32) {
        let (w, h) = (self.w, self.h);
        let a = self.a("adj", usual, 0., 0.5);
        let (kx, ky) = (self.a("hf", wide, 0., 9.), self.a("vf", high, 0., 9.));
        let (rx, ry) = (w / 2. * kx, h / 2. * ky);
        let (cx, cy) = (w / 2., h / 2. * ky);
        let all: Vec<_> = (0..points * 2)
            .map(|i| {
                let t = (i as f32 * 180. / points as f32 - 90.).to_radians();
                let k = if i % 2 == 0 { 1. } else { a * 2. };
                (cx + rx * k * t.cos(), cy + ry * k * t.sin())
            })
            .collect();
        self.poly(&all);
        let k = a * 2. * 0.72;
        self.words(cx - rx * k, cy - ry * k, cx + rx * k, cy + ry * k);
    }

    /// Corners on an ellipse, the first of them so many degrees from the right.
    fn ring(&mut self, n: usize, first: f32, kx: f32, ky: f32) {
        let (rx, ry) = (self.w / 2. * kx, self.h / 2. * ky);
        let (cx, cy) = (self.w / 2., self.h / 2. * if n % 2 == 1 { ky } else { 1. });
        let all: Vec<_> = (0..n)
            .map(|i| {
                let t = (first + i as f32 * 360. / n as f32).to_radians();
                (cx + rx * t.cos(), cy + ry * t.sin())
            })
            .collect();
        self.poly(&all);
    }

    fn corners(&mut self, r: [f32; 4], cut: bool) {
        let (w, h) = (self.w, self.h);
        let mut p = Pen::default();
        // Top left, top right, bottom right, bottom left
        let at = [(0., 0.), (w, 0.), (w, h), (0., h)];
        let way = [(0., 1., 1., 0.), (-1., 0., 0., 1.), (0., -1., -1., 0.), (1., 0., 0., -1.)];
        for i in 0..4 {
            let ((x, y), (ax, ay, bx, by), r) = (at[i], way[i], r[i]);
            let from = (x + ax * r, y + ay * r);
            if i == 0 {
                p.go(from.0, from.1)
            } else {
                p.line(from.0, from.1)
            };
            if r <= 0. {
                continue;
            }
            if cut {
                p.line(x + bx * r, y + by * r)
            } else {
                p.arc(r, r, 180. + 90. * i as f32, 90.)
            };
        }
        p.close();
        self.put(&p);
        let k = if cut { 0.5 } else { OUT };
        let (t, b) = (r[0].max(r[1]) * k, r[2].max(r[3]) * k);
        let (l, rr) = (r[0].max(r[3]) * k, r[1].max(r[2]) * k);
        self.words(l, t, w - rr, h - b);
    }

    /// An arrow to the right in a space of its own: how long, how high, the shaft, and how long its head is.
    fn arrow(l: f32, h: f32, shaft: f32, head: f32) -> Vec<(f32, f32)> {
        let (a, b) = (h / 2. - shaft / 2., h / 2. + shaft / 2.);
        vec![(0., a), (l - head, a), (l - head, 0.), (l, h / 2.), (l - head, h), (l - head, b), (0., b)]
    }

    #[expect(clippy::too_many_lines, reason = "one after the other, as they are")]
    fn make(&mut self, name: &str) {
        let (w, h, ss) = (self.w, self.h, self.ss);
        let (cx, cy) = (w / 2., h / 2.);
        let mut p = Pen::default();
        match name {
            "line" | "straightConnector1" => {
                p.go(0., 0.).line(w, h);
                self.open(&p);
            }
            "lineInv" => {
                p.go(0., h).line(w, 0.);
                self.open(&p);
            }
            "bentConnector2" => {
                p.go(0., 0.).line(w, 0.).line(w, h);
                self.open(&p);
            }
            "bentConnector3" => {
                let x = w * self.a("adj1", 50000., -99., 99.);
                p.go(0., 0.).line(x, 0.).line(x, h).line(w, h);
                self.open(&p);
            }
            "bentConnector4" => {
                let (x, y) = (w * self.a("adj1", 50000., -99., 99.), h * self.a("adj2", 50000., -99., 99.));
                p.go(0., 0.).line(x, 0.).line(x, y).line(w, y).line(w, h);
                self.open(&p);
            }
            "bentConnector5" => {
                let (x, y, z) = (w * self.a("adj1", 50000., -99., 99.), h * self.a("adj2", 50000., -99., 99.), w * self.a("adj3", 50000., -99., 99.));
                p.go(0., 0.).line(x, 0.).line(x, y).line(z, y).line(z, h).line(w, h);
                self.open(&p);
            }
            "curvedConnector2" => {
                p.go(0., 0.).curve([w / 2., 0., w, h / 2., w, h]);
                self.open(&p);
            }
            "curvedConnector3" => {
                let x = w * self.a("adj1", 50000., -99., 99.);
                p.go(0., 0.).curve([x / 2., 0., x, h / 4., x, h / 2.]).curve([x, h * 0.75, f32::midpoint(x, w), h, w, h]);
                self.open(&p);
            }
            "curvedConnector4" => {
                let (x, y) = (w * self.a("adj1", 50000., -99., 99.), h * self.a("adj2", 50000., -99., 99.));
                let (m, n) = (f32::midpoint(x, w), y / 2.);
                p.go(0., 0.).curve([x / 2., 0., x, n / 2., x, n]).curve([x, f32::midpoint(n, y), f32::midpoint(x, m), y, m, y]);
                p.curve([f32::midpoint(m, w), y, w, f32::midpoint(y, h), w, h]);
                self.open(&p);
            }
            "curvedConnector5" => {
                let (x, y, z) = (w * self.a("adj1", 50000., -99., 99.), h * self.a("adj2", 50000., -99., 99.), w * self.a("adj3", 50000., -99., 99.));
                let (m, a, b) = (f32::midpoint(x, z), y / 2., f32::midpoint(y, h));
                p.go(0., 0.).curve([x / 2., 0., x, a / 2., x, a]).curve([x, f32::midpoint(a, y), f32::midpoint(x, m), y, m, y]);
                p.curve([f32::midpoint(m, z), y, z, f32::midpoint(y, b), z, b]).curve([z, f32::midpoint(b, h), f32::midpoint(z, w), h, w, h]);
                self.open(&p);
            }
            "roundRect" | "flowChartAlternateProcess" => {
                let r = ss * self.a("adj", 16667., 0., 0.5);
                self.corners([r; 4], false);
            }
            "round1Rect" => {
                let r = ss * self.a("adj", 16667., 0., 0.5);
                self.corners([0., r, 0., 0.], false);
                self.words(0., 0., w - r * OUT, h);
            }
            "round2SameRect" => {
                let (a, b) = (ss * self.a("adj1", 16667., 0., 0.5), ss * self.a("adj2", 0., 0., 0.5));
                self.corners([a, a, b, b], false);
            }
            "round2DiagRect" => {
                let (a, b) = (ss * self.a("adj1", 16667., 0., 0.5), ss * self.a("adj2", 0., 0., 0.5));
                self.corners([a, b, a, b], false);
            }
            "snip1Rect" => {
                let r = ss * self.a("adj", 16667., 0., 0.5);
                self.corners([0., r, 0., 0.], true);
            }
            "snip2SameRect" => {
                let (a, b) = (ss * self.a("adj1", 16667., 0., 0.5), ss * self.a("adj2", 0., 0., 0.5));
                self.corners([a, a, b, b], true);
            }
            "snip2DiagRect" => {
                let (a, b) = (ss * self.a("adj1", 0., 0., 0.5), ss * self.a("adj2", 16667., 0., 0.5));
                self.corners([a, b, a, b], true);
            }
            "snipRoundRect" => {
                let (a, b) = (ss * self.a("adj1", 16667., 0., 0.5), ss * self.a("adj2", 16667., 0., 0.5));
                p.go(0., a).arc(a, a, 180., 90.).line(w - b, 0.).line(w, b).line(w, h).line(0., h).close();
                self.put(&p);
                self.words(a * OUT, a * OUT, w - b / 2., h);
            }
            "ellipse" | "flowChartConnector" => {
                p.oval(cx, cy, cx, cy);
                self.put(&p);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "triangle" | "flowChartExtract" => {
                let x = w * self.a("adj", 50000., 0., 1.);
                self.poly(&[(0., h), (x, 0.), (w, h)]);
                self.words(x / 2., cy, x / 2. + cx, h);
            }
            "rtTriangle" => {
                self.poly(&[(0., h), (0., 0.), (w, h)]);
                self.words(w / 12., h * 7. / 12., w * 7. / 12., h * 11. / 12.);
            }
            "flowChartMerge" => {
                self.poly(&[(0., 0.), (w, 0.), (cx, h)]);
                self.words(w / 4., 0., w * 0.75, cy);
            }
            "parallelogram" | "flowChartInputOutput" => {
                let x = if name == "parallelogram" { ss * self.a("adj", 25000., 0., w / ss) } else { w / 5. };
                self.poly(&[(0., h), (x, 0.), (w, 0.), (w - x, h)]);
                let k = x / w.max(0.01) * 5. / 12. + 1. / 12.;
                self.words(w * k, h * k, w * (1. - k), h * (1. - k));
            }
            "trapezoid" => {
                let x = ss * self.a("adj", 25000., 0., w / 2. / ss);
                self.poly(&[(0., h), (x, 0.), (w - x, 0.), (w, h)]);
                self.words(x / 1.5, h * x / w.max(0.01) / 1.5, w - x / 1.5, h);
            }
            "nonIsoscelesTrapezoid" => {
                let (a, b) = (ss * self.a("adj1", 25000., 0., w / 2. / ss), ss * self.a("adj2", 25000., 0., w / 2. / ss));
                self.poly(&[(0., h), (a, 0.), (w - b, 0.), (w, h)]);
                self.words(a / 1.5, h * a.max(b) / w.max(0.01) / 1.5, w - b / 1.5, h);
            }
            "diamond" | "flowChartDecision" => {
                self.poly(&[(0., cy), (cx, 0.), (w, cy), (cx, h)]);
                self.words(w / 4., h / 4., w * 0.75, h * 0.75);
            }
            "pentagon" => {
                self.ring(5, -90., self.a("hf", 105_146., 0., 9.), self.a("vf", 110_557., 0., 9.));
                self.words(w * 0.19, h * 0.22, w * 0.81, h);
            }
            "hexagon" => {
                let x = ss * self.a("adj", 25000., 0., w / 2. / ss);
                let y = (cy - cy * self.a("vf", 115_470., 0., 9.) * 60f32.to_radians().sin()).max(0.);
                self.poly(&[(0., cy), (x, y), (w - x, y), (w, cy), (w - x, h - y), (x, h - y)]);
                self.words(x * 0.55 + w * 0.03, h * 0.12, w - x * 0.55 - w * 0.03, h * 0.88);
            }
            "heptagon" => {
                self.ring(7, -90., self.a("hf", 102_572., 0., 9.), self.a("vf", 105_210., 0., 9.));
                self.words(w * 0.1, h * 0.2, w * 0.9, h * 0.8);
            }
            "octagon" => {
                let r = ss * self.a("adj", 29289., 0., 0.5);
                self.corners([r; 4], true);
            }
            "decagon" => {
                self.ring(10, 0., 1., self.a("vf", 105_146., 0., 9.));
                self.words(w * 0.1, h * 0.19, w * 0.9, h * 0.81);
            }
            "dodecagon" => {
                let (a, b) = (2894. / 21600., 7906. / 21600.);
                let all = [
                    (0., b),
                    (a, a),
                    (b, 0.),
                    (1. - b, 0.),
                    (1. - a, a),
                    (1., b),
                    (1., 1. - b),
                    (1. - a, 1. - a),
                    (1. - b, 1.),
                    (b, 1.),
                    (a, 1. - a),
                    (0., 1. - b),
                ];
                self.poly(&all.map(|q| (q.0 * w, q.1 * h)));
                self.words(w * a, h * a, w * (1. - a), h * (1. - a));
            }
            "star4" => self.star(4, 12500., 100_000., 100_000.),
            "star5" => self.star(5, 19098., 105_146., 110_557.),
            "star6" => self.star(6, 28868., 115_470., 100_000.),
            "star7" => self.star(7, 34601., 102_572., 105_210.),
            "star8" => self.star(8, 37500., 100_000., 100_000.),
            "star10" => self.star(10, 42533., 105_146., 100_000.),
            "star12" => self.star(12, 37500., 100_000., 100_000.),
            "star16" => self.star(16, 37500., 100_000., 100_000.),
            "star24" => self.star(24, 37500., 100_000., 100_000.),
            "star32" => self.star(32, 37500., 100_000., 100_000.),
            "irregularSeal1" => {
                let all = [
                    (10800, 5800),
                    (14522, 0),
                    (14155, 5325),
                    (18380, 4457),
                    (16702, 7315),
                    (21097, 8137),
                    (17607, 10475),
                    (21600, 13290),
                    (16837, 12942),
                    (18145, 18095),
                    (14020, 14457),
                    (13247, 19737),
                    (10532, 14935),
                    (8485, 21600),
                    (7715, 15627),
                    (4762, 17617),
                    (5667, 13937),
                    (135, 14587),
                    (3722, 11775),
                    (0, 8615),
                    (4627, 7617),
                    (370, 2295),
                    (7312, 6320),
                    (8352, 2295),
                ];
                self.grid(&all, 21600.);
                self.words(w * 0.215, h * 0.292, w * 0.78, h * 0.638);
            }
            "irregularSeal2" => {
                let all = [
                    (11462, 4342),
                    (14790, 0),
                    (14525, 5777),
                    (18007, 3172),
                    (16380, 6532),
                    (21600, 6645),
                    (16985, 9402),
                    (18270, 11290),
                    (16380, 12310),
                    (18877, 15632),
                    (14640, 14350),
                    (14942, 17370),
                    (12180, 15935),
                    (11612, 18842),
                    (9872, 17370),
                    (8700, 19712),
                    (7527, 18125),
                    (4917, 21600),
                    (4805, 18240),
                    (1285, 17825),
                    (3330, 15370),
                    (0, 12877),
                    (3935, 11592),
                    (1172, 8270),
                    (5372, 7817),
                    (4502, 3625),
                    (8550, 6382),
                    (9722, 1887),
                ];
                self.grid(&all, 21600.);
                self.words(w * 0.248, h * 0.299, w * 0.713, h * 0.662);
            }
            "plus" | "mathPlus" if name == "plus" => {
                let x = ss * self.a("adj", 25000., 0., 0.5);
                self.poly(&[
                    (0., x),
                    (x, x),
                    (x, 0.),
                    (w - x, 0.),
                    (w - x, x),
                    (w, x),
                    (w, h - x),
                    (w - x, h - x),
                    (w - x, h),
                    (x, h),
                    (x, h - x),
                    (0., h - x),
                ]);
                if w > h { self.words(0., x, w, h - x) } else { self.words(x, 0., w - x, h) }
            }
            "mathPlus" => {
                let a = ss * self.a("adj1", 23520., 0., 0.7349) / 2.;
                let (dx, dy) = (w * 73490. / 200_000., h * 73490. / 200_000.);
                self.poly(&[
                    (cx - dx, cy - a),
                    (cx - a, cy - a),
                    (cx - a, cy - dy),
                    (cx + a, cy - dy),
                    (cx + a, cy - a),
                    (cx + dx, cy - a),
                    (cx + dx, cy + a),
                    (cx + a, cy + a),
                    (cx + a, cy + dy),
                    (cx - a, cy + dy),
                    (cx - a, cy + a),
                    (cx - dx, cy + a),
                ]);
            }
            "mathMinus" => {
                let (a, dx) = (h * self.a("adj1", 23520., 0., 1.) / 2., w * 73490. / 200_000.);
                p.rect(cx - dx, cy - a, cx + dx, cy + a);
                self.put(&p);
            }
            "mathEqual" | "mathNotEqual" => {
                let a = h * self.a("adj1", 23520., 0., 0.36745);
                let gap = h * self.a(if name == "mathEqual" { "adj2" } else { "adj3" }, 11760., 0., 1.) / 2.;
                let dx = w * 73490. / 200_000.;
                p.rect(cx - dx, cy - gap - a, cx + dx, cy - gap).rect(cx - dx, cy + gap, cx + dx, cy + gap + a);
                if name == "mathNotEqual" {
                    let t = self.deg("adj2", 6_600_000.) - 90.;
                    let (s, long) = (t.to_radians(), h / 2.);
                    let (x, half) = (s.tan() * long, a / 2. / s.cos());
                    p.all(&[(cx + x - half, 0.), (cx + x + half, 0.), (cx - x + half, h), (cx - x - half, h)]);
                }
                self.put(&p);
            }
            "mathMultiply" => {
                let a = ss * self.a("adj1", 23520., 0., 0.51965);
                let t = h.atan2(w);
                let long = w.hypot(h) * 51965. / 100_000. / 2.;
                let (c, s) = (t.cos(), t.sin());
                let one = |along: f32, off: f32, turn: f32| (cx + along * c - off * s * turn, cy + (along * s + off * c * turn) * turn);
                p.all(&[one(-long, -a / 2., 1.), one(long, -a / 2., 1.), one(long, a / 2., 1.), one(-long, a / 2., 1.)]);
                p.all(&[one(-long, -a / 2., -1.), one(-long, a / 2., -1.), one(long, a / 2., -1.), one(long, -a / 2., -1.)]);
                self.put(&p);
            }
            "mathDivide" => {
                let (a, gap, r) =
                    (h * self.a("adj1", 23520., 0.01, 0.36745) / 2., h * self.a("adj2", 5880., 0., 1.), h * self.a("adj3", 11760., 0.01, 1.));
                let dx = w * 73490. / 200_000.;
                p.oval(cx, cy - a - gap - r, r, r).oval(cx, cy + a + gap + r, r, r).rect(cx - dx, cy - a, cx + dx, cy + a);
                self.put(&p);
            }
            "frame" => {
                let x = ss * self.a("adj1", 12500., 0., 0.5);
                p.rect(0., 0., w, h).all(&[(x, x), (x, h - x), (w - x, h - x), (w - x, x)]);
                self.put(&p);
                self.words(x, x, w - x, h - x);
            }
            "halfFrame" => {
                let b = ss * self.a("adj2", 33333., 0., w / ss);
                let a = ss * self.a("adj1", 33333., 0., (h - h * b / w.max(0.01)) / ss);
                self.poly(&[(0., 0.), (w, 0.), (w - a * w / h.max(0.01), a), (b, a), (b, h - b * h / w.max(0.01)), (0., h)]);
            }
            "corner" => {
                let (a, b) = (ss * self.a("adj1", 50000., 0., h / ss), ss * self.a("adj2", 50000., 0., w / ss));
                self.poly(&[(0., 0.), (b, 0.), (b, h - a), (w, h - a), (w, h), (0., h)]);
                if w > h { self.words(0., h - a, w, h) } else { self.words(0., 0., b, h) }
            }
            "diagStripe" => {
                let a = self.a("adj", 50000., 0., 1.);
                self.poly(&[(0., h * a), (w * a, 0.), (w, 0.), (0., h)]);
                self.words(0., 0., w * (1. + a) / 2., h * (1. + a) / 2.);
            }
            "plaque" => {
                let r = ss * self.a("adj", 16667., 0., 0.5);
                p.go(0., r).arc(r, r, 90., -90.).line(w - r, 0.).arc(r, r, 180., -90.).line(w, h - r);
                p.arc(r, r, 270., -90.).line(r, h).arc(r, r, 0., -90.).close();
                self.put(&p);
                let k = r * std::f32::consts::FRAC_1_SQRT_2;
                self.words(k, k, w - k, h - k);
            }
            "bevel" => {
                let x = ss * self.a("adj", 12500., 0., 0.5);
                let one = |all: &[(f32, f32)]| {
                    let mut p = Pen::default();
                    p.all(all);
                    p
                };
                self.part(&one(&[(x, x), (w - x, x), (w - x, h - x), (x, h - x)]), Shade::Plain, true);
                self.part(&one(&[(0., 0.), (w, 0.), (w - x, x), (x, x)]), Shade::Light, true);
                self.part(&one(&[(0., h), (x, h - x), (w - x, h - x), (w, h)]), Shade::Dark, true);
                self.part(&one(&[(0., 0.), (x, x), (x, h - x), (0., h)]), Shade::Lighter, true);
                self.part(&one(&[(w, 0.), (w, h), (w - x, h - x), (w - x, x)]), Shade::Darker, true);
                p.rect(0., 0., w, h)
                    .rect(x, x, w - x, h - x)
                    .go(0., 0.)
                    .line(x, x)
                    .go(w, 0.)
                    .line(w - x, x)
                    .go(0., h)
                    .line(x, h - x)
                    .go(w, h)
                    .line(w - x, h - x);
                self.open(&p);
                self.words(x, x, w - x, h - x);
            }
            "donut" => {
                let x = ss * self.a("adj", 25000., 0., 0.5);
                p.oval(cx, cy, cx, cy).oval_back(cx, cy, cx - x, cy - x);
                self.put(&p);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "noSmoking" => {
                let x = ss * self.a("adj", 18750., 0., 0.5);
                p.oval(cx, cy, cx, cy);
                let (rx, ry) = (cx - x, cy - x);
                // The bar from the upper left to the lower right cuts the hole in two.
                let t = h.atan2(w);
                let half = (x / 2. / rx.min(ry).max(0.01)).clamp(-1., 1.).asin();
                let at = |a: f32| (cx + rx * a.cos(), cy + ry * a.sin());
                let (a, b) = (t + half, t + std::f32::consts::PI - half);
                let real = |a: f32| (ry * a.sin()).atan2(rx * a.cos()).to_degrees().rem_euclid(360.);
                for turn in [0., std::f32::consts::PI] {
                    let (s, e) = (at(b + turn), at(a + turn));
                    let by = (real(a + turn) - real(b + turn)).rem_euclid(360.) - 360.;
                    p.go(s.0, s.1).arc(rx, ry, real(b + turn), by).line(e.0, e.1).close();
                }
                self.put(&p);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "blockArc" => {
                let (a, b) = (self.deg("adj1", 10_800_000.), self.deg("adj2", 0.));
                let x = ss * self.a("adj3", 25000., 0., 0.5);
                let by = (b - a).rem_euclid(360.);
                let by = if by == 0. { 360. } else { by };
                let (s, e) = (on(cx, cy, cx, cy, a), on(cx, cy, cx - x, cy - x, b));
                p.go(s.0, s.1).arc(cx, cy, a, by).line(e.0, e.1).arc(cx - x, cy - x, b, -by).close();
                self.put(&p);
            }
            "pie" | "chord" | "arc" => {
                let (from, to) = match name {
                    "pie" => (0., 16_200_000.),
                    "chord" => (2_700_000., 16_200_000.),
                    _ => (16_200_000., 0.),
                };
                let (a, b) = (self.deg("adj1", from), self.deg("adj2", to));
                let by = (b - a).rem_euclid(360.);
                let by = if by == 0. { 360. } else { by };
                let s = on(cx, cy, cx, cy, a);
                p.go(s.0, s.1).arc(cx, cy, a, by);
                match name {
                    "pie" => {
                        p.line(cx, cy).close();
                        self.put(&p);
                    }
                    "chord" => {
                        p.close();
                        self.put(&p);
                    }
                    _ => {
                        let line = p.clone();
                        p.line(cx, cy).close();
                        self.both(&p, &line);
                    }
                }
                if name != "arc" {
                    self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
                }
            }
            "teardrop" => {
                let a = self.a("adj", 100_000., 0., 2.);
                let (tx, ty) = (cx + cx * a, cy - cy * a);
                p.go(0., cy).arc(cx, cy, 180., 90.).bend([f32::midpoint(cx, tx), 0., tx, ty]).bend([w, f32::midpoint(cy, ty), w, cy]);
                p.arc(cx, cy, 0., 90.).arc(cx, cy, 90., 90.).close();
                self.put(&p);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "can" | "flowChartMagneticDisk" => {
                let y = if name == "can" { ss * self.a("adj", 25000., 0., h / 2. / ss.max(0.01) * 2.) / 2. } else { h / 6. };
                let mut body = Pen::default();
                body.go(0., y).arc(cx, y, 180., -180.).line(w, h - y).arc(cx, y, 0., 180.).close();
                self.part(&body, Shade::Plain, true);
                let mut lid = Pen::default();
                lid.oval(cx, y, cx, y);
                self.part(&lid, Shade::Lighter, true);
                p.go(w, y).arc(cx, y, 0., 180.).arc(cx, y, 180., 180.).line(w, h - y).arc(cx, y, 0., 180.).line(0., y);
                self.open(&p);
                self.words(0., 2. * y, w, h - y);
            }
            "flowChartMagneticDrum" => {
                let x = w / 6.;
                let mut body = Pen::default();
                body.go(x, 0.).line(w - x, 0.).arc(x, cy, 270., 180.).line(x, h).arc(x, cy, 90., 180.).close();
                self.part(&body, Shade::Plain, true);
                p.go(w - x, h).arc(x, cy, 90., 180.).go(x, 0.).line(w - x, 0.).arc(x, cy, 270., 180.).line(x, h).arc(x, cy, 90., 180.).close();
                self.open(&p);
                self.words(x, 0., w * 2. / 3., h);
            }
            "cube" => {
                let x = ss * self.a("adj", 25000., 0., 1.);
                let one = |all: &[(f32, f32)]| {
                    let mut p = Pen::default();
                    p.all(all);
                    p
                };
                self.part(&one(&[(0., x), (w - x, x), (w - x, h), (0., h)]), Shade::Plain, true);
                self.part(&one(&[(w - x, x), (w, 0.), (w, h - x), (w - x, h)]), Shade::Dark, true);
                self.part(&one(&[(0., x), (x, 0.), (w, 0.), (w - x, x)]), Shade::Light, true);
                p.all(&[(0., x), (x, 0.), (w, 0.), (w, h - x), (w - x, h), (0., h)]).go(0., x).line(w - x, x).line(w, 0.).go(w - x, x).line(w - x, h);
                self.open(&p);
                self.words(0., x, w - x, h);
            }
            "foldedCorner" => {
                let x = ss * self.a("adj", 16667., 0., 0.5);
                let k = x / 5.;
                let mut sheet = Pen::default();
                sheet.all(&[(0., 0.), (w, 0.), (w, h - x), (w - x, h), (0., h)]);
                self.part(&sheet, Shade::Plain, true);
                let mut fold = Pen::default();
                fold.all(&[(w - x, h), (w - x + k, h - x + k), (w, h - x)]);
                self.part(&fold, Shade::Dark, true);
                p.go(w - x, h).line(w - x + k, h - x + k).line(w, h - x).line(w - x, h).line(0., h).line(0., 0.).line(w, 0.).line(w, h - x);
                self.open(&p);
                self.words(0., 0., w, h - x);
            }
            "smileyFace" => {
                let a = self.a("adj", 4653., -0.04653, 0.04653);
                p.oval(cx, cy, cx, cy);
                self.put(&p);
                let mut eyes = Pen::default();
                for x in [6215. / 21600., 13135. / 21600.] {
                    let r = 1125. / 21600.;
                    eyes.oval(w * (x + r), h * 7570. / 21600., w * r, h * r);
                }
                self.part(&eyes, Shade::Dark, false);
                let (y, by) = (h * 16515. / 21600., h * a);
                let mut mouth = Pen::default();
                mouth.go(w * 4969. / 21699., y - by).bend([cx, y + by * 2. + by, w * 16640. / 21600., y - by]);
                self.open(&mouth);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "heart" => {
                let (dx, ox) = (w * 49. / 48., w * 10. / 48.);
                let top = -h / 3.;
                p.go(cx, h / 4.).curve([cx + ox, top, cx + dx, h / 4., cx, h]).curve([cx - dx, h / 4., cx - ox, top, cx, h / 4.]).close();
                self.put(&p);
                self.words(w / 6., h / 4., w * 5. / 6., h * 2. / 3.);
            }
            "lightningBolt" => {
                let all = [
                    (8472, 0),
                    (12860, 6080),
                    (11050, 6797),
                    (16577, 12007),
                    (14767, 12877),
                    (21600, 21600),
                    (10012, 14915),
                    (12222, 13987),
                    (5022, 9705),
                    (7602, 8382),
                    (0, 3890),
                ];
                self.grid(&all, 21600.);
                self.words(w * 0.37, h * 0.32, w * 0.66, h * 0.66);
            }
            "sun" => {
                let a = self.a("adj", 25000., 0.125, 0.46875);
                let (rx, ry) = (w * (0.5 - a), h * (0.5 - a));
                p.oval(cx, cy, rx, ry);
                for i in 0..8 {
                    let t = (i as f32 * 45.).to_radians();
                    let (gap, half) = (1. + 0.125 * 0.5 / (0.5 - a).max(0.05), 0.19f32);
                    let tip = if i % 2 == 0 { 1. } else { 0.904 };
                    let one = |t: f32, k: f32| (cx + rx * k * t.cos(), cy + ry * k * t.sin());
                    p.all(&[one(t - half, gap), (cx + cx * tip * t.cos(), cy + cy * tip * t.sin()), one(t + half, gap)]);
                }
                self.put(&p);
                self.words(cx - rx * 0.7, cy - ry * 0.7, cx + rx * 0.7, cy + ry * 0.7);
            }
            "moon" => {
                let x = w * self.a("adj", 50000., 0., 0.875);
                p.go(w, h).arc(w, cy, 90., 180.);
                // The inner bend goes through the same two corners, and as far to the left as it was pulled.
                let r = (w - x).max(0.01);
                p.curve([w - r * 4. / 3., h * 0.18, w - r * 4. / 3., h * 0.82, w, h]).close();
                self.put(&p);
                self.words(w * 0.13, h * 0.2, x, h * 0.8);
            }
            "cloud" | "cloudCallout" => self.cloud(name == "cloudCallout"),
            "rightArrow" | "leftArrow" | "upArrow" | "downArrow" => {
                let flat = matches!(name, "rightArrow" | "leftArrow");
                let (long, high) = if flat { (w, h) } else { (h, w) };
                let (a, b) = (self.a("adj1", 50000., 0., 1.), ss * self.a("adj2", 50000., 0., long / ss.max(0.01)));
                let all = Self::arrow(long, high, high * a, b);
                self.poly(&self.point(&all, name.trim_end_matches("Arrow")));
                let past = b * a / 1.;
                let r = [0., high * (1. - a) / 2., long - b + past * 0.999, high * (1. + a) / 2.];
                self.put_words(r, name.trim_end_matches("Arrow"));
            }
            "notchedRightArrow" | "stripedRightArrow" => {
                let (a, b) = (self.a("adj1", 50000., 0., 1.), ss * self.a("adj2", 50000., 0., w / ss.max(0.01)));
                let mut all = Self::arrow(w, h, h * a, b);
                if name == "notchedRightArrow" {
                    let x = h * a / 2. * b / (h / 2.).max(0.01);
                    all.push((x, cy));
                    p.all(&all);
                    self.put(&p);
                    self.words(x, h * (1. - a) / 2., w - b + b * a, h * (1. + a) / 2.);
                } else {
                    let (t, l) = (h * (1. - a) / 2., h * (1. + a) / 2.);
                    let x = ss * 5. / 32.;
                    all[0].0 = x;
                    all[6].0 = x;
                    p.rect(0., t, ss / 32., l).rect(ss / 16., t, ss / 8., l).all(&all);
                    self.put(&p);
                    self.words(x, t, w - b + b * a, l);
                }
            }
            "leftRightArrow" | "upDownArrow" => {
                let flat = name == "leftRightArrow";
                let (long, high) = if flat { (w, h) } else { (h, w) };
                let (a, b) = (self.a("adj1", 50000., 0., 1.), ss * self.a("adj2", 50000., 0., long / 2. / ss.max(0.01)));
                let (t, l, m) = (high * (1. - a) / 2., high * (1. + a) / 2., high / 2.);
                let all = [(0., m), (b, 0.), (b, t), (long - b, t), (long - b, 0.), (long, m), (long - b, high), (long - b, l), (b, l), (b, high)];
                let way = if flat { "right" } else { "down" };
                self.poly(&self.point(&all, way));
                self.put_words([b - b * a, t, long - b + b * a, l], way);
            }
            "quadArrow" => {
                let b = self.a("adj2", 22500., 0., 0.5);
                let a = self.a("adj1", 22500., 0., b * 2.);
                let c = self.a("adj3", 22500., 0., (1. - 2. * b) / 2.);
                let (a, b, c) = (ss * a / 2., ss * b, ss * c);
                self.poly(&[
                    (0., cy),
                    (c, cy - b),
                    (c, cy - a),
                    (cx - a, cy - a),
                    (cx - a, c),
                    (cx - b, c),
                    (cx, 0.),
                    (cx + b, c),
                    (cx + a, c),
                    (cx + a, cy - a),
                    (w - c, cy - a),
                    (w - c, cy - b),
                    (w, cy),
                    (w - c, cy + b),
                    (w - c, cy + a),
                    (cx + a, cy + a),
                    (cx + a, h - c),
                    (cx + b, h - c),
                    (cx, h),
                    (cx - b, h - c),
                    (cx - a, h - c),
                    (cx - a, cy + a),
                    (c, cy + a),
                    (c, cy + b),
                ]);
                self.words(a, cy - a, w - a, cy + a);
            }
            "leftRightUpArrow" => {
                let b = self.a("adj2", 25000., 0., 0.5);
                let a = self.a("adj1", 25000., 0., b * 2.);
                let c = self.a("adj3", 25000., 0., 1. - 2. * b);
                let (a, b, c) = (ss * a / 2., ss * b, ss * c);
                let y = h - b;
                self.poly(&[
                    (0., y),
                    (c, y - b),
                    (c, y - a),
                    (cx - a, y - a),
                    (cx - a, c),
                    (cx - b, c),
                    (cx, 0.),
                    (cx + b, c),
                    (cx + a, c),
                    (cx + a, y - a),
                    (w - c, y - a),
                    (w - c, y - b),
                    (w, y),
                    (w - c, h),
                    (w - c, y + a),
                    (c, y + a),
                    (c, h),
                ]);
                self.words(a, y - a, w - a, y + a);
            }
            "leftUpArrow" => {
                let b = self.a("adj2", 25000., 0., 0.5);
                let a = self.a("adj1", 25000., 0., b * 2.);
                let c = self.a("adj3", 25000., 0., 1. - 2. * b);
                let (a, b, c) = (ss * a / 2., ss * b, ss * c);
                let (x, y) = (w - b, h - b);
                self.poly(&[
                    (0., y),
                    (c, y - b),
                    (c, y - a),
                    (x - a, y - a),
                    (x - a, c),
                    (x - b, c),
                    (x, 0.),
                    (w, c),
                    (x + a, c),
                    (x + a, y + a),
                    (c, y + a),
                    (c, h),
                ]);
                self.words(a, y - a, x + a, y + a);
            }
            "bentUpArrow" => {
                let (a, b, c) = (ss * self.a("adj1", 25000., 0., 0.5), ss * self.a("adj2", 25000., 0., 0.5), ss * self.a("adj3", 25000., 0., 0.5));
                let x = w - b;
                self.poly(&[
                    (0., h - a),
                    (x - a / 2., h - a),
                    (x - a / 2., c),
                    (x - b, c),
                    (x, 0.),
                    (w, c),
                    (x + a / 2., c),
                    (x + a / 2., h),
                    (0., h),
                ]);
                self.words(0., h - a, x + a / 2., h);
            }
            "bentArrow" => {
                let b = self.a("adj2", 25000., 0., 0.5);
                let a = ss * self.a("adj1", 25000., 0., b * 2.);
                let (b, c) = (ss * b, ss * self.a("adj3", 25000., 0., 0.5));
                let t = b - a / 2.;
                let r = (ss * self.a("adj4", 43750., 0., 9.)).min(w - c).min(h - t);
                let i = (r - a).max(0.);
                p.go(0., h).line(0., t + r).arc(r, r, 180., 90.).line(w - c, t).line(w - c, 0.).line(w, b).line(w - c, 2. * b).line(w - c, t + a);
                p.line(a + i, t + a).arc(i, i, 270., -90.).line(a, h).close();
                self.put(&p);
            }
            "uturnArrow" => {
                let b = self.a("adj2", 25000., 0., 0.25);
                let a = ss * self.a("adj1", 25000., 0., b * 2.);
                let (b, c) = (ss * b, ss * self.a("adj3", 25000., 0., h / ss.max(0.01)));
                let y = h * self.a("adj5", 75000., 0., 1.);
                let x = w - 2. * b;
                let (l, r) = (x + b - a / 2., x + b + a / 2.);
                let top = y - c;
                let k = (ss * self.a("adj4", 43750., 0., 9.)).min(r / 2.).min(top.max(0.));
                let i = (k - a).max(0.);
                p.go(0., h)
                    .line(0., k)
                    .arc(k, k, 180., 90.)
                    .line(r - k, 0.)
                    .arc(k, k, 270., 90.)
                    .line(r, top)
                    .line(w, top)
                    .line(x + b, y)
                    .line(x, top);
                p.line(l, top).line(l, a + i).arc(i, i, 0., -90.).line(a + i, a).arc(i, i, 270., -90.).line(a, h).close();
                self.put(&p);
            }
            "rightArrowCallout" | "leftArrowCallout" | "upArrowCallout" | "downArrowCallout" => {
                let way = name.trim_end_matches("ArrowCallout");
                let flat = matches!(way, "right" | "left");
                let (long, high) = if flat { (w, h) } else { (h, w) };
                let b = self.a("adj2", 25000., 0., high / 2. / ss.max(0.01));
                let a = ss * self.a("adj1", 25000., 0., b * 2.) / 2.;
                let c = ss * self.a("adj3", 25000., 0., long / ss.max(0.01));
                let b = ss * b;
                let x = long * self.a("adj4", 64977., 0., 1. - c / long.max(0.01));
                let m = high / 2.;
                let all = [
                    (0., 0.),
                    (x, 0.),
                    (x, m - a),
                    (long - c, m - a),
                    (long - c, m - b),
                    (long, m),
                    (long - c, m + b),
                    (long - c, m + a),
                    (x, m + a),
                    (x, high),
                    (0., high),
                ];
                self.poly(&self.point(&all, way));
                self.put_words([0., 0., x, high], way);
            }
            "leftRightArrowCallout" | "upDownArrowCallout" => {
                let way = if name == "leftRightArrowCallout" { "right" } else { "down" };
                let (long, high) = if way == "right" { (w, h) } else { (h, w) };
                let b = self.a("adj2", 25000., 0., high / 2. / ss.max(0.01));
                let a = ss * self.a("adj1", 25000., 0., b * 2.) / 2.;
                let c = ss * self.a("adj3", 25000., 0., long / 2. / ss.max(0.01));
                let b = ss * b;
                let half = long * self.a("adj4", 48123., 0., 1.) / 2.;
                let (m, l, r) = (high / 2., long / 2. - half, long / 2. + half);
                let all = [
                    (0., m),
                    (c, m - b),
                    (c, m - a),
                    (l, m - a),
                    (l, 0.),
                    (r, 0.),
                    (r, m - a),
                    (long - c, m - a),
                    (long - c, m - b),
                    (long, m),
                    (long - c, m + b),
                    (long - c, m + a),
                    (r, m + a),
                    (r, high),
                    (l, high),
                    (l, m + a),
                    (c, m + a),
                    (c, m + b),
                ];
                self.poly(&self.point(&all, way));
                self.put_words([l, 0., r, high], way);
            }
            "quadArrowCallout" => {
                let b = self.a("adj2", 18515., 0., 0.5);
                let a = ss * self.a("adj1", 18515., 0., b * 2.) / 2.;
                let c = ss * self.a("adj3", 18515., 0., 0.5 - b);
                let (b, k) = (ss * b, self.a("adj4", 48123., 0., 1.) / 2.);
                let (l, r, t, l2) = (cx - w * k, cx + w * k, cy - h * k, cy + h * k);
                self.poly(&[
                    (0., cy),
                    (c, cy - b),
                    (c, cy - a),
                    (l, cy - a),
                    (l, t),
                    (cx - a, t),
                    (cx - a, c),
                    (cx - b, c),
                    (cx, 0.),
                    (cx + b, c),
                    (cx + a, c),
                    (cx + a, t),
                    (r, t),
                    (r, cy - a),
                    (w - c, cy - a),
                    (w - c, cy - b),
                    (w, cy),
                    (w - c, cy + b),
                    (w - c, cy + a),
                    (r, cy + a),
                    (r, l2),
                    (cx + a, l2),
                    (cx + a, h - c),
                    (cx + b, h - c),
                    (cx, h),
                    (cx - b, h - c),
                    (cx - a, h - c),
                    (cx - a, l2),
                    (l, l2),
                    (l, cy + a),
                    (c, cy + a),
                    (c, cy + b),
                ]);
                self.words(l, t, r, l2);
            }
            "circularArrow" | "leftCircularArrow" | "leftRightCircularArrow" => self.circular(name),
            "curvedRightArrow" | "curvedLeftArrow" | "curvedUpArrow" | "curvedDownArrow" => self.curved(name),
            "swooshArrow" => {
                p.go(0., h)
                    .curve([w * 0.15, h * 0.6, w * 0.45, h * 0.3, w * 0.76, h * 0.17])
                    .line(w * 0.74, 0.)
                    .line(w, h * 0.17)
                    .line(w * 0.83, h * 0.5);
                p.line(w * 0.8, h * 0.34).curve([w * 0.5, h * 0.42, w * 0.2, h * 0.7, 0., h]).close();
                self.put(&p);
            }
            "homePlate" | "flowChartOffpageConnector" => {
                if name == "homePlate" {
                    let x = w - ss * self.a("adj", 50000., 0., w / ss.max(0.01));
                    self.poly(&[(0., 0.), (x, 0.), (w, cy), (x, h), (0., h)]);
                    self.words(0., 0., f32::midpoint(x, w), h);
                } else {
                    self.poly(&[(0., 0.), (w, 0.), (w, h * 0.8), (cx, h), (0., h * 0.8)]);
                    self.words(0., 0., w, h * 0.8);
                }
            }
            "chevron" => {
                let x = ss * self.a("adj", 50000., 0., w / ss.max(0.01));
                self.poly(&[(0., 0.), (w - x, 0.), (w, cy), (w - x, h), (0., h), (x, cy)]);
                if w > 2. * x { self.words(x, 0., w - x, h) } else { self.words(w / 4., 0., w * 0.75, h) }
            }
            "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" => self.wedge(name),
            "leftBracket" | "rightBracket" => {
                let y = ss * self.a("adj", 8333., 0., h / 2. / ss.max(0.01));
                if name == "leftBracket" {
                    p.go(w, h).arc(w, y, 90., 90.).line(0., y).arc(w, y, 180., 90.);
                } else {
                    p.go(0., 0.).arc(w, y, 270., 90.).line(w, h - y).arc(w, y, 0., 90.);
                }
                let line = p.clone();
                p.close();
                self.both(&p, &line);
                let (x, k) = (w * OUT, y * OUT);
                if name == "leftBracket" { self.words(x, k, w, h - k) } else { self.words(0., k, w - x, h - k) }
            }
            "leftBrace" | "rightBrace" => {
                let at = self.a("adj2", 50000., 0., 1.);
                let y = ss * self.a("adj1", 8333., 0., at.min(1. - at) / 2. * h / ss.max(0.01));
                let m = h * at;
                if name == "leftBrace" {
                    p.go(w, h).arc(cx, y, 90., 90.).line(cx, m + y).arc(cx, y, 0., -90.).arc(cx, y, 90., -90.).line(cx, y).arc(cx, y, 180., 90.);
                } else {
                    p.go(0., 0.)
                        .arc(cx, y, 270., 90.)
                        .line(cx, m - y)
                        .arc(cx, y, 180., -90.)
                        .arc(cx, y, 270., -90.)
                        .line(cx, h - y)
                        .arc(cx, y, 0., 90.);
                }
                let line = p.clone();
                p.close();
                self.both(&p, &line);
                let k = y * OUT;
                if name == "leftBrace" { self.words(cx * (1. + OUT), k, w, h - k) } else { self.words(0., k, cx * (1. - OUT), h - k) }
            }
            "bracketPair" => {
                let r = ss * self.a("adj", 16667., 0., 0.5);
                let mut all = Pen::default();
                all.round(0., 0., w, h, r);
                p.go(r, h).arc(r, r, 90., 90.).line(0., r).arc(r, r, 180., 90.).go(w - r, 0.).arc(r, r, 270., 90.).line(w, h - r).arc(r, r, 0., 90.);
                self.both(&all, &p);
                self.words(r * OUT, r * OUT, w - r * OUT, h - r * OUT);
            }
            "bracePair" => {
                let r = ss * self.a("adj", 8333., 0., 0.25);
                let left = |p: &mut Pen| {
                    p.arc(r, r, 90., 90.).line(r, cy + r).arc(r, r, 0., -90.).arc(r, r, 90., -90.).line(r, r).arc(r, r, 180., 90.);
                };
                let right = |p: &mut Pen| {
                    p.arc(r, r, 270., 90.).line(w - r, cy - r).arc(r, r, 180., -90.).arc(r, r, 270., -90.).line(w - r, h - r).arc(r, r, 0., 90.);
                };
                let mut all = Pen::default();
                all.go(2. * r, h);
                left(&mut all);
                all.line(w - 2. * r, 0.);
                right(&mut all);
                all.close();
                p.go(2. * r, h);
                left(&mut p);
                p.go(w - 2. * r, 0.);
                right(&mut p);
                self.both(&all, &p);
                self.words(r * 1.3, r * OUT, w - r * 1.3, h - r * OUT);
            }
            "ribbon" | "ribbon2" => self.ribbon(name == "ribbon2"),
            "ellipseRibbon" | "ellipseRibbon2" => self.bent_ribbon(name == "ellipseRibbon2"),
            "leftRightRibbon" => {
                let c = self.a("adj3", 16667., 0., 0.33333);
                let a = self.a("adj1", 50000., 0., 1. - c) * h / 2.;
                let b = ss * self.a("adj2", 50000., 0., w / 2. / ss.max(0.01));
                let k = h * c;
                let (t, l) = (h / 2. - k / 2., h / 2. + k / 2.);
                let r = (w / 32.).min(k / 4.).max(0.);
                let one = [(0., t), (b, t - a - (h / 2. - a - k / 2.).max(0.)), (b, t - a), (cx, t - a), (cx, t + a), (b, t + a), (b, h - k)];
                p.all(&one);
                self.put(&p);
                let mut q = Pen::default();
                q.all(&[(w, l), (w - b, h), (w - b, l + a), (cx - r, l + a), (cx - r, l - a), (w - b, l - a), (w - b, k)]);
                self.put(&q);
                self.words(b, t - a, w - b, l + a);
            }
            "verticalScroll" | "horizontalScroll" => self.scroll(name == "verticalScroll"),
            "wave" | "doubleWave" | "flowChartPunchedTape" => {
                let (y, x, n) = match name {
                    "wave" => (h * self.a("adj1", 12500., 0., 0.2), w * self.a("adj2", 0., -0.1, 0.1), 1),
                    "doubleWave" => (h * self.a("adj1", 6250., 0., 0.125), w * self.a("adj2", 0., -0.1, 0.1), 2),
                    _ => (h / 10., 0., 1),
                };
                let up = if name == "flowChartPunchedTape" { -1. } else { 1. };
                let (l, r) = ((2. * x).max(0.), w + (2. * x).min(0.));
                let (bl, br) = ((-2. * x).max(0.), w - (2. * x).max(0.));
                let k = y * 10. / 3. * up;
                let long = (r - l) / n as f32;
                p.go(l, y);
                for i in 0..n {
                    let s = l + long * i as f32;
                    p.curve([s + long / 3., y - k, s + long * 2. / 3., y + k, s + long, y]);
                }
                p.line(br, h - y);
                let long = (br - bl) / n as f32;
                for i in 0..n {
                    let s = br - long * i as f32;
                    p.curve([s - long / 3., h - y + k, s - long * 2. / 3., h - y - k, s - long, h - y]);
                }
                p.close();
                self.put(&p);
                self.words(l.max(bl), 2. * y, r.min(br), h - 2. * y);
            }
            "gear6" => self.gear(6),
            "gear9" => self.gear(9),
            "funnel" => {
                let y = h / 4.;
                p.go(0., y).arc(cx, y, 180., 180.).line(w * 0.62, h * 0.93).arc(w * 0.12, h * 0.07, 0., 180.).close();
                let d = ss / 20.;
                p.oval_back(cx, y, cx - d, y - d);
                self.put(&p);
            }
            "chartPlus" | "chartStar" | "chartX" => {
                p.rect(0., 0., w, h);
                self.part(&p, Shade::Plain, true);
                let mut l = Pen::default();
                if name != "chartPlus" {
                    l.go(0., 0.).line(w, h).go(w, 0.).line(0., h);
                }
                if name != "chartX" {
                    l.go(cx, 0.).line(cx, h);
                }
                if name == "chartPlus" {
                    l.go(0., cy).line(w, cy);
                }
                self.open(&l);
            }
            "borderCallout1" | "callout1" | "accentCallout1" | "accentBorderCallout1" => self.callout(name, &[18750., -8333., 112_500., -38333.]),
            "borderCallout2" | "callout2" | "accentCallout2" | "accentBorderCallout2" => {
                self.callout(name, &[18750., -8333., 18750., -16667., 112_500., -46667.]);
            }
            "borderCallout3" | "callout3" | "accentCallout3" | "accentBorderCallout3" => {
                self.callout(name, &[18750., -8333., 18750., -16667., 100_000., -16667., 112_963., -8333.]);
            }
            n if n.starts_with("flowChart") => self.flow(n),
            n if n.starts_with("actionButton") => self.button(n),
            _ => {
                p.rect(0., 0., w, h);
                self.put(&p);
            }
        }
    }

    fn grid(&mut self, all: &[(i32, i32)], of: f32) {
        let all: Vec<_> = all.iter().map(|q| (q.0 as f32 * self.w / of, q.1 as f32 * self.h / of)).collect();
        self.poly(&all);
    }

    /// Places of something that points to the right, for something that points another way.
    fn point(&self, all: &[(f32, f32)], way: &str) -> Vec<(f32, f32)> {
        let one = |&(x, y): &(f32, f32)| match way {
            "left" => (self.w - x, y),
            "up" => (y, self.h - x),
            "down" => (y, x),
            _ => (x, y),
        };
        all.iter().map(one).collect()
    }

    fn put_words(&mut self, [l, t, r, b]: [f32; 4], way: &str) {
        let p = self.point(&[(l, t), (r, b)], way);
        self.words(p[0].0.min(p[1].0), p[0].1.min(p[1].1), p[0].0.max(p[1].0), p[0].1.max(p[1].1));
    }

    fn cloud(&mut self, speaks: bool) {
        let (w, h) = (self.w, self.h);
        let (x, y) = (|v: f32| v * w / 43200., |v: f32| v * h / 43200.);
        let mut p = Pen::default();
        p.go(x(3900.), y(14370.));
        for (a, b, s, by) in [
            (6753., 9190., -11_429_249., 7_426_832.),
            (5333., 7267., -8_646_143., 5_396_714.),
            (4365., 5945., -8_748_475., 5_983_381.),
            (4857., 6595., -7_859_164., 7_034_504.),
            (5333., 7273., -4_722_533., 6_541_615.),
            (6775., 9220., -2_776_035., 7_816_140.),
            (5785., 7867., 37501., 6_842_000.),
            (6752., 9215., 1_347_096., 6_910_353.),
            (7720., 10543., 3_974_558., 4_542_661.),
            (4360., 5918., -16_496_525., 8_804_134.),
            (4345., 5945., -14_809_710., 9_151_131.),
        ] {
            p.arc(x(a), y(b), s / 60000., by / 60000.);
        }
        p.close();
        self.put(&p);
        if speaks {
            let (tx, ty) = (w / 2. + w * self.a("adj1", -20833., -99., 99.), h / 2. + h * self.a("adj2", 62500., -99., 99.));
            let mut q = Pen::default();
            let r = self.ss * 1800. / 21600.;
            let (cx, cy) = (w / 2., h / 2.);
            let t = (ty - cy).atan2(tx - cx);
            let edge = (cx + w * 0.46 * t.cos(), cy + h * 0.46 * t.sin());
            for (part, r) in [(0.18, r), (0.62, r * 2. / 3.), (1., r / 3.)] {
                q.oval(edge.0 + (tx - edge.0) * part, edge.1 + (ty - edge.1) * part, r, r);
            }
            self.put(&q);
        }
        let mut l = Pen::default();
        for (gx, gy, a, b, s, by) in [
            (4693., 26177., 4345., 5945., 5_204_520., 1_585_770.),
            (6928., 34899., 4360., 5918., 4_416_628., 686_848.),
            (16478., 39090., 6752., 9215., 8_257_449., 844_866.),
            (28827., 34751., 6752., 9215., 387_196., 959_901.),
            (34129., 22954., 5785., 7867., -4_217_541., 4_255_042.),
            (41798., 15354., 5333., 7273., 1_819_082., 1_665_090.),
            (38324., 5426., 4857., 6595., -824_660., 891_534.),
            (29078., 3952., 4857., 6595., -8_950_887., 1_091_722.),
            (22141., 4720., 4365., 5945., -9_809_656., 1_061_181.),
            (14000., 5192., 6753., 9190., -4_002_417., 739_161.),
            (4127., 15789., 6753., 9190., 9_459_261., 711_490.),
        ] {
            l.go(x(gx), y(gy)).arc(x(a), y(b), s / 60000., by / 60000.);
        }
        self.open(&l);
        self.words(w * 2977. / 21600., h * 3262. / 21600., w * 17087. / 21600., h * 17337. / 21600.);
    }

    fn circular(&mut self, name: &str) {
        let (w, h, ss) = (self.w, self.h, self.ss);
        let (cx, cy) = (w / 2., h / 2.);
        let left = name == "leftCircularArrow";
        let two = name == "leftRightCircularArrow";
        let head = ss * self.a("adj5", 12500., 0., 0.25);
        let thick = ss * self.a("adj1", 12500., 0., head * 2. / ss.max(0.01));
        let tip = self.deg("adj2", if left { -1_142_319. } else { 1_142_319. }).abs();
        let end = self.deg("adj3", if left { 1_142_319. } else { 20_457_681. });
        let start = self.deg("adj4", if two { 11_942_319. } else { 10_800_000. });
        let (rx, ry) = (cx - head, cy - head);
        let (ox, oy, ix, iy) = (rx + thick / 2., ry + thick / 2., rx - thick / 2., ry - thick / 2.);
        let way = if left { -1. } else { 1. };
        let by = if left { (start - end).rem_euclid(360.) } else { (end - start).rem_euclid(360.) };
        let mut p = Pen::default();
        let far = |a: f32, x: f32, y: f32| on(cx, cy, x, y, a);
        let s = far(start, ox, oy);
        if two {
            let q = far(start, rx - head, ry - head);
            let t = far(start - tip * way, rx, ry);
            let o = far(start, rx + head, ry + head);
            p.go(q.0, q.1).line(t.0, t.1).line(o.0, o.1).line(s.0, s.1);
        } else {
            p.go(s.0, s.1);
        }
        p.arc(ox, oy, start, by * way);
        let (o, t, i, e) = (far(end, rx + head, ry + head), far(end + tip * way, rx, ry), far(end, rx - head, ry - head), far(end, ix, iy));
        p.line(o.0, o.1).line(t.0, t.1).line(i.0, i.1).line(e.0, e.1).arc(ix, iy, end, -by * way).close();
        self.put(&p);
    }

    fn curved(&mut self, name: &str) {
        let way = match name {
            "curvedLeftArrow" => "left",
            "curvedUpArrow" => "up",
            "curvedDownArrow" => "down",
            _ => "right",
        };
        let flat = matches!(way, "right" | "left");
        // Drawn as the one that comes from above and points to the right.
        let (w, h) = if flat { (self.w, self.h) } else { (self.h, self.w) };
        let ss = self.ss;
        let b = ss * self.a("adj2", 50000., 0., h / 2. / ss.max(0.01));
        let a = ss * self.a("adj1", 25000., 0., b * 2. / ss.max(0.01));
        let c = ss * self.a("adj3", 25000., 0., w / ss.max(0.01));
        let y = h - b / 2.;
        let r = ((y + a / 2. - a) / 2.).max(0.01);
        let turn = |s: &[Step], me: &Self| -> Vec<Step> {
            let one = |x: f32, y: f32| match way {
                "left" => (me.w - x, y),
                "up" => (me.w - y, me.h - x),
                "down" => (me.w - y, x),
                _ => (x, y),
            };
            s.iter()
                .map(|s| match *s {
                    Step::Go(x, y) => Step::Go(one(x, y).0, one(x, y).1),
                    Step::Line(x, y) => Step::Line(one(x, y).0, one(x, y).1),
                    Step::Curve([a, b, c, d, e, f]) => {
                        let (p, q, r) = (one(a, b), one(c, d), one(e, f));
                        Step::Curve([p.0, p.1, q.0, q.1, r.0, r.1])
                    }
                    Step::Close => Step::Close,
                })
                .collect()
        };
        let mut front = Pen::default();
        // The lower half, with the head
        let (x, k) = (w - c, y - a / 2. - r);
        front
            .go(0., r)
            .curve([0., r + r * 0.55, w * 0.3, y - a / 2. - k * 0.08, x, y - a / 2.])
            .line(x, y - b / 2.)
            .line(w, y)
            .line(x, h)
            .line(x, y + a / 2.);
        front.curve([w * 0.3, y + a / 2. - k * 0.08, 0., r + a + r * 0.55, 0., r + a]).close();
        let mut back = Pen::default();
        back.go(w, 0.).curve([w * 0.45, 0., 0., r * 0.45, 0., r]).line(0., r + a).curve([0., a + r * 0.45, w * 0.45, a, w, a]).close();
        let parts = [(turn(&back.steps, self), Shade::Dark), (turn(&front.steps, self), Shade::Plain)];
        for (steps, shade) in parts {
            self.made.parts.push(Part { bare: false, shade, steps });
        }
    }

    fn wedge(&mut self, name: &str) {
        let (w, h, ss) = (self.w, self.h, self.ss);
        let (cx, cy) = (w / 2., h / 2.);
        let (dx, dy) = (w * self.a("adj1", -20833., -999., 999.), h * self.a("adj2", 62500., -999., 999.));
        let (tx, ty) = (cx + dx, cy + dy);
        let mut p = Pen::default();
        if name == "wedgeEllipseCallout" {
            let t = (dy * w).atan2(dx * h);
            let half = 11f32.to_radians();
            let at = |a: f32| (cx + cx * a.cos(), cy + cy * a.sin());
            let real = |a: f32| (cy * a.sin()).atan2(cx * a.cos()).to_degrees().rem_euclid(360.);
            let (s, e) = (t + half, t - half);
            let q = at(s);
            let by = (real(e) - real(s)).rem_euclid(360.);
            p.go(tx, ty).line(q.0, q.1).arc(cx, cy, real(s), by).close();
            self.put(&p);
            self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            return;
        }
        let r = if name == "wedgeRoundRectCallout" { ss * self.a("adj3", 16667., 0., 0.5) } else { 0. };
        // Out of the side it is furthest from, at the end that is nearer.
        let flat = (dy * w).abs() < (dx * h).abs();
        let (px, py) = (if dx > 0. { 7. } else { 2. } / 12., if dy > 0. { 7. } else { 2. } / 12.);
        let tip = |p: &mut Pen, on: bool, a: (f32, f32), b: (f32, f32)| {
            if on {
                p.line(a.0, a.1).line(tx, ty).line(b.0, b.1);
            }
        };
        let gap = 3. / 12.;
        p.go(0., r).arc(r, r, 180., 90.);
        tip(&mut p, !flat && dy <= 0., (w * px, 0.), (w * (px + gap), 0.));
        p.line(w - r, 0.).arc(r, r, 270., 90.);
        tip(&mut p, flat && dx > 0., (w, h * py), (w, h * (py + gap)));
        p.line(w, h - r).arc(r, r, 0., 90.);
        tip(&mut p, !flat && dy > 0., (w * (px + gap), h), (w * px, h));
        p.line(r, h).arc(r, r, 90., 90.);
        tip(&mut p, flat && dx <= 0., (0., h * (py + gap)), (0., h * py));
        p.close();
        self.put(&p);
        self.words(r * OUT, r * OUT, w - r * OUT, h - r * OUT);
    }

    /// Words in a box and a line that leads from them to something.
    fn callout(&mut self, name: &str, usual: &[f32]) {
        let (w, h) = (self.w, self.h);
        let mut p = Pen::default();
        p.rect(0., 0., w, h);
        self.part(&p, Shade::Plain, !name.to_lowercase().contains("border"));
        let at: Vec<f32> = usual.iter().enumerate().map(|(i, u)| self.a(&format!("adj{}", i + 1), *u, -999., 999.)).collect();
        let mut l = Pen::default();
        if name.starts_with("accent") {
            l.go(w * at[1], 0.).line(w * at[1], h);
        }
        for (i, q) in at.chunks(2).enumerate() {
            if i == 0 {
                l.go(w * q[1], h * q[0])
            } else {
                l.line(w * q[1], h * q[0])
            };
        }
        self.open(&l);
    }

    fn ribbon(&mut self, up: bool) {
        let (w, h) = (self.w, self.h);
        let y = h * self.a("adj1", 16667., 0., 0.33333);
        let half = w * self.a("adj2", 50000., 0.25, 0.75) / 2.;
        let (cx, k, r) = (w / 2., w / 8., w / 32.);
        let (l, e) = (cx - half, cx + half);
        let c = (y / 4.).min(h / 32.);
        let f = |q: &mut Pen, all: &[(f32, f32)]| {
            let all: Vec<_> = all.iter().map(|&(x, v)| (x, if up { h - v } else { v })).collect();
            q.all(&all);
        };
        let _ = (r, c);
        for x in [false, true] {
            let m = |v: f32| if x { w - v } else { v };
            let mut tail = Pen::default();
            f(&mut tail, &[(m(0.), 0.), (m(l + k), 0.), (m(l + k), h - y), (m(0.), h - y), (m(k), (h - y) / 2.)]);
            self.part(&tail, Shade::Plain, false);
        }
        for x in [false, true] {
            let m = |v: f32| if x { w - v } else { v };
            let mut fold = Pen::default();
            f(&mut fold, &[(m(l), y), (m(l + k), h - y), (m(l + k), y)]);
            self.part(&fold, Shade::Darker, false);
        }
        let mut front = Pen::default();
        f(&mut front, &[(l, y), (e, y), (e, h), (l, h)]);
        self.part(&front, Shade::Plain, false);
        if up { self.words(l, 0., e, h - y) } else { self.words(l, y, e, h) }
    }

    fn bent_ribbon(&mut self, up: bool) {
        let (w, h) = (self.w, self.h);
        let a = h * self.a("adj1", 25000., 0., 1.);
        let half = w * self.a("adj2", 50000., 0.25, 0.75) / 2.;
        let dip = h * self.a("adj3", 12500., 0., 1.).min(a / h.max(0.01));
        let (cx, k) = (w / 2., w / 8.);
        let (l, e) = (cx - half, cx + half);
        // How low the bend hangs at some place
        let sag = |x: f32| dip * 4. * (x / w) * (1. - x / w);
        let y = |v: f32| if up { h - v } else { v };
        let bend = |p: &mut Pen, from: f32, to: f32, top: f32, first: bool| {
            for i in 0..=8 {
                let x = from + (to - from) * i as f32 / 8.;
                let v = y(top + sag(x));
                if i == 0 && first {
                    p.go(x, v)
                } else {
                    p.line(x, v)
                };
            }
        };
        let high = h - dip - (a - dip);
        for x in [false, true] {
            let mut p = Pen::default();
            let (s, t, n) = if x { (w, e - k, w - k) } else { (0., l + k, k) };
            bend(&mut p, s, t, 0., true);
            bend(&mut p, t, s, high, false);
            p.line(n, y(high / 2. + sag(n))).close();
            self.part(&p, Shade::Plain, false);
        }
        let top = a - dip;
        for x in [false, true] {
            let (s, t) = if x { (e, e - k) } else { (l, l + k) };
            let mut p = Pen::default();
            p.go(s, y(top + sag(s))).line(t, y(top + sag(t))).line(t, y(high + sag(t))).close();
            self.part(&p, Shade::Darker, false);
        }
        let mut p = Pen::default();
        bend(&mut p, l, e, top, true);
        bend(&mut p, e, l, h - dip, false);
        p.close();
        self.part(&p, Shade::Plain, false);
        if up { self.words(l, h - top - high, e, h - top - sag(l)) } else { self.words(l, top + dip, e, h - dip + sag(l)) }
    }

    fn scroll(&mut self, stands: bool) {
        // Drawn standing; one that lies is the same with its sides exchanged.
        let (w, h) = if stands { (self.w, self.h) } else { (self.h, self.w) };
        let r = self.ss * self.a("adj", 12500., 0., 0.25);
        let half = r / 2.;
        let turn = |s: Vec<Step>| -> Vec<Step> { if stands { s } else { crate::pen::Affine([0., 1., 1., 0., 0., 0.]).steps(&s) } };
        let mut p = Pen::default();
        p.go(half, h).arc(half, half, 90., -90.).line(r, r).line(r, half).arc(half, half, 180., 90.).line(w - half, 0.).arc(half, half, 270., 180.);
        p.line(w - r, r).line(w - r, h - half).arc(half, half, 0., 90.).close();
        let mut end = Pen::default();
        end.go(half, h).arc(half, half, 90., 180.).arc(half / 2., half / 2., 270., 180.).line(r, h - half).arc(half, half, 0., 90.).close();
        let mut line = Pen::default();
        line.go(r + half, r).arc(half, half, 90., -90.).line(r + half, half).go(r + half, r).line(w - r, r).go(r, h - half).arc(half, half, 0., 90.);
        for (steps, shade) in [(p.steps, Shade::Plain), (end.steps, Shade::Dark)] {
            self.made.parts.push(Part { bare: false, shade, steps: turn(steps) });
        }
        self.made.parts.push(Part { bare: false, shade: Shade::None, steps: turn(line.steps) });
        if stands { self.words(r, r, w - r, h) } else { self.words(r, r, h, w - r) }
    }

    fn gear(&mut self, teeth: usize) {
        let (w, h, ss) = (self.w, self.h, self.ss);
        let (cx, cy) = (w / 2., h / 2.);
        let high = ss * self.a("adj1", if teeth == 6 { 15000. } else { 10000. }, 0., 0.2);
        let (rx, ry) = (cx - high, cy - high);
        let one = 360. / teeth as f32;
        let (root, tip) = (one * 0.3, one * 0.17);
        let all: Vec<_> = (0..teeth)
            .flat_map(|i| {
                let t = i as f32 * one - 90. + if teeth == 6 { one / 2. } else { 0. };
                let at = |a: f32, x: f32, y: f32| {
                    let a = a.to_radians();
                    (cx + x * a.cos(), cy + y * a.sin())
                };
                [at(t - root, rx, ry), at(t - tip, cx, cy), at(t + tip, cx, cy), at(t + root, rx, ry)]
            })
            .collect();
        self.poly(&all);
        self.words(cx - rx * 0.7, cy - ry * 0.7, cx + rx * 0.7, cy + ry * 0.7);
    }

    fn flow(&mut self, name: &str) {
        let (w, h) = (self.w, self.h);
        let (cx, cy) = (w / 2., h / 2.);
        let mut p = Pen::default();
        match name {
            "flowChartPredefinedProcess" | "flowChartInternalStorage" => {
                p.rect(0., 0., w, h);
                self.put(&p);
                let mut l = Pen::default();
                if name == "flowChartPredefinedProcess" {
                    l.go(w / 8., 0.).line(w / 8., h).go(w * 7. / 8., 0.).line(w * 7. / 8., h);
                    self.words(w / 8., 0., w * 7. / 8., h);
                } else {
                    l.go(w / 8., 0.).line(w / 8., h).go(0., h / 8.).line(w, h / 8.);
                    self.words(w / 8., h / 8., w, h);
                }
                self.open(&l);
            }
            "flowChartDocument" => {
                p.go(0., 0.).line(w, 0.).line(w, h * 17322. / 21600.);
                p.curve([w / 2., h * 17322. / 21600., w / 2., h * 23922. / 21600., 0., h * 20172. / 21600.]).close();
                self.put(&p);
                self.words(0., 0., w, h * 17322. / 21600.);
            }
            "flowChartMultidocument" => {
                let (x, y) = (|v: f32| v * w / 21600., |v: f32| v * h / 21600.);
                for (l, t) in [(2972., 0.), (1532., 1815.), (0., 3675.)] {
                    let r = l + 18628.;
                    let mut p = Pen::default();
                    let b = t + 14126.;
                    p.go(x(l), y(t)).line(x(r), y(t)).line(x(r), y(b));
                    p.curve([x(l + 9298.), y(b), x(l + 9298.), y(b + 5563.), x(l), y(b + 2351.)]).close();
                    self.put(&p);
                }
                self.words(0., h * 3675. / 21600., w * 18595. / 21600., h * 18022. / 21600.);
            }
            "flowChartTerminator" => {
                let (rx, ry) = (w * 3475. / 21600., cy);
                p.go(rx, 0.).line(w - rx, 0.).arc(rx, ry, 270., 180.).line(rx, h).arc(rx, ry, 90., 180.).close();
                self.put(&p);
                self.words(w * 1018. / 21600., h * 3163. / 21600., w * 20582. / 21600., h * 18437. / 21600.);
            }
            "flowChartPreparation" => {
                self.poly(&[(0., cy), (w / 5., 0.), (w * 0.8, 0.), (w, cy), (w * 0.8, h), (w / 5., h)]);
                self.words(w / 5., 0., w * 0.8, h);
            }
            "flowChartManualInput" => {
                self.poly(&[(0., h / 5.), (w, 0.), (w, h), (0., h)]);
                self.words(0., h / 5., w, h);
            }
            "flowChartManualOperation" => {
                self.poly(&[(0., 0.), (w, 0.), (w * 0.8, h), (w / 5., h)]);
                self.words(w / 5., 0., w * 0.8, h);
            }
            "flowChartPunchedCard" => {
                self.poly(&[(0., h / 5.), (w / 5., 0.), (w, 0.), (w, h), (0., h)]);
                self.words(0., h / 5., w, h);
            }
            "flowChartSummingJunction" | "flowChartOr" => {
                p.oval(cx, cy, cx, cy);
                self.put(&p);
                let mut l = Pen::default();
                if name == "flowChartOr" {
                    l.go(cx, 0.).line(cx, h).go(0., cy).line(w, cy);
                } else {
                    let k = OUT / 2.;
                    l.go(w * k, h * k).line(w * (1. - k), h * (1. - k)).go(w * (1. - k), h * k).line(w * k, h * (1. - k));
                }
                self.open(&l);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "flowChartCollate" => {
                self.poly(&[(0., 0.), (w, 0.), (cx, cy), (w, h), (0., h), (cx, cy)]);
                self.words(w / 4., h / 4., w * 0.75, h * 0.75);
            }
            "flowChartSort" => {
                self.poly(&[(0., cy), (cx, 0.), (w, cy), (cx, h)]);
                let mut l = Pen::default();
                l.go(0., cy).line(w, cy);
                self.open(&l);
                self.words(w / 4., h / 4., w * 0.75, h * 0.75);
            }
            "flowChartOnlineStorage" => {
                p.go(w / 6., 0.).line(w, 0.).arc(w / 6., cy, 270., -180.).line(w / 6., h).arc(w / 6., cy, 90., 180.).close();
                self.put(&p);
                self.words(w / 6., 0., w * 5. / 6., h);
            }
            "flowChartDelay" => {
                p.go(0., 0.).line(cx, 0.).arc(cx, cy, 270., 180.).line(0., h).close();
                self.put(&p);
                self.words(0., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "flowChartMagneticTape" => {
                let t = (h.atan2(w)).to_degrees();
                p.go(cx, h).arc(cx, cy, 90., 270.).arc(cx, cy, 0., t);
                let y = p_y(&p);
                p.line(w, y).line(w, h).close();
                self.put(&p);
                self.words(w * OUT / 2., h * OUT / 2., w * (1. - OUT / 2.), h * (1. - OUT / 2.));
            }
            "flowChartDisplay" => {
                p.go(0., cy).line(w / 6., 0.).line(w * 5. / 6., 0.).arc(w / 6., cy, 270., 180.).line(w / 6., h).close();
                self.put(&p);
                self.words(w / 6., 0., w * 5. / 6., h);
            }
            "flowChartOfflineStorage" => {
                self.poly(&[(0., 0.), (w, 0.), (cx, h)]);
                let mut l = Pen::default();
                l.go(w * 0.4, h * 0.8).line(w * 0.6, h * 0.8);
                self.open(&l);
                self.words(w / 4., 0., w * 0.75, cy);
            }
            _ => {
                p.rect(0., 0., w, h);
                self.put(&p);
            }
        }
    }

    /// A button with a picture of what it does.
    fn button(&mut self, name: &str) {
        let (w, h, ss) = (self.w, self.h, self.ss);
        let (cx, cy, r) = (w / 2., h / 2., ss * 3. / 8.);
        let mut p = Pen::default();
        p.rect(0., 0., w, h);
        self.put(&p);
        let at = |x: f32, y: f32| (cx + x * r, cy + y * r);
        let mut q = Pen::default();
        match name.trim_start_matches("actionButton") {
            "ForwardNext" => q.all(&[at(-1., -1.), at(1., 0.), at(-1., 1.)]),
            "BackPrevious" => q.all(&[at(1., -1.), at(-1., 0.), at(1., 1.)]),
            "End" => q.all(&[at(-1., -1.), at(0.5, 0.), at(-1., 1.)]).all(&[at(0.75, -1.), at(1., -1.), at(1., 1.), at(0.75, 1.)]),
            "Beginning" => q.all(&[at(1., -1.), at(-0.5, 0.), at(1., 1.)]).all(&[at(-0.75, -1.), at(-1., -1.), at(-1., 1.), at(-0.75, 1.)]),
            "Home" => q.all(&[at(0., -1.), at(1., 0.), at(0.72, 0.), at(0.72, 1.), at(-0.72, 1.), at(-0.72, 0.), at(-1., 0.)]),
            "Document" => q.all(&[at(-0.7, -1.), at(0.3, -1.), at(0.7, -0.6), at(0.7, 1.), at(-0.7, 1.)]),
            "Return" => q.all(&[
                at(1., -0.5),
                at(0.5, -1.),
                at(0., -0.5),
                at(0.25, -0.5),
                at(0.25, 0.25),
                at(-0.5, 0.25),
                at(-0.5, -0.5),
                at(-1., -0.5),
                at(-1., 0.75),
                at(0.75, 0.75),
                at(0.75, -0.5),
            ]),
            "Movie" => q.all(&[at(-1., -0.5), at(0.4, -0.5), at(0.4, -0.15), at(1., -0.45), at(1., 0.45), at(0.4, 0.15), at(0.4, 0.5), at(-1., 0.5)]),
            "Sound" => q.all(&[at(-1., -0.4), at(-0.4, -0.4), at(0.2, -1.), at(0.2, 1.), at(-0.4, 0.4), at(-1., 0.4)]),
            "Information" | "Help" => q.oval(cx, cy, r, r),
            _ => &mut q,
        };
        if !q.steps.is_empty() {
            self.part(&q, Shade::Darker, false);
        }
    }
}

fn p_y(p: &Pen) -> f32 {
    match p.steps.last() {
        Some(Step::Curve(c)) => c[5],
        Some(Step::Go(_, y) | Step::Line(_, y)) => *y,
        _ => 0.,
    }
}

/// The place on an ellipse that is seen at some angle.
fn on(cx: f32, cy: f32, rx: f32, ry: f32, deg: f32) -> (f32, f32) {
    let r = deg.to_radians();
    let t = (rx * r.sin()).atan2(ry * r.cos());
    (cx + rx * t.cos(), cy + ry * t.sin())
}
