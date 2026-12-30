//! Ink that has not dried yet. When someone else has written into a document, what they changed is wet: each changed piece still knows the
//! words it took the place of, and can be turned back by itself. What they took out
//! stands there, struck through, so that nothing goes without the person seeing it. Once the ink is dry it is the document's like any other word.

use std::ops::Range;
use std::sync::Arc;

use crate::block::{Block, Para, Picture, Table, is_row_gone};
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
        let gone = self.rich.runs_in(self.cuts[i].clone()).any(|(_, l)| l.gone);
        !gone && self.text(i) == other.text(j) && looks(self, i) == looks(other, j)
    }

    fn bytes(&self, words: &Range<usize>) -> Range<usize> {
        let end = |i: usize| self.cuts.get(i).map_or(self.rich.len(), |c| c.start);
        end(words.start)..end(words.end)
    }
}

/// Words that were taken out.
fn struck(old: &Rich) -> Rich {
    let mut made = old.original();
    let none = Arc::new(Rich::default());
    made.change(0..made.len(), |l| (l.wet, l.gone) = (Some(none.clone()), true));
    made
}

/// `new` as it is, with what is not in `old` still wet and what is no longer in it struck through.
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
                kj > j
                    && !l.1.is_empty()
                    && j - l.1.end <= 1
                    && b.cuts[l.1.end..j].iter().all(|c| !new.text()[c.clone()].chars().any(char::is_alphanumeric))
            });
            match changes.last_mut().filter(|_| near) {
                Some(l) => (l.0.end, l.1.end) = (ki, kj),
                None => changes.push((i..ki, j..kj)),
            }
        }
        (i, j) = (ki + 1, kj + 1);
    }
    let mut made = Rich::default();
    let mut from = 0;
    for (was, is) in changes {
        let (was, is) = (a.bytes(&was), b.bytes(&is));
        // What stayed keeps every look it had, those included that plain text cannot say.
        made.push(&old.slice(from..was.start));
        let before = old.slice(was.clone());
        from = was.end;
        if is.is_empty() {
            made.push(&struck(&before));
            continue;
        }
        let other = Arc::new(before.original());
        let mut piece = new.slice(is.clone());
        piece.change(0..piece.len(), |l| l.wet = Some(other.clone()));
        made.push(&piece);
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

/// What comes next when one list is made into another.
enum Step {
    /// One of the old that is no more.
    Gone(usize),
    /// One of the new, and which of the old it was.
    New(Option<usize>, usize),
}

/// Each of the new in its order, and before what took its place each of the old that is no more. With `partly`, what of the old lies
/// behind the last that is still there is not said.
fn woven(kept: &[(usize, usize)], old: usize, new: usize, partly: bool) -> Vec<Step> {
    let mut made = vec![];
    let mut from = 0;
    for j in 0..new {
        let next = kept.iter().find(|k| k.1 >= j);
        let to = next.map_or(if partly { from } else { old }, |k| k.0);
        made.extend((from..to).map(Step::Gone));
        let was = next.filter(|k| k.1 == j).map(|k| k.0);
        made.push(Step::New(was, j));
        from = to + usize::from(was.is_some());
    }
    if !partly {
        made.extend((from..old).map(Step::Gone));
    }
    made
}

fn soak_block(old: &Block, new: &Block) -> Option<Block> {
    let led;
    let new = match (old, new) {
        // A number that Word counts stays, whether the new words have it, have it as a list's or have it not.
        (Block::Para(a), Block::Para(b)) if a.words.lead() > 0 && (b.role == a.role || b.role == crate::block::Role::Number) => {
            let lead = &a.words.text()[..a.words.lead()];
            let words = if b.words.text().starts_with(lead) { b.words.slice(lead.len()..b.words.len()) } else { b.words.clone() };
            led = Block::Para(crate::block::Para { words: words.led(&a.words), ..a.clone() });
            &led
        }
        _ => new,
    };
    match (old, new) {
        (Block::Para(a), Block::Para(b)) => Some(Block::Para(Para { words: soak_words(&a.words, &b.words), ..b.clone() })),
        (Block::Picture(a), Block::Picture(b)) => Some(Block::Picture(Picture { caption: soak_words(&a.caption, &b.caption), ..a.clone() })),
        (Block::Table(a), Block::Table(b)) if a.columns() == b.columns() => {
            let kept =
                pairs(a.rows.len(), b.rows.len(), |i, j| a.rows[i].iter().zip(&b.rows[j]).filter(|(x, y)| x.text() == y.text()).count() as f32);
            let rows = woven(&kept, a.rows.len(), b.rows.len(), false).into_iter().filter_map(|step| match step {
                Step::Gone(i) => Some(a.rows[i].iter().map(struck).collect()).filter(|r: &Vec<Rich>| is_row_gone(r)),
                Step::New(None, j) => Some(b.rows[j].iter().map(all_wet).collect()),
                Step::New(Some(i), j) => Some(a.rows[i].iter().zip(&b.rows[j]).map(|(x, y)| soak_words(x, y)).collect()),
            });
            let rows = rows.collect();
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

/// A block that was taken out. A picture never is: only the person can do that.
fn gone_block(old: &Arc<Block>) -> Option<Arc<Block>> {
    if matches!(**old, Block::Picture(_)) {
        return Some(old.clone());
    }
    let mut made = old.original()?;
    for s in 0..made.slots() {
        let w = made.words_mut(s);
        *w = struck(w);
    }
    made.is_gone().then(|| Arc::new(made))
}

/// How alike two blocks are, from 0 to 2.
fn alike(a: &Block, b: &Block) -> f32 {
    match (a, b) {
        (Block::Picture(a), Block::Picture(b)) => f32::from(u8::from(Arc::ptr_eq(&a.file, &b.file) || a.file == b.file)) * 2.,
        (Block::Table(a), Block::Table(b)) => f32::from(u8::from(a.columns() == b.columns())),
        (Block::Para(a), Block::Para(b)) => {
            if a.words.is_gone() {
                return 0.;
            }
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
    for step in woven(&kept, old.len(), new.len(), partly) {
        match step {
            Step::Gone(i) => made.extend(gone_block(&old[i])),
            Step::New(was, j) => {
                let soaked = was.and_then(|i| Some((&old[i], soak_block(&old[i], &new[j])?)));
                match soaked {
                    Some((was, soaked)) if soaked == **was => made.push(was.clone()),
                    Some((_, soaked)) => made.push(Arc::new(soaked)),
                    None => {
                        made.extend(was.and_then(|i| gone_block(&old[i])));
                        made.push(Arc::new(new_block(new[j].clone())));
                    }
                }
            }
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
        if words.runs_in(range.clone()).any(|(_, l)| l.gone) {
            // What was taken out is simply back.
            words.change(range, |l| (l.wet, l.gone) = (None, false));
            return self.exchange(p.block..p.block + 1, vec![Arc::new(block)], 0);
        }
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
        self.each_as(blocks, 0, Block::original);
    }

    /// Lets the ink on some stretches of blocks dry. Where nothing was taken out, that changes nothing in the document.
    pub fn dry_all(&mut self, mut places: Vec<Range<usize>>) {
        let group = self.new_group();
        // From the end, so that what goes away moves none of the others.
        places.sort_by_key(|p| std::cmp::Reverse(p.start));
        for blocks in places {
            self.dry_in(blocks, group);
        }
    }

    pub fn dry(&mut self, blocks: Range<usize>) {
        self.dry_in(blocks, 0);
    }

    fn dry_in(&mut self, blocks: Range<usize>, group: u64) {
        let gone = |b: &Block| (0..b.slots()).any(|s| b.words(s).runs().iter().any(|r| r.look.gone));
        if self.blocks()[blocks.clone()].iter().any(|b| gone(b)) {
            return self.each_as(blocks, group, Block::settled);
        }
        self.each_block(blocks, |b| {
            if is_wet(b)
                && let Some(settled) = b.settled()
            {
                *b = Arc::new(settled);
            }
        });
    }

    fn each_as(&mut self, blocks: Range<usize>, group: u64, of: impl Fn(&Block) -> Option<Block>) {
        let made = self.blocks()[blocks.clone()].iter();
        let mut made: Vec<_> = made.filter_map(|b| if is_wet(b) { of(b).map(Arc::new) } else { Some(b.clone()) }).collect();
        if made.is_empty() && blocks.len() == self.blocks().len() {
            made.push(Arc::default());
        }
        self.exchange(blocks, made, group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Role;

    fn wet(old: &str, new: &str) -> Vec<(String, String)> {
        let made = soak_words(&old.into(), &new.into());
        assert_eq!((made.settled().text(), made.original().text()), (new, old));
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
        // Taken out: it is struck through.
        assert_eq!(wet("a very big lake", "a big lake"), of(&[("very ", "")]));
        assert_eq!(wet("end of it all", "end of it"), of(&[(" all", "")]));
        assert_eq!(wet("不在此限。保證金依第四條返還。", "不在此限。"), of(&[("保證金依第四條返還。", "")]));
    }

    #[test]
    fn nothing_goes_unseen() {
        let blocks = |t: &[&str]| -> Vec<Block> { t.iter().map(|t| Block::para(Role::Body, *t)).collect() };
        let seen = |e: &Editor| e.blocks().iter().map(|b| (b.words(0).text().to_owned(), b.is_gone())).collect::<Vec<_>>();
        let start = ["the first thing", "a second one here", "and the last"];
        let mut e = Editor::new(blocks(&start));
        let new = soak(e.blocks(), &blocks(&["the first thing", "and the last"]), false);
        e.exchange(0..3, new, 0);
        assert_eq!(seen(&e), start.iter().enumerate().map(|(i, t)| ((*t).to_owned(), i == 1)).collect::<Vec<_>>());
        // Asked again, it is still the first text that comes back.
        let new = soak(e.blocks(), &blocks(&["the only thing"]), false);
        e.exchange(0..3, new, 0);
        let second = e.new_group();
        e.exchange(0..0, vec![], second);
        let mut back = Editor::new(e.blocks().iter().map(|b| (**b).clone()).collect());
        back.unwet(0..back.blocks().len());
        assert_eq!(seen(&back), start.iter().map(|t| ((*t).to_owned(), false)).collect::<Vec<_>>());
        e.dry(0..e.blocks().len());
        assert_eq!(seen(&e), [("the only thing".to_owned(), false)]);
        e.undo();
        assert_eq!(e.blocks().len(), 3);
        // Put back by itself.
        e.flip(Place::new(1, 0, 3));
        assert_eq!(seen(&e)[1], (start[1].to_owned(), false));
    }

    #[test]
    fn a_row_taken_out_is_seen() {
        let table = |rows: &[&[&str]]| {
            Block::Table(Table {
                head: true,
                rows: rows.iter().map(|r| r.iter().map(|c| Rich::plain(c)).collect()).collect(),
                widths: vec![0.5, 0.5],
            })
        };
        let old = table(&[&["Rent", "10"], &["Car", "20"], &["Sum", "30"]]);
        let mut e = Editor::new(vec![old.clone()]);
        let new = soak(e.blocks(), &[table(&[&["Rent", "10"], &["Sum", "10"]])], false);
        e.exchange(0..1, new, 0);
        assert_eq!(e.blocks()[0].as_table().unwrap().rows.len(), 3);
        assert_eq!(e.blocks()[0].original(), Some(old));
        e.dry(0..1);
        assert_eq!(e.blocks()[0].as_table().unwrap().rows.len(), 2);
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
