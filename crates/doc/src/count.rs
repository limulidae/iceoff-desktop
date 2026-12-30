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

/// How much of a heading is its number, the space after it included. Nothing where there is only that.
pub fn numbered(text: &str) -> usize {
    number_of(text).map_or(0, |n| n.end)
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
    pub fn carry_chapter(&mut self, blocks: Range<usize>, to: usize) {
        self.together(|e| {
            e.carry(blocks, to);
            e.count_again();
        });
    }

    fn count_again(&mut self) {
        let levels: Vec<Option<u8>> = (0..self.blocks().len()).map(|i| self.level(i).filter(|l| *l > 0 && !self.blocks()[i].is_gone())).collect();
        let mut words: Vec<Option<Rich>> = vec![None; levels.len()];
        // What each article was called, and what it is called now.
        let mut told: Vec<(char, usize, usize)> = vec![];
        for level in 1..=3 {
            let mut group: Vec<usize> = vec![];
            for i in 0..=levels.len() {
                let here = levels.get(i).copied().flatten();
                if here == Some(level) {
                    group.push(i);
                }
                if i == levels.len() || here.is_some_and(|l| l < level) {
                    self.count(&std::mem::take(&mut group), &mut words, &mut told);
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
                self.reword(i, words, false);
            }
        }
        if told.iter().all(|(_, a, b)| a == b) {
            return;
        }
        for (i, level) in levels.iter().enumerate() {
            if level.is_some() || self.blocks()[i].is_gone() || self.blocks()[i].as_para().is_none() {
                continue;
            }
            let mut words = self.blocks()[i].words(0).clone();
            let mut any = false;
            let units: Vec<char> = UNITS.into_iter().filter(|u| told.iter().any(|t| t.0 == *u)).collect();
            for unit in units {
                for (at, n, chinese) in mentions(words.text(), unit).into_iter().rev() {
                    if let Some((.., new)) = told.iter().find(|t| t.0 == unit && t.1 == n && t.2 != n) {
                        let look = words.look_at(at.start);
                        words.splice(at, &Rich::with(&written(*new, chinese), look));
                        any = true;
                    }
                }
            }
            if any {
                self.reword(i, words, true);
            }
        }
    }

    /// Numbers headings that stand under the same one, if they were numbered without gaps before.
    fn count(&self, group: &[usize], words: &mut [Option<Rich>], told: &mut Vec<(char, usize, usize)>) {
        let all: Vec<(usize, Number)> = group.iter().filter_map(|i| Some((*i, number_of(self.blocks()[*i].words(0).text())?))).collect();
        let mut seen: Vec<usize> = all.iter().map(|a| a.1.n).collect();
        seen.sort_unstable();
        let first = seen.first().copied().unwrap_or(1);
        if all.len() < 2 || seen.iter().enumerate().any(|(k, n)| *n != first + k) {
            return;
        }
        for (k, (i, n)) in all.iter().enumerate() {
            let old = self.blocks()[*i].words(0);
            if let Some(unit) = old.text()[n.at.end..].chars().next().filter(|u| old.text().starts_with('第') && UNITS.contains(u)) {
                told.push((unit, n.n, first + k));
            }
            if n.n != first + k {
                let mut new = old.clone();
                new.splice(n.at.clone(), &Rich::with(&written(first + k, n.chinese), old.look_at(n.at.start)));
                words[*i] = Some(new);
            }
        }
    }

    fn reword(&mut self, block: usize, words: Rich, wet: bool) {
        let old = self.blocks()[block].clone();
        let Some(p) = old.as_para() else { return };
        let new = Block::Para(crate::block::Para { words, ..p.clone() });
        let new = if wet { soak(std::slice::from_ref(&old), &[new], false) } else { vec![Arc::new(new)] };
        self.exchange_quietly(block..block + 1, new);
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
}
