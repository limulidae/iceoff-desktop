//! How a value is shown: the patterns such as `#,##0.00` that files write for it.

use crate::date;
use crate::value::{Value, plain};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    Black,
    Blue,
    Cyan,
    Green,
    Magenta,
    Red,
    White,
    Yellow,
}

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Text(String),
    /// As wide as this letter, with nothing in it.
    Blank(char),
    /// This letter as often as there is room.
    Fill(char),
    /// `0`, `#` or `?`
    Digit(char),
    Point,
    /// `E+` and the digits after it.
    Power {
        plus: bool,
        digits: usize,
    },
    Percent,
    /// `/` between two rows of digits.
    Over,
    Year(usize),
    /// Counted from 1912, as Taiwan does, and what that is called.
    OwnYear,
    Era(usize),
    Month(usize),
    Day(usize),
    Hour(usize),
    Minute(usize),
    Second(usize),
    /// Behind the point of the seconds.
    Fraction(usize),
    /// Hours, minutes or seconds that do not begin anew: `[h]`.
    All(char, usize),
    Half {
        long: bool,
    },
    /// The value itself, if it is words.
    Words,
    General,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Less(f64),
    AtMost(f64),
    More(f64),
    AtLeast(f64),
    Equal(f64),
    Unequal(f64),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
    pieces: Vec<Piece>,
    when: Option<When>,
    color: Option<Color>,
    /// Commas between thousands.
    grouped: bool,
    /// Commas at the end, each of which leaves out three digits.
    thousands: i32,
    percents: i32,
    is_moment: bool,
    twelve: bool,
    chinese: bool,
    /// Digits as Chinese writes them, small or as on a cheque.
    digits: Option<bool>,
}

/// A pattern, read.
#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    parts: Vec<Part>,
}

/// A value as it is to be seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    pub color: Option<Color>,
    /// Where one letter fills whatever room is left.
    pub fill: Option<(usize, char)>,
}

impl Default for Format {
    fn default() -> Self {
        Self::read("General")
    }
}

impl Format {
    pub fn read(code: &str) -> Self {
        let mut parts: Vec<Part> = sections(code).into_iter().map(part).collect();
        if parts.is_empty() {
            parts.push(Part { pieces: vec![Piece::General], ..Part::default() });
        }
        Self { parts }
    }

    /// Whether it shows days or times.
    pub fn is_moment(&self) -> bool {
        self.parts.first().is_some_and(|p| p.is_moment)
    }

    pub fn is_general(&self) -> bool {
        matches!(self.parts.first().map(|p| &p.pieces[..]), Some([Piece::General]))
    }

    pub fn is_percent(&self) -> bool {
        self.parts.first().is_some_and(|p| p.percents > 0)
    }

    /// Digits behind the point.
    pub fn places(&self) -> usize {
        let Some(p) = self.parts.first() else { return 0 };
        p.pieces.iter().skip_while(|p| **p != Piece::Point).filter(|p| matches!(p, Piece::Digit(_))).count()
    }

    /// `most` is how many signs a number without a pattern may have.
    pub fn show(&self, value: &Value, most: usize) -> Shown {
        match value {
            Value::Empty => Shown::default(),
            Value::Bool(_) | Value::Fault(_) => Shown { text: value.to_string(), ..Shown::default() },
            Value::Text(t) => {
                let words = self.parts.get(3).or_else(|| self.parts.iter().find(|p| p.pieces.contains(&Piece::Words)));
                match words {
                    Some(p) => p.words(t),
                    None => Shown { text: t.to_string(), ..Shown::default() },
                }
            }
            Value::Number(n) => self.number(*n, most),
        }
    }

    fn number(&self, n: f64, most: usize) -> Shown {
        let numbers = &self.parts[..self.parts.len().min(3)];
        // What reads as zero once it is rounded is shown as zero, not as less than nothing.
        let (part, own_sign) = if numbers.iter().any(|p| p.when.is_some()) {
            let fits = |p: &&Part| match p.when {
                None => true,
                Some(When::Less(x)) => n < x,
                Some(When::AtMost(x)) => n <= x,
                Some(When::More(x)) => n > x,
                Some(When::AtLeast(x)) => n >= x,
                Some(When::Equal(x)) => n == x,
                Some(When::Unequal(x)) => n != x,
            };
            match numbers.iter().find(fits) {
                Some(p) => {
                    (p, numbers.len() > 1 && p.when.is_some_and(|w| matches!(w, When::Less(x) if x <= 0.) || matches!(w, When::AtMost(x) if x < 0.)))
                }
                None => return Shown { text: "#".repeat(8), ..Shown::default() },
            }
        } else {
            match numbers {
                [a] => (a, false),
                [_, b, ..] if n < 0. => (b, true),
                [_, _, c] if n == 0. => (c, false),
                [a, ..] => (a, false),
                [] => return Shown { text: general(n, most), ..Shown::default() },
            }
        };
        if part.pieces == [Piece::Words] {
            return Shown { color: part.color, fill: None, text: general(n, most) };
        }
        part.number(n, own_sign, most)
    }
}

/// Without a pattern: as many digits as there is room for.
pub fn general(n: f64, most: usize) -> String {
    let full = plain(n);
    if full.chars().count() <= most {
        return full;
    }
    let sign = usize::from(n < 0.);
    let room = most.saturating_sub(sign);
    let whole = if n.abs() < 1. { 1 } else { n.abs().log10().floor() as usize + 1 };
    if whole <= room && n.abs() >= 1e-4 || n == 0. {
        let places = room.saturating_sub(whole + 1);
        let text = format!("{n:.places$}");
        return if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text };
    }
    for places in (0..room.saturating_sub(5)).rev() {
        let text = format!("{n:.places$e}");
        let Some((digits, power)) = text.split_once('e') else { break };
        let digits = if digits.contains('.') { digits.trim_end_matches('0').trim_end_matches('.') } else { digits };
        let (mark, power) = power.strip_prefix('-').map_or(('+', power), |p| ('-', p));
        let text = format!("{digits}E{mark}{power:0>2}");
        if text.len() <= most {
            return text;
        }
    }
    "#".repeat(most.max(1))
}

/// Cut where a `;` is that is not within quotation marks or brackets.
fn sections(code: &str) -> Vec<Vec<char>> {
    let mut all = vec![vec![]];
    let (mut quoted, mut bracket, mut skip) = (false, false, false);
    for c in code.chars() {
        let ends = !quoted && !bracket && !skip && c == ';';
        match c {
            _ if skip => skip = false,
            '"' if !bracket => quoted = !quoted,
            '\\' | '_' | '*' if !quoted && !bracket => skip = true,
            '[' if !quoted => bracket = true,
            ']' if !quoted => bracket = false,
            _ => {}
        }
        if ends {
            all.push(vec![]);
        } else if let Some(a) = all.last_mut() {
            a.push(c);
        }
    }
    all.truncate(4);
    if all.len() == 1 && all[0].is_empty() { vec![] } else { all }
}

fn part(code: Vec<char>) -> Part {
    let mut p = Part::default();
    let mut i = 0;
    let run = |i: usize| code[i..].iter().take_while(|c| c.eq_ignore_ascii_case(&code[i])).count();
    let starts = |i: usize, t: &str| t.chars().enumerate().all(|(k, c)| code.get(i + k).is_some_and(|d| d.eq_ignore_ascii_case(&c)));
    let mut text = |p: &mut Part, t: &str| match p.pieces.last_mut() {
        Some(Piece::Text(l)) => l.push_str(t),
        _ => p.pieces.push(Piece::Text(t.to_owned())),
    };
    while i < code.len() {
        let c = code[i];
        match c {
            '"' => {
                let end = code[i + 1..].iter().position(|c| *c == '"').map_or(code.len(), |e| i + 1 + e);
                text(&mut p, &code[i + 1..end].iter().collect::<String>());
                i = end + 1;
            }
            '\\' => {
                if let Some(c) = code.get(i + 1) {
                    text(&mut p, &c.to_string());
                }
                i += 2;
            }
            '_' => {
                p.pieces.extend(code.get(i + 1).map(|c| Piece::Blank(*c)));
                i += 2;
            }
            '*' => {
                p.pieces.extend(code.get(i + 1).map(|c| Piece::Fill(*c)));
                i += 2;
            }
            '[' => {
                let end = code[i..].iter().position(|c| *c == ']').map_or(code.len(), |e| i + e);
                let inner: String = code[i + 1..end].iter().collect();
                i = end + 1;
                bracket(&mut p, &inner, &mut text);
            }
            '0' | '#' | '?' => {
                p.pieces.push(Piece::Digit(c));
                i += 1;
            }
            '.' => {
                // 0.00 has one; s.00 are parts of a second.
                let zeros = code[i + 1..].iter().take_while(|c| **c == '0').count();
                if p.is_moment && zeros > 0 {
                    p.pieces.push(Piece::Fraction(zeros));
                    i += 1 + zeros;
                } else {
                    if p.is_moment {
                        text(&mut p, ".")
                    } else {
                        p.pieces.push(Piece::Point)
                    }
                    i += 1;
                }
            }
            ',' => {
                let is_digit = |p: Option<&char>| p.is_some_and(|c| matches!(c, '0' | '#' | '?'));
                let before = p.pieces.last().is_some_and(|l| matches!(l, Piece::Digit(_))) || p.thousands > 0;
                let more = code[i..].iter().find(|c| **c != ',');
                match (before, is_digit(more)) {
                    (true, true) => p.grouped = true,
                    (true, false) => p.thousands += 1,
                    _ => text(&mut p, ","),
                }
                i += 1;
            }
            '%' => {
                p.pieces.push(Piece::Percent);
                p.percents += 1;
                i += 1;
            }
            'E' | 'e' if matches!(code.get(i + 1), Some('+' | '-')) => {
                let digits = code[i + 2..].iter().take_while(|c| matches!(c, '0' | '#' | '?')).count();
                p.pieces.push(Piece::Power { digits, plus: code[i + 1] == '+' });
                i += 2 + digits;
            }
            '/' if matches!(p.pieces.last(), Some(Piece::Digit(_))) && code.get(i + 1).is_some_and(|c| matches!(c, '0' | '#' | '?' | '1'..='9')) => {
                p.pieces.push(Piece::Over);
                i += 1;
            }
            '@' => {
                p.pieces.push(Piece::Words);
                i += 1;
            }
            _ if starts(i, "general") => {
                p.pieces.push(Piece::General);
                i += 7;
            }
            _ if starts(i, "am/pm") || starts(i, "a/p") || starts(i, "上午/下午") => {
                let long = !starts(i, "a/p");
                p.pieces.push(Piece::Half { long });
                (p.is_moment, p.twelve) = (true, true);
                p.chinese |= c == '上';
                i += if long { 5 } else { 3 };
            }
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' | 'e' | 'g' | 'G' | 'a' | 'A' | 'b' | 'B' => {
                let n = run(i);
                i += n;
                let piece = match c.to_ascii_lowercase() {
                    'y' | 'b' => Piece::Year(n),
                    'm' => Piece::Month(n),
                    'd' => Piece::Day(n),
                    'h' => Piece::Hour(n),
                    's' => Piece::Second(n),
                    'e' => Piece::OwnYear,
                    'g' => Piece::Era(n),
                    // aaaa is the day of the week, in Japanese and Chinese files.
                    _ if n >= 3 => {
                        p.chinese = true;
                        Piece::Day(n.min(4))
                    }
                    _ => {
                        text(&mut p, &c.to_string().repeat(n));
                        continue;
                    }
                };
                p.is_moment = true;
                p.pieces.push(piece);
            }
            c => {
                text(&mut p, &c.to_string());
                i += 1;
            }
        }
    }
    // An m beside hours or seconds is minutes.
    let clock: Vec<usize> = (0..p.pieces.len())
        .filter(|i| matches!(p.pieces[*i], Piece::Hour(_) | Piece::Month(_) | Piece::Second(_) | Piece::All(..) | Piece::Day(_) | Piece::Year(_)))
        .collect();
    for (k, i) in clock.iter().enumerate() {
        let near = |k: Option<usize>| k.and_then(|k| clock.get(k)).map(|i| &p.pieces[*i]);
        let is_minute =
            matches!(near(k.checked_sub(1)), Some(Piece::Hour(_) | Piece::All('h', _))) || matches!(near(Some(k + 1)), Some(Piece::Second(_)));
        if let (Piece::Month(n @ 1..=2), true) = (&p.pieces[*i], is_minute) {
            p.pieces[*i] = Piece::Minute(*n);
        }
    }
    p
}

fn bracket(p: &mut Part, inner: &str, text: &mut impl FnMut(&mut Part, &str)) {
    let low = inner.to_ascii_lowercase();
    let color = match &*low {
        "black" | "黑色" => Some(Color::Black),
        "blue" | "藍色" => Some(Color::Blue),
        "cyan" => Some(Color::Cyan),
        "green" | "綠色" => Some(Color::Green),
        "magenta" => Some(Color::Magenta),
        "red" | "紅色" => Some(Color::Red),
        "white" => Some(Color::White),
        "yellow" => Some(Color::Yellow),
        _ => None,
    };
    if color.is_some() {
        p.color = color;
        return;
    }
    if let Some(all) = low.chars().next().filter(|c| matches!(c, 'h' | 'm' | 's') && low.chars().all(|d| d == *c)) {
        p.pieces.push(Piece::All(all, low.len()));
        p.is_moment = true;
        return;
    }
    if let Some(d) = low.strip_prefix("dbnum") {
        p.digits = match d {
            "1" => Some(false),
            "2" => Some(true),
            _ => None,
        };
        return;
    }
    if let Some(money) = inner.strip_prefix('$') {
        let (coin, place) = money.split_once('-').unwrap_or((money, ""));
        if !coin.is_empty() {
            text(p, coin);
        }
        // The last four digits are a language: 0404 is Taiwan, 0804 China.
        let place = place.split(',').next().unwrap_or("");
        let language = u32::from_str_radix(&place[place.len().saturating_sub(4)..], 16).unwrap_or(0) & 0x3ff;
        p.chinese |= language == 4;
        return;
    }
    let signs = [
        ("<=", When::AtMost as fn(f64) -> When),
        (">=", When::AtLeast),
        ("<>", When::Unequal),
        ("<", When::Less),
        (">", When::More),
        ("=", When::Equal),
    ];
    p.when = signs.into_iter().find_map(|(s, w)| Some(w(low.strip_prefix(s)?.trim().parse().ok()?)));
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const SMALL: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
const LARGE: [&str; 10] = ["零", "壹", "貳", "參", "肆", "伍", "陸", "柒", "捌", "玖"];

/// 1234 as 一千二百三十四, or 壹仟貳佰參拾肆 as on a cheque.
pub fn in_chinese(n: u64, large: bool) -> String {
    let digits = if large { LARGE } else { SMALL };
    let units = if large { ["", "拾", "佰", "仟"] } else { ["", "十", "百", "千"] };
    let zero = if large { "零" } else { "〇" };
    if n == 0 {
        return zero.into();
    }
    let groups = ["", "萬", "億", "兆", "京"];
    let (mut all, mut gap) = (String::new(), false);
    for g in (0..5).rev() {
        let part = n / 10u64.pow(4 * g) % 10_000;
        if part == 0 {
            gap = !all.is_empty();
            continue;
        }
        for u in (0..4).rev() {
            let d = (part / 10u64.pow(u) % 10) as usize;
            if d == 0 {
                gap |= !all.is_empty();
                continue;
            }
            if gap {
                all.push_str(zero);
                gap = false;
            }
            // 十二, not 一十二.
            if !(d == 1 && u == 1 && all.is_empty() && !large) {
                all.push_str(digits[d]);
            }
            all.push_str(units[u as usize]);
        }
        gap = false;
        all.push_str(groups[g as usize]);
    }
    all
}

impl Part {
    fn words(&self, t: &str) -> Shown {
        let mut s = Shown { color: self.color, ..Shown::default() };
        for p in &self.pieces {
            match p {
                Piece::Words | Piece::General => s.text.push_str(t),
                Piece::Text(t) => s.text.push_str(t),
                Piece::Blank(_) => s.text.push(' '),
                Piece::Fill(c) => s.fill = Some((s.text.len(), *c)),
                _ => {}
            }
        }
        s
    }

    fn number(&self, n: f64, own_sign: bool, most: usize) -> Shown {
        if self.is_moment {
            return self.moment(n);
        }
        let mut s = Shown { color: self.color, ..Shown::default() };
        let has_digits = self.pieces.iter().any(|p| matches!(p, Piece::Digit(_)));
        let scaled = n.abs() * 100f64.powi(self.percents) / 1000f64.powi(self.thousands);
        if self.pieces.contains(&Piece::Over) {
            return self.fraction(n, own_sign);
        }
        let point = self.pieces.iter().position(|p| *p == Piece::Point);
        let power = self.pieces.iter().position(|p| matches!(p, Piece::Power { .. }));
        let is_digit = |i: &usize| matches!(self.pieces[*i], Piece::Digit(_));
        let end = power.unwrap_or(self.pieces.len());
        let before: Vec<usize> = (0..point.unwrap_or(end)).filter(is_digit).collect();
        let after: Vec<usize> = point.map_or(vec![], |p| (p..end).filter(is_digit).collect());
        let (mut mantissa, mut exponent) = (scaled, 0);
        if power.is_some() && scaled != 0. {
            let wide = before.len().max(1) as i32;
            exponent = scaled.log10().floor() as i32;
            exponent = if wide > 1 { exponent.div_euclid(wide) * wide } else { exponent };
            mantissa = scaled / 10f64.powi(exponent);
            // 9.996 with two places is 1.00 of the next.
            if rounded(mantissa, after.len()).split('.').next().is_some_and(|w| w.len() > wide as usize) {
                exponent += wide;
                mantissa = scaled / 10f64.powi(exponent);
            }
        }
        let text = rounded(mantissa, after.len());
        let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
        let is_zero = whole == "0" && part.bytes().all(|b| b == b'0');
        if n < 0. && !own_sign && (!is_zero || !has_digits) {
            s.text.push('-');
        }
        let whole: Vec<char> = if whole == "0" { vec![] } else { whole.chars().collect() };
        let mut written = 0;
        let part: Vec<char> = part.chars().collect();
        for (i, p) in self.pieces.iter().enumerate() {
            match p {
                Piece::Text(t) => s.text.push_str(t),
                Piece::Blank(_) => s.text.push(' '),
                Piece::Fill(c) => s.fill = Some((s.text.len(), *c)),
                Piece::Percent => s.text.push('%'),
                Piece::Words => {}
                Piece::General => s.text.push_str(&general(n.abs(), most)),
                Piece::Point => {
                    // 0.# shows no point where nothing follows, as nobody would write one.
                    let shown = after.iter().enumerate().any(|(k, i)| self.pieces[*i] != Piece::Digit('#') || part[k..].iter().any(|c| *c != '0'));
                    if shown || after.is_empty() {
                        s.text.push('.');
                    }
                }
                Piece::Power { plus, digits } => {
                    s.text.push('E');
                    if exponent < 0 || *plus {
                        s.text.push(if exponent < 0 { '-' } else { '+' });
                    }
                    s.text.push_str(&format!("{:0>1$}", exponent.abs(), digits));
                }
                Piece::Digit(kind) if point.is_none_or(|p| i < p) && i < end => {
                    let at = before.iter().position(|b| *b == i).unwrap_or(0);
                    let left = before.len() - at;
                    // The first place takes all that is in front of it as well.
                    let from = if at == 0 { 0 } else { whole.len().saturating_sub(left) };
                    let to = (whole.len() + 1).saturating_sub(left).min(whole.len());
                    let mut put = |c: char, s: &mut Shown, from_right: usize| {
                        if self.grouped && written > 0 && from_right % 3 == 2 {
                            s.text.push(',');
                        }
                        s.text.push(c);
                        written += 1;
                    };
                    if to > from {
                        for (k, c) in whole[from..to].iter().enumerate() {
                            put(*c, &mut s, whole.len() - 1 - (from + k));
                        }
                    } else if *kind == '0' {
                        put('0', &mut s, left - 1);
                    } else if *kind == '?' {
                        s.text.push(' ');
                    }
                }
                Piece::Digit(kind) if i < end => {
                    let at = after.iter().position(|b| *b == i).unwrap_or(0);
                    if *kind == '0' || part[at..].iter().any(|c| *c != '0') {
                        s.text.push(part[at]);
                    } else if *kind == '?' {
                        s.text.push(' ');
                    }
                }
                _ => {}
            }
        }
        if let Some(large) = self.digits.filter(|_| scaled < 1e19) {
            s.text = match self.pieces.contains(&Piece::General) {
                true if n.fract() == 0. => format!("{}{}", if n < 0. { "-" } else { "" }, in_chinese(scaled as u64, large)),
                _ => {
                    s.text.chars().map(|c| c.to_digit(10).map_or(c.to_string(), |d| (if large { LARGE } else { SMALL })[d as usize].into())).collect()
                }
            };
        }
        s
    }

    /// `# ?/?`
    fn fraction(&self, n: f64, own_sign: bool) -> Shown {
        let over = self.pieces.iter().position(|p| *p == Piece::Over).unwrap_or(0);
        let digits = self.pieces[over..].iter().filter(|p| matches!(p, Piece::Digit(_))).count().clamp(1, 5);
        // A number written there is what it is divided by, as in # ?/8.
        let fixed: String = self.pieces[over + 1..].iter().map_while(|p| if let Piece::Text(t) = p { Some(t.as_str()) } else { None }).collect();
        let fixed: Option<u64> = fixed.trim().parse().ok().filter(|n| *n > 0);
        let with_whole = self.pieces[..over].iter().any(|p| matches!(p, Piece::Text(t) if t.contains(' ')));
        let (mut whole, part) = if with_whole { (n.abs().floor(), n.abs().fract()) } else { (0., n.abs()) };
        let most = 10u64.pow(digits as u32) - 1;
        let (mut a, b) = match fixed {
            Some(b) => ((part * b as f64).round() as u64, b),
            None => {
                let near = (1..=most).map(|b| ((part * b as f64).round(), b)).min_by(|x, y| {
                    let far = |(a, b): &(f64, u64)| ((a / *b as f64 - part).abs() * 1e12).round();
                    far(x).total_cmp(&far(y))
                });
                near.map_or((0, 1), |(a, b)| (a as u64, b))
            }
        };
        if with_whole && a == b {
            (whole, a) = (whole + 1., 0);
        }
        let sign = if n < 0. && !own_sign { "-" } else { "" };
        let text = match (with_whole, a) {
            (true, 0) => format!("{sign}{whole}"),
            (true, _) if whole > 0. => format!("{sign}{whole} {a}/{b}"),
            _ => format!("{sign}{a}/{b}"),
        };
        Shown { color: self.color, fill: None, text }
    }

    fn moment(&self, n: f64) -> Shown {
        let mut s = Shown { color: self.color, ..Shown::default() };
        if !(0. ..2_958_466.).contains(&n) {
            s.text = "#".repeat(8);
            return s;
        }
        // Seconds are rounded, not cut off, unless parts of them are shown.
        let finest = self.pieces.iter().find_map(|p| if let Piece::Fraction(n) = p { Some(*n as i32) } else { None }).unwrap_or(0);
        let parts = 86_400. * 10f64.powi(finest);
        let n = (n * parts).round() / parts;
        let day = n.floor() as i64;
        let (y, m, d) = date::date(day);
        let (h, min, sec, ms) = date::time(n);
        let padded = |v: u32, n: usize| if n > 1 { format!("{v:02}") } else { v.to_string() };
        let chinese = self.chinese || self.pieces.iter().any(|p| matches!(p, Piece::OwnYear | Piece::Era(_)));
        for p in &self.pieces {
            match p {
                Piece::Text(t) => s.text.push_str(t),
                Piece::Blank(_) => s.text.push(' '),
                Piece::Fill(c) => s.fill = Some((s.text.len(), *c)),
                Piece::Year(n) => s.text.push_str(&if *n > 2 { format!("{y:04}") } else { format!("{:02}", y % 100) }),
                Piece::OwnYear => s.text.push_str(&if self.chinese && y > 1911 { (y - 1911).to_string() } else { y.to_string() }),
                Piece::Era(n) if y > 1911 => s.text.push_str(if *n > 2 { "中華民國" } else { "民國" }),
                Piece::Month(n @ 1..=2) => s.text.push_str(&padded(m, *n)),
                Piece::Month(_) if chinese => s.text.push_str(&format!("{}月", in_chinese(m.into(), false))),
                Piece::Month(5) => s.text.push_str(&MONTHS[m as usize - 1][..1]),
                Piece::Month(n) => s.text.push_str(if *n == 3 { &MONTHS[m as usize - 1][..3] } else { MONTHS[m as usize - 1] }),
                Piece::Day(n @ 1..=2) => s.text.push_str(&padded(d, *n)),
                Piece::Day(n) => {
                    let w = date::weekday(day) as usize;
                    let own = ["日", "一", "二", "三", "四", "五", "六"][w];
                    s.text.push_str(&match (chinese, *n) {
                        (true, 3) => format!("週{own}"),
                        (true, _) => format!("星期{own}"),
                        (false, 3) => DAYS[w][..3].to_owned(),
                        (false, _) => DAYS[w].to_owned(),
                    });
                }
                Piece::Hour(n) => s.text.push_str(&padded(if self.twelve { (h + 11) % 12 + 1 } else { h }, *n)),
                Piece::Minute(n) => s.text.push_str(&padded(min, *n)),
                Piece::Second(n) => s.text.push_str(&padded(sec, *n)),
                Piece::Fraction(n) => s.text.push_str(&format!(".{:03}000", ms)[..n + 1]),
                Piece::All(what, digits) => {
                    let all = match what {
                        'h' => n * 24.,
                        'm' => n * 1440.,
                        _ => n * 86_400.,
                    };
                    s.text.push_str(&format!("{:01$}", (all + 1e-7).floor(), digits));
                }
                Piece::Half { long } => s.text.push_str(match (h < 12, long, chinese) {
                    (true, true, true) => "上午",
                    (false, true, true) => "下午",
                    (true, true, false) => "AM",
                    (false, true, false) => "PM",
                    (true, false, _) => "A",
                    (false, false, _) => "P",
                }),
                _ => {}
            }
        }
        s
    }
}

/// Half is rounded away from zero, as people do: 2.675 is 2.68 although no computer has a 2.675.
pub fn rounded(n: f64, places: usize) -> String {
    if places > 15 || n.abs() >= 1e15 {
        return format!("{n:.places$}");
    }
    let by = 10f64.powi(places as i32);
    let up = (n * by).abs();
    // Fifteen digits are all that a number is good for. Beyond them it is only what is left of reckoning in twos.
    let near: f64 = format!("{up:.14e}").parse().unwrap_or(up);
    let whole = (near + 0.5).floor();
    format!("{:.places$}", whole / by * n.signum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(code: &str, n: f64, text: &str) {
        assert_eq!(Format::read(code).show(&n.into(), 11).text, text, "{code} of {n}");
    }

    #[test]
    fn numbers() {
        is("General", 1234.5, "1234.5");
        is("General", 0.1 + 0.2, "0.3");
        is("General", 1.0 / 3.0, "0.333333333");
        is("General", 123_456_789_012., "1.23457E+11");
        is("0", 2.5, "3");
        is("0.00", 2.675, "2.68");
        is("0.00", 1.005, "1.01");
        is("#,##0", 1_234_567.4, "1,234,567");
        is("#,##0", 0., "0");
        is("#,##0", 999.5, "1,000");
        is("#,###", 0., "");
        is("#,##0.00", -1234.5, "-1,234.50");
        is("#,##0", -0.3, "0");
        is("0000", 42., "0042");
        is("0,000", 42., "0,042");
        is("0.0#", 1.25, "1.25");
        is("0.0#", 1.2, "1.2");
        is("0.##", 3., "3");
        is("0%", 0.256, "26%");
        is("0.0%", 0.256, "25.6%");
        is("0.0,\"K\"", 12_345., "12.3K");
        is("0.00E+00", 12_345., "1.23E+04");
        is("0.00E+00", 0.000_999_9, "1.00E-03");
        is("##0.0E+0", 12_345., "12.3E+3");
        is("\"NT$\"#,##0", 1200., "NT$1,200");
        is("#,##0_);(#,##0)", -1200., "(1,200)");
        is("#,##0_);(#,##0)", 1200., "1,200 ");
        is("0;-0;\"—\"", 0., "—");
        is("[>=1000]\"many\";0", 2000., "many");
        is("[>=1000]\"many\";0", 5., "5");
        is("00-0000", 123_456., "12-3456");
        is("# ?/?", 1.5, "1 1/2");
        is("# ??/??", 0.35, "7/20");
        is("# ?/8", 0.5, "4/8");
        is("[$-404][DBNum1]General", 1205., "一千二百〇五");
        is("[DBNum2]General", 71_456., "柒萬壹仟肆佰伍拾陸");
        assert_eq!(Format::read("[Red]0;[Blue]-0").show(&(-1.).into(), 11).color, Some(Color::Blue));
        assert_eq!(Format::read("$* #,##0").show(&5.0.into(), 11), Shown { color: None, fill: Some((1, ' ')), text: "$5".into() });
    }

    #[test]
    fn moments() {
        let day = date::serial(2026, 1, 5) as f64;
        is("yyyy/m/d", day, "2026/1/5");
        is("yyyy-mm-dd", day, "2026-01-05");
        is("[$-404]e/m/d", day, "115/1/5");
        is("[$-404]ggge\"年\"m\"月\"d\"日\"", day, "中華民國115年1月5日");
        is("[$-404]aaaa", day, "星期一");
        is("ddd, mmm d", day, "Mon, Jan 5");
        is("yyyy/m/d h:mm", day + 0.5625, "2026/1/5 13:30");
        is("h:mm AM/PM", 0.5625, "1:30 PM");
        is("[$-404]AM/PM h:mm", 0.5625, "下午 1:30");
        is("mm:ss", 0.5 / 24., "30:00");
        is("[h]:mm:ss", 1.5, "36:00:00");
        is("h:mm:ss.0", 0.5 + 1.25 / 86_400., "12:00:01.3");
        is("m/d", -1., "########");
    }

    #[test]
    fn words() {
        assert_eq!(Format::read("0.00").show(&"合約".into(), 11).text, "合約");
        assert_eq!(Format::read("0;0;0;\"「\"@\"」\"").show(&"合約".into(), 11).text, "「合約」");
        assert_eq!(in_chinese(10, false), "十");
        assert_eq!(in_chinese(100_010, false), "十萬〇一十");
        assert_eq!(in_chinese(20_000_000_000, true), "貳佰億");
    }
}
