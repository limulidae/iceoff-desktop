//! Asking the AI for pages. It gets the words of a presentation and gives back words; what they look like stays iceoff's part, or that of
//! whoever made the presentation. So a wish can be about any PowerPoint file, and none can spoil how a page looks.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{AppContext, Context, Entity, Focusable, SharedString, Window};
use iceoff_ai::{Event, Leaf, Matter, Owl, Talk, Why, talk, talk_question};
use iceoff_slides::{Body, Deck, Dot, Page, Para, Role, Source, Spot, Thing, What};

use super::drawn::{self, Stale};
use super::moving::by_points;
use super::scene::Target;
use super::stage::{Kind, Points, Stage, Told, points, thing_mut};
use crate::ask::{State, token};
use crate::field::{Field, Said};
use crate::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// The page that was seen when it was asked.
    Page,
    All,
}

/// What it is to be made from.
#[derive(Clone)]
pub struct Matters {
    pub name: SharedString,
    pub text: Arc<str>,
}

/// A page of the answer, and where it went.
struct Put {
    leaf: Leaf,
    id: Option<u32>,
    /// As it was put there. If it is another by now, somebody has changed it, and theirs stays.
    page: Option<Arc<Page>>,
    /// The page as it was when this was asked, and what it had been before an earlier wish that nobody has looked at yet.
    before: Option<(Arc<Page>, Option<Arc<Page>>)>,
}

pub struct Ask {
    id: u64,
    pub about: About,
    pub field: Entity<Field>,
    pub state: State,
    pub wish: String,
    pub from: Option<Matters>,
    /// How long somebody is going to speak.
    pub minutes: Option<u32>,
    owl: Option<Owl>,
    /// The pages that were sent, in their order.
    ids: Vec<u32>,
    here: u32,
    put: Vec<Put>,
    /// The page that was shown last because it was being written. Whoever looks at another one is left there.
    follows: Option<u32>,
    pub since: Instant,
}

/// What the AI has changed and nobody has looked at yet.
#[derive(Default)]
pub struct Fresh {
    /// How the pages were before. None for those that are new.
    was: HashMap<u32, Option<Arc<Page>>>,
    /// Pages that were taken out, and before which one they stood.
    pub gone: Vec<(usize, Arc<Page>)>,
    /// Everything there was to know figures from.
    known: String,
}

/// What there is to look at on a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worry {
    /// It was there before, and is another now.
    pub changed: bool,
    /// Figures nobody has given.
    pub figures: Vec<String>,
    /// 〔…〕, as the AI writes where it does not know something.
    pub missing: Vec<String>,
}

impl Worry {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// The words of a presentation when there are any.
fn is_blank(deck: &Deck) -> bool {
    let mut any = false;
    for p in &deck.pages {
        any |= p.source.is_some() || p.things.iter().any(|t| !t.holder.is_some_and(|h| h.role.is_foot()) && !t.is_waiting());
    }
    !any
}

pub(super) fn is_title(t: &Thing) -> bool {
    t.holder.is_some_and(|h| h.role.is_title())
}

fn is_under(t: &Thing) -> bool {
    t.holder.is_some_and(|h| h.role == Role::Subtitle)
}

/// All other words on a page, by the paragraph: where they stand.
fn others(page: &Page) -> Vec<(Target, usize)> {
    fn inside(t: &Thing, path: &[u32], made: &mut Vec<(Target, usize)>) {
        let path = [path, &[t.id]].concat();
        let mut add = |cell: Option<(usize, usize)>, b: &Body| {
            let plain = |p: &Para| !p.text.trim().is_empty() && p.runs.iter().all(|r| !matches!(r.kind, iceoff_slides::Kind::Counted(..)));
            made.extend(b.paras.iter().enumerate().filter(|(_, p)| plain(p)).map(|(i, _)| (Target { cell, path: path.clone() }, i)));
        };
        match &t.what {
            What::Shape(s) => s.body.iter().for_each(|b| add(None, b)),
            What::Table(t) => {
                for (i, r) in t.rows.iter().enumerate() {
                    r.cells.iter().enumerate().for_each(|(k, c)| add(Some((i, k)), &c.body));
                }
            }
            What::Group(all, _) => all.iter().for_each(|t| inside(t, &path, made)),
            _ => {}
        }
    }
    let list = if page.source.is_none() { drawn::written(page) } else { None };
    let mut made = vec![];
    for t in &page.things {
        let foot = t.holder.is_some_and(|h| h.role.is_foot());
        if !foot && !t.hidden && !is_title(t) && !is_under(t) && Some(t.id) != list && !iceoff_sketch::is_drawn(t) {
            inside(t, &[], &mut made);
        }
    }
    made
}

fn body_in<'a>(page: &'a mut Page, target: &Target) -> Option<&'a mut Body> {
    match (&mut thing_mut(page, &target.path)?.what, target.cell) {
        (What::Shape(s), None) => s.body.as_mut(),
        (What::Table(t), Some((i, k))) => Some(&mut Arc::make_mut(Arc::make_mut(t).rows.get_mut(i)?.cells.get_mut(k)?).body),
        _ => None,
    }
}

fn is_counted(p: &Para) -> bool {
    matches!(p.set.dot, Some(Dot::Count(..)))
}

/// A page as its words.
fn leaf_of(page: &Page, nth: usize) -> Leaf {
    let of = |is: &dyn Fn(&Thing) -> bool| {
        page.things.iter().find(|t| is(t)).and_then(|t| t.body()).map(|b| b.text().replace('\n', " ")).filter(|t| !t.trim().is_empty())
    };
    let list = page.source.as_ref().map(|s| &s.body).or_else(|| drawn::written(page).and_then(|id| page.thing(id)).and_then(|t| t.body()));
    let point = |p: &Arc<Para>| iceoff_ai::Point { counted: is_counted(p), level: p.level, text: p.text.clone() };
    let text = |(target, para): &(Target, usize)| {
        let mut p = page.clone();
        body_in(&mut p, target).map(|b| b.paras[*para].text.clone()).unwrap_or_default()
    };
    Leaf {
        gone: false,
        notes: page.notes.iter().map(ToString::to_string).collect(),
        nth: Some(nth),
        others: others(page).iter().enumerate().map(|(i, o)| (i + 1, text(o))).collect(),
        points: list.map_or_else(Vec::new, |b| b.paras.iter().filter(|p| !p.text.trim().is_empty()).map(point).collect()),
        title: of(&is_title),
        under: of(&is_under),
    }
}

/// Everything a page says, for finding what is to be looked at.
fn text_of(page: &Page) -> String {
    leaf_of(page, 1).text()
}

/// A whole presentation as words, to make something else from.
pub fn told(deck: &Deck) -> String {
    deck.pages.iter().map(|p| text_of(p)).collect::<Vec<_>>().join("\n\n")
}

/// Writes other words in place of a paragraph, which look like those that stood there.
fn reword(b: &mut Body, para: usize, text: &str) {
    let Some(len) = b.paras.get(para).map(|p| p.text.len()) else { return };
    if b.paras[para].text != text {
        b.write(&(Spot::new(para, 0)..Spot::new(para, len)), text, None);
    }
}

pub(super) fn say(b: &mut Body, text: &str) {
    if b.text().replace('\n', " ") == text {
        return;
    }
    if b.paras.is_empty() {
        b.paras.push(Arc::default());
    }
    b.paras.truncate(1);
    reword(b, 0, text);
}

/// New points in place of old ones. What is said still stays as it is, and what is new looks like what stood there.
fn pointed(old: &Body, new: &[iceoff_ai::Point]) -> Vec<Arc<Para>> {
    let mut made = vec![];
    for (i, n) in new.iter().enumerate() {
        if let Some(p) = old.paras.iter().find(|p| p.text == n.text && p.level == n.level && is_counted(p) == n.counted) {
            made.push(p.clone());
            continue;
        }
        let like = old.paras.get(i).filter(|p| p.level == n.level).or_else(|| old.paras.iter().find(|p| p.level == n.level)).or(old.paras.last());
        let mut p = Para { level: n.level, ..Para::default() };
        if let Some(like) = like {
            let look = like.look_at(0);
            (p.end, p.set) = (look.clone(), like.set.clone());
            p.push(&n.text, look, iceoff_slides::Kind::Plain);
        } else {
            p = Para { level: n.level, ..Para::plain(&n.text) };
        }
        if n.counted != is_counted(&p) {
            if n.counted {
                points(&mut p, Points::Numbers);
            } else {
                p.set.dot = None;
            }
        }
        made.push(Arc::new(p));
    }
    made
}

/// What stands between 〔 and 〕.
fn missing(text: &str) -> Vec<String> {
    let mut made: Vec<String> = vec![];
    for (i, sign) in text.match_indices('〔') {
        let rest = &text[i + sign.len()..];
        if let Some(end) = rest.find('〕').filter(|e| *e < 60) {
            let one = rest[..end].trim_matches(['…', '.', ' ', '：', ':']).to_owned();
            if !made.contains(&one) {
                made.push(one);
            }
        }
    }
    made
}

impl Stage {
    /// Whether nothing is written yet anywhere, so that all of it can be asked for.
    pub fn is_blank(&self) -> bool {
        is_blank(&self.deck)
    }

    /// Opens the line in which somebody says what they want. Asked again there, it is about all pages, or this one again.
    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_words(cx);
        let blank = self.is_blank();
        if let Some(a) = self.asking.as_mut().filter(|a| matches!(a.state, State::Wishing)) {
            if a.field.focus_handle(cx).is_focused(window) && !blank {
                a.about = if a.about == About::Page { About::All } else { About::Page };
            }
            window.focus(&a.field.focus_handle(cx), cx);
            return cx.notify();
        }
        if self.asking.as_ref().is_some_and(|a| a.is_working()) {
            return;
        }
        let light = self.light;
        let wide = self.ask_wide() - 92.;
        let ghost = if blank { words::wish_deck() } else { words::wish() };
        let field = cx.new(|cx| Field::new("", ghost, light, cx).wrapped(wide));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |s, field, said: &Said, window, cx| match said {
            Said::Changed => {
                // A whole report is what it is to be made from, and not what somebody wants.
                let text = field.read(cx).text().to_owned();
                if text.chars().count() > 400
                    && let Some(a) = &mut s.asking
                {
                    a.from = Some(Matters { name: words::pasted(words::length(&text)).into(), text: text.into() });
                    field.update(cx, |f, cx| f.empty(cx));
                }
                cx.notify();
            }
            Said::Enter(_) => s.send_wish(None, window, cx),
            Said::Leave => s.leave_ask(window, cx),
        })
        .detach();
        self.asks += 1;
        self.asking = Some(Ask {
            about: if blank { About::All } else { About::Page },
            field,
            follows: None,
            from: self.made_of.clone(),
            here: 0,
            id: self.asks,
            ids: vec![],
            minutes: None,
            owl: None,
            put: vec![],
            since: Instant::now(),
            state: State::Wishing,
            wish: String::new(),
        });
        cx.notify();
    }

    /// How wide that line is.
    pub fn ask_wide(&self) -> f32 {
        (f32::from(self.view.size.width) - 48.).clamp(320., 640.)
    }

    pub fn made_from(&mut self, from: Option<Matters>, cx: &mut Context<Self>) {
        if let Some(a) = &mut self.asking {
            a.from = from;
        }
        cx.notify();
    }

    /// Sends a wish off: the one written, or a ready one that was pressed.
    pub fn send_wish(&mut self, ready: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let blank = self.is_blank();
        let here = self.page;
        let sure: Vec<bool> = (0..self.deck.pages.len()).map(|n| self.worry(n).figures.is_empty()).collect();
        let Some(a) = &mut self.asking else { return };
        let typed = a.field.read(cx).text().trim().to_owned();
        let mut wish = ready.map_or(typed, str::to_owned);
        if wish.is_empty() {
            if a.from.is_none() {
                return;
            }
            words::make_of_it().clone_into(&mut wish);
        }
        a.wish.clone_from(&wish);
        // It is there for the next wish too.
        self.made_of.clone_from(&a.from);
        if let Some(m) = a.minutes.filter(|_| blank) {
            wish.push_str(&words::so_long(m));
        }
        let pages: Vec<Leaf> = if blank { vec![] } else { self.deck.pages.iter().enumerate().map(|(i, p)| leaf_of(p, i + 1)).collect() };
        a.ids = if blank { vec![] } else { self.deck.pages.iter().map(|p| p.id).collect() };
        a.here = self.deck.pages.get(here).map_or(0, |p| p.id);
        let only = (a.about == About::Page && !blank).then_some(here + 1);
        let today = iceoff_calc::Format::read("yyyy-mm-dd").show(&iceoff_calc::Value::Number(iceoff_calc::now()), 10).text;
        let from = a.from.as_ref().map(|f| &*f.text);
        let (system, text) = talk_question(&Matter { from, only, pages: &pages, today: &today }, &wish);
        // What year it is needs no source.
        let year = crate::ledger::day_in_words(&today);
        // Figures the AI has made up are no source for the next ones.
        let sure = pages.iter().zip(&sure).filter(|p| *p.1).map(|p| p.0.text());
        let known = sure.chain(a.from.iter().map(|f| f.text.to_string())).chain([wish.clone(), year]);
        let known = known.collect::<Vec<_>>().join("\n");
        // What was not looked at from the last time still counts.
        let fresh = self.fresh.get_or_insert_with(Fresh::default);
        fresh.known.push('\n');
        fresh.known.push_str(&known);
        self.known.borrow_mut().clear();
        let owl = Owl::new(token(), "iceoff", words::about_iceoff());
        a.owl = Some(owl.clone());
        a.put.clear();
        a.follows = None;
        a.since = Instant::now();
        a.state = State::Working(0);
        let id = a.id;
        let (to, mut from) = mpsc::unbounded();
        std::thread::spawn(move || {
            owl.ask(&system, &text, &wish, |e| {
                let _ = to.unbounded_send(e);
            });
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Some(mut event) = from.next().await {
                while let (Event::Text(_), Ok(next)) = (&event, from.try_recv()) {
                    event = next;
                }
                if this.update_in(cx, |s, window, cx| s.hear_ai(id, event, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    fn hear_ai(&mut self, id: u64, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(a) = self.asking.as_mut().filter(|a| a.id == id && !matches!(a.state, State::Wishing)) else { return };
        match event {
            Event::Missing => a.state = State::Missing,
            Event::Asking { check, open } => a.state = State::Allowing { check, open },
            Event::Begun(_) => a.state = State::Working(0),
            Event::Text(text) => {
                if let Talk::Pages(all) = talk(&text, false) {
                    a.state = State::Working(all.len());
                    self.put_leaves(&all, false, window, cx);
                }
            }
            Event::Done(text) => match talk(&text, true) {
                Talk::Note(note) => a.state = State::Told(note),
                Talk::Pages(all) => {
                    self.put_leaves(&all, true, window, cx);
                    self.wish_done(cx);
                }
            },
            Event::Failed(t) if t.why == Why::Stopped => self.asking = None,
            Event::Failed(t) => {
                eprintln!("iceoff: the AI did not answer: {}", t.said);
                a.state = State::Failed(t.why);
                self.take_wish_back(cx);
            }
        }
    }

    /// Puts what the AI has written so far onto the pages.
    fn put_leaves(&mut self, all: &[Leaf], whole: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(mut a) = self.asking.take() else { return };
        let mut fresh = self.fresh.take().unwrap_or_default();
        let blank = a.ids.is_empty();
        let mut last: Option<usize> = None;
        let mut any = false;
        for (i, leaf) in all.iter().enumerate() {
            let at = |s: &Self, id: Option<u32>| id.and_then(|id| s.deck.pages.iter().position(|p| p.id == id));
            if let Some(done) = a.put.get(i).filter(|p| p.leaf == *leaf) {
                last = at(self, done.id).or(last);
                continue;
            }
            let there = a.put.get(i).map(|p| (p.id, p.page.clone()));
            let taken = |id: u32| a.put[..i.min(a.put.len())].iter().any(|p| p.id == Some(id));
            let nth = leaf.nth.or((i == 0 && a.about == About::Page && !blank).then(|| 1 + a.ids.iter().position(|id| *id == a.here).unwrap_or(0)));
            let old = nth.and_then(|n| a.ids.get(n.wrapping_sub(1))).copied().filter(|id| !taken(*id));
            // Of a page that is there already, half an answer would only be a page that shrinks.
            if old.is_some() && !whole && i + 1 == all.len() {
                break;
            }
            // Asked about one page, no other one is touched.
            let foreign = a.about == About::Page && !blank && old.is_some_and(|id| id != a.here);
            let id = old.or(there.as_ref().and_then(|t| t.0));
            let n = at(self, id);
            let mut put = Put { before: a.put.get_mut(i).and_then(|p| p.before.take()), id, leaf: leaf.clone(), page: None };
            let changed_by_hand = match (&there, n) {
                (Some((_, Some(p))), Some(n)) => !Arc::ptr_eq(p, &self.deck.pages[n]),
                (Some((Some(_), _)), None) => true,
                _ => false,
            };
            if foreign || changed_by_hand || (old.is_some() && n.is_none()) {
                put.page = there.and_then(|t| t.1);
            } else {
                if !any {
                    self.note(Kind::Asked(a.id));
                    any = true;
                }
                if let (true, Some(n)) = (leaf.gone, n) {
                    if self.deck.pages.len() > 1 {
                        let page = self.deck.pages.remove(n);
                        put.before = Some((page.clone(), fresh.was.get(&page.id).cloned().flatten()));
                        fresh.gone.push((n, page));
                    }
                } else if !leaf.gone {
                    let (n, base, is_new) = match n {
                        Some(n) if old.is_some() => {
                            let now = self.deck.pages[n].clone();
                            // One that is new and was not looked at yet is changed from now on.
                            if put.before.is_none() {
                                put.before = Some((now.clone(), fresh.was.get(&now.id).cloned().flatten()));
                            }
                            if fresh.was.get(&now.id).is_none_or(Option::is_none) {
                                fresh.was.insert(now.id, Some(now.clone()));
                            }
                            (n, now, false)
                        }
                        Some(n) => (n, self.blank_page(n, i == 0 && blank), true),
                        None if i == 0 && blank && !self.deck.pages.is_empty() => {
                            fresh.was.insert(self.deck.pages[0].id, None);
                            (0, self.deck.pages[0].clone(), true)
                        }
                        None => {
                            let end = self.deck.pages.len();
                            let after = last.or_else(|| (a.about == About::Page).then_some(self.page));
                            let n = after.map_or(end, |l| (l + 1).min(end));
                            let page = self.blank_page(n, false);
                            fresh.was.insert(page.id, None);
                            self.deck.pages.insert(n, page.clone());
                            (n, page, true)
                        }
                    };
                    let id = base.id;
                    let page = Arc::new(Page { id, ..self.filled(&base, leaf, n, is_new, window) });
                    self.deck.pages[n] = page.clone();
                    last = Some(n);
                    (put.id, put.page) = (Some(id), Some(page));
                    if is_new && (a.follows.is_none() || a.follows == self.now().map(|p| p.id)) && a.follows != Some(id) {
                        a.follows = Some(id);
                        self.page = n;
                        self.picked.clear();
                        self.show_in_strip();
                    }
                }
            }
            if i < a.put.len() {
                a.put[i] = put;
            } else {
                a.put.push(put);
            }
        }
        (self.asking, self.fresh) = (Some(a), Some(fresh));
        self.page = self.page.min(self.deck.pages.len().saturating_sub(1));
        if any {
            self.changed(cx);
        }
    }

    /// An empty page to be written on: the first one, or one like the one before it.
    fn blank_page(&self, n: usize, first: bool) -> Arc<Page> {
        let there = self.deck.pages.get(n);
        let mut p = if first { self.page_of_kind("title") } else { None }.unwrap_or_else(|| self.page_like(n.saturating_sub(1)));
        if let Some(t) = there {
            p.id = t.id;
        }
        p.come = self.deck.pages.get(n.saturating_sub(1)).map_or_else(Default::default, |p| p.come);
        Arc::new(p)
    }

    /// A page with other words.
    fn filled(&self, base: &Page, leaf: &Leaf, n: usize, is_new: bool, window: &Window) -> Page {
        let deck = &self.deck;
        let ours = drawn::is_ours(deck);
        let mut p = base.clone();
        let places = others(base);
        for (k, text) in &leaf.others {
            if let Some((target, para)) = places.get(k.wrapping_sub(1))
                && let Some(b) = body_in(&mut p, target)
            {
                reword(b, *para, text);
            }
        }
        let mut tell = |is: &dyn Fn(&Thing) -> bool, text: &str| {
            let t = p.things.iter_mut().find(|t| is(t));
            let b = t.and_then(|t| Arc::make_mut(t).body_mut());
            let there = b.is_some();
            b.into_iter().for_each(|b| say(b, text));
            there
        };
        leaf.title.iter().for_each(|t| _ = tell(&is_title, t));
        let mut points = leaf.points.clone();
        if let Some(u) = leaf.under.as_ref().filter(|u| !tell(&is_under, u)) {
            points.insert(0, iceoff_ai::Point { text: u.clone(), ..iceoff_ai::Point::default() });
        }
        if !leaf.notes.is_empty() {
            p.notes = leaf.notes.iter().map(|n| n.as_str().into()).collect();
        }
        let brush = |p: &Page| super::leaf::brush(&self.easel, deck, &Arc::new(p.clone()), n, window.scale_factor()).ground;
        let stepped = !base.steps.is_empty() && by_points(base) == base.steps;
        if points.is_empty() {
            if ours && is_new {
                let mut p = drawn::as_first(deck, &p).unwrap_or(p);
                if drawn::is_first(deck, &p) && leaf.title.is_some() {
                    let ground = brush(&p);
                    drawn::covered(deck, &mut p, &ground, drawn::best_cover(n), false, window);
                }
                return p;
            }
            return p;
        }
        let list = if p.source.is_none() { drawn::written(&p) } else { None };
        if p.source.is_some() || (is_new && ours && !drawn::is_first(deck, &p)) {
            let old = p.source.clone();
            let body = old.as_ref().map(|s| s.body.clone()).or_else(|| drawn::place_for_words(deck, &p)?.body().cloned()).unwrap_or_default();
            let paras = pointed(&body, &points);
            p.things.retain(|t| !(t.is_waiting() && t.holder.is_some_and(|h| matches!(h.role, Role::Words | Role::Any))));
            let (chosen, how) = old.map_or((false, "".into()), |s| (s.chosen, s.how.clone()));
            let way = chosen.then(|| iceoff_sketch::Kind::of(&how)).flatten();
            p.source = Some(Arc::new(Source { body: Body { paras, ..body }, chosen, how }));
            let ground = brush(&p);
            drawn::redrawn(deck, &mut p, &ground, way, None, window);
        } else {
            let waits = |t: &Thing| t.is_waiting() && t.holder.is_some_and(|h| matches!(h.role, Role::Words | Role::Any));
            let mut id = list.or_else(|| p.things.iter().find(|t| waits(t)).map(|t| t.id));
            if id.is_none()
                && is_new
                && let Some(place) = drawn::place_for_words(deck, &p).cloned()
            {
                let new = p.free_id();
                p.things.push(Arc::new(Thing { follows: true, id: new, origin: None, ..place }));
                id = Some(new);
            }
            let like = drawn::place_for_words(deck, &p).and_then(|t| t.body().cloned());
            if let Some(b) = id.and_then(|id| thing_mut(&mut p, &[id])).and_then(Thing::body_mut) {
                let old = if b.is_empty() { like.as_ref().map_or(&*b, |l| l).clone() } else { b.clone() };
                b.paras = pointed(&if b.is_empty() { Body { paras: vec![], ..old } } else { old }, &points);
            }
        }
        if stepped {
            p.steps = by_points(&p);
        }
        p
    }

    fn wish_done(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &mut self.asking else { return };
        if a.put.iter().all(|p| p.page.is_none() && !p.leaf.gone) {
            a.state = State::Told(words::nothing_to_change().to_owned());
            return;
        }
        let (new, here) = (a.ids.is_empty(), a.about == About::Page);
        let pages = a.put.iter().filter(|p| p.page.is_some()).count();
        self.asking = None;
        // First pages show what the others are about.
        self.stale = Some(Stale::Best);
        if new {
            self.open(0, cx);
        }
        let worries = self.worries();
        if !new
            && !here
            && let Some(first) = worries.first().filter(|_| self.worry(self.page).is_none())
        {
            self.open(*first, cx);
        }
        // Of one page, what is said above it is enough.
        if new || !here {
            let told = if new { words::deck_made(pages, worries.len()) } else { words::pages_changed(pages) };
            cx.emit(Told::Say(told.into()));
        }
        self.changed(cx);
    }

    /// Half an answer is none: all is as it was before.
    fn take_wish_back(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &mut self.asking else { return };
        let put = std::mem::take(&mut a.put);
        let Some(fresh) = &mut self.fresh else { return };
        let mut any = false;
        for p in put.into_iter().rev() {
            if p.leaf.gone {
                if let Some((page, _)) = p.before
                    && let Some(i) = fresh.gone.iter().rposition(|g| Arc::ptr_eq(&g.1, &page))
                {
                    let (n, page) = fresh.gone.remove(i);
                    self.deck.pages.insert(n.min(self.deck.pages.len()), page);
                    any = true;
                }
                continue;
            }
            let (Some(id), Some(page)) = (p.id, p.page) else { continue };
            let Some(n) = self.deck.pages.iter().position(|q| q.id == id).filter(|n| Arc::ptr_eq(&self.deck.pages[*n], &page)) else { continue };
            any = true;
            fresh.was.remove(&id);
            match p.before {
                Some((page, was)) => {
                    self.deck.pages[n] = page;
                    fresh.was.extend(was.map(|w| (id, Some(w))));
                }
                _ if self.deck.pages.len() > 1 => _ = self.deck.pages.remove(n),
                _ => {}
            }
        }
        if a.ids.is_empty() && self.deck.pages.len() == 1 && any {
            let page = self.blank_page(0, true);
            self.deck.pages[0] = page;
        }
        if any {
            self.page = self.page.min(self.deck.pages.len().saturating_sub(1));
            self.changed(cx);
        }
    }

    /// Puts the line away; if the AI is at work, it stops and what stood there comes back.
    pub fn leave_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking.as_ref().is_some_and(Ask::is_working) {
            self.take_wish_back(cx);
        }
        if let Some(owl) = self.asking.take().and_then(|a| a.owl) {
            owl.stop();
        }
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    pub fn ask_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = &mut self.asking {
            a.state = State::Wishing;
            let field = a.field.clone();
            window.focus(&field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    // Looking at what was changed

    /// What there is to look at on a page.
    pub fn worry(&self, n: usize) -> Worry {
        let (Some(f), Some(p)) = (&self.fresh, self.deck.pages.get(n)) else { return Worry::default() };
        let Some(was) = f.was.get(&p.id) else { return Worry::default() };
        if was.as_ref().is_some_and(|w| Arc::ptr_eq(w, p) || w == p) {
            return Worry::default();
        }
        let mut known = self.known.borrow_mut();
        let there = known.get(&p.id).filter(|k| Arc::ptr_eq(&k.0, p));
        if let Some((_, w)) = there {
            return w.clone();
        }
        let text = text_of(p);
        let w = Worry { changed: was.is_some(), figures: iceoff_doc::unknown(&text, &f.known), missing: missing(&text) };
        known.insert(p.id, (p.clone(), w.clone()));
        w
    }

    /// The pages on which there is something to look at.
    pub fn worries(&self) -> Vec<usize> {
        if self.fresh.is_none() || self.asking.as_ref().is_some_and(Ask::is_working) {
            return vec![];
        }
        (0..self.deck.pages.len()).filter(|n| !self.worry(*n).is_none()).collect()
    }

    /// How the page was before the AI changed it.
    pub fn was(&self) -> Option<Arc<Page>> {
        self.fresh.as_ref()?.was.get(&self.now()?.id)?.clone()
    }

    /// The page is good as it is now.
    pub fn keep_page(&mut self, all: bool, cx: &mut Context<Self>) {
        let id = self.now().map(|p| p.id);
        let next = self.worries().into_iter().find(|n| *n > self.page);
        if let Some(f) = &mut self.fresh {
            if all {
                self.fresh = None;
            } else if let Some(id) = id {
                f.was.remove(&id);
            }
        }
        self.peeks = false;
        if let Some(n) = next.or_else(|| self.worries().first().copied()).filter(|_| !all) {
            self.open(n, cx);
        }
        cx.notify();
    }

    /// The page as it was before.
    pub fn put_page_back(&mut self, cx: &mut Context<Self>) {
        let Some(was) = self.was() else { return };
        self.quit_words(cx);
        self.note(Kind::One);
        self.peeks = false;
        let n = self.page;
        self.deck.pages[n] = was;
        self.picked.clear();
        if let (Some(f), Some(p)) = (&mut self.fresh, self.deck.pages.get(n)) {
            f.was.remove(&p.id);
        }
        self.changed(cx);
    }

    /// The pages that were taken out come back.
    pub fn put_gone_back(&mut self, cx: &mut Context<Self>) {
        let Some(gone) = self.fresh.as_mut().map(|f| std::mem::take(&mut f.gone)).filter(|g| !g.is_empty()) else { return };
        self.note(Kind::One);
        let mut last = 0;
        for (n, page) in gone.into_iter().rev() {
            last = n.min(self.deck.pages.len());
            self.deck.pages.insert(last, page);
        }
        self.open(last, cx);
        self.changed(cx);
    }
}

impl Ask {
    pub fn is_working(&self) -> bool {
        matches!(self.state, State::Working(_) | State::Missing | State::Allowing { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_change_and_their_look_stays() {
        let bold = iceoff_slides::Look { bold: Some(true), ..iceoff_slides::Look::default() };
        let old = Body::new(vec![Para::with("舊的一點", bold), Para::plain("留著")], iceoff_slides::Room::default(), Arc::default());
        let p = |text: &str| iceoff_ai::Point { text: text.into(), ..iceoff_ai::Point::default() };
        let new = pointed(&old, &[p("新的"), p("留著"), p("第三")]);
        assert_eq!(new[0].look_at(0).bold, Some(true));
        assert!(Arc::ptr_eq(&new[1], &old.paras[1]));
        assert_eq!(new[2].text, "第三");
    }

    #[test]
    fn what_the_ai_did_not_know_is_found() {
        assert_eq!(missing("單價〔金額〕元，〔…日期〕前"), ["金額", "日期"]);
    }
}
