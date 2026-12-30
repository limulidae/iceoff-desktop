//! Ink that has not dried yet. When someone else has written into a document, what they changed is wet: each changed piece still knows the
//! words it took the place of, and can be turned back by itself. Once it is dry it is the document's like any other word.

use std::ops::Range;
use std::sync::Arc;

use crate::block::{Block, Para, Picture, Role, Table};
use crate::editor::Editor;
use crate::place::Place;
use crate::rich::{Look, Rich, words_of};

/// Two texts longer than this together are not compared word by word.
const MOST: usize = 4_000_000;

/// The pairs that stay when one list is made into another: as many as there can be, in order.
fn pairs(a: usize, b: usize, alike: impl Fn(usize, usize) -> f32) -> Vec<(usize, usize)> {
    if a == 0 || b == 0 || a * b > MOST {
        return vec![];
    }
    let mut best = vec![0_f32; (a + 1) * (b + 1)];
    let at = |i: usize, j: usize| i * (b + 1) + j;
    let mut score = vec![0_f32; a * b];
    for i in (0..a).rev() {
        for j in (0..b).rev() {
            let s = alike(i, j);
            score[i * b + j] = s;
            let kept = if s > 0. { s + best[at(i + 1, j + 1)] } else { 0. };
            best[at(i, j)] = kept.max(best[at(i + 1, j)]).max(best[at(i, j + 1)]);
        }
    }
    let (mut i, mut j, mut made) = (0, 0, vec![]);
    while i < a && j < b {
        let s = score[i * b + j];
        if s > 0. && best[at(i, j)] <= s + best[at(i + 1, j + 1)] + 1e-4 {
            made.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[at(i + 1, j)] >= best[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    made
}

/// What of a look someone else can see in plain text, and so could have changed.
fn seen(l: &Look) -> (bool, bool, bool, bool, bool, Option<&str>) {
    (l.bold, l.italic, l.underline, l.strike, l.marker.is_some(), l.link.as_deref())
}

struct Words<'a> {
    rich: &'a Rich,
    cuts: Vec<Range<usize>>,
}

impl<'a> Words<'a> {
    fn of(rich: &'a Rich) -> Self {
        Self { cuts: words_of(rich.text()), rich }
    }

    fn text(&self, i: usize) -> &'a str {
        &self.rich.text()[self.cuts[i].clone()]
    }

    fn is_same(&self, i: usize, other: &Self, j: usize) -> bool {
        let looks = |w: &Self, i: usize| {
            w.rich.runs_in(w.cuts[i].clone()).map(|(_, l)| seen(l)).next().map(|s| (s.0, s.1, s.2, s.3, s.4, s.5.map(str::to_owned)))
        };
        self.text(i) == other.text(j) && looks(self, i) == looks(other, j)
    }

    fn bytes(&self, words: &Range<usize>) -> Range<usize> {
        let end = |i: usize| self.cuts.get(i).map_or(self.rich.len(), |c| c.start);
        end(words.start)..end(words.end)
    }
}

/// `new` as it is, with what is not in `old` still wet.
pub fn soak_words(old: &Rich, new: &Rich) -> Rich {
    let (a, b) = (Words::of(old), Words::of(new));
    let kept = pairs(a.cuts.len(), b.cuts.len(), |i, j| if a.is_same(i, &b, j) { if a.text(i).trim().is_empty() { 0.2 } else { 1. } } else { 0. });
    // What lies between the pairs changed.
    let mut changes: Vec<(Range<usize>, Range<usize>)> = vec![];
    let (mut i, mut j) = (0, 0);
    for (ki, kj) in kept.iter().copied().chain([(a.cuts.len(), b.cuts.len())]) {
        if ki > i || kj > j {
            // Two changes with only a sign or a space between them are one.
            let near = changes.last().is_some_and(|l: &(Range<usize>, Range<usize>)| {
                j - l.1.end <= 1 && b.cuts[l.1.end..j].iter().all(|c| !new.text()[c.clone()].chars().any(char::is_alphanumeric))
            });
            match changes.last_mut().filter(|_| near) {
                Some(l) => (l.0.end, l.1.end) = (ki, kj),
                None => changes.push((i..ki, j..kj)),
            }
        }
        (i, j) = (ki + 1, kj + 1);
    }
    // Words that were only taken out leave nothing to point at: the word after them, or before, stands for them.
    for k in 0..changes.len() {
        if changes[k].1.is_empty() && !b.cuts.is_empty() {
            let next = changes.get(k + 1).map_or(b.cuts.len(), |n| n.1.start);
            let c = &mut changes[k];
            if c.1.end < next {
                (c.0.end, c.1.end) = (c.0.end + 1, c.1.end + 1);
            } else if c.1.start > 0 && c.0.start > 0 {
                (c.0.start, c.1.start) = (c.0.start - 1, c.1.start - 1);
            }
        }
    }
    let mut made = Rich::default();
    let mut from = 0;
    for (was, is) in changes {
        let (was, is) = (a.bytes(&was), b.bytes(&is));
        // What stayed keeps every look it had, those included that plain text cannot say.
        made.push(&old.slice(from..was.start));
        let other = Arc::new(old.slice(was.clone()));
        let mut piece = new.slice(is.clone());
        piece.change(0..piece.len(), |l| l.wet = Some(other.clone()));
        made.push(&piece);
        from = was.end;
    }
    made.push(&old.slice(from..old.len()));
    made
}

fn all_wet(words: &Rich) -> Rich {
    let mut made = words.clone();
    let none = Arc::new(Rich::default());
    made.change(0..made.len(), |l| l.wet = Some(none.clone()));
    made
}

fn soak_block(old: &Block, new: &Block) -> Option<Block> {
    match (old, new) {
        (Block::Para(a), Block::Para(b)) => Some(Block::Para(Para { words: soak_words(&a.words, &b.words), ..b.clone() })),
        (Block::Picture(a), Block::Picture(b)) => Some(Block::Picture(Picture { caption: soak_words(&a.caption, &b.caption), ..a.clone() })),
        (Block::Table(a), Block::Table(b)) if a.columns() == b.columns() => {
            let mut rows = vec![];
            let kept =
                pairs(a.rows.len(), b.rows.len(), |i, j| a.rows[i].iter().zip(&b.rows[j]).filter(|(x, y)| x.text() == y.text()).count() as f32);
            for (j, row) in b.rows.iter().enumerate() {
                let was = kept.iter().find(|k| k.1 == j).map(|k| &a.rows[k.0]);
                rows.push(row.iter().enumerate().map(|(c, w)| was.map_or_else(|| all_wet(w), |r| soak_words(&r[c], w))).collect());
            }
            Some(Block::Table(Table { rows, ..a.clone() }))
        }
        _ => None,
    }
}

fn new_block(new: Block) -> Block {
    let mut new = new;
    for s in 0..new.slots() {
        let w = new.words_mut(s);
        *w = all_wet(w);
    }
    new
}

/// How alike two blocks are, from 0 to 2.
fn alike(a: &Block, b: &Block) -> f32 {
    match (a, b) {
        (Block::Picture(a), Block::Picture(b)) => f32::from(u8::from(Arc::ptr_eq(&a.file, &b.file) || a.file == b.file)) * 2.,
        (Block::Table(a), Block::Table(b)) => f32::from(u8::from(a.columns() == b.columns())),
        (Block::Para(a), Block::Para(b)) => {
            if a.words.text() == b.words.text() {
                return 2.;
            }
            let (x, y) = (words_of(a.words.text()), words_of(b.words.text()));
            let of = |t: &Rich, r: &Range<usize>| t.text()[r.clone()].to_owned();
            let had: std::collections::HashSet<String> = x.iter().map(|r| of(&a.words, r)).collect();
            let same = y.iter().filter(|r| had.contains(&of(&b.words, r))).count() as f32;
            let share = 2. * same / (x.len() + y.len()).max(1) as f32;
            // A line rewritten in the same place is still that line.
            0.05 + share.min(1.) + if a.role == b.role { 0.2 } else { 0. }
        }
        _ => 0.,
    }
}

/// `new` in place of `old`, wet where it differs. With `partly`, more of `new` is still to come: what of `old` it has not reached stays.
pub fn soak(old: &[Arc<Block>], new: &[Block], partly: bool) -> Vec<Arc<Block>> {
    // An empty line that is written on is all new.
    let blank = old.iter().all(|b| b.is_empty() && b.as_para().is_some());
    let kept = if blank { vec![] } else { pairs(old.len(), new.len(), |i, j| alike(&old[i], &new[j])) };
    let mut made = vec![];
    for (j, block) in new.iter().enumerate() {
        let was = kept.iter().find(|k| k.1 == j).map(|k| &old[k.0]);
        match was.and_then(|w| Some((w, soak_block(w, block)?))) {
            Some((was, soaked)) if soaked == **was => made.push(was.clone()),
            Some((_, soaked)) => made.push(Arc::new(soaked)),
            None => made.push(Arc::new(new_block(block.clone()))),
        }
    }
    if partly && !blank {
        made.extend(old[kept.last().map_or(0, |k| k.0 + 1)..].iter().cloned());
    }
    made
}

/// Where in some words the ink is wet: each piece, and what stood there before.
pub fn wet_in(words: &Rich) -> impl Iterator<Item = (Range<usize>, &Arc<Rich>)> {
    words.runs_in(0..words.len()).filter_map(|(r, l)| Some((r, l.wet.as_ref()?)))
}

pub(crate) fn dry(block: &mut Block) {
    for s in 0..block.slots() {
        let words = block.words_mut(s);
        words.change(0..words.len(), |l| l.wet = None);
    }
}

fn is_wet(block: &Block) -> bool {
    (0..block.slots()).any(|s| wet_in(block.words(s)).next().is_some())
}

impl Editor {
    /// The stretches of blocks with wet ink on them.
    pub fn wet(&self) -> Vec<Range<usize>> {
        let mut made: Vec<Range<usize>> = vec![];
        for (i, _) in self.blocks().iter().enumerate().filter(|(_, b)| is_wet(b)) {
            // What was changed in one go has unchanged lines in it; those a line apart belong together.
            match made.last_mut().filter(|l| i - l.end <= 1) {
                Some(l) => l.end = i + 1,
                None => made.push(i..i + 1),
            }
        }
        made
    }

    /// The whole of the wet piece at a place. It may be of several looks.
    pub fn wet_at(&self, p: Place) -> Option<(Range<usize>, Arc<Rich>)> {
        let words = self.blocks().get(p.block)?.words(p.slot);
        let pieces: Vec<_> = wet_in(words).collect();
        let k = pieces.iter().position(|(r, _)| r.contains(&p.at))?;
        let other = pieces[k].1;
        let mut whole = pieces[k].0.clone();
        for (r, _) in pieces[..k].iter().rev().take_while(|(_, o)| Arc::ptr_eq(o, other)) {
            whole.start = r.start;
        }
        for (r, _) in pieces[k + 1..].iter().take_while(|(_, o)| Arc::ptr_eq(o, other)) {
            whole.end = r.end;
        }
        Some((whole, other.clone()))
    }

    /// Turns one wet piece into what stood there before, or back again.
    pub fn flip(&mut self, p: Place) {
        let Some((range, other)) = self.wet_at(p) else { return };
        let mut block = (*self.blocks()[p.block]).clone();
        let words = block.words_mut(p.slot);
        let mut now = words.slice(range.clone());
        now.change(0..now.len(), |l| l.wet = None);
        let mut back = (*other).clone();
        let now = Arc::new(now);
        back.change(0..back.len(), |l| l.wet = Some(now.clone()));
        words.splice(range, &back);
        let gone = block.is_empty() && block.as_para().is_some() && self.blocks().len() > 1;
        self.exchange(p.block..p.block + 1, if gone { vec![] } else { vec![Arc::new(block)] }, 0);
    }

    /// Puts back what stood there before any of the wet ink on some blocks.
    pub fn unwet(&mut self, blocks: Range<usize>) {
        let mut made = vec![];
        for b in &self.blocks()[blocks.clone()] {
            if !is_wet(b) {
                made.push(b.clone());
                continue;
            }
            let mut block = (**b).clone();
            for s in 0..block.slots() {
                let words = block.words_mut(s);
                let mut back = Rich::default();
                let mut last: Option<Arc<Rich>> = None;
                for (r, l) in words.runs_in(0..words.len()) {
                    match &l.wet {
                        Some(o) if last.as_ref().is_some_and(|l| Arc::ptr_eq(l, o)) => {}
                        Some(o) => back.push(o),
                        None => back.push(&words.slice(r)),
                    }
                    last.clone_from(&l.wet);
                }
                *words = back;
            }
            if !(block.is_empty() && block.as_para().is_some_and(|p| p.role != Role::Title)) {
                made.push(Arc::new(block));
            }
        }
        self.exchange(blocks, made, 0);
    }

    /// Lets the ink on some blocks dry. Nothing changes but that.
    pub fn dry(&mut self, blocks: Range<usize>) {
        self.each_block(blocks, |b| {
            if is_wet(b) {
                let mut block = (**b).clone();
                dry(&mut block);
                *b = Arc::new(block);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wet(old: &str, new: &str) -> Vec<(String, String)> {
        let made = soak_words(&old.into(), &new.into());
        assert_eq!(made.text(), new);
        wet_in(&made).map(|(r, o)| (made.text()[r].to_owned(), o.text().to_owned())).collect()
    }

    fn of(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    }

    #[test]
    fn only_what_changed_is_wet() {
        assert_eq!(wet("the cat sat on the mat", "the dog sat on the mat"), of(&[("dog", "cat")]));
        assert_eq!(wet("湖水在冬天結冰", "湖水在夏天結冰"), of(&[("夏天", "冬天")]));
        assert_eq!(wet("same", "same"), vec![]);
        // Taken out: the word after stands for it.
        assert_eq!(wet("a very big lake", "a big lake"), of(&[("big", "very big")]));
        assert_eq!(wet("end of it all", "end of it"), of(&[("it", "it all")]));
    }

    #[test]
    fn what_stays_keeps_its_looks() {
        let mut old = Rich::plain("blue lake");
        old.change(0..4, |l| l.marker = Some(crate::Marker::Pink));
        let mut new = Rich::plain("blue river");
        new.change(0..4, |l| l.marker = Some(crate::Marker::Yellow));
        let made = soak_words(&old, &new);
        assert_eq!(made.runs()[0].look.marker, Some(crate::Marker::Pink));
    }

    #[test]
    fn a_piece_turns_back_and_forth() {
        let mut e = Editor::new(vec![Block::para(Role::Body, "the cat sat")]);
        let new = soak(e.blocks(), &[Block::para(Role::Body, "the dog sat"), Block::para(Role::Body, "More.")], false);
        e.exchange(0..1, new, 0);
        assert_eq!(e.wet(), vec![0..2]);
        e.flip(Place::new(0, 0, 5));
        assert_eq!(e.blocks()[0].words(0).text(), "the cat sat");
        e.flip(Place::new(0, 0, 5));
        assert_eq!(e.blocks()[0].words(0).text(), "the dog sat");
        // A line that is all new goes away.
        e.flip(Place::new(1, 0, 2));
        assert_eq!(e.blocks().len(), 1);
        e.unwet(0..1);
        assert_eq!(e.blocks()[0].words(0).text(), "the cat sat");
        assert!(e.wet().is_empty());
    }

    #[test]
    fn what_has_not_been_reached_stays() {
        let old: Vec<_> = ["one lake", "two rivers", "three seas"].iter().map(|t| Arc::new(Block::para(Role::Body, *t))).collect();
        let made = soak(&old, &[Block::para(Role::Body, "one big lake")], true);
        let texts: Vec<_> = made.iter().map(|b| b.words(0).text()).collect();
        assert_eq!(texts, ["one big lake", "two rivers", "three seas"]);
        assert!(Arc::ptr_eq(&made[2], &old[2]));
    }

    #[test]
    fn drying_is_no_step_to_undo() {
        let mut e = Editor::new(vec![Block::para(Role::Body, "the cat")]);
        let new = soak(e.blocks(), &[Block::para(Role::Body, "the dog")], false);
        let group = e.new_group();
        e.exchange(0..1, new, group);
        e.dry(0..1);
        assert!(e.wet().is_empty());
        e.undo();
        assert_eq!(e.blocks()[0].words(0).text(), "the cat");
    }
}
