//! How pages follow each other when they are shown, and whether their points come one by one.

use std::sync::Arc;

use gpui::Context;
use iceoff_slides::{Come, Cue, Page, Role, Thing, What};

use super::drawn::point_of;
use super::stage::{Kind, Stage};

/// Which press brings which point: those of a drawing with all that is drawn for them, or the points of a page that is only written.
pub fn by_points(page: &Page) -> Vec<Cue> {
    if page.things.iter().any(|t| point_of(t).is_some()) {
        return drawn(page);
    }
    let is_said = |t: &&Arc<Thing>| {
        let role = t.holder.map(|h| h.role);
        matches!(role, Some(Role::Words | Role::Any)) && t.body().is_some_and(|b| !b.is_empty())
    };
    let mut made = vec![];
    let mut press = 0;
    for t in page.things.iter().filter(is_said) {
        let Some(b) = t.body() else { continue };
        let top = b.paras.iter().filter(|p| !p.text.trim().is_empty()).map(|p| p.level).min().unwrap_or(0);
        for (i, p) in b.paras.iter().enumerate().filter(|(_, p)| !p.text.trim().is_empty()) {
            // What is said under a point comes with it.
            if p.level == top || press == 0 {
                press += 1;
            }
            made.push(Cue { goes: false, para: Some(i), press, thing: t.id });
        }
    }
    if press > 1 { made } else { vec![] }
}

fn drawn(page: &Page) -> Vec<Cue> {
    let Some(source) = &page.source else { return vec![] };
    let paras = &source.body.paras;
    let mut presses: Vec<usize> = vec![];
    // A point and what is said under it are one.
    let of = |i: usize| (0..=i.min(paras.len().saturating_sub(1))).rev().find(|k| paras[*k].level == 0).unwrap_or(0);
    let piece = |t: &Thing| t.name.split(':').nth(2).unwrap_or_default().to_owned();
    let is_over_all = |t: &Thing| t.part.is_some() && piece(t).ends_with('q');
    let mut own: Vec<(u32, usize)> = page.things.iter().filter(|t| !is_over_all(t)).filter_map(|t| Some((t.id, of(point_of(t)?)))).collect();
    for (_, p) in &own {
        if !presses.contains(p) {
            presses.push(*p);
        }
    }
    presses.sort_unstable();
    if presses.len() < 2 {
        return vec![];
    }
    // The arrow from one side to the other comes with the other.
    own.extend(page.things.iter().filter(|t| point_of(t).is_none() && piece(t) == "arrow").map(|t| (t.id, presses[1])));
    own.iter().filter_map(|(id, p)| Some(Cue { goes: false, para: None, press: presses.iter().position(|q| q == p)? + 1, thing: *id })).collect()
}

/// What a page has to show for itself moves with it from there.
fn moves(page: &Page) -> bool {
    page.things.iter().any(|t| !matches!(t.what, What::Other(..)))
}

impl Stage {
    pub fn say_with(&mut self, notes: Vec<Arc<str>>, waits: bool, cx: &mut Context<Self>) {
        let Some(id) = self.now().map(|p| p.id) else { return };
        self.note(Kind::Notes(id));
        let n = self.page;
        Arc::make_mut(&mut self.deck.pages[n]).notes = notes;
        self.version += 1;
        if !waits {
            cx.emit(super::stage::Told::Changed);
        }
        cx.notify();
    }

    /// Those pages whose points come one by one are kept so while they are written on.
    pub fn keep_step(&mut self) {
        let n = self.page;
        let Some(page) = self.deck.pages.get(n).filter(|p| !p.steps.is_empty()) else { return };
        let Some(before) = self.stepped.as_ref().filter(|s| s.0 == page.id && s.1 == page.steps) else {
            let is_ours = by_points(page) == page.steps;
            self.stepped = is_ours.then(|| (page.id, page.steps.clone()));
            return;
        };
        let new = by_points(page);
        if new != before.1 && !new.is_empty() {
            self.stepped = Some((page.id, new.clone()));
            Arc::make_mut(&mut self.deck.pages[n]).steps = new;
        }
    }

    /// Whether the points of the page come one by one, or could.
    pub fn is_stepped(&self, all: bool) -> Option<bool> {
        let can = |p: &Page| !by_points(p).is_empty();
        if all {
            let mut some = self.deck.pages.iter().filter(|p| can(p)).peekable();
            some.peek()?;
            return Some(some.all(|p| !p.steps.is_empty()));
        }
        let p = self.now()?;
        (can(p) || !p.steps.is_empty()).then(|| !p.steps.is_empty())
    }

    pub fn step_points(&mut self, all: bool, on: bool, cx: &mut Context<Self>) {
        self.note(Kind::One);
        let which = if all { 0..self.deck.pages.len() } else { self.page..self.page + 1 };
        for n in which {
            let Some(page) = self.deck.pages.get(n) else { continue };
            let steps = if on { by_points(page) } else { vec![] };
            // What somebody else has set in motion stays, unless it is to stop.
            if page.steps != steps && (!on || page.steps.is_empty()) {
                Arc::make_mut(&mut self.deck.pages[n]).steps = steps;
            }
        }
        self.stepped = None;
        self.changed(cx);
    }

    /// How pages come: as the second one does, since the first comes after nothing.
    pub fn comes(&self) -> Option<Come> {
        self.deck.pages.get(1).or(self.deck.pages.first()).map(|p| p.come)
    }

    pub fn come(&mut self, how: Come, cx: &mut Context<Self>) {
        self.note(Kind::One);
        for p in &mut self.deck.pages {
            if p.come != how && moves(p) {
                Arc::make_mut(p).come = how;
            }
        }
        self.changed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_slides::{Body, Fill, Holder, Look, Para, Place, Room, Shape};

    #[test]
    fn a_point_comes_with_what_is_said_under_it() {
        let para = |text: &str, level| Arc::new(Para { level, ..Arc::unwrap_or_clone(Para::with(text, Look::default()).into()) });
        let body = Body { paras: vec![para("a", 0), para("b", 1), para("c", 0)], ..Body::new(vec![], Room::default(), Arc::default()) };
        let what = What::Shape(Shape { body: Some(body), fill: Fill::None, ..Shape::default() });
        let holder = Some(Holder { nth: 1, role: Role::Any });
        let page = Page { things: vec![Thing { holder, ..Thing::new(4, Place::default(), what) }.into()], ..Page::default() };
        let made: Vec<_> = by_points(&page).iter().map(|c| (c.para, c.press)).collect();
        assert_eq!(made, [(Some(0), 1), (Some(1), 1), (Some(2), 2)]);
    }
}
