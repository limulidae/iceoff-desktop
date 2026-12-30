//! What pages are drawn with: words of a certain size, panels, lines, rings and icons, in the colours of the presentation.

use std::ops::Range;
use std::sync::Arc;

use iceoff_slides::{
    Align, Anchor, Blend, Body, Colour, Fill, Form, Gap, How, Levels, Line, Look, Mod, Own, OwnPath, OwnStep, Palette, Para, Place, Portion, Room,
    Set, Shade, Shape, Slot, Spot, Step, Thing, What,
};

use crate::icons::{self, Icon};

/// Whoever can say how much room words take.
pub trait Ruler {
    /// How wide the widest line is, and how high all of them, set in so much room.
    fn measure(&self, body: &Body, wide: f32) -> (f32, f32);
}

/// What a page is drawn on.
pub struct Paper<'a> {
    pub size: (f32, f32),
    /// What of it is free: left, top, width, height.
    pub area: [f32; 4],
    pub palette: Palette,
    /// What is behind words that stand in no place of a layout.
    pub base: Arc<Levels>,
    pub ruler: &'a dyn Ruler,
}

/// How words are to look.
#[derive(Clone, Debug)]
pub struct Style {
    pub size: f32,
    pub bold: bool,
    pub ink: Colour,
    pub align: Align,
    pub anchor: Anchor,
    /// How far lines are apart, in heights of them.
    pub lines: f32,
    /// Some of them are otherwise: where, how much larger, and in which colour.
    pub parts: Vec<(Range<usize>, f32, Option<Colour>)>,
}

impl Style {
    pub fn new(size: f32, ink: Colour) -> Self {
        Self { align: Align::Left, anchor: Anchor::Top, bold: false, ink, lines: 1.12, parts: vec![], size }
    }

    #[must_use]
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    #[must_use]
    pub fn at(mut self, align: Align, anchor: Anchor) -> Self {
        (self.align, self.anchor) = (align, anchor);
        self
    }

    #[must_use]
    pub fn sized(&self, size: f32) -> Self {
        Self { size, ..self.clone() }
    }

    #[must_use]
    pub fn part(mut self, range: Range<usize>, size: f32, ink: Option<Colour>) -> Self {
        self.parts.push((range, size, ink));
        self
    }

    #[must_use]
    pub fn inked(mut self, ink: Colour) -> Self {
        self.ink = ink;
        self
    }
}

/// Some of what somebody wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Says {
    pub para: usize,
    pub range: Range<usize>,
}

pub struct Hand<'a> {
    pub paper: &'a Paper<'a>,
    pub source: &'a Body,
    pub made: Vec<Thing>,
    /// How much larger the page is than the one all measures are thought for.
    pub u: f32,
    /// The colour that leads.
    lead: u8,
}

impl<'a> Hand<'a> {
    pub fn new(paper: &'a Paper<'a>, source: &'a Body) -> Self {
        let ground = paper.palette.get(Slot::Ground);
        let lead = (0..6).find(|n| paper.palette.get(Slot::Accent(*n)).against(ground) > 1.5).unwrap_or(0);
        Self { lead, made: vec![], paper, source, u: (paper.size.0 / 960.).min(paper.size.1 / 540.).max(0.05) }
    }

    // Colours

    pub fn ink() -> Colour {
        Slot::Text.into()
    }

    pub fn soft() -> Colour {
        Colour::from(Slot::Text).with(Mod::Alpha, 0.66)
    }

    pub fn hair() -> Colour {
        Colour::from(Slot::Text).with(Mod::Alpha, 0.14)
    }

    /// The colour that leads, or the how manieth after it.
    pub fn accent(&self, n: usize) -> Colour {
        let all: Vec<u8> = (0..5).map(|i| (self.lead + i) % 6).collect();
        Colour::accent(all[n % all.len()])
    }

    /// Hardly there: for what lies behind words.
    pub fn tint(&self, n: usize) -> Colour {
        self.accent(n).with(Mod::Alpha, if self.is_dark() { 0.16 } else { 0.09 })
    }

    pub fn faded(&self, n: usize, part: f32) -> Colour {
        self.accent(n).with(Mod::Alpha, part)
    }

    pub fn is_dark(&self) -> bool {
        self.paper.palette.get(Slot::Ground).light() < 0.25
    }

    /// What can be read on a colour.
    pub fn over(&self, c: &Colour) -> Colour {
        let p = &self.paper.palette;
        let on = c.ink(p);
        let (g, t) = (p.get(Slot::Ground), p.get(Slot::Text));
        // White is rather taken than what is only a little better.
        let light = if g.light() > t.light() { Slot::Ground } else { Slot::Text };
        let dark = if light == Slot::Ground { Slot::Text } else { Slot::Ground };
        if p.get(light).against(on) > 3. || p.get(light).against(on) >= p.get(dark).against(on) { light.into() } else { dark.into() }
    }

    /// A colour of the theme, deep enough for white letters.
    pub fn deep(&self, n: usize) -> Colour {
        let light = self.over(&self.accent(0));
        let light = light.ink(&self.paper.palette);
        let steps = [1., 0.92, 0.84, 0.76].map(|v| if v < 1. { self.accent(n).with(Mod::LumMod, v) } else { self.accent(n) });
        let found = steps.iter().find(|c| light.against(c.ink(&self.paper.palette)) > 3.);
        found.unwrap_or(&steps[0]).clone()
    }

    /// A colour of the theme for words and thin lines on the ground: darker or lighter if it could not be read there.
    pub fn word(&self, n: usize) -> Colour {
        let p = &self.paper.palette;
        let ground = p.get(Slot::Ground);
        let c = self.accent(n);
        let other = |v: f32| if self.is_dark() { c.clone().with(Mod::LumMod, v).with(Mod::LumOff, 1. - v) } else { c.clone().with(Mod::LumMod, v) };
        let steps = [0.9, 0.8, 0.7, 0.6, 0.5, 0.4].map(other);
        if ground.against(c.ink(p)) > 3. { c } else { steps.iter().find(|c| ground.against(c.ink(p)) > 3.).unwrap_or(&steps[5]).clone() }
    }

    /// The leading colour, a little deeper to one side.
    pub fn lit(&self, n: usize) -> Fill {
        let c = self.accent(n);
        let stops = vec![(0., c.clone()), (1., c.with(Mod::LumMod, 0.78))];
        Fill::Blend(Arc::new(Blend { how: How::Line(50., false), stops, turns: true }))
    }

    // Words

    pub fn text(&self, s: &Says) -> &str {
        self.source.paras.get(s.para).and_then(|p| p.text.get(s.range.clone())).unwrap_or("")
    }

    fn set_words(&self, s: &Says, style: &Style) -> Body {
        let from = Spot::new(s.para, s.range.start);
        let cut = self.source.cut(&(from..Spot::new(s.para, s.range.end))).into_iter().next().unwrap_or_default();
        let look = |size: f32, ink: &Colour| Look {
            bold: Some(style.bold),
            ink: Some(Fill::Solid(ink.clone())),
            size: Some((size * 2.).round() / 2.),
            ..Look::default()
        };
        let plain = look(style.size, &style.ink);
        let mut made = Para { end: Arc::new(plain.clone()), ..Para::default() };
        for (r, run) in cut.stretches() {
            // What somebody made bold or coloured stays so.
            let own = Look { size: None, raw: None, ..(*run.look).clone() };
            let mut at = r.start;
            while at < r.end {
                let part = style.parts.iter().find(|(p, ..)| p.contains(&at));
                let next = style.parts.iter().flat_map(|(p, ..)| [p.start, p.end]).filter(|e| *e > at).min().unwrap_or(r.end).min(r.end);
                let base = part.map_or_else(|| plain.clone(), |(_, k, ink)| look(style.size * k, ink.as_ref().unwrap_or(&style.ink)));
                made.push(&cut.text[at..next], Arc::new(own.over(&base)), run.kind.clone());
                at = next;
            }
        }
        made.set = Self::setting(style);
        Body::new(vec![made], Self::room(style), self.paper.base.clone())
    }

    fn setting(style: &Style) -> Set {
        Set { align: Some(style.align), line: Some(Gap::Part(style.lines)), ..Set::default() }
    }

    fn room(style: &Style) -> Room {
        Room { anchor: style.anchor, pad: [0.; 4], ..Room::default() }
    }

    /// How wide and how high some words are, so set.
    pub fn measure(&self, s: &Says, style: &Style, wide: f32) -> (f32, f32) {
        if s.range.is_empty() {
            return (0., style.size * 1.3);
        }
        self.paper.ruler.measure(&self.set_words(s, style), wide)
    }

    pub fn high(&self, s: &Says, style: &Style, wide: f32) -> f32 {
        self.measure(s, style, wide).1
    }

    /// The largest of some sizes in which all of them have room.
    pub fn fit(&self, sizes: &[f32], fits: &dyn Fn(f32) -> bool) -> f32 {
        sizes.iter().map(|s| s * self.u).find(|s| fits(*s)).unwrap_or_else(|| sizes.last().copied().unwrap_or(12.) * self.u)
    }

    fn name(code: String) -> Arc<str> {
        code.into()
    }

    /// Words somebody wrote. `piece` tells them from the others of their point.
    pub fn says(&mut self, piece: char, s: &Says, style: &Style, [x, y, w, h]: [f32; 4]) {
        let body = self.set_words(s, style);
        let shape = Shape { body: Some(body), is_text: true, ..Shape::default() };
        let mut t = Thing::new(0, Place::new(x, y, w, h), What::Shape(shape));
        t.name = Self::name(format!("{}{piece}", s.para));
        t.part = Some(Portion { para: s.para, range: s.range.clone(), twice: piece == 'n' });
        self.made.push(t);
    }

    /// Words that are reckoned, or stand on every page of the kind.
    pub fn puts(&mut self, code: &str, text: &str, style: &Style, [x, y, w, h]: [f32; 4]) {
        let look =
            Look { bold: Some(style.bold), ink: Some(Fill::Solid(style.ink.clone())), size: Some((style.size * 2.).round() / 2.), ..Look::default() };
        let para = Para { set: Self::setting(style), ..Para::with(text, look) };
        let body = Body::new(vec![para], Self::room(style), self.paper.base.clone());
        self.put(code, Shape { body: Some(body), is_text: true, ..Shape::default() }, [x, y, w, h]);
    }

    pub fn wide_of(&self, text: &str, style: &Style) -> f32 {
        let look = Look { bold: Some(style.bold), size: Some(style.size), ..Look::default() };
        let body = Body::new(vec![Para::with(text, look)], Self::room(style), self.paper.base.clone());
        self.paper.ruler.measure(&body, 1e4).0
    }

    // Shapes

    pub fn put(&mut self, code: &str, shape: Shape, [x, y, w, h]: [f32; 4]) {
        let mut t = Thing::new(0, Place::new(x, y, w, h), What::Shape(shape));
        t.name = Self::name(code.to_owned());
        self.made.push(t);
    }

    /// A panel with round corners.
    pub fn panel(&mut self, code: &str, fill: Fill, round: f32, at: [f32; 4]) {
        let by = (round / at[2].min(at[3]).max(1.)).min(0.5);
        let form = if round > 0. { Form::Named("roundRect".into(), vec![("adj".into(), by * 100_000.)]) } else { Form::named("rect") };
        self.put(code, Shape { fill, form, ..Shape::default() }, at);
    }

    pub fn shape(&mut self, code: &str, name: &str, fill: Fill, at: [f32; 4]) {
        self.put(code, Shape { fill, form: Form::named(name), ..Shape::default() }, at);
    }

    pub fn line(&mut self, code: &str, wide: f32, ink: Colour, from: (f32, f32), to: (f32, f32)) {
        let shape = Shape { form: Form::named("line"), line: Line::of(wide, ink), ..Shape::default() };
        self.put(code, shape, [from.0.min(to.0), from.1.min(to.1), (to.0 - from.0).abs(), (to.1 - from.1).abs()]);
    }

    /// A shape of its own, from its steps in places of the page.
    pub fn drawn(&mut self, code: &str, fill: Fill, steps: &[Step]) {
        let Some([l, t, r, b]) = iceoff_slides::bounds(steps) else { return };
        let n = |v: f32| -> Arc<str> { ((v * 100.).round() as i64).to_string().into() };
        let (x, y) = (|v: f32| n(v - l), |v: f32| n(v - t));
        let steps = steps
            .iter()
            .map(|s| match *s {
                Step::Go(a, b) => OwnStep::Go([x(a), y(b)]),
                Step::Line(a, b) => OwnStep::Line([x(a), y(b)]),
                Step::Curve([a, b, c, d, e, f]) => OwnStep::Curve([x(a), y(b), x(c), y(d), x(e), y(f)]),
                _ => OwnStep::Close,
            })
            .collect();
        let size = (((r - l) * 100.).round(), ((b - t) * 100.).round());
        let form = Form::Own(Arc::new(Own { guides: vec![], paths: vec![OwnPath { bare: false, shade: Shade::Plain, size, steps }], words: None }));
        self.put(code, Shape { fill, form, ..Shape::default() }, [l, t, r - l, b - t]);
    }

    /// A piece of a ring, from one part of the whole to another, clockwise from above.
    pub fn arc(&mut self, code: &str, fill: Fill, (x, y): (f32, f32), (out, inner): (f32, f32), (from, to): (f32, f32)) {
        if to - from >= 0.9999 {
            // All of it: two halves, since a ring that is one piece has no beginning.
            let by = (out - inner) / (out * 2.) * 100_000.;
            let form = Form::Named("donut".into(), vec![("adj".into(), by)]);
            return self.put(code, Shape { fill, form, ..Shape::default() }, [x - out, y - out, out * 2., out * 2.]);
        }
        let at = |r: f32, p: f32| {
            let a = (p - 0.25) * std::f32::consts::TAU;
            (x + r * a.cos(), y + r * a.sin())
        };
        let mut steps = vec![];
        let first = at(out, from);
        steps.push(Step::Go(first.0, first.1));
        bend(&mut steps, (x, y), out, from, to);
        let back = at(inner, to);
        steps.push(Step::Line(back.0, back.1));
        bend(&mut steps, (x, y), inner, to, from);
        steps.push(Step::Close);
        self.drawn(code, fill, &steps);
    }

    pub fn icon(&mut self, code: &str, icon: &Icon, ink: &Colour, soft: &Colour, [x, y, w, h]: [f32; 4]) {
        // The part of its square an icon does not use on any side is the same for all of them.
        for (piece, path, c) in [("i", icon.soft, soft), ("j", icon.lines, ink)] {
            if !path.is_empty() {
                self.put(
                    &format!("{code}{piece}"),
                    Shape { fill: Fill::Solid(c.clone()), form: tight(path), ..Shape::default() },
                    within(path, [x, y, w, h]),
                );
            }
        }
    }
}

/// A shape of an icon without the empty room around it, and where in the icon's square that is.
fn tight(path: &str) -> Form {
    let Form::Own(o) = icons::form(path) else { return Form::default() };
    let [l, t, r, b] = reach(&o);
    let n = |v: &Arc<str>, by: f32| -> Arc<str> { ((v.parse::<f32>().unwrap_or(0.) - by).round() as i32).to_string().into() };
    let steps = o.paths[0]
        .steps
        .iter()
        .map(|s| match s {
            OwnStep::Go([x, y]) => OwnStep::Go([n(x, l), n(y, t)]),
            OwnStep::Line([x, y]) => OwnStep::Line([n(x, l), n(y, t)]),
            OwnStep::Curve([a, b, c, d, e, f]) => OwnStep::Curve([n(a, l), n(b, t), n(c, l), n(d, t), n(e, l), n(f, t)]),
            s => s.clone(),
        })
        .collect();
    Form::Own(Arc::new(Own {
        guides: vec![],
        paths: vec![OwnPath { bare: false, shade: Shade::Plain, size: ((r - l).max(1.), (b - t).max(1.)), steps }],
        words: None,
    }))
}

fn within(path: &str, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let Form::Own(o) = icons::form(path) else { return [x, y, w, h] };
    let [l, t, r, b] = reach(&o).map(|v| v / 2560.);
    [x + l * w, y + t * h, (r - l) * w, (b - t) * h]
}

fn reach(o: &Own) -> [f32; 4] {
    let mut steps = vec![];
    let v = |s: &Arc<str>| s.parse::<f32>().unwrap_or(0.);
    for s in &o.paths[0].steps {
        match s {
            OwnStep::Go([x, y]) => steps.push(Step::Go(v(x), v(y))),
            OwnStep::Line([x, y]) => steps.push(Step::Line(v(x), v(y))),
            OwnStep::Curve([a, b, c, d, e, f]) => steps.push(Step::Curve([v(a), v(b), v(c), v(d), v(e), v(f)])),
            _ => {}
        }
    }
    iceoff_slides::bounds(&steps).map_or([0., 0., 2560., 2560.], |b| [b[0].round(), b[1].round(), b[2].round(), b[3].round()])
}

/// Goes on along a circle.
fn bend(steps: &mut Vec<Step>, (x, y): (f32, f32), r: f32, from: f32, to: f32) {
    let turn = std::f32::consts::TAU;
    let n = ((to - from).abs() * 4.).ceil().max(1.) as usize;
    let one = (to - from) / n as f32 * turn;
    let k = 4. / 3. * (one / 4.).tan();
    for i in 0..n {
        let a = (from - 0.25) * turn + one * i as f32;
        let b = a + one;
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        steps.push(Step::Curve([x + r * (ca - k * sa), y + r * (sa + k * ca), x + r * (cb + k * sb), y + r * (sb - k * cb), x + r * cb, y + r * sb]));
    }
}
