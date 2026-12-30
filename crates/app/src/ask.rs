//! Asking the AI on the page itself. A person points at a passage and writes beside it what they want, like a note in the margin. The AI
//! works there while they go on elsewhere, on as many passages at once as they like. What it writes is wet ink: blue, each piece to be
//! turned back by itself, until it is left to dry.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{AppContext, Context, Entity, Focusable, Window};
use iceoff_ai::{Answer, Event, Owl, Passage, Why, answer, question};
use iceoff_doc::{Block, Echo, Extent, Off, Rich, soak};

use crate::field::{Field, Said};
use crate::words;
use crate::writer::Writer;

/// How much of the document is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// What was pointed at.
    Here,
    Chapter,
    All,
}

pub enum State {
    /// The person is writing what they want.
    Wishing,
    /// AnyOwl is not on this computer, or not running.
    Missing,
    /// The person is to allow iceoff in their browser, where these signs stand too.
    Allowing {
        check: String,
        open: Option<String>,
    },
    /// The AI is at it. How much it has written so far.
    Working(usize),
    /// It had something to say instead.
    Told(String),
    Failed(Why),
}

pub struct Ask {
    pub id: u64,
    /// The blocks asked about, as they were and as they stand in the document now.
    old: Vec<Arc<Block>>,
    now: Vec<Arc<Block>>,
    /// The words selected, where it is a few.
    pub few: Option<String>,
    /// What was pointed at first, to come back to.
    here: Vec<Arc<Block>>,
    pub scope: Scope,
    pub field: Entity<Field>,
    pub wish: String,
    pub state: State,
    owl: Option<Owl>,
    group: u64,
    pub since: Instant,
}

/// A block that was just written, and since when; letters before `from` were there already.
pub struct Fresh {
    pub block: Arc<Block>,
    pub from: usize,
    pub since: Instant,
}

impl Ask {
    /// Whether there is nothing yet where it points.
    pub fn is_blank(&self) -> bool {
        self.old.iter().all(|b| b.is_empty() && b.as_para().is_some())
    }

    pub fn is_table(&self) -> bool {
        self.old.len() == 1 && self.old[0].as_table().is_some()
    }

    pub fn is_working(&self) -> bool {
        matches!(self.state, State::Working(_))
    }

    /// Where its blocks are now.
    pub fn place(&self, blocks: &[Arc<Block>]) -> Option<Range<usize>> {
        find(blocks, &self.now)
    }

    /// What it is about, in a word.
    pub fn about(&self) -> String {
        match self.scope {
            Scope::Chapter => words::this_chapter().to_owned(),
            Scope::All => words::all_of_it().to_owned(),
            Scope::Here if self.few.is_some() => words::these_words().to_owned(),
            Scope::Here if self.is_blank() => words::right_here().to_owned(),
            Scope::Here if self.is_table() => words::this_table().to_owned(),
            Scope::Here => words::paragraphs(self.old.len()),
        }
    }
}

fn find(blocks: &[Arc<Block>], these: &[Arc<Block>]) -> Option<Range<usize>> {
    let first = these.first()?;
    let start = blocks.iter().position(|b| Arc::ptr_eq(b, first))?;
    let end = start + these.len();
    (end <= blocks.len() && blocks[start..end].iter().zip(these).all(|(a, b)| Arc::ptr_eq(a, b))).then_some(start..end)
}

impl Writer {
    /// Opens a note beside what is selected, or beside the paragraph with the caret. Asked again there, it is about more.
    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        if let Some(open) = self.asks.iter().position(|a| matches!(a.state, State::Wishing)) {
            let field = self.asks[open].field.clone();
            if field.focus_handle(cx).is_focused(window) {
                self.widen(self.asks[open].id, cx);
                return;
            }
            self.asks.remove(open);
        }
        let (from, to) = self.editor.selection().ends();
        let blocks = self.editor.blocks()[from.block..=to.block].to_vec();
        let few = match self.editor.extent() {
            Extent::Words { block, range, slot } if !range.is_empty() => {
                let words = self.editor.blocks()[block].words(slot);
                (range != (0..words.len())).then(|| words.text()[range].to_owned())
            }
            _ => None,
        };
        let blank = blocks.iter().all(|b| b.is_empty());
        let ghost = if blank { words::wish_new() } else { words::wish() };
        let light = self.light;
        let field = cx.new(|cx| Field::new("", ghost, light, cx).wrapped(NOTE - 24.));
        window.focus(&field.focus_handle(cx), cx);
        let id = self.editor.new_group();
        cx.subscribe_in(&field, window, move |w, _, said: &Said, window, cx| match said {
            Said::Changed => cx.notify(),
            Said::Enter(_) => w.send(id, None, window, cx),
            Said::Leave => w.leave(id, window, cx),
        })
        .detach();
        self.asks.push(Ask {
            few,
            field,
            group: id,
            here: blocks.clone(),
            id,
            now: blocks.clone(),
            old: blocks,
            owl: None,
            scope: Scope::Here,
            since: Instant::now(),
            state: State::Wishing,
            wish: String::new(),
        });
        self.show_ask(cx);
    }

    /// Makes room on the screen for the note that was just opened.
    fn show_ask(&mut self, cx: &mut Context<Self>) {
        self.quiet.to = 0.;
        cx.notify();
    }

    /// The same wish about more of the document: what was pointed at, its chapter, all of it, and round again.
    pub fn widen(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(k) = self.asks.iter().position(|a| a.id == id) else { return };
        let blocks = self.editor.blocks();
        let a = &self.asks[k];
        let Some(here) = find(blocks, &a.here) else { return };
        let heading = (0..=here.start).rev().find(|i| self.editor.level(*i).is_some_and(|l| l == 1));
        let chapter = heading.map(|h| self.editor.section(h)).filter(|c| *c != here);
        let (scope, range) = match (a.scope, chapter) {
            (Scope::Here, Some(c)) => (Scope::Chapter, c),
            (Scope::Here | Scope::Chapter, _) if here != (0..blocks.len()) => (Scope::All, 0..blocks.len()),
            _ => (Scope::Here, here),
        };
        let taken = blocks[range].to_vec();
        let a = &mut self.asks[k];
        (a.scope, a.now, a.old) = (scope, taken.clone(), taken);
        cx.notify();
    }

    /// Sends a wish off: the one written, or a ready one that was pressed.
    pub fn send(&mut self, id: u64, ready: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(k) = self.asks.iter().position(|a| a.id == id) else { return };
        let typed = self.asks[k].field.read(cx).text().trim().to_owned();
        let wish = ready.map_or(typed, str::to_owned);
        if wish.is_empty() {
            return;
        }
        let Some(blocks) = self.asks[k].place(self.editor.blocks()) else {
            self.asks.remove(k);
            return cx.notify();
        };
        let a = &mut self.asks[k];
        let words = a.few.clone().filter(|_| a.scope == Scope::Here);
        let (system, text) = question(self.editor.blocks(), &Passage { blocks, words }, &wish);
        let owl = Owl::new(token(), "iceoff", words::about_iceoff());
        a.owl = Some(owl.clone());
        a.since = Instant::now();
        a.state = State::Working(0);
        a.wish.clone_from(&wish);
        let (to, mut from) = mpsc::unbounded();
        std::thread::spawn(move || {
            owl.ask(&system, &text, &wish, |e| {
                let _ = to.unbounded_send(e);
            });
        });
        cx.spawn(async move |this, cx| {
            while let Some(mut event) = from.next().await {
                // Where more has come already, only the newest matters.
                while let (Event::Text(_), Ok(next)) = (&event, from.try_recv()) {
                    event = next;
                }
                if this.update(cx, |w, cx| w.hear(id, event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    fn hear(&mut self, id: u64, event: Event, cx: &mut Context<Self>) {
        cx.notify();
        let Some(k) = self.asks.iter().position(|a| a.id == id) else { return };
        let document = self.editor.blocks().to_vec();
        let a = &mut self.asks[k];
        match event {
            Event::Missing => a.state = State::Missing,
            Event::Asking { check, open } => a.state = State::Allowing { check, open },
            Event::Begun(_) => a.state = State::Working(0),
            Event::Text(text) => {
                a.state = State::Working(words::length(&text));
                let Answer::Blocks(mut new) = answer(&text, false, &document, &a.old, &a.wish) else { return };
                let blank = a.is_blank();
                // A line that is still being written cannot be told from the old one yet.
                if !blank && !text.ends_with('\n') {
                    new.pop();
                }
                if !new.is_empty() {
                    let new = soak(&a.old, &new, true);
                    self.write(k, new, cx);
                }
            }
            Event::Done(text) => match answer(&text, true, &document, &a.old, &a.wish) {
                Answer::Note(note) => {
                    let old = a.old.clone();
                    self.write(k, old, cx);
                    self.asks[k].state = State::Told(note);
                }
                Answer::Blocks(new) => {
                    let new = soak(&a.old, &new, false);
                    let same = new.len() == a.old.len() && new.iter().zip(&a.old).all(|(a, b)| Arc::ptr_eq(a, b));
                    if new.is_empty() || same {
                        a.state = State::Told(words::nothing_to_change().to_owned());
                    } else if self.write(k, new, cx) {
                        self.asks.remove(k);
                    }
                }
            },
            Event::Failed(t) if t.why == Why::Stopped => {
                self.asks.remove(k);
            }
            Event::Failed(t) => {
                eprintln!("iceoff: the AI did not answer: {}", t.said);
                // Half an answer is none: what stood there comes back.
                let old = a.old.clone();
                self.write(k, old, cx);
                self.asks[k].state = State::Failed(t.why);
            }
        }
    }

    /// Puts what the AI has written so far where its passage is. False if the person has changed the passage meanwhile: then theirs stays.
    fn write(&mut self, k: usize, new: Vec<Arc<Block>>, cx: &mut Context<Self>) -> bool {
        let a = &mut self.asks[k];
        let Some(place) = a.place(self.editor.blocks()) else {
            if let Some(owl) = a.owl.take() {
                owl.stop();
            }
            a.state = State::Told(words::you_changed_it().to_owned());
            return false;
        };
        if new.len() == a.now.len() && new.iter().zip(&a.now).all(|(a, b)| Arc::ptr_eq(a, b) || a == b) {
            return true;
        }
        let since = Instant::now();
        self.fresh.retain(|f| f.since.elapsed().as_secs_f32() < 3.);
        for (i, block) in new.iter().enumerate().filter(|(_, b)| !a.now.iter().any(|n| Arc::ptr_eq(n, b))) {
            // Of a line that only grew, what was there stays as it is.
            let was = a.now.get(i).filter(|w| block.words(0).text().starts_with(w.words(0).text()));
            let had = was.and_then(|w| self.fresh.iter().find(|f| Arc::ptr_eq(&f.block, w)));
            let fresh = match (was, had) {
                (Some(_), Some(f)) if f.since.elapsed().as_secs_f32() < 0.25 => Fresh { block: block.clone(), from: f.from, since: f.since },
                (Some(w), _) => Fresh { block: block.clone(), from: w.words(0).text().chars().count(), since },
                _ => Fresh { block: block.clone(), from: 0, since },
            };
            self.fresh.push(fresh);
        }
        a.now.clone_from(&new);
        let group = a.group;
        self.editor.exchange(place, new, group);
        cx.emit(crate::writer::Told::Changed);
        true
    }

    /// Puts a note away; if the AI is at work on it, it stops and what stood there comes back.
    pub fn leave(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(k) = self.asks.iter().position(|a| a.id == id) else { return };
        if self.asks[k].is_working() {
            let old = self.asks[k].old.clone();
            self.write(k, old, cx);
        }
        let a = self.asks.remove(k);
        if let Some(owl) = a.owl {
            owl.stop();
        }
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    /// Asks the same once more, or lets the person word it anew.
    pub fn again(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.asks.iter_mut().find(|a| a.id == id) else { return };
        a.state = State::Wishing;
        let field = a.field.clone();
        window.focus(&field.focus_handle(cx), cx);
        cx.notify();
    }

    /// The person is content: the ink dries.
    pub fn dry(&mut self, blocks: Range<usize>, cx: &mut Context<Self>) {
        self.drying.push((self.editor.blocks()[blocks].to_vec(), Instant::now()));
        cx.notify();
    }

    /// What a stretch of wet ink leaves out that must not go unseen, in words.
    pub fn loss(&self, blocks: &Range<usize>) -> Option<String> {
        let mut known = self.losses.borrow_mut();
        if known.0 != self.editor.version() {
            let doc = self.editor.blocks();
            let counted = |r: &Range<usize>| doc[r.clone()].iter().all(|b| self.counted.iter().any(|c| Arc::ptr_eq(b, c)));
            let all = self.editor.wet().into_iter().filter(|r| !counted(r)).map(|r| (r.clone(), iceoff_doc::loss(doc, r)));
            *known = (self.editor.version(), all.filter(|(_, l)| !l.is_empty()).map(|(r, l)| (r, crate::words::loss(&l))).collect());
        }
        known.1.iter().find(|k| k.0 == *blocks).map(|k| k.1.clone())
    }

    /// The totals of a table that were right and no longer are.
    pub fn off(&self, block: usize) -> Vec<Off> {
        let mut known = self.offs.borrow_mut();
        let (version, sums, all) = &mut *known;
        if *version != self.editor.version() {
            *version = self.editor.version();
            let tables = || self.editor.blocks().iter().enumerate().filter_map(|(i, b)| Some((i, b.as_table()?)));
            tables().for_each(|(_, t)| sums.learn(t));
            *all = tables().map(|(i, t)| (i, sums.off(t))).filter(|(_, o)| !o.is_empty()).collect();
        }
        all.iter().find(|o| o.0 == block).map(|o| o.1.clone()).unwrap_or_default()
    }

    /// Puts the totals of a table right.
    pub fn add_up(&mut self, block: usize, cx: &mut Context<Self>) {
        let off = self.off(block);
        let Some(t) = self.editor.blocks().get(block).and_then(|b| b.as_table()).filter(|_| !off.is_empty()) else { return };
        let right = Arc::new(Block::Table(iceoff_doc::mended(t, &off)));
        for new in off.iter().filter_map(|o| Echo::of(t, o)) {
            // One that goes on from there still stands in the text as it was at first.
            match self.echoes.iter_mut().find(|e| e.is == new.was) {
                Some(e) => e.is = new.is,
                None => self.echoes.push(new),
            }
        }
        let group = self.editor.new_group();
        self.editor.exchange(block..block + 1, vec![right], group);
        let places: Vec<_> = self.echoes.iter().map(|e| (e, e.places(self.editor.blocks()).len())).filter(|e| e.1 > 0).collect();
        if let Some((e, _)) = places.first() {
            let count = places.iter().map(|p| p.1).sum();
            cx.emit(crate::writer::Told::Did(words::still_told(&e.was, count, places.len())));
        }
        cx.emit(crate::writer::Told::Changed);
        cx.notify();
    }

    /// Tells the new total in a paragraph too.
    pub fn tell_total(&mut self, block: usize, echo: &Echo, cx: &mut Context<Self>) {
        let mut places = echo.places(self.editor.blocks());
        places.retain(|p| p.0 == block);
        let Some(mut now) = self.editor.blocks().get(block).map(|b| (**b).clone()).filter(|_| !places.is_empty()) else { return };
        for (_, range) in places.into_iter().rev() {
            let words = now.words_mut(0);
            let look = words.look_at(range.end);
            words.splice(range, &Rich::with(&echo.is, look));
        }
        let group = self.editor.new_group();
        self.editor.exchange(block..block + 1, vec![Arc::new(now)], group);
        cx.emit(crate::writer::Told::Changed);
        cx.notify();
    }

    /// The person is content with everything. What leaves out a figure, a date or a name waits for a look of its own.
    pub fn dry_all(&mut self, cx: &mut Context<Self>) {
        let (careful, plain): (Vec<_>, Vec<_>) = self.editor.wet().into_iter().partition(|r| self.is_careful(r));
        let more = plain.is_empty();
        let since = Instant::now();
        self.drying.extend(plain.into_iter().map(|r| (self.editor.blocks()[r].to_vec(), since)));
        cx.notify();
        // The next one down, and from the last back to the first.
        let past = self.scroll + self.frame.high() * 0.25;
        let tops: Vec<f32> = careful.iter().map(|r| self.sheet.rows[r.start].top).collect();
        if let Some(top) = tops.iter().find(|t| more && **t > past).or(tops.first()) {
            self.scroll_to(top - self.frame.high() * 0.2, true, cx);
            if !more {
                cx.emit(crate::writer::Told::Did(crate::words::look_first(careful.len())));
            }
        }
    }

    /// Whether a change is one to look at before it is kept.
    fn is_careful(&self, blocks: &Range<usize>) -> bool {
        self.loss(blocks).is_some() || blocks.clone().any(|b| !self.off(b).is_empty())
    }

    /// How many places have wet ink, and in how many of them something is left out.
    /// The AI is writing right now.
    pub fn is_asking(&self) -> bool {
        self.asks.iter().any(|a| matches!(a.state, State::Working(_)))
    }

    pub fn wet_places(&self) -> (usize, usize) {
        let wet = self.editor.wet();
        (wet.len(), wet.iter().filter(|r| self.is_careful(r)).count())
    }

    /// Ink that has had its time is dry.
    pub fn dry_out(&mut self, cx: &mut Context<Self>) {
        let mut places: Vec<Range<usize>> = vec![];
        while let Some(k) = self.drying.iter().position(|d| d.1.elapsed().as_secs_f32() > DRYING) {
            let (these, _) = self.drying.remove(k);
            places.extend(find(self.editor.blocks(), &these).filter(|p| places.iter().all(|o| o.end <= p.start || p.end <= o.start)));
        }
        if !places.is_empty() {
            self.editor.dry_all(places);
            cx.emit(crate::writer::Told::Changed);
        }
    }

    /// How far a block has dried, from 0 to 1, if it is drying.
    pub fn dried(&self, block: &Arc<Block>) -> f32 {
        let of =
            |(these, since): &(Vec<Arc<Block>>, Instant)| these.iter().any(|b| Arc::ptr_eq(b, block)).then(|| since.elapsed().as_secs_f32() / DRYING);
        self.drying.iter().find_map(of).unwrap_or(0.).min(1.)
    }

    /// Whether something about the ink is moving.
    pub fn is_ink_moving(&self) -> bool {
        !self.drying.is_empty()
            || self.fresh.iter().any(|f| f.since.elapsed().as_secs_f32() < 2.5)
            || self.asks.iter().any(|a| matches!(a.state, State::Working(_) | State::Missing | State::Allowing { .. }))
    }

    pub fn unwet(&mut self, blocks: Range<usize>, cx: &mut Context<Self>) {
        self.editor.unwet(blocks);
        cx.emit(crate::writer::Told::Changed);
        cx.notify();
    }
}

/// How long ink takes to dry.
const DRYING: f32 = 0.7;

/// How wide a note is.
pub const NOTE: f32 = 226.;

pub fn token() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("anyowl.token")
}
