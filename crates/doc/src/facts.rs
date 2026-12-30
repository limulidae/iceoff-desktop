//! What must not get lost when someone else rewrites a text: its figures, dates and amounts, what it refers to, and who it is about. A
//! sentence may be put a hundred ways; seven days are seven days.

use std::ops::Range;
use std::sync::Arc;

use crate::block::Block;

/// What a rewriting left out, and which figures it brought in, each as it stands in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loss {
    /// Whole paragraphs go, and not only words of them.
    pub whole: bool,
    pub lost: Vec<String>,
    pub new: Vec<String>,
}

impl Loss {
    pub fn is_empty(&self) -> bool {
        self.lost.is_empty() && self.new.is_empty()
    }
}

/// A fact as it is compared, and as it was written.
type Fact = (String, String);

const DIGITS: &str = "零一二三四五六七八九";
/// What makes a count of the Chinese word before it. Without one, 一 is more often a word than a number.
const UNITS: &str = "年月日天週周時分秒條项項款章節节元萬万億亿千百倍人份成次頁页件台戶坪歲岁";
const POINTING: [&str; 10] = ["前條", "前項", "前款", "同條", "同項", "前二條", "前二項", "前条", "前项", "同条"];

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

fn is_chinese_count(c: char) -> bool {
    DIGITS.contains(c) || "〇○兩两十百千萬万億亿".contains(c)
}

/// 一百三十六 as 136. What is no such number stays as it is.
fn value(text: &str) -> String {
    let (mut all, mut part, mut one) = (0_u64, 0_u64, None);
    for c in text.chars() {
        let step = match c {
            '兩' | '两' => {
                one = Some(2);
                continue;
            }
            '〇' | '○' => {
                one = None;
                continue;
            }
            '十' => 10,
            '百' => 100,
            '千' => 1000,
            '萬' | '万' => 10_000,
            '億' | '亿' => 100_000_000,
            _ => match DIGITS.chars().position(|d| d == c) {
                // 二〇二六 is read out figure by figure.
                Some(_) if one.is_some() => return text.to_owned(),
                Some(n) => {
                    one = Some(n as u64).filter(|n| *n > 0);
                    continue;
                }
                None => return text.to_owned(),
            },
        };
        if step < 10_000 {
            part += one.take().unwrap_or(1) * step;
        } else {
            all = (all + part + one.take().unwrap_or(0)).max(1) * step;
            part = 0;
        }
    }
    (all + part + one.unwrap_or(0)).to_string()
}

/// The two Chinese letters before a figure that counts nothing by itself: 編號 17 says more than 17.
fn before(text: &str) -> String {
    let t = text.trim_end_matches(' ');
    let all: Vec<char> = t.chars().rev().take(2).take_while(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).collect();
    if all.len() == 2 { format!("{}{}", all.iter().rev().collect::<String>(), &text[t.len()..]) } else { String::new() }
}

/// The figures of a text, with what they count.
fn figures(text: &str, made: &mut Vec<Fact>) {
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        // The fourth article is another thing than four articles.
        let the = if text[..at].ends_with('第') { "第" } else { "" };
        if is_digit(c) {
            let end = rest.find(|c: char| !(is_digit(c) || ",.:/-".contains(c))).unwrap_or(rest.len());
            let written = rest[..end].trim_end_matches([',', '.', ':', '/', '-']);
            let (unit, long) = unit(&rest[written.len()..]);
            let is = written.replace(',', "").trim_start_matches('0').to_owned();
            let name = if long == 0 { before(&text[..at]) } else { String::new() };
            made.push((format!("{the}{is}{unit}"), format!("{the}{name}{}", &rest[..written.len() + long])));
            at += written.len().max(1);
        } else if is_chinese_count(c) {
            let end = rest.find(|c: char| !is_chinese_count(c)).unwrap_or(rest.len());
            let (written, after) = rest.split_at(end);
            if let Some(share) = after.strip_prefix("分之") {
                let end = share.find(|c: char| !is_chinese_count(c)).unwrap_or(share.len());
                let whole = &rest[..written.len() + "分之".len() + end];
                made.push((format!("{}/{}", value(&share[..end]), value(written)), whole.to_owned()));
                at += whole.len();
                continue;
            }
            // In 五百萬元 the last count is part of the number; in 三千 it is all there is.
            let (unit, long) = unit(after);
            if long > 0 || written.chars().count() > 1 {
                made.push((format!("{the}{}{unit}", value(written)), format!("{the}{}", &rest[..written.len() + long])));
            }
            at += written.len();
        } else {
            at += c.len_utf8();
        }
    }
}

/// What a figure counts, put the same way for the same thing, and how long that is in the text.
fn unit(after: &str) -> (String, usize) {
    let blank = after.len() - after.trim_start_matches(' ').len();
    let t = &after[blank..];
    if t.starts_with(['%', '％']) {
        return ("%".into(), blank + t.chars().next().map_or(0, char::len_utf8));
    }
    let (skipped, t) = t.strip_prefix(['個', '个']).map_or((0, t), |t| ("個".len(), t));
    match t.chars().next().filter(|c| UNITS.contains(*c)) {
        Some(c) => {
            let same = match c {
                '天' => '日',
                '周' => '週',
                '条' => '條',
                '项' => '項',
                '节' => '節',
                '万' => '萬',
                '亿' => '億',
                c => c,
            };
            (same.to_string(), blank + skipped + c.len_utf8())
        }
        None => (String::new(), 0),
    }
}

/// What a document calls those it is about: 以下稱甲方.
fn names(document: &[Arc<Block>]) -> Vec<String> {
    let mut made: Vec<String> = vec![];
    for b in document {
        for text in (0..b.slots()).map(|s| b.words(s).text()) {
            for sign in ["以下稱", "以下簡稱", "以下称", "以下简称"] {
                for (i, _) in text.match_indices(sign) {
                    let t = text[i + sign.len()..].trim_start_matches(['為', '为', '「', '“', '"', ' ']);
                    let name = &t[..t.find(['）', ')', '」', '”', '"', '，', '。', '、']).unwrap_or(0)];
                    if (2..=8).contains(&name.chars().count()) && !made.iter().any(|m| m == name) {
                        made.push(name.to_owned());
                    }
                }
            }
        }
    }
    made
}

fn facts(text: &str, names: &[String], made: &mut Vec<Fact>) {
    figures(text, made);
    let there = POINTING.iter().copied().chain(names.iter().map(String::as_str)).filter(|n| text.contains(n));
    made.extend(there.map(|n| (n.to_owned(), n.to_owned())));
}

/// What some blocks would lose, and which figures would be new in them, if their wet ink dried.
pub fn loss(document: &[Arc<Block>], blocks: Range<usize>) -> Loss {
    let names = names(document);
    let (mut old, mut new) = (vec![], vec![]);
    for b in &document[blocks.clone()] {
        let across = if let Block::Table(t) = &**b { t.rows.first().map_or(1, Vec::len).max(1) } else { usize::MAX };
        for (slot, w) in (0..b.slots()).map(|s| (s, b.words(s))) {
            let known = (old.len(), new.len());
            if w.runs().iter().all(|r| r.look.wet.is_none()) {
                // What nobody touched says the same as before, and so keeps what is said again elsewhere.
                facts(w.text(), &names, &mut old);
                facts(w.text(), &names, &mut new);
                continue;
            }
            facts(w.original().text(), &names, &mut old);
            facts(w.settled().text(), &names, &mut new);
            // A figure that fills a cell is told by the name of its row.
            if across != usize::MAX && slot % across > 0 {
                let row = b.words(slot - slot % across).original().text().trim().to_owned();
                for f in old[known.0..].iter_mut().chain(&mut new[known.1..]) {
                    if !row.is_empty() && row.chars().count() <= 12 && w.text().trim_matches([' ', '$', '+', '-']) == f.1 {
                        f.1 = format!("{row} {}", f.1);
                    }
                }
            }
        }
    }
    let but = |of: &[Fact], other: &[Fact]| -> Vec<String> {
        let mut made: Vec<String> = vec![];
        for (is, written) in of {
            if !other.iter().any(|o| o.0 == *is) && !made.contains(written) {
                made.push(written.clone());
            }
        }
        made
    };
    let figures_only: Vec<Fact> = new.iter().filter(|f| !names.contains(&f.1) && !POINTING.contains(&f.1.as_str())).cloned().collect();
    let whole = document[blocks].iter().any(|b| b.is_gone());
    Loss { whole, lost: but(&old, &new), new: but(&figures_only, &old) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Role;
    use crate::wet::soak;

    fn change(document: &str, old: &str, new: &str) -> (Vec<String>, Vec<String>) {
        let para = |t: &str| Block::para(Role::Body, t);
        let mut all = vec![Arc::new(para(document))];
        all.extend(soak(&[Arc::new(para(old))], &[para(new)], false));
        let end = all.len();
        let l = loss(&all, 1..end);
        (l.lost, l.new)
    }

    fn of(lost: &[&str], new: &[&str]) -> (Vec<String>, Vec<String>) {
        let own = |t: &[&str]| t.iter().map(|t| (*t).to_owned()).collect();
        (own(lost), own(new))
    }

    #[test]
    fn what_may_not_get_lost_is_missed() {
        let who = "出租人林秀珍（以下稱甲方），承租人禾木設計有限公司（以下簡稱「乙方」）。";
        assert_eq!(change(who, "不在此限。保證金依第四條返還。", "不在此限。"), of(&["第四條"], &[]));
        assert_eq!(change(who, "甲方應於七日內無息返還。", "甲方應於 7 天內返還，不計利息。"), of(&[], &[]));
        assert_eq!(change(who, "應於二個月前通知乙方。", "應於兩個月前通知。"), of(&["乙方"], &[]));
        assert_eq!(change(who, "保證金新臺幣 136,000 元整。", "保證金是 163,000 元。"), of(&["136,000 元"], &["163,000 元"]));
        assert_eq!(change(who, "按千分之一計收，前項亦同。", "按千分之一計收。"), of(&["前項"], &[]));
        assert_eq!(change("", "Paid by 3/15, 12% more.", "Paid in time, 12 % more."), of(&["3/15"], &[]));
    }

    #[test]
    fn a_bare_figure_is_told_with_its_name() {
        assert_eq!(change("", "地下二層編號 17 之汽車停車位一個。", "地下二層有車位。"), of(&["編號 17"], &[]));
    }

    #[test]
    fn words_that_only_look_like_numbers_are_none() {
        assert_eq!(change("", "任一方一起決定，這是一個開始。", "雙方共同決定，從這裡開始。"), of(&[], &[]));
        assert_eq!(
            (value("一百三十六"), value("五百萬"), value("兩千零三"), value("十二")),
            ("136".into(), "5000000".into(), "2003".into(), "12".into())
        );
    }
}
