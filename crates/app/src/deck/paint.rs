//! Pages painted: every shape, picture, table and chart on them, from the back to the front.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Bounds, FontWeight, Hsla, Pixels, Window, point, px, size};
use iceoff_chart::Colour;
use iceoff_slides::{
    Affine, Body, Deck, Figure, Fill, Fit, How, Ink, Levels, Line, Palette, Place, Shade, Shadow, Slot, Step, Table, Thing, Tile, Tip, Way, What,
};

use super::pots::Pots;
use super::raster::Work;
use super::text::{Page as Ground, Text};
use crate::canvas::{Blended, Canvas, Piece, hsla};
use crate::look::Light;
use crate::set::At;

/// What a piece that was set belongs to. As long as it is kept, no other can stand where it stands in memory.
type Root = Arc<dyn Any>;

/// Whose words, in what room, and with which colours and names.
type Key = (usize, [u32; 4], u64);
/// The words set, what they belong to, and in which turn they were last wanted.
type Set = (Rc<Text>, Root, u64);

/// All that is kept between one picture of the window and the next.
#[derive(Default)]
pub struct Easel {
    pub pots: RefCell<Pots>,
    pub charts: RefCell<super::chart::Charts>,
    texts: RefCell<HashMap<Key, Set>>,
    turn: std::cell::Cell<u64>,
}

impl Easel {
    /// A new picture of the window begins.
    pub fn next(&self) -> Vec<Arc<gpui::RenderImage>> {
        self.turn.set(self.turn.get() + 1);
        let now = self.turn.get();
        if now % 64 == 0 {
            self.texts.borrow_mut().retain(|_, t| t.2 + 240 > now);
        }
        self.pots.borrow_mut().next()
    }
}

/// One page while it is painted.
pub struct Brush<'a> {
    pub easel: &'a Easel,
    pub ground: Ground,
    pub root: Root,
    /// How many points of the screen one of the window's is.
    pub dense: f32,
    /// Somebody works on it: what waits to be filled is shown.
    pub works: bool,
    /// The one whose words are painted by somebody else.
    pub without: Option<u32>,
    /// Only some paragraphs, while they come one by one.
    pub only: Option<Vec<usize>>,
    /// Words without the shape they stand in.
    pub bare: bool,
    pub light: Light,
}

/// The box around some steps, on whole points of the screen.
fn around(steps: &[Step], dense: f32, more: f32) -> Option<[f32; 4]> {
    let [l, t, r, b] = iceoff_slides::bounds(steps)?;
    let down = |v: f32| ((v - more) * dense).floor() / dense;
    let up = |v: f32| ((v + more) * dense).ceil() / dense;
    // What nobody will see is not made.
    let (l, t, r, b) = (down(l).max(-4000.), down(t).max(-4000.), up(r).min(9000.), up(b).min(9000.));
    (r > l && b > t).then_some([l, t, r - l, b - t])
}

struct Sum(std::hash::DefaultHasher);

impl Sum {
    fn new(kind: &str) -> Self {
        let mut s = Self(std::hash::DefaultHasher::new());
        kind.hash(&mut s.0);
        s
    }

    /// Near enough is the same.
    fn n(mut self, all: &[f32]) -> Self {
        all.iter().for_each(|v| ((v * 8.).round() as i64).hash(&mut self.0));
        self
    }

    fn ink(mut self, i: Ink) -> Self {
        [i.r, i.g, i.b, i.a].iter().for_each(|v| ((v * 1000.) as i32).hash(&mut self.0));
        self
    }

    fn h(mut self, what: &impl Hash) -> Self {
        what.hash(&mut self.0);
        self
    }

    fn steps(self, steps: &[Step]) -> Self {
        let mut s = self;
        for p in steps {
            s = match *p {
                Step::Go(x, y) => s.n(&[1., x, y]),
                Step::Line(x, y) => s.n(&[2., x, y]),
                Step::Curve(c) => s.n(&c),
                Step::Close => s.n(&[3.]),
            };
        }
        s
    }

    fn done(self) -> u64 {
        self.0.finish()
    }
}

fn shaded(c: Ink, s: Shade) -> Ink {
    match s {
        Shade::Lighter => c.to(Ink { a: c.a, ..Ink::WHITE }, 0.4),
        Shade::Light => c.to(Ink { a: c.a, ..Ink::WHITE }, 0.2),
        Shade::Dark => c.to(Ink { a: c.a, ..Ink::BLACK }, 0.2),
        Shade::Darker => c.to(Ink { a: c.a, ..Ink::BLACK }, 0.4),
        _ => c,
    }
}

impl Brush<'_> {
    fn palette(&self) -> &Palette {
        &self.ground.palette
    }

    /// Everything of a page. `to` leads from its own points to those of the window.
    pub fn page(&self, deck: &Deck, p: &iceoff_slides::Page, to: Affine, canvas: &mut dyn Canvas) {
        self.under(deck, p, to, canvas);
        for t in &p.things {
            self.thing(t, to, None, canvas);
        }
    }

    /// What lies under everything of a page: its ground, and what all of its kind have.
    pub fn under(&self, deck: &Deck, p: &iceoff_slides::Page, to: Affine, canvas: &mut dyn Canvas) {
        let layout = deck.layout(p);
        let (w, h) = deck.size;
        let mut all = iceoff_slides::Pen::default();
        all.rect(0., 0., w, h);
        canvas.apart(true);
        self.fill(&to.steps(&all.steps), deck.back(p), Shade::Plain, to, (w, h), canvas);
        if !p.bare {
            for t in &layout.under {
                self.thing(t, to, None, canvas);
            }
        }
        canvas.apart(false);
    }

    /// `to` leads from what it lies in to the window; `group` is what a group of it is filled with.
    pub fn thing(&self, t: &Thing, to: Affine, group: Option<&Fill>, canvas: &mut dyn Canvas) {
        self.thing_at(t, t.at, to, group, canvas);
    }

    pub fn thing_at(&self, t: &Thing, at: Place, to: Affine, group: Option<&Fill>, canvas: &mut dyn Canvas) {
        if t.hidden || t.is_waiting() && !self.works {
            return;
        }
        let own = at.affine().then(to);
        match &t.what {
            What::Shape(s) if self.bare => {
                if let Some(b) = s.body.as_ref().filter(|b| !b.is_empty()) {
                    let [l, u, r, d] = s.form.draw(at.w, at.h).words;
                    self.words(b, [l, u, r - l, d - u], at, to, canvas);
                }
            }
            What::Shape(s) => {
                let drawn = s.form.draw(at.w, at.h);
                let fill = if s.fill == Fill::Group { group.unwrap_or(&Fill::None) } else { &s.fill };
                let parts: Vec<_> = drawn.parts.iter().map(|p| (own.steps(&p.steps), p.shade, p.bare)).collect();
                let is_filled = *fill != Fill::None && !s.form.is_line();
                if let Some(sh) = &s.shadow {
                    let cast: Vec<Step> =
                        if is_filled { parts.iter().filter(|p| p.1 != Shade::None).flat_map(|p| p.0.iter().copied()).collect() } else { vec![] };
                    self.shadow(&cast, sh, to, canvas);
                }
                if is_filled {
                    for (steps, shade, _) in parts.iter().filter(|p| p.1 != Shade::None) {
                        self.fill(steps, fill, *shade, own, (at.w, at.h), canvas);
                    }
                }
                if s.line.is_seen() {
                    for (steps, _, _) in parts.iter().filter(|p| !p.2) {
                        self.line(steps, &s.line, to, (at.w, at.h), own, canvas);
                    }
                }
                if let Some(b) = s.body.as_ref().filter(|b| !b.is_empty() && self.without != Some(t.id)) {
                    let [l, u, r, d] = drawn.words;
                    if t.holder.is_some_and(|h| h.role.is_title()) {
                        canvas.piece(Piece::Heading(&b.text()))
                    } else {
                        canvas.piece(Piece::Words)
                    }
                    self.words(b, [l, u, r - l, d - u], at, to, canvas);
                }
            }
            What::Picture(p) => {
                let drawn = p.form.draw(at.w, at.h);
                for part in drawn.parts.iter().filter(|p| p.shade != Shade::None) {
                    let steps = own.steps(&part.steps);
                    if let Some(sh) = &p.shadow {
                        self.shadow(&steps, sh, to, canvas);
                    }
                    self.fill(&steps, &p.back, Shade::Plain, own, (at.w, at.h), canvas);
                    canvas.shows(Some(&t.told));
                    let is_whole = matches!(&p.form, iceoff_slides::Form::Named(n, _) if &**n == "rect");
                    if !self.picture(&steps, &p.tile, own, (at.w, at.h), is_whole, canvas) && self.works {
                        self.missing(&steps, &t.name, own, at, canvas);
                    }
                    canvas.shows(None);
                    if p.line.is_seen() {
                        self.line(&steps, &p.line, to, (at.w, at.h), own, canvas);
                    }
                }
                if p.plays {
                    self.plays(at, own, canvas);
                }
            }
            What::Table(table) => self.table(table, own, canvas),
            What::Chart(f) => self.chart(f, at, own, &t.told, canvas),
            What::Group(all, inner) => {
                for c in all {
                    self.thing_at(c, at.in_group(*inner, c.at), own, group, canvas);
                }
            }
            What::Other(all, name) => {
                if all.is_empty() && self.works {
                    let mut p = iceoff_slides::Pen::default();
                    p.rect(0., 0., at.w, at.h);
                    self.missing(&own.steps(&p.steps), name, own, at, canvas);
                }
                for c in all {
                    self.thing(c, own, group, canvas);
                }
            }
        }
    }

    fn pot(&self, key: u64, [x, y, w, h]: [f32; 4], steps: Option<&[Step]>, work: impl FnOnce(Affine) -> Work, canvas: &mut dyn Canvas) -> bool {
        // From the window to the points of what is made.
        let to = Affine::moved(-x, -y).then(Affine::scaled(self.dense, self.dense));
        let dots = ((w * self.dense).round() as u32, (h * self.dense).round() as u32);
        let made = self.easel.pots.borrow_mut().get(key, dots, steps.map(|s| to.steps(s)), work(to));
        if let Some(p) = made {
            canvas.points(Bounds::new(point(px(x), px(y)), size(px(w), px(h))), &p);
            return true;
        }
        false
    }

    /// A shape, in places of the window, filled. `to` leads from its own measure there.
    pub fn fill(&self, steps: &[Step], fill: &Fill, shade: Shade, to: Affine, own: (f32, f32), canvas: &mut dyn Canvas) {
        match fill {
            Fill::None | Fill::Group => {}
            Fill::Solid(c) => {
                let c = shaded(c.ink(self.palette()), shade);
                if c.a > 0. {
                    canvas.path(steps, None, hsla(c));
                }
            }
            Fill::Blend(b) => {
                let stops: Vec<(f32, Ink)> = b.stops.iter().map(|(at, c)| (*at, shaded(c.ink(self.palette()), shade))).collect();
                // One that does not turn with its shape is measured on what the shape covers.
                let (to, own) = if b.turns || to.is_plain() {
                    (to, own)
                } else {
                    let [x, y, w, h] = to.around([0., 0., own.0, own.1]);
                    (Affine::moved(x, y), (w, h))
                };
                if canvas.blend(steps, &Blended { how: b.how, size: own, stops: &stops, to }) {
                    return;
                }
                let Some(area) = around(steps, self.dense, 0.) else { return };
                let mut sum = Sum::new("blend").steps(&Affine::moved(-area[0], -area[1]).steps(steps)).n(&area[2..]).n(&[self.dense, own.0, own.1]);
                sum = sum.n(&Affine::moved(-area[0], -area[1]).0.map(|v| (v * 8.).fract()));
                sum = stops.iter().fold(sum, |s, (at, i)| s.n(&[at * 100.]).ink(*i));
                let relative = to.then(Affine::moved(-area[0], -area[1]));
                sum = sum.n(&relative.0.map(|v| v * 16.));
                sum = match b.how {
                    How::Line(d, bent) => sum.n(&[d, f32::from(u8::from(bent))]),
                    How::Round(r) => sum.n(&r.map(|v| v * 100.)).n(&[5.]),
                    How::Square(r) => sum.n(&r.map(|v| v * 100.)).n(&[6.]),
                };
                let how = b.how;
                let work = |by: Affine| Work::Blend { how, size: own, stops: stops.clone(), to: to.then(by) };
                if !self.pot(sum.done(), area, Some(steps), work, canvas) {
                    // Until it is there, its middle colour is.
                    canvas.path(steps, None, hsla(super::raster::at(&stops, 0.5)));
                }
            }
            Fill::Picture(t) => {
                self.picture(steps, t, to, own, false, canvas);
            }
            Fill::Pattern(name, a, b) => {
                let (ink, back) = (a.ink(self.palette()), b.ink(self.palette()));
                let Some(area) = around(steps, self.dense, 0.) else { return };
                let sum = Sum::new("pattern").h(name).ink(ink).ink(back).steps(&Affine::moved(-area[0], -area[1]).steps(steps)).n(&[self.dense]);
                let scale = (to.size() * self.dense * 0.75).max(1.);
                let work = |_| Work::Pattern { back, ink, name: name.clone(), scale };
                if !self.pot(sum.done(), area, Some(steps), work, canvas) {
                    canvas.path(steps, None, hsla(back.to(ink, 0.4)));
                }
            }
        }
    }

    /// Says no if there is nothing that can be shown.
    fn picture(&self, steps: &[Step], t: &Arc<Tile>, to: Affine, (w, h): (f32, f32), is_whole: bool, canvas: &mut dyn Canvas) -> bool {
        if !can_show(&t.file) {
            return false;
        }
        let Some(area) = around(steps, self.dense, 0.) else { return true };
        let [l, u, r, b] = t.inset;
        let place = Affine::scaled(w * (1. - l - r), h * (1. - u - b)).then(Affine::moved(w * l, h * u)).then(to);
        let relative = place.then(Affine::moved(-area[0], -area[1]));
        let mut sum =
            Sum::new("picture").h(&(Arc::as_ptr(&t.file) as usize)).n(&t.crop.map(|v| v * 1000.)).n(&area[2..]).n(&[self.dense, t.cover * 100.]);
        sum = sum.n(&relative.0);
        let is_plain = is_whole && to.is_straight() && l == 0. && u == 0. && r == 0. && b == 0.;
        if !is_plain {
            sum = sum.steps(&Affine::moved(-area[0], -area[1]).steps(steps));
        }
        if let Some(l) = &t.laid {
            sum = sum.n(&[l.off.0, l.off.1, l.size.0 * 100., l.size.1 * 100.]);
        }
        let work = |by: Affine| {
            let laid = t.laid.and_then(|l| {
                let (pw, ph) = crate::clip::size_of(&t.file)?;
                // So many points of a picture are one of a page, where nobody says otherwise.
                let k = to.size() * self.dense * 0.75;
                let o = to.then(by).at(l.off.0, l.off.1);
                Some(((pw as f32 * k * l.size.0, ph as f32 * k * l.size.1), o, l.turned))
            });
            Work::Picture { cover: t.cover, crop: t.crop, file: t.file.clone(), laid, to: place.then(by) }
        };
        if !self.pot(sum.done(), area, (!is_plain).then_some(steps), work, canvas) {
            canvas.path(steps, None, self.light.line.opacity(0.35));
        }
        true
    }

    fn shadow(&self, steps: &[Step], s: &Shadow, to: Affine, canvas: &mut dyn Canvas) {
        let ink = s.ink.ink(self.palette());
        let k = to.size();
        let Some([l, t, r, b]) = iceoff_slides::bounds(steps) else { return };
        let (cx, cy) = (f32::midpoint(l, r), f32::midpoint(t, b));
        let by = Affine::moved(-cx, -cy).then(Affine::scaled(s.size.0, s.size.1)).then(Affine::moved(cx + s.by.0 * k, cy + s.by.1 * k));
        let steps = by.steps(steps);
        let blur = s.blur * k;
        let Some(area) = around(&steps, self.dense, blur) else { return };
        let sum = Sum::new("shadow").steps(&Affine::moved(-area[0], -area[1]).steps(&steps)).n(&area[2..]).n(&[self.dense, blur]).ink(ink);
        let dense = self.dense;
        self.pot(sum.done(), area, Some(&steps), |_| Work::Shadow { blur: blur * dense, ink }, canvas);
    }

    /// The colour of a line, as far as it is one.
    fn ink(&self, f: &Fill) -> Ink {
        match f {
            Fill::Solid(c) | Fill::Pattern(_, c, _) => c.ink(self.palette()),
            Fill::Blend(b) => {
                let stops: Vec<(f32, Ink)> = b.stops.iter().map(|(at, c)| (*at, c.ink(self.palette()))).collect();
                super::raster::at(&stops, 0.5)
            }
            _ => Ink { a: 0., ..Ink::BLACK },
        }
    }

    pub fn line(&self, steps: &[Step], l: &Line, to: Affine, _own: (f32, f32), _at: Affine, canvas: &mut dyn Canvas) {
        let ink = self.ink(&l.fill);
        if ink.a <= 0. {
            return;
        }
        // Never so thin that it is not seen.
        let wide = (l.wide * to.size()).max(0.75 / self.dense);
        let c = hsla(ink);
        let mut line = steps.to_vec();
        for (last, end) in [(false, l.ends[0]), (true, l.ends[1])] {
            if end.0 != Tip::None {
                tip(&mut line, last, end, wide, c, canvas);
            }
        }
        let pieces: Vec<f32> = l.dash.pieces().iter().map(|p| p * wide.max(1.)).collect();
        let line = if pieces.is_empty() { line } else { iceoff_slides::dashed(&line, &pieces) };
        canvas.path(&line, Some(px(wide)), c);
    }

    fn missing(&self, steps: &[Step], name: &str, own: Affine, at: Place, canvas: &mut dyn Canvas) {
        canvas.path(steps, None, self.light.line.opacity(0.25));
        canvas.path(steps, Some(px(1.)), self.light.line);
        let words = crate::set::small(name, 12., FontWeight::NORMAL, canvas.window());
        if words.end_of(0) + 12. < at.w * own.size() && own.is_straight() {
            let p = own.at(at.w / 2., at.h / 2.);
            let place = At::plain(point(px(p.0 - words.end_of(0) / 2.), px(p.1 - 9.)));
            words.paint(place, self.light.soft, &self.light, canvas);
        }
    }

    fn plays(&self, at: Place, own: Affine, canvas: &mut dyn Canvas) {
        let r = (at.w.min(at.h) * 0.16).clamp(6., 40.);
        let (x, y) = (at.w / 2., at.h / 2.);
        let mut dot = iceoff_slides::Pen::default();
        dot.oval(x, y, r, r);
        canvas.path(&own.steps(&dot.steps), None, gpui::black().opacity(0.55));
        let mut p = iceoff_slides::Pen::default();
        p.all(&[(x - r * 0.3, y - r * 0.45), (x + r * 0.5, y), (x - r * 0.3, y + r * 0.45)]);
        canvas.path(&own.steps(&p.steps), None, gpui::white());
    }

    /// Words, set once and kept.
    pub fn set(&self, b: &Body, room: [f32; 4], under: Option<&iceoff_slides::Look>, window: &Window) -> Rc<Text> {
        let key = (std::ptr::from_ref(b) as usize, room.map(f32::to_bits), {
            let s = Sum::new(&self.ground.number).h(&self.ground.fine);
            let s = self.ground.palette.own.iter().fold(s, |s, c| s.h(c)).h(&self.ground.palette.map);
            s.h(&(Arc::as_ptr(&self.ground.theme) as usize)).done()
        });
        let turn = self.easel.turn.get();
        if let Some(t) = self.easel.texts.borrow_mut().get_mut(&key).filter(|t| Arc::ptr_eq(&t.1, &self.root)) {
            t.2 = turn;
            return t.0.clone();
        }
        let made = Rc::new(match under {
            Some(l) if *l != iceoff_slides::Look::default() => {
                // What a table's style says is behind the letters' own look, and before all else.
                let base: Levels = std::array::from_fn(|i| {
                    let of = &b.base[i];
                    iceoff_slides::Level { look: l.over(&of.look), set: of.set.clone() }
                });
                Text::new(&Body { base: Arc::new(base), ..b.clone() }, room, &self.ground, window)
            }
            _ => Text::new(b, room, &self.ground, window),
        });
        self.easel.texts.borrow_mut().insert(key, (made.clone(), self.root.clone(), turn));
        made
    }

    /// From the words' own places to those of the window.
    pub fn to_words(&self, t: &Text, b: &Body, at: Place, to: Affine) -> Affine {
        let own = if b.room.upright { Place { over: (false, false), turn: 0., ..at }.affine().then(to) } else { at.upright().then(to) };
        let [x, y, w, h] = t.frame;
        let way = match t.way {
            Way::Right | Way::Down => Affine::turned(90.).then(Affine::moved(w, 0.)),
            Way::Left => Affine::turned(-90.).then(Affine::moved(0., h)),
            _ => Affine::default(),
        };
        let turn = if b.room.turn == 0. {
            Affine::default()
        } else {
            Affine::moved(-w / 2., -h / 2.).then(Affine::turned(b.room.turn)).then(Affine::moved(w / 2., h / 2.))
        };
        way.then(turn).then(Affine::moved(x, y)).then(own)
    }

    fn words(&self, b: &Body, room: [f32; 4], at: Place, to: Affine, canvas: &mut dyn Canvas) {
        let t = self.set(b, room, None, canvas.window());
        let by = self.to_words(&t, b, at, to);
        if let Some(w) = &b.room.warp {
            let size = if matches!(t.way, Way::Right | Way::Left | Way::Down) { (t.frame[3], t.frame[2]) } else { (t.frame[2], t.frame[3]) };
            let bend = super::bend::bend(w, (t.wide, t.high), size);
            let left = t.rows.iter().map(|r| r.left).fold(f32::MAX, f32::min);
            let top = t.rows.first().map_or(0., |r| r.top);
            let bend = |x: f32, y: f32| bend(x - left, y - top);
            t.paint_some(At::plain(point(px(0.), px(0.))), self.only.as_deref(), &mut super::turned::Turned { bend: Some(&bend), by, to: canvas });
            return;
        }
        self.put(&t, by, canvas);
    }

    pub fn put(&self, t: &Text, by: Affine, canvas: &mut dyn Canvas) {
        let only = self.only.as_deref();
        for ([x, y, w, h], file, _) in t.pictures().iter().filter(|p| only.is_none_or(|o| o.contains(&p.2))) {
            let mut p = iceoff_slides::Pen::default();
            p.rect(*x, *y, x + w, y + h);
            let tile = Arc::new(Tile { cover: 1., crop: [0.; 4], file: file.clone(), inset: [0.; 4], laid: None });
            self.picture(&by.steps(&p.steps), &tile, Affine::moved(*x, *y).then(by), (*w, *h), true, canvas);
        }
        if by.is_plain() {
            let [k, .., x, y] = by.0;
            t.paint_some(At { origin: point(px(x), px(y)), zoom: k }, only, canvas);
        } else {
            canvas.turned(by, &mut |c| t.paint_some(At::plain(point(px(0.), px(0.))), only, c));
        }
    }

    /// How high each row is: as high as it was made, or as its words need.
    pub fn rows(&self, t: &Table, window: &Window) -> Vec<f32> {
        let mut high: Vec<f32> = t.rows.iter().map(|r| r.high).collect();
        for (i, r) in t.rows.iter().enumerate() {
            for (k, c) in r.cells.iter().enumerate().filter(|(_, c)| !c.under && c.over.1 <= 1) {
                let wide: f32 = t.columns.iter().skip(k).take(usize::from(c.over.0.max(1))).sum();
                let text = self.cell(t, i, k, wide, None, window);
                let need = if text.way == Way::Across { text.high } else { text.wide } + c.body.room.pad[1] + c.body.room.pad[3];
                high[i] = high[i].max(need);
            }
        }
        high
    }

    pub fn cell(&self, t: &Table, row: usize, column: usize, wide: f32, high: Option<f32>, window: &Window) -> Rc<Text> {
        let c = &t.rows[row].cells[column];
        let under = t.letters(row, column);
        self.set(&c.body, [0., 0., wide, high.unwrap_or(0.)], Some(&under), window)
    }

    /// Where its columns and its rows begin, and at last where it ends.
    pub fn grid(&self, t: &Table, window: &Window) -> (Vec<f32>, Vec<f32>) {
        let sums = |all: &[f32]| {
            let mut at = 0.;
            let ends = all.iter().map(|w| {
                at += w;
                at
            });
            std::iter::once(0.).chain(ends).collect()
        };
        (sums(&t.columns), sums(&self.rows(t, window)))
    }

    fn table(&self, t: &Arc<Table>, own: Affine, canvas: &mut dyn Canvas) {
        let (x, y) = self.grid(t, canvas.window());
        let spans = |i: usize, k: usize| span(t, &x, &y, (i, k));
        if let Some(g) = t.look.as_ref().and_then(|l| l.ground.as_ref()) {
            let mut p = iceoff_slides::Pen::default();
            p.rect(0., 0., x[x.len() - 1], y[y.len() - 1]);
            self.fill(&own.steps(&p.steps), g, Shade::Plain, own, (x[x.len() - 1], y[y.len() - 1]), canvas);
        }
        let all = || t.rows.iter().enumerate().flat_map(|(i, r)| (0..r.cells.len().min(x.len() - 1)).map(move |k| (i, k)));
        canvas.piece(Piece::Table { columns: t.columns.len(), head: t.flags.first_row });
        for (i, k) in all().filter(|(i, k)| !t.rows[*i].cells[*k].under) {
            let [l, u, w, h] = spans(i, k);
            if let Some(f) = t.fill(i, k) {
                let mut p = iceoff_slides::Pen::default();
                p.rect(l, u, l + w, u + h);
                self.fill(&own.steps(&p.steps), f, Shade::Plain, Affine::moved(l, u).then(own), (w, h), canvas);
            }
        }
        for (i, k) in all() {
            let c = &t.rows[i].cells[k];
            let (l, u, r, d) = (x[k], y[i], x[k + 1], y[i + 1]);
            // Inside one that goes over several there are no lines.
            let (from, to) = (t.seen(i, k), t.seen(i, (k + 1).min(x.len() - 2)));
            let below = t.seen((i + 1).min(t.rows.len() - 1), k);
            let mut sides = vec![];
            if k + 1 == x.len() - 1 || from != to {
                sides.push((1, (r, u), (r, d)));
            }
            if i + 1 == t.rows.len() || from != below {
                sides.push((3, (l, d), (r, d)));
            }
            if k == 0 {
                sides.push((0, (l, u), (l, d)));
            }
            if i == 0 {
                sides.push((2, (l, u), (r, u)));
            }
            let _ = c;
            for (side, a, b) in sides {
                if let Some(line) = t.edge(from.0, from.1, side).or_else(|| t.edge(i, k, side)) {
                    let steps = own.steps(&[Step::Go(a.0, a.1), Step::Line(b.0, b.1)]);
                    self.line(&steps, line, own, (0., 0.), own, canvas);
                }
            }
        }
        for (i, k) in all().filter(|(i, k)| !t.rows[*i].cells[*k].under) {
            let c = &t.rows[i].cells[k];
            canvas.slot(i * t.columns.len() + k);
            if c.body.is_empty() || self.without == Some(cell_id(i, k)) {
                continue;
            }
            let [l, u, w, h] = spans(i, k);
            let text = self.cell(t, i, k, w, Some(h), canvas.window());
            let by = self.to_words(&text, &c.body, Place::new(l, u, w, h), own);
            self.put(&text, by, canvas);
        }
        canvas.slot(0);
    }

    fn chart(&self, f: &Arc<Figure>, at: Place, own: Affine, told: &str, canvas: &mut dyn Canvas) {
        if let Some(d) = &f.dress {
            canvas.shows(Some(if told.is_empty() { f.graph.chart.title.as_deref().unwrap_or_default() } else { told }));
            self.dressed(f, d, at, own, canvas);
            canvas.shows(None);
            return;
        }
        let p = *self.palette();
        let ink = f.ink.as_ref().map_or_else(|| p.get(Slot::Text), |c| c.ink(&p));
        let ground = p.get(Slot::Ground);
        let of = |c: Colour| -> Hsla {
            let nth = |i: usize| {
                let a = p.get(Slot::Accent((i % 6) as u8));
                match i / 6 % 3 {
                    0 => a,
                    1 => a.to(Ink::BLACK, 0.35),
                    _ => a.to(Ink::WHITE, 0.45),
                }
            };
            let on = |c: Ink| if c.light() > 0.4 { Ink::of([0x1a, 0x20, 0x27]) } else { Ink::WHITE };
            hsla(match c {
                Colour::Nth(i) => nth(i),
                Colour::Own(c) => Ink::of(c),
                Colour::Ink => ink,
                Colour::Soft => ink.to(ground, 0.3),
                Colour::Faint => ink.to(ground, 0.5),
                Colour::Line => ink.to(ground, 0.84),
                Colour::Back => ground,
                Colour::On(i) => on(nth(i)),
                Colour::OnOwn(c) => on(Ink::of(c)),
            })
        };
        let laid = crate::ledger::figure::lay_alone(&f.graph, (at.w, at.h), f.size, canvas.window());
        canvas.shows(Some(if told.is_empty() { f.graph.chart.title.as_deref().unwrap_or_default() } else { told }));
        let place = |k: f32, x: f32, y: f32| At { origin: point(px(x), px(y)), zoom: k };
        if own.is_plain() {
            let [k, .., x, y] = own.0;
            crate::ledger::figure::paint_with(&laid, place(k, x, y), &of, &self.light, canvas);
        } else {
            canvas.turned(own, &mut |c| crate::ledger::figure::paint_with(&laid, place(1., 0., 0.), &of, &self.light, c));
        }
        canvas.shows(None);
    }
}

/// The room of a cell: left, top, width and height.
pub fn span(t: &Table, x: &[f32], y: &[f32], (i, k): (usize, usize)) -> [f32; 4] {
    let c = &t.rows[i].cells[k];
    let (r, b) = ((k + usize::from(c.over.0.max(1))).min(x.len() - 1), (i + usize::from(c.over.1.max(1))).min(y.len() - 1));
    [x[k], y[i], x[r] - x[k], y[b] - y[i]]
}

/// How a cell of a table is told from things of the page.
pub fn cell_id(row: usize, column: usize) -> u32 {
    0x8000_0000 | (row as u32) << 12 | column as u32
}

/// Whether there is somebody here who can read a picture.
pub fn can_show(file: &[u8]) -> bool {
    image::guess_format(file).is_ok() || iceoff_meta::is_drawing(file)
}

/// Puts a tip on one end of a line, and makes the line as much shorter.
fn tip(steps: &mut Vec<Step>, last: bool, (kind, w, l): iceoff_slides::End, wide: f32, ink: Hsla, canvas: &mut dyn Canvas) {
    let mut flat = iceoff_slides::flat(steps, 1.);
    if flat.iter().any(|f| f.1) || flat.is_empty() {
        return;
    }
    let line = if last { flat.last_mut() } else { flat.first_mut() };
    let Some((points, _)) = line else { return };
    let mut own = points.clone();
    if last {
        own.reverse();
    }
    let k = |s: u8| [2., 3., 5.][usize::from(s.min(2))] * wide.max(2.);
    let (high, long) = (k(w), k(l));
    let (x, y) = own[0];
    // Towards where the line comes from, some way back.
    let from = own.iter().copied().find(|p| (p.0 - x).hypot(p.1 - y) >= long * 0.9).unwrap_or(own[own.len() - 1]);
    let far = (from.0 - x).hypot(from.1 - y).max(1e-3);
    let (dx, dy) = ((from.0 - x) / far, (from.1 - y) / far);
    let at = |along: f32, off: f32| (x + dx * along - dy * off, y + dy * along + dx * off);
    let go = |(x, y)| Step::Go(x, y);
    let to = |(x, y)| Step::Line(x, y);
    let mut cut = 0.;
    match kind {
        Tip::Arrow => {
            canvas.path(&[go((x, y)), to(at(long, high / 2.)), to(at(long, -high / 2.)), Step::Close], None, ink);
            cut = long * 0.8;
        }
        Tip::Stealth => {
            canvas.path(&[go((x, y)), to(at(long, high / 2.)), to(at(long * 0.65, 0.)), to(at(long, -high / 2.)), Step::Close], None, ink);
            cut = long * 0.6;
        }
        Tip::Open => {
            canvas.path(&[go(at(long, high / 2.)), to(at(wide * 0.5, 0.)), to(at(long, -high / 2.))], Some(px(wide)), ink);
            cut = wide * 0.5;
        }
        Tip::Diamond => {
            let h = high / 2.;
            canvas.path(&[go(at(-long / 2., 0.)), to(at(0., h)), to(at(long / 2., 0.)), to(at(0., -h)), Step::Close], None, ink);
        }
        Tip::Oval => {
            let mut p = iceoff_slides::Pen::default();
            p.oval(0., 0., long / 2., high / 2.);
            let turn = Affine([dx, dy, -dy, dx, x, y]);
            canvas.path(&turn.steps(&p.steps), None, ink);
        }
        Tip::None => {}
    }
    if cut <= 0. {
        return;
    }
    // Off with what is under the tip.
    while own.len() > 2 && (own[1].0 - x).hypot(own[1].1 - y) < cut {
        own.remove(1);
    }
    let next = own[1];
    let n = (next.0 - x).hypot(next.1 - y).max(1e-3);
    let t = (cut / n).min(0.99);
    own[0] = (x + (next.0 - x) * t, y + (next.1 - y) * t);
    if last {
        own.reverse();
    }
    *points = own;
    *steps = flat
        .iter()
        .flat_map(|(points, _)| points.iter().enumerate().map(|(i, p)| if i == 0 { Step::Go(p.0, p.1) } else { Step::Line(p.0, p.1) }))
        .collect();
}

/// A shape grows with its words where it says so.
pub fn grown(b: &Body, t: &Text) -> Option<f32> {
    (b.room.fit == Fit::Grow && t.way == Way::Across).then(|| t.high + b.room.pad[1] + b.room.pad[3])
}

/// Where in the window something is.
pub fn bounds(to: Affine, p: Place) -> Bounds<Pixels> {
    let [x, y, w, h] = to.around(p.around());
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}
