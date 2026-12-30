//! Functions that count and compare many numbers.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::book::Book;
use crate::formula::Expr;
use crate::math::Sum;
use crate::place::{Area, At};
use crate::reckon::{Fun, Got, Reckon};
use crate::value::{Fault, Grid, Value, caseless};

const MANY: usize = 255;

/// What COUNTIF and its like look for: `">=100"`, `"合約*"` or a value.
#[derive(Clone, Debug)]
pub struct Like {
    how: Ordering3,
    value: Value,
    pattern: Option<Vec<Sign>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ordering3 {
    Is,
    IsNot,
    Less,
    More,
    AtMost,
    AtLeast,
}

#[derive(Clone, Debug, PartialEq)]
enum Sign {
    Any,
    Some,
    Is(char),
}

/// `*` for any words, `?` for one letter, `~` before either for itself. Nothing if there is none of them.
fn pattern(text: &str) -> Option<Vec<Sign>> {
    if !text.contains(['*', '?', '~']) {
        return None;
    }
    let mut all = vec![];
    let mut letters = text.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = letters.next() {
        all.push(match c {
            '*' => Sign::Any,
            '?' => Sign::Some,
            '~' if letters.peek().is_some_and(|c| matches!(c, '*' | '?' | '~')) => Sign::Is(letters.next().unwrap_or('~')),
            c => Sign::Is(c),
        });
    }
    Some(all)
}

fn fits(pattern: &[Sign], text: &str) -> bool {
    let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let (mut p, mut t, mut star) = (0, 0, None);
    while t < text.len() {
        match pattern.get(p) {
            Some(Sign::Any) => {
                star = Some((p, t));
                p += 1;
            }
            Some(Sign::Some) => (p, t) = (p + 1, t + 1),
            Some(Sign::Is(c)) if *c == text[t] => (p, t) = (p + 1, t + 1),
            _ => match star {
                Some((at, from)) => {
                    star = Some((at, from + 1));
                    (p, t) = (at + 1, from + 1);
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|s| *s == Sign::Any)
}

/// Where in a text a pattern begins, in letters.
pub fn find_like(what: &str, text: &str, from: usize) -> Option<usize> {
    let pattern = pattern(what).unwrap_or_else(|| what.chars().flat_map(char::to_lowercase).map(Sign::Is).collect());
    let pattern = [pattern, vec![Sign::Any]].concat();
    let letters: Vec<char> = text.chars().collect();
    (from..=letters.len()).find(|i| fits(&pattern, &letters[*i..].iter().collect::<String>()))
}

impl Like {
    pub fn of(v: &Value) -> Self {
        let Value::Text(t) = v else { return Self { how: Ordering3::Is, pattern: None, value: v.clone() } };
        let signs = [
            ("<>", Ordering3::IsNot),
            ("<=", Ordering3::AtMost),
            (">=", Ordering3::AtLeast),
            ("<", Ordering3::Less),
            (">", Ordering3::More),
            ("=", Ordering3::Is),
        ];
        let (how, rest) = signs.into_iter().find_map(|(s, h)| Some((h, t.strip_prefix(s)?))).unwrap_or((Ordering3::Is, t));
        let value = match () {
            () if rest.is_empty() => Value::Empty,
            () if rest.eq_ignore_ascii_case("true") => true.into(),
            () if rest.eq_ignore_ascii_case("false") => false.into(),
            () => crate::typed::number_in(rest).map_or_else(|| Fault::at(rest).map_or_else(|| rest.into(), Into::into), Into::into),
        };
        let pattern = if matches!(value, Value::Text(_)) && matches!(how, Ordering3::Is | Ordering3::IsNot) { pattern(rest) } else { None };
        Self { how, pattern, value }
    }

    pub fn has(&self, v: &Value) -> bool {
        let same = || match (&self.value, v) {
            (Value::Empty, Value::Empty) => true,
            (Value::Empty, Value::Text(t)) => t.is_empty(),
            (Value::Number(a), Value::Number(b)) => a == b,
            // A number that is written as words is still found by it.
            (Value::Number(a), Value::Text(t)) => crate::typed::number_in(t) == Some(*a),
            (Value::Text(_), Value::Text(t)) if self.pattern.is_some() => self.pattern.as_ref().is_some_and(|p| fits(p, t)),
            (Value::Text(a), Value::Text(b)) => caseless(a, b).is_eq(),
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Fault(a), Value::Fault(b)) => a == b,
            _ => false,
        };
        let alike = matches!((&self.value, v), (Value::Number(_), Value::Number(_)) | (Value::Text(_), Value::Text(_)));
        let order = || v.order(&self.value);
        match self.how {
            Ordering3::Is => same(),
            Ordering3::IsNot => !same(),
            Ordering3::Less => alike && order() == Ordering::Less,
            Ordering3::More => alike && order() == Ordering::Greater,
            Ordering3::AtMost => alike && order() != Ordering::Greater,
            Ordering3::AtLeast => alike && order() != Ordering::Less,
        }
    }

    /// Whether empty cells are among what is looked for.
    fn wants_empty(&self) -> bool {
        self.has(&Value::Empty)
    }
}

/// Where to look, and for what: all of it has to fit at once.
pub struct Sought {
    all: Vec<(u32, Area, Like)>,
}

impl Sought {
    /// Works something out of what fits. Where something is looked for that is many, as in `=SUMIF(A1:A9, A1:A9, B1:B9)`, it is worked out for
    /// each of them.
    pub fn told(r: &mut Reckon, g: &[Expr], does: impl Fn(&Book, &Self) -> Result<f64, Fault>) -> Result<Got, Fault> {
        if g.len() % 2 != 0 {
            return Err(Fault::Value);
        }
        let mut places: Vec<(u32, Area)> = vec![];
        let mut looked = vec![];
        for two in g.chunks(2) {
            let (sheet, area) = place_of(r, &two[0])?;
            if places.first().is_some_and(|(_, a)| (a.rows(), a.columns()) != (area.rows(), area.columns())) {
                return Err(Fault::Value);
            }
            places.push((sheet, area));
            looked.push(r.got(&two[1]));
        }
        let book = r.book;
        // The same is often looked for again and again.
        let mut known: HashMap<String, Value> = HashMap::new();
        Ok(r.each(&looked, |v| {
            known
                .entry(format!("{v:?}"))
                .or_insert_with(|| {
                    let sought = Self { all: places.iter().zip(v).map(|((s, a), v)| (*s, *a, Like::of(v))).collect() };
                    does(book, &sought).into()
                })
                .clone()
        }))
    }

    /// Hears how far down and to the right each cell is that fits.
    pub fn each(&self, book: &Book, mut hear: impl FnMut(u32, u32)) {
        let (sheet, area, like) = &self.all[0];
        let others =
            |row: u32, column: u32| self.all[1..].iter().all(|(s, a, l)| l.has(book.see((*s, At::new(a.from.row + row, a.from.column + column)))));
        if !like.wants_empty() {
            book.each_in(*sheet, *area, |at, v| {
                let (row, column) = (at.row - area.from.row, at.column - area.from.column);
                if like.has(v) && others(row, column) {
                    hear(row, column);
                }
            });
            return;
        }
        // Empty cells count as well, as far down as any of the sheets goes.
        let most = self.all.iter().map(|(s, a, _)| (book.last_row(*s) + 1).saturating_sub(a.from.row)).max().unwrap_or(0);
        for row in 0..area.rows().min(most) {
            for column in 0..area.columns() {
                if like.has(book.see((*sheet, At::new(area.from.row + row, area.from.column + column)))) && others(row, column) {
                    hear(row, column);
                }
            }
        }
    }

    /// How many cells fit, those further down than anything else included.
    fn count(&self, book: &Book) -> f64 {
        let mut n = 0.;
        self.each(book, |_, _| n += 1.);
        if self.all.iter().all(|(_, _, l)| l.wants_empty()) {
            let area = &self.all[0].1;
            let most = self.all.iter().map(|(s, a, _)| (book.last_row(*s) + 1).saturating_sub(a.from.row)).max().unwrap_or(0);
            n += f64::from(area.rows().saturating_sub(most)) * f64::from(area.columns());
        }
        n
    }
}

/// The sum of what is beside what fits, and how many numbers that were.
pub fn summed(book: &Book, of: (u32, Area), sought: &Sought) -> Result<(f64, f64), Fault> {
    let (mut sum, mut n) = (Sum::default(), 0.);
    beside(book, of, sought, |x| {
        sum.add(x);
        n += 1.;
    })?;
    Ok((sum.all(), n))
}

/// The place a formula names, where nothing else will do.
pub fn place_of(r: &mut Reckon, e: &Expr) -> Result<(u32, Area), Fault> {
    match r.got(e) {
        Got::Place(sheet, area) => Ok((sheet, area)),
        Got::One(Value::Fault(f)) => Err(f),
        _ => Err(Fault::Value),
    }
}

fn beside(book: &Book, (sheet, area): (u32, Area), sought: &Sought, mut hear: impl FnMut(f64)) -> Result<(), Fault> {
    let mut wrong = None;
    sought.each(book, |row, column| match book.see((sheet, At::new(area.from.row + row, area.from.column + column))) {
        Value::Number(n) => hear(*n),
        Value::Fault(f) => wrong = Some(*f),
        _ => {}
    });
    wrong.map_or(Ok(()), Err)
}

fn best_ifs(r: &mut Reckon, g: &[Expr], better: fn(f64, f64) -> f64) -> Result<Got, Fault> {
    let of = place_of(r, &g[0])?;
    Sought::told(r, &g[1..], |book, sought| {
        let mut best: Option<f64> = None;
        beside(book, of, sought, |n| best = Some(best.map_or(n, |b| better(b, n))))?;
        Ok(best.unwrap_or(0.))
    })
}

fn sorted(mut all: Vec<f64>) -> Vec<f64> {
    all.sort_by(f64::total_cmp);
    all
}

fn mean(all: &[f64]) -> Result<f64, Fault> {
    if all.is_empty() {
        return Err(Fault::Div0);
    }
    let mut s = Sum::default();
    all.iter().for_each(|n| s.add(*n));
    Ok(s.all() / all.len() as f64)
}

/// The sum of how far each is from the middle, squared, over one less than there are if they are a sample.
fn spread(all: &[f64], sample: bool) -> Result<f64, Fault> {
    let n = all.len() as f64 - f64::from(u8::from(sample));
    if n <= 0. {
        return Err(Fault::Div0);
    }
    let m = mean(all)?;
    Ok(all.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / n)
}

/// As far through the sorted numbers as `k` says, between two of them if need be.
fn part_way(all: &[f64], k: f64) -> Result<f64, Fault> {
    if all.is_empty() || !(0. ..=1.).contains(&k) {
        return Err(Fault::Num);
    }
    let at = k * (all.len() - 1) as f64;
    let i = at.floor() as usize;
    Ok(all[i] + (all.get(i + 1).unwrap_or(&all[i]) - all[i]) * (at - at.floor()))
}

fn part_way_exc(all: &[f64], k: f64) -> Result<f64, Fault> {
    let n = all.len() as f64;
    let at = k * (n + 1.);
    if all.is_empty() || at < 1. || at > n {
        return Err(Fault::Num);
    }
    let i = at.floor() as usize;
    Ok(all[i - 1] + (all.get(i).unwrap_or(&all[i - 1]) - all[i - 1]) * (at - at.floor()))
}

/// The k-th of the sorted numbers, or several of them.
fn kth(r: &mut Reckon, g: &[Expr], pick: fn(&[f64], f64) -> Result<f64, Fault>) -> Result<Got, Fault> {
    let all = sorted(r.numbers(&g[..1])?);
    r.lift(&g[1..2], |v| v[0].number().and_then(|k| pick(&all, k)).into())
}

fn rank(r: &mut Reckon, g: &[Expr], middle: bool) -> Result<Got, Fault> {
    let all = r.numbers(&g[1..2])?;
    let up = r.number_or(g, 2, 0.)? != 0.;
    r.lift(&g[..1], |v| {
        let made = v[0].number().and_then(|n| {
            let same = all.iter().filter(|x| **x == n).count();
            if same == 0 {
                return Err(Fault::Na);
            }
            let before = all.iter().filter(|x| if up { **x < n } else { **x > n }).count() as f64;
            Ok(before + 1. + if middle { (same - 1) as f64 / 2. } else { 0. })
        });
        made.into()
    })
}

fn mode(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let all = r.numbers(g)?;
    let mut best = (1, Err(Fault::Na));
    for n in &all {
        let count = all.iter().filter(|x| *x == n).count();
        if count > best.0 {
            best = (count, Ok(*n));
        }
    }
    best.1.map(Into::into)
}

/// Two rows of numbers of which only those count that have a partner.
fn pairs(r: &mut Reckon, a: &Expr, b: &Expr) -> Result<Vec<(f64, f64)>, Fault> {
    let (a, b) = (r.grid_of(a)?, r.grid_of(b)?);
    if a.values.len() != b.values.len() {
        return Err(Fault::Na);
    }
    let mut all = vec![];
    for (x, y) in a.values.iter().zip(&b.values) {
        match (x, y) {
            (Value::Number(x), Value::Number(y)) => all.push((*x, *y)),
            (Value::Fault(f), _) | (_, Value::Fault(f)) => return Err(*f),
            _ => {}
        }
    }
    Ok(all)
}

struct Line {
    slope: f64,
    start: f64,
    likeness: f64,
}

/// The straight line through points that are given as y and x.
fn line(all: &[(f64, f64)]) -> Result<Line, Fault> {
    let n = all.len() as f64;
    let (my, mx) = (all.iter().map(|p| p.0).sum::<f64>() / n, all.iter().map(|p| p.1).sum::<f64>() / n);
    let (mut xx, mut yy, mut xy) = (0., 0., 0.);
    for (y, x) in all {
        xx += (x - mx) * (x - mx);
        yy += (y - my) * (y - my);
        xy += (x - mx) * (y - my);
    }
    if xx == 0. || all.len() < 2 {
        return Err(Fault::Div0);
    }
    let slope = xy / xx;
    Ok(Line { likeness: if yy == 0. { f64::NAN } else { xy / (xx * yy).sqrt() }, slope, start: my - slope * mx })
}

fn count(r: &mut Reckon, g: &[Expr], what: fn(&Value, bool) -> bool) -> Result<Got, Fault> {
    let mut n = 0.;
    r.values(g, |v, in_cell| {
        n += f64::from(u8::from(what(v, in_cell)));
        Ok(())
    })?;
    Ok(n.into())
}

fn frequency(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (all, steps) = (r.numbers(&g[..1])?, sorted(r.numbers(&g[1..2])?));
    let mut counts = vec![0.; steps.len() + 1];
    for n in all {
        counts[steps.iter().position(|s| n <= *s).unwrap_or(steps.len())] += 1.;
    }
    Ok(Grid::from_rows(counts.into_iter().map(|c| vec![c.into()]).collect()).into())
}

/// As the A functions do: true is 1, words are 0.
fn with_words(r: &mut Reckon, g: &[Expr]) -> Result<Vec<f64>, Fault> {
    let mut all = vec![];
    r.values(g, |v, in_cell| {
        match v {
            Value::Empty => {}
            Value::Text(_) if in_cell => all.push(0.),
            v => all.push(v.number()?),
        }
        Ok(())
    })?;
    Ok(all)
}

fn averageif(r: &mut Reckon, of: &Expr, looks: &[Expr]) -> Result<Got, Fault> {
    let of = place_of(r, of)?;
    Sought::told(r, looks, |book, sought| {
        let (sum, n) = summed(book, of, sought)?;
        if n == 0. { Err(Fault::Div0) } else { Ok(sum / n) }
    })
}

/// The normal distribution up to `z`.
fn normal(z: f64) -> f64 {
    // Abramowitz and Stegun by way of the complementary error function, good to about 1e-7; then once around for the rest.
    let x = z.abs() / std::f64::consts::SQRT_2;
    let mut sum = 0.;
    let mut term = x;
    if x < 3.5 {
        let mut n = 0.;
        while term.abs() > 1e-17 && n < 200. {
            sum += term / (2. * n + 1.);
            n += 1.;
            term *= -x * x / n;
        }
        let erf = 2. / std::f64::consts::PI.sqrt() * sum;
        return if z >= 0. { 0.5 + erf / 2. } else { 0.5 - erf / 2. };
    }
    // Far out, a fraction within fractions.
    let mut f = 0.;
    for k in (1..=60).rev() {
        f = f64::from(k) / 2. / (x + f);
    }
    let erfc = (-x * x).exp() / (std::f64::consts::PI.sqrt() * (x + f));
    if z >= 0. { 1. - erfc / 2. } else { erfc / 2. }
}

/// Where `normal` is `p`.
fn normal_back(p: f64) -> Result<f64, Fault> {
    if p <= 0. || p >= 1. {
        return Err(Fault::Num);
    }
    let (mut low, mut high) = (-40f64, 40f64);
    for _ in 0..200 {
        let mid = (low + high) / 2.;
        if normal(mid) < p { low = mid } else { high = mid }
    }
    Ok((low + high) / 2.)
}

fn norm_dist(v: &[Value]) -> Result<f64, Fault> {
    let (x, m, s) = (v[0].number()?, v[1].number()?, v[2].number()?);
    if s <= 0. {
        return Err(Fault::Num);
    }
    let z = (x - m) / s;
    Ok(if v[3].truth()? { normal(z) } else { (-z * z / 2.).exp() / (s * (2. * std::f64::consts::PI).sqrt()) })
}

macro_rules! of_numbers {
    ($does:expr) => {
        |r, g| {
            let does: fn(&[f64]) -> Result<f64, Fault> = $does;
            does(&r.numbers(g)?).map(Into::into)
        }
    };
}

macro_rules! of_line {
    ($does:expr) => {
        |r, g| {
            let does: fn(Line) -> f64 = $does;
            Ok(does(line(&pairs(r, &g[0], &g[1])?)?).into())
        }
    };
}

const STDEV: Fun = of_numbers!(|n| Ok(spread(n, true)?.sqrt()));
const STDEVP: Fun = of_numbers!(|n| Ok(spread(n, false)?.sqrt()));
const VAR: Fun = of_numbers!(|n| spread(n, true));
const VARP: Fun = of_numbers!(|n| spread(n, false));
const PERCENTILE: Fun = |r, g| kth(r, g, part_way);
const PERCENTILE_EXC: Fun = |r, g| kth(r, g, part_way_exc);
const QUARTILE: Fun = |r, g| kth(r, g, |n, q| part_way(n, q.trunc() / 4.));
const QUARTILE_EXC: Fun = |r, g| kth(r, g, |n, q| part_way_exc(n, q.trunc() / 4.));
const RANK: Fun = |r, g| rank(r, g, false);
const FORECAST: Fun = |r, g| {
    let l = line(&pairs(r, &g[1], &g[2])?)?;
    r.lift(&g[..1], |v| v[0].number().map(|x| l.start + l.slope * x).into())
};
const NORM_DIST: Fun = |r, g| r.lift(g, |v| norm_dist(v).into());
const NORM_INV: Fun = |r, g| r.lift(g, |v| v[0].number().and_then(normal_back).and_then(|z| Ok(v[1].number()? + z * v[2].number()?)).into());

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    (
        "AVEDEV",
        1,
        MANY,
        of_numbers!(|n| {
            let m = mean(n)?;
            mean(&n.iter().map(|x| (x - m).abs()).collect::<Vec<_>>())
        }),
    ),
    ("AVERAGE", 1, MANY, of_numbers!(mean)),
    ("AVERAGEA", 1, MANY, |r, g| mean(&with_words(r, g)?).map(Into::into)),
    ("AVERAGEIF", 2, 3, |r, g| averageif(r, g.get(2).unwrap_or(&g[0]), &g[..2])),
    ("AVERAGEIFS", 3, MANY, |r, g| averageif(r, &g[0], &g[1..])),
    ("CORREL", 2, 2, of_line!(|l| l.likeness)),
    ("COUNT", 1, MANY, |r, g| {
        count(r, g, |v, in_cell| matches!(v, Value::Number(_)) || !in_cell && !matches!(v, Value::Fault(_)) && v.number().is_ok())
    }),
    ("COUNTA", 1, MANY, |r, g| count(r, g, |v, in_cell| !in_cell || !v.is_empty())),
    ("COUNTBLANK", 1, 1, |r, g| {
        let Got::Place(sheet, area) = r.got(&g[0]) else { return Err(Fault::Value) };
        let mut full = 0.;
        r.book.each_in(sheet, area, |_, v| full += f64::from(u8::from(!v.is_empty() && *v != Value::from(""))));
        Ok((f64::from(area.rows()) * f64::from(area.columns()) - full).into())
    }),
    ("COUNTIF", 2, 2, |r, g| Sought::told(r, g, |book, sought| Ok(sought.count(book)))),
    ("COUNTIFS", 2, MANY, |r, g| Sought::told(r, g, |book, sought| Ok(sought.count(book)))),
    ("FORECAST", 3, 3, FORECAST),
    ("FORECAST.LINEAR", 3, 3, FORECAST),
    ("FREQUENCY", 2, 2, frequency),
    (
        "GEOMEAN",
        1,
        MANY,
        of_numbers!(|n| if n.iter().any(|x| *x <= 0.) || n.is_empty() {
            Err(Fault::Num)
        } else {
            Ok(mean(&n.iter().map(|x| x.ln()).collect::<Vec<_>>())?.exp())
        }),
    ),
    (
        "HARMEAN",
        1,
        MANY,
        of_numbers!(|n| if n.iter().any(|x| *x <= 0.) || n.is_empty() {
            Err(Fault::Num)
        } else {
            Ok(1. / mean(&n.iter().map(|x| 1. / x).collect::<Vec<_>>())?)
        }),
    ),
    ("INTERCEPT", 2, 2, of_line!(|l| l.start)),
    ("LARGE", 2, 2, |r, g| kth(r, g, |n, k| n.len().checked_sub(k.ceil().max(0.) as usize).filter(|_| k > 0.).map(|i| n[i]).ok_or(Fault::Num))),
    ("MAX", 1, MANY, of_numbers!(|n| Ok(n.iter().copied().reduce(f64::max).unwrap_or(0.)))),
    ("MAXA", 1, MANY, |r, g| Ok(with_words(r, g)?.into_iter().reduce(f64::max).unwrap_or(0.).into())),
    ("MAXIFS", 3, MANY, |r, g| best_ifs(r, g, f64::max)),
    ("MEDIAN", 1, MANY, |r, g| part_way(&sorted(r.numbers(g)?), 0.5).map(Into::into)),
    ("MIN", 1, MANY, of_numbers!(|n| Ok(n.iter().copied().reduce(f64::min).unwrap_or(0.)))),
    ("MINA", 1, MANY, |r, g| Ok(with_words(r, g)?.into_iter().reduce(f64::min).unwrap_or(0.).into())),
    ("MINIFS", 3, MANY, |r, g| best_ifs(r, g, f64::min)),
    ("MODE", 1, MANY, mode),
    ("MODE.SNGL", 1, MANY, mode),
    ("NORM.DIST", 4, 4, NORM_DIST),
    ("NORMDIST", 4, 4, NORM_DIST),
    ("NORM.INV", 3, 3, NORM_INV),
    ("NORMINV", 3, 3, NORM_INV),
    ("NORM.S.DIST", 1, 2, |r, g| r.lift(&g[..1], |v| v[0].number().map(normal).into())),
    ("NORMSDIST", 1, 1, |r, g| r.lift(g, |v| v[0].number().map(normal).into())),
    ("NORM.S.INV", 1, 1, |r, g| r.lift(g, |v| v[0].number().and_then(normal_back).into())),
    ("NORMSINV", 1, 1, |r, g| r.lift(g, |v| v[0].number().and_then(normal_back).into())),
    ("PEARSON", 2, 2, of_line!(|l| l.likeness)),
    ("PERCENTILE", 2, 2, PERCENTILE),
    ("PERCENTILE.INC", 2, 2, PERCENTILE),
    ("PERCENTILE.EXC", 2, 2, PERCENTILE_EXC),
    ("QUARTILE", 2, 2, QUARTILE),
    ("QUARTILE.INC", 2, 2, QUARTILE),
    ("QUARTILE.EXC", 2, 2, QUARTILE_EXC),
    ("RANK", 2, 3, RANK),
    ("RANK.EQ", 2, 3, RANK),
    ("RANK.AVG", 2, 3, |r, g| rank(r, g, true)),
    ("RSQ", 2, 2, of_line!(|l| l.likeness * l.likeness)),
    ("SLOPE", 2, 2, of_line!(|l| l.slope)),
    ("SMALL", 2, 2, |r, g| kth(r, g, |n, k| n.get((k.ceil().max(1.) as usize) - 1).copied().filter(|_| k > 0.).ok_or(Fault::Num))),
    ("STANDARDIZE", 3, 3, |r, g| {
        r.lift(g, |v| {
            v[0].number()
                .and_then(|x| Ok((x - v[1].number()?, v[2].number()?)))
                .and_then(|(d, s)| if s > 0. { Ok(d / s) } else { Err(Fault::Num) })
                .into()
        })
    }),
    ("STDEV", 1, MANY, STDEV),
    ("STDEV.S", 1, MANY, STDEV),
    ("STDEV.P", 1, MANY, STDEVP),
    ("STDEVP", 1, MANY, STDEVP),
    ("TREND", 1, 3, |r, g| {
        let x: Vec<f64> = match g.get(1) {
            Some(e) if *e != Expr::Nothing => r.numbers(std::slice::from_ref(e))?,
            _ => (1..=r.numbers(&g[..1])?.len()).map(|n| n as f64).collect(),
        };
        let l = line(&r.numbers(&g[..1])?.into_iter().zip(x.iter().copied()).collect::<Vec<_>>())?;
        match g.get(2) {
            Some(new) => r.lift(std::slice::from_ref(new), |v| v[0].number().map(|x| l.start + l.slope * x).into()),
            None => Ok(Grid::from_rows(x.iter().map(|x| vec![(l.start + l.slope * x).into()]).collect()).into()),
        }
    }),
    ("TRIMMEAN", 2, 2, |r, g| {
        let all = sorted(r.numbers(&g[..1])?);
        let part = r.number(&g[1])?;
        if !(0. ..1.).contains(&part) {
            return Err(Fault::Num);
        }
        let off = (all.len() as f64 * part / 2.).floor() as usize;
        mean(&all[off..all.len() - off]).map(Into::into)
    }),
    ("VAR", 1, MANY, VAR),
    ("VAR.S", 1, MANY, VAR),
    ("VAR.P", 1, MANY, VARP),
    ("VARP", 1, MANY, VARP),
];
