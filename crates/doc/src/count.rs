//! The numbers people put before headings: 第三條, 四、, 2.1. They are told from the names, and when a chapter is moved they are counted
//! again, along with what the text says of them elsewhere.

use std::ops::Range;
use std::sync::Arc;

use crate::block::Block;
use crate::editor::Editor;
use crate::rich::Rich;
use crate::wet::soak;

const UNITS: [char; 9] = ['條', '章', '節', '篇', '部', '項', '款', '条', '节'];
const ONES: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];

/// A heading's number.
#[derive(Clone, Debug, PartialEq)]
struct Number {
    /// Up to where it stands before the name.
    end: usize,
    /// Its last count: the 1 in 2.1.
    at: Range<usize>,
    n: usize,
    chinese: bool,
}

fn is_count(c: char) -> bool {
    c.is_ascii_digit() || ONES.contains(&c) || matches!(c, '十' | '百' | '〇' | '○')
}

/// What a count in Chinese or in figures comes to.
fn value(text: &str) -> Option<usize> {
    if text.is_empty() {
        return None;
    }
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok();
    }
    let (mut whole, mut one) = (0, None);
    for c in text.chars() {
        match c {
            '百' | '十' => whole += one.take().unwrap_or(1) * if c == '百' { 100 } else { 10 },
            '〇' | '○' | '零' => one = None,
            c => {
                if one.is_some() {
                    return None;
                }
                one = Some(ONES.iter().position(|o| *o == c)?);
            }
        }
    }
    Some(whole + one.unwrap_or(0))
}

/// The same the other way: 12 is 十二.
fn written(n: usize, chinese: bool) -> String {
    if !chinese || n >= 1000 {
        return n.to_string();
    }
    let (hundreds, tens, ones) = (n / 100, n / 10 % 10, n % 10);
    let mut made = String::new();
    if hundreds > 0 {
        made.extend([ONES[hundreds], '百']);
        if tens == 0 && ones > 0 {
            made.push('零');
        }
    }
    if tens > 0 {
        if tens > 1 || hundreds > 0 {
            made.push(ONES[tens]);
        }
        made.push('十');
    }
    if ones > 0 || n == 0 {
        made.push(ONES[ones]);
    }
    made
}

fn number_of(text: &str) -> Option<Number> {
    let at = |rest: &str| text.len() - rest.len();
    let blank = |rest: &str| rest.trim_start_matches([' ', '\u{3000}', '\u{a0}']).len();
    let counts = |t: &str| t.len() - t.trim_start_matches(is_count).len();
    let first = text.chars().next()?;
    let (from, rest) = if let Some(t) = text.strip_prefix('第') {
        let n = counts(t);
        let rest = t[n..].strip_prefix(UNITS)?;
        // 第三條 has a name after a space; 第三條的 goes on as a sentence.
        if n == 0 || blank(rest) == rest.len() {
            return None;
        }
        (at(t)..at(t) + n, rest)
    } else if let Some(t) = text.strip_prefix(['(', '（']) {
        let n = counts(t);
        (at(t)..at(t) + n, t[n..].strip_prefix([')', '）'])?)
    } else if first.is_ascii_digit() {
        // 2026 is a year and 3 people are no chapter: a number has a point, or few digits and a space after.
        let t = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let own = text[..at(t)].trim_end_matches('.');
        let last = own.rfind('.').map_or(0, |i| i + 1);
        let rest = match t.strip_prefix(['、', '．']) {
            Some(t) => t,
            None if blank(t) < t.len() && (text[..at(t)].contains('.') || own.len() < 3) => t,
            None => return None,
        };
        (last..own.len(), rest)
    } else {
        let n = counts(text);
        (0..n, text[n..].strip_prefix('、').filter(|_| n > 0)?)
    };
    let end = text.len() - blank(rest);
    let n = value(&text[from.clone()])?;
    (end < text.len()).then(|| Number { chinese: !text[from.clone()].bytes().all(|b| b.is_ascii_digit()), at: from, end, n })
}

/// A number as it is written in Chinese: 12 is 十二.
pub fn in_chinese(n: usize) -> String {
    written(n, true)
}

/// How much of a heading is its number, the space after it included. Nothing where there is only that.
pub fn numbered(text: &str) -> usize {
    number_of(text).map_or(0, |n| n.end)
}

/// A heading's old count and its new one, and the blocks among which that count holds.
struct Told {
    unit: char,
    old: usize,
    new: usize,
    among: Range<usize>,
}

/// What an article was called and is now, as someone at a block speaks of it. Nothing where that could be more than one.
fn meant(told: &[Told], unit: char, old: usize, block: usize) -> Option<&Told> {
    let mut all = told.iter().filter(|t| t.unit == unit && t.old == old);
    let near = all.clone().find(|t| t.among.contains(&block));
    near.or_else(|| all.next().filter(|_| all.next().is_none()))
}

/// Where a text speaks of the one before or the next, 前條, 前二條 or 次條: how many before, and none for the next.
fn neighbours(text: &str, unit: char) -> Vec<(Range<usize>, Option<usize>)> {
    let mut made = vec![];
    for (i, c) in text.char_indices().filter(|(_, c)| matches!(c, '前' | '次')) {
        let t = &text[i + c.len_utf8()..];
        let n = t.len() - t.trim_start_matches(is_count).len();
        let Some(rest) = t[n..].strip_prefix(unit) else { continue };
        // 以前條件 and 前章程 are other words, and 每次 is one too.
        if rest.starts_with(['例', '件', '款', '程', '目', '文', '約', '约'])
            || text[..i]
                .ends_with(['以', '之', '日', '事', '先', '從', '从', '目', '提', '面', '當', '当', '年', '每', '一', '本', '該', '该', '再', '首'])
        {
            continue;
        }
        let many = if n == 0 { Some(1) } else { value(&t[..n]) };
        if let Some(many) = many.filter(|m| (1..=9).contains(m) && (c == '前' || n == 0)) {
            made.push((i..text.len() - rest.len(), (c == '前').then_some(many)));
        }
    }
    made
}

/// Several articles by their names: 第三條及第四條, 第三條至第六條.
fn several(mut all: Vec<usize>, unit: char, chinese: bool) -> String {
    all.sort_unstable();
    let name = |n: &usize| format!("第{}{unit}", written(*n, chinese));
    match &all[..] {
        [one] => name(one),
        [first, .., last] if all.len() > 2 && last - first + 1 == all.len() => format!("{}至{}", name(first), name(last)),
        [before @ .., last] => format!("{}及{}", before.iter().map(name).collect::<Vec<_>>().join("、"), name(last)),
        [] => String::new(),
    }
}

/// Where a text speaks of 第四條, by its own count.
fn mentions(text: &str, unit: char) -> Vec<(Range<usize>, usize, bool)> {
    let mut made = vec![];
    for (i, _) in text.match_indices('第') {
        let from = i + '第'.len_utf8();
        let t = &text[from..];
        let n = t.len() - t.trim_start_matches(is_count).len();
        // Another law's articles keep their numbers.
        let before = text[..i].trim_end();
        let own = ["本契約", "本合約", "本辦法", "本規則", "本章程", "本法", "本约", "本合同"].iter().any(|o| before.ends_with(o));
        let others = before.ends_with(['法', '例', '則', '程', '約', '則', '》', '」', '约', '则']) && !own;
        if t[n..].starts_with(unit)
            && !others
            && let Some(v) = value(&t[..n])
        {
            made.push((from..from + n, v, !t[..n].bytes().all(|b| b.is_ascii_digit())));
        }
    }
    made
}

impl Editor {
    /// Moves a chapter to stand before the block at `to`. Where the chapters were numbered one after the other they are again, and where
    /// the text spoke of one by its number it speaks of the same one still. That is wet ink: the person sees what was changed for them.
    /// Gives how many such places there are.
    pub fn carry_chapter(&mut self, blocks: Range<usize>, to: usize) -> usize {
        self.together(|e| {
            e.carry(blocks, to);
            e.count_again()
        })
    }

    fn count_again(&mut self) -> usize {
        let levels: Vec<Option<u8>> = (0..self.blocks().len()).map(|i| self.level(i).filter(|l| *l > 0 && !self.blocks()[i].is_gone())).collect();
        let mut words: Vec<Option<Rich>> = vec![None; levels.len()];
        // What each article was called, and what it is called now.
        let mut told: Vec<Told> = vec![];
        for level in 1..=3 {
            // The articles of a law go on counting from one chapter to the next.
            let whole: Vec<usize> = (0..levels.len()).filter(|i| levels[*i] == Some(level)).collect();
            if self.count(&whole, 0..levels.len(), &mut words, &mut told) {
                continue;
            }
            let (mut group, mut from): (Vec<usize>, usize) = (vec![], 0);
            for i in 0..=levels.len() {
                let here = levels.get(i).copied().flatten();
                if here == Some(level) {
                    group.push(i);
                }
                if i == levels.len() || here.is_some_and(|l| l < level) {
                    self.count(&std::mem::take(&mut group), from..i, &mut words, &mut told);
                    from = i;
                }
            }
        }
        // 2.1 follows its chapter when that becomes the third.
        let mut chapter: Option<(String, String)> = None;
        for i in 0..levels.len() {
            let Some(level) = levels[i] else { continue };
            let old = self.blocks()[i].words(0).text().to_owned();
            let new = words[i].as_ref().map_or(old.clone(), |w| w.text().to_owned());
            if level == 1 {
                let name = |t: &str| number_of(t).filter(|n| !n.chinese).map(|n| t[n.at].to_owned());
                chapter = name(&old).zip(name(&new)).filter(|(a, b)| a != b);
            } else if let Some((a, b)) = &chapter
                && new.strip_prefix(a.as_str()).is_some_and(|t| t.starts_with('.'))
            {
                let mut w = words[i].take().unwrap_or_else(|| self.blocks()[i].words(0).clone());
                w.splice(0..a.len(), &Rich::with(b, w.look_at(0)));
                words[i] = Some(w);
            }
        }
        for (i, words) in words.into_iter().enumerate() {
            if let Some(words) = words {
                self.reword(i, words);
            }
        }
        if told.iter().all(|t| t.old == t.new) {
            return 0;
        }
        let mut units: Vec<char> = told.iter().map(|t| t.unit).collect();
        units.sort_unstable();
        units.dedup();
        let mut places = 0;
        // Which article the walk is in, for each unit.
        let mut within: Vec<Option<usize>> = vec![None; units.len()];
        for (i, level) in levels.iter().enumerate() {
            if level.is_some() {
                let name = self.blocks()[i].words(0).text();
                for (k, unit) in units.iter().enumerate() {
                    if let Some(n) = number_of(name).filter(|n| name.starts_with('第') && name[n.at.end..].starts_with(*unit)) {
                        within[k] = told.iter().position(|t| t.unit == *unit && t.new == n.n && t.among.contains(&i));
                    }
                }
                continue;
            }
            let old = self.blocks()[i].clone();
            if old.is_gone() {
                continue;
            }
            let mut block = (*old).clone();
            let mut any = 0;
            for slot in 0..block.slots() {
                let words = block.words_mut(slot);
                for (k, unit) in units.iter().enumerate() {
                    let mut turns: Vec<(Range<usize>, String)> = vec![];
                    for (at, n, chinese) in mentions(words.text(), *unit) {
                        if let Some(t) = meant(&told, *unit, n, i).filter(|t| t.new != n) {
                            turns.push((at, written(t.new, chinese)));
                        }
                    }
                    // The one before may be another one now. Then it is called by its name.
                    if let Some(own) = within[k].map(|w| &told[w]) {
                        for (at, many) in neighbours(words.text(), *unit) {
                            let of = |n: usize, off: usize| if many.is_some() { n.checked_sub(off) } else { Some(n + off) };
                            let all = (1..=many.unwrap_or(1)).map(|off| Some((meant(&told, *unit, of(own.old, off)?, i)?.new, of(own.new, off))));
                            let Some(all) = all.collect::<Option<Vec<_>>>() else { continue };
                            if !all.iter().all(|(now, there)| all.iter().any(|a| a.1 == Some(*now)) && there.is_some()) {
                                let chinese = !self.blocks()[..i].iter().rev().any(|b| {
                                    let t = b.words(0).text();
                                    number_of(t).is_some_and(|n| t.starts_with('第') && !n.chinese)
                                });
                                turns.push((at, several(all.iter().map(|a| a.0).collect(), *unit, chinese)));
                            }
                        }
                    }
                    turns.sort_by_key(|t| t.0.start);
                    any += turns.len();
                    for (at, new) in turns.into_iter().rev() {
                        let look = words.look_at(at.start);
                        words.splice(at, &Rich::with(&new, look));
                    }
                }
            }
            if any > 0 {
                places += any;
                self.exchange_quietly(i..i + 1, soak(&[old], &[block], false));
            }
        }
        places
    }

    /// Numbers headings that belong together, if they were numbered without gaps before.
    fn count(&self, group: &[usize], among: Range<usize>, words: &mut [Option<Rich>], told: &mut Vec<Told>) -> bool {
        let all: Vec<(usize, Number)> = group.iter().filter_map(|i| Some((*i, number_of(self.blocks()[*i].words(0).text())?))).collect();
        let mut seen: Vec<usize> = all.iter().map(|a| a.1.n).collect();
        seen.sort_unstable();
        let first = seen.first().copied().unwrap_or(1);
        if all.len() < 2 || seen.iter().enumerate().any(|(k, n)| *n != first + k) {
            return false;
        }
        for (k, (i, n)) in all.iter().enumerate() {
            let old = self.blocks()[*i].words(0);
            if let Some(unit) = old.text()[n.at.end..].chars().next().filter(|u| old.text().starts_with('第') && UNITS.contains(u)) {
                told.push(Told { unit, old: n.n, new: first + k, among: among.clone() });
            }
            if n.n != first + k {
                let mut new = old.clone();
                new.splice(n.at.clone(), &Rich::with(&written(first + k, n.chinese), old.look_at(n.at.start)));
                words[*i] = Some(new);
            }
        }
        true
    }

    fn reword(&mut self, block: usize, words: Rich) {
        if let Some(p) = self.blocks()[block].as_para() {
            let new = Block::Para(crate::block::Para { words, ..p.clone() });
            self.exchange_quietly(block..block + 1, vec![Arc::new(new)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Role;
    use crate::place::Place;

    #[test]
    fn numbers_are_told_from_names() {
        let number = |t: &'static str| &t[..numbered(t)];
        assert_eq!(
            ["第三條　租金", "第十二章 總結", "四、費用", "2.1 市場", "（五）其他", "3. Costs", "12 Notes"].map(number),
            ["第三條　", "第十二章 ", "四、", "2.1 ", "（五）", "3. ", "12 "]
        );
        assert_eq!(["2026 年報告", "第三季營收", "一起去", "3人行", "第三條", "十月", "Plan 9"].map(number), [""; 7]);
    }

    #[test]
    fn counts_are_read_and_written() {
        for (n, t) in [(1, "一"), (10, "十"), (12, "十二"), (20, "二十"), (35, "三十五"), (100, "一百"), (103, "一百零三"), (110, "一百一十")]
        {
            assert_eq!((value(t), written(n, true).as_str()), (Some(n), t));
        }
        assert_eq!((value("17"), written(17, false).as_str()), (Some(17), "17"));
    }

    fn texts(e: &Editor) -> Vec<String> {
        e.blocks().iter().map(|b| b.words(0).text().to_owned()).collect()
    }

    #[test]
    fn a_contract_is_counted_again() {
        let h = |t| Block::para(Role::Heading(1), t);
        let b = |t| Block::para(Role::Body, t);
        let blocks =
            vec![h("第一條　甲"), b("依第三條辦理，民法第三條除外。"), h("第二條　乙"), b("乙的內容"), h("第三條　丙"), b("見本契約第二條。")];
        let mut e = Editor::new(blocks.clone());
        e.go(Place::new(4, 0, 0), false);
        e.carry_chapter(4..6, 2);
        assert_eq!(texts(&e), ["第一條　甲", "依第二條辦理，民法第三條除外。", "第二條　丙", "見本契約第三條。", "第三條　乙", "乙的內容"]);
        assert_eq!(e.wet(), vec![1..4]);
        e.undo();
        assert_eq!(texts(&e), blocks.iter().map(|b| b.words(0).text().to_owned()).collect::<Vec<_>>());
    }

    #[test]
    fn what_is_under_a_chapter_goes_with_its_number() {
        let h = |n, t| Block::para(Role::Heading(n), t);
        let mut e = Editor::new(vec![h(1, "1. One"), h(1, "2. Two"), h(2, "2.1 In two"), h(2, "2.2 Also"), h(1, "3. Three")]);
        e.go(Place::new(1, 0, 0), false);
        e.carry_chapter(1..4, 5);
        assert_eq!(texts(&e), ["1. One", "2. Three", "3. Two", "3.1 In two", "3.2 Also"]);
    }

    #[test]
    fn numbers_with_gaps_are_left_alone() {
        let h = |t| Block::para(Role::Heading(1), t);
        let mut e = Editor::new(vec![h("1. One"), h("3. Three"), h("7. Seven")]);
        e.carry_chapter(2..3, 0);
        assert_eq!(texts(&e), ["7. Seven", "1. One", "3. Three"]);
    }

    fn moved(lines: &[(u8, &str)], blocks: Range<usize>, to: usize) -> (Vec<String>, usize) {
        let role = |l: u8| if l == 0 { Role::Body } else { Role::Heading(l) };
        let mut e = Editor::new(lines.iter().map(|(l, t)| Block::para(role(*l), *t)).collect());
        let places = e.carry_chapter(blocks, to);
        (e.blocks().iter().map(|b| b.settled().unwrap_or_default().words(0).text().to_owned()).collect(), places)
    }

    #[test]
    fn the_one_before_is_called_by_its_name_when_it_is_another_one_now() {
        let lines = [
            (1, "第一條　甲"),
            (0, "無。"),
            (1, "第二條　乙"),
            (0, "前條之規定於本條準用，次條亦同。"),
            (1, "第三條　丙"),
            (0, "前二條及以前條件，第二條第一項。"),
            (1, "第四條　丁"),
            (0, "前條規定。"),
        ];
        // The fourth goes to the top.
        let (now, places) = moved(&lines, 6..8, 0);
        assert_eq!(
            now,
            [
                "第一條　丁",
                "第四條規定。",
                "第二條　甲",
                "無。",
                "第三條　乙",
                "前條之規定於本條準用，次條亦同。",
                "第四條　丙",
                "前二條及以前條件，第三條第一項。"
            ]
        );
        assert_eq!(places, 2);
        let (now, _) = moved(&lines, 0..2, 8);
        assert_eq!((&*now[1], &*now[3]), ("第四條之規定於本條準用，次條亦同。", "第一條及第四條及以前條件，第一條第一項。"));
    }

    #[test]
    fn articles_count_on_from_chapter_to_chapter_and_sections_stay_among_their_own() {
        let law = [(1, "第一章 總則"), (2, "第一條 甲"), (2, "第二條 乙"), (1, "第二章 會員"), (2, "第三條 丙"), (0, "依第一條。")];
        let (now, places) = moved(&law, 3..6, 0);
        assert_eq!(now, ["第一章 會員", "第一條 丙", "依第二條。", "第二章 總則", "第二條 甲", "第三條 乙"]);
        assert_eq!(places, 1);
        let book = [
            (1, "第一章 甲"),
            (2, "第一節 子"),
            (0, "見第二節。"),
            (2, "第二節 丑"),
            (1, "第二章 乙"),
            (2, "第一節 寅"),
            (0, "見第二節。"),
            (2, "第二節 卯"),
        ];
        let (now, places) = moved(&book, 7..8, 5);
        assert_eq!((&*now[2], &*now[7], places), ("見第二節。", "見第一節。", 1));
    }
}
