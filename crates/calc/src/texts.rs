//! Functions that work with words. Letters are counted as people count them.

use std::sync::Arc;

use crate::format::{Format, in_chinese, rounded};
use crate::formula::Expr;
use crate::reckon::{Fun, Got, Reckon};
use crate::stats::find_like;
use crate::value::{Fault, Grid, Value};

const MANY: usize = 255;

fn letters(t: &str) -> Vec<char> {
    t.chars().collect()
}

fn cut(all: &[char], from: usize, n: usize) -> String {
    all.iter().skip(from).take(n).collect()
}

fn count(v: Option<&Value>, or: f64) -> Result<usize, Fault> {
    let n = v.filter(|v| !v.is_empty()).map_or(Ok(or), Value::number)?;
    if n < 0. { Err(Fault::Value) } else { Ok(n.trunc().min(1e6) as usize) }
}

/// What has two bytes in Chinese files counts as two.
fn bytes(t: &str) -> usize {
    t.chars().map(|c| if (c as u32) < 0x100 || ('\u{ff61}'..='\u{ff9f}').contains(&c) { 1 } else { 2 }).sum()
}

fn join(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let mut all = String::new();
    r.values(g, |v, _| {
        all.push_str(&v.text()?);
        Ok(())
    })?;
    if all.chars().count() > 32_767 { Err(Fault::Calc) } else { Ok(all.into()) }
}

fn textjoin(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let marks: Vec<Arc<str>> = r.grid_of(&g[0])?.values.iter().map(Value::text).collect::<Result<_, _>>()?;
    let skip = r.truth(&g[1])?;
    let mut parts: Vec<Arc<str>> = vec![];
    for e in &g[2..] {
        let got = r.got(e);
        for v in &r.grid(&got)?.values {
            let t = v.text()?;
            if !(skip && t.is_empty()) {
                parts.push(t);
            }
        }
    }
    let mut all = String::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            all.push_str(&marks[(i - 1) % marks.len()]);
        }
        all.push_str(p);
    }
    Ok(all.into())
}

fn find(v: &[Value], like: bool) -> Result<f64, Fault> {
    let (what, text) = (v[0].text()?, v[1].text()?);
    let from = count(v.get(2), 1.)?.checked_sub(1).ok_or(Fault::Value)?;
    if like {
        return find_like(&what, &text, from).map(|i| i as f64 + 1.).ok_or(Fault::Value);
    }
    let (what, text) = (letters(&what), letters(&text));
    (from..=text.len().saturating_sub(what.len())).find(|i| text[*i..].starts_with(&what)).map(|i| i as f64 + 1.).ok_or(Fault::Value)
}

fn substitute(v: &[Value]) -> Result<String, Fault> {
    let (text, old, new) = (v[0].text()?, v[1].text()?, v[2].text()?);
    if old.is_empty() {
        return Ok(text.to_string());
    }
    match v.get(3).filter(|v| !v.is_empty()) {
        None => Ok(text.replace(&*old, &new)),
        Some(which) => {
            let which = which.number()?.trunc();
            if which < 1. {
                return Err(Fault::Value);
            }
            let at = text.match_indices(&*old).nth(which as usize - 1).map(|m| m.0);
            Ok(at.map_or(text.to_string(), |i| format!("{}{new}{}", &text[..i], &text[i + old.len()..])))
        }
    }
}

/// The first letter of each word large, the others small.
fn proper(t: &str) -> String {
    let mut inside = false;
    t.chars()
        .flat_map(|c| {
            let made: Vec<char> = if inside { c.to_lowercase().collect() } else { c.to_uppercase().collect() };
            inside = c.is_alphabetic();
            made
        })
        .collect()
}

/// Shows a value as a pattern says, as TEXT does.
fn text(v: &[Value]) -> Result<String, Fault> {
    if let Value::Fault(f) = &v[0] {
        return Err(*f);
    }
    let value = match &v[0] {
        Value::Empty => 0f64.into(),
        // Words that are a number are shown as one.
        Value::Text(t) => crate::typed::number_in(t).map_or_else(|| v[0].clone(), Into::into),
        v => v.clone(),
    };
    let pattern = v[1].text()?;
    Ok(if pattern.is_empty() { String::new() } else { Format::read(&pattern).show(&value, 11).text })
}

fn fixed(v: &[Value], before: &str) -> Result<String, Fault> {
    let n = v[0].number()?;
    let places = v.get(1).filter(|v| !v.is_empty()).map_or(Ok(2.), Value::number)?.trunc();
    let plain = v.get(2).map_or(Ok(false), Value::truth)?;
    let n = if places < 0. { crate::math::to_places(n, places, f64::round)? } else { n };
    let text = rounded(n.abs(), places.max(0.) as usize);
    let (whole, part) = text.split_once('.').map_or((&*text, None), |(w, p)| (w, Some(p)));
    let whole = if plain { whole.to_owned() } else { grouped(whole) };
    let made = format!("{before}{whole}{}", part.map(|p| format!(".{p}")).unwrap_or_default());
    let is_zero = made.chars().all(|c| !matches!(c, '1'..='9'));
    Ok(if n < 0. && !is_zero { format!("-{made}") } else { made })
}

fn grouped(whole: &str) -> String {
    let n = whole.len();
    whole.chars().enumerate().flat_map(|(i, c)| [(i > 0 && (n - i) % 3 == 0).then_some(','), Some(c)]).flatten().collect()
}

/// Where a text is cut by any of the marks: before the first, after the second and so on, from the end if less than none.
fn beside(r: &mut Reckon, g: &[Expr], after: bool) -> Result<Got, Fault> {
    let marks: Vec<Arc<str>> = r.grid_of(&g[1])?.values.iter().map(Value::text).collect::<Result<_, _>>()?;
    let which = r.number_or(g, 2, 1.)?.trunc();
    let (caseless, to_end) = (r.number_or(g, 3, 0.)? != 0., r.number_or(g, 4, 0.)? != 0.);
    let missing = match g.get(5) {
        None | Some(Expr::Nothing) => Value::Fault(Fault::Na),
        Some(e) => r.value(e),
    };
    if which == 0. {
        return Err(Fault::Value);
    }
    r.lift(&g[..1], |v| {
        let t = match v[0].text() {
            Ok(t) => t,
            Err(f) => return f.into(),
        };
        let look = |t: &str| if caseless { t.to_lowercase() } else { t.to_owned() };
        let low = look(&t);
        let mut found: Vec<(usize, usize)> = marks
            .iter()
            .filter(|m| !m.is_empty())
            .flat_map(|m| low.match_indices(&look(m)).map(|(i, m)| (i, i + m.len())).collect::<Vec<_>>())
            .collect();
        found.sort_unstable();
        if to_end {
            if which > 0. { found.push((t.len(), t.len())) } else { found.insert(0, (0, 0)) }
        }
        let at = if which > 0. { found.get(which as usize - 1) } else { found.len().checked_sub(-which as usize).and_then(|i| found.get(i)) };
        match at {
            Some((a, b)) => t.get(if after { *b..t.len() } else { 0..*a }).map_or(Fault::Value.into(), Into::into),
            None => missing.clone(),
        }
    })
}

fn split_by(text: &str, marks: &[Arc<str>], skip: bool) -> Vec<String> {
    let (mut all, mut last, mut i) = (vec![], 0, 0);
    while i < text.len() {
        match marks.iter().filter(|m| !m.is_empty() && text[i..].starts_with(&***m)).map(|m| m.len()).max() {
            Some(n) => {
                all.push(text[last..i].to_owned());
                i += n;
                last = i;
            }
            None => i += text[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    all.push(text[last..].to_owned());
    if skip {
        all.retain(|p| !p.is_empty());
    }
    all
}

fn textsplit(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let text = r.text(&g[0])?;
    let mut marks = |i: usize| -> Result<Vec<Arc<str>>, Fault> {
        match g.get(i) {
            None | Some(Expr::Nothing) => Ok(vec![]),
            Some(e) => r.grid_of(e)?.values.iter().map(Value::text).collect(),
        }
    };
    let (across, down) = (marks(1)?, marks(2)?);
    let skip = r.truth_or(g, 3, false)?;
    let pad = if g.len() > 5 { r.value(&g[5]) } else { Fault::Na.into() };
    let mut rows: Vec<Vec<Value>> =
        split_by(&text, &down, skip).iter().map(|l| split_by(l, &across, skip).into_iter().map(Into::into).collect()).collect();
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    rows.iter_mut().for_each(|r| r.resize(wide, pad.clone()));
    r.lifted = true;
    Ok(Grid::from_rows(rows).into())
}

fn numbervalue(v: &[Value]) -> Result<f64, Fault> {
    let first = |i: usize, or: char| v.get(i).filter(|v| !v.is_empty()).map_or(Ok(or), |v| Ok(v.text()?.chars().next().unwrap_or(or)));
    let (point, group) = (first(1, '.')?, first(2, ',')?);
    let t: String = v[0].text()?.chars().filter(|c| !c.is_whitespace() && *c != group).map(|c| if c == point { '.' } else { c }).collect();
    let percents = t.chars().rev().take_while(|c| *c == '%').count();
    let n = &t[..t.len() - percents];
    if n.is_empty() { Ok(0.) } else { n.parse::<f64>().map(|n| n / 100f64.powi(percents as i32)).map_err(|_| Fault::Value) }
}

macro_rules! of_text {
    ($does:expr) => {
        |r, g| {
            let does: fn(&str) -> String = $does;
            r.lift(g, |v| v[0].text().map(|t| does(&t)).into())
        }
    };
}

const CODE: Fun = |r, g| r.lift(g, |v| v[0].text().and_then(|t| t.chars().next().map(|c| f64::from(c as u32)).ok_or(Fault::Value)).into());

const CHAR: Fun =
    |r, g| r.lift(g, |v| v[0].number().and_then(|n| char::from_u32(n as u32).filter(|_| n >= 1.).map(|c| c.to_string()).ok_or(Fault::Value)).into());

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    ("ASC", 1, 1, of_text!(crate::typed::narrow)),
    ("CHAR", 1, 1, CHAR),
    ("CLEAN", 1, 1, of_text!(|t| t.chars().filter(|c| *c as u32 >= 32).collect())),
    ("CODE", 1, 1, CODE),
    ("CONCAT", 1, MANY, join),
    ("CONCATENATE", 1, MANY, |r, g| {
        r.lift(g, |v| {
            let all: Result<String, Fault> = v.iter().map(|v| Ok(v.text()?.to_string())).collect();
            all.into()
        })
    }),
    ("DOLLAR", 1, 2, |r, g| r.lift(g, |v| fixed(v, "$").into())),
    ("EXACT", 2, 2, |r, g| r.lift(g, |v| v[0].text().and_then(|a| Ok(a == v[1].text()?)).into())),
    ("FIND", 2, 3, |r, g| r.lift(g, |v| find(v, false).into())),
    ("FIXED", 1, 3, |r, g| r.lift(g, |v| fixed(v, "").into())),
    ("LEFT", 1, 2, |r, g| r.lift(g, |v| v[0].text().and_then(|t| Ok(cut(&letters(&t), 0, count(v.get(1), 1.)?))).into())),
    ("LEN", 1, 1, |r, g| r.lift(g, |v| v[0].text().map(|t| t.chars().count() as f64).into())),
    ("LENB", 1, 1, |r, g| r.lift(g, |v| v[0].text().map(|t| bytes(&t) as f64).into())),
    ("LOWER", 1, 1, of_text!(|t| t.to_lowercase())),
    ("MID", 3, 3, |r, g| {
        r.lift(g, |v| {
            v[0].text().and_then(|t| Ok(cut(&letters(&t), count(v.get(1), 1.)?.checked_sub(1).ok_or(Fault::Value)?, count(v.get(2), 0.)?))).into()
        })
    }),
    ("N", 1, 1, |r, g| {
        r.lift(g, |v| match &v[0] {
            Value::Number(_) | Value::Fault(_) => v[0].clone(),
            Value::Bool(b) => f64::from(u8::from(*b)).into(),
            _ => 0f64.into(),
        })
    }),
    ("NUMBERSTRING", 2, 2, |r, g| {
        r.lift(g, |v| {
            let made = v[0].number().and_then(|n| Ok((n, v[1].number()?))).and_then(|(n, how)| match how as i32 {
                _ if !(0. ..1e16).contains(&n) => Err(Fault::Num),
                1 => Ok(in_chinese(n as u64, false)),
                2 => Ok(in_chinese(n as u64, true)),
                _ => Err(Fault::Num),
            });
            made.into()
        })
    }),
    ("NUMBERVALUE", 1, 3, |r, g| r.lift(g, |v| numbervalue(v).into())),
    ("PROPER", 1, 1, of_text!(proper)),
    ("REPLACE", 4, 4, |r, g| {
        r.lift(g, |v| {
            let made = v[0].text().and_then(|t| {
                let (t, from, n) = (letters(&t), count(v.get(1), 1.)?.checked_sub(1).ok_or(Fault::Value)?, count(v.get(2), 0.)?);
                Ok(format!("{}{}{}", cut(&t, 0, from), v[3].text()?, cut(&t, from + n, usize::MAX)))
            });
            made.into()
        })
    }),
    ("REPT", 2, 2, |r, g| {
        r.lift(g, |v| {
            v[0].text()
                .and_then(|t| Ok((count(v.get(1), 0.)?, t)))
                .and_then(|(n, t)| if n * t.len() > 100_000 { Err(Fault::Value) } else { Ok(t.repeat(n)) })
                .into()
        })
    }),
    ("RIGHT", 1, 2, |r, g| {
        r.lift(g, |v| {
            v[0].text()
                .and_then(|t| {
                    let t = letters(&t);
                    Ok(cut(&t, t.len().saturating_sub(count(v.get(1), 1.)?), usize::MAX))
                })
                .into()
        })
    }),
    ("SEARCH", 2, 3, |r, g| r.lift(g, |v| find(v, true).into())),
    ("SUBSTITUTE", 3, 4, |r, g| r.lift(g, |v| substitute(v).into())),
    ("T", 1, 1, |r, g| {
        r.lift(g, |v| match &v[0] {
            Value::Text(_) | Value::Fault(_) => v[0].clone(),
            _ => "".into(),
        })
    }),
    ("TEXT", 2, 2, |r, g| r.lift(g, |v| text(v).into())),
    ("TEXTAFTER", 2, 6, |r, g| beside(r, g, true)),
    ("TEXTBEFORE", 2, 6, |r, g| beside(r, g, false)),
    ("TEXTJOIN", 3, MANY, textjoin),
    ("TEXTSPLIT", 2, 6, textsplit),
    ("TRIM", 1, 1, of_text!(|t| t.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))),
    ("UNICHAR", 1, 1, CHAR),
    ("UNICODE", 1, 1, CODE),
    ("UPPER", 1, 1, of_text!(|t| t.to_uppercase())),
    ("VALUE", 1, 1, |r, g| {
        r.lift(g, |v| match &v[0] {
            Value::Bool(_) => Fault::Value.into(),
            v => v.number().into(),
        })
    }),
];
