//! What is around a cell: the block of cells it belongs to, the heading of its column, and what follows from both.

use std::sync::Arc;

use crate::book::{Book, Cell, Id, Sheet, What};
use crate::formula::Formula;
use crate::place::{Area, At, COLUMNS, ROWS};
use crate::value::Value;

/// What is said of several cells at a glance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    /// How many have anything in them, and how many of these are numbers.
    pub full: usize,
    pub numbers: usize,
    pub sum: f64,
    pub least: f64,
    pub most: f64,
}

/// A piece of a formula, and what it is about if it names cells that have a heading.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub heading: Option<Arc<str>>,
    /// All of the column rather than one cell of it.
    pub whole: bool,
}

impl Sheet {
    fn is_full(&self, at: At) -> bool {
        self.cell(at).is_some_and(|c| !c.value.is_empty() || c.what != What::Plain)
    }

    fn has_any(&self, area: Area) -> bool {
        self.rows.range(area.from.row..=area.to.row).any(|(_, r)| {
            let from = r.cells.partition_point(|c| c.0 < area.from.column);
            r.cells[from..].iter().take_while(|c| c.0 <= area.to.column).any(|c| !c.1.value.is_empty() || c.1.what != What::Plain)
        })
    }

    /// The cells that hang together with this one: all around them is empty.
    pub fn block(&self, at: At) -> Area {
        let mut a = Area::from(at);
        loop {
            let was = a;
            let (l, r) = (a.from.column.saturating_sub(1), (a.to.column + 1).min(COLUMNS - 1));
            while a.from.row > 0 && self.has_any(Area { from: At::new(a.from.row - 1, l), to: At::new(a.from.row - 1, r) }) {
                a.from.row -= 1;
            }
            while a.to.row + 1 < ROWS && self.has_any(Area { from: At::new(a.to.row + 1, l), to: At::new(a.to.row + 1, r) }) {
                a.to.row += 1;
            }
            let (t, b) = (a.from.row.saturating_sub(1), (a.to.row + 1).min(ROWS - 1));
            while a.from.column > 0 && self.has_any(Area { from: At::new(t, a.from.column - 1), to: At::new(b, a.from.column - 1) }) {
                a.from.column -= 1;
            }
            while a.to.column + 1 < COLUMNS && self.has_any(Area { from: At::new(t, a.to.column + 1), to: At::new(b, a.to.column + 1) }) {
                a.to.column += 1;
            }
            if a == was {
                return a;
            }
        }
    }

    /// Where a jump goes from here: to the last full cell before a gap, or over the gap to the next full one, or to the end of the sheet.
    pub fn jump(&self, from: At, rows: i64, columns: i64) -> At {
        let next = |a: At| {
            let row = u32::try_from(i64::from(a.row) + rows).ok().filter(|r| *r < ROWS)?;
            let column = u32::try_from(i64::from(a.column) + columns).ok().filter(|c| *c < COLUMNS)?;
            Some(At::new(row, column))
        };
        let Some(mut at) = next(from) else { return from };
        if self.is_full(from) && self.is_full(at) {
            while let Some(n) = next(at).filter(|n| self.is_full(*n)) {
                at = n;
            }
            return at;
        }
        // Over the gap. Rows that are not there at all are skipped at once.
        let found = match (rows, columns) {
            (1.., _) => self.rows.range(at.row..).map(|r| At::new(*r.0, at.column)).find(|a| self.is_full(*a)),
            (..=-1, _) => self.rows.range(..=at.row).rev().map(|r| At::new(*r.0, at.column)).find(|a| self.is_full(*a)),
            (_, 1..) => (at.column..=self.rows.get(&at.row).and_then(|r| r.cells.last()).map_or(0, |c| c.0))
                .map(|c| At::new(at.row, c))
                .find(|a| self.is_full(*a)),
            _ => (0..=at.column).rev().map(|c| At::new(at.row, c)).find(|a| self.is_full(*a)),
        };
        found.unwrap_or(match (rows, columns) {
            (1.., _) => At::new(ROWS - 1, at.column),
            (..=-1, _) => At::new(0, at.column),
            (_, 1..) => At::new(at.row, COLUMNS - 1),
            _ => At::new(at.row, 0),
        })
    }

    /// The row of headings of a block, if it has one: words only, over something that is not words only.
    pub fn heading_row(&self, block: Area) -> Option<u32> {
        let texts = |r: u32| {
            let (mut texts, mut others) = (0, 0);
            for c in block.from.column..=block.to.column {
                match self.cell(At::new(r, c)).map(|c| (&c.value, &c.what)) {
                    Some((Value::Text(_), What::Plain)) => texts += 1,
                    Some((Value::Empty, What::Plain)) | None => {}
                    _ => others += 1,
                }
            }
            (texts, others)
        };
        // A name may stand over the whole of it, alone in its row or two.
        let wide = block.columns();
        (block.from.row..=block.to.row.min(block.from.row + 4)).find(|r| {
            let (t, o) = texts(*r);
            let below = (*r < block.to.row).then(|| texts(r + 1));
            o == 0
                && t * 2 > wide
                && (wide == 1 || t > 1)
                && below.is_some_and(|(bt, bo)| {
                    bo > 0 || bt > 0 && self.rows.get(r).is_some_and(|_| (*r + 1..=block.to.row).take(20).any(|x| texts(x).1 > 0))
                })
        })
    }

    /// The heading over a cell.
    pub fn heading_of(&self, at: At) -> Option<Arc<str>> {
        let row = self.heading_row(self.block(at)).filter(|r| *r < at.row)?;
        match &self.cell(At::new(row, at.column))?.value {
            Value::Text(t) if !t.trim().is_empty() => Some(t.clone()),
            _ => None,
        }
    }

    /// What a row is called: the words it begins with, as `合計` or the name of a person. Only for rows with numbers in them.
    pub fn label_of(&self, at: At) -> Option<Arc<str>> {
        let row = self.rows.get(&at.row)?;
        let first = row.cells.iter().take_while(|c| c.0 < at.column).find(|c| !c.1.value.is_empty())?;
        match (&first.1.value, &first.1.what) {
            (Value::Text(t), What::Plain) if !t.trim().is_empty() && t.chars().count() < 24 => Some(t.clone()),
            _ => None,
        }
    }
}

impl Book {
    pub fn sum_of(&self, sheet: u32, areas: &[Area]) -> Sum {
        let mut s = Sum { least: f64::INFINITY, most: f64::NEG_INFINITY, ..Sum::default() };
        let Some(rows) = self.sheet(sheet).map(|s| &s.rows) else { return s };
        let mut days: std::collections::HashMap<u32, bool> = std::collections::HashMap::new();
        for a in areas {
            self.each_in(sheet, *a, |at, v| {
                // What a filter hides is not meant.
                if rows.get(&at.row).is_some_and(|r| r.filtered) {
                    return;
                }
                s.full += 1;
                let style = || self.cell((sheet, at)).map_or(0, |c| c.style);
                let mut is_day = || {
                    *days.entry(style()).or_insert_with_key(|i| self.style_of(*i).format.as_ref().is_some_and(|f| crate::Format::read(f).is_moment()))
                };
                // A sum of cells that are chosen too would count them twice.
                let is_sum = || {
                    self.formula((sheet, at)).is_some_and(|f| {
                        f.places.iter().any(|(_, n)| {
                            !n.one && n.sheet.is_none() && !n.area.is_one() && areas.iter().any(|a| a.has(n.area.from) && a.has(n.area.to))
                        })
                    })
                };
                // Days are not added up.
                if let Value::Number(n) = v
                    && !is_day()
                    && !is_sum()
                {
                    s.numbers += 1;
                    s.sum += n;
                    (s.least, s.most) = (s.least.min(*n), s.most.max(*n));
                }
            });
        }
        s
    }

    /// A formula in pieces, with the headings of what it looks at.
    pub fn in_words(&self, id: Id) -> Option<Vec<Said>> {
        let f = self.formula(id)?;
        let mut made = vec![];
        let mut done = 0;
        let mut any = false;
        for (range, n) in &f.places {
            let sheet = n.sheet.as_ref().map_or(Some(id.0), |s| self.sheet_by_name(s)).and_then(|s| self.sheet(s));
            let heading = sheet.filter(|_| n.area.columns() == 1).and_then(|s| {
                let whole_column = n.area.rows() == ROWS;
                let at = if whole_column {
                    s.rows.keys().copied().find(|r| s.is_full(At::new(r + 1, n.area.from.column))).map(|r| At::new(r + 1, n.area.from.column))?
                } else {
                    n.area.from
                };
                let own = s.heading_of(at);
                // One that begins at the heading itself.
                own.or_else(|| (!n.one).then(|| s.heading_of(At::new(at.row + 1, at.column))).flatten())
            });
            // A cell of another row, or one that stays when the formula is copied, is not what the column is called.
            let same_row = n.one && n.area.from.row == id.1.row && !n.fixed[0] && n.sheet.is_none();
            let heading = heading.filter(|_| same_row || n.area.rows() > 1);
            let label = || sheet.filter(|_| n.one && !same_row).and_then(|s| s.label_of(n.area.from));
            let heading = heading.or_else(label);
            any |= heading.is_some();
            made.push(Said { heading: None, text: f.text[done..range.start].to_owned(), whole: false });
            made.push(Said { heading, text: f.text[range.clone()].to_owned(), whole: !n.one });
            done = range.end;
        }
        made.push(Said { heading: None, text: f.text[done..].to_owned(), whole: false });
        made.retain(|s| !s.text.is_empty());
        any.then_some(made)
    }

    /// The cells under a heading of this name, nearest to a cell: where the heading is, and how far down its column goes.
    fn under(&self, name: &str, id: Id) -> Option<(At, u32)> {
        let s = self.sheet(id.0)?;
        let mut best: Option<(u64, At)> = None;
        for (r, row) in &s.rows {
            for (c, cell) in &row.cells {
                if matches!(&cell.value, Value::Text(t) if t.trim() == name) && s.is_full(At::new(r + 1, *c)) {
                    // One that is a heading comes before any other words.
                    let other = u64::from(s.heading_of(At::new(r + 1, *c)).is_none_or(|t| t.trim() != name)) << 40;
                    let far = other + u64::from(r.abs_diff(id.1.row)) + 4 * u64::from(c.abs_diff(id.1.column));
                    if best.is_none_or(|b| far < b.0) {
                        best = Some((far, At::new(*r, *c)));
                    }
                }
            }
        }
        let at = best?.1;
        let mut last = at.row + 1;
        // Where the cells themselves are added up, the column has ended.
        let is_sum = |r: u32| {
            matches!(&s.cell(At::new(r, at.column)).map(|c| &c.what), Some(What::Formula(w)) if w.formula.places.iter().any(|(_, n)| {
                n.sheet.is_none() && !n.one && n.area.rows() > 1 && n.area.from.column <= at.column && at.column <= n.area.to.column && n.area.to.row < r && n.area.to.row + 3 > r
            }))
        };
        while last + 1 < ROWS && !is_sum(last + 1) && (last + 1, at.column) != (id.1.row, id.1.column) && s.is_full(At::new(last + 1, at.column)) {
            last += 1;
        }
        Some((at, last))
    }

    /// The number in the row that begins with these words, nearest to a cell: that in its own column, or else the last.
    fn beside(&self, name: &str, id: Id) -> Option<At> {
        let s = self.sheet(id.0)?;
        let mut found: Vec<At> = vec![];
        for (r, row) in s.rows.iter().filter(|r| *r.0 != id.1.row) {
            if !matches!(row.cells.iter().find(|c| !c.1.value.is_empty()), Some((_, c)) if matches!(&c.value, Value::Text(t) if t.trim() == name)) {
                continue;
            }
            let numbers = || row.cells.iter().filter(|c| matches!(c.1.value, Value::Number(_)));
            if let Some(c) = numbers().find(|c| c.0 == id.1.column).or_else(|| numbers().next_back()) {
                found.push(At::new(*r, c.0));
            }
        }
        found.into_iter().min_by_key(|a| a.row.abs_diff(id.1.row))
    }

    /// A formula in which somebody has named columns by their headings, as `數量*單價`, with the cells that are meant.
    pub fn from_words(&self, text: &str, id: Id) -> Option<String> {
        let s = self.sheet(id.0)?;
        let mut names: Vec<Arc<str>> = vec![];
        for row in s.rows.values().take(200) {
            names.extend(
                row.cells.iter().filter_map(|c| if let (Value::Text(t), What::Plain) = (&c.1.value, &c.1.what) { Some(t.clone()) } else { None }),
            );
        }
        names.retain(|n| {
            let n = n.trim();
            !n.is_empty()
                && n.chars().count() < 30
                && n.chars().any(char::is_alphabetic)
                && self.name(id.0, n).is_none()
                && text.contains(n)
                && !text.contains(&format!("\"{n}\""))
        });
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        names.dedup();
        if names.is_empty() {
            return None;
        }
        let is_letter = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
        let mut made = String::new();
        let mut at = 0;
        let mut quoted = None;
        // The functions that are open here, for one that adds up wants all of a column.
        let mut open: Vec<bool> = vec![];
        let mut word = String::new();
        let mut any = false;
        while let Some(c) = text[at..].chars().next() {
            if let Some(q) = quoted {
                if c == q {
                    quoted = None;
                }
            } else if c == '"' || c == '\'' {
                quoted = Some(c);
            } else {
                let starts = made.chars().next_back().is_none_or(|b| !is_letter(b));
                let found = names.iter().map(|n| n.trim()).find(|n| {
                    let after = &text[at..];
                    after.starts_with(n) && {
                        let next = after[n.len()..].chars().next();
                        // Chinese is written without gaps, so a heading ends where another begins only at a sign.
                        next.is_none_or(|c| !is_letter(c) && !matches!(c, '(' | '!'))
                    }
                });
                // A row may be what is meant, as with `合計`.
                let is_head = |n: &str| self.under(n, id).filter(|(h, _)| s.heading_of(At::new(h.row + 1, h.column)).is_some_and(|t| t.trim() == n));
                if let Some(n) = found.filter(|n| starts && is_head(n).is_none())
                    && let Some(to) = self.beside(n, id)
                {
                    made.push_str(&format!("${}${}", crate::place::letters(to.column), to.row + 1));
                    any = true;
                    at += n.len();
                    word.clear();
                    continue;
                }
                if let Some(n) = found.filter(|_| starts)
                    && let Some((head, last)) = self.under(n, id)
                {
                    let inside = id.1.row > head.row && id.1.row <= last && id.1.column != head.column;
                    let adds = open.iter().any(|o| *o);
                    let column = crate::place::letters(head.column);
                    if inside && !adds {
                        made.push_str(&format!("{column}{}", id.1.row + 1));
                    } else if inside {
                        made.push_str(&format!("{column}${}:{column}${}", head.row + 2, last + 1));
                    } else {
                        made.push_str(&format!("{column}{}:{column}{}", head.row + 2, last + 1));
                    }
                    any = true;
                    at += n.len();
                    word.clear();
                    continue;
                }
                match c {
                    '(' => {
                        let adds = [
                            "SUM", "AVERAGE", "COUNT", "MAX", "MIN", "MEDIAN", "STDEV", "VAR", "RANK", "LOOKUP", "MATCH", "PRODUCT", "LARGE",
                            "SMALL", "FILTER", "SORT", "UNIQUE", "PERCENT", "QUARTILE", "SUBTOTAL", "INDEX",
                        ];
                        open.push(adds.iter().any(|a| word.to_uppercase().contains(a)));
                        word.clear();
                    }
                    ')' => {
                        open.pop();
                    }
                    c if is_letter(c) => word.push(c),
                    _ => word.clear(),
                }
            }
            made.push(c);
            at += c.len_utf8();
        }
        any.then_some(made)
    }

    /// The formulas that belong into a row somebody has begun to fill under a block: those that the two rows above have alike.
    pub fn follow(&self, id: Id) -> Vec<(At, Formula)> {
        let Some(s) = self.sheet(id.0) else { return vec![] };
        let at = id.1;
        if at.row < 2 {
            return vec![];
        }
        let block = s.block(At::new(at.row - 1, at.column));
        let mut made = vec![];
        for c in block.from.column..=block.to.column {
            let here = At::new(at.row, c);
            if c == at.column || s.is_full(here) {
                continue;
            }
            let formula = |row: u32| match &s.cell(At::new(row, c))?.what {
                What::Formula(w) if w.fixed.is_none() && w.fills == (1, 1) => Some(&w.formula),
                _ => None,
            };
            let (Some(one), Some(two)) = (formula(at.row - 1), formula(at.row - 2)) else { continue };
            if two.moved(1, 0).text == one.text {
                made.push((here, one.moved(1, 0)));
            }
        }
        made
    }

    /// Goes on with cells: numbers that grow go on growing, days and months follow each other, everything else is copied.
    pub fn go_on(&mut self, sheet: u32, from: Area, to: Area) -> Vec<Id> {
        let mut all = vec![];
        let down = to.columns() == from.columns();
        let (lines, long) = if down { (from.columns(), from.rows()) } else { (from.rows(), from.columns()) };
        let back = if down { to.from.row < from.from.row } else { to.from.column < from.from.column };
        let cell = |line: u32, i: i64| {
            let (r, c) = if down {
                (i64::from(from.from.row) + i, i64::from(from.from.column + line))
            } else {
                (i64::from(from.from.row + line), i64::from(from.from.column) + i)
            };
            Some(At::new(u32::try_from(r).ok()?, u32::try_from(c).ok()?))
        };
        let count = if down { to.rows() } else { to.columns() } - long;
        for line in 0..lines {
            let had: Vec<Cell> =
                (0..long).map(|i| cell(line, i64::from(i)).and_then(|a| self.sheet(sheet)?.cell(a).cloned()).unwrap_or_default()).collect();
            let looks: Vec<bool> =
                had.iter().map(|c| self.style_of(c.style).format.as_ref().is_some_and(|f| crate::Format::read(f).is_moment())).collect();
            let next = Series::of(&had, looks.iter().all(|l| *l));
            for k in 0..count {
                let i = if back { -1 - i64::from(k) } else { i64::from(long + k) };
                let Some(at) = cell(line, i) else { continue };
                // Nothing is written where a filter hides it.
                if self.is_filtered(sheet, at.row) {
                    continue;
                }
                let n = i.rem_euclid(i64::from(long)) as usize;
                let mut new = had[n].clone();
                let by = i - n as i64;
                match &new.what {
                    What::Formula(w) => {
                        let formula = if down { w.formula.moved(by, 0) } else { w.formula.moved(0, by) };
                        new.what = What::Formula(crate::book::Worked { fills: (1, 1), formula, ..(**w).clone() }.into());
                    }
                    _ => {
                        new.what = What::Plain;
                        new.value = next.at(i, &new.value);
                    }
                }
                self.set((sheet, at), new);
                all.push((sheet, at));
            }
        }
        all
    }
}

/// How some values go on.
enum Series {
    Same,
    /// From the first, by so much each.
    Grows(f64, f64),
    /// Months of a day in a month.
    Months(i64, i64),
    /// 「第1季」, `Q1`, 星期一: what stands before, where it begins, by how much, and what comes after. With names, one of these.
    Words(String, i64, i64, String, usize),
    Named(&'static [&'static str], i64, i64),
}

const NAMES: [&[&str]; 11] = [
    &["一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"],
    &["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"],
    &["週一", "週二", "週三", "週四", "週五", "週六", "週日"],
    &["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
    &["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"],
    &["第一季", "第二季", "第三季", "第四季"],
    &["一", "二", "三", "四", "五", "六", "七", "八", "九", "十"],
    &["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    &["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    &["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
];

/// The number at the end of some words, or at their beginning: what is before it, itself, and what comes after.
fn numbered(t: &str) -> Option<(String, i64, String, usize)> {
    let end = t.rfind(|c: char| c.is_ascii_digit())? + 1;
    let from = t[..end].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
    let digits = &t[from..end];
    let long = if digits.starts_with('0') { digits.len() } else { 0 };
    Some((t[..from].to_owned(), digits.parse().ok()?, t[end..].to_owned(), long))
}

impl Series {
    fn of(had: &[Cell], days: bool) -> Self {
        let numbers: Option<Vec<f64>> =
            had.iter().map(|c| if let (Value::Number(n), What::Plain) = (&c.value, &c.what) { Some(*n) } else { None }).collect();
        if let Some(n) = numbers {
            if let [one] = n[..] {
                return if days { Series::Grows(one, 1.) } else { Series::Same };
            }
            if days {
                let of = |n: f64| crate::date::date(n.floor() as i64);
                let months: Vec<(i64, i64)> = n.iter().map(|n| of(*n)).map(|(y, m, d)| (y * 12 + i64::from(m), i64::from(d))).collect();
                let step = months[1].0 - months[0].0;
                if step != 0 && months.windows(2).all(|w| w[1].0 - w[0].0 == step && w[1].1 == w[0].1) {
                    return Series::Months(months[0].0 * 100 + months[0].1, step);
                }
            }
            let step = n[1] - n[0];
            if n.windows(2).all(|w| (w[1] - w[0] - step).abs() < 1e-9 * step.abs().max(1.)) {
                return Series::Grows(n[0], step);
            }
            return Series::Same;
        }
        let texts: Option<Vec<&str>> =
            had.iter().map(|c| if let (Value::Text(t), What::Plain) = (&c.value, &c.what) { Some(&**t) } else { None }).collect();
        let Some(t) = texts else { return Series::Same };
        for names in NAMES {
            let at: Option<Vec<i64>> = t.iter().map(|t| names.iter().position(|n| n == t).map(|i| i as i64)).collect();
            if let Some(at) = at {
                let step = if at.len() > 1 { (at[1] - at[0]).rem_euclid(names.len() as i64) } else { 1 };
                return Series::Named(names, at[0], step.max(1));
            }
        }
        let all: Option<Vec<_>> = t.iter().map(|t| numbered(t)).collect();
        match all {
            Some(all) if all.iter().all(|a| (&a.0, &a.2) == (&all[0].0, &all[0].2)) => {
                let step = if all.len() > 1 { all[1].1 - all[0].1 } else { 1 };
                let (before, first, after, long) = all[0].clone();
                Series::Words(before, first, step, after, long)
            }
            _ => Series::Same,
        }
    }

    fn at(&self, i: i64, was: &Value) -> Value {
        match self {
            Series::Same => was.clone(),
            Series::Grows(first, step) => {
                // 0.1 and 0.2 go on with 0.3 and not with 0.30000000000000004.
                let n = first + step * i as f64;
                crate::format::general(n, 15).parse::<f64>().unwrap_or(n).into()
            }
            Series::Months(first, step) => {
                let (months, day) = (first / 100 + step * i - 1, first % 100);
                let (y, m) = (months.div_euclid(12), months.rem_euclid(12) + 1);
                let last = i64::from(crate::date::days_in(y, m as u32));
                Value::Number(crate::date::serial(y, m, day.min(last)) as f64)
            }
            Series::Words(before, first, step, after, long) => {
                let n = first + step * i;
                if n < 0 { was.clone() } else { Value::Text(format!("{before}{n:0>long$}{after}", long = *long).into()) }
            }
            Series::Named(names, first, step) => Value::Text(names[(first + step * i).rem_euclid(names.len() as i64) as usize].into()),
        }
    }
}
