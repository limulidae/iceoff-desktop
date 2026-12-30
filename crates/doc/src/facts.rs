//! What must not get lost when someone else rewrites a text: its figures, dates and amounts, what it refers to, and who it is about. A
//! sentence may be put a hundred ways; seven days are seven days.

use std::ops::Range;
use std::sync::Arc;

use crate::block::Block;
use crate::rich::Rich;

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
            let (mut unit, long) = unit(&rest[written.len()..]);
            let mut end = written.len().max(1);
            let mut is = written.replace(',', "").trim_start_matches('0').to_owned();
            // 4,820 萬 is 48.2 million, and neither gets lost when one becomes the other.
            if let (Some(times), Ok(n)) = (times(&unit), is.parse::<f64>()) {
                (is, unit) = (((n * times * 100.).round() / 100.).to_string(), String::new());
                // The unit is part of the number, and none of its own after it.
                end = written.len() + long;
            }
            let name = if long == 0 { before(&text[..at]) } else { String::new() };
            made.push((format!("{the}{is}{unit}"), format!("{the}{name}{}", &rest[..written.len() + long])));
            at += end;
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

fn times(unit: &str) -> Option<f64> {
    Some(match unit {
        "千" | "thousand" => 1e3,
        "萬" => 1e4,
        "million" => 1e6,
        "億" => 1e8,
        "billion" => 1e9,
        _ => return None,
    })
}

/// What a figure counts, put the same way for the same thing, and how long that is in the text.
fn unit(after: &str) -> (String, usize) {
    let blank = after.len() - after.trim_start_matches(' ').len();
    let t = &after[blank..];
    if t.starts_with(['%', '％']) {
        return ("%".into(), blank + t.chars().next().map_or(0, char::len_utf8));
    }
    let word = &t[..t.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(t.len())];
    if let Some(w) = ["thousand", "million", "billion"].into_iter().find(|w| w.eq_ignore_ascii_case(word)) {
        return (w.into(), blank + word.len());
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

/// The figures of a text that are nowhere in another one, each as it stands there. How many points there are is no such figure.
pub fn unknown(text: &str, known: &str) -> Vec<String> {
    let of = |t: &str| {
        let mut all = vec![];
        figures(t, &mut all);
        all
    };
    let size = |s: &str| {
        let n: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
        n.trim_matches('.').parse::<f64>().ok()
    };
    let there: Vec<(String, Option<f64>)> = of(known).into_iter().map(|t| (size(&t.0), t.0)).map(|(n, t)| (t, n)).collect();
    let mut made: Vec<String> = vec![];
    for (is, written) in of(text) {
        let Some(n) = size(&is) else { continue };
        let small = n <= 10. && n.fract() == 0. && !is.contains(['%', '元', '倍', '年', '/', '分']);
        // In a table the unit stands over the figures.
        let bare: String = written.chars().filter(char::is_ascii_digit).collect();
        let by_heading = bare.len() > 2
            && ["萬", "億", "万", "亿"].iter().any(|u| written.ends_with(u) && ["（", "("].iter().any(|b| known.contains(&format!("{b}{u}"))))
            && there.iter().any(|t| t.0.chars().filter(char::is_ascii_digit).eq(bare.chars()));
        if small || by_heading || there.iter().any(|t| t.0 == is || t.1 == Some(n)) || made.contains(&written) {
            continue;
        }
        made.push(written);
    }
    // Another currency makes another amount of the same figure.
    let low = |t: &str| t.to_lowercase();
    for names in MONEY {
        if let Some(n) = names.iter().find(|n| low(text).contains(*n)).filter(|_| !names.iter().any(|n| low(known).contains(n))) {
            made.push((*n).to_owned());
        }
    }
    made
}

/// Currencies, by all the names they go by.
const MONEY: &[&[&str]] = &[
    &["美元", "美金", "us$", "usd", "u.s. dollar"],
    &["歐元", "欧元", "€", "eur ", "euro"],
    &["日圓", "日元", "日幣", "¥", "jpy", " yen"],
    &["人民幣", "人民币", "rmb", "cny"],
    &["英鎊", "英镑", "£", "gbp"],
    &["港幣", "港元", "港币", "hk$", "hkd"],
];

/// What some blocks would lose, and which figures would be new in them, if their wet ink dried.
pub fn loss(document: &[Arc<Block>], blocks: Range<usize>) -> Loss {
    let names = names(document);
    let (mut old, mut new): (Vec<Placed>, Vec<Placed>) = (vec![], vec![]);
    for b in &document[blocks.clone()] {
        let counted = if let Block::Table(t) = &**b { crate::sums::counted(t) } else { vec![] };
        for slot in (0..b.slots()).filter(|s| !counted.contains(s)) {
            let before = old.len();
            told(b, slot, Rich::original, &names, &mut old);
            // Put into another language, 兩人 is two people. Only what is written in figures can be told again there.
            let han = |r: Rich| r.text().chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
            let into = b.words(slot).settled();
            if into.text().chars().any(char::is_alphabetic) && !han(into) && han(b.words(slot).original()) {
                let digits = |f: &Placed| f.written.contains(|c: char| c.is_ascii_digit());
                let left: Vec<Placed> = old.drain(before..).filter(digits).collect();
                old.extend(left);
            }
            told(b, slot, Rich::settled, &names, &mut new);
        }
    }
    let but = |of: &[Placed], other: &[Placed]| -> Vec<String> {
        let mut made: Vec<String> = vec![];
        for one in of {
            let said = other.iter().any(|o| o.is == one.is);
            // A figure of a table belongs where it stands: said in another row, it says something else.
            let elsewhere =
                one.place.is_some() && other.iter().any(|o| o.place == one.place) && !other.iter().any(|o| o.place == one.place && o.is == one.is);
            if (!said || elsewhere) && !made.contains(&one.written) {
                made.push(one.written.clone());
            }
        }
        made
    };
    let figures_only: Vec<Placed> = new.iter().filter(|f| !names.contains(&f.written) && !POINTING.contains(&f.written.as_str())).cloned().collect();
    let whole = document[blocks].iter().any(|b| b.is_gone());
    Loss { whole, lost: but(&old, &new), new: but(&figures_only, &old) }
}

/// A fact, and the row and column it stands in if that is a table.
#[derive(Clone)]
struct Placed {
    is: String,
    written: String,
    place: Option<(String, String)>,
}

/// The facts of one text, as it was or as it will be.
fn told(b: &Block, slot: usize, then: fn(&Rich) -> Rich, names: &[String], made: &mut Vec<Placed>) {
    let words = then(b.words(slot));
    let mut all = vec![];
    facts(words.text(), names, &mut all);
    let mut place = None;
    if let Block::Table(t) = b {
        let across = t.rows.first().map_or(1, Vec::len).max(1);
        let row = then(b.words(slot - slot % across)).text().trim().to_owned();
        if !slot.is_multiple_of(across) && !row.is_empty() {
            let column = if t.head { then(b.words(slot % across)).text().trim().to_owned() } else { String::new() };
            place = Some((row, if column.is_empty() { (slot % across).to_string() } else { column }));
        }
    }
    made.extend(all.into_iter().map(|(is, written)| {
        // A figure that fills a cell is told by the name of its row.
        let alone = words.text().trim_matches([' ', '$', '+', '-']) == written;
        let written = match &place {
            Some((row, _)) if alone && row.chars().count() <= 12 => format!("{row} {written}"),
            _ => written,
        };
        Placed { is, written, place: place.clone() }
    }));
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
    fn another_language_has_its_own_words_for_numbers() {
        let old = Arc::new(Block::para(Role::Body, "客服新增兩人，回覆時間從 5.2 小時縮短到 3.1 小時，見第四條。"));
        let after = |new: &str| {
            let all = soak(std::slice::from_ref(&old), &[Block::para(Role::Body, new)], false);
            loss(&all, 0..all.len()).lost
        };
        assert!(after("Support has two more people and answers in 3.1 hours, down from 5.2, see article four.").is_empty());
        assert_eq!(after("Support has two more people and answers in 3.1 hours.").len(), 1);
        assert_eq!(after("客服新增人手，回覆時間從 5.2 小時縮短到 3.1 小時，見第四條。"), ["兩人"]);
    }

    #[test]
    fn figures_of_a_table_may_change_their_row_and_not_their_cell() {
        let table = |rows: &[[&str; 3]]| {
            let rows = rows.iter().map(|r| r.iter().map(|c| crate::rich::Rich::plain(c)).collect()).collect();
            Block::Table(crate::block::Table { head: true, rows, widths: vec![0.4, 0.3, 0.3] })
        };
        let old = Arc::new(table(&[["方案", "十月", "十二月"], ["企業", "820", "905"], ["個人", "540", "548"]]));
        let after = |new: Block| {
            let all = soak(std::slice::from_ref(&old), &[new], false);
            let l = loss(&all, 0..all.len());
            (l.lost, l.new)
        };
        assert_eq!(after(table(&[["方案", "十月", "十二月"], ["個人", "540", "548"], ["企業", "820", "905"]])), of(&[], &[]));
        let (lost, new) = after(table(&[["方案", "十月", "十二月"], ["企業", "820", "905"], ["個人", "548", "540"]]));
        assert_eq!((lost, new), of(&["個人 540", "個人 548"], &["個人 548", "個人 540"]));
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

    #[test]
    fn figures_that_come_from_nowhere_are_found() {
        let known = "本季營收 4,820 萬元，成長 12%。新增 214 家，平均 74 分鐘。預算五百萬元。";
        let of = |t: &str| unknown(t, known);
        assert!(of("三個原因：1. 營收 4820 萬，成長 12%；2. 五百萬預算；3. 500 萬元").is_empty());
        assert!(of("revenue 48.2 million, 5 million").is_empty());
        assert_eq!(of("成長 32%，省下 1.8 萬元，2027 年底前"), ["32%", "1.8 萬", "2027 年"]);
        assert_eq!(of("本季營收 4,820 萬美元"), ["美元"]);
        assert!(unknown("企業方案 2,735 萬元", "方案（萬元） | 本季\n企業 | 2,735").is_empty());
        assert_eq!(unknown("企業方案 2,735 萬元", "方案（元） | 本季\n企業 | 2,735"), ["2,735 萬"]);
    }
}
