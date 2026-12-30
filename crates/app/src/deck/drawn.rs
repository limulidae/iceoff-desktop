//! Pages that iceoff draws from what is written on them: when that is done, and writing in the drawing itself.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Context, Pixels, Point, Window};
use iceoff_sketch::icons::Icon;
use iceoff_sketch::{Cover, Kind as Way, Paper, Ruler};
use iceoff_slides::{Affine, Body, Deck, Page, Role, Source, Spot, Thing, What};

use super::paint::Brush;
use super::scene::{self, Target, Wording};
use super::stage::{Kind, Stage};
use super::text;
use super::typing::Typing;
use crate::writer::Do;

/// Stands for the words a page was drawn from, in place of the number of a thing.
pub const SOURCE: u32 = u32::MAX;

pub fn source() -> Target {
    Target { cell: None, path: vec![SOURCE] }
}

/// What a page is still to be drawn from again: in the way it is, or in the one that suits it best by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stale {
    Same,
    Best,
}

struct Measure<'a> {
    page: &'a text::Page,
    window: &'a Window,
}

impl Ruler for Measure<'_> {
    fn measure(&self, body: &Body, wide: f32) -> (f32, f32) {
        // A hair more than there is keeps a line from breaking where it just fits.
        let t = text::Text::new(body, [0., 0., wide + 0.5, 1e5], self.page, self.window);
        (t.wide + 1., t.high)
    }
}

/// The place of a layout into which points are written.
pub fn place_for_words<'a>(deck: &'a Deck, page: &Page) -> Option<&'a Thing> {
    let places = &deck.layout(page).places;
    let by = |r: Role| places.iter().find(|t| t.holder.is_some_and(|h| h.role == r));
    by(Role::Any).or_else(|| by(Role::Words))
}

/// Where on a page there is room for a drawing: where its points would stand, less what somebody has put there.
fn area(deck: &Deck, page: &Page) -> [f32; 4] {
    let (w, h) = deck.size;
    let mut a = place_for_words(deck, page).map_or([w / 16., h * 0.23, w * 0.875, h * 0.66], |t| t.at.around());
    let others =
        page.things.iter().filter(|t| t.holder.is_none() && !t.hidden && !iceoff_sketch::is_drawn(t) && !super::stage::is_wide(t.at, deck.size));
    let gap = w / 40.;
    for t in others {
        let [x, y, ow, oh] = t.at.around();
        let covers = (x + ow).min(a[0] + a[2]) - x.max(a[0]) > 0. && (y + oh).min(a[1] + a[3]) - y.max(a[1]) > 0.;
        if !covers {
            continue;
        }
        // The side with the most room is what is left.
        let sides = [
            [a[0], a[1], x - gap - a[0], a[3]],
            [x + ow + gap, a[1], a[0] + a[2] - x - ow - gap, a[3]],
            [a[0], a[1], a[2], y - gap - a[1]],
            [a[0], y + oh + gap, a[2], a[1] + a[3] - y - oh - gap],
        ];
        let best = sides.into_iter().filter(|s| s[2] > w * 0.25 && s[3] > h * 0.2).max_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])));
        a = best.unwrap_or(a);
    }
    a
}

/// Draws a page from its source.
pub fn redrawn(deck: &Deck, page: &mut Page, ground: &text::Page, way: Option<Way>, writing: Option<usize>, window: &Window) {
    let ruler = Measure { page: ground, window };
    let paper = Paper { area: area(deck, page), base: deck.usual.clone(), palette: ground.palette, ruler: &ruler, size: deck.size };
    let title = page.things.iter().filter(|t| t.holder.is_some_and(|h| h.role.is_title())).find_map(|t| t.body().map(Body::text)).unwrap_or_default();
    iceoff_sketch::redraw(page, &title, &paper, way, writing);
}

/// Whether a presentation is dressed by iceoff, so that it may draw whole pages.
pub fn is_ours(deck: &Deck) -> bool {
    iceoff_power::look(deck).is_some()
}

/// A page with a title and little else, in a presentation of iceoff's own.
pub fn is_first(deck: &Deck, page: &Page) -> bool {
    &*deck.layout(page).kind == "title" && is_ours(deck)
}

fn cover_of(page: &Page) -> Option<Cover> {
    page.source.as_ref().and_then(|s| Cover::of(&s.how))
}

/// What a presentation is about, in icons: first what the title says, and then what its pages say, one of each before the next.
fn hints(deck: &Deck, page: &Page) -> Vec<&'static Icon> {
    let title = page.title().unwrap_or_default();
    let under =
        page.things.iter().filter(|t| t.holder.is_some_and(|h| h.role == Role::Subtitle)).find_map(|t| t.body().map(Body::text)).unwrap_or_default();
    let mut said: Vec<String> =
        title.split(['：', ':', '，', ',', '、', '。', '；']).chain([title.as_str(), under.as_str()]).map(str::to_owned).collect();
    let pages: Vec<(String, Vec<String>)> = deck
        .pages
        .iter()
        .filter(|p| p.id != page.id)
        .map(|p| {
            let own = p.source.as_ref().map(|s| &s.body).or_else(|| written(p).and_then(|id| p.thing(id)).and_then(|t| t.body()));
            (p.title().unwrap_or_default(), own.map_or_else(Vec::new, |b| b.paras.iter().map(|p| p.text.clone()).collect()))
        })
        .collect();
    said.extend(pages.iter().map(|p| p.0.clone()));
    let most = pages.iter().map(|p| p.1.len()).max().unwrap_or(0).min(6);
    said.extend((0..most).flat_map(|i| pages.iter().filter_map(move |p| p.1.get(i).cloned())));
    said.retain(|s| !s.trim().is_empty());
    let all: Vec<(&str, &str)> = said.iter().map(|s| (s.as_str(), "")).collect();
    iceoff_sketch::icons::choose(&all).into_iter().flatten().take(8).collect()
}

pub fn covered(deck: &Deck, page: &mut Page, ground: &text::Page, way: Cover, chosen: bool, window: &Window) {
    let ruler = Measure { page: ground, window };
    let paper = Paper { area: area(deck, page), base: deck.usual.clone(), palette: ground.palette, ruler: &ruler, size: deck.size };
    let hints = hints(deck, page);
    iceoff_sketch::cover(page, way, chosen, &paper, &hints, &deck.layout(page).places);
}

/// A page of which only the title is written, as one that stands between the others.
pub fn as_first(deck: &Deck, page: &Page) -> Option<Page> {
    let layout = deck.layouts.iter().position(|l| &*l.kind == "title").filter(|_| is_ours(deck))?;
    let is_open = |t: &Thing| t.holder.is_some_and(|h| matches!(h.role, Role::Words | Role::Any)) && t.body().is_some_and(Body::is_empty);
    let is_alone = page.things.iter().all(|t| t.holder.is_some_and(|h| h.role.is_title() || h.role.is_foot()) || is_open(t));
    if page.source.is_some() || !is_alone || page.title().is_none_or(|t| t.trim().is_empty()) || is_first(deck, page) {
        return None;
    }
    let mut p = Page { layout, ..page.clone() };
    p.things.retain(|t| !is_open(t));
    let place = deck.layouts[layout].places.iter().find(|t| t.holder.is_some_and(|h| h.role.is_title()))?;
    for t in p.things.iter_mut().filter(|t| t.holder.is_some_and(|h| h.role.is_title())) {
        let words = t.body().map(|b| b.paras.clone()).unwrap_or_default();
        let mut n = Thing { follows: true, id: t.id, origin: None, ..place.clone() };
        n.body_mut()?.paras = words;
        *t = Arc::new(n);
    }
    Some(p)
}

/// The way that suits a page best: tiles at the very beginning, and a page all in colour between chapters.
pub fn best_cover(n: usize) -> Cover {
    if n == 0 { Cover::Tiles } else { Cover::Field }
}

/// What pages were drawn from is found again when a file is opened.
pub fn recall(deck: &mut Deck) {
    for i in 0..deck.pages.len() {
        if !deck.pages[i].things.iter().any(|t| iceoff_sketch::is_drawn(t)) {
            continue;
        }
        let like = place_for_words(deck, &deck.pages[i]).and_then(|t| t.body().cloned()).unwrap_or_default();
        iceoff_sketch::recall(Arc::make_mut(&mut deck.pages[i]), &like);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    Cover(Cover),
    Way(Way),
    /// Only a list, as it was written.
    Words,
}

/// Another way a page could look, with its own words.
#[derive(Clone)]
pub struct Look {
    pub way: Manner,
    pub page: Arc<Page>,
    pub is_now: bool,
}

/// Draws again what was drawn, on one page or on all of them, because the colours are others now.
fn redress(deck: &mut Deck, easel: &super::paint::Easel, only: Option<usize>, window: &Window) {
    for n in (0..deck.pages.len()).filter(|n| only.is_none_or(|o| o == *n)) {
        let Some(s) = deck.pages[n].source.clone() else { continue };
        let ground = super::leaf::brush(easel, deck, &deck.pages[n], n, window.scale_factor()).ground;
        let mut p = (*deck.pages[n]).clone();
        match Cover::of(&s.how) {
            Some(way) => covered(deck, &mut p, &ground, way, s.chosen, window),
            None => redrawn(deck, &mut p, &ground, Way::of(&s.how), None, window),
        }
        deck.pages[n] = Arc::new(p);
    }
}

/// The page that is seen in all looks a presentation can have.
#[derive(Default)]
pub struct Dresses(RefCell<Option<(u64, usize, Worn)>>);

/// One page after the other, each with a presentation that is dressed for it.
pub type Worn = Rc<Vec<(Deck, Arc<Page>)>>;

/// The looks of one state of a page.
#[derive(Default)]
pub struct Looks(RefCell<Option<(u64, u32, Vec<Look>)>>);

impl Stage {
    pub fn writes_source(&self) -> bool {
        self.typing.as_ref().is_some_and(|t| t.target.path == [SOURCE])
    }

    /// The thing in which the caret stands.
    pub fn seat(&self) -> Option<u32> {
        if self.writes_source() { self.seat_of(self.typing.as_ref()?.head).map(|s| s.id) } else { self.typing.as_ref()?.target.path.first().copied() }
    }

    /// Where some of the source's words are seen. The end of one and the beginning of the next are told apart by what lies between them.
    fn seat_of(&self, s: Spot) -> Option<&Arc<Thing>> {
        let all = self.now()?.things.iter().filter_map(|t| t.part.as_ref().filter(|p| p.para == s.para).map(|p| (t, p)));
        let far = |r: &std::ops::Range<usize>| if s.at < r.start { (r.start - s.at) * 2 } else { s.at.saturating_sub(r.end) * 2 + 1 };
        let far = |r: &std::ops::Range<usize>| if r.start <= s.at && s.at <= r.end { 0 } else { far(r) };
        all.min_by_key(|(_, p)| (far(&p.range), p.twice)).map(|(t, _)| t)
    }

    /// The words the caret is in, and by how much their places are off from those of the source.
    pub fn seated<'a>(&'a self, brush: &Brush, s: Spot, window: &Window) -> Option<(Wording<'a>, Spot)> {
        let t = self.typing.as_ref()?;
        if !self.writes_source() {
            return Some((scene::wording(brush, self.now()?, &t.target, self.to(), window)?, s));
        }
        let seat = self.seat_of(s)?;
        let w = scene::wording(brush, self.now()?, &Target { cell: None, path: vec![seat.id] }, self.to(), window)?;
        let r = &seat.part.as_ref()?.range;
        Some((w, Spot::new(0, s.at.clamp(r.start, r.end) - r.start)))
    }

    /// What a stretch of the words somebody is in covers: each box in its own places, and what leads from there to the window.
    pub fn covered(&self, brush: &Brush, range: &std::ops::Range<Spot>, window: &Window) -> Vec<(Affine, [f32; 4])> {
        if !self.writes_source() {
            let w = self.wording(brush, window);
            return w.map(|w| w.text.areas(range).into_iter().map(|a| (w.by, a)).collect()).unwrap_or_default();
        }
        let Some(page) = self.now() else { return vec![] };
        let mut made = vec![];
        for t in &page.things {
            let Some(p) = t.part.as_ref().filter(|p| !p.twice) else { continue };
            let (a, b) = (Spot::new(p.para, p.range.start), Spot::new(p.para, p.range.end));
            let (from, to) = (range.start.max(a), range.end.min(b));
            if from >= to {
                continue;
            }
            let local = Spot::new(0, from.at - p.range.start)..Spot::new(0, to.at - p.range.start);
            if let Some(w) = scene::wording(brush, page, &Target { cell: None, path: vec![t.id] }, self.to(), window) {
                made.extend(w.text.areas(&local).into_iter().map(|a| (w.by, a)));
            }
        }
        made
    }

    /// A place in the words of a thing, as a place in the source.
    pub fn in_source(&self, id: u32, s: Spot) -> Spot {
        match self.now().and_then(|p| p.thing(id)).and_then(|t| t.part.as_ref()) {
            Some(p) if self.writes_source() => Spot::new(p.para, (p.range.start + s.at).min(p.range.end)),
            _ => s,
        }
    }

    /// Whether something shows words of the source, and so is written in there.
    pub fn is_of_source(&self, id: u32) -> bool {
        self.now().is_some_and(|p| p.source.is_some() && p.thing(id).is_some_and(|t| t.part.is_some()))
    }

    /// The box of words nearest to a place of the window.
    pub fn nearest(&self, p: Point<Pixels>) -> Option<u32> {
        let (x, y) = self.to().back().at(p.x.into(), p.y.into());
        let all = self.now()?.things.iter().filter(|t| t.part.is_some());
        let far = |t: &&Arc<Thing>| {
            let [l, u, w, h] = t.at.around();
            let (dx, dy) = ((l - x).max(x - l - w).max(0.), (u - y).max(y - u - h).max(0.));
            dx.hypot(dy) + if t.part.as_ref().is_some_and(|p| p.twice) { 0.5 } else { 0. }
        };
        all.min_by(|a, b| far(a).total_cmp(&far(b))).map(|t| t.id)
    }

    /// The box above or below the one the caret is in, for going there with the arrows.
    pub fn next_seat(&self, down: bool, (x, y): (f32, f32)) -> Option<u32> {
        let now = self.seat()?;
        let all = self.now()?.things.iter().filter(|t| t.id != now && t.part.as_ref().is_some_and(|p| !p.twice));
        let far = |t: &Arc<Thing>| {
            let [l, u, w, h] = t.at.around();
            let dy = if down { u - y } else { y - u - h };
            (dy > -4.).then(|| dy.max(0.) * 2. + (l - x).max(x - l - w).max(0.))
        };
        all.filter_map(|t| far(t).map(|f| (t.id, f))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|t| t.0)
    }

    /// Draws again what has to be. Whoever knows the window calls this before anything is asked about where words are.
    pub fn freshen(&mut self, window: &Window) {
        let Some(stale) = self.stale.take() else { return };
        self.draw_covers(stale, window);
        let Some(page) = self.now().filter(|p| p.source.is_some() && cover_of(p).is_none()).cloned() else { return };
        let Some(ground) = self.brush(window).map(|b| b.ground) else { return };
        let way = page.source.as_ref().filter(|s| stale == Stale::Same || s.chosen).and_then(|s| Way::of(&s.how));
        let writing = self.typing.as_ref().filter(|_| self.writes_source()).map(|t| t.head.para);
        let mut page = page;
        redrawn(&self.deck, Arc::make_mut(&mut page), &ground, way, writing, window);
        // A → B → C has become three points.
        if let (Some(s), Some(t)) = (&page.source, &mut self.typing)
            && t.target.path == [SOURCE]
            && !s.body.is_in(t.head)
        {
            (t.head, t.anchor) = (s.body.end(), s.body.end());
        }
        let n = self.page;
        self.deck.pages[n] = page;
        self.keep_step();
        self.picked.retain(|id| self.deck.pages[n].thing(*id).is_some());
        if let Some(para) = self.then_pick.take().filter(|_| self.typing.is_none()) {
            // What is said under a point belongs to its card.
            let all = &self.deck.pages[n].things;
            let id = all.iter().find(|t| point_of(t) == Some(para)).map(|t| t.id);
            self.picked = id.map_or_else(Vec::new, |id| self.siblings(id));
        }
    }

    /// First pages show what the others are about, so they are drawn again whenever one of those has been.
    fn draw_covers(&mut self, stale: Stale, window: &Window) {
        for n in 0..self.deck.pages.len() {
            let page = self.deck.pages[n].clone();
            let Some(way) = cover_of(&page).filter(|_| n == self.page || stale == Stale::Best) else { continue };
            let Some(s) = &page.source else { continue };
            let ground = super::leaf::brush(&self.easel, &self.deck, &page, n, window.scale_factor()).ground;
            let mut new = (*page).clone();
            covered(&self.deck, &mut new, &ground, way, s.chosen, window);
            if new != *page {
                self.deck.pages[n] = Arc::new(new);
            }
        }
    }

    /// Whether the look of all pages can be changed.
    pub fn can_dress(&self) -> bool {
        is_ours(&self.deck)
    }

    pub fn dresses(&self, window: &Window) -> Worn {
        if let Some((v, n, all)) = &*self.dresses.0.borrow()
            && (*v, *n) == (self.version, self.page)
        {
            return all.clone();
        }
        let one = |look: &'static iceoff_power::Look| {
            let mut deck = Deck { layouts: iceoff_power::dressed(&self.deck, look)?, ..self.deck.clone() };
            redress(&mut deck, &self.easel, Some(self.page), window);
            let page = deck.pages.get(self.page)?.clone();
            Some((deck, page))
        };
        let all = Rc::new(iceoff_power::LOOKS.iter().filter_map(one).collect::<Vec<_>>());
        *self.dresses.0.borrow_mut() = Some((self.version, self.page, all.clone()));
        all
    }

    /// Which of them it has.
    pub fn dress_now(&self) -> Option<usize> {
        let own = iceoff_power::look(&self.deck)?.name;
        iceoff_power::LOOKS.iter().position(|l| l.name == own)
    }

    pub fn wear(&mut self, nth: usize, window: &Window, cx: &mut Context<Self>) {
        if self.dress_now() == Some(nth) {
            return;
        }
        self.quit_words(cx);
        self.freshen(window);
        let Some(all) = iceoff_power::LOOKS.get(nth).and_then(|l| iceoff_power::dressed(&self.deck, l)) else { return };
        // One look after the other is tried, and one step back leads to how it was before.
        self.note(Kind::Dress(vec![], "all"));
        self.deck.layouts = all;
        redress(&mut self.deck, &self.easel, None, window);
        self.changed(cx);
    }

    /// Leaves the words somebody is in. A page that was written in is drawn then.
    pub fn quit_words(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.typing.take() else { return };
        let n = self.page;
        let Some(page) = self.deck.pages.get(n).cloned() else { return };
        if t.target.path == [SOURCE] {
            // Paragraphs without a word are no points.
            if let Some(s) = page.source.as_ref().filter(|s| s.body.paras.iter().any(|p| p.text.trim().is_empty())) {
                let paras: Vec<_> = s.body.paras.iter().filter(|p| !p.text.trim().is_empty()).cloned().collect();
                let p = Arc::make_mut(&mut self.deck.pages[n]);
                if paras.is_empty() {
                    self.write_out(cx);
                    return;
                }
                p.source = Some(Arc::new(Source { body: Body { paras, ..s.body.clone() }, ..(**s).clone() }));
            }
            self.stale = Some(Stale::Best);
            return cx.notify();
        }
        if page.source.is_some() {
            // The title says which point matters most.
            self.stale = Some(Stale::Best);
            return cx.notify();
        }
        if t.is_new && is_first(&self.deck, &page) && page.title().is_some_and(|t| !t.trim().is_empty()) && !self.left_alone.contains(&page.id) {
            self.typing = Some(t);
            self.note(Kind::One);
            self.typing = None;
            Arc::make_mut(&mut self.deck.pages[n]).source =
                Some(Arc::new(Source { body: Body::default(), chosen: false, how: best_cover(n).code().into() }));
            self.stale = Some(Stale::Best);
            return self.changed(cx);
        }
        if t.is_new && self.draws_itself(&page, t.target.path[0]) {
            self.typing = Some(t);
            self.note(Kind::One);
            self.typing = None;
            self.draw_from(written(&self.deck.pages[n]), false, None);
            self.changed(cx);
        }
    }

    /// Whether a page is drawn by itself once its points are written: in presentations iceoff has begun, unless somebody took that back.
    fn draws_itself(&self, page: &Page, id: u32) -> bool {
        let is_ours = is_ours(&self.deck);
        let Some(t) = page.thing(id) else { return false };
        let is_place = t.holder.is_some_and(|h| matches!(h.role, Role::Words | Role::Any)) && t.follows;
        is_ours && is_place && !self.left_alone.contains(&page.id) && t.body().is_some_and(|b| !b.is_empty())
    }

    /// Makes the words in a place the source of the page.
    fn draw_from(&mut self, id: Option<u32>, chosen: bool, way: Option<Way>) {
        let n = self.page;
        let page = Arc::make_mut(&mut self.deck.pages[n]);
        let Some(body) = id.and_then(|id| page.thing(id)).and_then(|t| t.body().cloned()) else { return };
        page.things.retain(|t| Some(t.id) != id);
        let paras: Vec<_> = body.paras.iter().filter(|p| !p.text.trim().is_empty()).cloned().collect();
        let how = way.map_or("", Way::code).into();
        page.source = Some(Arc::new(Source { body: Body { paras, ..body }, chosen, how }));
        self.stale = Some(if way.is_some() { Stale::Same } else { Stale::Best });
    }

    /// The page as it was written: its points in a list.
    fn write_out(&mut self, cx: &mut Context<Self>) {
        let n = self.page;
        let place = self.now().and_then(|p| place_for_words(&self.deck, p)).cloned();
        let page = Arc::make_mut(&mut self.deck.pages[n]);
        let Some(source) = page.source.take() else { return };
        page.things.retain(|t| !iceoff_sketch::is_drawn(t));
        let id = page.free_id();
        let mut t = place.unwrap_or_else(|| {
            Thing::new(
                id,
                iceoff_slides::Place::new(60., 124., 840., 356.),
                What::Shape(iceoff_slides::Shape { is_text: true, ..iceoff_slides::Shape::default() }),
            )
        });
        (t.id, t.follows, t.origin) = (id, true, None);
        if let What::Shape(s) = &mut t.what {
            s.plain = true;
            let like = s.body.clone().unwrap_or_default();
            s.body = Some(Body { base: like.base, raw: None, room: like.room, ..source.body.clone() });
        }
        page.things.push(Arc::new(t));
        self.picked.clear();
        self.stale = None;
        self.left_alone.insert(self.deck.pages[n].id);
        self.changed(cx);
    }

    /// How much of the room for the page is kept for the other looks it could have, below it.
    /// Always, so that the page never moves under somebody's hands.
    pub fn shelf_high(&self) -> f32 {
        96.
    }

    /// Whether there is anything to choose. Not while somebody writes: then the page is what matters.
    pub fn has_looks(&self) -> bool {
        let Some(p) = self.now() else { return false };
        self.typing.is_none()
            && self.asking.is_none()
            && (as_first(&self.deck, p).is_some()
                || is_first(&self.deck, p) && p.title().is_some_and(|t| !t.trim().is_empty())
                || cover_of(p).is_none() && p.source.is_some()
                || written(p).and_then(|id| p.thing(id)).and_then(|t| t.body()).is_some_and(|b| b.text().chars().count() > 3))
    }

    /// Where each of the looks is shown, and the one under the mouse.
    pub fn shelf(&self, n: usize) -> Vec<gpui::Bounds<Pixels>> {
        let (h, gap) = (64., 14.);
        let w = h * self.deck.size.0 / self.deck.size.1.max(1.);
        let all = n as f32 * (w + gap) - gap;
        let k = ((f32::from(self.view.size.width) - 48.) / all).min(1.);
        let (w, h, gap) = (w * k, h * k, gap * k);
        let left = f32::from(self.view.origin.x) + (f32::from(self.view.size.width) - all * k) / 2.;
        let top = f32::from(self.view.bottom()) - h - 18.;
        (0..n)
            .map(|i| gpui::Bounds::new(gpui::point(gpui::px(left + i as f32 * (w + gap)), gpui::px(top)), gpui::size(gpui::px(w), gpui::px(h))))
            .collect()
    }

    /// The other ways this page could be drawn, each with its own words.
    pub fn looks(&self, window: &Window) -> Vec<Look> {
        let Some(page) = self.now() else { return vec![] };
        if let Some((v, id, all)) = &*self.looks.0.borrow()
            && (*v, *id) == (self.version, page.id)
        {
            return all.clone();
        }
        let all = self.make_looks(page, window);
        *self.looks.0.borrow_mut() = Some((self.version, page.id, all.clone()));
        all
    }

    fn make_looks(&self, page: &Arc<Page>, window: &Window) -> Vec<Look> {
        let Some(ground) = self.brush(window).map(|b| b.ground) else { return vec![] };
        if let Some(first) = as_first(&self.deck, page) {
            let one = |way: Cover| {
                let mut p = first.clone();
                covered(&self.deck, &mut p, &ground, way, true, window);
                Look { is_now: false, page: Arc::new(p), way: Manner::Cover(way) }
            };
            let mut all: Vec<Look> = [Cover::Field, Cover::Tiles, Cover::Band].map(one).into();
            all.push(Look { is_now: true, page: page.clone(), way: Manner::Words });
            return all;
        }
        if is_first(&self.deck, page) {
            let now = cover_of(page).unwrap_or(Cover::Plain);
            let one = |way: Cover| {
                let mut p = (**page).clone();
                covered(&self.deck, &mut p, &ground, way, true, window);
                Look { is_now: now == way, page: Arc::new(p), way: Manner::Cover(way) }
            };
            return iceoff_sketch::COVERS.into_iter().map(one).collect();
        }
        let title = page.title().unwrap_or_default();
        let plain = written(page);
        let source = match (&page.source, plain.and_then(|id| page.thing(id)).and_then(|t| t.body())) {
            (Some(s), _) => (**s).clone(),
            (None, Some(b)) => Source { body: b.clone(), chosen: false, how: "".into() },
            _ => return vec![],
        };
        let talk = iceoff_sketch::sense::read(&title, &source.body, None);
        if talk.points.len() < 2 && talk.kinds().len() < 2 && page.source.is_none() {
            return vec![];
        }
        let now = page.source.as_ref().and_then(|s| Way::of(&s.how));
        let mut ways: Vec<Way> = talk.kinds().into_iter().take(5).collect();
        if let Some(w) = now.filter(|w| !ways.contains(w)) {
            ways.insert(0, w);
        }
        let mut made: Vec<Look> = ways
            .into_iter()
            .map(|way| {
                let mut p = Page { source: Some(Arc::new(source.clone())), ..(**page).clone() };
                p.things.retain(|t| Some(t.id) != plain);
                redrawn(&self.deck, &mut p, &ground, Some(way), None, window);
                Look { is_now: now == Some(way), page: Arc::new(p), way: Manner::Way(way) }
            })
            .collect();
        // As it was written.
        let mut p = (**page).clone();
        if page.source.is_some() {
            p.source = None;
            p.things.retain(|t| !iceoff_sketch::is_drawn(t));
            if let Some(mut t) = place_for_words(&self.deck, page).cloned() {
                if let What::Shape(s) = &mut t.what
                    && let Some(b) = &mut s.body
                {
                    b.paras.clone_from(&source.body.paras);
                }
                t.id = p.free_id();
                p.things.push(Arc::new(t));
            }
        }
        made.push(Look { is_now: page.source.is_none(), page: Arc::new(p), way: Manner::Words });
        made
    }

    /// Draws the page in the way somebody has chosen.
    pub fn choose_look(&mut self, way: Manner, cx: &mut Context<Self>) {
        self.quit_words(cx);
        let Some(page) = self.now().cloned() else { return };
        self.note(Kind::One);
        self.picked.clear();
        let way = match way {
            Manner::Way(w) => w,
            Manner::Cover(w) => {
                let n = self.page;
                if let Some(p) = as_first(&self.deck, &page) {
                    self.deck.pages[n] = Arc::new(p);
                }
                Arc::make_mut(&mut self.deck.pages[n]).source = Some(Arc::new(Source { body: Body::default(), chosen: true, how: w.code().into() }));
                self.stale = Some(Stale::Same);
                return self.changed(cx);
            }
            Manner::Words => {
                if page.source.is_some() {
                    self.write_out(cx);
                }
                return;
            }
        };
        self.left_alone.remove(&page.id);
        match &page.source {
            Some(s) => {
                let n = self.page;
                Arc::make_mut(&mut self.deck.pages[n]).source = Some(Arc::new(Source { body: s.body.clone(), chosen: true, how: way.code().into() }));
                self.stale = Some(Stale::Same);
            }
            None => self.draw_from(written(&page), true, Some(way)),
        }
        self.changed(cx);
    }

    /// The points of which something is chosen, taken out of the source.
    pub fn remove_points(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(page) = self.now().cloned() else { return false };
        let Some(source) = &page.source else { return false };
        let mut paras: Vec<usize> = self.picked.iter().filter_map(|id| point_of(page.thing(*id)?)).collect();
        paras.sort_unstable();
        paras.dedup();
        if paras.is_empty() {
            return false;
        }
        let level = |i: usize| source.body.paras.get(i).map_or(0, |p| p.level);
        let mut goes = vec![false; source.body.paras.len()];
        for p in paras.into_iter().filter(|p| *p < source.body.paras.len()) {
            goes[p] = true;
            // What stands under it goes with it.
            (p + 1..goes.len()).take_while(|i| level(*i) > level(p)).collect::<Vec<_>>().into_iter().for_each(|i| goes[i] = true);
        }
        let left: Vec<_> = source.body.paras.iter().zip(&goes).filter(|(_, g)| !**g).map(|(p, _)| p.clone()).collect();
        self.note(Kind::One);
        self.picked.clear();
        let n = self.page;
        if left.iter().all(|p| p.text.trim().is_empty()) {
            Arc::make_mut(&mut self.deck.pages[n]).source =
                Some(Arc::new(Source { body: Body { paras: vec![Arc::default()], ..source.body.clone() }, ..(**source).clone() }));
            self.write_out(cx);
            return true;
        }
        Arc::make_mut(&mut self.deck.pages[n]).source =
            Some(Arc::new(Source { body: Body { paras: left, ..source.body.clone() }, ..(**source).clone() }));
        self.stale = Some(Stale::Best);
        self.changed(cx);
        true
    }

    /// All that is drawn for the same point: a card, its icon and its words.
    pub fn siblings(&self, id: u32) -> Vec<u32> {
        let Some(page) = self.now() else { return vec![id] };
        match page.thing(id).filter(|_| page.source.is_some()).and_then(|t| point_of(t)) {
            Some(p) => page.things.iter().filter(|t| point_of(t) == Some(p)).map(|t| t.id).collect(),
            None => vec![id],
        }
    }

    /// Whether what is chosen is one card, and nothing else.
    pub fn picked_card(&self) -> Option<[f32; 4]> {
        let page = self.now().filter(|p| p.source.is_some() && self.picked.len() > 1)?;
        let first = point_of(page.thing(self.picked[0])?)?;
        let mut all = self.picked.iter().filter_map(|id| page.thing(*id));
        if !self.picked.iter().all(|id| page.thing(*id).and_then(|t| point_of(t)) == Some(first)) {
            return None;
        }
        let start = all.next()?.at.around();
        Some(all.map(|t| t.at.around()).fold(start, |a, b| {
            let (l, t) = (a[0].min(b[0]), a[1].min(b[1]));
            [l, t, (a[0] + a[2]).max(b[0] + b[2]) - l, (a[1] + a[3]).max(b[1] + b[3]) - t]
        }))
    }

    /// The point of the card that is chosen.
    pub fn card_para(&self) -> Option<usize> {
        self.picked_card()?;
        point_of(self.now()?.thing(self.picked[0])?)
    }

    /// A card that is held over another one takes its place, and the others make way. Says which paragraph it is from then on.
    pub fn card_to(&mut self, para: usize, at: (f32, f32), window: &Window) -> Option<usize> {
        let page = self.now()?;
        let source = page.source.clone()?;
        let over = |t: &Thing| {
            let [x, y, w, h] = t.at.around();
            at.0 >= x && at.0 <= x + w && at.1 >= y && at.1 <= y + h
        };
        let to = page.things.iter().filter(|t| over(t)).find_map(|t| point_of(t).filter(|p| *p != para))?;
        let paras = &source.body.paras;
        let level = paras.get(para)?.level;
        // Only among its own kind: what stands over all of them stays there.
        paras.get(to).filter(|p| p.level == level)?;
        let long = |from: usize| 1 + paras[from + 1..].iter().take_while(|p| p.level > level).count();
        let (own, other) = (long(para), long(to));
        let mut left = paras.clone();
        let block: Vec<_> = left.drain(para..para + own).collect();
        let new = if to > para { to + other - own } else { to };
        left.splice(new..new, block);
        let n = self.page;
        Arc::make_mut(&mut self.deck.pages[n]).source =
            Some(Arc::new(Source { body: Body { paras: left, ..source.body.clone() }, ..(*source).clone() }));
        self.stale = Some(Stale::Same);
        self.then_pick = Some(new);
        self.freshen(window);
        Some(new)
    }

    /// What a drawing writes by itself, like the 1 of a first step, stands for the words of its point.
    pub fn meant(&self, target: Target) -> Target {
        let Some(page) = self.now().filter(|p| p.source.is_some()) else { return target };
        let Some(t) = page.thing(target.path[0]).filter(|t| t.part.is_none() && iceoff_sketch::is_drawn(t)) else { return target };
        let own = page.things.iter().filter(|o| o.part.is_some() && point_of(o) == point_of(t));
        own.min_by_key(|o| o.part.as_ref().map(|p| (p.twice, p.range.start))).map_or(target, |o| Target { cell: None, path: vec![o.id] })
    }

    /// Something of the drawing is moved or changed by hand: from now on it is what it is.
    pub fn take_over(&mut self, all: &[u32]) {
        let n = self.page;
        let Some(page) = self.deck.pages.get_mut(n) else { return };
        if page.source.is_some() && page.things.iter().any(|t| all.contains(&t.id) && iceoff_sketch::is_drawn(t)) {
            iceoff_sketch::set_free(Arc::make_mut(page));
            self.stale = None;
        }
    }

    /// What some keys do in the source. True if that was all.
    pub fn act_in_source(&mut self, what: &Do, cx: &mut Context<Self>) -> bool {
        if !self.writes_source() {
            return false;
        }
        let Some((range, body)) = self.typing.as_ref().map(Typing::range).zip(self.body().cloned()) else { return false };
        let is_caret = range.start == range.end;
        let head = range.start;
        let text = &body.paras[head.para].text;
        // Pieces of the paragraph in the order in which they are read.
        let mut own: Vec<std::ops::Range<usize>> = self.now().map_or_else(Vec::new, |p| {
            p.things.iter().filter_map(|t| t.part.as_ref()).filter(|p| p.para == head.para && !p.twice).map(|p| p.range.clone()).collect()
        });
        own.sort_by_key(|r| r.start);
        let nth = own.iter().rposition(|r| r.start <= head.at).unwrap_or(0);
        let go = |s: &mut Self, to: Spot, cx: &mut Context<Self>| {
            s.typing = Some(Typing::at(source(), to));
            // Another point may be seen now that is still empty.
            s.stale = s.stale.or(Some(Stale::Same));
            cx.notify();
        };
        match what {
            Do::Enter if is_caret && nth + 1 < own.len() && head.at < own[nth + 1].start => {
                // In what a point is about: the next point comes after all that is said of it.
                let end = Spot::new(head.para, text.len());
                self.type_in_source(end..end, "\n", cx);
                true
            }
            Do::Tab if is_caret => {
                if let Some(r) = own.get(nth + 1) {
                    go(self, Spot::new(head.para, r.end), cx);
                } else if own.len() == 1 && !text.trim().is_empty() && head.at <= own[0].end {
                    // Something is to be said of it.
                    let end = Spot::new(head.para, text.trim_end().len());
                    let glue = if text.chars().any(iceoff_sketch::sense::is_wide) { "：" } else { ": " };
                    self.type_in_source(end..Spot::new(head.para, text.len()), glue, cx);
                } else if head.para + 1 < body.paras.len() {
                    let p = head.para + 1;
                    let to = self.now().and_then(|page| {
                        page.things
                            .iter()
                            .filter_map(|t| t.part.as_ref())
                            .filter(|q| q.para == p && !q.twice)
                            .map(|q| q.range.clone())
                            .min_by_key(|r| r.start)
                    });
                    go(self, Spot::new(p, to.map_or(body.paras[p].text.len(), |r| r.end)), cx);
                }
                true
            }
            Do::TabBack => {
                if nth > 0 {
                    go(self, Spot::new(head.para, own[nth - 1].end), cx);
                } else if head.para > 0 {
                    go(self, Spot::new(head.para - 1, body.paras[head.para - 1].text.len()), cx);
                }
                true
            }
            _ => false,
        }
    }

    fn type_in_source(&mut self, range: std::ops::Range<Spot>, text: &str, cx: &mut Context<Self>) {
        self.put_letters(&range, text, Kind::One, cx);
    }
}

/// The place on a page that has points in it and can be drawn from.
pub fn written(page: &Page) -> Option<u32> {
    let mut all = page.things.iter().filter(|t| {
        t.holder.is_some_and(|h| matches!(h.role, Role::Words | Role::Any)) && t.body().is_some_and(|b| !b.is_empty()) && t.at.turn == 0.
    });
    let one = all.next()?;
    // Two of them already say what stands beside what.
    all.next().is_none().then_some(one.id)
}

/// Which point something was drawn for.
pub fn point_of(t: &Thing) -> Option<usize> {
    if !iceoff_sketch::is_drawn(t) {
        return None;
    }
    let piece = t.name.split(':').nth(2)?;
    let digits: String = piece.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Pages from plain words, for looking at how they are drawn: a title, then its points, and an empty line before the next one. A line that begins
/// with `!` says in which way.
#[cfg(debug_assertions)]
pub fn from_words(text: &str, window: &Window) -> anyhow::Result<(super::Keep, Deck)> {
    let (keep, mut deck) = super::fresh()?;
    // For looking at them one after the other: how it is dressed, and how it begins.
    let nth = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<usize>().ok());
    if let Some(look) = nth("ICEOFF_LOOK").and_then(|n| iceoff_power::LOOKS.get(n))
        && let Some(all) = iceoff_power::dressed(&deck, look)
    {
        deck.layouts = all;
    }
    let like = deck.pages[0].clone();
    deck.pages.clear();
    for (i, page) in text.split("\n\n").filter(|p| !p.trim().is_empty()).enumerate() {
        let mut lines = page.lines().filter(|l| !l.trim().is_empty());
        let title = lines.next().unwrap_or("");
        let (ways, points): (Vec<&str>, Vec<&str>) = lines.partition(|l| l.starts_with('!'));
        let fill = |t: &mut Thing, text: &str| {
            if let Some(b) = t.body_mut() {
                b.paras = vec![iceoff_slides::Para::plain(text).into()];
            }
        };
        if i == 0 {
            let mut p = (*like).clone();
            for (t, text) in p.things.iter_mut().zip([title, points.first().copied().unwrap_or("")]) {
                fill(Arc::make_mut(t), text);
            }
            deck.pages.push(Arc::new(p));
            continue;
        }
        let layout = deck.layouts.iter().position(|l| &*l.kind == "obj").unwrap_or(0);
        let mut p = Page { id: deck.free_id(), layout, ..Page::default() };
        for t in deck.layouts[layout].places.iter().filter(|t| t.holder.is_some_and(|h| h.role.is_title())) {
            let mut t = Thing { follows: true, id: 2, origin: None, ..t.clone() };
            fill(&mut t, title);
            p.things.push(Arc::new(t));
        }
        let base = place_for_words(&deck, &p).and_then(|t| t.body().cloned()).unwrap_or_default();
        let paras = points
            .iter()
            .map(|l| iceoff_slides::Para { level: u8::from(l.starts_with('\t')), ..iceoff_slides::Para::plain(l.trim()) }.into())
            .collect();
        if points.is_empty()
            && let Some(mut p) = as_first(&deck, &p)
        {
            let ground = super::leaf::brush(&super::paint::Easel::default(), &deck, &Arc::new(p.clone()), i, 2.).ground;
            covered(&deck, &mut p, &ground, Cover::Field, false, window);
            deck.pages.push(Arc::new(p));
            continue;
        }
        let how = ways.first().map_or("", |w| w[1..].trim());
        p.source = Some(Arc::new(Source { body: Body { paras, ..base }, chosen: !how.is_empty(), how: how.into() }));
        let ground = super::leaf::brush(&super::paint::Easel::default(), &deck, &Arc::new(p.clone()), i, 2.).ground;
        redrawn(&deck, &mut p, &ground, Way::of(how), None, window);
        deck.pages.push(Arc::new(p));
    }
    if let Some(way) = nth("ICEOFF_COVER").and_then(|n| iceoff_sketch::COVERS.get(n)) {
        let mut p = (*deck.pages[0]).clone();
        let ground = super::leaf::brush(&super::paint::Easel::default(), &deck, &deck.pages[0], 0, 2.).ground;
        covered(&deck, &mut p, &ground, *way, true, window);
        deck.pages[0] = Arc::new(p);
    }
    Ok((keep, deck))
}
