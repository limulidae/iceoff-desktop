//! A document being written: its blocks, where the person is in it, and the way back.

use std::ops::Range;
use std::sync::Arc;

use crate::block::{Block, DEEPEST, Para, Picture, Role, Table};
use crate::place::{Extent, Place, Selection};
use crate::rich::{Look, Marker, Rich, Trait};
use crate::typed;

/// How far one press of a key goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Letter,
    Word,
    Words,
    Document,
}

/// Which way in a list or a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Row,
    Column,
}

/// Blocks put in place of others. Undoing puts the others back.
struct Step {
    at: usize,
    removed: Vec<Arc<Block>>,
    inserted: usize,
    before: Selection,
    after: Selection,
    kind: Kind,
    /// Steps with the same number, 0 aside, are taken back together.
    group: u64,
}

/// What a step was, so that a word typed letter by letter is taken back as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Typing,
    Erasing,
    Other,
}

pub struct Editor {
    blocks: Vec<Arc<Block>>,
    selection: Selection,
    /// The look of the next letters, where the person chose one with nothing selected.
    next: Option<Look>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Goes up with every change of the words, for whoever keeps something made from them.
    version: u64,
    /// The next step stands alone: the person went elsewhere, or stopped for a while.
    apart: bool,
    /// The last step is of something still being dragged.
    dragging: bool,
    /// The number of the group being made, if one is.
    group: u64,
    groups: u64,
    /// Words an input method is still making: the block as it was before them, and where they are now.
    making: Option<(Arc<Block>, Selection, Range<usize>)>,
}

impl Editor {
    pub fn new(blocks: Vec<Block>) -> Self {
        let mut blocks: Vec<_> = blocks.into_iter().map(Arc::new).collect();
        if blocks.is_empty() {
            blocks.push(Arc::default());
        }
        Self {
            apart: true,
            blocks,
            dragging: false,
            group: 0,
            groups: 0,
            making: None,
            next: None,
            redo: vec![],
            selection: Selection::default(),
            undo: vec![],
            version: 0,
        }
    }

    pub fn blocks(&self) -> &[Arc<Block>] {
        &self.blocks
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn head(&self) -> Place {
        self.selection.head
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn extent(&self) -> Extent {
        Extent::of(&self.blocks, self.selection)
    }

    /// The words the caret is in.
    pub fn words(&self) -> &Rich {
        self.words_at(self.selection.head)
    }

    pub fn words_at(&self, place: Place) -> &Rich {
        self.blocks[place.block].words(place.slot)
    }

    /// What an input method is making, where the caret is.
    pub fn making(&self) -> Option<Range<usize>> {
        self.making.as_ref().map(|m| m.2.clone())
    }

    // Moving about

    /// Moves the caret; `keep` leaves the other end where it was, which selects.
    pub fn go(&mut self, to: Place, keep: bool) {
        self.settle();
        let to = self.held(to);
        self.selection = if keep { Selection { anchor: self.selection.anchor, head: to } } else { Selection::caret(to) };
        self.next = None;
        self.apart = true;
    }

    pub fn select(&mut self, anchor: Place, head: Place) {
        self.settle();
        self.selection = Selection { anchor: self.held(anchor), head: self.held(head) };
        self.next = None;
        self.apart = true;
    }

    pub fn select_all(&mut self) {
        // In a table the cell first, then the whole document.
        let here = self.selection.head;
        let whole = 0..self.words().len();
        if self.blocks[here.block].as_table().is_some()
            && !whole.is_empty()
            && self.extent() != (Extent::Words { block: here.block, range: whole.clone(), slot: here.slot })
        {
            return self.select(Place { at: 0, ..here }, Place { at: whole.end, ..here });
        }
        self.select(Place::default(), self.end());
    }

    pub fn end(&self) -> Place {
        let block = self.blocks.len() - 1;
        let slot = self.blocks[block].slots() - 1;
        Place::new(block, slot, self.blocks[block].words(slot).len())
    }

    /// The place before one, `reach` away.
    pub fn back(&self, from: Place, reach: Reach) -> Place {
        let words = self.words_at(from);
        let from = if self.blocks[from.block].as_para().is_some() && from.at <= words.lead() { Place { at: 0, ..from } } else { from };
        match reach {
            Reach::Document => return Place::default(),
            Reach::Words => return Place { at: 0, ..from },
            Reach::Word if from.at > 0 => return Place { at: words.word_before(from.at), ..from },
            Reach::Letter if from.at > 0 => return Place { at: words.before(from.at).unwrap_or(0), ..from },
            Reach::Letter | Reach::Word => {}
        }
        let (block, slot) = match (from.block, from.slot) {
            (0, 0) => return from,
            (b, 0) => (b - 1, self.blocks[b - 1].slots() - 1),
            (b, s) => (b, s - 1),
        };
        Place::new(block, slot, self.blocks[block].words(slot).len())
    }

    pub fn forth(&self, from: Place, reach: Reach) -> Place {
        let words = self.words_at(from);
        match reach {
            Reach::Document => return self.end(),
            Reach::Words => return Place { at: words.len(), ..from },
            Reach::Word if from.at < words.len() => return Place { at: words.word_after(from.at), ..from },
            Reach::Letter if from.at < words.len() => return Place { at: words.after(from.at).unwrap_or(words.len()), ..from },
            Reach::Letter | Reach::Word => {}
        }
        if from.slot + 1 < self.blocks[from.block].slots() {
            Place::new(from.block, from.slot + 1, 0)
        } else if from.block + 1 < self.blocks.len() {
            Place::new(from.block + 1, 0, 0)
        } else {
            from
        }
    }

    // Typing

    pub fn insert(&mut self, text: &str) {
        self.settle();
        if text.contains('\n') {
            return self.paste(typed::blocks_of(text));
        }
        let look = self.look();
        let kind = if self.selection.is_caret() { Kind::Typing } else { Kind::Other };
        if kind == Kind::Other {
            self.erase_selected();
        }
        let here = self.selection.head;
        // After a space or a full stop the next word is a step of its own.
        if text.chars().all(|c| c.is_whitespace() || "。，、.!?！？；：".contains(c)) {
            self.put_words(here, here.at..here.at, &Rich::with(text, look.clone()), kind);
            self.apart = true;
        } else {
            self.put_words(here, here.at..here.at, &Rich::with(text, look.clone()), kind);
        }
        self.next = (self.words().look_at(self.selection.head.at) != look).then_some(look);
        self.turn_typed(text);
    }

    /// What was typed at the start of a line may say what the line is: "# ", "- ", "1. ".
    fn turn_typed(&mut self, text: &str) {
        let here = self.selection.head;
        if text != " " {
            return;
        }
        let Some(p) = self.blocks[here.block].as_para().filter(|p| p.role == Role::Body) else { return };
        let Some((role, len)) = typed::role_of(&p.words.text()[..here.at]) else { return };
        let mut words = p.words.clone();
        words.splice(0..len, &Rich::default());
        // A step of its own: taking it back leaves the signs as they were typed.
        self.apart = true;
        let made = Block::Para(Para { depth: 0, role, words });
        self.replace(here.block..here.block + 1, vec![made], Selection::caret(Place::new(here.block, 0, here.at - len)), Kind::Other);
    }

    /// The Enter key.
    pub fn enter(&mut self) {
        self.settle();
        self.erase_selected();
        let here = self.selection.head;
        let words = self.words().clone();
        match &*self.blocks[here.block] {
            Block::Para(p) if p.words.lead() > 0 => {
                // A point that Word counts: the next one is counted too, and an empty one ends the list.
                let lead = p.words.lead();
                let bare = Para { depth: 0, words: words.slice(lead..words.len()), ..p.clone() };
                if bare.words.is_empty() {
                    return self.replace(
                        here.block..here.block + 1,
                        vec![Block::Para(bare)],
                        Selection::caret(Place::new(here.block, 0, 0)),
                        Kind::Other,
                    );
                }
                let first = Para { words: words.slice(0..here.at), ..p.clone() };
                let second = Para { words: words.slice(here.at..words.len()).led(&words), ..p.clone() };
                let after = Selection::caret(Place::new(here.block + 1, 0, lead));
                self.replace(here.block..here.block + 1, vec![Block::Para(first), Block::Para(second)], after, Kind::Other);
            }
            Block::Para(p) => {
                // An empty point of a list ends the list, one step out at a time.
                if p.words.is_empty() && (p.role.is_list() || p.role == Role::Quote) {
                    let left = if p.depth > 0 { Para { depth: p.depth - 1, ..p.clone() } } else { Para::default() };
                    return self.replace(here.block..here.block + 1, vec![Block::Para(left)], self.selection, Kind::Other);
                }
                let next = match p.role {
                    // After a heading comes what it is about; Enter before its first letter moves it down.
                    Role::Title | Role::Heading(_) if here.at > 0 => Role::Body,
                    Role::Task(_) => Role::Task(false),
                    role => role,
                };
                let (first_role, next) = if here.at == 0 && p.role.is_heading() { (Role::Body, p.role) } else { (p.role, next) };
                let first = Para { depth: p.depth, role: first_role, words: words.slice(0..here.at) };
                let second = Para { depth: if next.is_list() { p.depth } else { 0 }, role: next, words: words.slice(here.at..words.len()) };
                self.replace(
                    here.block..here.block + 1,
                    vec![Block::Para(first), Block::Para(second)],
                    Selection::caret(Place::new(here.block + 1, 0, 0)),
                    Kind::Other,
                );
            }
            Block::Picture(_) => {
                self.replace(here.block + 1..here.block + 1, vec![Block::default()], Selection::caret(Place::new(here.block + 1, 0, 0)), Kind::Other)
            }
            // Down to the cell below; out of the table from the last row.
            Block::Table(t) => {
                let below = here.slot + t.columns();
                if below < t.cells() {
                    self.go(Place::new(here.block, below, 0), false);
                } else {
                    self.leave_below(here.block);
                }
            }
        }
    }

    /// To the line after a block, made if there is none to write in.
    pub fn leave_below(&mut self, block: usize) {
        self.settle();
        if self.blocks.get(block + 1).is_none_or(|b| b.as_para().is_none()) {
            self.replace(block + 1..block + 1, vec![Block::default()], Selection::caret(Place::new(block + 1, 0, 0)), Kind::Other);
        } else {
            self.go(Place::new(block + 1, 0, 0), false);
        }
    }

    /// The Tab key. False where it has nothing to do.
    pub fn tab(&mut self, back: bool) -> bool {
        self.settle();
        let here = self.selection.head;
        if let Some(t) = self.blocks[here.block].as_table() {
            let to = if back { here.slot.checked_sub(1) } else { Some(here.slot + 1) };
            match to {
                Some(slot) if slot < t.cells() => {
                    let end = t.cell(slot).len();
                    self.select(Place::new(here.block, slot, 0), Place::new(here.block, slot, end));
                }
                Some(_) => {
                    let (rows, columns) = (t.rows.len(), t.columns());
                    self.add_line(here.block, Line::Row, rows);
                    self.go(Place::new(here.block, rows * columns, 0), false);
                }
                None => {}
            }
            return true;
        }
        let mut any = false;
        self.change_paras(|p| {
            if p.role.is_list() {
                p.depth = if back { p.depth.saturating_sub(1) } else { (p.depth + 1).min(DEEPEST) };
                any = true;
            }
        });
        any
    }

    pub fn erase(&mut self, forward: bool, reach: Reach) {
        self.settle();
        if !self.selection.is_caret() {
            self.erase_selected();
            return;
        }
        let here = self.selection.head;
        let block = self.blocks[here.block].clone();
        // The first Backspace in a point that Word counts takes its number.
        if let Some(p) = block.as_para().filter(|p| !forward && p.words.lead() > 0 && here.at == p.words.lead()) {
            let bare = Para { depth: 0, words: p.words.slice(here.at..p.words.len()), ..p.clone() };
            return self.replace(here.block..here.block + 1, vec![Block::Para(bare)], Selection::caret(Place::new(here.block, 0, 0)), Kind::Other);
        }
        if !forward && here.at == 0 {
            match &*block {
                // The first Backspace at the start of a point or a heading makes it plain; the next joins it to the line above.
                Block::Para(p) if p.role != Role::Body => {
                    let left = if p.depth > 0 {
                        Para { depth: p.depth - 1, ..p.clone() }
                    } else {
                        Para { depth: 0, role: Role::Body, words: p.words.clone() }
                    };
                    return self.replace(here.block..here.block + 1, vec![Block::Para(left)], self.selection, Kind::Other);
                }
                Block::Table(_) => return,
                Block::Picture(_) => return self.erase_block(here.block),
                Block::Para(p) => {
                    if here.block == 0 {
                        return;
                    }
                    // Under a table or a picture an empty line goes; one with words only sends the caret there.
                    if self.blocks[here.block - 1].as_para().is_none() {
                        let to = self.back(here, Reach::Letter);
                        if p.words.is_empty() && self.blocks.len() > here.block + 1 {
                            return self.replace(here.block..here.block + 1, vec![], Selection::caret(to), Kind::Other);
                        }
                        return self.go(to, false);
                    }
                }
            }
        }
        let to = self.held(if forward { self.forth(here, reach) } else { self.back(here, reach) });
        // What is only shown, like the number of a note, goes as a whole.
        let to = if to.same_words(here) {
            let (from, until) = (to.at.min(here.at), to.at.max(here.at));
            let kept: Vec<Range<usize>> = self.words().whole(from..until);
            match (forward, kept.first(), kept.last()) {
                (true, _, Some(k)) => Place { at: k.end.max(to.at), ..to },
                (false, Some(k), _) => Place { at: k.start.min(to.at), ..to },
                _ => to,
            }
        } else {
            to
        };
        if to == here || (block.as_table().is_some() && !to.same_words(here)) {
            return;
        }
        if forward && !to.same_words(here) && self.blocks[to.block].as_para().is_none() {
            // Delete at the end of the line before a table goes into it rather than taking it apart.
            return self.go(to, false);
        }
        let keep = self.selection;
        self.selection = Selection { anchor: here, head: to };
        let kind = if to.same_words(here) { Kind::Erasing } else { Kind::Other };
        self.erase_extent(kind, keep);
    }

    pub fn erase_block(&mut self, block: usize) {
        self.settle();
        let at = if block > 0 {
            let slot = self.blocks[block - 1].slots() - 1;
            Place::new(block - 1, slot, self.blocks[block - 1].words(slot).len())
        } else {
            Place::default()
        };
        let made = if self.blocks.len() == 1 { vec![Block::default()] } else { vec![] };
        self.replace(block..block + 1, made, Selection::caret(at), Kind::Other);
    }

    fn erase_selected(&mut self) {
        if !self.selection.is_caret() {
            self.erase_extent(Kind::Other, self.selection);
        }
    }

    /// Takes out what is selected, with `before` as the selection to come back to.
    fn erase_extent(&mut self, kind: Kind, before: Selection) {
        match self.extent() {
            Extent::Words { block, range, slot } => {
                let at = Place::new(block, slot, range.start);
                self.selection = before;
                self.put_words(at, range, &Rich::default(), kind);
            }
            Extent::Cells { block, columns, rows } => {
                let Block::Table(mut t) = (*self.blocks[block]).clone() else { return };
                for r in rows.clone() {
                    for c in columns.clone() {
                        t.rows[r][c] = Rich::default();
                    }
                }
                let at = Place::new(block, rows.start * t.columns() + columns.start, 0);
                self.selection = before;
                self.replace(block..block + 1, vec![Block::Table(t)], Selection::caret(at), kind);
            }
            Extent::Across { from, to } => {
                let (first, last) = (self.blocks[from.block].clone(), self.blocks[to.block].clone());
                let left = first.as_para().map(|p| Para { words: p.words.slice(0..from.at), ..p.clone() });
                let right = last.as_para().map(|p| Para { words: p.words.slice(to.at..p.words.len()), ..p.clone() });
                let (made, at) = match (left, right) {
                    (Some(mut l), Some(r)) => {
                        let at = l.words.len();
                        // What is left of a line keeps what it was; from its very start on, the later line does.
                        if at == 0 {
                            l = r;
                        } else {
                            l.words.push(&r.words);
                        }
                        (l, at)
                    }
                    (Some(l), None) => {
                        let at = l.words.len();
                        (l, at)
                    }
                    (None, Some(r)) => (r, 0),
                    (None, None) => (Para::default(), 0),
                };
                self.selection = before;
                self.replace(from.block..to.block + 1, vec![Block::Para(made)], Selection::caret(Place::new(from.block, 0, at)), kind);
            }
        }
    }

    // An input method

    /// Shows what an input method is making, in place of what it showed before. `caret` is within the new text.
    pub fn make(&mut self, text: &str, caret: usize) {
        if self.making.is_none() {
            self.erase_selected();
        }
        let (was, before, _) = self.making.take().unwrap_or_else(|| (self.blocks[self.selection.head.block].clone(), self.selection, 0..0));
        let here = before.head;
        let look = self.next.clone().unwrap_or_else(|| was.words(here.slot).look_at(here.at));
        let mut block = (*was).clone();
        block.words_mut(here.slot).splice(here.at..here.at, &Rich::with(text, look));
        self.blocks[here.block] = Arc::new(block);
        self.selection = Selection::caret(Place { at: here.at + caret.min(text.len()), ..here });
        self.version += 1;
        if text.is_empty() {
            self.blocks[here.block] = was;
            self.selection = before;
        } else {
            self.making = Some((was, before, here.at..here.at + text.len()));
        }
    }

    /// The input method is done: what it showed goes, and `insert` puts in what it came to.
    pub fn unmake(&mut self) {
        if let Some((was, before, _)) = self.making.take() {
            self.blocks[before.head.block] = was;
            self.selection = before;
            self.version += 1;
        }
    }

    /// The person went on without ending what the input method was making: it stays as it stands.
    pub fn settle(&mut self) {
        let Some(range) = self.making() else { return };
        let here = self.selection.head;
        let text = self.words().text()[range].to_owned();
        self.unmake();
        let look = self.look();
        let at = self.selection.head;
        self.put_words(at, at.at..at.at, &Rich::with(&text, look), Kind::Typing);
        self.selection = Selection::caret(self.held(here));
    }

    // Looks

    /// Whether a look was chosen for what is typed next.
    pub fn is_chosen(&self) -> bool {
        self.next.is_some()
    }

    /// How the selected letters look, where they all do; else how the next letter will.
    pub fn look(&self) -> Look {
        if self.selection.is_caret() {
            return self.next.clone().unwrap_or_else(|| self.words().look_at(self.selection.head.at));
        }
        let mut found: Option<Look> = None;
        for (block, slot, range) in self.touched() {
            for (_, look) in self.blocks[block].words(slot).runs_in(range) {
                found = Some(match found {
                    None => look.clone(),
                    Some(f) => Look {
                        wet: None,
                        gone: false,
                        kept: None,
                        bold: f.bold && look.bold,
                        italic: f.italic && look.italic,
                        link: f.link.filter(|l| look.link.as_ref() == Some(l)),
                        marker: f.marker.filter(|m| look.marker == Some(*m)),
                        strike: f.strike && look.strike,
                        underline: f.underline && look.underline,
                    },
                });
            }
        }
        found.unwrap_or_default()
    }

    pub fn toggle(&mut self, t: Trait) {
        let on = !self.look().has(t);
        self.change_look(|l| l.set(t, on));
    }

    pub fn mark(&mut self, marker: Option<Marker>) {
        self.change_look(|l| l.marker = marker);
    }

    pub fn link(&mut self, to: Option<Arc<str>>) {
        self.change_look(|l| l.link.clone_from(&to));
    }

    fn change_look(&mut self, mut with: impl FnMut(&mut Look)) {
        self.settle();
        if self.selection.is_caret() {
            let mut look = self.look();
            with(&mut look);
            self.next = Some(look);
            return;
        }
        let touched: Vec<_> = self.touched().collect();
        let (Some(first), Some(last)) = (touched.first(), touched.last()) else { return };
        let range = first.0..last.0 + 1;
        let mut made: Vec<Block> = self.blocks[range.clone()].iter().map(|b| (**b).clone()).collect();
        for (block, slot, letters) in touched {
            made[block - range.start].words_mut(slot).change(letters, &mut with);
        }
        self.replace(range, made, self.selection, Kind::Other);
    }

    /// Every line of words the selection has letters of.
    fn touched(&self) -> impl Iterator<Item = (usize, usize, Range<usize>)> {
        let extent = self.extent();
        let (from, to) = self.selection.ends();
        (from.block..=to.block)
            .flat_map(|b| (0..self.blocks[b].slots()).map(move |s| (b, s)))
            .filter_map(move |(b, s)| extent.within(&self.blocks, b, s).map(|r| (b, s, r)))
    }

    // What a paragraph is

    /// The role of the paragraphs selected, where they all have the same.
    pub fn role(&self) -> Option<Role> {
        let (from, to) = self.selection.ends();
        let mut roles = self.blocks[from.block..=to.block]
            .iter()
            .filter_map(|b| b.as_para())
            .map(|p| if let Role::Task(_) = p.role { Role::Task(false) } else { p.role });
        let first = roles.next()?;
        roles.all(|r| r == first).then_some(first)
    }

    /// Makes the selected paragraphs something else. Pressed again it makes them plain.
    pub fn set_role(&mut self, role: Role) {
        let role = if self.role() == Some(role) { Role::Body } else { role };
        self.change_paras(|p| {
            p.role = role;
            if !role.is_list() {
                p.depth = 0;
            }
        });
    }

    pub fn tick(&mut self, block: usize) {
        self.settle();
        let Some(p) = self.blocks[block].as_para() else { return };
        let Role::Task(done) = p.role else { return };
        let made = Block::Para(Para { role: Role::Task(!done), ..p.clone() });
        self.apart = true;
        self.replace(block..block + 1, vec![made], self.selection, Kind::Other);
    }

    fn change_paras(&mut self, mut with: impl FnMut(&mut Para)) {
        self.settle();
        let (from, to) = self.selection.ends();
        let range = from.block..to.block + 1;
        let made: Vec<Block> = self.blocks[range.clone()]
            .iter()
            .map(|b| {
                let mut b = (**b).clone();
                if let Block::Para(p) = &mut b {
                    with(p);
                }
                b
            })
            .collect();
        if made.iter().zip(&self.blocks[range.clone()]).any(|(a, b)| *a != **b) {
            self.replace(range, made, self.selection, Kind::Other);
        }
    }

    /// Moves the selected blocks past the one above or below them.
    pub fn shift(&mut self, down: bool) {
        self.settle();
        let (from, to) = self.selection.ends();
        let Selection { anchor, head } = self.selection;
        if if down { to.block + 1 >= self.blocks.len() } else { from.block == 0 } {
            return;
        }
        let range = if down { from.block..to.block + 2 } else { from.block - 1..to.block + 1 };
        let mut made: Vec<Block> = self.blocks[range.clone()].iter().map(|b| (**b).clone()).collect();
        if down {
            made.rotate_right(1);
        } else {
            made.rotate_left(1);
        }
        let moved = |p: Place| Place { block: if down { p.block + 1 } else { p.block - 1 }, ..p };
        self.replace(range, made, Selection { anchor: moved(anchor), head: moved(head) }, Kind::Other);
    }

    /// How high a heading a block is, 0 being the title. What is no heading has none.
    pub fn level(&self, block: usize) -> Option<u8> {
        match self.blocks[block].as_para()?.role {
            Role::Title => Some(0),
            Role::Heading(n) => Some(n),
            _ => None,
        }
    }

    /// What goes along when a block is moved: a heading takes everything that stands under it.
    pub fn section(&self, block: usize) -> Range<usize> {
        match self.level(block) {
            None | Some(0) => block..block + 1,
            Some(own) => block..(block + 1..self.blocks.len()).find(|i| self.level(*i).is_some_and(|n| n <= own)).unwrap_or(self.blocks.len()),
        }
    }

    /// Whether a block can be moved to stand before the one at `to`. A heading and what is under it goes between others of its kind, never
    /// into the middle of one, where it would take over what followed.
    pub fn may_stand(&self, block: usize, to: usize) -> bool {
        match self.level(block) {
            None | Some(0) => true,
            Some(own) => to == self.blocks.len() || self.level(to).is_some_and(|n| n > 0 && n <= own),
        }
    }

    /// Moves blocks to stand before the one that is at `to` now. The caret goes along.
    pub fn carry(&mut self, blocks: Range<usize>, to: usize) {
        self.settle();
        if to >= blocks.start && to <= blocks.end {
            return;
        }
        let (whole, turn) = if to < blocks.start { (to..blocks.end, blocks.start - to) } else { (blocks.start..to, blocks.len()) };
        let mut made: Vec<Block> = self.blocks[whole.clone()].iter().map(|b| (**b).clone()).collect();
        made.rotate_left(turn);
        let first = if to < blocks.start { to } else { to - blocks.len() };
        let head = self.selection.head;
        let at = if blocks.contains(&head.block) { Place { block: first + head.block - blocks.start, ..head } } else { Place::new(first, 0, 0) };
        self.replace(whole, made, Selection::caret(at), Kind::Other);
    }

    /// Takes what is selected to another place, and leaves it selected there where it is one line of words.
    pub fn move_selected(&mut self, to: Place) {
        self.settle();
        let (from, end) = self.selection.ends();
        let inside = self.extent().within(&self.blocks, to.block, to.slot).is_some_and(|r| r.start <= to.at && to.at <= r.end);
        if self.selection.is_caret() || inside {
            return;
        }
        let taken = self.copy();
        let selection = self.selection;
        // The later of the two places is changed first, so that the earlier stays where it is.
        self.together(|e| {
            if to < from {
                e.erase_selected();
                e.go(to, false);
                e.paste(taken);
            } else {
                debug_assert!(to > end || to.same_words(end));
                e.go(to, false);
                e.paste(taken);
                let landed = e.selection;
                let before = e.blocks.len();
                e.selection = selection;
                e.erase_selected();
                // Where it landed has moved up by what was taken out before it.
                let mut at = landed.head;
                if at.same_words(from) {
                    at.at -= if from.same_words(end) { end.at - from.at } else { 0 };
                } else {
                    at.block -= before - e.blocks.len();
                }
                e.go(at, false);
            }
        });
    }

    // Tables and pictures

    /// Puts blocks where the caret is: in place of an empty line, else after the line.
    pub fn put(&mut self, block: Block) {
        self.settle();
        self.erase_selected();
        let here = self.selection.head.block;
        let empty = self.blocks[here].as_para().is_some_and(|p| p.words.is_empty());
        let range = if empty { here..here + 1 } else { here + 1..here + 1 };
        let at = range.start;
        let mut made = vec![block];
        // There is always a line to go on writing in.
        if self.blocks.get(range.end).is_none_or(|b| b.as_para().is_none()) {
            made.push(Block::default());
        }
        self.replace(range, made, Selection::caret(Place::new(at, 0, 0)), Kind::Other);
    }

    pub fn change_table(&mut self, block: usize, with: impl FnOnce(&mut Table)) {
        self.settle();
        let Block::Table(mut t) = (*self.blocks[block]).clone() else { return };
        with(&mut t);
        let made = if t.rows.is_empty() || t.widths.is_empty() { Block::default() } else { Block::Table(t) };
        let last = made.slots() - 1;
        let held = |p: Place| if p.block == block && p.slot > last { Place::new(block, last, 0) } else { p };
        let after = Selection { anchor: held(self.selection.anchor), head: held(self.selection.head) };
        self.replace(block..block + 1, vec![made], after, Kind::Other);
    }

    pub fn change_picture(&mut self, block: usize, with: impl FnOnce(&mut Picture)) {
        self.settle();
        let Block::Picture(mut p) = (*self.blocks[block]).clone() else { return };
        with(&mut p);
        self.replace(block..block + 1, vec![Block::Picture(p)], self.selection, Kind::Other);
    }

    /// Adds a row or a column to a table, before the one that stands at `at` now. The caret stays with its cell.
    pub fn add_line(&mut self, block: usize, line: Line, at: usize) {
        self.settle();
        let Some(t) = self.blocks[block].as_table() else { return };
        let old = t.columns();
        let moved = |p: Place| {
            if p.block != block {
                return p;
            }
            let (r, c) = (p.slot / old, p.slot % old);
            match line {
                Line::Row => Place { slot: (r + usize::from(r >= at)) * old + c, ..p },
                Line::Column => Place { slot: r * (old + 1) + c + usize::from(c >= at), ..p },
            }
        };
        let after = Selection { anchor: moved(self.selection.anchor), head: moved(self.selection.head) };
        let mut t = t.clone();
        match line {
            Line::Row => t.rows.insert(at, vec![Rich::default(); old]),
            Line::Column => {
                t.rows.iter_mut().for_each(|r| r.insert(at, Rich::default()));
                let share = 1. / (old + 1) as f32;
                t.widths.iter_mut().for_each(|w| *w *= 1. - share);
                t.widths.insert(at, share);
            }
        }
        self.replace(block..block + 1, vec![Block::Table(t)], after, Kind::Other);
    }

    pub fn remove_line(&mut self, block: usize, line: Line, at: usize) {
        self.settle();
        let here = self.selection.head;
        self.change_table(block, |t| match line {
            Line::Row => {
                t.rows.remove(at);
            }
            Line::Column => {
                t.rows.iter_mut().for_each(|r| {
                    r.remove(at);
                });
                let gone = t.widths.remove(at);
                t.widths.iter_mut().for_each(|w| *w /= 1. - gone);
            }
        });
        self.go(Place::new(block, here.slot.min(self.blocks[block].slots() - 1), 0), false);
    }

    // Taking out and putting in

    /// What is selected, as blocks of their own.
    pub fn copy(&self) -> Vec<Block> {
        self.taken().iter().filter_map(Block::settled).collect()
    }

    fn taken(&self) -> Vec<Block> {
        if self.selection.is_caret() {
            return vec![];
        }
        match self.extent() {
            Extent::Words { block, range, slot } => {
                let words = self.blocks[block].words(slot).slice(range.clone());
                match self.blocks[block].as_para() {
                    // A whole line is copied as what it is; part of one as words.
                    Some(p) if range == (0..p.words.len()) => vec![Block::Para(Para { words, ..p.clone() })],
                    _ => vec![Block::para(Role::Body, words)],
                }
            }
            Extent::Cells { block, columns, rows } => {
                let Some(t) = self.blocks[block].as_table() else { return vec![] };
                let share: f32 = t.widths[columns.clone()].iter().sum();
                vec![Block::Table(Table {
                    head: t.head && rows.start == 0,
                    rows: t.rows[rows].iter().map(|r| r[columns.clone()].to_vec()).collect(),
                    widths: t.widths[columns].iter().map(|w| w / share).collect(),
                })]
            }
            Extent::Across { from, to } => (from.block..=to.block)
                .map(|b| match &*self.blocks[b] {
                    Block::Para(p) => {
                        let range = if b == from.block { from.at } else { 0 }..if b == to.block { to.at } else { p.words.len() };
                        Block::Para(Para { words: p.words.slice(range), ..p.clone() })
                    }
                    other => other.clone(),
                })
                .collect(),
        }
    }

    pub fn paste(&mut self, mut blocks: Vec<Block>) {
        self.settle();
        if blocks.is_empty() {
            return;
        }
        self.apart = true;
        let cells = self.extent();
        // Cells over cells: each goes where it would stand.
        if let (Some(into), [Block::Table(from)]) = (self.blocks[self.selection.head.block].as_table(), &blocks[..]) {
            let (block, columns) = (self.selection.head.block, into.columns());
            let first = match cells {
                Extent::Cells { columns: c, rows, .. } => (rows.start, c.start),
                _ => (self.selection.head.slot / columns, self.selection.head.slot % columns),
            };
            let from = from.clone();
            return self.change_table(block, |t| {
                while t.rows.len() < first.0 + from.rows.len() {
                    t.rows.push(vec![Rich::default(); columns]);
                }
                for (r, row) in from.rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate().take(columns - first.1) {
                        t.rows[first.0 + r][first.1 + c] = cell.clone();
                    }
                }
            });
        }
        self.erase_selected();
        let here = self.selection.head;
        // In a cell or a caption there are only words.
        if self.blocks[here.block].as_para().is_none() {
            let mut words = Rich::default();
            for b in &blocks {
                for s in 0..b.slots() {
                    if !words.is_empty() {
                        words.push(&Rich::plain(" "));
                    }
                    words.push(b.words(s));
                }
            }
            return self.put_words(here, here.at..here.at, &words, Kind::Other);
        }
        let Some(p) = self.blocks[here.block].as_para().cloned() else { return };
        if let [Block::Para(one)] = &blocks[..]
            && (one.role == Role::Body || !p.words.is_empty())
        {
            return self.put_words(here, here.at..here.at, &one.words.clone(), Kind::Other);
        }
        let (left, right) = (p.words.slice(0..here.at), p.words.slice(here.at..p.words.len()));
        if !left.is_empty() {
            match &mut blocks[0] {
                Block::Para(first) => {
                    let mut words = left;
                    words.push(&first.words);
                    *first = Para { words, ..p.clone() };
                }
                _ => blocks.insert(0, Block::Para(Para { words: left, ..p.clone() })),
            }
        }
        if !matches!(blocks.last(), Some(Block::Para(_))) {
            blocks.push(Block::Para(Para { words: Rich::default(), ..Para::default() }));
        }
        let last = blocks.len() - 1;
        let at = blocks[last].words(0).len();
        blocks[last].words_mut(0).push(&right);
        self.replace(here.block..here.block + 1, blocks, Selection::caret(Place::new(here.block + last, 0, at)), Kind::Other);
    }

    // The way back

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        self.settle();
        while let Some(step) = self.undo.pop() {
            let group = step.group;
            let back = self.turn(step, true);
            self.redo.push(back);
            if group == 0 || self.undo.last().is_none_or(|s| s.group != group) {
                break;
            }
        }
    }

    pub fn redo(&mut self) {
        self.settle();
        while let Some(step) = self.redo.pop() {
            let group = step.group;
            let forth = self.turn(step, false);
            self.undo.push(forth);
            if group == 0 || self.redo.last().is_none_or(|s| s.group != group) {
                break;
            }
        }
    }

    /// Several changes that are one to the person.
    pub fn together<T>(&mut self, with: impl FnOnce(&mut Self) -> T) -> T {
        self.apart = true;
        self.groups += 1;
        self.group = self.groups;
        let made = with(self);
        self.group = 0;
        self.apart = true;
        made
    }

    /// A number for changes that come one after the other and are taken back together.
    pub fn new_group(&mut self) -> u64 {
        self.groups += 1;
        self.groups
    }

    /// Puts blocks in place of others from outside, while the person may be writing elsewhere: their caret stays in the words it is in.
    pub fn exchange(&mut self, range: Range<usize>, with: Vec<Arc<Block>>, group: u64) {
        self.settle();
        let (count, end) = (with.len(), range.end);
        let moved = |p: Place| match p.block {
            b if b < range.start => p,
            b if b >= end => Place { block: b - end + range.start + count, ..p },
            b => Place { block: b.min((range.start + count).saturating_sub(1)), ..p },
        };
        let after = Selection { anchor: moved(self.selection.anchor), head: moved(self.selection.head) };
        self.group = group;
        self.replace_with(range.clone(), with, after, Kind::Other);
        self.group = 0;
        self.apart = true;
    }

    /// Shows other numbers before points that Word counts. That is no change of the document, and so none to take back.
    pub fn recount(&mut self, new: Vec<(usize, Block)>) {
        for (i, b) in new {
            let Some(old) = self.blocks.get_mut(i) else { continue };
            let lead = |b: &Block| b.as_para().map_or(0, |p| p.words.lead());
            let (was, is) = (lead(old), lead(&b));
            *old = Arc::new(b);
            for p in [&mut self.selection.anchor, &mut self.selection.head] {
                if p.block == i && p.at >= was {
                    p.at = p.at - was + is;
                }
            }
        }
        self.version += 1;
    }

    /// The same as part of what is being done, the caret staying where it is.
    pub(crate) fn exchange_quietly(&mut self, range: Range<usize>, with: Vec<Arc<Block>>) {
        let selection = self.selection;
        self.replace_with(range, with, selection, Kind::Other);
    }

    /// Changes something about blocks that is no change of the document.
    pub(crate) fn each_block(&mut self, blocks: Range<usize>, with: impl FnMut(&mut Arc<Block>)) {
        self.blocks[blocks].iter_mut().for_each(with);
        self.version += 1;
    }

    /// What comes next is a step of its own.
    pub fn pause(&mut self) {
        self.apart = true;
        self.dragging = false;
    }

    /// Makes one step of the last two: something dragged is one change, however many it went through.
    pub fn join(&mut self) {
        let Some(last) = self.undo.pop() else { return };
        match self.undo.last_mut() {
            Some(first) if self.dragging && first.at == last.at && first.inserted == last.removed.len() && first.kind == Kind::Other => {
                first.inserted = last.inserted;
                first.after = last.after;
            }
            _ => self.undo.push(last),
        }
        self.dragging = true;
    }

    fn turn(&mut self, step: Step, back: bool) -> Step {
        let count = step.removed.len();
        let removed: Vec<_> = self.blocks.splice(step.at..step.at + step.inserted, step.removed).collect();
        self.selection = if back { step.before } else { step.after };
        self.version += 1;
        self.apart = true;
        self.next = None;
        Step { inserted: count, removed, ..step }
    }

    // The one way blocks are changed

    fn put_words(&mut self, at: Place, range: Range<usize>, with: &Rich, kind: Kind) {
        let mut block = (*self.blocks[at.block]).clone();
        block.words_mut(at.slot).splice(range.clone(), with);
        self.replace(at.block..at.block + 1, vec![block], Selection::caret(Place { at: range.start + with.len(), ..at }), kind);
    }

    fn replace(&mut self, range: Range<usize>, with: Vec<Block>, after: Selection, kind: Kind) {
        self.replace_with(range, with.into_iter().map(Arc::new).collect(), after, kind);
    }

    fn replace_with(&mut self, range: Range<usize>, with: Vec<Arc<Block>>, after: Selection, kind: Kind) {
        let before = self.selection;
        let inserted = with.len();
        let removed: Vec<_> = self.blocks.splice(range.clone(), with).collect();
        if self.blocks.is_empty() {
            self.blocks.push(Arc::default());
        }
        self.version += 1;
        self.redo.clear();
        self.selection = after;
        self.selection = Selection { anchor: self.held(after.anchor), head: self.held(after.head) };
        let after = self.selection;
        let goes_on = kind != Kind::Other
            && !self.apart
            && self
                .undo
                .last()
                .is_some_and(|s| s.kind == kind && s.at == range.start && s.inserted == 1 && s.after == before && s.group == self.group);
        self.apart = kind == Kind::Other;
        if kind == Kind::Other {
            self.next = None;
        }
        match self.undo.last_mut() {
            Some(last) if goes_on => last.after = after,
            _ => self.undo.push(Step {
                group: self.group,
                after,
                at: range.start,
                before,
                inserted: inserted.max(usize::from(self.blocks.len() == 1 && inserted == 0)),
                kind,
                removed,
            }),
        }
    }

    /// A place that is there, between two letters.
    fn held(&self, p: Place) -> Place {
        let block = p.block.min(self.blocks.len() - 1);
        let slot = p.slot.min(self.blocks[block].slots() - 1);
        let words = self.blocks[block].words(slot);
        let mut at = p.at.min(words.len());
        while !words.text().is_char_boundary(at) {
            at -= 1;
        }
        // Nobody writes before a number that is counted.
        if let Block::Para(p) = &*self.blocks[block] {
            at = at.max(p.words.lead());
        }
        Place { at, block, slot }
    }
}
