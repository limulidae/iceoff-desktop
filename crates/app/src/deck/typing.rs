//! Writing on a page: the caret in the words of a shape or a cell, and what the keys and the input methods do to them.

use std::ops::Range;
use std::sync::Arc;

use gpui::{Bounds, ClipboardItem, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use iceoff_doc::Trait;
use iceoff_slides::{Affine, Align, Anchor, Body, Dot, Fit, Look, Para, Place, Role, Spot, TURN, Table, Thing, What};

use super::drawn::{SOURCE, Stale, source};
use super::scene::{self, Target, Wording};
use super::stage::{Act, Kind, Stage, thing_mut};
use crate::writer::{Do, Way};

#[derive(Clone, Debug)]
pub struct Typing {
    pub target: Target,
    pub anchor: Spot,
    pub head: Spot,
    /// What an input method is still making: the paragraph, and where in it.
    pub making: Option<(usize, Range<usize>)>,
    /// Where on the line the caret wants to be, going up and down.
    x: Option<f32>,
    /// Something was written since the caret came here.
    pub is_new: bool,
    /// How the next letters will look, if that was said before they were written.
    look: Option<Arc<Look>>,
}

impl Typing {
    pub fn at(target: Target, spot: Spot) -> Self {
        Self { anchor: spot, head: spot, is_new: false, look: None, making: None, target, x: None }
    }

    pub fn range(&self) -> Range<Spot> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn go(&mut self, to: Spot, keep: bool) {
        self.head = to;
        if !keep {
            self.anchor = to;
        }
        self.look = None;
    }
}

pub fn has(l: &Look, t: Trait) -> bool {
    match t {
        Trait::Bold => l.bold,
        Trait::Italic => l.italic,
        Trait::Underline => l.under,
        Trait::Strike => l.strike,
    }
    .unwrap_or(false)
}

pub fn set(l: &mut Look, t: Trait, on: bool) {
    *match t {
        Trait::Bold => &mut l.bold,
        Trait::Italic => &mut l.italic,
        Trait::Underline => &mut l.under,
        Trait::Strike => &mut l.strike,
    } = Some(on);
}

fn units(text: &str, r: &Range<usize>) -> Range<usize> {
    let of = |to: usize| text[..to.min(text.len())].encode_utf16().count();
    of(r.start)..of(r.end)
}

fn bytes(text: &str, unit: usize) -> usize {
    let mut left = unit;
    for (i, c) in text.char_indices() {
        if left < c.len_utf16() {
            return i;
        }
        left -= c.len_utf16();
    }
    text.len()
}

impl Stage {
    pub fn body_at(&self, target: &Target) -> Option<&Body> {
        if target.path == [SOURCE] {
            return self.now()?.source.as_ref().map(|s| &s.body);
        }
        let seen = scene::find(self.now()?, &target.path, Affine::default())?;
        match (&seen.thing.what, target.cell) {
            (What::Shape(s), None) => s.body.as_ref(),
            (What::Table(t), Some((i, k))) => Some(&t.rows.get(i)?.cells.get(k)?.body),
            _ => None,
        }
    }

    pub fn body(&self) -> Option<&Body> {
        self.body_at(&self.typing.as_ref()?.target)
    }

    /// The words the caret is in, and the place in them that is asked for.
    pub fn wording<'a>(&'a self, brush: &super::paint::Brush, window: &Window) -> Option<Wording<'a>> {
        self.seated(brush, self.typing.as_ref()?.head, window).map(|s| s.0)
    }

    /// Whether somebody writes in this already.
    pub fn is_in(&self, target: &Target) -> bool {
        self.typing.as_ref().is_some_and(|t| t.target == *target)
            || self.writes_source() && target.path.len() == 1 && self.is_of_source(target.path[0])
    }

    /// Changes the words somebody is in.
    fn edit(&mut self, kind: Kind, cx: &mut Context<Self>, f: impl FnOnce(&mut Body)) {
        let Some(target) = self.typing.as_ref().map(|t| t.target.clone()) else { return };
        if let Some(t) = &mut self.typing {
            t.is_new = true;
        }
        if target.path == [SOURCE] {
            self.stale = self.stale.or(Some(Stale::Same));
        }
        self.change(kind, cx, |p| {
            if target.path == [SOURCE] {
                if let Some(s) = &mut p.source {
                    f(&mut Arc::make_mut(s).body);
                }
                return;
            }
            let Some(t) = thing_mut(p, &target.path) else { return };
            match (&mut t.what, target.cell) {
                (What::Shape(s), None) => {
                    if let Some(b) = &mut s.body {
                        f(b);
                    }
                }
                (What::Table(t), Some((i, k))) => f(&mut Arc::make_mut(&mut Arc::make_mut(t).rows[i].cells[k]).body),
                _ => {}
            }
        });
    }

    fn letters(&self) -> Kind {
        self.typing.as_ref().map_or(Kind::One, |t| Kind::Letters(t.target.clone(), t.head.para))
    }

    /// Begins to write somewhere: where the mouse is, or after the last letter.
    pub fn write_in(&mut self, target: Target, at: Option<Point<Pixels>>, window: &Window, cx: &mut Context<Self>) {
        self.freshen(window);
        let target = self.meant(target);
        if target.path.len() == 1 && self.is_of_source(target.path[0]) {
            let id = target.path[0];
            let Some(p) = self.now().and_then(|p| p.thing(id)).and_then(|t| t.part.clone()) else { return };
            if !self.writes_source() {
                self.quit_words(cx);
                self.freshen(window);
            }
            self.typing = Some(Typing::at(source(), Spot::new(p.para, p.range.end)));
            self.picked.clear();
            self.on_strip = false;
            if let Some(p) = at {
                self.place_caret(p, 1, false, window, cx);
            }
            return cx.notify();
        }
        let mut target = target;
        let Some(seen) = self.now().and_then(|p| scene::find(p, &target.path, Affine::default())) else { return };
        if matches!(seen.thing.what, What::Table(_)) {
            target.cell = target.cell.or(Some((0, 0)));
        }
        let Some(end) = self.body_at(&target).map(Body::end) else { return };
        if !self.is_in(&target) {
            self.quit_words(cx);
            self.freshen(window);
        }
        self.typing = Some(Typing::at(target, end));
        self.picked.clear();
        self.on_strip = false;
        if let Some(p) = at {
            self.place_caret(p, 1, false, window, cx);
        }
        cx.notify();
    }

    fn spot_at(&self, p: Point<Pixels>, window: &Window) -> Option<Spot> {
        let brush = self.brush(window)?;
        if self.writes_source() {
            let id = self.nearest(p)?;
            let w = scene::wording(&brush, self.now()?, &Target { cell: None, path: vec![id] }, self.to(), window)?;
            let (x, y) = w.by.back().at(p.x.into(), p.y.into());
            let s = Some(w.text.place(x, y)).filter(|s| w.body.is_in(*s))?;
            return Some(self.in_source(id, s));
        }
        let w = scene::wording(&brush, self.now()?, &self.typing.as_ref()?.target, self.to(), window)?;
        let (x, y) = w.by.back().at(p.x.into(), p.y.into());
        Some(w.text.place(x, y)).filter(|s| w.body.is_in(*s))
    }

    pub fn place_caret(&mut self, p: Point<Pixels>, clicks: usize, keep: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(at) = self.spot_at(p, window) else { return };
        let range = match (clicks, self.body()) {
            (2, Some(b)) => Some(b.word(at)),
            (n, Some(b)) if n > 2 => Some(Spot::new(at.para, 0)..Spot::new(at.para, b.paras[at.para].text.len())),
            _ => None,
        };
        let Some(t) = &mut self.typing else { return };
        t.x = None;
        match range {
            Some(r) => (t.anchor, t.head, t.look) = (r.start, r.end, None),
            None => t.go(at, keep),
        }
        cx.notify();
    }

    /// What an input method was making stays as it is.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = &mut self.typing
            && t.making.take().is_some()
        {
            cx.emit(super::stage::Told::Changed);
        }
    }

    /// From the words to the thing they are in.
    pub fn leave_words(&mut self, cx: &mut Context<Self>) {
        self.settle(cx);
        if self.writes_source() {
            // The card somebody was in is chosen now, as any other box would be.
            if let (Some(b), Some(t)) = (self.body(), &self.typing)
                && !b.paras[t.head.para].text.trim().is_empty()
            {
                let nth = b.paras[..t.head.para].iter().filter(|p| !p.text.trim().is_empty()).count();
                self.then_pick = Some(nth);
            }
            return self.quit_words(cx);
        }
        if let Some(t) = self.typing.clone() {
            self.quit_words(cx);
            let id = t.target.path[0];
            // A box nobody wrote anything in is of no use to anybody.
            let is_left = self.now().and_then(|p| p.thing(id)).is_some_and(|t| {
                t.holder.is_none()
                    && matches!(&t.what, What::Shape(s) if s.is_text && !s.line.is_seen() && s.body.as_ref().is_some_and(Body::is_empty))
            });
            if is_left {
                self.change(Kind::One, cx, |p| p.things.retain(|t| t.id != id));
            } else if self.now().is_some_and(|p| p.thing(id).is_some()) {
                self.picked = vec![id];
            }
            cx.notify();
        }
    }

    pub fn go_in_words(&mut self, way: Way, keep: bool, window: &Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.freshen(window);
        let Some((range, head, wish)) = self.typing.as_ref().map(|t| (t.range(), t.head, t.x)) else { return };
        let Some(b) = self.body() else { return };
        let is_caret = range.start == range.end;
        let mut wanted = None;
        let to = match way {
            Way::Left if !keep && !is_caret => range.start,
            Way::Right if !keep && !is_caret => range.end,
            Way::Left => b.before(head).unwrap_or(head),
            Way::Right => b.after(head).unwrap_or(head),
            Way::WordLeft => b.word_before(head).unwrap_or(head),
            Way::WordRight => b.word_after(head).unwrap_or(head),
            Way::ParaStart if head.at > 0 => Spot::new(head.para, 0),
            Way::ParaStart => Spot::new(head.para.saturating_sub(1), 0),
            Way::ParaEnd if head.at < b.paras[head.para].text.len() => Spot::new(head.para, b.paras[head.para].text.len()),
            Way::ParaEnd => {
                let p = (head.para + 1).min(b.paras.len() - 1);
                Spot::new(p, b.paras[p].text.len())
            }
            Way::Start | Way::PageUp => Spot::default(),
            Way::End | Way::PageDown => b.end(),
            Way::Up | Way::Down | Way::LineStart | Way::LineEnd => {
                let (Some(brush), Some(page)) = (self.brush(window), self.now()) else { return };
                let Some((w, own)) = self.seated(&brush, head, window) else { return };
                let seat = self.seat().unwrap_or(0);
                match way {
                    Way::LineStart => self.in_source(seat, w.text.end(own, false)),
                    Way::LineEnd => {
                        let end = self.in_source(seat, w.text.end(own, true));
                        // A number shown apart from the words before it is still the end of what is written.
                        let is_whole =
                            self.now().and_then(|p| p.thing(seat)).and_then(|t| t.part.as_ref()).is_some_and(|p| !p.twice && p.range.end == end.at);
                        let after = b.paras.get(end.para).and_then(|p| Some((p, p.text.get(end.at..)?)));
                        match after {
                            Some((p, rest))
                                if is_whole
                                    && rest.starts_with(' ')
                                    && rest.trim_start().starts_with(|c: char| c.is_ascii_digit() || "$+NUH€£¥".contains(c)) =>
                            {
                                Spot::new(end.para, p.text.len())
                            }
                            _ => end,
                        }
                    }
                    _ => {
                        let by = if way == Way::Up { -1 } else { 1 };
                        if self.writes_source() {
                            // From box to box, as they lie on the page.
                            let (cx, cy, high) = w.text.caret(own);
                            if let Some(s) = w.text.step(own, by, cx) {
                                self.in_source(seat, s)
                            } else {
                                let at = w.by.then(self.to().back()).at(cx, if by < 0 { cy } else { cy + high });
                                let Some(next) = self.next_seat(by > 0, at) else { return };
                                let Some(n) = scene::wording(&brush, page, &Target { cell: None, path: vec![next] }, self.to(), window) else {
                                    return;
                                };
                                let p = self.to().at(at.0, at.1);
                                let (x, _) = n.by.back().at(p.0, p.1);
                                self.in_source(next, n.text.place(x, if by > 0 { 0. } else { 1e5 }))
                            }
                        } else {
                            let x = wish.unwrap_or_else(|| w.text.caret(own).0);
                            wanted = Some(x);
                            w.text.step(own, by, x).unwrap_or(if by < 0 { Spot::default() } else { w.body.end() })
                        }
                    }
                }
            }
        };
        if let Some(t) = &mut self.typing {
            t.go(to, keep);
            t.x = wanted;
        }
        cx.notify();
    }

    pub fn put_letters(&mut self, range: &Range<Spot>, text: &str, kind: Kind, cx: &mut Context<Self>) {
        let look = self.typing.as_ref().and_then(|t| t.look.clone());
        let mut end = range.start;
        self.edit(kind, cx, |b| {
            // Words that are written into a place for the first time look as that place says.
            end = b.write(range, text, look.as_ref());
        });
        if let Some(t) = &mut self.typing {
            (t.anchor, t.head, t.x) = (end, end, None);
            t.look = look.filter(|_| text.is_empty());
        }
    }

    pub fn type_text(&mut self, text: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(range) = self.typing.as_ref().map(Typing::range) else { return };
        self.put_letters(&range, text, Kind::One, cx);
        self.fit(window, cx);
    }

    fn is_point(b: &Body, p: &Para) -> bool {
        !matches!(b.set_of(p).dot, None | Some(Dot::None))
    }

    pub fn act_in_words(&mut self, what: &Do, window: &Window, cx: &mut Context<Self>) {
        self.settle(cx);
        let Some((range, target)) = self.typing.as_ref().map(|t| (t.range(), t.target.clone())) else { return };
        let is_caret = range.start == range.end;
        if self.act_in_source(what, cx) {
            return;
        }
        // A title is one line: after it comes what stands under it.
        let went = match what {
            Do::Enter if is_caret && self.body().is_some_and(|b| b.end() == range.start) => self.next_place(false, true, cx),
            Do::Tab | Do::TabBack => self.next_place(*what == Do::TabBack, false, cx),
            _ => false,
        };
        if went {
            return;
        }
        let Some(b) = self.body() else { return };
        let p = b.paras[range.start.para].clone();
        let is_point = !self.writes_source() && Self::is_point(b, &p);
        match *what {
            Do::Enter if is_point && is_caret && p.text.is_empty() => {
                // An empty point goes one step back, and then is none any more.
                self.edit(Kind::One, cx, |b| {
                    b.set(range.start.para..range.start.para + 1, &|p| {
                        if p.level > 0 { step(p, -1) } else { super::stage::points(p, super::stage::Points::None) }
                    });
                });
            }
            Do::Enter => self.put_letters(&range, "\n", self.letters(), cx),
            Do::EnterBack => self.put_letters(&range, &TURN.to_string(), self.letters(), cx),
            Do::Tab | Do::TabBack if target.cell.is_some() => return self.next_cell(*what == Do::TabBack, cx),
            Do::Tab if is_caret && !(is_point && range.start.at == 0) => self.put_letters(&range, "\t", self.letters(), cx),
            Do::Tab | Do::TabBack => {
                let by = if *what == Do::Tab { 1 } else { -1 };
                self.edit(Kind::One, cx, |b| b.set(range.start.para..range.end.para + 1, &|p| step(p, by)));
            }
            Do::Erase { forward: false, .. } if is_caret && range.start.at == 0 && is_point => {
                self.edit(Kind::One, cx, |b| b.set(range.start.para..range.start.para + 1, &|p| super::stage::points(p, super::stage::Points::None)));
            }
            Do::Erase { forward, word } => {
                let far = match (forward, word) {
                    _ if !is_caret => None,
                    (false, false) => b.before(range.start),
                    (false, true) => b.word_before(range.start),
                    (true, false) => b.after(range.end),
                    (true, true) => b.word_after(range.end),
                };
                let range = match far {
                    Some(f) => f.min(range.start)..f.max(range.end),
                    None => range,
                };
                if range.start == range.end {
                    return;
                }
                self.put_letters(&range, "", self.letters(), cx);
            }
            Do::EraseLine => {
                let from = Spot::new(range.start.para, 0);
                self.put_letters(&(from..range.end), "", Kind::One, cx);
            }
            Do::Leave => return self.leave_words(cx),
            Do::SelectAll => {
                let end = b.end();
                if let Some(t) = &mut self.typing {
                    (t.anchor, t.head, t.look) = (Spot::default(), end, None);
                }
                return cx.notify();
            }
            Do::Turn(t) => {
                let on = !self.look().is_some_and(|l| has(&l, t));
                self.dress("turn", cx, &|l| set(l, t, on));
            }
            _ => return,
        }
        self.fit(window, cx);
    }

    /// How the letters look that are chosen, or that would come next.
    pub fn look(&self) -> Option<Look> {
        if let Some(t) = &self.typing {
            let (b, r) = (self.body()?, t.range());
            let p = &b.paras[r.start.para];
            let own =
                t.look.clone().unwrap_or_else(|| p.look_at(if r.start < r.end && r.start.at < p.text.len() { r.start.at + 1 } else { r.start.at }));
            return Some(b.look_of(p, &own));
        }
        let mut found = None;
        for t in self.now()?.things.iter().filter(|t| self.picked.contains(&t.id)) {
            t.each(&mut |t| {
                let b = match &t.what {
                    What::Shape(s) => s.body.as_ref(),
                    What::Table(t) => t.rows.first().and_then(|r| r.cells.first()).map(|c| &c.body),
                    _ => None,
                };
                if let Some(b) = b.filter(|_| found.is_none()) {
                    found = Some(b.look_of(&b.paras[0], &b.paras[0].look_at(0)));
                }
            });
        }
        found
    }

    /// How the paragraph is set the caret is in, or the first of what is chosen.
    pub fn set(&self) -> Option<iceoff_slides::Set> {
        if let Some(t) = &self.typing {
            let b = self.body()?;
            return Some(b.set_of(&b.paras[t.range().start.para]));
        }
        let mut found = None;
        for t in self.now()?.things.iter().filter(|t| self.picked.contains(&t.id)) {
            t.each(&mut |t| {
                if let Some(b) = t.body().filter(|_| found.is_none()) {
                    found = Some(b.set_of(&b.paras[0]));
                }
            });
        }
        found
    }

    pub fn dress_words(&mut self, name: &'static str, cx: &mut Context<Self>, f: &dyn Fn(&mut Look)) {
        let Some(range) = self.typing.as_ref().map(Typing::range) else { return };
        if range.start == range.end {
            let Some(b) = self.body() else { return };
            let p = &b.paras[range.start.para];
            if !p.text.is_empty() {
                // What is written next will look like this.
                let mut l = self.typing.as_ref().and_then(|t| t.look.clone()).map_or_else(|| (*p.look_at(range.start.at)).clone(), |l| (*l).clone());
                f(&mut l);
                if let Some(t) = &mut self.typing {
                    t.look = Some(Arc::new(l));
                }
                return cx.notify();
            }
        }
        let path = self.typing.as_ref().map(|t| t.target.path.clone()).unwrap_or_default();
        self.edit(Kind::Dress(path, name), cx, |b| b.dress(&range, f));
    }

    pub fn set_words(&mut self, name: &'static str, cx: &mut Context<Self>, f: &dyn Fn(&mut Para)) {
        let Some(t) = &self.typing else { return };
        let (range, path) = (t.range(), t.target.path.clone());
        self.edit(Kind::Dress(path, name), cx, |b| b.set(range.start.para..range.end.para + 1, f));
    }

    pub fn copy_words(&mut self, cut: bool, cx: &mut Context<Self>) {
        let Some(range) = self.typing.as_ref().map(Typing::range).filter(|r| r.start < r.end) else { return };
        let Some(b) = self.body() else { return };
        let text = b.cut(&range).iter().map(|p| p.text.replace(TURN, "\n")).collect::<Vec<_>>().join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if cut {
            self.put_letters(&range, "", Kind::One, cx);
        }
    }

    /// After every letter: a box grows with its words, and where they have to fit they get smaller or larger again.
    pub fn fit(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.writes_source() {
            return cx.notify();
        }
        let Some(target) = self.typing.as_ref().map(|t| t.target.clone()) else { return };
        let n = self.page;
        let Some(fit) = self.body().map(|b| b.room.fit) else { return };
        if target.cell.is_some() {
            let high = self.brush(window).and_then(|b| {
                let seen = scene::find(self.now()?, &target.path, Affine::default())?;
                let What::Table(t) = &seen.thing.what else { return None };
                b.grid(t, window).1.last().copied()
            });
            if let (Some(h), [id]) = (high, target.path.as_slice()) {
                let page = Arc::make_mut(&mut self.deck.pages[n]);
                page.things.iter_mut().filter(|t| t.id == *id).for_each(|t| Arc::make_mut(t).at.h = h);
            }
            return;
        }
        let body_of = |s: &mut Self, f: &dyn Fn(&mut Body)| {
            if let Some(What::Shape(s)) = thing_mut(Arc::make_mut(&mut s.deck.pages[n]), &target.path).map(|t| &mut t.what) {
                s.body.iter_mut().for_each(f);
            }
        };
        if matches!(fit, Fit::Shrink(..)) {
            body_of(self, &|b| b.room.fit = Fit::Shrink(1., 0.));
            let found = self.brush(window).and_then(|b| self.wording(&b, window).map(|w| (w.text.scale, w.text.less)));
            if let Some((scale, less)) = found {
                body_of(self, &|b| b.room.fit = Fit::Shrink(scale, less));
            }
        }
        if fit == Fit::Grow && target.path.len() == 1 {
            let grown = self.brush(window).and_then(|b| {
                let seen = scene::find(self.now()?, &target.path, Affine::default())?;
                let w = self.wording(&b, window)?;
                let high = super::paint::grown(w.body, &w.text)?;
                let [_, _, rw, rh] = scene::room(seen.thing, seen.at);
                let pad = w.body.room.pad;
                let wide = if w.body.room.wraps { seen.at.w } else { w.text.wide + pad[0] + pad[2] + seen.at.w - rw };
                let align = w.body.set_of(&w.body.paras[0]).align.unwrap_or_default();
                Some((seen.at, wide, high + seen.at.h - rh, w.body.room.anchor, align))
            });
            if let Some((at, w, h, anchor, align)) = grown.filter(|g| (g.0.h - g.2).abs() > 0.05 || (g.0.w - g.1).abs() > 0.05) {
                let (dw, dh) = (w - at.w, h - at.h);
                // The side the words stand at stays where it is, also when the box is turned.
                let x = match align {
                    Align::Middle => 0.,
                    Align::Right => -dw / 2.,
                    _ => dw / 2.,
                };
                let y = match anchor {
                    Anchor::Top => dh / 2.,
                    Anchor::Middle => 0.,
                    Anchor::Bottom => -dh / 2.,
                };
                let (x, y) = Affine::turned(at.turn).at(x, y);
                let (mx, my) = (at.middle().0 + x, at.middle().1 + y);
                if let Some(t) = thing_mut(Arc::make_mut(&mut self.deck.pages[n]), &target.path) {
                    (t.at, t.follows) = (Place { h, w, x: mx - w / 2., y: my - h / 2., ..at }, false);
                }
            }
        }
        cx.notify();
    }

    /// From a title or a subtitle to the next place with words. False if there is none, or if this is no title.
    fn next_place(&mut self, back: bool, only_empty: bool, cx: &mut Context<Self>) -> bool {
        let Some([id]) = self.typing.as_ref().map(|t| t.target.path.as_slice()) else { return false };
        let Some(p) = self.now() else { return false };
        let is_head = |t: &Thing| t.holder.is_some_and(|h| h.role.is_title() || h.role == Role::Subtitle);
        if !p.thing(*id).is_some_and(|t| is_head(t)) {
            return false;
        }
        let all: Vec<&Arc<Thing>> = p.things.iter().filter(|t| t.holder.is_some_and(|h| !h.role.is_foot()) && t.body().is_some()).collect();
        let Some(now) = all.iter().position(|t| t.id == *id) else { return false };
        let to = if back { now.checked_sub(1) } else { Some(now + 1) }.and_then(|n| all.get(n)).filter(|t| !only_empty || t.is_waiting());
        let Some((to, end)) = to.and_then(|t| Some((t.id, t.body()?.end()))) else { return false };
        self.settle(cx);
        self.quit_words(cx);
        let to = Target { cell: None, path: vec![to] };
        self.typing = Some(if self.is_of_source(to.path[0]) { Typing::at(source(), Spot::default()) } else { Typing::at(to, end) });
        cx.notify();
        true
    }

    // Tables

    fn table(&self) -> Option<(&Table, Vec<u32>)> {
        let (path, one) = match &self.typing {
            Some(t) => (t.target.path.clone(), scene::find(self.now()?, &t.target.path, Affine::default())?.thing),
            None => (vec![self.one()?.id], &**self.one()?),
        };
        if let What::Table(t) = &one.what { Some((t, path)) } else { None }
    }

    pub fn is_table(&self) -> bool {
        self.table().is_some()
    }

    fn next_cell(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some((t, path)) = self.table() else { return };
        let Some((i, k)) = self.typing.as_ref().and_then(|t| t.target.cell) else { return };
        let all: Vec<(usize, usize)> =
            (0..t.rows.len()).flat_map(|r| (0..t.columns.len()).map(move |c| (r, c))).filter(|(r, c)| t.seen(*r, *c) == (*r, *c)).collect();
        let now = all.iter().position(|a| *a == (i, k)).unwrap_or(0);
        let to = if back { now.checked_sub(1).map(|n| all[n]) } else { all.get(now + 1).copied() };
        let to = match to {
            Some(to) => to,
            None if back => return,
            None => {
                // After the last cell comes a new row.
                let rows = t.rows.len();
                self.table_act(&Act::AddRow, cx);
                (rows, 0)
            }
        };
        let target = Target { cell: Some(to), path };
        if let Some(end) = self.body_at(&target).map(Body::end) {
            self.typing = Some(Typing { anchor: Spot::default(), ..Typing::at(target, end) });
        }
        cx.notify();
    }

    pub fn table_act(&mut self, what: &Act, cx: &mut Context<Self>) {
        let cell = self.typing.as_ref().and_then(|t| t.target.cell);
        let Some((t, path)) = self.table() else { return };
        let (rows, columns) = (t.rows.len(), t.columns.len());
        let (i, k) = cell.unwrap_or((rows - 1, columns - 1));
        let is_last = matches!(what, Act::RemoveRow) && rows == 1 || matches!(what, Act::RemoveColumn) && columns == 1;
        if is_last {
            // Without its last row there is no table.
            let id = path[0];
            self.typing = None;
            return self.change(Kind::One, cx, |p| p.things.retain(|t| t.id != id));
        }
        self.change(Kind::One, cx, |p| {
            let Some(thing) = thing_mut(p, &path) else { return };
            let What::Table(t) = &mut thing.what else { return };
            let t = Arc::make_mut(t);
            match what {
                Act::AddRow => t.add_row(i + 1),
                Act::AddColumn => t.add_column(k + 1),
                Act::RemoveRow => t.remove_row(i),
                Act::RemoveColumn => t.remove_column(k),
                _ => {}
            }
            thing.at.w = t.columns.iter().sum();
            thing.at.h = t.rows.iter().map(|r| r.high).sum::<f32>().max(1.);
        });
        // The caret stays in a cell that is there.
        let size = self.table().map(|(t, _)| (t.rows.len(), t.columns.len()));
        if let (Some(t), Some((r, c))) = (&mut self.typing, size)
            && let Some((i, k)) = &mut t.target.cell
        {
            (*i, *k) = ((*i).min(r - 1), (*k).min(c - 1));
            (t.anchor, t.head) = (Spot::default(), Spot::default());
        }
    }

    fn para(&self) -> Option<(usize, &str)> {
        let n = self.typing.as_ref()?.head.para;
        Some((n, &self.body()?.paras.get(n)?.text))
    }

    /// What is to be exchanged: what an input method is making, what it asks for, or what is chosen.
    fn taken(&self, range: Option<Range<usize>>) -> Option<Range<Spot>> {
        let t = self.typing.as_ref()?;
        let (n, text) = self.para()?;
        if let Some((p, r)) = &t.making {
            return Some(Spot::new(*p, r.start)..Spot::new(*p, r.end));
        }
        match range {
            Some(r) => Some(Spot::new(n, bytes(text, r.start))..Spot::new(n, bytes(text, r.end.max(r.start)))),
            None => Some(t.range()),
        }
    }

    /// Where letters go that are typed while nobody is in any words.
    fn begin(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.typing.is_some() {
            return true;
        }
        let waits = |t: &&Arc<iceoff_slides::Thing>| t.is_waiting() && t.body().is_some() && !t.holder.is_some_and(|h| h.role.is_foot());
        let one = match self.picked.as_slice() {
            [id] => Some(*id),
            [] => self.now().and_then(|p| p.things.iter().find(waits)).map(|t| t.id),
            _ => None,
        };
        if let Some(id) = one {
            self.write_in(Target { cell: None, path: vec![id] }, None, window, cx);
        }
        self.typing.is_some()
    }
}

/// One step in, or out.
fn step(p: &mut Para, by: i8) {
    p.level = p.level.saturating_add_signed(by).min(8);
    // What was said for the step it was on doesn't hold for the next.
    if p.set.left.is_some() {
        let left = p.set.left.unwrap_or(0.) + 22. * f32::from(by);
        p.set.left = Some(left.max(0.));
    }
}

impl EntityInputHandler for Stage {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let (_, text) = self.para()?;
        let r = bytes(text, range.start)..bytes(text, range.end.max(range.start));
        adjusted.replace(units(text, &r));
        Some(text[r].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let Some((n, text)) = self.para() else { return Some(UTF16Selection { range: 0..0, reversed: false }) };
        let t = self.typing.as_ref()?;
        let r = t.range();
        let from = if r.start.para < n { 0 } else { r.start.at };
        let to = if r.end.para > n { text.len() } else { r.end.at };
        Some(UTF16Selection { range: units(text, &(from..to)), reversed: t.head < t.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let (_, text) = self.para()?;
        self.typing.as_ref()?.making.as_ref().map(|(_, r)| units(text, r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_none() && (text.is_empty() || !self.begin(window, cx)) {
            return;
        }
        let Some(taken) = self.taken(range) else { return };
        if let Some(t) = &mut self.typing {
            t.making = None;
        }
        let kind = self.letters();
        self.put_letters(&taken, &text.replace("\r\n", "\n").replace('\r', "\n"), kind, cx);
        self.fit(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.typing.is_none() && (text.is_empty() || !self.begin(window, cx)) {
            return;
        }
        let Some(taken) = self.taken(range) else { return };
        let text = text.replace(['\n', '\r'], " ");
        let made = (taken.start.para, taken.start.at..taken.start.at + text.len());
        if let Some(t) = &mut self.typing {
            t.making = Some(made.clone());
        }
        let kind = self.letters();
        self.put_letters(&taken, &text, kind, cx);
        if let Some(t) = &mut self.typing {
            let to = Spot::new(made.0, made.1.start + selected.map_or(text.len(), |s| bytes(&text, s.end)));
            (t.anchor, t.head) = (to, to);
            t.making = (!text.is_empty()).then_some(made);
        }
        self.fit(window, cx);
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let (n, text) = self.para()?;
        let at = Spot::new(n, bytes(text, range.start));
        let brush = self.brush(window)?;
        let (w, at) = self.seated(&brush, at, window)?;
        let (x, y, h) = w.text.caret(at);
        Some(super::paint::bounds(w.by, Place::new(x, y, 1., h)))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let s = self.spot_at(at, window)?;
        let (n, text) = self.para()?;
        (s.para == n).then(|| units(text, &(s.at..s.at)).start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_counted_as_input_methods_count_them() {
        let text = "字a😀b";
        assert_eq!(units(text, &(3..8)), 1..4);
        assert_eq!([0, 1, 2, 4, 5, 9].map(|u| bytes(text, u)), [0, 3, 4, 8, 9, 9]);
    }
}
