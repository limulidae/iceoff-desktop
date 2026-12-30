//! Looking at some rows only: what somebody may pick or type for a column, and how that is said afterwards.

use std::sync::Arc;

use iceoff_calc::{Among, Only, Span, Value, narrow, typed};

use super::grouped;
use crate::words as say;

/// What there is in a column, for the most part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Words,
    Numbers,
    Days,
}

/// One line of the card.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub rows: usize,
    pub pick: Pick,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Text(Arc<str>),
    Day(Span),
    Blank,
}

pub fn kind(all: &[Among]) -> Kind {
    let full = || all.iter().filter(|a| !a.value.is_empty());
    let (days, numbers, n) = (
        full().filter(|a| a.day.is_some()).count(),
        full().filter(|a| a.day.is_none() && matches!(a.value, Value::Number(_))).count(),
        full().count(),
    );
    match () {
        () if days * 2 > n => Kind::Days,
        () if numbers * 2 > n => Kind::Numbers,
        () => Kind::Words,
    }
}

/// Many different numbers are not picked one by one.
pub fn is_measured(all: &[Among]) -> bool {
    kind(all) == Kind::Numbers && all.len() > 12
}

/// Days are put together by the month or the year if there are many.
pub fn items(all: &[Among]) -> Vec<Item> {
    let days: Vec<Span> = all.iter().filter_map(|a| a.day).collect();
    let count = |f: fn(Span) -> Span| days.iter().map(|d| f(*d)).collect::<std::collections::HashSet<Span>>().len();
    let of: fn(Span) -> Span = match () {
        () if days.len() <= 14 => |d| d,
        () if count(Span::month) <= 36 => Span::month,
        () => |d| Span { day: None, month: None, ..d },
    };
    let mut made: Vec<Item> = vec![];
    for a in all {
        let (pick, label) = match a.day.map(of) {
            Some(d) if d.day.is_none() => (Pick::Day(d), span(d)),
            Some(d) => (Pick::Day(d), a.text.to_string()),
            None if a.text.is_empty() => (Pick::Blank, say::blank().to_owned()),
            None => (Pick::Text(a.text.clone()), a.text.to_string()),
        };
        match made.last_mut().filter(|m| m.pick == pick) {
            Some(m) => m.rows += a.rows,
            None => made.push(Item { label, pick, rows: a.rows }),
        }
    }
    made
}

/// Whether a line is among what is seen.
pub fn has(only: &Only, pick: &Pick) -> bool {
    let Only::These { texts, days, blank } = only else { return false };
    match pick {
        Pick::Text(t) => texts.iter().any(|x| x.to_lowercase() == t.to_lowercase()),
        Pick::Day(d) => days.iter().any(|x| x.has(d) || d.has(x)),
        Pick::Blank => *blank,
    }
}

/// These and nothing else. What the file asks for and is not to be seen now stays.
fn these(picks: &[&Item], now: Option<&Only>, all: &[Item]) -> Option<Only> {
    if picks.is_empty() || picks.len() == all.len() {
        return None;
    }
    let (mut texts, mut days, mut blank) = (vec![], vec![], false);
    if let Some(Only::These { texts: t, days: d, blank: b }) = now {
        texts.extend(t.iter().filter(|t| !all.iter().any(|i| i.label.to_lowercase() == t.to_lowercase())).cloned());
        days.extend(d.iter().filter(|d| !all.iter().any(|i| matches!(i.pick, Pick::Day(x) if x.has(d) || d.has(&x)))).copied());
        blank = *b && !all.iter().any(|i| i.pick == Pick::Blank);
    }
    for i in picks {
        match &i.pick {
            Pick::Text(t) => texts.push(t.clone()),
            Pick::Day(d) => days.push(*d),
            Pick::Blank => blank = true,
        }
    }
    Some(Only::These { blank, days, texts })
}

/// What is asked after a line was pressed. The first is seen alone, others join it, and one that was seen goes.
pub fn pressed(now: Option<&Only>, all: &[Item], which: &Pick) -> Option<Only> {
    let picks: Vec<&Item> = all.iter().filter(|i| now.is_some_and(|o| has(o, &i.pick)) != (i.pick == *which)).collect();
    these(&picks, now, all)
}

/// All that is seen now but this.
pub fn without(now: Option<&Only>, all: &[Item], which: &Pick) -> Option<Only> {
    let on = |i: &&Item| i.pick != *which && now.is_none_or(|o| !matches!(o, Only::These { .. }) || has(o, &i.pick));
    these(&all.iter().filter(on).collect::<Vec<_>>(), now, all)
}

fn span(d: Span) -> String {
    match (d.month, d.day, say::is_chinese()) {
        (None, _, true) => format!("{} 年", d.year),
        (None, _, false) => d.year.to_string(),
        (Some(m), None, true) => format!("{} 年 {m} 月", d.year),
        (Some(m), None, false) => format!("{}/{m}", d.year),
        (Some(m), Some(x), _) => format!("{}/{m}/{x}", d.year),
    }
}

const SIGNS: [(&str, &[&str]); 6] = [
    (">=", &[">=", "=>", "≥", "至少", "不少於", "不低於", "at least "]),
    ("<=", &["<=", "=<", "≤", "最多", "不超過", "不多於", "at most "]),
    ("<>", &["<>", "!=", "≠", "不是", "不等於", "not "]),
    (">", &[">", "大於", "超過", "多於", "高於", "晚於", "over ", "more than ", "after "]),
    ("<", &["<", "小於", "少於", "不到", "低於", "早於", "under ", "less than ", "before "]),
    ("=", &["=", "等於"]),
];
const AFTER: [(&str, &[&str]); 4] = [(">=", &["以上", "以後", "之後", "起"]), ("<=", &["以下", "以內"]), ("<", &["以前", "之前"]), (">", &["+"])];

/// A number or a day somebody typed. A month or a year is the days from its first to its last.
fn value(t: &str, kind: Kind, year: i64) -> Option<(f64, f64, Option<Span>)> {
    let t = t.trim();
    if kind == Kind::Days {
        let parts: Vec<&str> = t.trim_end_matches(['月', '年']).split(['/', '-', '.', '年']).map(str::trim).collect();
        let n: Option<Vec<i64>> = parts.iter().map(|p| p.parse().ok()).collect();
        let first = |y: i64, m: i64| typed(&format!("{y}/{m}/1"), year).value.clone();
        let to = |v: Value| if let Value::Number(n) = v { Some(n) } else { None };
        match n.as_deref() {
            Some([y]) if (1900..2200).contains(y) => {
                return Some((to(first(*y, 1))?, to(first(y + 1, 1))? - 1., Some(Span { day: None, month: None, year: *y })));
            }
            Some([y, m]) if (1900..2200).contains(y) && (1..=12).contains(m) => {
                let next = if *m == 12 { first(y + 1, 1) } else { first(*y, m + 1) };
                return Some((to(first(*y, *m))?, to(next)? - 1., Some(Span { day: None, month: Some(*m as u32), year: *y })));
            }
            _ => {}
        }
    }
    let (t, by) = match t.strip_suffix('萬').or_else(|| t.strip_suffix('万')) {
        Some(t) => (t, 10_000.),
        None => t.strip_suffix('億').or_else(|| t.strip_suffix('亿')).map_or((t, 1.), |t| (t, 100_000_000.)),
    };
    match typed(t, year).value {
        Value::Number(n) => Some((n * by, n * by, (kind == Kind::Days).then(|| Span::day(n)))),
        _ => None,
    }
}

/// What somebody means who types this for a column: `> 500`, `100~200`, `最大 10`, `2024/3`, or a part of the words.
pub fn asks(text: &str, kind: Kind, year: i64) -> Option<Only> {
    let t = narrow(text.trim());
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    let like = |tests: Vec<String>| Some(Only::Like { all: true, tests: tests.into_iter().map(Into::into).collect() });
    let n = |n: f64| iceoff_calc::general(n, 15);
    let low = t.to_lowercase();
    if matches!(&*low, "空白" | "空的" | "沒填" | "blank" | "empty") {
        return Some(Only::These { blank: true, days: vec![], texts: vec![] });
    }
    if matches!(&*low, "有填" | "不是空白" | "非空白" | "not blank" | "not empty") {
        return like(vec!["<>".into()]);
    }
    if kind == Kind::Numbers {
        if matches!(&*low, "比平均多" | "高於平均" | "平均以上" | "above average") {
            return Some(Only::Mean { above: true });
        }
        if matches!(&*low, "比平均少" | "低於平均" | "平均以下" | "below average") {
            return Some(Only::Mean { above: false });
        }
        let most = [("前", false), ("最大", false), ("最多", false), ("top", false), ("後", true), ("最小", true), ("最少", true), ("bottom", true)];
        for (word, least) in most {
            if let Some(rest) = low.strip_prefix(word) {
                let rest = rest.trim().trim_start_matches("的").trim_end_matches(['名', '個', '筆', '大', '小']).trim();
                let (rest, percent) = rest.strip_suffix('%').map_or((rest, false), |r| (r.trim(), true));
                if let Some(many) = rest.parse::<u32>().ok().filter(|n| (1..=if percent { 100 } else { 500 }).contains(n)) {
                    return Some(Only::Top { least, many: f64::from(many), percent });
                }
            }
        }
    }
    let one = |sign: &str, of: &str| -> Option<Only> {
        let of = of.trim();
        if of.is_empty() {
            return None;
        }
        let (from, to, whole) = match value(of, kind, year) {
            Some(v) => v,
            None if sign == "<>" => return like(vec![format!("<>*{}*", plain(of))]),
            None if sign == "=" => return like(vec![format!("={}", plain(of))]),
            None => return None,
        };
        let days = kind == Kind::Days;
        match sign {
            // A day with a time in it is still that day.
            "<=" if days => like(vec![format!("<{}", n(to + 1.))]),
            "<=" => like(vec![format!("<={}", n(to))]),
            ">" if days => like(vec![format!(">={}", n(to + 1.))]),
            ">" => like(vec![format!(">{}", n(to))]),
            "=" if days => whole.map(|d| Only::These { blank: false, days: vec![d], texts: vec![] }),
            s => like(vec![format!("{s}{}", n(from))]),
        }
    };
    for (sign, words) in SIGNS {
        if let Some(rest) = words.iter().find_map(|w| low.strip_prefix(w)) {
            if let Some(o) = one(sign, rest) {
                return Some(o);
            }
            // Somebody is still typing, or it is no number that comes.
            return None;
        }
    }
    for (sign, words) in AFTER {
        if let Some(o) = words.iter().find_map(|w| low.strip_suffix(w)).filter(|r| value(r, kind, year).is_some()).and_then(|r| one(sign, r)) {
            return Some(o);
        }
    }
    if kind != Kind::Words {
        for between in ["~", "到", "–", "—", " to ", " - ", "-"] {
            if let Some((a, b)) = low.split_once(between)
                && let (Some(a), Some(b)) = (value(a, kind, year), value(b, kind, year))
                && a.0 <= b.1
            {
                let last = if kind == Kind::Days { format!("<{}", n(b.1 + 1.)) } else { format!("<={}", n(b.1)) };
                return like(vec![format!(">={}", n(a.0)), last]);
            }
        }
        if let Some((from, _, whole)) = value(t, kind, year) {
            return match whole {
                Some(d) => Some(Only::These { blank: false, days: vec![d], texts: vec![] }),
                None => like(vec![format!("={}", n(from))]),
            };
        }
    }
    like(vec![format!("=*{}*", plain(t))])
}

/// Signs that would stand for any letters, as themselves.
fn plain(t: &str) -> String {
    t.replace('~', "~~").replace('*', "~*").replace('?', "~?")
}

/// What is asked, in words, after the name of the column.
pub fn said(only: &Only, kind: Kind) -> String {
    let zh = say::is_chinese();
    let bare = |t: &str| t.replace("~*", "*").replace("~?", "?").replace("~~", "~");
    let number = |t: &str| match t.parse::<f64>() {
        Ok(n) if kind == Kind::Days => span(Span::day(n)),
        Ok(n) => grouped(n),
        Err(_) => bare(t),
    };
    match only {
        Only::These { texts, days, blank } => {
            let mut all: Vec<String> = texts.iter().map(ToString::to_string).chain(days.iter().map(|d| span(*d))).collect();
            all.extend(blank.then(|| say::blank().to_owned()));
            let n = all.len();
            let first = all.into_iter().take(3).collect::<Vec<_>>().join(if zh { "、" } else { ", " });
            match (n > 3, zh) {
                (false, _) => first,
                (true, true) => format!("{first}等 {n} 種"),
                (true, false) => format!("{first} and {} more", n - 3),
            }
        }
        Only::Like { all, tests } => {
            let at = |s: &str| tests.iter().find_map(|t| t.strip_prefix(s).filter(|r| !r.starts_with(['=', '>'])));
            // From one to another
            if let ([_, _], true, Some(a)) = (&tests[..], *all, at(">="))
                && let Some(b) = at("<=").map(number).or_else(|| {
                    let last = at("<")?.parse::<f64>().ok()?;
                    (kind == Kind::Days).then(|| span(Span::day(last - 1.)))
                })
            {
                return format!("{} {} {b}", number(a), if zh { "到" } else { "to" });
            }
            let one = |t: &Arc<str>| {
                let sign = [">=", "<=", "<>", ">", "<", "="].into_iter().find(|s| t.starts_with(s)).unwrap_or("");
                let rest = t[sign.len()..].trim_end();
                let inner = rest.trim_matches('*');
                let (before, after) = (rest.len() > 1 && rest.starts_with('*'), rest.len() > 1 && rest.ends_with('*') && !rest.ends_with("~*"));
                let q = |a: &str| if zh { format!("「{}」", bare(a)) } else { format!("“{}”", bare(a)) };
                match (sign, before, after) {
                    ("<>", false, false) if rest.is_empty() => if zh { "有填的" } else { "not empty" }.to_owned(),
                    ("=", false, false) if rest.is_empty() => say::blank().to_owned(),
                    ("=", true, true) => format!("{}{}", if zh { "有" } else { "has " }, q(inner)),
                    ("<>", true, true) => format!("{}{}", if zh { "沒有" } else { "without " }, q(inner)),
                    ("=", false, true) => {
                        if zh {
                            format!("{}開頭", q(inner))
                        } else {
                            format!("begins with {}", q(inner))
                        }
                    }
                    ("=", true, false) => {
                        if zh {
                            format!("{}結尾", q(inner))
                        } else {
                            format!("ends with {}", q(inner))
                        }
                    }
                    ("<>", ..) => format!("{} {}", if zh { "不是" } else { "not" }, number(rest)),
                    ("=" | "", ..) => number(rest),
                    (">=", ..) => format!("≥ {}", number(rest)),
                    // Up to a day is said with that day.
                    ("<", ..) if kind == Kind::Days && zh => format!("{} 以前", number(rest)),
                    ("<=", ..) => format!("≤ {}", number(rest)),
                    (s, ..) => format!("{s} {}", number(rest)),
                }
            };
            let word = match (all, zh) {
                (true, true) => "，而且",
                (true, false) => " and ",
                (false, true) => " 或 ",
                (false, false) => " or ",
            };
            tests.iter().map(one).collect::<Vec<_>>().join(word)
        }
        Only::Top { many, percent, least } => {
            let n = format!("{many}{}", if *percent { "%" } else { "" });
            match (least, zh) {
                (false, true) => format!("最大的 {n}{}", if *percent { "" } else { " 個" }),
                (true, true) => format!("最小的 {n}{}", if *percent { "" } else { " 個" }),
                (false, false) => format!("largest {n}"),
                (true, false) => format!("smallest {n}"),
            }
        }
        Only::Mean { above } => match (above, zh) {
            (true, true) => "比平均多",
            (false, true) => "比平均少",
            (true, false) => "above average",
            (false, false) => "below average",
        }
        .to_owned(),
        Only::Else(_) => if zh { "Excel 設的條件" } else { "a condition from Excel" }.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn like(tests: &[&str]) -> Option<Only> {
        Some(Only::Like { all: true, tests: tests.iter().map(|t| (*t).into()).collect() })
    }

    #[test]
    fn what_is_typed_is_understood() {
        let n = |t: &str| asks(t, Kind::Numbers, 2026);
        for (t, to) in [
            ("> 500", ">500"),
            ("≥1,500", ">=1500"),
            ("50萬以上", ">=500000"),
            ("不到 3", "<3"),
            ("120", "=120"),
            ("20%以下", "<=0.2"),
            ("不是 7", "<>7"),
            ("＞５", ">5"),
        ] {
            assert_eq!(n(t), like(&[to]), "{t}");
        }
        assert_eq!(n("100~200"), like(&[">=100", "<=200"]));
        assert_eq!(n("100到200"), like(&[">=100", "<=200"]));
        assert_eq!(n(">"), None);
        assert_eq!(n("前10名"), Some(Only::Top { least: false, many: 10., percent: false }));
        assert_eq!(n("最小 5%"), Some(Only::Top { least: true, many: 5., percent: true }));
        assert_eq!(n("比平均多"), Some(Only::Mean { above: true }));
        let w = |t: &str| asks(t, Kind::Words, 2026);
        assert_eq!(w("北"), like(&["=*北*"]));
        assert_eq!(w("a*b?"), like(&["=*a~*b~?*"]));
        assert_eq!(w("不是 台北"), like(&["<>*台北*"]));
        assert_eq!(w("前台"), like(&["=*前台*"]));
        assert_eq!(w("空白"), Some(Only::These { blank: true, days: vec![], texts: vec![] }));
        let d = |t: &str| asks(t, Kind::Days, 2026);
        let day = |year, month, day| Some(Only::These { blank: false, days: vec![Span { day, month, year }], texts: vec![] });
        assert_eq!(d("2024/3"), day(2024, Some(3), None));
        assert_eq!(d("2024 年"), day(2024, None, None));
        assert_eq!(d("3/5"), day(2026, Some(3), Some(5)));
        assert_eq!(d("2024/3以後"), like(&[">=45352"]));
        assert_eq!(d("2024/3~2024/4"), like(&[">=45352", "<45413"]));
        assert_eq!(d("> 2024"), like(&[">=45658"]));
    }

    #[test]
    fn lines_are_pressed_and_said() {
        let of = |t: &str, rows| Among { day: None, rows, text: t.into(), value: if t.is_empty() { Value::Empty } else { t.into() } };
        let all = items(&[of("台中", 1), of("台北", 2), of("高雄", 1), of("", 1)]);
        let pick = |t: &str| Pick::Text(t.into());
        let one = pressed(None, &all, &pick("台北"));
        let two = pressed(one.as_ref(), &all, &pick("高雄"));
        assert_eq!(two, Some(Only::These { blank: false, days: vec![], texts: vec!["台北".into(), "高雄".into()] }));
        assert_eq!(pressed(one.as_ref(), &all, &pick("台北")), None);
        let but = without(None, &all, &pick("台北"));
        assert_eq!(but, Some(Only::These { blank: true, days: vec![], texts: vec!["台中".into(), "高雄".into()] }));
        assert_eq!(pressed(but.as_ref(), &all, &pick("台北")), None);
        // What is not to be seen now stays asked for.
        let had = Only::These { blank: false, days: vec![], texts: vec!["花蓮".into(), "台北".into()] };
        assert_eq!(
            pressed(Some(&had), &all, &pick("高雄")),
            Some(Only::These { blank: false, days: vec![], texts: vec!["花蓮".into(), "台北".into(), "高雄".into()] })
        );
        let days: Vec<Among> = (0..40)
            .map(|i| Among { day: Some(Span::day(45352. + f64::from(i))), rows: 1, text: "x".into(), value: (45352. + f64::from(i)).into() })
            .collect();
        assert_eq!(items(&days).iter().map(|i| i.rows).collect::<Vec<_>>(), [31, 9]);
        assert_eq!(kind(&days), Kind::Days);
        let march = pressed(None, &items(&days), &items(&days)[0].pick).unwrap();
        assert!(said(&march, Kind::Days).contains("2024"));
        for (t, k) in
            [("100~200", Kind::Numbers), ("2024/3~2024/4", Kind::Days), ("北", Kind::Words), ("前 5", Kind::Numbers), ("> 2024", Kind::Days)]
        {
            println!("{t}: {}", said(&asks(t, k, 2026).unwrap(), k));
        }
    }
}
