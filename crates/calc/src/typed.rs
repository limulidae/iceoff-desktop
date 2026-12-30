//! What somebody types into a cell, and what they mean by it.

use crate::date;
use crate::value::Value;

/// What was typed, and how it is to be shown if that says something about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    pub value: Value,
    pub format: Option<String>,
}

impl Typed {
    fn plain(value: impl Into<Value>) -> Self {
        Self { format: None, value: value.into() }
    }

    fn as_(value: f64, format: impl Into<String>) -> Self {
        Self { format: Some(format.into()), value: value.into() }
    }
}

/// Letters and digits as wide as Chinese ones are, as narrow ones.
pub fn narrow(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect()
}

/// `today` is the year somebody means who writes only a month and a day.
pub fn read(text: &str, today: i64) -> Typed {
    if let Some(as_it_is) = text.strip_prefix('\'') {
        return Typed::plain(as_it_is);
    }
    let t = narrow(text.trim());
    match () {
        () if t.is_empty() => Typed::plain(Value::Empty),
        () if t.eq_ignore_ascii_case("true") => Typed::plain(true),
        () if t.eq_ignore_ascii_case("false") => Typed::plain(false),
        // A telephone or a card number is not reckoned with, and would lose what makes it one.
        () if t.bytes().all(|b| b.is_ascii_digit()) && (t.len() > 15 || t.len() > 1 && t.starts_with('0')) => Typed::plain(t),
        () => number(&t).or_else(|| moment(&t, today)).unwrap_or_else(|| Typed::plain(text)),
    }
}

/// The number that words are, if they are one.
pub fn number_in(text: &str) -> Option<f64> {
    let t = narrow(text.trim());
    match number(&t).or_else(|| moment(&t, 1900))?.value {
        Value::Number(n) => Some(n),
        _ => None,
    }
}

const COINS: [&str; 9] = ["NT$", "US$", "HK$", "$", "¥", "￥", "€", "£", "₩"];

/// Digits with commas where they belong, and at most one point.
fn digits(t: &str) -> Option<(f64, bool, usize)> {
    let (body, power) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], Some(t[i + 1..].strip_prefix('+').unwrap_or(&t[i + 1..]).parse::<i32>().ok()?)),
        None => (t, None),
    };
    let (whole, part) = body.split_once('.').unwrap_or((body, ""));
    let is_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() && part.is_empty() || !is_digits(part) {
        return None;
    }
    let grouped = whole.contains(',');
    if grouped {
        let mut groups = whole.split(',');
        let first = groups.next().unwrap_or("");
        if first.is_empty() || first.len() > 3 || !is_digits(first) || !groups.all(|g| g.len() == 3 && is_digits(g)) {
            return None;
        }
    } else if !is_digits(whole) {
        return None;
    }
    let n: f64 = format!("0{}.{part}0e{}", whole.replace(',', ""), power.unwrap_or(0)).parse().ok()?;
    (n.is_finite()).then_some((n, grouped, part.len()))
}

fn number(t: &str) -> Option<Typed> {
    // (1,200) is what an accountant writes for less than nothing.
    let (t, mut minus) = match t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => (inner.trim(), true),
        None => (t, false),
    };
    let mut rest = t;
    if let Some(r) = rest.strip_prefix(['-', '\u{2212}']) {
        if minus {
            return None;
        }
        (rest, minus) = (r.trim_start(), true);
    } else if let Some(r) = rest.strip_prefix('+') {
        rest = r.trim_start();
    }
    let coin = COINS.into_iter().find(|c| rest.len() > c.len() && rest.get(..c.len()).is_some_and(|r| r.eq_ignore_ascii_case(c)));
    if let Some(c) = coin {
        rest = rest[c.len()..].trim_start();
    }
    let sign = |n: f64| if minus { -n } else { n };
    let places = |n: usize| if n > 0 { format!(".{}", "0".repeat(n.min(15))) } else { String::new() };
    if let Some(p) = rest.strip_suffix('%') {
        let (n, _, after) = digits(p.trim_end())?;
        return coin.is_none().then(|| Typed::as_(round(sign(n) / 100.), format!("0{}%", places(after))));
    }
    // 3.5萬 is a number for whoever writes it.
    for (unit, by) in [("萬", 1e4), ("万", 1e4), ("億", 1e8), ("亿", 1e8)] {
        if let Some((n, ..)) = rest.strip_suffix(unit).and_then(|r| digits(r.trim_end())) {
            return Some(Typed::as_(round(sign(n) * by), if let Some(c) = coin { format!("{}#,##0", said(c)) } else { "#,##0".into() }));
        }
    }
    let rest = if coin.is_none() { rest.strip_suffix('元').map_or(rest, str::trim_end) } else { rest };
    let (n, grouped, after) = digits(rest)?;
    Some(match coin {
        Some(c) => Typed::as_(sign(n), format!("{}#,##0{}", said(c), places(after))),
        None if grouped => Typed::as_(sign(n), format!("#,##0{}", places(after))),
        None => Typed::plain(sign(n)),
    })
}

fn said(coin: &str) -> String {
    if coin == "$" { "$".into() } else { format!("\"{coin}\"") }
}

/// A result such as 0.07 where dividing gives 0.07000000000000001.
fn round(n: f64) -> f64 {
    format!("{n:.14e}").parse().unwrap_or(n)
}

/// A day, a time, or both.
fn moment(t: &str, today: i64) -> Option<Typed> {
    if let Some(day) = day(t, today) {
        return Some(Typed::as_(day.0 as f64, day.1));
    }
    if let Some((time, how)) = time(t) {
        return Some(Typed::as_(time, how));
    }
    let cut = t.char_indices().filter(|(_, c)| *c == ' ' || *c == 'T').map(|(i, _)| i).find_map(|i| {
        let ((d, how), (at, clock)) = (day(t[..i].trim_end(), today)?, time(t[i + 1..].trim_start())?);
        Some(Typed::as_(d as f64 + at, format!("{how} {clock}")))
    });
    cut.or_else(|| {
        // 2026年1月5日下午3:00, with nothing between.
        let i = t.find('日')? + '日'.len_utf8();
        let ((d, how), (at, clock)) = (day(&t[..i], today)?, time(t[i..].trim_start())?);
        Some(Typed::as_(d as f64 + at, format!("{how} {clock}")))
    })
}

fn day(t: &str, today: i64) -> Option<(i64, String)> {
    let numbers = |parts: Vec<&str>| -> Option<Vec<i64>> {
        parts
            .into_iter()
            .map(|p| p.trim())
            .map(|p| if p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None })
            .collect()
    };
    let is = |y: i64, m: i64, d: i64| date::is_day(y, m as u32, d as u32).then(|| date::serial(y, m, d));
    // Years since 1912, as Taiwan counts them.
    let own = |y: i64| y + 1911;
    if let Some(end) = t.strip_suffix(['日', '號', '号']) {
        let said = end.strip_prefix("民國").or_else(|| end.strip_prefix("民国"));
        let (rest, roc) = (said.unwrap_or(end).trim_start(), said.is_some());
        let (year, rest) = match rest.split_once('年') {
            Some((y, rest)) => (Some(y), rest),
            None => (None, rest),
        };
        let (m, d) = rest.split_once('月')?;
        let n = numbers([year.into_iter().collect(), vec![m, d]].concat())?;
        return match n[..] {
            [y, m, d] if roc || (y > 0 && y < 200) => Some((is(own(y), m, d)?, "[$-404]e\"年\"m\"月\"d\"日\"".into())),
            [y, m, d] => Some((is(y, m, d)?, "yyyy\"年\"m\"月\"d\"日\"".into())),
            [m, d] => Some((is(today, m, d)?, "m\"月\"d\"日\"".into())),
            _ => None,
        };
    }
    let mark = ['/', '-', '.'].into_iter().find(|m| t.contains(*m))?;
    let n = numbers(t.split(mark).collect())?;
    match n[..] {
        [y, m, d] if y >= 1900 => Some((is(y, m, d)?, if mark == '-' { "yyyy-mm-dd".into() } else { "yyyy/m/d".into() })),
        // 115/1/5 is this year in Taiwan, and nothing anywhere else.
        [y, m, d] if (100..200).contains(&y) => Some((is(own(y), m, d)?, format!("[$-404]e{mark}m{mark}d"))),
        // Whoever writes the year last writes it in full.
        [a, b, y] if y >= 1900 && mark != '-' => Some((is(y, a, b)?, "m/d/yyyy".into())),
        [m, d] if mark == '/' => Some((is(today, m, d)?, "m/d".into())),
        _ => None,
    }
}

fn time(t: &str) -> Option<(f64, String)> {
    let small = t.to_ascii_lowercase();
    let halves = [("am", false), ("pm", true), ("上午", false), ("下午", true), ("晚上", true), ("早上", false)];
    let half = halves.into_iter().find_map(|(w, after)| {
        let rest = small.strip_suffix(w).or_else(|| small.strip_prefix(w))?;
        Some((rest.trim().to_owned(), after))
    });
    let (rest, after) = half.map_or((small.as_str().to_owned(), None), |(r, a)| (r, Some(a)));
    let parts: Vec<&str> = rest.split(':').collect();
    let whole = |p: &str| (p.len() <= 4 && !p.is_empty()).then(|| p.parse::<u32>().ok()).flatten();
    let (h, m, s) = match parts[..] {
        [h] if after.is_some() => (whole(h)?, 0, 0.),
        [h, m] => (whole(h)?, whole(m).filter(|m| *m < 60)?, 0.),
        [h, m, s] => (whole(h)?, whole(m).filter(|m| *m < 60)?, s.parse::<f64>().ok().filter(|s| (0. ..60.).contains(s))?),
        _ => return None,
    };
    let h = match after {
        Some(_) if h > 12 || h == 0 => return None,
        Some(true) if h < 12 => h + 12,
        Some(false) if h == 12 => 0,
        _ => h,
    };
    let how = match (after, parts.len(), h >= 24) {
        (None, _, true) => "[h]:mm:ss",
        (None, 3, _) => "h:mm:ss",
        (None, ..) => "h:mm",
        (Some(_), 3, _) => "h:mm:ss AM/PM",
        (Some(_), ..) => "h:mm AM/PM",
    };
    Some(((f64::from(h) * 3600. + f64::from(m) * 60. + s) / 86_400., how.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(text: &str, value: f64, format: Option<&str>) {
        assert_eq!(read(text, 2026), Typed { format: format.map(str::to_owned), value: value.into() }, "{text}");
    }

    #[test]
    fn numbers_are_known_however_they_are_written() {
        is("42", 42., None);
        is(" -3.50 ", -3.5, None);
        is("1,234.5", 1234.5, Some("#,##0.0"));
        is("(1,200)", -1200., Some("#,##0"));
        is("NT$1,200", 1200., Some("\"NT$\"#,##0"));
        is("-$3.20", -3.2, Some("$#,##0.00"));
        is("7%", 0.07, Some("0%"));
        is("12.5%", 0.125, Some("0.0%"));
        is("１２３", 123., None);
        is("3.5萬", 35_000., Some("#,##0"));
        is("1200元", 1200., None);
        is("1e3", 1000., None);
    }

    #[test]
    fn days_are_known_too() {
        let d = |y, m, d| date::serial(y, m, d) as f64;
        is("2026/1/5", d(2026, 1, 5), Some("yyyy/m/d"));
        is("2026-01-05", d(2026, 1, 5), Some("yyyy-mm-dd"));
        is("1/5", d(2026, 1, 5), Some("m/d"));
        is("115/1/5", d(2026, 1, 5), Some("[$-404]e/m/d"));
        is("民國115年1月5日", d(2026, 1, 5), Some("[$-404]e\"年\"m\"月\"d\"日\""));
        is("2026年1月5日", d(2026, 1, 5), Some("yyyy\"年\"m\"月\"d\"日\""));
        is("13:30", 0.5625, Some("h:mm"));
        is("下午1:30", 0.5625, Some("h:mm AM/PM"));
        is("2026/1/5 13:30", d(2026, 1, 5) + 0.5625, Some("yyyy/m/d h:mm"));
    }

    #[test]
    fn the_rest_is_words() {
        for t in ["1,23", "2026/2/30", "02-1234-5678", "0912-345-678", "1.2.3", "合約", "12a", "-", "A1", "3/45", "$", "1-2", "25:70", "INF", "nan"]
        {
            assert_eq!(read(t, 2026).value, Value::from(t), "{t}");
        }
        assert_eq!(read("0912345678", 2026).value, Value::from("0912345678"));
        assert_eq!(read("4311952200001234", 2026).value, Value::from("4311952200001234"));
        assert_eq!(number_in("007"), Some(7.));
        assert_eq!(read("'007", 2026).value, Value::from("007"));
        assert_eq!(read("", 2026).value, Value::Empty);
    }
}
