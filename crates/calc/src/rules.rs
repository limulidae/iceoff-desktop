//! Cells that look as what is in them says: larger ones darker, late ones red, each with a bar as long as its number.

use std::collections::HashMap;
use std::sync::Arc;

use crate::book::{Book, Id};
use crate::formula::Formula;
use crate::place::{Area, At};
use crate::reckon::Reckon;
use crate::style::{Ink, Style};
use crate::value::{Value, caseless};

/// One rule, and the cells it is for.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub areas: Vec<Area>,
    pub when: When,
    /// What a cell looks like that it is true of. Only what it says is another.
    pub look: Arc<Style>,
    /// No rule after it is looked at where it is true.
    pub stops: bool,
    /// Those with small numbers come first.
    pub turn: i64,
    /// Where the file has it, counted from the first.
    pub from: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    /// `>`, `=` and so on, or between two.
    Compared(Compare, Vec<Formula>),
    /// A formula as the first cell would have it.
    True(Formula),
    Top {
        many: f64,
        percent: bool,
        least: bool,
    },
    /// Above the mean or below it, that itself too, and by how many standard deviations.
    Mean {
        above: bool,
        equal: bool,
        by: f64,
    },
    /// More than once among these cells, or only once.
    Twice(bool),
    Words(Has, Arc<str>),
    Blank(bool),
    Fault(bool),
    Days(Days),
    /// A colour between others, by how large the number is.
    Shade(Vec<(Mark, Ink)>),
    Bar {
        from: Mark,
        to: Mark,
        ink: Ink,
        alone: bool,
    },
    Signs {
        kind: Signs,
        from: Vec<(Mark, bool)>,
        back: bool,
        alone: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compare {
    Less,
    AtMost,
    Is,
    IsNot,
    AtLeast,
    More,
    Between,
    Outside,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Has {
    In,
    NotIn,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Days {
    Yesterday,
    Today,
    Tomorrow,
    LastSeven,
    /// Last, this and next: -1, 0 and 1.
    Week(i8),
    Month(i8),
}

/// A place between the least and the most.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Least,
    Most,
    Number(f64),
    Percent(f64),
    /// So many out of a hundred numbers are smaller.
    Part(f64),
    Formula(Formula),
}

/// Little pictures before a number, from bad to good.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Signs {
    Arrows,
    GreyArrows,
    Dots,
    /// From red to black.
    RedToBlack,
    /// A tick, a sign that something wants a look, a cross.
    Ticks,
    Flags,
    Stars,
    /// More and more of something is full.
    Levels,
    Quarters,
}

/// What the rules make of a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dressed {
    pub look: Style,
    /// From where to where in its width, and whether it is less than nothing.
    pub bar: Option<(f32, f32, Ink)>,
    /// Which, and which of how many.
    pub sign: Option<(Signs, u8, u8)>,
    /// The number itself is not to be seen.
    pub bare: bool,
}

/// What has to be known of all the cells of a rule.
#[derive(Clone, Debug, Default)]
struct All {
    /// In order.
    numbers: Vec<f64>,
    times: HashMap<String, u32>,
}

/// Rules of a sheet as they are for one state of the book, with what was found out about them.
#[derive(Debug, Default)]
pub struct Rules {
    all: HashMap<usize, All>,
    done: HashMap<At, Option<Arc<Dressed>>>,
}

fn key(v: &Value) -> String {
    match v {
        Value::Text(t) => format!("t{}", t.to_lowercase()),
        v => format!("v{v}"),
    }
}

impl Rule {
    pub fn has(&self, at: At) -> bool {
        self.areas.iter().any(|a| a.has(at))
    }

    /// The cell its formulas are written for.
    pub fn first(&self) -> At {
        let row = self.areas.iter().map(|a| a.from.row).min().unwrap_or(0);
        At::new(row, self.areas.iter().map(|a| a.from.column).min().unwrap_or(0))
    }

    fn formulas(&mut self) -> Vec<&mut Formula> {
        let marks: Vec<&mut Mark> = match &mut self.when {
            When::Compared(_, f) => return f.iter_mut().collect(),
            When::True(f) => return vec![f],
            When::Shade(marks) => marks.iter_mut().map(|m| &mut m.0).collect(),
            When::Signs { from, .. } => from.iter_mut().map(|m| &mut m.0).collect(),
            When::Bar { from, to, .. } => vec![from, to],
            _ => vec![],
        };
        marks.into_iter().filter_map(|m| if let Mark::Formula(f) = m { Some(f) } else { None }).collect()
    }

    /// The same rule with other places in its formulas.
    pub(crate) fn with(&mut self, other: impl Fn(&Formula) -> Option<Formula>) {
        for f in self.formulas() {
            if let Some(new) = other(f) {
                *f = new;
            }
        }
    }
}

impl Rules {
    /// How a cell looks that is said by rules.
    pub fn at(&mut self, book: &Book, sheet: u32, at: At) -> Option<Arc<Dressed>> {
        if let Some(d) = self.done.get(&at) {
            return d.clone();
        }
        let made = self.find(book, sheet, at).map(Arc::new);
        self.done.insert(at, made.clone());
        made
    }

    fn find(&mut self, book: &Book, sheet: u32, at: At) -> Option<Dressed> {
        let s = book.sheet(sheet)?;
        let mut made: Option<Dressed> = None;
        for (i, r) in s.rules.iter().enumerate().filter(|(_, r)| r.has(at)) {
            let v = book.see((sheet, at));
            let mut read = |f: &Formula| {
                let first = r.first();
                let moved;
                let f = if first == at || f.places.is_empty() {
                    f
                } else {
                    moved = f.moved(i64::from(at.row) - i64::from(first.row), i64::from(at.column) - i64::from(first.column));
                    &moved
                };
                Reckon::new(book, (sheet, at), false).value(&f.expr)
            };
            let wants =
                matches!(r.when, When::Top { .. } | When::Mean { .. } | When::Twice(_) | When::Shade(_) | When::Bar { .. } | When::Signs { .. });
            if wants && !self.all.contains_key(&i) {
                let mut all = All::default();
                for a in &r.areas {
                    book.each_in(sheet, *a, |_, v| {
                        if let Value::Number(n) = v {
                            all.numbers.push(*n);
                        }
                        if matches!(r.when, When::Twice(_)) {
                            *all.times.entry(key(v)).or_default() += 1;
                        }
                    });
                }
                all.numbers.sort_by(f64::total_cmp);
                self.all.insert(i, all);
            }
            let all = self.all.get(&i);
            let numbers = all.map_or(&[][..], |a| &a.numbers);
            let number = if let Value::Number(n) = v { Some(*n) } else { None };
            let is = match &r.when {
                When::Compared(how, with) => compared(*how, v, &with.iter().map(&mut read).collect::<Vec<_>>()),
                When::True(f) => read(f).truth().unwrap_or(false),
                When::Top { many, percent, least } => number.is_some_and(|n| {
                    let count = if *percent { (numbers.len() as f64 * many / 100.).floor().max(1.) } else { *many } as usize;
                    let count = count.clamp(1, numbers.len().max(1));
                    if *least { numbers.get(count - 1).is_some_and(|e| n <= *e) } else { numbers.get(numbers.len() - count).is_some_and(|e| n >= *e) }
                }),
                When::Mean { above, equal, by } => number.is_some_and(|n| {
                    let mean = numbers.iter().sum::<f64>() / numbers.len().max(1) as f64;
                    let spread = (numbers.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / numbers.len().max(2).saturating_sub(1) as f64).sqrt();
                    let edge = if *above { mean + by * spread } else { mean - by * spread };
                    n == edge && *equal || if *above { n > edge } else { n < edge }
                }),
                When::Twice(more) => !v.is_empty() && all.and_then(|a| a.times.get(&key(v))).is_some_and(|n| (*n > 1) == *more),
                When::Words(how, what) => {
                    let (t, what) = (v.to_string().to_lowercase(), what.to_lowercase());
                    match how {
                        Has::In => t.contains(&what),
                        Has::NotIn => !t.contains(&what),
                        Has::First => t.starts_with(&what),
                        Has::Last => t.ends_with(&what),
                    }
                }
                When::Blank(is) => (v.is_empty() || matches!(v, Value::Text(t) if t.trim().is_empty())) == *is,
                When::Fault(is) => matches!(v, Value::Fault(_)) == *is,
                When::Days(days) => number.is_some_and(|n| days.has(n.floor() as i64)),
                When::Shade(marks) => {
                    if let Some(n) = number {
                        let at: Vec<(f64, Ink)> = marks.iter().filter_map(|(m, c)| Some((mark(m, numbers, &mut read)?, *c))).collect();
                        if let Some(c) = shade(n, &at) {
                            made.get_or_insert_default().look.fill.get_or_insert(c);
                        }
                    }
                    false
                }
                When::Bar { from, to, ink, alone } => {
                    let d = made.get_or_insert_default();
                    if let (Some(n), Some(a), Some(b), None) = (number, mark(from, numbers, &mut read), mark(to, numbers, &mut read), d.bar) {
                        d.bar = bar(n, a, b).map(|(l, r)| (l, r, if n < 0. { [0xd6, 0x45, 0x45] } else { *ink }));
                        d.bare |= *alone;
                    }
                    false
                }
                When::Signs { kind, from, back, alone } => {
                    if let Some(n) = number {
                        let mut which = 0;
                        for (i, (m, or_equal)) in from.iter().enumerate().skip(1) {
                            let Some(edge) = mark(m, numbers, &mut read) else { continue };
                            if n > edge || *or_equal && n == edge {
                                which = i;
                            }
                        }
                        let d = made.get_or_insert_default();
                        if d.sign.is_none() {
                            let most = from.len().max(2) - 1;
                            d.sign = Some((*kind, if *back { most - which } else { which } as u8, most as u8));
                            d.bare |= *alone;
                        }
                    }
                    false
                }
            };
            if is {
                let d = made.get_or_insert_default();
                let (to, of) = (&mut d.look, &*r.look);
                // What an earlier one has said stays.
                to.fill = to.fill.or(of.fill);
                to.ink = to.ink.or(of.ink);
                to.format = to.format.take().or_else(|| of.format.clone());
                to.bold |= of.bold;
                to.italic |= of.italic;
                to.underline |= of.underline;
                to.strike |= of.strike;
                for (e, o) in to.edges.iter_mut().zip(of.edges) {
                    if e.stroke == crate::style::Stroke::None {
                        *e = o;
                    }
                }
                if r.stops {
                    break;
                }
            }
        }
        made.filter(|d| *d != Dressed::default())
    }
}

fn compared(how: Compare, v: &Value, with: &[Value]) -> bool {
    let Some(a) = with.first() else { return false };
    if v.is_empty() && !matches!(how, Compare::Is | Compare::IsNot) || matches!(v, Value::Fault(_)) {
        return false;
    }
    let same = |a: &Value| match (v, a) {
        (Value::Empty, Value::Empty) => true,
        // A cell with nothing in it is zero to Excel, but nobody means it.
        (Value::Empty, Value::Text(t)) => t.is_empty(),
        (Value::Text(x), Value::Text(y)) => caseless(x, y).is_eq(),
        (x, y) => x == y,
    };
    let order = |a: &Value| v.order(a);
    match how {
        Compare::Is => same(a),
        Compare::IsNot => !same(a),
        Compare::Less => order(a).is_lt(),
        Compare::AtMost => order(a).is_le(),
        Compare::More => order(a).is_gt(),
        Compare::AtLeast => order(a).is_ge(),
        Compare::Between | Compare::Outside => {
            let Some(b) = with.get(1) else { return false };
            let (a, b) = if a.order(b).is_gt() { (b, a) } else { (a, b) };
            (order(a).is_ge() && order(b).is_le()) == (how == Compare::Between)
        }
    }
}

fn mark(m: &Mark, all: &[f64], read: &mut impl FnMut(&Formula) -> Value) -> Option<f64> {
    let (least, most) = (*all.first()?, *all.last()?);
    Some(match m {
        Mark::Least => least,
        Mark::Most => most,
        Mark::Number(n) => *n,
        Mark::Percent(p) => least + (most - least) * p / 100.,
        Mark::Part(p) => {
            let at = (all.len() - 1) as f64 * p.clamp(0., 100.) / 100.;
            let (low, high) = (all[at.floor() as usize], all[at.ceil() as usize]);
            low + (high - low) * at.fract()
        }
        Mark::Formula(f) => read(f).number().ok()?,
    })
}

fn shade(n: f64, at: &[(f64, Ink)]) -> Option<Ink> {
    let (first, last) = (at.first()?, at.last()?);
    if n <= first.0 {
        return Some(first.1);
    }
    for w in at.windows(2) {
        let ((a, x), (b, y)) = (w[0], w[1]);
        if n <= b {
            let part = if b > a { (n - a) / (b - a) } else { 1. };
            return Some(std::array::from_fn(|i| (f64::from(x[i]) + (f64::from(y[i]) - f64::from(x[i])) * part).round() as u8));
        }
    }
    Some(last.1)
}

/// From where to where in its cell a bar goes. With numbers below zero, it begins where zero is.
fn bar(n: f64, least: f64, most: f64) -> Option<(f32, f32)> {
    let (low, high) = (least.min(0.), most.max(0.));
    if high <= low {
        return None;
    }
    let part = |n: f64| ((n - low) / (high - low)).clamp(0., 1.) as f32;
    let (zero, own) = (part(0.), part(n));
    Some((zero.min(own), zero.max(own)))
}

impl Days {
    fn has(self, day: i64) -> bool {
        let today = crate::times::today();
        match self {
            Days::Yesterday => day == today - 1,
            Days::Today => day == today,
            Days::Tomorrow => day == today + 1,
            Days::LastSeven => day <= today && day > today - 7,
            Days::Week(by) => {
                let sunday = today - i64::from(crate::date::weekday(today)) + i64::from(by) * 7;
                (sunday..sunday + 7).contains(&day)
            }
            Days::Month(by) => {
                let month = |d: i64| {
                    let (y, m, _) = crate::date::date(d);
                    y * 12 + i64::from(m)
                };
                month(day) == month(today) + i64::from(by)
            }
        }
    }
}

impl Book {
    /// What the rules of a sheet make of one of its cells.
    pub fn dressed(&self, id: Id) -> Option<Arc<Dressed>> {
        Rules::default().at(self, id.0, id.1)
    }

    /// Puts a rule before all others, for some cells.
    pub fn add_rule(&mut self, sheet: u32, areas: Vec<Area>, when: When, look: Style) {
        let Some(s) = self.sheet_mut(sheet) else { return };
        let turn = s.rules.iter().map(|r| r.turn).min().unwrap_or(1) - 1;
        s.rules.insert(0, Rule { areas, from: None, look: look.into(), stops: false, turn, when });
    }

    /// Takes rules away from some cells.
    pub fn clear_rules(&mut self, sheet: u32, areas: &[Area]) {
        let Some(s) = self.sheet_mut(sheet) else { return };
        for r in &mut s.rules {
            let had = std::mem::take(&mut r.areas);
            let first = |all: &[Area]| Rule { areas: all.to_vec(), ..r.clone() }.first();
            let was = first(&had);
            let left: Vec<Area> = areas.iter().fold(had, |left, a| left.into_iter().flat_map(|x| x.without(a)).collect());
            let now = first(&left);
            r.areas = left;
            // Its formulas are written for the first cell, which may be another one now.
            if was != now && !r.areas.is_empty() {
                let by = (i64::from(now.row) - i64::from(was.row), i64::from(now.column) - i64::from(was.column));
                r.with(|f| Some(f.moved(by.0, by.1)));
            }
        }
        s.rules.retain(|r| !r.areas.is_empty());
    }
}
