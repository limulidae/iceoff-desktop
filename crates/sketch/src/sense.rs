//! What a page says: which numbers there are, what comes after what, and what is compared with what. No AI is asked for it.

use std::ops::Range;

use iceoff_slides::{Body, Dot};

/// A number with what it counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Num {
    /// Where its digits stand, and what comes after them.
    pub digits: Range<usize>,
    pub unit: Range<usize>,
    /// With what 萬 or million make of it.
    pub value: f64,
    /// What it counts, without 萬 or million: `元`, `家`, `%`.
    pub of: String,
}

impl Num {
    pub fn all(&self) -> Range<usize> {
        self.digits.start..self.unit.end
    }

    pub fn is_part(&self) -> bool {
        self.of == "%"
    }

    /// How much of the whole it is, if it is a part of one.
    pub fn part(&self) -> Option<f32> {
        (self.is_part() && (0. ..=100.).contains(&self.value)).then_some(self.value as f32 / 100.)
    }
}

/// A day, a time or a stage. Those of the same kind can be put in order, and it can be told how far apart they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct When {
    pub kind: Clock,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// In days.
    Day,
    Hour,
    Week,
    /// The how manieth.
    Stage,
}

/// One thing a page says, with where in its words that is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Point {
    pub para: usize,
    /// All of it.
    pub all: Range<usize>,
    /// What it is about, and what is said of it, if that can be told.
    pub head: Range<usize>,
    pub rest: Option<Range<usize>>,
    /// The paragraphs under it.
    pub subs: Vec<usize>,
    pub num: Option<Num>,
    /// From one number to another.
    pub pair: Option<(Num, Num)>,
    pub when: Option<When>,
}

/// Everything a page says under its title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    pub title: String,
    /// What each paragraph says.
    pub paras: Vec<String>,
    pub points: Vec<Point>,
    /// One sentence that stands over all the points.
    pub lead: Option<usize>,
    /// They were written as a list that counts, or say themselves which comes first.
    pub ordered: bool,
    /// What matters most: what the title speaks of.
    pub strong: Option<usize>,
}

/// How a page can be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Cards,
    Steps,
    Timeline,
    /// One number, time after time.
    Trend,
    Ranking,
    Metrics,
    Parts,
    Versus,
    People,
    Figure,
    Statement,
    Quote,
    List,
}

impl Kind {
    pub const ALL: [Self; 13] = [
        Self::Cards,
        Self::Steps,
        Self::Timeline,
        Self::Trend,
        Self::Ranking,
        Self::Metrics,
        Self::Parts,
        Self::Versus,
        Self::People,
        Self::Figure,
        Self::Statement,
        Self::Quote,
        Self::List,
    ];

    /// By which it is known in a file.
    pub fn code(self) -> &'static str {
        match self {
            Self::Cards => "cards",
            Self::Steps => "steps",
            Self::Timeline => "timeline",
            Self::Trend => "trend",
            Self::Ranking => "ranking",
            Self::Metrics => "numbers",
            Self::Parts => "parts",
            Self::Versus => "versus",
            Self::People => "people",
            Self::Figure => "figure",
            Self::Statement => "statement",
            Self::Quote => "quote",
            Self::List => "list",
        }
    }

    pub fn of(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.code() == code)
    }
}

pub fn is_wide(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe6f}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

/// How long something looks: a Chinese letter counts for one, a Latin one for half.
pub fn length(s: &str) -> f32 {
    s.chars().map(|c| if is_wide(c) { 1. } else { 0.52 }).sum()
}

const HAN: &str = "〇一二三四五六七八九";

fn han_digit(c: char) -> Option<f64> {
    match c {
        '兩' | '两' => Some(2.),
        '十' => Some(10.),
        _ => HAN.chars().position(|h| h == c).map(|n| n as f64),
    }
}

/// Longer ones first, so that 個月 is not 個.
const UNITS: &[&str] = &[
    "平方公尺",
    "百分點",
    "百分点",
    "工作天",
    "個月",
    "个月",
    "分鐘",
    "分钟",
    "小時",
    "小时",
    "公里",
    "公斤",
    "公分",
    "公尺",
    "公噸",
    "公吨",
    "美元",
    "美金",
    "台幣",
    "台币",
    "日圓",
    "日元",
    "歐元",
    "欧元",
    "人次",
    "元",
    "塊",
    "块",
    "家",
    "人",
    "位",
    "名",
    "天",
    "週",
    "周",
    "年",
    "歲",
    "岁",
    "件",
    "次",
    "份",
    "張",
    "张",
    "台",
    "輛",
    "辆",
    "間",
    "间",
    "個",
    "个",
    "項",
    "项",
    "種",
    "种",
    "坪",
    "度",
    "秒",
    "分",
    "倍",
    "折",
    "頁",
    "页",
    "字",
    "本",
    "棟",
    "栋",
    "組",
    "组",
    "場",
    "场",
    "堂",
    "套",
    "杯",
    "包",
    "箱",
    "噸",
    "吨",
    "戶",
    "户",
    "隻",
    "只",
    "顆",
    "颗",
    "瓶",
    "支",
    "座",
    "班",
    "趟",
    "筆",
    "笔",
    "單",
    "单",
    "票",
    "門",
    "门",
    "則",
    "则",
    "層",
    "层",
    "點",
    "点",
];

/// All numbers in some words that count something. Days, times and names are none.
pub fn numbers(text: &str) -> Vec<Num> {
    let mut made: Vec<Num> = vec![];
    let all: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| all.get(i).map_or(text.len(), |c| c.0);
    let is = |i: usize, f: &dyn Fn(char) -> bool| all.get(i).is_some_and(|c| f(c.1));
    let days: Vec<Range<usize>> = days(text);
    let mut i = 0;
    while i < all.len() {
        let c = all[i].1;
        // 三成, 兩倍, 一半
        if let Some(n) = han_digit(c) {
            let before = i > 0 && is(i - 1, &|c| han_digit(c).is_some() || c == '第');
            let (value, of) = match all.get(i + 1).map(|c| c.1) {
                Some('成') if n > 0. && n < 10. => (n * 10., "%"),
                Some('倍') if n > 0. => (n, "倍"),
                Some('半') if n == 1. => (50., "%"),
                _ => (0., ""),
            };
            if !before && !of.is_empty() {
                let whole = of == "%" && value == 50. && c == '一';
                let digits = at(i)..if whole { at(i + 2) } else { at(i + 1) };
                made.push(Num { unit: digits.end..at(i + 2), digits, of: of.into(), value });
                i += 2;
                continue;
            }
        }
        if !c.is_ascii_digit() {
            i += 1;
            continue;
        }
        let first = i;
        let mut j = i;
        while is(j, &|c| c.is_ascii_digit()) || is(j, &|c| c == ',' || c == '.') && is(j + 1, &|c| c.is_ascii_digit()) {
            j += 1;
        }
        i = j;
        let start = at(first);
        if days.iter().any(|d| d.contains(&start)) {
            continue;
        }
        // Part of a name: Q1, A4, 第 3.
        let mut b = first;
        while b > 0 && is(b - 1, &|c| c == ' ') {
            b -= 1;
        }
        if first > 0 && is(first - 1, &|c| c.is_ascii_alphabetic() || c == '#' || c == '-' || c == '_')
            || b > 0 && is(b - 1, &|c| c == '第' || c == '#')
        {
            continue;
        }
        let Ok(mut value) = text[start..at(j)].replace(',', "").parse::<f64>() else { continue };
        // What stands before it belongs to it: $, NT$, +.
        let mut from = first;
        let head = &text[..start];
        for mark in ["NT$", "US$", "HK$", "$", "€", "£", "¥", "＄"] {
            if head.trim_end().ends_with(mark) && head.len() - head.trim_end().len() <= 1 {
                from -= (head.len() - head.trim_end().len()) + mark.chars().count();
                break;
            }
        }
        let money = from < first;
        if from > 0 && is(from - 1, &|c| matches!(c, '+' | '＋' | '−')) {
            from -= 1;
        }
        // What it counts.
        let mut k = j;
        if is(k, &|c| c == ' ') {
            k += 1;
        }
        let unit = k;
        let mut of = String::new();
        if is(k, &|c| c == '%' || c == '％') {
            (of, k) = ("%".into(), k + 1);
        } else if is(k, &|c| c == '成') && value <= 10. {
            (of, k, value) = ("%".into(), k + 1, value * 10.);
        } else {
            while let Some(m) = all.get(k).and_then(|c| match c.1 {
                '百' => Some(1e2),
                '千' => Some(1e3),
                '萬' | '万' => Some(1e4),
                '億' | '亿' => Some(1e8),
                '兆' => Some(1e12),
                _ => None,
            }) {
                (value, k) = (value * m, k + 1);
            }
            let left = &text[at(k)..];
            // 21 萬 家 is written with a space too.
            let spaced = usize::from(left.starts_with(' ') && k > unit);
            if let Some(u) = UNITS.iter().find(|u| left[spaced..].starts_with(**u)) {
                of = (*u).into();
                k += spaced + u.chars().count();
            } else if k == unit {
                let word: String = left.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
                let glued = unit == j;
                let more = match word.as_str() {
                    "k" | "K" if glued => Some(1e3),
                    "m" | "M" | "million" => Some(1e6),
                    "b" | "B" | "bn" | "billion" => Some(1e9),
                    _ => None,
                };
                if let Some(m) = more {
                    (value, k) = (value * m, k + word.len());
                } else if word == "x" || word == "X" {
                    (of, k) = ("倍".into(), k + 1);
                } else if word == "percent" {
                    (of, k) = ("%".into(), k + word.len());
                } else if !word.is_empty() && word.len() <= 12 && !is(k + word.len(), &|c| c.is_ascii_digit()) {
                    k += word.len();
                    of = word.to_lowercase();
                }
            }
        }
        if k == unit {
            k = j;
        }
        if money && of.is_empty() {
            of = "$".into();
        }
        made.push(Num { digits: at(from)..at(j), of, unit: at(j).max(at(unit.min(k)))..at(k).max(at(j)), value });
        i = k.max(j);
    }
    made
}

const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Clone)]
struct Eyes<'a> {
    text: &'a str,
    at: usize,
}

impl Eyes<'_> {
    fn left(&self) -> &str {
        &self.text[self.at..]
    }

    fn air(&mut self) {
        while self.left().starts_with(' ') {
            self.at += 1;
        }
    }

    fn eat(&mut self, s: &str) -> bool {
        let was = self.at;
        self.air();
        if self.left().starts_with(s) {
            self.at += s.len();
            return true;
        }
        self.at = was;
        false
    }

    fn any(&mut self, all: &[&str]) -> bool {
        all.iter().any(|s| self.eat(s))
    }

    fn number(&mut self) -> Option<f64> {
        let was = self.at;
        self.air();
        let n: String = self.left().chars().take_while(char::is_ascii_digit).collect();
        if n.is_empty() || n.len() > 4 {
            self.at = was;
            return None;
        }
        self.at += n.len();
        n.parse().ok()
    }

    fn han(&mut self) -> Option<f64> {
        let was = self.at;
        self.air();
        let mut n = None;
        while let Some(c) = self.left().chars().next().filter(|c| han_digit(*c).is_some()) {
            let v = han_digit(c).unwrap_or(0.);
            n = Some(match n {
                None => v,
                Some(o) if v == 10. => o * 10.,
                Some(o) => o + v,
            });
            self.at += c.len_utf8();
        }
        if n.is_none() {
            self.at = was;
        }
        n
    }

    fn word(&mut self) -> Option<String> {
        self.air();
        let w: String = self.left().chars().take_while(char::is_ascii_alphabetic).collect();
        if w.is_empty() {
            return None;
        }
        self.at += w.len();
        Some(w.to_lowercase())
    }
}

fn month_of(w: &str) -> Option<f64> {
    const FULL: [&str; 12] =
        ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let n = FULL.iter().position(|m| *m == w || w == &m[..3] || w == "sept" && *m == "september")?;
    Some(n as f64 + 1.)
}

/// The day or time that begins here, and where it ends.
fn when(text: &str, at: usize) -> Option<(usize, When)> {
    let mut e = Eyes { at, text };
    let day = |y: f64, m: f64, d: f64| When { at: y * 365.25 + (m - 1.) * 30.44 + d - 1., kind: Clock::Day };
    // 第一季, 第 3 週
    let mut t = e.clone();
    if t.eat("第") {
        let n = t.number().or_else(|| t.han())?;
        if t.any(&["季"]) {
            return Some((t.at, day(0., n * 3. - 2., 1.)));
        }
        return t
            .any(&["個月", "个月", "週", "周", "天", "日", "年", "月", "階段", "阶段", "期", "步"])
            .then_some((t.at, When { at: n, kind: Clock::Stage }));
    }
    let mut t = e.clone();
    if let Some(w) = t.word() {
        if let Some(m) = month_of(&w) {
            let _ = t.eat(".");
            let n = t.number();
            return Some(match n {
                Some(y) if y > 1900. => (t.at, day(y, m, 1.)),
                Some(d) if (1. ..=31.).contains(&d) => {
                    let end = t.at;
                    let year = (t.eat(",") || t.left().starts_with(' ')).then(|| t.number()).flatten().filter(|y| *y > 1900.);
                    (if year.is_some() { t.at } else { end }, day(year.unwrap_or(0.), m, d))
                }
                _ => (e.at + w.len(), day(0., m, 1.)),
            });
        }
        if let Some(d) = WEEK.iter().position(|d| w == *d || w.starts_with(d) && w.ends_with("day")) {
            return Some((t.at, When { at: d as f64, kind: Clock::Week }));
        }
        if matches!(w.as_str(), "week" | "day" | "month" | "year" | "phase" | "stage") {
            return t.number().map(|n| (t.at, When { at: n, kind: Clock::Stage }));
        }
        if w == "q" || w == "h" {
            let n = t.number().filter(|n| (1. ..=4.).contains(n))?;
            let m = if w == "q" { n * 3. - 2. } else { n * 6. - 5. };
            let end = t.at;
            let y = t.number().filter(|y| *y > 1900.);
            return Some((if y.is_some() { t.at } else { end }, day(y.unwrap_or(0.), m, 1.)));
        }
        return None;
    }
    for lead in ["星期", "週", "周", "禮拜", "礼拜"] {
        let mut t = e.clone();
        if t.eat(lead) {
            let d = "一二三四五六日天".chars().position(|c| t.left().starts_with(c))?;
            return Some((t.at + 3, When { at: d.min(6) as f64, kind: Clock::Week }));
        }
    }
    let era = e.eat("民國") || e.eat("民国");
    let n = e.number()?;
    let year = if era || n > 1900. && n < 2200. { Some(if era { n + 1911. } else { n }) } else { None };
    if let Some(y) = year {
        let end = e.at;
        let said = e.eat("年") || era;
        let near = e.at;
        // 2027 Q1, 2027 第一季, 2027 上半年
        let mut t = e.clone();
        if t.any(&["Q", "q"]) {
            let q = t.number().filter(|n| (1. ..=4.).contains(n))?;
            return Some((t.at, day(y, q * 3. - 2., 1.)));
        }
        let mut t = e.clone();
        let _ = t.eat("第");
        if let Some(q) = t.number().or_else(|| t.han()).filter(|_| t.eat("季")) {
            return Some((t.at, day(y, q * 3. - 2., 1.)));
        }
        for (s, m) in [("上半年", 1.), ("下半年", 7.), ("年初", 1.), ("年底", 12.), ("底", 12.), ("初", 1.)] {
            let mut t = e.clone();
            if t.eat(s) {
                return Some((t.at, day(y, m, 1.)));
            }
        }
        if (e.any(&["/", "-", "."]) || said)
            && let Some(m) = e.number().filter(|m| (1. ..=12.).contains(m))
        {
            let end = e.at;
            if e.any(&["/", "-", ".", "月"]) {
                let sure = e.at;
                if let Some(d) = e.number().filter(|d| (1. ..=31.).contains(d)) {
                    let _ = e.eat("日") || e.eat("號");
                    return Some((e.at, day(y, m, d)));
                }
                return Some((if e.text[end..sure].contains('月') { sure } else { end }, day(y, m, 1.)));
            }
            return Some((end, day(y, m, 1.)));
        }
        return Some((if said { near } else { end }, day(y, 1., 1.)));
    }
    let mut t = e.clone();
    if t.eat("月") {
        let end = t.at;
        if let Some(d) = t.number().filter(|d| (1. ..=31.).contains(d)) {
            let _ = t.eat("日") || t.eat("號") || t.eat("号");
            return Some((t.at, day(0., n, d)));
        }
        for (s, d) in [("上旬", 1.), ("中旬", 11.), ("下旬", 21.), ("初", 1.), ("底", 28.)] {
            if t.eat(s) {
                return Some((t.at, day(0., n, d)));
            }
        }
        return (n <= 12.).then_some((end, day(0., n, 1.)));
    }
    let mut t = e.clone();
    if t.any(&[":", "："]) && !t.left().starts_with(' ') {
        let m = t.number().filter(|m| *m < 60.);
        if let Some(m) = m.filter(|_| n < 25. && t.at - e.at >= 3) {
            return Some((t.at, When { at: n + m / 60., kind: Clock::Hour }));
        }
        return None;
    }
    let mut t = e.clone();
    if t.eat("/") {
        let d = t.number().filter(|d| (1. ..=31.).contains(d) && (1. ..=12.).contains(&n))?;
        return Some((t.at, day(0., n, d)));
    }
    let mut t = e.clone();
    if (t.eat("點") || t.eat("点")) && n < 25. {
        let half = t.eat("半");
        return Some((t.at, When { at: n + if half { 0.5 } else { 0. }, kind: Clock::Hour }));
    }
    None
}

/// Where in some words there are days and times.
fn days(text: &str) -> Vec<Range<usize>> {
    let mut made = vec![];
    let mut at = 0;
    let mut before = ' ';
    while let Some(c) = text[at..].chars().next() {
        let begins = c.is_ascii_digit() && !before.is_ascii_digit() && !matches!(before, '.' | ',') || matches!(c, '第' | '民');
        if begins && let Some((end, _)) = when(text, at) {
            made.push(at..end);
            before = ' ';
            at = end.max(at + c.len_utf8());
            continue;
        }
        before = c;
        at += c.len_utf8();
    }
    made
}

fn trimmed(text: &str, r: Range<usize>) -> Range<usize> {
    let s = &text[r.clone()];
    let a = r.start + (s.len() - s.trim_start().len());
    a..(a + s.trim().len()).max(a)
}

/// Where what it is about ends, and where what is said of it begins.
fn split(text: &str) -> Option<(usize, usize)> {
    for (i, c) in text.char_indices() {
        let after = &text[i + c.len_utf8()..];
        let before = text[..i].chars().next_back();
        let cuts = match c {
            '：' | '—' | '–' | '｜' | '|' => true,
            ':' => after.starts_with(' ') || after.is_empty() || after.chars().next().is_some_and(is_wide),
            '-' => before == Some(' ') && after.starts_with(' '),
            // A question, and its answer right behind it.
            '？' | '?' if !after.trim().is_empty() && !after.starts_with(['」', '”', '"', '）', ')', '』', '？', '?', '！', '!']) => {
                let end = i + c.len_utf8();
                let next = end + after.len() - after.trim_start().len();
                return (length(&text[..end]) <= 22.).then_some((end, next));
            }
            _ => false,
        };
        if cuts {
            let mut end = i + c.len_utf8();
            while text[end..].starts_with(['—', ' ', '–']) {
                end += text[end..].chars().next().map_or(0, char::len_utf8);
            }
            return (i > 0 && length(&text[..i]) <= 22.).then_some((text[..i].trim_end().len(), end));
        }
    }
    None
}

/// The first comma, where what is before it is short.
fn soft(text: &str) -> Option<(usize, usize)> {
    let (i, c) = text.char_indices().find(|(_, c)| matches!(c, '，' | ','))?;
    let digits = c == ',' && text[i + 1..].starts_with(|c: char| c.is_ascii_digit());
    let after = &text[i + c.len_utf8()..];
    (!digits && length(&text[..i]) <= 9. && length(&text[..i]) >= 1.5 && length(after) >= 4.)
        .then(|| (i, i + c.len_utf8() + after.len() - after.trim_start().len()))
}

/// 從 4,310 到 4,820, 4,310 → 4,820, up from 12 to 18.
fn pair(text: &str, all: &[Num]) -> Option<(Num, Num)> {
    all.windows(2).find_map(|w| {
        let (a, b) = (&w[0], &w[1]);
        let between = text[a.all().end..b.digits.start].trim();
        let before = &text[..a.digits.start];
        let goes = matches!(
            between,
            "→" | "->"
                | "變成"
                | "变成"
                | "降到"
                | "升到"
                | "增至"
                | "減至"
                | "降至"
                | "升至"
                | "提升到"
                | "增加到"
                | "減少到"
                | "成長到"
                | "縮短到"
                | "縮到"
        ) || matches!(between, "到" | "至" | "to")
            && (before.trim_end().ends_with(['從', '由', '从']) || before.trim_end().to_lowercase().ends_with("from"))
            || between.ends_with(['到', '至']) && between.chars().count() <= 5 && before.trim_end().ends_with(['從', '由', '从']);
        let same = a.of == b.of || a.of.is_empty() || b.of.is_empty();
        (goes && same && a.value > 0. && b.value > 0.).then(|| (a.clone(), b.clone()))
    })
}

const FIRST: [&str; 9] = ["首先", "第一步", "第一，", "先", "step 1", "1.", "1、", "一、", "first"];
const LAST: [&str; 6] = ["最後", "最后", "接著", "接着", "finally", "then"];

/// Reads a page. An empty paragraph says nothing, but for the one somebody is about to write in.
pub fn read(title: &str, body: &Body, writing: Option<usize>) -> Talk {
    let paras: Vec<String> = body.paras.iter().map(|p| p.text.clone()).collect();
    let seen = || body.paras.iter().enumerate().filter(|(i, p)| !p.text.trim().is_empty() || writing == Some(*i));
    let mut top = seen().map(|(_, p)| p.level).min().unwrap_or(0);
    // One sentence over all the others is what they are about.
    if seen().filter(|(_, p)| p.level == top).count() == 1 && seen().count() > 2 && seen().next().is_some_and(|(_, p)| p.level == top) {
        top += 1;
    }
    let lead = seen().next().filter(|(_, p)| p.level < top).map(|(i, _)| i);
    let mut points: Vec<Point> = vec![];
    for (i, p) in seen().filter(|(_, p)| p.level >= top) {
        if p.level > top
            && let Some(last) = points.last_mut()
        {
            last.subs.push(i);
            continue;
        }
        points.push(Point { all: trimmed(&p.text, 0..p.text.len()), para: i, ..Point::default() });
    }
    // A → B → C
    let mut goes = false;
    if let [one] = points.as_slice() {
        let text = &paras[one.para];
        let cuts: Vec<(usize, &str)> = text.match_indices(['→', '➜', '⇒']).chain(text.match_indices("->")).collect();
        let nums = numbers(text);
        if cuts.len() >= 2 || cuts.len() == 1 && pair(text, &nums).is_none() {
            let (para, mut made, mut from) = (one.para, vec![], 0);
            for (at, s) in cuts.into_iter().chain([(text.len(), "")]) {
                let all = trimmed(text, from..at);
                if !all.is_empty() {
                    made.push(Point { all, para, ..Point::default() });
                }
                from = at + s.len();
            }
            if made.len() > 1 {
                (goes, points) = (true, made);
            }
        } else if let Some(made) = counted_in_one(text, one.para) {
            points = made;
        }
    }
    let text_of = |p: &Point| &paras[p.para][p.all.clone()];
    let hard: Vec<Option<(usize, usize)>> = points.iter().map(|p| split(text_of(p))).collect();
    // What stands alone is one sentence.
    let soft: Vec<Option<(usize, usize)>> =
        points.iter().zip(&hard).map(|(p, h)| h.or_else(|| soft(text_of(p)).filter(|_| points.len() > 1))).collect();
    // A comma only parts them if it does so in all of them.
    let cuts = if soft.iter().all(Option::is_some) { soft } else { hard };
    let whens: Vec<Option<(usize, When)>> = points.iter().map(|p| when(text_of(p), 0).filter(|w| w.0 > 0)).collect();
    let timed = points.len() > 1 && whens.iter().all(Option::is_some);
    for (i, p) in points.iter_mut().enumerate() {
        let text = &paras[p.para][p.all.clone()];
        let from = p.all.start;
        let own = |r: Range<usize>| r.start + from..r.end + from;
        p.when = whens[i].map(|w| w.1);
        let cut = match whens[i].filter(|_| timed) {
            Some((end, _)) => {
                let after = &text[end..];
                let next = after.trim_start_matches([' ', '：', ':', '，', ',', '、', '—', '–', '-', '｜', '|']);
                (!next.is_empty()).then(|| (end, end + after.len() - next.len()))
            }
            None => cuts[i],
        };
        (p.head, p.rest) = match cut {
            Some((a, b)) if b < text.len() => (own(0..a), Some(own(b..text.len()))),
            // Nothing is said of it yet, but somebody is about to.
            Some((a, b)) => (own(0..a), Some(own(b..b))),
            None => (own(0..text.len()), None),
        };
        let all = numbers(text);
        let moved = |n: &Num| Num { digits: own(n.digits.clone()), unit: own(n.unit.clone()), ..n.clone() };
        p.pair = pair(text, &all).map(|(a, b)| (moved(&a), moved(&b)));
        // The number it is about: one that counts something, and rather the last one of two that go from one to the other.
        p.num = p.pair.as_ref().map(|p| p.1.clone()).or_else(|| meant(text, &all).map(moved));
    }
    let counted = points.len() > 1 && points.iter().all(|p| matches!(body.set_of(&body.paras[p.para]).dot, Some(Dot::Count(..))));
    let lower = |i: usize| points.get(i).map_or_else(String::new, |p| text_of(p).to_lowercase());
    let said =
        points.len() > 1 && FIRST.iter().any(|f| lower(0).starts_with(f)) && LAST.iter().any(|f| (1..points.len()).any(|i| lower(i).starts_with(f)));
    let ordered = counted || said || goes || points.len() > 2 && goes_on(title);
    let strong = strong(title, &paras, &points);
    Talk { lead, ordered, paras, points, strong, title: title.trim().to_owned() }
}

/// From an empty lot to the first harvest, 從想法到上市: a way, if it speaks of no numbers.
fn from_to(title: &str) -> bool {
    numbers(title).is_empty()
        && (title.starts_with("from ") && title.contains(" to ")
            || title.starts_with(['從', '从']) && title.contains('到') && title.chars().count() > 4)
}

/// Whether a title promises something that is done one step after the other.
fn goes_on(title: &str) -> bool {
    let low = title.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).collect();
    let two = title.trim_end_matches(['？', '?']);
    let ends = ["怎麼", "怎么"].iter().any(|w| two.rfind(w).is_some_and(|i| two[i + w.len()..].chars().count() <= 2));
    ends || from_to(&low)
        || any(
            title,
            &[
                "流程",
                "步驟",
                "步骤",
                "做法",
                "怎麼做",
                "怎么做",
                "怎麼用",
                "怎么用",
                "怎麼運作",
                "怎么运作",
                "如何進行",
                "如何进行",
                "三步",
                "四步",
                "五步",
            ],
        )
        || words.iter().any(|w| matches!(*w, "steps" | "process" | "workflow"))
        || words[0] == "how"
            && words[1..].iter().any(|w| matches!(*w, "to" | "works" | "work" | "moves" | "goes" | "happens" | "made" | "make" | "get" | "begin"))
}

/// 沖馬桶 27%，洗澡 21%，其他 52%: as many points as there are numbers of one kind.
fn counted_in_one(text: &str, para: usize) -> Option<Vec<Point>> {
    let mut made = vec![];
    let mut from = 0;
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let cuts = text.char_indices().filter(|(i, c)| match c {
        '，' | '、' | '；' | ';' => true,
        ',' => !(digit(text[..*i].chars().next_back()) && digit(text[i + 1..].chars().next())),
        _ => false,
    });
    for (at, len) in cuts.map(|(i, c)| (i, c.len_utf8())).chain([(text.len(), 0)]) {
        let all = trimmed(text, from..at);
        if !all.is_empty() {
            made.push(Point { all, para, ..Point::default() });
        }
        from = at + len;
    }
    let of = |p: &Point| match numbers(&text[p.all.clone()]).as_slice() {
        [n] if !n.of.is_empty() && length(&text[p.all.clone()]) <= 14. => Some(n.of.clone()),
        _ => None,
    };
    let first = of(made.first()?)?;
    (made.len() > 2 && made.iter().all(|p| of(p).as_ref() == Some(&first))).then_some(made)
}

/// The number a point is about: rather what there is than how long it took or what was hoped for, and else the first that counts something.
fn meant<'a>(text: &str, all: &'a [Num]) -> Option<&'a Num> {
    const TIMES: [&str; 18] = [
        "天",
        "週",
        "周",
        "年",
        "個月",
        "个月",
        "小時",
        "小时",
        "分鐘",
        "分钟",
        "秒",
        "工作天",
        "days",
        "weeks",
        "months",
        "years",
        "hours",
        "minutes",
    ];
    const HOPES: [&str; 9] = ["目標", "目标", "目標是", "目标是", "超過", "超过", "target", "over", "goal of"];
    let worth = |n: &Num| {
        let before = text[..n.digits.start].trim_end().to_lowercase();
        let is_time = TIMES.contains(&n.of.as_str()) && all.len() > 1;
        4 * i32::from(!n.of.is_empty()) + i32::from(before.ends_with(['有', '達', '达', '佔', '占', '共', '剩', '賺', '赚']))
            - 2 * i32::from(is_time)
            - i32::from(HOPES.iter().any(|w| before.ends_with(w)))
    };
    // Of those that are worth the same the first one counts.
    all.iter().rev().max_by_key(|n| worth(n))
}

/// The one point the title speaks of.
fn strong(title: &str, paras: &[String], points: &[Point]) -> Option<usize> {
    let named = |p: &Point| {
        let head = paras[p.para][p.head.clone()].trim();
        length(head) >= 1.5 && title.contains(head)
    };
    let mut all = points.iter().enumerate().filter(|(_, p)| named(p));
    let one = all.next()?;
    all.next().is_none().then_some(one.0)
}

/// 陳冠宇: two to four letters that begin with a family's name.
fn is_name(s: &str) -> bool {
    const FAMILIES: &str = "王李張张劉刘陳陈楊杨黃黄趙赵吳吴周徐孫孙馬马朱胡郭何高林鄭郑謝谢羅罗梁宋唐許许韓韩馮冯鄧邓曹彭曾蕭萧田董潘袁蔡蔣蒋余于杜葉叶程魏蘇苏呂吕丁任盧卢姚沈鍾钟姜崔譚谭陸陆范汪廖石金韋韦賈贾夏付方鄒邹熊白孟秦邱侯江尹薛閻阎段雷龍龙史陶賀贺毛郝顧顾龔龚邵萬万覃武錢钱戴嚴严莫孔向湯汤洪游簡简施翁柯古詹卓溫温賴赖";
    let n = s.chars().count();
    (2..=4).contains(&n) && s.chars().all(is_wide) && s.chars().next().is_some_and(|c| FAMILIES.contains(c))
}

/// 王主任, 李經理, Dr. Lee: somebody who is called by what they do.
pub fn is_somebody(head: &str) -> bool {
    const HAN: [&str; 26] = [
        "主任", "經理", "经理", "老師", "老师", "醫師", "医师", "醫生", "医生", "先生", "小姐", "女士", "組長", "组长", "課長", "课长", "店長",
        "店长", "教授", "博士", "律師", "律师", "總監", "总监", "同學", "同学",
    ];
    const LATIN: [&str; 5] = ["mr. ", "ms. ", "mrs. ", "dr. ", "prof. "];
    let head = head.trim();
    let n = head.chars().count();
    (3..=5).contains(&n) && HAN.iter().any(|w| head.ends_with(w)) || LATIN.iter().any(|w| head.to_lowercase().starts_with(w))
}

fn any(s: &str, words: &[&str]) -> bool {
    let s = s.to_lowercase();
    words.iter().any(|w| s.contains(w))
}

impl Talk {
    pub fn head(&self, i: usize) -> &str {
        let p = &self.points[i];
        &self.paras[p.para][p.head.clone()]
    }

    pub fn rest(&self, i: usize) -> &str {
        let p = &self.points[i];
        p.rest.clone().map_or("", |r| &self.paras[p.para][r])
    }

    /// Whether so many points still have room in a kind of drawing. While somebody writes, a page keeps its form as long as it can.
    pub fn has_room(&self, kind: Kind) -> bool {
        let n = self.points.len();
        match kind {
            Kind::Cards | Kind::Timeline | Kind::Parts => (2..=8).contains(&n),
            Kind::Steps => (2..=6).contains(&n),
            Kind::Trend => (3..=12).contains(&n) && self.points.iter().all(|p| p.num.is_some()),
            Kind::Metrics => (2..=5).contains(&n),
            Kind::Ranking | Kind::People => (2..=10).contains(&n),
            Kind::Versus => n == 2,
            Kind::Figure | Kind::Statement | Kind::Quote => n == 1,
            Kind::List => n > 1,
        }
    }

    /// In which ways this page can be drawn, the best one first.
    pub fn kinds(&self) -> Vec<Kind> {
        let n = self.points.len();
        let p = &self.points;
        if n == 0 {
            return vec![];
        }
        let all = |f: &dyn Fn(&Point) -> bool| p.iter().all(f);
        let text = |p: &Point| &self.paras[p.para][p.all.clone()];
        let longest = p.iter().map(|p| length(text(p))).fold(0., f32::max);
        let mut made = vec![];
        if n == 1 {
            let t = text(&p[0]);
            let quoted = t.starts_with(['「', '“', '"', '『']) && t.contains(['」', '”', '"', '』']);
            if quoted {
                made.push(Kind::Quote);
            }
            if p[0].num.as_ref().is_some_and(|n| !n.of.is_empty()) {
                made.push(Kind::Figure);
            }
            made.push(Kind::Statement);
            return made;
        }
        fn num(p: &Point) -> Option<&Num> {
            p.num.as_ref()
        }
        let same_unit = all(&|q| num(q).is_some_and(|n| num(&p[0]).is_some_and(|f| f.of == n.of)));
        let parts = same_unit && num(&p[0]).is_some_and(Num::is_part) && (2..=6).contains(&n);
        let sum: f64 = p.iter().filter_map(num).map(|n| n.value).sum();
        let whole = parts && (sum - 100.).abs() < 1.6;
        let short = longest <= 46.;
        let few_subs = all(&|p| p.subs.is_empty());
        let times = p.iter().map(|p| p.when).collect::<Option<Vec<_>>>().filter(|w| w.iter().all(|t| t.kind == w[0].kind));
        // A number is what a point is about if it stands in its head, or right behind it.
        let speaks = |q: &Point| {
            num(q).is_some_and(|n| {
                (!n.of.is_empty() || !n.unit.is_empty())
                    && (n.digits.start < q.head.end || q.rest.as_ref().is_some_and(|r| n.digits.start <= r.start + 12))
            })
        };
        // Or if there is nothing else beside it: Shops: 3.
        let alone = |q: &Point| {
            num(q).is_some_and(|n| {
                n.unit.end.max(n.digits.end) >= q.all.end && (q.rest.is_none() || q.rest.as_ref().is_some_and(|r| n.digits.start <= r.start + 1))
            })
        };
        let numbered = all(&|q| speaks(q) || alone(q));
        let people = any(
            &self.title,
            &["團隊", "团队", "成員", "成员", "講師", "讲师", "講者", "講者", "team", "speakers", "founders", "創辦人", "创办人", "主管"],
        ) && all(&|q| q.rest.is_some() && length(&self.paras[q.para][q.head.clone()]) <= 9.)
            || n > 1
                && any(&self.title, &["分工", "組員", "组员", "名單", "名单", "負責", "负责", "誰", "谁"])
                && all(&|q| q.rest.is_some() && is_name(self.paras[q.para][q.head.clone()].trim()))
            || n > 1 && all(&|q| q.rest.is_some() && is_somebody(&self.paras[q.para][q.head.clone()]));
        let against = n == 2
            && (all(&|p| !p.subs.is_empty())
                || any(self.head(0), &["以前", "過去", "过去", "現在", "现在", "before", "原本", "舊", "旧", "優點", "优点", "pros", "do"])
                    && self.rest(0).len() + self.rest(1).len() > 0);
        // One number at one time after the other.
        if times.is_some() && same_unit && (3..=12).contains(&n) && all(&alone) && few_subs {
            made.push(Kind::Trend);
        }
        if times.is_some() && n <= 7 {
            made.push(Kind::Timeline);
        }
        if people && n <= 8 {
            made.push(Kind::People);
        }
        if whole {
            made.push(Kind::Parts);
        }
        if self.ordered && n <= 6 {
            made.push(Kind::Steps);
        }
        if against {
            made.push(Kind::Versus);
        }
        if same_unit
            && numbered
            && (3..=8).contains(&n)
            && few_subs
            && short
            && (all(&alone) || num(&p[0]).is_some_and(|n| !n.of.is_empty()))
            && all(&|q| q.pair.is_none())
        {
            made.push(Kind::Ranking);
        }
        if numbered && n <= 4 && few_subs {
            made.push(Kind::Metrics);
        }
        if n <= 6 && longest <= 90. {
            made.push(Kind::Cards);
        }
        made.push(Kind::List);
        // What fits as well, for those who want it otherwise.
        if n == 2 {
            made.push(Kind::Versus);
        }
        if n <= 6 && longest <= 60. {
            made.push(Kind::Steps);
        }
        let named = |q: &Point| {
            q.rest.is_some()
                && !self.paras[q.para][q.head.clone()].contains(|c: char| c.is_ascii_digit())
                && num(q).is_none_or(|n| n.digits.start >= q.head.end)
        };
        if n <= 8 && times.is_none() && all(&named) && longest <= 40. && few_subs {
            made.push(Kind::People);
        }
        let mut seen = vec![];
        made.retain(|k| {
            !seen.contains(k) && {
                seen.push(*k);
                true
            }
        });
        made
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iceoff_slides::{Para, Room};

    use super::*;

    fn talk(title: &str, text: &str) -> Talk {
        let paras = text
            .lines()
            .map(|l| Para { level: (l.len() - l.trim_start_matches('\t').len()) as u8, ..Para::plain(l.trim_start_matches('\t')) })
            .collect();
        read(title, &Body::new(paras, Room::default(), Arc::default()), None)
    }

    fn first(title: &str, text: &str) -> Kind {
        talk(title, text).kinds()[0]
    }

    #[test]
    fn numbers_are_found_with_what_they_count() {
        let all = |t: &str| {
            numbers(t).into_iter().map(|n| (t[n.digits.clone()].to_owned(), t[n.unit.clone()].to_owned(), n.value, n.of)).collect::<Vec<_>>()
        };
        let one = |t: &str, d: &str, u: &str, v: f64, of: &str| assert_eq!(all(t), [(d.to_owned(), u.to_owned(), v, of.to_owned())], "{t}");
        one("每家店每月少收 1.8 萬元", "1.8", "萬元", 18000., "元");
        one("營收成長 34.5%", "34.5", "%", 34.5, "%");
        one("三成的店月底才發現", "三", "成", 30., "%");
        one("一半的人", "一半", "", 50., "%");
        one("NT$1,200", "NT$1,200", "", 1200., "$");
        one("saves 74 minutes a day", "74", "minutes", 74., "minutes");
        one("$3.2M in revenue", "$3.2", "M", 3.2e6, "$");
        one("21 萬家", "21", "萬家", 210_000., "家");
        for none in ["2027 年第一季", "Q1 的事", "3 月 15 日", "第 3 名", "9:30 開會", "iPhone15", "2026/3/5"] {
            assert!(all(none).is_empty(), "{none}: {:?}", all(none));
        }
        assert_eq!(all("從 4,310 到 4,820 家").len(), 2);
    }

    #[test]
    fn days_can_be_put_in_order() {
        let at = |t: &str| when(t, 0).map(|w| (t[..w.0].to_owned(), w.1.kind));
        for (t, said, kind) in [
            ("2027 Q1：推出", "2027 Q1", Clock::Day),
            ("2027 年 3 月 開始", "2027 年 3 月", Clock::Day),
            ("3 月 15 日試營運", "3 月 15 日", Clock::Day),
            ("2027/3/15 開幕", "2027/3/15", Clock::Day),
            ("第一季 準備", "第一季", Clock::Day),
            ("9:30 報到", "9:30", Clock::Hour),
            ("週三 交稿", "週三", Clock::Week),
            ("第 2 週：訓練", "第 2 週", Clock::Stage),
            ("March 2027 launch", "March 2027", Clock::Day),
            ("Mar 5 kick-off", "Mar 5", Clock::Day),
            ("Week 3 testing", "Week 3", Clock::Stage),
            ("民國 116 年 2 月 1 日 簽約", "民國 116 年 2 月 1 日", Clock::Day),
        ] {
            assert_eq!(at(t), Some((said.to_owned(), kind)), "{t}");
        }
        for none in ["市場有 62 萬家", "74 分鐘", "Market size", "3 個原因"] {
            assert_eq!(at(none), None, "{none}");
        }
        assert!(when("2027 Q3", 0).unwrap().1.at > when("2027 Q1", 0).unwrap().1.at);
        assert!(when("12 月 1 日", 0).unwrap().1.at > when("3 月 15 日", 0).unwrap().1.at);
    }

    #[test]
    fn a_page_is_drawn_as_what_it_says() {
        assert_eq!(first("接下來 18 個月", "2027 Q1：推出多店管理\n2027 Q3：付費店家達到 5,000 家\n2028 Q1：進入馬來西亞"), Kind::Timeline);
        assert_eq!(first("剩食重量", "第 1 週 86 公斤\n第 2 週 71 公斤\n第 3 週 52 公斤"), Kind::Trend);
        assert_eq!(first("分工", "陳冠宇：後端\n黃品妤：畫面"), Kind::People);
        assert_eq!(first("市場有 62 萬家小店", "餐飲：21 萬家\n零售：18 萬家\n美容美髮：9 萬家"), Kind::Ranking);
        assert_eq!(first("資金用途", "產品研發：45%\n業務和通路：35%\n客服：20%"), Kind::Parts);
        assert_eq!(
            first("小店每天花 74 分鐘在對帳", "74 分鐘：店主每天花在對帳的時間\n三成：月底才發現帳對不起來\n1.8 萬元：每家店每月因此少收的錢"),
            Kind::Metrics
        );
        assert_eq!(
            first("帳對不起來的三個原因", "管道太多：現金、刷卡、外送平台各有報表\n時間對不上：平台隔七天才撥款\n沒有人專門管：老闆打烊後自己來"),
            Kind::Cards
        );
        assert_eq!(first("怎麼做", "拍照 → 比對 → 提醒"), Kind::Steps);
        assert_eq!(first("How an order moves", "Take the order: by phone\nBake: ovens start at 4\nDeliver: by bike"), Kind::Steps);
        assert_eq!(first("We grew", "Revenue: $1.2M\nRepeat customers 64%\nNew shops: 3\nBread sold 410,000"), Kind::Metrics);
        assert_eq!(first("Revenue", "48.2 million: this quarter\n12%: more than last quarter\n103%: of the plan"), Kind::Metrics);
        assert_eq!(first("團隊", "周以安：執行長\n林書瑋：技術長\n許家瑜：營運長"), Kind::People);
        assert_eq!(first("差在哪", "以前：每天對帳 74 分鐘\n現在：每天 3 分鐘"), Kind::Versus);
        assert_eq!(first("留得住", "94% 的店家第三個月還在付費"), Kind::Figure);
        assert_eq!(first("", "我們只做一件事"), Kind::Statement);
        assert_eq!(first("客人怎麼說", "「終於可以準時關店了。」台北，早餐店老闆"), Kind::Quote);
        assert_eq!(first("Plan", "First, call the ten largest stores\nThen visit three of them\nFinally, write down what they need"), Kind::Steps);
    }

    #[test]
    fn heads_are_told_from_what_is_said_of_them() {
        let t = talk("", "拍照，把當天的日結單拍下來\n比對，自動跟銀行核對\n提醒，有差額的時候通知店主");
        assert_eq!((t.head(0), t.rest(0)), ("拍照", "把當天的日結單拍下來"));
        // One without a comma, and none is parted.
        let t = talk("", "拍照，把當天的日結單拍下來\n自動跟銀行核對");
        assert_eq!((t.head(0), t.rest(0)), ("拍照，把當天的日結單拍下來", ""));
        let t = talk("", "對帳時間從 74 分鐘降到 3 分鐘");
        assert_eq!(t.points[0].pair.as_ref().map(|p| (p.0.value, p.1.value)), Some((74., 3.)));
    }

    #[test]
    fn what_the_title_speaks_of_matters_most() {
        assert_eq!(talk("餐飲最大", "零售：18 萬家\n餐飲：21 萬家\n美容美髮：9 萬家").strong, Some(1));
        assert_eq!(talk("市場", "零售：18 萬家\n餐飲：21 萬家").strong, None);
    }
}
