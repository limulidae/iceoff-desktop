//! Looking at some rows only: those whose cells are what somebody asked for.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::book::{Book, Id, Name, Sheet, What};
use crate::edit::Move;
use crate::format::Format;
use crate::place::{Area, At};
use crate::stats::Like;
use crate::value::Value;

/// The rows of a table that are looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// With the row of headings.
    pub area: Area,
    /// The table it belongs to, if that has a name.
    pub table: Option<Arc<str>>,
    /// What is asked of which columns. All of it has to be so.
    pub only: Vec<(u32, Only)>,
}

/// What is asked of a column.
#[derive(Clone, Debug, PartialEq)]
pub enum Only {
    /// One of these: words as they are seen, or a day, a month or a year.
    These { texts: Vec<Arc<str>>, days: Vec<Span>, blank: bool },
    /// As COUNTIF writes it: `>=100`, `=*北*`. Either all of them or one.
    Like { all: bool, tests: Vec<Arc<str>> },
    /// So many of the largest or the smallest, or so many out of a hundred.
    Top { many: f64, percent: bool, least: bool },
    /// Above the mean, or below it.
    Mean { above: bool },
    /// Something only Excel knows. It hides what it hid. Kept as the file says it.
    Else(Arc<str>),
}

/// A year, a month in it, or a day in that.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Span {
    pub year: i64,
    pub month: Option<u32>,
    pub day: Option<u32>,
}

impl Span {
    pub fn day(serial: f64) -> Self {
        let (year, month, day) = crate::date::date(serial.floor() as i64);
        Self { day: Some(day), month: Some(month), year }
    }

    pub fn month(self) -> Self {
        Self { day: None, ..self }
    }

    pub fn has(&self, other: &Span) -> bool {
        self.year == other.year && self.month.is_none_or(|m| other.month == Some(m)) && self.day.is_none_or(|d| other.day == Some(d))
    }
}

/// One of the values in a column, and how many rows have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Among {
    pub text: Arc<str>,
    pub value: Value,
    pub day: Option<Span>,
    pub rows: usize,
}

/// What is asked, made ready to be held against many cells.
enum Ready {
    These { texts: HashSet<String>, numbers: HashSet<u64>, days: Vec<Span>, blank: bool },
    Like(bool, Vec<(Like, bool)>),
    AtLeast(f64),
    AtMost(f64),
    Over(f64),
    Under(f64),
    Else,
}

/// Patterns of numbers, each read once.
struct Looks<'a> {
    book: &'a Book,
    known: HashMap<u32, Option<Format>>,
}

impl<'a> Looks<'a> {
    fn new(book: &'a Book) -> Self {
        Self { book, known: HashMap::new() }
    }

    fn of(&mut self, id: Id) -> Option<&Format> {
        let style = self.book.cell(id)?.style;
        self.known.entry(style).or_insert_with(|| self.book.style_of(style).format.as_ref().map(|f| Format::read(f))).as_ref()
    }

    fn text(&mut self, id: Id) -> String {
        let book = self.book;
        match self.of(id) {
            Some(f) => f.show(book.see(id), 11).text.trim().to_owned(),
            None => match book.see(id) {
                Value::Number(n) => crate::format::general(*n, 11),
                v => v.to_string().trim().to_owned(),
            },
        }
    }

    fn day(&mut self, id: Id) -> Option<Span> {
        let Value::Number(n) = *self.book.see(id) else { return None };
        // A time alone is on no day.
        self.of(id).is_some_and(Format::is_moment).then_some(n).filter(|n| (1. ..2_958_466.).contains(n)).map(Span::day)
    }
}

impl Ready {
    fn of(only: &Only, book: &Book, sheet: u32, column: Area) -> Self {
        let numbers = || {
            let mut all: Vec<f64> = vec![];
            book.each_in(sheet, column, |_, v| {
                if let Value::Number(n) = v {
                    all.push(*n);
                }
            });
            all
        };
        match only {
            Only::These { texts, days, blank } => Ready::These {
                // A file may say 1234 where 1,234 is seen.
                numbers: texts.iter().filter_map(|t| t.parse::<f64>().ok()).map(f64::to_bits).collect(),
                texts: texts.iter().map(|t| t.trim().to_lowercase()).collect(),
                days: days.clone(),
                blank: *blank,
            },
            Only::Like { all, tests } => {
                let of = |t: &Arc<str>| {
                    // Excel writes a space for nothing.
                    let bare = t.trim_end();
                    let t: &str = if matches!(bare, "=" | "<>") { bare } else { t };
                    (Like::of(&Value::Text(t.into())), t.contains('*') || t.contains('?'))
                };
                Ready::Like(*all, tests.iter().map(of).collect())
            }
            Only::Top { many, percent, least } => {
                let mut all = numbers();
                all.sort_by(|a, b| if *least { a.total_cmp(b) } else { b.total_cmp(a) });
                let n = if *percent { (all.len() as f64 * many / 100.).floor().max(1.) } else { *many } as usize;
                let edge = all.get(n.clamp(1, all.len().max(1)) - 1).copied();
                if *least { Ready::AtMost(edge.unwrap_or(f64::NEG_INFINITY)) } else { Ready::AtLeast(edge.unwrap_or(f64::INFINITY)) }
            }
            Only::Mean { above } => {
                let all = numbers();
                let mean = all.iter().sum::<f64>() / all.len().max(1) as f64;
                if *above { Ready::Over(mean) } else { Ready::Under(mean) }
            }
            Only::Else(_) => Ready::Else,
        }
    }

    /// Whether a cell is what is asked for. Nothing if that cannot be told here.
    fn lets(&self, id: Id, looks: &mut Looks) -> Option<bool> {
        let v = looks.book.see(id);
        let number = |is: &dyn Fn(f64) -> bool| Some(matches!(v, Value::Number(n) if is(*n)));
        match self {
            Ready::These { texts, numbers, days, blank } => {
                let is_blank = match v {
                    Value::Empty => true,
                    Value::Text(t) => t.trim().is_empty(),
                    _ => false,
                };
                if is_blank {
                    return Some(*blank);
                }
                if !days.is_empty()
                    && let Some(day) = looks.day(id)
                    && days.iter().any(|d| d.has(&day))
                {
                    return Some(true);
                }
                Some(matches!(v, Value::Number(n) if numbers.contains(&n.to_bits())) || texts.contains(&looks.text(id).to_lowercase()))
            }
            Ready::Like(all, tests) => {
                let mut is = |(like, wild): &(Like, bool)| {
                    if *wild && matches!(v, Value::Number(_)) { like.has(&Value::Text(looks.text(id).into())) } else { like.has(v) }
                };
                Some(if *all { tests.iter().all(&mut is) } else { tests.iter().any(&mut is) })
            }
            Ready::AtLeast(x) => number(&|n| n >= *x),
            Ready::AtMost(x) => number(&|n| n <= *x),
            Ready::Over(x) => number(&|n| n > *x),
            Ready::Under(x) => number(&|n| n < *x),
            Ready::Else => None,
        }
    }
}

/// The name under which Excel knows what a sheet is filtered by.
pub const FILTERED: &str = "_xlnm._FilterDatabase";

impl Filter {
    fn rows(&self, s: &Sheet) -> std::ops::RangeInclusive<u32> {
        self.area.from.row + 1..=self.area.to.row.min(s.rows.last_key_value().map_or(0, |r| *r.0))
    }

    pub fn is_on(&self) -> bool {
        !self.only.is_empty()
    }
}

impl Book {
    /// Which rows are not seen for what is asked now, and those that were not told by the way it was asked before.
    fn left_out(&self, sheet: u32, was: &[Filter]) -> HashSet<u32> {
        let mut out = HashSet::new();
        let Some(s) = self.sheet(sheet) else { return out };
        let mut looks = Looks::new(self);
        let ready = |f: &Filter, last: u32| -> Vec<(u32, Ready)> {
            let column = |c: u32| Area { from: At::new(f.area.from.row + 1, c), to: At::new(last, c) };
            f.only.iter().map(|(c, o)| (*c, Ready::of(o, self, sheet, column(*c)))).collect()
        };
        for f in s.filters.iter().filter(|f| f.is_on()) {
            let rows = f.rows(s);
            let now = ready(f, *rows.end());
            let has_else = f.only.iter().any(|o| matches!(o.1, Only::Else(_)));
            let then = was.iter().find(|w| has_else && w.table == f.table).map(|w| ready(w, *rows.end())).unwrap_or_default();
            for r in rows {
                let mut lets = |all: &[(u32, Ready)]| all.iter().all(|(c, o)| o.lets((sheet, At::new(r, *c)), &mut looks) != Some(false));
                // One that is hidden though all that is known here would let it pass was hidden by the rest.
                if !lets(&now) || has_else && s.rows.get(&r).is_some_and(|x| x.filtered) && lets(&then) {
                    out.insert(r);
                }
            }
        }
        out
    }

    /// Hides what is not asked for. Gives the formulas that reckon only with what is seen.
    fn sift(&mut self, sheet: u32, was: &[Filter]) -> Vec<Id> {
        let out = self.left_out(sheet, was);
        let Some(s) = self.sheet_mut(sheet) else { return vec![] };
        let other: Vec<u32> = s.rows.iter().filter(|(r, row)| row.filtered != out.contains(r)).map(|r| *r.0).collect();
        let gone = out.iter().filter(|r| !s.rows.contains_key(r)).copied().collect::<Vec<u32>>();
        for r in other.into_iter().chain(gone) {
            s.row_mut(r).filtered = out.contains(&r);
        }
        s.rows.retain(|_, r| !r.is_nothing());
        self.seen_only()
    }

    fn seen_only(&self) -> Vec<Id> {
        self.formulas().filter(|id| self.formula(*id).is_some_and(|f| f.text.contains("SUBTOTAL(") || f.text.contains("AGGREGATE("))).collect()
    }

    /// The filter a cell is under, or the headings of.
    pub fn filter_at(&self, sheet: u32, at: At) -> Option<&Filter> {
        let all = &self.sheet(sheet)?.filters;
        let has = |f: &&Filter| f.area.has(at);
        all.iter().filter(|f| f.table.is_some()).find(has).or_else(|| all.iter().find(has))
    }

    /// Asks something of a column, or nothing any more. The area is that of the table with its headings, but without its sums.
    pub fn filter(&mut self, sheet: u32, area: Area, column: u32, only: Option<Only>) -> Vec<Id> {
        let table = self.tables().iter().find(|t| t.sheet == sheet && t.has_headings && t.area.from == area.from).map(|t| t.name.clone());
        let Some(s) = self.sheet_mut(sheet) else { return vec![] };
        let was = s.filters.clone();
        // A sheet has one, and each table with a name one of its own.
        let i = match s.filters.iter().position(|f| f.table == table) {
            Some(i) => {
                if s.filters[i].area.from != area.from {
                    s.filters[i].only.clear();
                }
                i
            }
            None => {
                let i = if table.is_none() { 0 } else { s.filters.len() };
                s.filters.insert(i, Filter { area, only: vec![], table: table.clone() });
                i
            }
        };
        let f = &mut s.filters[i];
        f.area = area;
        f.only.retain(|o| o.0 != column && (area.from.column..=area.to.column).contains(&o.0));
        f.only.extend(only.map(|o| (column, o)));
        f.only.sort_by_key(|o| o.0);
        if table.is_none() {
            self.name_filter(sheet, area);
        }
        self.sift(sheet, &was)
    }

    fn name_filter(&mut self, sheet: u32, area: Area) {
        let Some(own) = self.sheet(sheet).map(|s| s.name.clone()) else { return };
        let place = |a: At| format!("${}${}", crate::place::letters(a.column), a.row + 1);
        let text = format!("{}!{}:{}", crate::formula::sheet_name(&own), place(area.from), place(area.to));
        let Ok(formula) = crate::formula::read(&text) else { return };
        match self.now.names.iter_mut().find(|n| n.sheet == Some(sheet) && *n.name == *FILTERED) {
            Some(n) => n.formula = formula,
            None => self.now.names.push(Name { formula, name: FILTERED.into(), sheet: Some(sheet) }),
        }
    }

    /// All rows are seen again.
    pub fn filter_none(&mut self, sheet: u32) -> Vec<Id> {
        let Some(s) = self.sheet_mut(sheet) else { return vec![] };
        s.filters.iter_mut().for_each(|f| f.only.clear());
        self.sift(sheet, &[])
    }

    /// Asks once more, for what has been typed since.
    pub fn filter_again(&mut self, sheet: u32) -> Vec<Id> {
        let was = self.sheet(sheet).map(|s| s.filters.clone()).unwrap_or_default();
        self.sift(sheet, &was)
    }

    /// How many rows are seen though they are not what is asked for, or not seen though they are.
    pub fn filter_missed(&self, sheet: u32) -> usize {
        let Some(s) = self.sheet(sheet).filter(|s| s.filters.iter().any(Filter::is_on)) else { return 0 };
        let out = self.left_out(sheet, &s.filters);
        s.rows.iter().filter(|(r, row)| row.filtered != out.contains(r)).count()
    }

    /// How many rows are seen, and how many there are.
    pub fn filter_seen(&self, sheet: u32) -> (usize, usize) {
        let Some(s) = self.sheet(sheet) else { return (0, 0) };
        let rows: HashSet<u32> = s.filters.iter().filter(|f| f.is_on()).flat_map(|f| f.rows(s)).collect();
        (rows.iter().filter(|r| s.rows.get(r).is_none_or(|x| !x.filtered)).count(), rows.len())
    }

    /// What there is in a column, in order, as far as the other columns let it be seen.
    pub fn among(&self, sheet: u32, area: Area, column: u32) -> Vec<Among> {
        let Some(s) = self.sheet(sheet) else { return vec![] };
        let mut looks = Looks::new(self);
        let filter = self.filter_at(sheet, area.from).filter(|f| f.area.from == area.from);
        let last = area.to.row.min(s.rows.last_key_value().map_or(0, |r| *r.0));
        let others: Vec<(u32, Ready)> = filter
            .iter()
            .flat_map(|f| &f.only)
            .filter(|o| o.0 != column)
            .map(|(c, o)| (*c, Ready::of(o, self, sheet, Area { from: At::new(area.from.row + 1, *c), to: At::new(last, *c) })))
            .collect();
        let mut all: HashMap<String, Among> = HashMap::new();
        for r in area.from.row + 1..=last {
            if others.iter().any(|(c, o)| o.lets((sheet, At::new(r, *c)), &mut looks) == Some(false)) {
                continue;
            }
            let id = (sheet, At::new(r, column));
            let day = looks.day(id);
            let text = looks.text(id);
            let key = day.map_or_else(|| text.to_lowercase(), |d| format!("\u{1}{d:?}"));
            all.entry(key)
                .or_insert_with(|| Among {
                    day,
                    rows: 0,
                    value: if text.is_empty() { Value::Empty } else { self.see(id).clone() },
                    text: text.into(),
                })
                .rows += 1;
        }
        let mut all: Vec<Among> = all.into_values().collect();
        all.sort_by(|a, b| a.value.is_empty().cmp(&b.value.is_empty()).then_with(|| a.value.order(&b.value)).then_with(|| a.text.cmp(&b.text)));
        all
    }

    /// How many rows would be seen if this were asked of a column.
    pub fn would_see(&self, sheet: u32, area: Area, column: u32, only: &Only) -> usize {
        let Some(s) = self.sheet(sheet) else { return 0 };
        let last = area.to.row.min(s.rows.last_key_value().map_or(0, |r| *r.0));
        let others =
            self.filter_at(sheet, area.from).filter(|f| f.area.from == area.from).into_iter().flat_map(|f| &f.only).filter(|o| o.0 != column);
        let all: Vec<(u32, Ready)> = others
            .map(|o| (o.0, &o.1))
            .chain([(column, only)])
            .map(|(c, o)| (c, Ready::of(o, self, sheet, Area { from: At::new(area.from.row + 1, c), to: At::new(last, c) })))
            .collect();
        let mut looks = Looks::new(self);
        (area.from.row + 1..=last).filter(|r| all.iter().all(|(c, o)| o.lets((sheet, At::new(*r, *c)), &mut looks) != Some(false))).count()
    }

    /// The parts of an area that are seen: without what a filter hides. All of it if nothing in it is hidden.
    pub fn in_sight(&self, sheet: u32, area: Area) -> Vec<Area> {
        let Some(s) = self.sheet(sheet) else { return vec![] };
        let mut from = area.from.row;
        let mut made = vec![];
        for (r, _) in s.rows.range(area.from.row..=area.to.row).filter(|r| r.1.filtered) {
            if *r > from {
                made.push(Area { from: At::new(from, area.from.column), to: At::new(r - 1, area.to.column) });
            }
            from = r + 1;
        }
        if from <= area.to.row {
            made.push(Area { from: At::new(from, area.from.column), to: area.to });
        }
        made
    }

    /// The last row of a block that is not one of sums at its end.
    pub fn last_before_sums(&self, sheet: u32, block: Area, first: u32) -> u32 {
        let Some(s) = self.sheet(sheet) else { return block.to.row };
        if let Some(t) = self.tables().iter().find(|t| t.sheet == sheet && t.has_totals && t.area.to.row == block.to.row && t.area.meets(&block)) {
            return t.area.to.row - 1;
        }
        let mut last = block.to.row;
        let is_sum = |row: u32| {
            (block.from.column..=block.to.column).any(|c| {
                self.formula((sheet, At::new(row, c))).is_some_and(|f| {
                    f.places.iter().any(|(_, n)| {
                        let a = n.area;
                        let above = a.rows() > 1 && a.to.row < row && a.to.row + 3 > row && a.from.column <= c && c <= a.to.column;
                        // Tax on the sum, and the sum with it.
                        above || (n.one && a.from.column == c && a.to.row < row && a.to.row + 4 > row && row > first + 2)
                    })
                })
            })
        };
        while last > first && is_sum(last) {
            last -= 1;
        }
        // Rows that each look at the one before are no sums.
        if (first..=last).any(|r| s.rows.contains_key(&r)) && last > first { last } else { block.to.row }
    }

    /// What a filter would be on where a cell is: the one there, a table with a name, or the block around it if that has headings.
    pub fn to_filter(&self, sheet: u32, at: At) -> Option<Area> {
        if let Some(f) = self.filter_at(sheet, at).filter(|f| f.is_on() || f.table.is_some()) {
            return Some(f.area);
        }
        if let Some(t) = self.tables().iter().find(|t| t.sheet == sheet && t.has_headings && t.area.has(at)) {
            return Some(Area { from: t.area.from, to: At::new(t.area.to.row - u32::from(t.has_totals), t.area.to.column) });
        }
        let s = self.sheet(sheet)?;
        let block = s.block(at);
        // One filter over another is nothing Excel can open.
        if self.tables().iter().any(|t| t.sheet == sheet && t.area.meets(&block)) {
            return None;
        }
        let head = s.heading_row(block)?;
        let last = self.last_before_sums(sheet, block, head + 1);
        (last > head && at.row >= head && at.row <= last).then(|| Area { from: At::new(head, block.from.column), to: At::new(last, block.to.column) })
    }

    /// What becomes of filters when rows or columns come or go.
    pub(crate) fn move_filters(&mut self, m: Move) {
        let Some(s) = self.sheet_mut(m.sheet) else { return };
        if s.filters.is_empty() {
            return;
        }
        let mut lost = false;
        for f in &mut s.filters {
            let head_goes = m.rows && m.one(f.area.from.row).is_none();
            let before = f.only.len();
            match m.area(f.area).filter(|_| !head_goes) {
                Some(a) => {
                    f.area = a;
                    if !m.rows {
                        f.only = std::mem::take(&mut f.only).into_iter().filter_map(|(c, o)| Some((m.one(c)?, o))).collect();
                    }
                }
                None => (f.only, f.area) = (vec![], Area::default()),
            }
            lost |= f.only.len() != before;
        }
        s.filters.retain(|f| f.area.rows() > 1);
        if lost {
            let was = self.sheet(m.sheet).map(|s| s.filters.clone()).unwrap_or_default();
            self.sift(m.sheet, &was);
        }
    }

    /// Whether what a cell holds is reckoned rather than typed.
    pub fn is_reckoned(&self, id: Id) -> bool {
        self.cell(id).is_some_and(|c| c.what != What::Plain)
    }
}
