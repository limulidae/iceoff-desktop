//! The whole document laid out, a block at a time and only once each. A block that did not change is never laid out again, so a
//! letter typed into a document of a thousand pages costs what it costs in one of a single page.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use gpui::{RenderImage, Window};
use iceoff_doc::{Block, Editor, Place, Role, Table};
use smallvec::SmallVec;

use crate::look::{self, CAPTION, CELL, MARGIN, POINT, QUOTE, STEP, gap, setting_of};
use crate::set::{Area, Way, Words};
use crate::words;

pub enum Body {
    Para,
    Picture(Option<Arc<RenderImage>>, Area),
    Table(Grid),
}

/// Where the lines of a table are.
pub struct Grid {
    pub columns: Vec<(f32, f32)>,
    pub rows: Vec<(f32, f32)>,
    pub head: bool,
    /// The rows that add up the ones above.
    pub sums: Vec<bool>,
}

impl Grid {
    pub fn cell(&self, slot: usize) -> Area {
        let ((x, w), (y, h)) = (self.columns[slot % self.columns.len()], self.rows[slot / self.columns.len()]);
        Area { h, w, x, y }
    }
}

/// A block as it stands on the sheet, measured from its own top and the left of the column.
pub struct Shown {
    pub body: Body,
    /// The words of each slot and where they begin.
    pub slots: Vec<(f32, f32, Words)>,
    pub height: f32,
}

pub struct Row {
    pub block: Arc<Block>,
    pub shown: Option<Rc<Shown>>,
    pub top: f32,
    /// Known once it is laid out, guessed before.
    height: f32,
    /// Which one it is in its numbered list.
    pub number: usize,
    /// How much is written in it.
    pub length: usize,
}

impl Row {
    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }

    pub fn role(&self) -> Role {
        self.block.as_para().map_or(Role::Body, |p| p.role)
    }
}

/// Where a new page begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub from: f32,
    /// The table that goes on there, whose first row stands above it once more, and how high that is.
    pub head: Option<(usize, f32)>,
}

/// From where to where, and the table it is a later row of.
type Whole = (f32, f32, Option<(usize, f32)>);

/// Where a table's edge or a cell's words begin inside it.
pub const PAD: (f32, f32) = (12., 8.);

/// A picture's file, as long as somebody has it, and what came of drawing it.
type Drawn = (Weak<Vec<u8>>, Option<Arc<RenderImage>>);

#[derive(Default)]
pub struct Sheet {
    pub rows: Vec<Row>,
    width: f32,
    hangs: bool,
    version: Option<u64>,
    /// Pictures drawn from their files, for as long as they are in the document or can come back to it.
    pictures: HashMap<usize, Drawn>,
    /// Rows before this one are laid out.
    done: usize,
    /// The pages after the first.
    pub pages: Vec<Turn>,
    /// How the pages are made to hold a little more than usual.
    pub fit: look::Fit,
    paged: bool,
    /// The paragraph that is being written, which is set finely only once it is left.
    live: Option<usize>,
}

impl Sheet {
    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.rows.last().map_or(0., Row::bottom)
    }

    /// Whether every block is laid out and the pages are known.
    pub fn is_whole(&self) -> bool {
        self.done == self.rows.len() && self.paged
    }

    pub fn length(&self) -> usize {
        self.rows.iter().map(|r| r.length).sum()
    }

    /// Takes in what changed. `hangs` says that there is a margin for numbers to stand in. Blocks that are the same ones as before keep their place's work.
    pub fn sync(&mut self, editor: &Editor, width: f32, hangs: bool) {
        if (self.width - width).abs() > 0.01 || self.hangs != hangs {
            self.hangs = hangs;
            self.width = width;
            for r in &mut self.rows {
                r.shown = None;
            }
            self.done = 0;
            self.paged = false;
            self.place();
        }
        if self.version == Some(editor.version()) {
            return;
        }
        self.version = Some(editor.version());
        self.paged = false;
        let blocks = editor.blocks();
        let same = self.rows.iter().zip(blocks).take_while(|(r, b)| Arc::ptr_eq(&r.block, b)).count();
        let most = self.rows.len().min(blocks.len()) - same;
        let tail = self.rows.iter().rev().zip(blocks.iter().rev()).take(most).take_while(|(r, b)| Arc::ptr_eq(&r.block, b)).count();
        let mut old: Vec<Row> = self.rows.splice(same..self.rows.len() - tail, []).collect();
        let made: Vec<Row> = blocks[same..blocks.len() - tail]
            .iter()
            .map(|b| {
                // A block that was only moved, or that undo brought back, may still be here.
                if let Some(i) = old.iter().position(|r| Arc::ptr_eq(&r.block, b)) {
                    return old.swap_remove(i);
                }
                Row {
                    block: b.clone(),
                    height: guess(b, width),
                    length: b.settled().map_or(0, |b| (0..b.slots()).map(|s| words::length(b.words(s).text())).sum()),
                    number: 0,
                    shown: None,
                    top: 0.,
                }
            })
            .collect();
        self.rows.splice(same..same, made);
        self.done = self.done.min(same);
        self.number();
        self.place();
    }

    fn number(&mut self) {
        let mut counts = [0; look_deepest()];
        for r in &mut self.rows {
            let Some(p) = r.block.as_para().filter(|p| p.role.is_list()) else {
                counts = [0; look_deepest()];
                continue;
            };
            let depth = usize::from(p.depth).min(counts.len() - 1);
            counts[depth + 1..].fill(0);
            if p.role == Role::Number && r.block.is_gone() {
                // The next has its number.
                r.number = 0;
                continue;
            }
            counts[depth] = if p.role == Role::Number { counts[depth] + 1 } else { 0 };
            r.number = counts[depth];
        }
    }

    fn place(&mut self) {
        let mut y = 0.;
        let mut above = None;
        let mut point = false;
        for r in &mut self.rows {
            let role = r.role();
            y += match &*r.block {
                // Points stand as near to each other as those of a list.
                Block::Para(p) if p.words.lead() > 0 && point => gap(Some(Role::Number), Role::Number),
                Block::Para(_) => gap(above, role),
                Block::Picture(_) | Block::Table(_) => match above {
                    None => 0.,
                    Some(a) if a.is_heading() => 10.,
                    Some(_) => 20.,
                },
            };
            r.top = y;
            y += r.height;
            above = Some(role);
            point = r.block.as_para().is_some_and(|p| p.role == Role::Body && p.words.lead() > 0);
            if r.block.as_para().is_none() {
                y += 8.;
            }
        }
    }

    /// Says which paragraph is being written, if one is.
    pub fn write_in(&mut self, block: Option<usize>) {
        if self.live != block
            && let Some(left) = std::mem::replace(&mut self.live, block)
            && let Some(r) = self.rows.get_mut(left)
        {
            r.shown = None;
            self.done = self.done.min(left);
        }
    }

    /// Lays one block out, if it is not yet. True if what is below it moved.
    pub fn lay(&mut self, i: usize, window: &Window) -> bool {
        if self.rows[i].shown.is_some() {
            return false;
        }
        let shown = self.shown(i, window);
        let r = &mut self.rows[i];
        let moved = (r.height - shown.height).abs() > 0.01;
        r.height = shown.height;
        r.shown = Some(Rc::new(shown));
        if moved {
            self.place();
        }
        moved
    }

    /// Lays out some of what is not on the screen, until `enough` says so. True once there is nothing left.
    pub fn lay_more(&mut self, window: &Window, enough: impl Fn() -> bool) -> bool {
        let mut moved = false;
        while self.done < self.rows.len() {
            if self.rows[self.done].shown.is_none() {
                if enough() {
                    break;
                }
                let shown = self.shown(self.done, window);
                let r = &mut self.rows[self.done];
                moved |= (r.height - shown.height).abs() > 0.01;
                r.height = shown.height;
                r.shown = Some(Rc::new(shown));
            }
            self.done += 1;
        }
        if moved {
            self.place();
        }
        self.done == self.rows.len()
    }

    /// Cuts the sheet into pages the way a careful person would: no heading at a page's foot, no single line of a paragraph alone on
    /// either side, no picture or row of a table cut through.
    pub fn paginate(&mut self) {
        // What may not be parted, from where to where, and the table each belongs to unless it is its beginning.
        let mut whole: Vec<Whole> = vec![];
        let mut held = false;
        let mut put = |from: f32, to: f32, head, holds| {
            match whole.last_mut().filter(|_| held) {
                Some(last) => last.1 = to,
                None => whole.push((from, to, head)),
            }
            held = holds;
        };
        for (i, r) in self.rows.iter().enumerate() {
            let Some(shown) = &r.shown else { continue };
            match &shown.body {
                Body::Para => {
                    let words = &shown.slots[0].2;
                    let (n, high) = (words.lines.lines.len(), words.line_height());
                    let heading = r.role().is_heading();
                    // What a paragraph with a colon at its end speaks of comes right after it.
                    let leads = words.rich.text().trim_end().ends_with([':', '：'])
                        && self.rows.get(i + 1).is_some_and(|n| n.role().is_list() || n.block.as_para().is_none());
                    for k in 0..n {
                        let last = k + 1 == n;
                        let holds = if last { heading || leads } else { heading || k == 0 || k + 2 == n };
                        put(r.top + k as f32 * high, r.top + (k + 1) as f32 * high, None, holds);
                    }
                }
                Body::Picture(..) => put(r.top, r.bottom(), None, false),
                Body::Table(g) => {
                    let head = (g.head && g.rows.len() > 2).then_some((i, g.rows[0].1));
                    // One that is not long stays in one piece.
                    let short = shown.height < 300.;
                    for (k, (y, h)) in g.rows.iter().enumerate() {
                        let holds = short || (g.head && k == 0) || g.sums.get(k + 1) == Some(&true);
                        put(r.top + y, r.top + y + h, head.filter(|_| k > 0), holds && k + 1 < g.rows.len());
                    }
                }
            }
        }
        let leaf = look::Leaf::here();
        let cut = |fit: look::Fit| (self.cut(&whole, leaf.holds(fit)), fit);
        let mut best = cut(look::Fit::default());
        // Little on a last page, a signature for one, is taken onto the one before, if a bit less margin, or in a short document letters
        // a bit smaller, are all that takes.
        let last = |pages: &[Turn]| pages.last().map_or(f32::MAX, |p| self.height() - p.from);
        let count = best.0.len();
        if last(&best.0) < leaf.holds(look::Fit::default()) * 0.3 {
            let less = (1..=7_u8).map(|k| look::Fit { less: f32::from(k) * 4., size: 1. });
            let smaller = (1..=if count < 4 { 5_u8 } else { 0 }).map(|k| look::Fit { less: 28., size: 1. - f32::from(k) * 0.016 });
            if let Some(better) = less.chain(smaller).map(cut).find(|(p, _)| p.len() < count) {
                best = better;
            }
        }
        (self.pages, self.fit) = best;
        self.paged = true;
    }

    fn cut(&self, whole: &[Whole], room: f32) -> Vec<Turn> {
        let mut pages: Vec<Turn> = vec![];
        for (from, to, head) in whole.iter().copied() {
            let now = pages.last().copied().unwrap_or(Turn { from: 0., head: None });
            if to - now.from + now.head.map_or(0., |h| h.1) > room && from > now.from {
                pages.push(Turn { from, head });
            }
            // What is longer than a page is cut wherever it has to be.
            loop {
                let now = pages.last().copied().unwrap_or(Turn { from: 0., head: None });
                let room = room - now.head.map_or(0., |h| h.1);
                if to - now.from <= room {
                    break;
                }
                let Some(cut) = self.cut_before(now.from, now.from + room) else { break };
                pages.push(Turn { from: cut, head: None });
            }
        }
        pages
    }

    /// The last place between two heights where a line or a row begins.
    fn cut_before(&self, from: f32, to: f32) -> Option<f32> {
        let mut found = None;
        for r in self.rows[self.row_at(from)..].iter().take_while(|r| r.top <= to) {
            let Some(shown) = &r.shown else { continue };
            let mut try_at = |y: f32| {
                if r.top + y > from + 1. && r.top + y <= to {
                    found = Some(r.top + y);
                }
            };
            match &shown.body {
                Body::Para => (0..shown.slots[0].2.lines.lines.len()).for_each(|k| try_at(k as f32 * shown.slots[0].2.line_height())),
                Body::Picture(..) => try_at(0.),
                Body::Table(g) => g.rows.iter().for_each(|r| try_at(r.0)),
            }
        }
        found
    }

    /// The first row whose bottom is below a height.
    pub fn row_at(&self, y: f32) -> usize {
        self.rows.partition_point(|r| r.bottom() <= y).min(self.rows.len().saturating_sub(1))
    }

    /// Where the caret stands. The block must be laid out.
    pub fn caret(&self, place: Place, late: bool) -> Option<Area> {
        let r = self.rows.get(place.block)?;
        let (x, y, words) = r.shown.as_ref()?.slots.get(place.slot)?;
        Some(words.caret(place.at, late).moved(*x, *y + r.top))
    }

    /// The place nearest to a point.
    pub fn place_at(&mut self, x: f32, y: f32, window: &Window) -> (Place, bool) {
        let mut i = self.row_at(y);
        // Between two blocks it is the nearer one.
        if i > 0 && y < self.rows[i].top && y - self.rows[i - 1].bottom() < self.rows[i].top - y {
            i -= 1;
        }
        self.lay(i, window);
        let r = &self.rows[i];
        let Some(shown) = r.shown.clone() else { return (Place::new(i, 0, 0), false) };
        let slot = match &shown.body {
            Body::Table(g) => {
                let row = g.rows.iter().position(|(top, h)| y - r.top < top + h).unwrap_or(g.rows.len() - 1);
                let column = g.columns.iter().position(|(left, w)| x < left + w).unwrap_or(g.columns.len() - 1);
                row * g.columns.len() + column
            }
            _ => 0,
        };
        let (sx, sy, words) = &shown.slots[slot];
        let (at, late) = words.place(x - sx, y - r.top - sy);
        (Place::new(i, slot, at), late)
    }

    /// The place a line up or down from another, as near as it gets to `goal` across.
    pub fn next_line(&mut self, from: Place, late: bool, down: bool, goal: f32, window: &Window) -> Option<(Place, bool)> {
        self.lay(from.block, window);
        let shown = self.rows[from.block].shown.clone()?;
        let (x, _, words) = &shown.slots[from.slot];
        let line = words.lines.line_of(from.at, late);
        let next = if down { Some(line + 1).filter(|l| *l < words.lines.lines.len()) } else { line.checked_sub(1) };
        if let Some(line) = next {
            let (at, late) = words.place_on(goal - x, line);
            return Some((Place { at, ..from }, late));
        }
        let (block, slot) = match (&shown.body, down) {
            (Body::Table(g), true) if from.slot + g.columns.len() < shown.slots.len() => (from.block, from.slot + g.columns.len()),
            (Body::Table(g), false) if from.slot >= g.columns.len() => (from.block, from.slot - g.columns.len()),
            _ => {
                let block = if down { from.block + 1 } else { from.block.checked_sub(1)? };
                if block >= self.rows.len() {
                    return None;
                }
                self.lay(block, window);
                let next = self.rows[block].shown.clone()?;
                let slot = match &next.body {
                    Body::Table(g) => {
                        let column = g.columns.iter().position(|(l, w)| goal < l + w).unwrap_or(g.columns.len() - 1);
                        if down { column } else { next.slots.len() - g.columns.len() + column }
                    }
                    _ => 0,
                };
                (block, slot)
            }
        };
        let shown = self.rows[block].shown.clone()?;
        let (x, _, words) = &shown.slots[slot];
        let (at, late) = words.place_on(goal - x, if down { 0 } else { words.lines.lines.len() - 1 });
        Some((Place::new(block, slot, at), late))
    }

    fn shown(&mut self, i: usize, window: &Window) -> Shown {
        let (width, live) = (self.width, self.live == Some(i));
        let block = &*self.rows[i].block.clone();
        match block {
            Block::Para(p) => {
                let left = match p.role {
                    Role::Quote => QUOTE,
                    r if r.is_list() => STEP * f32::from(p.depth + 1),
                    Role::Body if p.words.lead() > 0 => POINT + (POINT + 8.) * f32::from(p.depth),
                    _ => 0.,
                };
                let words = Words::new(
                    &p.words,
                    setting_of(p.role),
                    &Way {
                        balance: p.role.is_heading(),
                        figures: false,
                        fine: !live,
                        hang: true,
                        margin: match p.role {
                            Role::Heading(_) if self.hangs => MARGIN,
                            Role::Body => left,
                            _ => 0.,
                        },
                        width: width - left,
                    },
                    window,
                );
                Shown { body: Body::Para, height: words.height(), slots: vec![(left, 0., words)] }
            }
            Block::Picture(p) => {
                let tall = p.size.1 as f32 / p.size.0.max(1) as f32;
                // None is higher than what a page holds beside its caption.
                let w = (width * p.share).max(60.).min((look::Leaf::here().holds(look::Fit::default()) - 60.) / tall);
                let area = Area { h: w * tall, w, x: (width - w) / 2., y: 0. };
                let words =
                    Words::new(&p.caption, CAPTION, &Way { balance: true, figures: false, fine: false, hang: true, margin: 0., width }, window);
                let x = (width - words.end_of(0)) / 2.;
                let y = area.h + 10.;
                let picture = self.picture(&p.file);
                Shown {
                    body: Body::Picture(picture, area),
                    height: y + words.height(),
                    slots: vec![(if p.caption.is_empty() { area.x } else { x }, y, words)],
                }
            }
            Block::Table(t) => table(t, width, window),
        }
    }

    fn picture(&mut self, file: &Arc<Vec<u8>>) -> Option<Arc<RenderImage>> {
        self.pictures.retain(|_, p| p.0.strong_count() > 0);
        self.pictures.entry(Arc::as_ptr(file) as usize).or_insert_with(|| (Arc::downgrade(file), drawn(file))).1.clone()
    }
}

const fn look_deepest() -> usize {
    iceoff_doc::DEEPEST as usize + 1
}

/// About how high a block will be, before its letters are measured.
fn guess(block: &Block, width: f32) -> f32 {
    match block {
        Block::Para(p) => {
            let s = setting_of(p.role);
            let long: f32 = p.words.text().chars().map(|c| if c.is_ascii() { 0.52 } else { 1. }).sum::<f32>() * s.size;
            (long / width).ceil().max(1.) * s.line
        }
        Block::Picture(p) => width * p.share * p.size.1 as f32 / p.size.0.max(1) as f32 + 32.,
        Block::Table(t) => t.rows.len() as f32 * (CELL.line + 2. * PAD.1),
    }
}

fn table(t: &Table, width: f32, window: &Window) -> Shown {
    let mut x = 0.;
    let columns: Vec<(f32, f32)> = t
        .widths
        .iter()
        .map(|w| {
            let c = (x, w * width);
            x += c.1;
            c
        })
        .collect();
    let mut columns = columns;
    // The words of the outer columns stand in line with those above and below the table; the room around them is outside.
    let last = columns.len() - 1;
    columns[0].0 -= PAD.0;
    columns[0].1 += PAD.0;
    columns[last].1 += PAD.0;
    let figures: Vec<bool> = (0..columns.len()).map(|c| t.is_figures(c)).collect();
    let sums: Vec<bool> = t.rows.iter().enumerate().map(|(i, r)| i > 0 && iceoff_doc::is_sum(r[0].text())).collect();
    let (mut slots, mut rows, mut y) = (vec![], vec![], 0.);
    for (i, row) in t.rows.iter().enumerate() {
        let head = t.head && i == 0;
        let setting = if head {
            look::Setting { size: 13.5, weight: gpui::FontWeight::MEDIUM, ..CELL }
        } else if sums[i] {
            look::Setting { weight: gpui::FontWeight::SEMIBOLD, ..CELL }
        } else {
            CELL
        };
        let mut high: f32 = 0.;
        for (c, cell) in row.iter().enumerate() {
            let mut words = Words::new(
                cell,
                setting,
                &Way { balance: false, figures: true, fine: false, hang: false, margin: 0., width: (columns[c].1 - 2. * PAD.0).max(12.) },
                window,
            );
            words.right = figures[c];
            high = high.max(words.height());
            slots.push((columns[c].0 + PAD.0, y + PAD.1, words));
        }
        let h = high + 2. * PAD.1;
        rows.push((y, h));
        y += h;
    }
    Shown { body: Body::Table(Grid { columns, head: t.head, rows, sums }), height: y, slots }
}

/// A picture's file made into points, ready to be painted.
pub fn drawn(file: &[u8]) -> Option<Arc<RenderImage>> {
    let mut points = crate::clip::points_of(file)?;
    // The window wants blue first.
    points.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    let frames: SmallVec<[image::Frame; 1]> = SmallVec::from_elem(image::Frame::new(points), 1);
    Some(Arc::new(RenderImage::new(frames)))
}
