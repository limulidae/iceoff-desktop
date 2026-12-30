//! Marking what matters: longer bars for larger numbers, colours for those that are late, and how that is said.

use iceoff_calc::{Among, At, Compare, Formula, Has, Ink, Mark, Only, Rule, Signs, Style, Value, When, read};

use super::sieve::{self, Kind};
use crate::words as say;

/// Behind the words and for the words themselves: red, amber, green, blue.
pub const INKS: [(Ink, Ink); 4] = [
    ([0xfb, 0xdf, 0xdd], [0xa6, 0x1b, 0x1b]),
    ([0xfe, 0xee, 0xc0], [0x86, 0x55, 0x00]),
    ([0xd8, 0xf2, 0xdf], [0x14, 0x65, 0x35]),
    ([0xda, 0xe9, 0xfc], [0x1a, 0x4b, 0x91]),
];
/// What bars are drawn with, for the same four.
const STRONG: [Ink; 4] = [[0xe5, 0x6b, 0x63], [0xe8, 0xa8, 0x2e], [0x4c, 0xb0, 0x6f], [0x4f, 0x8f, 0xe0]];

pub fn look(i: usize) -> Style {
    let (fill, ink) = INKS[i.min(3)];
    Style { fill: Some(fill), ink: Some(ink), ..Style::default() }
}

/// The three that say something of every number.
pub fn pictures(all: &[Among], i: usize) -> [When; 3] {
    let least = all.iter().filter_map(|a| if let Value::Number(n) = a.value { Some(n) } else { None }).fold(0., f64::min);
    let strong = STRONG[i.min(3)];
    // From nearly white to the colour.
    let pale = strong.map(|c| (f32::from(c) + (255. - f32::from(c)) * 0.88) as u8);
    let full = strong.map(|c| (f32::from(c) + (255. - f32::from(c)) * 0.28) as u8);
    [
        When::Bar { alone: false, from: if least < 0. { Mark::Least } else { Mark::Number(0.) }, ink: strong, to: Mark::Most },
        When::Shade(vec![(Mark::Least, pale), (Mark::Most, full)]),
        When::Signs {
            alone: false,
            back: false,
            from: vec![(Mark::Percent(0.), true), (Mark::Percent(33.), true), (Mark::Percent(67.), true)],
            kind: Signs::Dots,
        },
    ]
}

/// What is offered before anybody types.
pub fn offers(kind: Kind, at: At) -> Vec<When> {
    let top = |least| When::Top { least, many: 3., percent: false };
    match kind {
        Kind::Numbers => vec![top(false), top(true), When::Mean { above: false, by: 0., equal: false }, When::Twice(true)],
        Kind::Words => vec![When::Twice(true), When::Blank(true)],
        Kind::Days => [late(at), soon(at)].into_iter().flatten().chain([When::Twice(true)]).collect(),
    }
}

fn truth(text: &str) -> Option<When> {
    read(text).ok().map(When::True)
}

fn late(at: At) -> Option<When> {
    truth(&format!("AND({at}<>\"\",{at}<TODAY())"))
}

fn soon(at: At) -> Option<When> {
    truth(&format!("AND({at}>=TODAY(),{at}<=TODAY()+7)"))
}

/// What somebody means who types this to have it marked.
pub fn asks(text: &str, kind: Kind, at: At, year: i64) -> Option<When> {
    match text.trim().to_lowercase().as_str() {
        "重複" | "重複的" | "twice" | "duplicates" | "duplicate" => return Some(When::Twice(true)),
        "不重複" | "只有一次" | "唯一" | "once" | "unique" => return Some(When::Twice(false)),
        "錯誤" | "出錯" | "error" | "errors" => return Some(When::Fault(true)),
        "過期" | "過期的" | "逾期" | "今天以前" | "late" | "overdue" if kind == Kind::Days => return late(at),
        "今天" | "today" if kind == Kind::Days => return truth(&format!("INT({at})=TODAY()")),
        "快到期" | "這禮拜" | "7天內" | "一週內" | "soon" if kind == Kind::Days => return soon(at),
        _ => {}
    }
    of(&sieve::asks(text, kind, year)?, at)
}

/// The rule that is true where a filter would let a row be seen.
fn of(only: &Only, at: At) -> Option<When> {
    let formula = |t: &str| -> Option<Formula> { read(t).ok() };
    let value = |t: &str| if t.parse::<f64>().is_ok() { formula(t) } else { formula(&format!("\"{}\"", t.replace('"', "\"\""))) };
    let bare = |t: &str| t.replace("~*", "*").replace("~?", "?").replace("~~", "~");
    let one = |t: &str| -> Option<When> {
        let sign = [">=", "<=", "<>", ">", "<", "="].into_iter().find(|s| t.starts_with(s))?;
        let rest = &t[sign.len()..];
        if let Some(inner) = rest.strip_prefix('*').and_then(|r| r.strip_suffix('*')).filter(|r| !r.is_empty()) {
            return Some(When::Words(if sign == "<>" { Has::NotIn } else { Has::In }, bare(inner).into()));
        }
        if rest.is_empty() {
            return Some(When::Blank(sign == "="));
        }
        let how = match sign {
            ">=" => Compare::AtLeast,
            "<=" => Compare::AtMost,
            "<>" => Compare::IsNot,
            ">" => Compare::More,
            "<" => Compare::Less,
            _ => Compare::Is,
        };
        Some(When::Compared(how, vec![value(&bare(rest))?]))
    };
    match only {
        Only::Top { many, percent, least } => Some(When::Top { least: *least, many: *many, percent: *percent }),
        Only::Mean { above } => Some(When::Mean { above: *above, by: 0., equal: false }),
        Only::Like { tests, .. } if tests.len() == 1 => one(&tests[0]),
        Only::Like { tests, .. } => match (tests[0].strip_prefix(">="), tests[1].strip_prefix("<="), tests[1].strip_prefix('<')) {
            (Some(a), Some(b), _) => Some(When::Compared(Compare::Between, vec![formula(a)?, formula(b)?])),
            (Some(a), None, Some(b)) => truth(&format!("AND({at}>={a},{at}<{b})")),
            _ => None,
        },
        Only::These { blank: true, days, texts } if days.is_empty() && texts.is_empty() => Some(When::Blank(true)),
        Only::These { days, .. } => {
            let d = days.first()?;
            let (from, to) = match (d.month, d.day) {
                (Some(m), Some(x)) => (format!("DATE({},{m},{x})", d.year), format!("DATE({},{m},{})", d.year, x + 1)),
                (Some(m), None) => (format!("DATE({},{m},1)", d.year), format!("DATE({},{},1)", d.year, m + 1)),
                _ => (format!("DATE({},1,1)", d.year), format!("DATE({},1,1)", d.year + 1)),
            };
            truth(&format!("AND({at}>={from},{at}<{to})"))
        }
        Only::Else(_) => None,
    }
}

/// A rule in words.
pub fn said(when: &When, kind: Kind) -> String {
    let zh = say::is_chinese();
    let s = |z: &str, e: &str| if zh { z.to_owned() } else { e.to_owned() };
    let like = |all, tests: Vec<String>| sieve::said(&Only::Like { all, tests: tests.into_iter().map(Into::into).collect() }, kind);
    let text = |f: &Formula| f.text.trim_matches('"').to_owned();
    match when {
        When::Bar { .. } => s("數字越大，長條越長", "Longer bars for larger numbers"),
        When::Shade(_) => s("數字越大，顏色越深", "Darker for larger numbers"),
        When::Signs { .. } => s("用燈號分高低", "Signs for high and low"),
        When::Twice(true) => s("重複的", "Duplicates"),
        When::Twice(false) => s("沒有重複的", "Only once"),
        When::Blank(true) => say::blank().to_owned(),
        When::Blank(false) => s("有填的", "Not empty"),
        When::Fault(true) => s("出錯的", "Errors"),
        When::Fault(false) => s("沒有出錯的", "No errors"),
        When::Top { many, percent, least } => sieve::said(&Only::Top { least: *least, many: *many, percent: *percent }, kind),
        When::Mean { above, .. } => sieve::said(&Only::Mean { above: *above }, kind),
        When::Words(how, t) => like(
            true,
            vec![match how {
                Has::In => format!("=*{t}*"),
                Has::NotIn => format!("<>*{t}*"),
                Has::First => format!("={t}*"),
                Has::Last => format!("=*{t}"),
            }],
        ),
        When::Compared(how, with) => {
            let t: Vec<String> = with.iter().map(text).collect();
            let one = |sign: &str| like(true, vec![format!("{sign}{}", t[0])]);
            match how {
                Compare::Less => one("<"),
                Compare::AtMost => one("<="),
                Compare::Is => one("="),
                Compare::IsNot => one("<>"),
                Compare::AtLeast => one(">="),
                Compare::More => one(">"),
                Compare::Between if t.len() > 1 => like(true, vec![format!(">={}", t[0]), format!("<={}", t[1])]),
                _ => s("別的數字", "Other numbers"),
            }
        }
        When::True(f) => match &*f.text {
            t if t.contains("<TODAY()") => s("過期的", "Overdue"),
            t if t.contains("TODAY()+7") => s("7 天內到期", "Within 7 days"),
            t if t.contains("=TODAY()") => s("今天", "Today"),
            t => {
                // `AND(B2>=DATE(2026,3,1),B2<DATE(2026,4,1))`
                let days: Vec<Vec<i64>> = t
                    .split("DATE(")
                    .skip(1)
                    .filter_map(|p| p.split(')').next()?.split(',').map(|n| n.parse().ok()).collect::<Option<Vec<i64>>>())
                    .collect();
                match &days[..] {
                    [a, _] if a.len() == 3 && t.starts_with("AND(") => {
                        let whole = |i: usize| a[i] == 1 && days[1][i] == 1;
                        match (whole(1) && whole(2), whole(2)) {
                            (true, _) => format!("{}{}", a[0], if zh { " 年" } else { "" }),
                            (_, true) => {
                                if zh {
                                    format!("{} 年 {} 月", a[0], a[1])
                                } else {
                                    format!("{}/{}", a[0], a[1])
                                }
                            }
                            _ => format!("{}/{}/{}", a[0], a[1], a[2]),
                        }
                    }
                    _ => format!("={t}"),
                }
            }
        },
        When::Days(_) => s("某一段日期", "Some dates"),
    }
}

/// Whether it says something of every number, not of some.
pub fn is_picture(w: &When) -> bool {
    matches!(w, When::Bar { .. } | When::Shade(_) | When::Signs { .. })
}

/// Whether two rules ask the same, whatever they look like.
pub fn is_same(a: &When, b: &When) -> bool {
    match (a, b) {
        (When::Bar { .. }, When::Bar { .. }) | (When::Shade(_), When::Shade(_)) | (When::Signs { .. }, When::Signs { .. }) => true,
        (When::True(a), When::True(b)) => a.text == b.text,
        (When::Compared(x, a), When::Compared(y, b)) => x == y && a.iter().map(|f| &f.text).eq(b.iter().map(|f| &f.text)),
        _ => a == b,
    }
}

/// Which of the four colours a rule has.
pub fn colour_of(r: &Rule) -> Option<usize> {
    match &r.when {
        When::Bar { ink, .. } => STRONG.iter().position(|s| s == ink),
        _ => INKS.iter().position(|i| r.look.fill == Some(i.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_to_be_marked_is_understood() {
        let at = At::new(1, 1);
        let n = |t: &str| asks(t, Kind::Numbers, at, 2026).unwrap();
        assert!(matches!(n("< 60"), When::Compared(Compare::Less, f) if &*f[0].text == "60"));
        assert!(matches!(n("60~80"), When::Compared(Compare::Between, f) if &*f[1].text == "80"));
        assert!(matches!(n("前 3"), When::Top { least: false, .. }));
        assert_eq!(n("重複"), When::Twice(true));
        assert_eq!(asks("未付", Kind::Words, at, 2026), Some(When::Words(Has::In, "未付".into())));
        let d = |t: &str| asks(t, Kind::Days, at, 2026).unwrap();
        assert!(matches!(d("過期"), When::True(f) if &*f.text == "AND(B2<>\"\",B2<TODAY())"));
        assert!(matches!(d("2026/12"), When::True(f) if &*f.text == "AND(B2>=DATE(2026,12,1),B2<DATE(2026,13,1))"));
        for t in ["2026/3", "2026", "2026/3/5", "過期", "7天內"] {
            println!("{t}: {}", said(&d(t), Kind::Days));
        }
    }
}
