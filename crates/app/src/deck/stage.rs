//! A presentation while somebody works on it: which page is seen, what is chosen on it, and everything that can be done to it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Action, AppContext as _, Bounds, ClipboardEntry, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Pixels, Point, SharedString,
    Window,
};
use iceoff_slides::{
    Affine, Align, Anchor, Body, Cell, Colour, Deck, Dot, Fill, Fit, Flags, Form, Gap, Line, Look, Page, Para, Picture, Place, Role, Room, Row,
    Shape, Slot, Spot, Table, Thing, Tile, What,
};

use super::drawn::{Looks, Stale};
use super::leaf;
use super::paint::{Brush, Easel};
use super::scene::{self, Guide, Hit, Target};
use super::typing::Typing;
use crate::look::Light;
use crate::words;
use crate::writer::{Do, Go, Way};

/// What can be done to pages and to what is on them.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = stage, no_json)]
pub enum Act {
    NewPage,
    Again,
    HidePage,
    PutWords,
    PutShape(&'static str),
    PutTable,
    Fill(Option<Colour>),
    Ink(Colour),
    /// The line around a shape, or none.
    Edge(Option<Colour>),
    Thick(f32),
    Align(Align),
    Anchor(Anchor),
    Size(f32),
    /// Larger or smaller by one step.
    Grow(i8),
    Points(Points),
    /// To the front, or to the back.
    Front(bool),
    Group,
    Ungroup,
    AddRow,
    AddColumn,
    RemoveRow,
    RemoveColumn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Points {
    None,
    Signs,
    Numbers,
}

/// What the page tells the window around it.
pub enum Told {
    Changed,
    Say(SharedString),
    /// The other button was pressed.
    Menu(Point<Pixels>),
}

/// By which side or corner something is held: -1, 0 or 1 for each direction.
pub type Grip = (i8, i8);

pub enum Hold {
    /// Pressed, and nobody knows yet whether it will be moved.
    Press {
        hit: Hit,
        from: Point<Pixels>,
        was: bool,
        keeps: bool,
    },
    Move {
        from: (f32, f32),
        was: Vec<(u32, Place)>,
        copies: bool,
    },
    /// A card of a drawing: the others make way for it. `moved` says whether they have.
    Card {
        para: usize,
        moved: bool,
    },
    Size {
        grip: Grip,
        was: Place,
        from: (f32, f32),
    },
    Turn {
        was: Place,
    },
    Letters,
    /// Several are chosen by drawing a box around them.
    Box {
        from: (f32, f32),
        to: (f32, f32),
        more: Vec<u32>,
    },
    /// A page in the strip, and before which one it would go.
    Page {
        id: u32,
        from: Point<Pixels>,
        to: Option<usize>,
    },
}

/// As it was before something was done.
struct Step {
    deck: Deck,
    page: usize,
    picked: Vec<u32>,
    typing: Option<Typing>,
}

/// Several of a kind one after the other are taken back at once.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    One,
    /// Letters of one paragraph.
    Letters(Target, usize),
    Nudge(Vec<u32>),
    /// What is said to a page.
    Notes(u32),
    /// All that comes of one wish to the AI.
    Asked(u64),
    Dress(Vec<u32>, &'static str),
}

/// What was copied last, and the words that say so to other programs.
struct Clip {
    text: String,
    pages: Vec<Arc<Page>>,
    things: Vec<Arc<Thing>>,
    /// Of which presentation, and of which page.
    from: (gpui::EntityId, u32),
}

impl gpui::Global for Clip {}

pub struct Stage {
    pub deck: Deck,
    /// Goes up with everything that is changed.
    pub version: u64,
    pub page: usize,
    pub picked: Vec<u32>,
    pub typing: Option<Typing>,
    /// The strip of pages has the keys, and not what is on the page.
    pub on_strip: bool,
    pub hold: Option<Hold>,
    pub guides: Vec<Guide>,
    pub hover: Option<Hit>,
    pub light: Light,
    pub focus: FocusHandle,
    pub easel: Easel,
    /// Where the page may be seen, and where the strip is.
    pub view: Bounds<Pixels>,
    pub strip: Bounds<Pixels>,
    pub strip_at: f32,
    pub mouse: Point<Pixels>,
    /// 1 where all of the page is seen.
    pub zoom: f32,
    /// How far the middle of the page is from the middle of the room for it.
    pub off: (f32, f32),
    undo: Vec<Step>,
    redo: Vec<Step>,
    last: Option<(Kind, Instant)>,
    /// The page is to be drawn from its words again.
    pub stale: Option<Stale>,
    /// The point that is chosen as soon as the page has been drawn again.
    pub then_pick: Option<usize>,
    /// The page whose points come one by one, and how they do.
    pub stepped: Option<(u32, Vec<iceoff_slides::Cue>)>,
    /// Pages that stay as they were written, because somebody wanted it so.
    pub left_alone: std::collections::HashSet<u32>,
    pub looks: Looks,
    /// The line in which the AI is asked, while there is one, and how many there have been.
    pub asking: Option<super::wish::Ask>,
    pub asks: u64,
    /// What it was made from.
    pub made_of: Option<super::wish::Matters>,
    /// What the AI has changed and nobody has looked at.
    pub fresh: Option<super::wish::Fresh>,
    /// What there is to look at on each page, as long as it stays the same.
    pub known: std::cell::RefCell<std::collections::HashMap<u32, (Arc<Page>, super::wish::Worry)>>,
    /// The page is shown as it was before.
    pub peeks: bool,
    pub dresses: super::drawn::Dresses,
    /// How far the wheel was turned towards another page, and when.
    turned: (f32, Instant),
}

impl EventEmitter<Told> for Stage {}

impl Focusable for Stage {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

fn each_number(t: &mut Thing, next: &mut u32) {
    t.id = *next;
    *next += 1;
    if let What::Group(all, _) = &mut t.what {
        all.iter_mut().for_each(|t| each_number(t, next));
    }
}

/// The same with other numbers, for being there for the second time.
fn again(t: &Thing, next: &mut u32) -> Thing {
    let mut t = t.clone();
    each_number(&mut t, next);
    t
}

/// What things have to say when only words are wanted.
fn said(things: &[Arc<Thing>]) -> String {
    let mut all: Vec<String> = vec![];
    for t in things {
        t.each(&mut |t| match &t.what {
            What::Shape(s) => all.extend(s.body.as_ref().map(Body::text).filter(|t| !t.trim().is_empty())),
            What::Table(t) => {
                all.extend(t.rows.iter().map(|r| r.cells.iter().map(|c| c.body.text().replace('\n', " ")).collect::<Vec<_>>().join("\t")))
            }
            _ => {}
        });
    }
    all.join("\n")
}

pub fn is_wide(at: Place, (w, h): (f32, f32)) -> bool {
    at.w * at.h > w * h * 0.9
}

impl Stage {
    pub fn new(deck: Deck, light: Light, cx: &mut Context<Self>) -> Self {
        Self {
            deck,
            asking: None,
            asks: 0,
            made_of: None,
            easel: Easel::default(),
            focus: cx.focus_handle(),
            fresh: None,
            guides: vec![],
            hold: None,
            hover: None,
            known: std::cell::RefCell::default(),
            last: None,
            left_alone: std::collections::HashSet::new(),
            looks: Looks::default(),
            dresses: super::drawn::Dresses::default(),
            light,
            mouse: Point::default(),
            off: (0., 0.),
            on_strip: false,
            page: 0,
            peeks: false,
            picked: vec![],
            redo: vec![],
            stale: None,
            stepped: None,
            then_pick: None,
            strip: Bounds::default(),
            strip_at: 0.,
            turned: (0., Instant::now()),
            typing: None,
            undo: vec![],
            version: 0,
            view: Bounds::default(),
            zoom: 1.,
        }
    }

    pub fn now(&self) -> Option<&Arc<Page>> {
        self.deck.pages.get(self.page)
    }

    /// From the page's own points to those of the window.
    pub fn to(&self) -> Affine {
        let (pw, ph) = self.deck.size;
        let (w, h) = (f32::from(self.view.size.width), f32::from(self.view.size.height));
        let h = h - self.shelf_high();
        let k = ((w - 64.) / pw).min((h - 64.) / ph).max(0.05) * self.zoom;
        let (x, y) = (f32::from(self.view.origin.x) + (w - pw * k) / 2. + self.off.0, f32::from(self.view.origin.y) + (h - ph * k) / 2. + self.off.1);
        Affine::scaled(k, k).then(Affine::moved(x.round(), y.round()))
    }

    pub fn brush(&self, window: &Window) -> Option<Brush<'_>> {
        let page = self.now()?;
        let mut b = leaf::brush(&self.easel, &self.deck, page, self.page, window.scale_factor());
        (b.works, b.light) = (true, self.light);
        Some(b)
    }

    // Changing

    /// Notes how it is, so that what comes next can be taken back.
    pub fn note(&mut self, kind: Kind) {
        let now = Instant::now();
        let goes_on = kind != Kind::One
            && self.last.as_ref().is_some_and(|(k, at)| *k == kind && (matches!(kind, Kind::Asked(_)) || now - *at < Duration::from_millis(1500)));
        self.last = Some((kind, now));
        self.redo.clear();
        if goes_on {
            return;
        }
        let step = Step { deck: self.deck.clone(), page: self.page, picked: self.picked.clone(), typing: self.typing.clone() };
        self.undo.push(step);
        if self.undo.len() > 400 {
            self.undo.remove(0);
        }
    }

    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.keep_step();
        self.version += 1;
        // While an input method is still making up its mind there is nothing to keep.
        if self.typing.as_ref().is_none_or(|t| t.making.is_none()) {
            cx.emit(Told::Changed);
        }
        cx.notify();
    }

    pub fn change(&mut self, kind: Kind, cx: &mut Context<Self>, f: impl FnOnce(&mut Page)) {
        let n = self.page;
        if n >= self.deck.pages.len() {
            return;
        }
        self.note(kind);
        let before: Vec<Arc<Thing>> = if self.deck.pages[n].source.is_some() { self.deck.pages[n].things.clone() } else { vec![] };
        f(Arc::make_mut(&mut self.deck.pages[n]));
        // What was drawn and is changed by hand is not drawn again.
        let touched = |t: &&Arc<Thing>| iceoff_sketch::is_drawn(t) && self.deck.pages[n].thing(t.id).is_none_or(|now| !Arc::ptr_eq(now, t));
        if before.iter().any(|t| touched(&t)) {
            iceoff_sketch::set_free(Arc::make_mut(&mut self.deck.pages[n]));
            self.stale = None;
        }
        self.changed(cx);
    }

    /// Changes everything that is chosen.
    fn each_picked(&mut self, kind: Kind, cx: &mut Context<Self>, f: impl Fn(&mut Thing)) {
        let picked = self.picked.clone();
        self.change(kind, cx, |p| {
            p.things.iter_mut().filter(|t| picked.contains(&t.id)).for_each(|t| f(Arc::make_mut(t)));
        });
    }

    fn put_back(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(step) = (if back { self.undo.pop() } else { self.redo.pop() }) else { return };
        let now = Step {
            deck: std::mem::replace(&mut self.deck, step.deck),
            page: std::mem::replace(&mut self.page, step.page),
            picked: std::mem::replace(&mut self.picked, step.picked),
            typing: std::mem::replace(&mut self.typing, step.typing),
        };
        // Whoever takes a drawing back wants what was written.
        if let Some(p) = now.deck.pages.get(now.page).cloned() {
            match (self.deck.pages.iter().find(|q| q.id == p.id), &p.source) {
                (Some(q), Some(_)) if q.source.is_none() => _ = self.left_alone.insert(p.id),
                (Some(q), None) if q.source.is_some() => _ = self.left_alone.remove(&p.id),
                _ => {}
            }
        }
        self.stale = self.now().is_some_and(|p| p.source.is_some()).then_some(Stale::Same);
        if back {
            self.redo.push(now)
        } else {
            self.undo.push(now)
        }
        self.last = None;
        if let Some(t) = &mut self.typing {
            t.making = None;
        }
        self.changed(cx);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    // Choosing

    pub fn open(&mut self, page: usize, cx: &mut Context<Self>) {
        self.settle(cx);
        self.quit_words(cx);
        self.picked.clear();
        self.hover = None;
        self.peeks = false;
        self.page = page.min(self.deck.pages.len().saturating_sub(1));
        self.off = (0., 0.);
        self.show_in_strip();
        cx.notify();
    }

    pub fn pick(&mut self, id: u32, more: bool, cx: &mut Context<Self>) {
        self.quit_words(cx);
        self.on_strip = false;
        if !more {
            self.picked = self.siblings(id);
        } else if let Some(i) = self.picked.iter().position(|p| *p == id) {
            self.picked.remove(i);
        } else {
            self.picked.push(id);
        }
        cx.notify();
    }

    /// The only one that is chosen, or in which somebody writes.
    pub fn one(&self) -> Option<&Arc<Thing>> {
        let id = match &self.typing {
            Some(t) => *t.target.path.first()?,
            None => *self.picked.first().filter(|_| self.picked.len() == 1)?,
        };
        self.now()?.thing(id)
    }

    fn all_picked(&self) -> Vec<Arc<Thing>> {
        let Some(p) = self.now() else { return vec![] };
        p.things.iter().filter(|t| self.picked.contains(&t.id)).cloned().collect()
    }

    // Pages

    /// A page like the one before it, with nothing written on it.
    /// An empty page of one kind, if the presentation knows it.
    pub fn page_of_kind(&self, kind: &str) -> Option<Page> {
        let layout = self.deck.layouts.iter().position(|l| &*l.kind == kind)?;
        Some(self.page_with(None, layout))
    }

    pub fn page_like(&self, before: usize) -> Page {
        let was = self.deck.pages.get(before);
        let is_first = |l: &iceoff_slides::Layout| matches!(&*l.kind, "title" | "secHead" | "blank");
        let own = was.map_or(0, |p| p.layout);
        let words = || self.deck.layouts.iter().position(|l| &*l.kind == "obj").or_else(|| self.deck.layouts.iter().position(|l| !is_first(l)));
        let layout = match self.deck.layouts.get(own) {
            Some(l) if was.is_some() && is_first(l) => words().unwrap_or(own),
            _ => own,
        };
        self.page_with(was, layout)
    }

    fn page_with(&self, was: Option<&Arc<Page>>, layout: usize) -> Page {
        let mut page = Page { id: self.deck.free_id(), layout, ..Page::default() };
        let Some(l) = self.deck.layouts.get(layout) else { return page };
        let mut next = 2;
        for place in &l.places {
            let Some(h) = place.holder else { continue };
            // A foot only where the others have one too.
            let foot = was.and_then(|p| p.things.iter().find(|t| t.holder.is_some_and(|o| o.role == h.role)));
            let mut t = match foot {
                Some(t) if h.role.is_foot() => Thing { at: place.at, ..(**t).clone() },
                _ if h.role.is_foot() => continue,
                _ => {
                    let mut t = Thing { origin: None, ..place.clone() };
                    if let What::Shape(s) = &mut t.what {
                        s.plain = true;
                        if let Some(b) = &mut s.body {
                            *b = Body::new(vec![], b.room.clone(), b.base.clone());
                        }
                    }
                    t
                }
            };
            t.follows = true;
            each_number(&mut t, &mut next);
            page.things.push(Arc::new(t));
        }
        page
    }

    pub fn new_page(&mut self, cx: &mut Context<Self>) {
        self.settle(cx);
        let come = self.now().map_or_else(Default::default, |p| p.come);
        let new = Arc::new(Page { come, ..self.page_like(self.page) });
        self.note(Kind::One);
        let at = (self.page + 1).min(self.deck.pages.len());
        self.deck.pages.insert(at, new);
        self.open(at, cx);
        self.changed(cx);
    }

    fn put_pages(&mut self, all: &[Arc<Page>], cx: &mut Context<Self>) {
        self.note(Kind::One);
        let at = (self.page + 1).min(self.deck.pages.len());
        for (i, p) in all.iter().enumerate() {
            let id = self.deck.free_id();
            self.deck.pages.insert(at + i, Arc::new(Page { id, ..(**p).clone() }));
        }
        self.open(at + all.len() - 1, cx);
        self.changed(cx);
    }

    fn remove_page(&mut self, cx: &mut Context<Self>) {
        if self.deck.pages.len() < 2 {
            // The last one is emptied, since there is always one.
            let mut new = self.page_like(0);
            if let Some(p) = self.now() {
                new.id = p.id;
            }
            return self.change(Kind::One, cx, |p| {
                p.things = new.things;
            });
        }
        self.note(Kind::One);
        self.deck.pages.remove(self.page);
        self.open(self.page, cx);
        self.changed(cx);
    }

    pub fn move_page(&mut self, id: u32, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.deck.pages.iter().position(|p| p.id == id) else { return };
        let to = if to > from { to - 1 } else { to }.min(self.deck.pages.len() - 1);
        if to != from {
            self.note(Kind::One);
            let p = self.deck.pages.remove(from);
            self.deck.pages.insert(to, p);
            self.open(to, cx);
            self.changed(cx);
        }
    }

    // Putting things on the page

    fn put(&mut self, mut t: Thing, cx: &mut Context<Self>) {
        let Some(p) = self.now() else { return };
        let mut next = p.free_id();
        each_number(&mut t, &mut next);
        let id = t.id;
        self.change(Kind::One, cx, |p| p.things.push(Arc::new(t)));
        self.pick(id, false, cx);
    }

    /// Where something new of a size goes: where there is room for it, as near the middle as can be, and in line with what is there already.
    /// With `least` it may also become smaller, down to that part of its size.
    fn free_place(&self, w: f32, h: f32, least: f32) -> Place {
        let taken: Vec<[f32; 4]> = self.now().map_or_else(Vec::new, |p| {
            let there = |t: &&Arc<Thing>| !t.hidden && !t.is_waiting() && !is_wide(t.at, self.deck.size);
            p.things.iter().filter(there).map(|t| scene::covered(t)).collect()
        });
        let mut best = None;
        for k in [1., 0.85, 0.7, 0.58, 0.48].into_iter().filter(|k| *k >= least) {
            let (x, y, cost) = scene::free(self.deck.size, (w * k, h * k), &taken);
            if cost < best.map_or(f32::MAX, |b: (f32, Place)| b.0 * 0.8) {
                best = Some((cost, Place::new(x, y, w * k, h * k)));
            }
            if cost <= 0. {
                break;
            }
        }
        best.map_or_else(|| Place::new(0., 0., w, h), |b| b.1)
    }

    fn new_words(&self, room: Room, look: &Look, align: Option<Align>) -> Body {
        let mut p = Para { end: Arc::new(look.clone()), ..Para::default() };
        p.set.align = align;
        Body::new(vec![p], room, self.deck.usual.clone())
    }

    pub fn put_words(&mut self, at: Option<(f32, f32)>, window: &Window, cx: &mut Context<Self>) {
        let (w, h) = (self.deck.size.0 * 0.34, 34.);
        let place = at.map_or_else(|| self.free_place(w, h, 1.), |(x, y)| Place::new(x, y - h / 2., w, h));
        let body = self.new_words(Room { fit: Fit::Grow, ..Room::default() }, &Look { size: Some(20.), ..Look::default() }, None);
        let t = Thing {
            name: words::words_box().into(),
            ..Thing::new(0, place, What::Shape(Shape { body: Some(body), is_text: true, ..Shape::default() }))
        };
        self.put(t, cx);
        if let Some(id) = self.picked.first().copied() {
            self.write_in(Target { cell: None, path: vec![id] }, None, window, cx);
        }
    }

    fn put_shape(&mut self, form: &'static str, cx: &mut Context<Self>) {
        let k = self.deck.size.0 / 960.;
        let is_line = form == "line" || form.contains("Connector");
        let shape = if is_line {
            let mut line = Line::of(2., Slot::Text2.into());
            if form.contains("Connector") {
                line.ends[1] = (iceoff_slides::Tip::Arrow, 1, 1);
            }
            Shape { form: Form::named(form), line, ..Shape::default() }
        } else {
            let room = Room { anchor: Anchor::Middle, ..Room::default() };
            let look = Look { ink: Some(Fill::Solid(Slot::Ground.into())), size: Some(18.), ..Look::default() };
            Shape {
                body: Some(self.new_words(room, &look, Some(Align::Middle))),
                fill: Fill::Solid(Slot::Accent(0).into()),
                form: Form::named(form),
                ..Shape::default()
            }
        };
        let (w, h) = match form {
            _ if is_line => (200., 0.),
            "ellipse" | "diamond" | "triangle" => (130., 130.),
            _ => (190., 110.),
        };
        let place = self.free_place(w * k, h * k, 1.);
        self.put(Thing { name: words::a_shape().into(), ..Thing::new(0, place, What::Shape(shape)) }, cx);
    }

    /// Goes to a new page if something of this size, or down to `least` of it, would lie over what is on this one.
    fn make_room(&mut self, (w, h): (f32, f32), least: f32, cx: &mut Context<Self>) {
        let place = self.free_place(w, h, least);
        let covers = |t: &Arc<Thing>| {
            let o = scene::covered(t);
            place.x < o[0] + o[2] && o[0] < place.x + place.w && place.y < o[1] + o[3] && o[1] < place.y + place.h
        };
        let there = |t: &&Arc<Thing>| !t.hidden && !t.is_waiting() && !is_wide(t.at, self.deck.size);
        if self.now().is_some_and(|p| p.things.iter().filter(there).any(covers)) {
            self.new_page(cx);
        }
    }

    /// Puts a chart on the page that stays one: with its numbers, to be changed in PowerPoint too.
    pub fn put_chart(&mut self, mut graph: iceoff_calc::Graph, cx: &mut Context<Self>) {
        let (w, h) = self.deck.size;
        let waits = |t: &&Arc<Thing>| t.is_waiting() && t.holder.is_some_and(|h| matches!(h.role, Role::Any | Role::Chart | Role::Words));
        if self.now().is_none_or(|p| !p.things.iter().any(|t| waits(&t))) {
            self.make_room((w * 0.72, h * 0.66), 0.7, cx);
        }
        let empty = self.now().and_then(|p| p.things.iter().find(waits)).map(|t| (t.id, t.at));
        let title = self.now().and_then(|p| p.things.iter().find(|t| t.is_waiting() && super::wish::is_title(t))).map(|t| t.id);
        let name = graph.chart.title.clone().filter(|t| !t.trim().is_empty());
        // Its title becomes that of the page, if that has none.
        let titled = title.zip(name);
        if titled.is_some() {
            graph.chart.title = None;
        }
        let place = empty.map_or_else(|| self.free_place(w * 0.72, h * 0.66, 0.7), |e| e.1);
        let figure = iceoff_slides::Figure { book: None, dress: None, face: None, graph, ink: None, over: None, size: 14. * w / 960. };
        self.put(Thing { name: words::charts().into(), ..Thing::new(0, place, What::Chart(Arc::new(figure))) }, cx);
        let n = self.page;
        let page = Arc::make_mut(&mut self.deck.pages[n]);
        if let Some((id, _)) = empty {
            page.things.retain(|t| t.id != id);
        }
        if let Some((id, name)) = titled
            && let Some(b) = page.things.iter_mut().find(|t| t.id == id).and_then(|t| Arc::make_mut(t).body_mut())
        {
            super::wish::say(b, &name);
        }
        self.changed(cx);
    }

    fn put_table(&mut self, says: &[Vec<String>], cx: &mut Context<Self>) {
        const STYLE: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";
        let (columns, rows) = (says.iter().map(Vec::len).max().unwrap_or(3).max(1), says.len().max(1));
        let k = self.deck.size.0 / 960.;
        let wide = (self.deck.size.0 * 0.875).min(columns as f32 * 200. * k);
        let is_empty = says.iter().flatten().all(|t| t.is_empty());
        // Where there is no room for it, it gets a page of its own.
        if !is_empty && self.now().is_some_and(|p| !p.things.is_empty() && !p.things.iter().any(|t| t.is_waiting())) {
            self.make_room((wide * 0.6, (32. * k * rows as f32).min(self.deck.size.1 * 0.8)), 1., cx);
        }
        // A place that waits for something takes the table, and goes.
        let waits = |t: &&Arc<Thing>| t.is_waiting() && t.holder.is_some_and(|h| matches!(h.role, Role::Any | Role::Table | Role::Words));
        let empty = self.now().and_then(|p| p.things.iter().find(waits)).map(|t| (t.id, t.at));
        // All of it is on the page, with smaller words if it has to be.
        let each = (empty.map_or(self.deck.size.1 * 0.8, |e| e.1.h) / rows as f32).min(32. * k);
        // Numbers stand under each other, and their heading over them.
        let is_number = |t: &str| t.chars().any(|c| c.is_ascii_digit()) && iceoff_calc::number_in(t.trim()).is_some();
        let numbers: Vec<bool> = (0..columns)
            .map(|c| {
                let mut all = says.iter().skip(1).filter_map(|r| r.get(c)).filter(|t| !t.trim().is_empty()).peekable();
                all.peek().is_some() && all.all(|t| is_number(t))
            })
            .collect();
        let cell = |r: usize, c: usize| {
            let text = says.get(r).and_then(|r| r.get(c)).map_or("", String::as_str);
            let room = Room { anchor: Anchor::Middle, ..Room::default() };
            let mut words = Para::with(text, Look { size: Some((each / k * 0.5).clamp(8., 16.) * k), ..Look::default() });
            words.set.align = numbers[c].then_some(Align::Right);
            let body = Body::new(vec![words], room, self.deck.usual.clone());
            Arc::new(Cell { body, over: (1, 1), ..Cell::default() })
        };
        let high = each * rows as f32;
        let place = match empty {
            Some((_, at)) => Place::new(at.x, at.y, at.w, high),
            None => Place { h: high, ..self.free_place(wide, high, (columns as f32 * 90. / wide).min(1.)) },
        };
        let wide = place.w;
        let table = Table {
            columns: vec![wide / columns as f32; columns],
            flags: Flags { first_row: true, rows: true, ..Flags::default() },
            look: iceoff_power::table_look(STYLE),
            rows: (0..rows).map(|r| Row { cells: (0..columns).map(|c| cell(r, c)).collect(), high: each, raw: None }).collect(),
            style: Some(STYLE.into()),
        };
        self.put(Thing { name: words::table().into(), ..Thing::new(0, place, What::Table(Arc::new(table))) }, cx);
        if let Some((id, _)) = empty {
            let n = self.page;
            Arc::make_mut(&mut self.deck.pages[n]).things.retain(|t| t.id != id);
        }
    }

    /// Puts a picture into the one that is chosen, into a place that waits for one, or in the middle.
    pub fn put_picture(&mut self, file: &[u8], cx: &mut Context<Self>) {
        let Some((file, (w, h))) = crate::clip::for_office(file) else { return cx.emit(Told::Say(words::not_a_picture().into())) };
        let (w, h) = (w as f32, h as f32);
        let file = Arc::new(file);
        let within = |at: Place| {
            // Large enough to fill the place, and the rest of it is not seen.
            let (own, wanted) = (w / h, at.w / at.h.max(1.));
            let (x, y) = if own > wanted { ((1. - wanted / own) / 2., 0.) } else { (0., (1. - own / wanted) / 2.) };
            [x, y, x, y]
        };
        let tile = |crop| Arc::new(Tile { cover: 1., crop, file: file.clone(), inset: [0.; 4], laid: None });
        let picture = |crop| {
            let form = Form::named("rect");
            What::Picture(Picture { back: Fill::None, form, line: Line::default(), plays: false, shadow: None, tile: tile(crop) })
        };
        let one = self.one().filter(|_| self.typing.is_none()).cloned();
        if let Some(t) = one.filter(|t| matches!(t.what, What::Picture(_))) {
            // The new one takes the place of the old one.
            let id = t.id;
            return self.change(Kind::One, cx, |p| {
                let Some(t) = p.things.iter_mut().find(|t| t.id == id) else { return };
                let t = Arc::make_mut(t);
                let at = t.at;
                if let What::Picture(p) = &mut t.what {
                    p.tile = tile(within(at));
                }
            });
        }
        let waits = |t: &&Arc<Thing>| {
            t.is_waiting()
                && t.holder.is_some_and(|h| matches!(h.role, Role::Picture | Role::Any | Role::Media))
                && (self.picked.is_empty() || self.picked == [t.id])
        };
        let place = self.now().and_then(|p| p.things.iter().find(waits)).cloned();
        if let Some(t) = place {
            let (id, at) = (t.id, t.at);
            // In a place for pictures it fills it, and elsewhere all of it is seen.
            let fills = t.holder.is_some_and(|h| h.role == Role::Picture);
            let k = (at.w / w).min(at.h / h);
            let seen = if fills { at } else { Place { h: h * k, w: w * k, x: at.x + (at.w - w * k) / 2., y: at.y + (at.h - h * k) / 2., ..at } };
            let new = Thing {
                at: seen,
                follows: fills && t.follows,
                name: words::picture().into(),
                origin: None,
                what: picture(if fills { within(at) } else { [0.; 4] }),
                ..(*t).clone()
            };
            self.change(Kind::One, cx, |p| {
                if let Some(t) = p.things.iter_mut().find(|t| t.id == id) {
                    *t = Arc::new(new);
                }
            });
            return self.pick(id, false, cx);
        }
        let (pw, ph) = self.deck.size;
        let k = (pw * 0.6 / w).min(ph * 0.6 / h).min(0.75);
        let at = self.free_place(w * k, h * k, 0.4);
        self.put(Thing { name: words::picture().into(), ..Thing::new(0, at, picture([0.; 4])) }, cx);
    }

    // The mouse

    fn point(&self, p: Point<Pixels>) -> (f32, f32) {
        self.to().back().at(p.x.into(), p.y.into())
    }

    pub fn hit(&self, p: Point<Pixels>, window: &Window) -> Option<Hit> {
        let brush = self.brush(window)?;
        scene::hit(&brush, self.now()?, self.to(), (p.x.into(), p.y.into()), window)
    }

    /// Which corner or side of what is chosen the mouse is on.
    pub fn grip(&self, p: Point<Pixels>) -> Option<Grip> {
        let t = self.one().filter(|_| self.typing.is_none())?;
        super::sheet::grips(t).into_iter().find(|g| {
            let (x, y) = super::sheet::grip_at(t.at, self.to(), *g);
            (f32::from(p.x) - x).abs() < 7. && (f32::from(p.y) - y).abs() < 7.
        })
    }

    pub fn is_on_turn(&self, p: Point<Pixels>) -> bool {
        let Some(t) = self.one().filter(|t| self.typing.is_none() && super::sheet::can_turn(t)) else { return false };
        let (x, y) = super::sheet::turn_at(t.at, self.to());
        (f32::from(p.x) - x).hypot(f32::from(p.y) - y) < 9.
    }

    pub fn press(&mut self, p: Point<Pixels>, clicks: usize, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus.clone(), cx);
        if self.has_looks() {
            let looks = self.looks(window);
            if let Some(i) = self.shelf(looks.len()).iter().position(|b| b.contains(&p)) {
                if !looks[i].is_now {
                    self.choose_look(looks[i].way, cx);
                }
                return;
            }
        }
        self.settle(cx);
        self.on_strip = false;
        self.last = None;
        let at = self.point(p);
        if !more && clicks == 1 {
            if let (Some(grip), Some(t)) = (self.grip(p), self.one()) {
                self.hold = Some(Hold::Size { from: at, grip, was: t.at });
                self.note(Kind::One);
                return;
            }
            if self.is_on_turn(p)
                && let Some(t) = self.one()
            {
                self.hold = Some(Hold::Turn { was: t.at });
                self.note(Kind::One);
                return;
            }
        }
        let Some(hit) = self.hit(p, window) else {
            let kept = if more { self.picked.clone() } else { vec![] };
            self.quit_words(cx);
            self.picked.clone_from(&kept);
            self.hold = Some(Hold::Box { from: at, more: kept, to: at });
            return cx.notify();
        };
        // In the words where somebody writes already.
        if self.is_in(&hit.target) && hit.words {
            self.place_caret(p, clicks, more, window, cx);
            self.hold = Some(Hold::Letters);
            return cx.notify();
        }
        let top = hit.target.path[0];
        if clicks == 2 && !more {
            self.write_in(hit.target, Some(p), window, cx);
            return;
        }
        let was = self.picked.contains(&top);
        if more {
            self.pick(top, true, cx);
        } else if !was {
            self.quit_words(cx);
            self.picked = self.siblings(top);
        }
        self.hold = Some(Hold::Press { from: p, hit, keeps: more, was });
        cx.notify();
    }

    pub fn drag(&mut self, p: Point<Pixels>, shift: bool, copies: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.mouse = p;
        let at = self.point(p);
        let away = |a: Point<Pixels>| f32::from(p.x - a.x).hypot(f32::from(p.y - a.y)) > 4.;
        let slack = 6. / self.to().size().max(1e-3);
        match self.hold.take() {
            Some(Hold::Press { hit, from, keeps, was }) => {
                let from_page = self.point(from);
                let top = self.now().and_then(|p| p.thing(hit.target.path[0]));
                let is_ground = !was && (hit.empty || top.is_some_and(|t| is_wide(t.at, self.deck.size)));
                if !away(from) {
                    self.hold = Some(Hold::Press { from, hit, keeps, was });
                } else if let Some(para) = self.card_para().filter(|_| !copies && !keeps) {
                    self.note(Kind::One);
                    self.hold = Some(Hold::Card { para, moved: false });
                    return self.drag(p, shift, copies, window, cx);
                } else if is_ground {
                    // What fills the page stays where it is until somebody has chosen it, and so does a box that is pressed where it is empty.
                    self.picked.clear();
                    self.hold = Some(Hold::Box { from: from_page, more: vec![], to: at });
                } else {
                    let was: Vec<(u32, Place)> = self.all_picked().iter().map(|t| (t.id, t.at)).collect();
                    self.note(Kind::One);
                    self.hold = Some(Hold::Move { copies: false, from: from_page, was });
                    return self.drag(p, shift, copies, window, cx);
                }
            }
            Some(Hold::Card { para, moved }) => {
                let now = self.card_to(para, at, window);
                self.hold = Some(Hold::Card { para: now.unwrap_or(para), moved: moved || now.is_some() });
                if now.is_some() {
                    self.changed(cx);
                }
            }
            Some(Hold::Move { from, was, copies: already }) => {
                let mut was = was;
                if copies && !already {
                    // The first ones stay, and copies of them go along.
                    was = self.leave_copies(&was);
                }
                let (mut dx, mut dy) = (at.0 - from.0, at.1 - from.1);
                if shift {
                    if dx.abs() > dy.abs() { dy = 0. } else { dx = 0. }
                }
                let boxes = was.iter().map(|(_, p)| Place { x: p.x + dx, y: p.y + dy, ..*p }.around());
                let me = boxes.reduce(|a, b| {
                    let (l, t) = (a[0].min(b[0]), a[1].min(b[1]));
                    [l, t, (a[0] + a[2]).max(b[0] + b[2]) - l, (a[1] + a[3]).max(b[1] + b[3]) - t]
                });
                let Some(me) = me else { return };
                let ((sx, sy), guides) = scene::snap(me, &self.others(), [[true; 3]; 2], slack);
                self.guides = guides;
                let (dx, dy) = (dx + if shift && dx == 0. { 0. } else { sx }, dy + if shift && dy == 0. { 0. } else { sy });
                self.places(&was.iter().map(|(id, p)| (*id, Place { x: p.x + dx, y: p.y + dy, ..*p })).collect::<Vec<_>>(), cx);
                self.hold = Some(Hold::Move { copies: copies || already, from, was });
            }
            Some(Hold::Size { grip, was, from }) => {
                let id = self.picked.first().copied().unwrap_or(0);
                let is_line = self.one().is_some_and(|t| super::sheet::is_straight(t));
                let keeps = shift != self.one().is_some_and(|t| keeps_form(t)) && grip.0 != 0 && grip.1 != 0;
                let new = if is_line {
                    self.lined(was, grip, at, shift, slack)
                } else {
                    self.sized(was, grip, (at.0 - from.0, at.1 - from.1), keeps, slack)
                };
                self.places(&[(id, new)], cx);
                self.hold = Some(Hold::Size { from, grip, was });
            }
            Some(Hold::Turn { was }) => {
                let id = self.picked.first().copied().unwrap_or(0);
                let (mx, my) = was.middle();
                let mut turn = (at.1 - my).atan2(at.0 - mx).to_degrees() + 90.;
                let step = if shift { 15. } else { 45. };
                let near = (turn / step).round() * step;
                if shift || (turn - near).abs() < 3. {
                    turn = near;
                }
                self.places(&[(id, Place { turn: turn.rem_euclid(360.).round() % 360., ..was })], cx);
                self.hold = Some(Hold::Turn { was });
            }
            Some(Hold::Letters) => {
                self.place_caret(p, 1, true, window, cx);
                self.hold = Some(Hold::Letters);
            }
            Some(Hold::Box { from, more, .. }) => {
                let (l, u, r, b) = (from.0.min(at.0), from.1.min(at.1), from.0.max(at.0), from.1.max(at.1));
                let within = |t: &&Arc<Thing>| {
                    let [x, y, w, h] = t.at.around();
                    !t.hidden && x < r && y < b && x + w > l && y + h > u && !is_wide(t.at, self.deck.size)
                };
                let mut picked = more.clone();
                if let Some(p) = self.now() {
                    let found = p.things.iter().filter(within).map(|t| t.id).filter(|i| !more.contains(i));
                    picked.extend(found);
                }
                self.picked = picked;
                self.hold = Some(Hold::Box { from, more, to: at });
            }
            Some(Hold::Page { id, from, to }) => {
                let to = if away(from) || to.is_some() { Some(self.page_before(p)) } else { None };
                self.hold = Some(Hold::Page { from, id, to });
            }
            None => {}
        }
        cx.notify();
    }

    pub fn let_go(&mut self, p: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.guides.clear();
        match self.hold.take() {
            Some(Hold::Press { hit, keeps: false, .. }) if hit.words => self.write_in(hit.target, Some(p), window, cx),
            // Beside the words of a card one means the words.
            Some(Hold::Press { hit, keeps: false, was: false, .. }) if self.siblings(hit.target.path[0]).len() > 1 => {
                if let Some(id) = self.nearest(p) {
                    self.write_in(Target { cell: None, path: vec![id] }, Some(p), window, cx);
                }
            }
            Some(Hold::Press { hit, keeps: false, .. }) => self.picked = self.siblings(hit.target.path[0]),
            Some(Hold::Card { moved: false, .. }) => {
                self.undo.pop();
            }
            Some(Hold::Page { id, to: Some(to), .. }) => self.move_page(id, to, cx),
            // Nothing was moved after all.
            Some(Hold::Size { was, .. } | Hold::Turn { was }) if self.one().is_some_and(|t| t.at == was) => {
                self.undo.pop();
            }
            _ => {}
        }
        cx.notify();
    }

    /// Boxes with which what is moved may line up: the page and all that is not moved.
    fn others(&self) -> Vec<[f32; 4]> {
        let (w, h) = self.deck.size;
        let mut all = vec![[0., 0., w, h]];
        if let Some(p) = self.now() {
            let others = p.things.iter().filter(|t| !self.picked.contains(&t.id) && !t.hidden && !t.holder.is_some_and(|h| h.role.is_foot()));
            all.extend(others.map(|t| t.at.around()));
        }
        all
    }

    /// Leaves copies where things were, and gives back what goes on being moved: they, under new numbers.
    fn leave_copies(&mut self, was: &[(u32, Place)]) -> Vec<(u32, Place)> {
        let n = self.page;
        let page = Arc::make_mut(&mut self.deck.pages[n]);
        let mut next = page.free_id();
        let mut made = vec![];
        for (id, at) in was {
            let Some(i) = page.things.iter().position(|t| t.id == *id) else { continue };
            let new = again(&page.things[i], &mut next);
            Arc::make_mut(&mut page.things[i]).at = *at;
            made.push((new.id, *at));
            page.things.push(Arc::new(new));
        }
        self.picked = made.iter().map(|m| m.0).collect();
        made
    }

    /// Puts things elsewhere, without noting it: that was done when they were taken.
    fn places(&mut self, all: &[(u32, Place)], cx: &mut Context<Self>) {
        let n = self.page;
        if all.iter().any(|(id, at)| self.deck.pages[n].thing(*id).is_some_and(|t| t.at != *at)) {
            self.take_over(&all.iter().map(|a| a.0).collect::<Vec<_>>());
        }
        let page = Arc::make_mut(&mut self.deck.pages[n]);
        for (id, at) in all {
            if let Some(t) = page.things.iter_mut().find(|t| t.id == *id).filter(|t| t.at != *at) {
                set_place(Arc::make_mut(t), *at);
            }
        }
        self.changed(cx);
    }

    /// How large something is when it is pulled at a corner or a side: the other one stays where it is.
    fn sized(&mut self, was: Place, grip: Grip, by: (f32, f32), keeps: bool, slack: f32) -> Place {
        let turned = Affine::turned(was.turn);
        let (gx, gy) = (f32::from(grip.0), f32::from(grip.1));
        let mut by = by;
        self.guides.clear();
        if was.turn == 0. && !keeps {
            // The side that is pulled finds its line.
            let (l, r) = (was.x + if gx < 0. { by.0 } else { 0. }, was.right() + if gx > 0. { by.0 } else { 0. });
            let (t, b) = (was.y + if gy < 0. { by.1 } else { 0. }, was.bottom() + if gy > 0. { by.1 } else { 0. });
            let which = [[gx < 0., false, gx > 0.], [gy < 0., false, gy > 0.]];
            let ((sx, sy), guides) = scene::snap([l, t, r - l, b - t], &self.others(), which, slack);
            (by, self.guides) = ((by.0 + sx, by.1 + sy), guides);
        }
        let (dx, dy) = turned.back().at(by.0, by.1);
        let (mut w, mut h) = ((was.w + dx * gx).max(8.), (was.h + dy * gy).max(if was.h == 0. { 0. } else { 8. }));
        if was.w == 0. {
            w = w.max(0.);
        }
        if keeps && was.w > 0. && was.h > 0. {
            let k = (w / was.w).max(h / was.h);
            (w, h) = (was.w * k, was.h * k);
        }
        // Where the corner that stays was, there it has to be again.
        let (mx, my) = was.middle();
        let stays = turned.at(-gx * was.w / 2., -gy * was.h / 2.);
        let now = turned.at(-gx * w / 2., -gy * h / 2.);
        let (mx, my) = (mx + stays.0 - now.0, my + stays.1 - now.1);
        Place { h, w, x: mx - w / 2., y: my - h / 2., ..was }
    }

    /// The end of a straight line that is pulled, while the other one stays.
    fn lined(&mut self, was: Place, grip: Grip, at: (f32, f32), keeps: bool, slack: f32) -> Place {
        let end = |g: Grip| super::sheet::grip_at(was, Affine::default(), g);
        let stays = end((-grip.0, -grip.1));
        let ((sx, sy), guides) = scene::snap([at.0, at.1, 0., 0.], &self.others(), [[true, false, false]; 2], slack);
        self.guides = guides;
        let mut goes = (at.0 + sx, at.1 + sy);
        let (dx, dy) = (goes.0 - stays.0, goes.1 - stays.1);
        // Almost straight is straight.
        let far = dx.hypot(dy);
        if keeps {
            let way = (dy.atan2(dx).to_degrees() / 45.).round() * 45.;
            goes = (stays.0 + far * way.to_radians().cos(), stays.1 + far * way.to_radians().sin());
        } else if dy.abs() < slack {
            goes.1 = stays.1;
        } else if dx.abs() < slack {
            goes.0 = stays.0;
        }
        // It begins where it began: at the corner its shape begins with.
        let is_first = (grip.0 > 0) == was.over.0 && (grip.1 > 0) == was.over.1;
        let (a, b) = if is_first { (goes, stays) } else { (stays, goes) };
        Place { h: (a.1 - b.1).abs(), over: (b.0 < a.0, b.1 < a.1), turn: 0., w: (a.0 - b.0).abs(), x: a.0.min(b.0), y: a.1.min(b.1) }
    }

    // What the window does

    /// The wheel: from page to page, or over a page that is larger than its room, or larger and smaller.
    pub fn wheel(&mut self, p: Point<Pixels>, (dx, dy): (f32, f32), zooms: bool, cx: &mut Context<Self>) {
        if zooms {
            if dy.abs() > 1. {
                let at = self.point(p);
                self.zoom = (self.zoom * if dy > 0. { 1.08 } else { 1. / 1.08 }).clamp(0.3, 6.);
                // What is under the mouse stays under it.
                let now = self.to().at(at.0, at.1);
                self.off = (self.off.0 + f32::from(p.x) - now.0, self.off.1 + f32::from(p.y) - now.1);
                self.hold_in_view();
            }
            return cx.notify();
        }
        if self.zoom > 1.01 {
            self.off = (self.off.0 + dx, self.off.1 + dy);
            self.hold_in_view();
            return cx.notify();
        }
        let now = Instant::now();
        if self.turned.1.elapsed() > Duration::from_millis(350) {
            self.turned.0 = 0.;
        }
        (self.turned.0, self.turned.1) = (self.turned.0 + dy, now);
        if self.turned.0.abs() > 90. {
            let to = if self.turned.0 < 0. { self.page + 1 } else { self.page.saturating_sub(1) };
            // The rest of the same turn is not for one more page.
            self.turned.0 = 0.;
            if to != self.page && to < self.deck.pages.len() {
                self.open(to, cx);
            }
        }
    }

    fn hold_in_view(&mut self) {
        let k = self.to().size();
        let room = |page: f32, view: Pixels| ((page * k - f32::from(view)) / 2. + 40.).max(0.);
        let (x, y) = (room(self.deck.size.0, self.view.size.width), room(self.deck.size.1, self.view.size.height));
        self.off = (self.off.0.clamp(-x, x), self.off.1.clamp(-y, y));
    }

    /// Pictures that were wanted while the window was painted are made beside it.
    pub fn make_pots(&mut self, cx: &mut Context<Self>) {
        let jobs = std::mem::take(&mut self.easel.pots.borrow_mut().wanted);
        for job in jobs {
            cx.spawn(async move |this, cx| {
                let made = cx.background_spawn(async move { job.done() }).await;
                let _ = this.update(cx, |s, cx| {
                    s.easel.pots.borrow_mut().put(made);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    // The keys

    pub fn go(&mut self, &Go { way, keep }: &Go, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            return self.go_in_words(way, keep, window, cx);
        }
        if !self.picked.is_empty() && !self.on_strip {
            let far = if keep { 10. } else { 1. };
            let (dx, dy) = match way {
                Way::Left => (-far, 0.),
                Way::Right => (far, 0.),
                Way::Up => (0., -far),
                Way::Down => (0., far),
                _ => return,
            };
            return self.each_picked(Kind::Nudge(self.picked.clone()), cx, |t| set_place(t, Place { x: t.at.x + dx, y: t.at.y + dy, ..t.at }));
        }
        let last = self.deck.pages.len().saturating_sub(1);
        let to = match way {
            Way::Up | Way::Left | Way::PageUp => self.page.saturating_sub(1),
            Way::Down | Way::Right | Way::PageDown => (self.page + 1).min(last),
            Way::Start | Way::LineStart => 0,
            Way::End | Way::LineEnd => last,
            _ => return,
        };
        let on_strip = self.on_strip;
        self.open(to, cx);
        self.on_strip = on_strip;
    }

    pub fn act(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        match *what {
            Do::Ask => return self.ask(window, cx),
            Do::Undo => return self.put_back(true, cx),
            Do::Redo => return self.put_back(false, cx),
            Do::Copy => return self.copy(false, cx),
            Do::Cut => return self.copy(true, cx),
            Do::Paste => return self.paste(false, window, cx),
            Do::PasteWords => return self.paste(true, window, cx),
            Do::Zoom(by) => {
                self.zoom = if by == 0 { 1. } else { (self.zoom * 1.15_f32.powi(by.into())).clamp(0.3, 6.) };
                if by == 0 {
                    self.off = (0., 0.);
                }
                return cx.notify();
            }
            _ => {}
        }
        if self.typing.is_some() {
            return self.act_in_words(what, window, cx);
        }
        match *what {
            Do::Erase { .. } if self.on_strip => self.remove_page(cx),
            Do::Erase { .. } if self.remove_points(cx) => {}
            Do::Erase { .. } => self.remove(cx),
            Do::Enter if self.picked.is_empty() => self.new_page(cx),
            Do::Enter => {
                if let Some(id) = self.one().map(|t| t.id) {
                    self.write_in(Target { cell: None, path: vec![id] }, None, window, cx);
                }
            }
            Do::Leave if self.asking.as_ref().is_some_and(|a| !a.is_working()) => self.leave_ask(window, cx),
            Do::Leave => {
                self.picked.clear();
                cx.notify();
            }
            Do::Tab | Do::TabBack => self.pick_next(*what == Do::TabBack, cx),
            Do::SelectAll => {
                self.on_strip = false;
                self.picked = self.now().map(|p| p.things.iter().filter(|t| !t.hidden).map(|t| t.id).collect()).unwrap_or_default();
                cx.notify();
            }
            Do::Turn(t) => self.turn(t, cx),
            _ => {}
        }
    }

    fn pick_next(&mut self, back: bool, cx: &mut Context<Self>) {
        let all: Vec<u32> = self.now().map(|p| p.things.iter().filter(|t| !t.hidden).map(|t| t.id).collect()).unwrap_or_default();
        if all.is_empty() {
            return;
        }
        let n = all.len();
        let next = match self.picked.first().and_then(|p| all.iter().position(|a| a == p)) {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None if back => n - 1,
            None => 0,
        };
        self.pick(all[next], false, cx);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let picked = std::mem::take(&mut self.picked);
        if picked.is_empty() {
            return;
        }
        self.picked.clone_from(&picked);
        self.change(Kind::One, cx, |p| p.things.retain(|t| !picked.contains(&t.id)));
        self.picked.clear();
    }

    /// Bold, italic and the like, for all words in what is chosen.
    fn turn(&mut self, what: iceoff_doc::Trait, cx: &mut Context<Self>) {
        let on = !self.look().is_some_and(|l| super::typing::has(&l, what));
        self.dress("turn", cx, &|l| super::typing::set(l, what, on));
    }

    /// Changes how the words look that are chosen, or all in the things that are.
    pub fn dress(&mut self, name: &'static str, cx: &mut Context<Self>, f: &dyn Fn(&mut Look)) {
        if self.typing.is_some() {
            return self.dress_words(name, cx, f);
        }
        self.each_picked(Kind::Dress(self.picked.clone(), name), cx, |t| {
            each_body(t, &mut |b| {
                let end = b.end();
                b.dress(&(Spot::default()..end), f);
            });
        });
    }

    fn paras(&mut self, name: &'static str, cx: &mut Context<Self>, f: &dyn Fn(&mut Para)) {
        if self.typing.is_some() {
            return self.set_words(name, cx, f);
        }
        self.each_picked(Kind::Dress(self.picked.clone(), name), cx, |t| {
            each_body(t, &mut |b| {
                let n = b.paras.len();
                b.set(0..n, f);
            });
        });
    }

    /// The shapes among what is chosen, or the one somebody writes in.
    fn shapes(&mut self, name: &'static str, cx: &mut Context<Self>, f: &dyn Fn(&mut Thing)) {
        let ids = match &self.typing {
            Some(t) => vec![t.target.path[0]],
            None => self.picked.clone(),
        };
        self.change(Kind::Dress(ids.clone(), name), cx, |p| {
            p.things.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| each_thing(Arc::make_mut(t), f));
        });
    }

    pub fn does(&mut self, what: &Act, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Act::NewPage => self.new_page(cx),
            Act::Again if self.on_strip || self.picked.is_empty() && self.typing.is_none() => {
                if let Some(p) = self.now().cloned() {
                    self.put_pages(&[p], cx);
                    self.on_strip = true;
                }
            }
            Act::Again => {
                self.leave_words(cx);
                let all = self.all_picked();
                self.put_all(&all, (14., 14.), cx);
            }
            Act::HidePage => self.change(Kind::One, cx, |p| p.hidden = !p.hidden),
            Act::PutWords => self.put_words(None, window, cx),
            Act::PutShape(form) => self.put_shape(form, cx),
            Act::PutTable => self.put_table(&vec![vec![String::new(); 3]; 3], cx),
            Act::Fill(c) => {
                let fill = c.clone().map_or(Fill::None, Fill::Solid);
                let cell = self.typing.as_ref().and_then(|t| Some((t.target.path.clone(), t.target.cell?)));
                if let Some((path, (i, k))) = cell {
                    return self.change(Kind::One, cx, |p| {
                        if let Some(What::Table(t)) = thing_mut(p, &path).map(|t| &mut t.what) {
                            let c = &mut Arc::make_mut(t).rows[i].cells[k];
                            Arc::make_mut(c).fill = Some(fill);
                        }
                    });
                }
                self.shapes("fill", cx, &|t| {
                    if let What::Shape(s) = &mut t.what {
                        s.fill = fill.clone();
                        s.plain = false;
                    }
                });
            }
            Act::Edge(c) => self.shapes("edge", cx, &|t| {
                let line = match &mut t.what {
                    What::Shape(s) => {
                        s.plain = false;
                        &mut s.line
                    }
                    What::Picture(p) => &mut p.line,
                    _ => return,
                };
                if !line.is_seen() {
                    line.wide = line.wide.max(1.5);
                }
                line.fill = c.clone().map_or(Fill::None, Fill::Solid);
            }),
            Act::Thick(w) => self.shapes("thick", cx, &|t| match &mut t.what {
                What::Shape(s) => (s.line.wide, s.plain) = (*w, false),
                What::Picture(p) => p.line.wide = *w,
                _ => {}
            }),
            Act::Ink(c) => self.dress("ink", cx, &|l| l.ink = Some(Fill::Solid(c.clone()))),
            Act::Size(s) => self.dress("size", cx, &|l| l.size = Some(*s)),
            Act::Grow(by) => {
                const STEPS: [f32; 20] = [8., 9., 10., 11., 12., 14., 16., 18., 20., 24., 28., 32., 36., 40., 48., 54., 60., 72., 96., 120.];
                let now = self.look().and_then(|l| l.size).unwrap_or(18.);
                let next = if *by > 0 {
                    STEPS.iter().find(|s| **s > now + 0.1).copied().unwrap_or(now + 12.)
                } else {
                    STEPS.iter().rfind(|s| **s < now - 0.1).copied().unwrap_or((now - 1.).max(4.))
                };
                self.dress("size", cx, &|l| l.size = Some(next));
            }
            Act::Align(a) => self.paras("align", cx, &|p| p.set.align = Some(*a)),
            Act::Anchor(a) => self.shapes("anchor", cx, &|t| {
                each_body(t, &mut |b| b.room.anchor = *a);
            }),
            Act::Points(kind) => {
                let kind = *kind;
                self.paras("points", cx, &|p| points(p, kind));
            }
            Act::Front(front) => {
                let ids: Vec<u32> = self.one().map(|t| vec![t.id]).unwrap_or_else(|| self.picked.clone());
                self.change(Kind::One, cx, |p| {
                    let (mut on, rest): (Vec<_>, Vec<_>) = p.things.drain(..).partition(|t| ids.contains(&t.id));
                    if *front {
                        p.things = rest;
                        p.things.append(&mut on);
                    } else {
                        on.extend(rest);
                        p.things = on;
                    }
                });
            }
            Act::Group => self.group(cx),
            Act::Ungroup => self.ungroup(cx),
            Act::AddRow | Act::AddColumn | Act::RemoveRow | Act::RemoveColumn => self.table_act(what, cx),
        }
    }

    fn group(&mut self, cx: &mut Context<Self>) {
        let all = self.all_picked();
        let Some(b) = scene::around(all.iter()).filter(|_| all.len() > 1) else { return };
        let Some(id) = self.now().map(|p| p.free_id()) else { return };
        let picked = self.picked.clone();
        // What stands where its layout says has to say it itself in there.
        let inside: Vec<Thing> = all.iter().map(|t| Thing { follows: false, holder: None, ..(**t).clone() }).collect();
        let new = Thing { name: words::a_group().into(), ..Thing::new(id, Place::new(b[0], b[1], b[2], b[3]), What::Group(inside, b)) };
        self.change(Kind::One, cx, |p| {
            let at = p.things.iter().rposition(|t| picked.contains(&t.id)).map_or(p.things.len(), |i| i + 1);
            p.things.insert(at, Arc::new(new));
            p.things.retain(|t| !picked.contains(&t.id));
        });
        self.pick(id, false, cx);
    }

    fn ungroup(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.one().cloned() else { return };
        let What::Group(all, inner) = &t.what else { return };
        let to = t.at.affine();
        let made: Vec<Arc<Thing>> = all
            .iter()
            .map(|c| {
                let at = t.at.in_group(*inner, c.at);
                let (mx, my) = to.at(at.middle().0, at.middle().1);
                let over = (at.over.0 != t.at.over.0, at.over.1 != t.at.over.1);
                let turn = if t.at.over.0 != t.at.over.1 { t.at.turn - at.turn } else { t.at.turn + at.turn };
                let at = Place { over, turn: turn.rem_euclid(360.), x: mx - at.w / 2., y: my - at.h / 2., ..at };
                let mut c = c.clone();
                set_place(&mut c, at);
                Arc::new(c)
            })
            .collect();
        let ids: Vec<u32> = made.iter().map(|t| t.id).collect();
        self.change(Kind::One, cx, |p| {
            if let Some(i) = p.things.iter().position(|o| o.id == t.id) {
                p.things.splice(i..=i, made);
            }
        });
        (self.picked, self.typing) = (ids, None);
        cx.notify();
    }

    // Copying

    fn put_all(&mut self, all: &[Arc<Thing>], (dx, dy): (f32, f32), cx: &mut Context<Self>) {
        let Some(p) = self.now() else { return };
        let mut next = p.free_id();
        let new: Vec<Arc<Thing>> = all
            .iter()
            .map(|t| {
                let mut t = again(t, &mut next);
                let at = Place { x: t.at.x + dx, y: t.at.y + dy, ..t.at };
                set_place(&mut t, at);
                // Two things in one place of the layout would be one too many.
                t.holder = None;
                Arc::new(t)
            })
            .collect();
        let ids = new.iter().map(|t| t.id).collect();
        self.change(Kind::One, cx, |p| p.things.extend(new));
        (self.picked, self.typing, self.on_strip) = (ids, None, false);
        cx.notify();
    }

    fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            return self.copy_words(cut, cx);
        }
        let from = (cx.entity_id(), self.now().map_or(0, |p| p.id));
        let clip = if self.on_strip || self.picked.is_empty() {
            let Some(p) = self.now().cloned() else { return };
            Clip { from, text: said(&p.things), pages: vec![p], things: vec![] }
        } else {
            let things = self.all_picked();
            Clip { from, pages: vec![], text: said(&things), things }
        };
        let is_picture = match clip.things.as_slice() {
            [t] => {
                if let What::Picture(p) = &t.what {
                    Some(p.tile.file.clone())
                } else {
                    None
                }
            }
            _ => None,
        };
        let item = match is_picture {
            Some(file) => {
                let format = match file.get(..2) {
                    Some([0xff, 0xd8]) => gpui::ImageFormat::Jpeg,
                    Some(b"GI") => gpui::ImageFormat::Gif,
                    Some(b"BM") => gpui::ImageFormat::Bmp,
                    _ => gpui::ImageFormat::Png,
                };
                ClipboardItem::new_image(&gpui::Image::from_bytes(format, file.to_vec()))
            }
            None => ClipboardItem::new_string(clip.text.clone()),
        };
        cx.write_to_clipboard(item);
        let is_page = !clip.pages.is_empty();
        cx.set_global(clip);
        if cut {
            if is_page { self.remove_page(cx) } else { self.remove(cx) }
        }
    }

    fn paste(&mut self, only_words: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        let picture = item.entries().iter().find_map(|e| if let ClipboardEntry::Image(i) = e { Some(i.bytes().to_vec()) } else { None });
        let text = item.text().unwrap_or_default();
        // What was copied here is still what the computer has, if its words are the same.
        let own = cx.try_global::<Clip>().filter(|c| {
            let is_picture = matches!(c.things.as_slice(), [t] if matches!(&t.what, What::Picture(p) if Some(&*p.tile.file) == picture.as_ref()));
            is_picture || picture.is_none() && c.text == text && !(c.things.is_empty() && c.pages.is_empty())
        });
        if let Some(c) = own.filter(|_| self.typing.is_none() && !only_words) {
            let is_home = c.from.0 == cx.entity_id();
            let same_page = is_home && self.now().is_some_and(|p| p.id == c.from.1);
            let (pages, things) = (c.pages.clone(), c.things.clone());
            if !pages.is_empty() && is_home {
                self.put_pages(&pages, cx);
                self.on_strip = true;
                return;
            }
            let from_page: Vec<Arc<Thing>> = if things.is_empty() {
                self.new_page(cx);
                pages.iter().flat_map(|p| p.things.iter().filter(|t| !t.is_waiting()).cloned()).collect()
            } else {
                things
            };
            let all: Vec<Arc<Thing>> = if is_home { from_page } else { from_page.iter().map(|t| Arc::new(t.alone())).collect() };
            let by = if same_page { 14. } else { 0. };
            return self.put_all(&all, (by, by), cx);
        }
        if let Some(file) = picture.filter(|_| !only_words) {
            self.leave_words(cx);
            return self.put_picture(&file, cx);
        }
        if let Some(g) = crate::clip::chart(&text, cx).filter(|_| self.typing.is_none() && !only_words) {
            return self.put_chart(g, cx);
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = text.trim_end_matches('\n');
        if text.is_empty() {
            return;
        }
        if self.typing.is_some() {
            return self.type_text(text, window, cx);
        }
        // Several columns are a table.
        let cells: Vec<Vec<String>> = text.split('\n').map(|l| l.split('\t').map(str::to_owned).collect()).collect();
        if !only_words && cells.len() < 60 && cells.iter().all(|r| r.len() > 1 && r.len() == cells[0].len()) {
            return self.put_table(&cells, cx);
        }
        self.put_words(None, window, cx);
        self.type_text(text, window, cx);
    }
}

/// Pictures are not pulled out of shape by their corners.
fn keeps_form(t: &Thing) -> bool {
    matches!(t.what, What::Picture(_) | What::Group(..) | What::Other(..))
}

pub fn thing_mut<'a>(page: &'a mut Page, path: &[u32]) -> Option<&'a mut Thing> {
    let (first, rest) = path.split_first()?;
    let mut t = Arc::make_mut(page.things.iter_mut().find(|t| t.id == *first)?);
    for id in rest {
        let What::Group(all, _) = &mut t.what else { return None };
        t = all.iter_mut().find(|t| t.id == *id)?;
    }
    Some(t)
}

/// Puts something elsewhere. The columns and rows of a table go along with it.
pub fn set_place(t: &mut Thing, at: Place) {
    let was = t.at;
    (t.at, t.follows) = (at, false);
    if let What::Table(table) = &mut t.what
        && (was.w != at.w || was.h != at.h)
    {
        let table = Arc::make_mut(table);
        let (kx, ky) = (at.w / was.w.max(1.), at.h / was.h.max(1.));
        table.columns.iter_mut().for_each(|c| *c *= kx);
        table.rows.iter_mut().for_each(|r| r.high *= ky);
    }
}

pub fn each_thing(t: &mut Thing, f: &dyn Fn(&mut Thing)) {
    if let What::Group(all, _) = &mut t.what {
        return all.iter_mut().for_each(|t| each_thing(t, f));
    }
    f(t);
}

/// All words in something, in cells too.
pub fn each_body(t: &mut Thing, f: &mut dyn FnMut(&mut Body)) {
    match &mut t.what {
        What::Shape(s) => s.body.iter_mut().for_each(f),
        What::Group(all, _) => all.iter_mut().for_each(|t| each_body(t, f)),
        What::Table(t) => {
            for c in Arc::make_mut(t).rows.iter_mut().flat_map(|r| &mut r.cells) {
                f(&mut Arc::make_mut(c).body);
            }
        }
        _ => {}
    }
}

/// Makes a point of a paragraph, or none.
pub fn points(p: &mut Para, kind: Points) {
    let step = 18. * (f32::from(p.level) + 1.) + 4. * f32::from(p.level);
    match kind {
        Points::None => (p.set.dot, p.set.left, p.set.first) = (Some(Dot::None), Some(step - 18.), Some(0.)),
        Points::Signs => {
            (p.set.dot, p.set.left, p.set.first) = (Some(Dot::Sign("•".into())), Some(step), Some(-18.));
            p.set.dot_font = Some(Some("Arial".into()));
        }
        Points::Numbers => {
            let count = iceoff_slides::Count::Arabic(iceoff_slides::Marks::Stop);
            (p.set.dot, p.set.left, p.set.first) = (Some(Dot::Count(count, 1)), Some(step + 4.), Some(-22.));
            p.set.dot_font = Some(None);
        }
    }
    p.set.before = p.set.before.or(Some(Gap::Points(6.)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_pulled_with_all_its_columns() {
        let cell = || Arc::new(Cell::default());
        let table = Table { columns: vec![100., 50.], rows: vec![Row { cells: vec![cell(), cell()], high: 20., raw: None }], ..Table::default() };
        let mut t = Thing::new(1, Place::new(0., 0., 150., 20.), What::Table(Arc::new(table)));
        set_place(&mut t, Place::new(10., 0., 300., 40.));
        let What::Table(table) = &t.what else { unreachable!() };
        assert_eq!((table.columns.clone(), table.rows[0].high), (vec![200., 100.], 40.));
    }

    #[test]
    fn twice_is_not_the_same_number() {
        let inside = vec![Thing::new(5, Place::default(), What::Shape(Shape::default()))];
        let t = Thing::new(4, Place::default(), What::Group(inside, [0.; 4]));
        let mut next = 9;
        let t = again(&t, &mut next);
        let What::Group(all, _) = &t.what else { unreachable!() };
        assert_eq!((t.id, all[0].id, next), (9, 10, 11));
    }

    #[test]
    fn what_goes_over_the_page_is_its_ground() {
        assert!(is_wide(Place::new(-1., 0., 962., 540.), (960., 540.)));
        assert!(!is_wide(Place::new(0., 0., 400., 540.), (960., 540.)));
    }
}
