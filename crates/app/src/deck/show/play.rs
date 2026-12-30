//! A presentation while it is shown: which page, how much of it, and how it came there.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Context, EventEmitter};
use iceoff_slides::{Affine, Come, Deck, Link, Page, Thing, Toward, What};

use super::Walk;

/// It was shown, and stopped at this page.
pub struct Over(pub usize);

/// Where one is: a page, and how often was pressed on it.
pub type At = (usize, usize);

pub struct Play {
    pub deck: Arc<Deck>,
    pub name: String,
    pub now: At,
    was: Option<At>,
    since: Instant,
    pub begun: Instant,
    /// Everybody is to look at whoever speaks: all is black, or white.
    pub veil: Option<bool>,
    /// The number of a page, while it is typed.
    typed: usize,
    /// When somebody wanted to go on where there is no more.
    pub no_more: Option<(Instant, bool)>,
    /// Where the light points, as parts of the page.
    pub light: Option<(f32, f32)>,
    /// All pages lie side by side, to choose one.
    pub all: bool,
}

impl EventEmitter<Over> for Play {}

/// Out and in again, softly.
fn soft(t: f32) -> f32 {
    if t < 0.5 { 4. * t * t * t } else { 1. - (-2. * t + 2.).powi(3) / 2. }
}

fn out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

impl Play {
    pub fn new(deck: Deck, page: usize, name: String) -> Self {
        let now = Instant::now();
        let mut made = Self {
            all: false,
            begun: now,
            deck: Arc::new(deck),
            light: None,
            name,
            no_more: None,
            now: (page, 0),
            since: now,
            typed: 0,
            veil: None,
            was: None,
        };
        if made.deck.pages.get(page).is_none_or(|p| p.hidden) {
            made.now.0 = made.beside(page, true).or_else(|| made.beside(page, false)).unwrap_or(0);
        }
        made
    }

    pub fn page(&self) -> &Arc<Page> {
        &self.deck.pages[self.now.0]
    }

    /// The nearest page that is shown.
    fn beside(&self, page: usize, on: bool) -> Option<usize> {
        let is_seen = |i: &usize| !self.deck.pages[*i].hidden;
        if on { (page + 1..self.deck.pages.len()).find(is_seen) } else { (0..page.min(self.deck.pages.len())).rev().find(is_seen) }
    }

    /// Which one of those that are shown it is, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        let seen = |to: usize| self.deck.pages[..to].iter().filter(|p| !p.hidden).count();
        (seen(self.now.0) + 1, seen(self.deck.pages.len()))
    }

    /// What is seen after the next press.
    pub fn next_at(&self) -> Option<At> {
        let (page, press) = self.now;
        if press < self.page().presses() { Some((page, press + 1)) } else { self.beside(page, true).map(|p| (p, 0)) }
    }

    fn change(&mut self, to: At, moves: bool, cx: &mut Context<Self>) {
        self.typed = 0;
        self.veil = None;
        self.no_more = None;
        self.all = false;
        self.was = moves.then_some(self.now);
        self.since = Instant::now();
        self.now = to;
        cx.notify();
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        if self.veil.is_some() {
            self.veil = None;
            return cx.notify();
        }
        if self.typed > 0 {
            return self.enter(cx);
        }
        match self.next_at() {
            Some(to) => self.change(to, true, cx),
            None => {
                self.no_more = Some((Instant::now(), true));
                cx.notify();
            }
        }
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        let (page, press) = self.now;
        if press > 0 {
            return self.change((page, press - 1), false, cx);
        }
        match self.beside(page, false) {
            Some(p) => self.change((p, self.deck.pages[p].presses()), false, cx),
            None => {
                self.no_more = Some((Instant::now(), false));
                cx.notify();
            }
        }
    }

    pub fn go(&mut self, page: usize, cx: &mut Context<Self>) {
        let page = page.min(self.deck.pages.len() - 1);
        self.change((page, 0), page != self.now.0, cx);
    }

    pub fn end(&mut self, last: bool, cx: &mut Context<Self>) {
        let to =
            if last { self.beside(self.deck.pages.len(), false) } else { self.beside(0, true).filter(|_| self.deck.pages[0].hidden).or(Some(0)) };
        self.go(to.unwrap_or(0), cx);
    }

    pub fn type_digit(&mut self, digit: usize) {
        self.typed = (self.typed * 10 + digit).min(9999);
    }

    /// Goes to the page whose number was typed, and on if there was none.
    pub fn enter(&mut self, cx: &mut Context<Self>) {
        match std::mem::take(&mut self.typed) {
            0 => self.next(cx),
            n => self.go(n.saturating_sub(self.deck.first as usize).min(self.deck.pages.len() - 1), cx),
        }
    }

    pub fn walk(&mut self, what: Walk, cx: &mut Context<Self>) {
        match what {
            Walk::Next => self.next(cx),
            Walk::Back => self.back(cx),
            Walk::Enter => self.enter(cx),
            Walk::First => self.end(false, cx),
            Walk::Last => self.end(true, cx),
            Walk::Cover { white } => self.cover(white, cx),
            Walk::All => {
                self.all = !self.all;
                cx.notify();
            }
            Walk::Leave if self.all => {
                self.all = false;
                cx.notify();
            }
            Walk::Leave => self.leave(cx),
            Walk::Speaker | Walk::Closer(_) => {}
        }
    }

    pub fn cover(&mut self, white: bool, cx: &mut Context<Self>) {
        self.veil = if self.veil == Some(white) { None } else { Some(white) };
        cx.notify();
    }

    pub fn follow(&mut self, link: &Link, cx: &mut Context<Self>) {
        match link {
            Link::Web(to) => cx.open_url(to),
            Link::Page(id) => {
                if let Some(p) = self.deck.pages.iter().position(|p| p.id == *id) {
                    self.go(p, cx);
                }
            }
            Link::Next => self.next(cx),
            Link::Back => self.back(cx),
            Link::First => self.end(false, cx),
            Link::Last => self.end(true, cx),
            Link::End => self.leave(cx),
            Link::Other(_) => {}
        }
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) {
        cx.emit(Over(self.now.0));
    }

    fn lasts(&self) -> Duration {
        let Some((page, _)) = self.was else { return Duration::ZERO };
        let ms = if page == self.now.0 {
            280
        } else {
            match self.page().come {
                Come::Cut => 0,
                Come::Fade => 380,
                Come::Push(_) | Come::Wipe(_) => 520,
                Come::Morph => 700,
            }
        };
        Duration::from_millis(ms)
    }

    /// How far something is on its way, and whether it still moves.
    pub fn is_moving(&self) -> bool {
        self.since.elapsed() < self.lasts() || self.no_more.is_some_and(|n| n.0.elapsed() < Duration::from_millis(320))
    }

    /// When the next one comes by itself.
    pub fn waits(&self) -> Option<Duration> {
        let stays = self.page().stays?;
        self.next_at()?;
        Some((self.lasts() + Duration::from_secs_f32(stays.clamp(0., 86_400.))).saturating_sub(self.since.elapsed()))
    }

    /// The page shakes its head: so far to the side, as part of its width.
    fn shake(&self) -> f32 {
        let Some((at, on)) = self.no_more else { return 0. };
        let t = at.elapsed().as_secs_f32() / 0.32;
        if t >= 1. { 0. } else { (t * std::f32::consts::PI).sin() * if on { -0.012 } else { 0.012 } }
    }

    pub fn layers(&self) -> Vec<Layer> {
        let lasts = self.lasts().as_secs_f32();
        let t = if lasts > 0. { (self.since.elapsed().as_secs_f32() / lasts).min(1.) } else { 1. };
        let mut all = match self.was.filter(|_| t < 1.) {
            Some(was) if was.0 == self.now.0 => step(&self.deck, was, self.now, out(t)),
            Some(was) => turn(&self.deck, was, self.now, t),
            None => vec![Layer::whole(&self.deck, self.now)],
        };
        let by = self.shake();
        all.iter_mut().for_each(|l| l.by.0 += by);
        all
    }
}

/// A thing of a page, or some of its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub nth: usize,
    pub only: Option<Vec<usize>>,
    pub bare: bool,
}

/// Some of a page, painted in one go.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub page: usize,
    pub alpha: f32,
    /// How far to the side, and down, as parts of the page.
    pub by: (f32, f32),
    /// What of the page is seen: left, top, right, bottom, as parts of it.
    pub seen: [f32; 4],
    /// With the ground of the page.
    pub ground: bool,
    pub all: Vec<Piece>,
    /// Where all of it goes before that, in the page's own measure.
    pub to: Affine,
}

impl Layer {
    fn new(page: usize, alpha: f32) -> Self {
        Self { all: vec![], alpha, by: (0., 0.), ground: false, page, seen: [0., 0., 1., 1.], to: Affine::default() }
    }

    pub fn whole(deck: &Deck, (page, press): At) -> Self {
        let p = &deck.pages[page];
        let all = p.things.iter().enumerate().filter(|(_, t)| p.is_there(t.id, None, press));
        let all = all.map(|(nth, t)| Piece { bare: false, nth, only: there(p, t, press) }).collect();
        Self { all, ground: true, ..Self::new(page, 1.) }
    }
}

/// Which paragraphs are there, where they come one by one.
fn there(p: &Page, t: &Thing, press: usize) -> Option<Vec<usize>> {
    if !p.steps.iter().any(|c| c.thing == t.id && c.para.is_some()) {
        return None;
    }
    let count = t.body().map_or(0, |b| b.paras.len());
    Some((0..count).filter(|i| p.is_there(t.id, Some(*i), press)).collect())
}

/// Something comes or goes on a page.
fn step(deck: &Deck, was: At, now: At, t: f32) -> Vec<Layer> {
    let p = &deck.pages[now.0];
    let mut made = vec![Layer { ground: true, ..Layer::new(now.0, 1.) }];
    let mut put = |alpha: f32, piece: Piece| {
        if let Some(l) = made.last_mut().filter(|l| l.alpha.to_bits() == alpha.to_bits()) {
            l.all.push(piece);
        } else {
            made.push(Layer { all: vec![piece], ..Layer::new(now.0, alpha) });
        }
    };
    for (nth, thing) in p.things.iter().enumerate() {
        let (a, b) = (p.is_there(thing.id, None, was.1), p.is_there(thing.id, None, now.1));
        let (pa, pb) = (there(p, thing, was.1), there(p, thing, now.1));
        match (a, b) {
            (false, false) => {}
            (true, true) if pa == pb => put(1., Piece { bare: false, nth, only: pb }),
            (true, true) => {
                let (pa, pb) = (pa.unwrap_or_default(), pb.unwrap_or_default());
                let part = |from: &[usize], other: &[usize], both: bool| Some(from.iter().copied().filter(|i| other.contains(i) == both).collect());
                put(1., Piece { bare: false, nth, only: part(&pa, &pb, true) });
                put(t, Piece { bare: true, nth, only: part(&pb, &pa, false) });
                put(1. - t, Piece { bare: true, nth, only: part(&pa, &pb, false) });
            }
            (false, true) => put(t, Piece { bare: false, nth, only: pb }),
            (true, false) => put(1. - t, Piece { bare: false, nth, only: pa }),
        }
    }
    made.retain(|l| l.ground || !l.all.is_empty());
    made
}

/// One page takes the place of another.
fn turn(deck: &Deck, was: At, now: At, t: f32) -> Vec<Layer> {
    let (a, b) = (Layer::whole(deck, was), Layer::whole(deck, now));
    match deck.pages[now.0].come {
        Come::Cut => vec![b],
        Come::Fade => vec![a, Layer { alpha: out(t), ..b }],
        Come::Push(way) => {
            let t = soft(t);
            let (x, y) = match way {
                Toward::Left => (-1., 0.),
                Toward::Up => (0., -1.),
                Toward::Right => (1., 0.),
                Toward::Down => (0., 1.),
            };
            // They lie over each other by a hair, so that nothing shines through between them.
            let left = (t - 1.) * 0.999;
            vec![Layer { by: (x * t, y * t), ..a }, Layer { by: (x * left, y * left), ..b }]
        }
        Come::Wipe(way) => {
            let t = soft(t);
            let seen = match way {
                Toward::Left => [1. - t, 0., 1., 1.],
                Toward::Up => [0., 1. - t, 1., 1.],
                Toward::Right => [0., 0., t, 1.],
                Toward::Down => [0., 0., 1., t],
            };
            vec![a, Layer { seen, ..b }]
        }
        Come::Morph => morph(deck, a, b, t),
    }
}

/// How alike two things are: none where they have nothing to do with each other.
fn alike(a: &Thing, b: &Thing) -> Option<u8> {
    if std::mem::discriminant(&a.what) != std::mem::discriminant(&b.what) {
        return None;
    }
    if a.name == b.name && a.name.starts_with("!!") {
        return Some(5);
    }
    let words = |t: &Thing| t.body().map(iceoff_slides::Body::text).filter(|s| !s.trim().is_empty());
    match (&a.what, &b.what) {
        (What::Picture(x), What::Picture(y)) => (x.tile.file == y.tile.file).then_some(4),
        _ if a.what == b.what => Some(4),
        _ => match (words(a), words(b)) {
            (Some(x), Some(y)) if x == y => Some(3),
            // Titles are different on each page, and stand in the same place.
            (Some(_), Some(_)) => None,
            (None, None) if a.name == b.name && a.id == b.id => Some(2),
            _ => None,
        },
    }
}

/// What is on both pages goes from one place to the other.
fn morph(deck: &Deck, a: Layer, b: Layer, t: f32) -> Vec<Layer> {
    let (pa, pb) = (&deck.pages[a.page], &deck.pages[b.page]);
    let mut free: Vec<usize> = (0..a.all.len()).collect();
    let mut found: Vec<Option<usize>> = vec![None; b.all.len()];
    // Those that are most alike find each other first.
    for want in (2..=5).rev() {
        for (k, to) in b.all.iter().enumerate().filter(|(k, _)| found[*k].is_none()).collect::<Vec<_>>() {
            let at = free.iter().position(|i| alike(&pa.things[a.all[*i].nth], &pb.things[to.nth]) == Some(want));
            if let Some(i) = at {
                found[k] = Some(free.remove(i));
            }
        }
    }
    let gone: Vec<Piece> = free.iter().map(|i| a.all[*i].clone()).collect();
    let mut made = vec![Layer { all: vec![], ..a.clone() }, Layer { all: vec![], alpha: out(t), ..b.clone() }];
    if t < 0.5 {
        made.push(Layer { all: gone, alpha: 1. - t * 2., ground: false, ..a.clone() });
    }
    let way = soft(t);
    let box_of = |t: &Thing| [t.at.x, t.at.y, t.at.w, t.at.h];
    let onto = |from: [f32; 4], to: [f32; 4]| {
        let k = |a: f32, b: f32| if a > 0.5 { b / a } else { 1. };
        Affine::moved(-from[0], -from[1]).then(Affine::scaled(k(from[2], to[2]), k(from[3], to[3]))).then(Affine::moved(to[0], to[1]))
    };
    for (k, piece) in b.all.iter().enumerate() {
        let one = |l: &Layer, p: &Piece, alpha: f32, to: Affine| Layer { all: vec![p.clone()], alpha, ground: false, to, ..l.clone() };
        let Some(i) = found[k] else {
            if t > 0.5 {
                made.push(one(&b, piece, t * 2. - 1., Affine::default()));
            }
            continue;
        };
        let (x, y) = (&pa.things[a.all[i].nth], &pb.things[piece.nth]);
        let (from, to) = (box_of(x), box_of(y));
        let now: [f32; 4] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * way);
        if x.what == y.what {
            made.push(one(&b, piece, 1., onto(to, now)));
        } else {
            made.push(one(&a, &a.all[i], 1., onto(from, now)));
            made.push(one(&b, piece, way, onto(to, now)));
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_slides::{Body, Cue, Fill, Layout, Look, Para, Place, Room, Shape};

    fn words(id: u32, x: f32, text: &[&str]) -> Arc<Thing> {
        let body = Body::new(text.iter().map(|t| Para::with(t, Look::default())).collect(), Room::default(), Arc::default());
        Thing::new(id, Place::new(x, 0., 100., 50.), What::Shape(Shape { body: Some(body), fill: Fill::None, ..Shape::default() })).into()
    }

    fn deck(pages: Vec<Page>) -> Deck {
        let pages = pages.into_iter().map(Arc::new).collect();
        Deck { first: 1, layouts: vec![Arc::new(Layout::default())], pages, size: (960., 540.), usual: Arc::default() }
    }

    #[test]
    fn points_come_one_by_one() {
        let cue = |para, press| Cue { goes: false, para: Some(para), press, thing: 2 };
        let page = Page { steps: vec![cue(1, 1), cue(2, 2)], things: vec![words(1, 0., &["a"]), words(2, 0., &["b", "c", "d"])], ..Page::default() };
        let d = deck(vec![page]);
        assert_eq!(d.pages[0].presses(), 2);
        let first = Layer::whole(&d, (0, 0));
        assert_eq!(first.all.iter().map(|p| p.only.clone()).collect::<Vec<_>>(), [None, Some(vec![0])]);
        let on = step(&d, (0, 0), (0, 1), 0.5);
        assert_eq!(on.len(), 2);
        assert!(on[0].ground && on[0].all[1].only == Some(vec![0]));
        assert!(on[1].all[0].bare && on[1].all[0].only == Some(vec![1]));
    }

    #[test]
    fn what_is_on_both_pages_goes_from_one_place_to_the_other() {
        let one = Page { things: vec![words(1, 0., &["Same"]), words(2, 0., &["Gone"])], ..Page::default() };
        let two = Page { come: Come::Morph, things: vec![words(7, 200., &["Same"]), words(8, 0., &["New"])], ..Page::default() };
        let d = deck(vec![one, two]);
        let made = turn(&d, (0, 0), (1, 0), 0.5);
        let same = made.iter().find(|l| !l.ground && l.page == 1 && l.all[0].nth == 0).expect("it is there");
        assert_eq!(same.to.at(200., 0.), (100., 0.));
        assert!(same.alpha > 0.99);
    }
}
