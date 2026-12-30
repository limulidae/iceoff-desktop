//! What is likely wrong with a cell, and what would put it right. Better too little than too much: a warning that is wrong teaches nobody.

use std::sync::Arc;

use crate::book::{Book, Cell, Id, What};
use crate::formula::{Expr, Formula, Sign};
use crate::place::{Area, At};
use crate::reckon::{all_functions, functions};
use crate::value::{Fault, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Worry {
    /// It cannot be reckoned: where it begins, if that is another cell, and the word nobody knows with the one that may be meant.
    Fault { fault: Fault, from: Option<Id>, odd: Option<(Arc<str>, Option<&'static str>)>, words: Option<Id> },
    /// A number that is kept as words among numbers, and how many there are of these.
    Words(u32),
    /// The cells around it all have this formula, and this one has another.
    Unlike(Formula),
    /// The same, but this one has just a number.
    Typed(Formula),
    /// It is none of what the cell is chosen from, and this may be meant.
    Unlisted(Option<Arc<str>>),
    /// It adds up cells, but not these that go on right after them.
    Short(Area, Formula),
}

/// The names of functions in a formula that nobody knows.
fn odd(book: &Book, sheet: u32, e: &Expr) -> Option<Arc<str>> {
    match e {
        Expr::Minus(a) | Expr::Percent(a) | Expr::One(a) => odd(book, sheet, a),
        Expr::Two(_, a, b) | Expr::Span(a, b) => odd(book, sheet, a).or_else(|| odd(book, sheet, b)),
        Expr::Call(name, given) => {
            let known = matches!(&**name, "LET" | "LAMBDA") || functions().contains_key(&**name) || book.name(sheet, name).is_some();
            if known { given.iter().find_map(|g| odd(book, sheet, g)) } else { Some(name.clone()) }
        }
        Expr::Name(n) if book.name(sheet, n).is_none() => Some(n.clone()),
        _ => None,
    }
}

/// How many letters are to be changed to get from one word to the other.
pub fn far(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let new = (before + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            before = row[j + 1];
            row[j + 1] = new;
        }
    }
    row[b.len()]
}

fn like(name: &str) -> Option<&'static str> {
    let name = name.to_uppercase();
    let near = all_functions().iter().map(|f| (far(&name, f), *f)).min()?;
    (near.0 <= 2 && near.0 * 3 <= name.chars().count()).then_some(near.1)
}

/// Whether some words are a number somebody would want to reckon with. What begins with a nought, or is very long, is the name of something.
fn is_number(t: &str) -> bool {
    let t = t.trim();
    let digits = t.chars().filter(char::is_ascii_digit).count();
    let named = t.starts_with('0') && digits > 1 && !t.starts_with("0.");
    digits > 0 && digits < 12 && !named && matches!(crate::typed::read(t, 2000).value, Value::Number(_)) && !t.contains(['/', ':', '年', '月'])
}

impl Book {
    fn own(&self, sheet: u32, at: Option<At>) -> Option<&Formula> {
        match &self.cell((sheet, at?))?.what {
            What::Formula(w) if w.fixed.is_none() && w.fills == (1, 1) => Some(&w.formula),
            _ => None,
        }
    }

    pub fn worry(&self, id: Id) -> Option<Worry> {
        let cell = self.cell(id)?;
        let (sheet, at) = id;
        if let (What::Plain, Some(near)) = (&cell.what, self.unlisted(id)) {
            return Some(Worry::Unlisted(near));
        }
        match (&cell.value, &cell.what) {
            (Value::Fault(f), What::Formula(_) | What::Filled(_)) => Some(self.fault(id, *f)),
            (Value::Text(t), What::Plain) if is_number(t) => {
                // As far as there is something in the column.
                let run = self.run(id);
                let is = |r: u32, what: fn(&Value) -> bool| what(self.see((sheet, At::new(r, at.column))));
                let numbers = (run.0..=run.1).any(|r| is(r, |v| matches!(v, Value::Number(_))));
                let words = (run.0..=run.1).filter(|r| is(*r, |v| matches!(v, Value::Text(t) if is_number(t)))).count();
                numbers.then_some(Worry::Words(words as u32))
            }
            (Value::Number(_), What::Plain) => self.others(id).map(Worry::Typed),
            (_, What::Formula(w)) if w.fixed.is_none() => {
                let short = self.short(id, &w.formula);
                short.or_else(|| self.others(id).filter(|o| o.text != w.formula.text).map(Worry::Unlike))
            }
            _ => None,
        }
    }

    /// The first and last row of what is filled around a cell.
    fn run(&self, (sheet, at): Id) -> (u32, u32) {
        let full = |r: u32| !self.see((sheet, At::new(r, at.column))).is_empty();
        let mut from = at.row;
        while from > 0 && at.row - from < 2000 && full(from - 1) {
            from -= 1;
        }
        let mut to = at.row;
        while to - at.row < 2000 && full(to + 1) {
            to += 1;
        }
        (from, to)
    }

    /// The formula a cell would have if it were like both above and below it, or both beside it, if those are alike.
    fn others(&self, (sheet, at): Id) -> Option<Formula> {
        let pair = |a: Option<At>, b: Option<At>, rows: i64, columns: i64| {
            let (a, b) = (self.own(sheet, a)?, self.own(sheet, b)?);
            // One without places is no pattern.
            let mine = a.moved(rows, columns);
            (!a.places.is_empty() && mine.moved(rows, columns).text == b.text).then_some(mine)
        };
        let up = at.row.checked_sub(1).map(|r| At::new(r, at.column));
        let left = at.column.checked_sub(1).map(|c| At::new(at.row, c));
        pair(up, Some(At::new(at.row + 1, at.column)), 1, 0).or_else(|| pair(left, Some(At::new(at.row, at.column + 1)), 0, 1))
    }

    /// Whether a sum right under its column leaves the last of it out.
    fn short(&self, (sheet, at): Id, f: &Formula) -> Option<Worry> {
        let Expr::Call(name, given) = &f.expr else { return None };
        let [Expr::Place(n)] = &given[..] else { return None };
        let adds = matches!(&**name, "SUM" | "AVERAGE" | "COUNT" | "COUNTA" | "MAX" | "MIN");
        let a = n.area;
        if !adds || n.one || n.sheet.is_some() || a.columns() != 1 || a.from.column != at.column || a.to.row >= at.row || a.rows() < 2 {
            return None;
        }
        let rest = Area { from: At::new(a.to.row + 1, at.column), to: At::new(at.row.checked_sub(1)?, at.column) };
        if a.to.row + 1 >= at.row || rest.rows() > 200 {
            return None;
        }
        let kind = |at: At| self.own(sheet, Some(at)).is_some();
        let last = kind(a.to);
        if !rest.cells().all(|c| matches!(self.see((sheet, c)), Value::Number(_)) && kind(c) == last) {
            return None;
        }
        let whole = Area { from: a.from, to: rest.to };
        let new = f.with(|n| Some(crate::formula::Named { area: whole, ..n.clone() }))?;
        Some(Worry::Short(rest, new))
    }

    fn fault(&self, id: Id, fault: Fault) -> Worry {
        // Where it begins
        let mut from = id;
        for _ in 0..100 {
            let next = self.looks_at(from).into_iter().find(|i| *i != from && matches!(self.see(*i), Value::Fault(f) if *f == fault));
            match next {
                Some(n) if n != id => from = n,
                _ => break,
            }
        }
        let formula = self.formula(from);
        let odd = formula.filter(|_| fault == Fault::Name).and_then(|f| odd(self, from.0, &f.expr));
        let words = (fault == Fault::Value).then(|| self.looks_at(from).into_iter().find(|i| matches!(self.see(*i), Value::Text(_)))).flatten();
        Worry::Fault { fault, from: (from != id).then_some(from), odd: odd.map(|o| (o.clone(), like(&o))), words }
    }

    /// The cells a formula names, as far as there is something in them.
    fn looks_at(&self, id: Id) -> Vec<Id> {
        let Some(f) = self.formula(id) else {
            let filled = self.cell(id).and_then(|c| if let What::Filled(from) = &c.what { Some((id.0, *from)) } else { None });
            return filled.into_iter().collect();
        };
        let mut all = vec![];
        for (_, n) in &f.places {
            let Some(s) = n.sheet.as_ref().map_or(Some(id.0), |s| self.sheet_by_name(s)) else { continue };
            if all.len() < 5000 {
                self.each_in(s, n.area, |at, v| {
                    if !v.is_empty() {
                        all.push((s, at));
                    }
                });
            }
        }
        all
    }

    /// Does what would put it right, if that is known.
    pub fn mend(&mut self, id: Id) -> Vec<Id> {
        let Some(worry) = self.worry(id) else { return vec![] };
        let text = |b: &Self, id: Id| b.formula(id).map(|f| f.text.to_string()).unwrap_or_default();
        let new = match worry {
            Worry::Words(_) => {
                let (from, to) = self.run(id);
                let all: Vec<Id> = (from..=to).map(|r| (id.0, At::new(r, id.1.column))).collect();
                let all: Vec<Id> = all.into_iter().filter(|i| matches!(self.see(*i), Value::Text(t) if is_number(t))).collect();
                for i in &all {
                    let Value::Text(t) = self.value(*i) else { continue };
                    let style = self.style_at(*i).clone();
                    if style.format.as_deref() == Some("@") {
                        let s = self.style(crate::Style { format: None, same: false, ..style });
                        self.set(*i, Cell { style: s, ..self.cell(*i).cloned().unwrap_or_default() });
                    }
                    self.put(*i, t.trim());
                }
                return all;
            }
            Worry::Unlisted(near) => {
                match near {
                    Some(near) => self.put(id, &near),
                    None => return vec![],
                }
                return vec![id];
            }
            Worry::Unlike(f) | Worry::Typed(f) | Worry::Short(_, f) => (id, f.text.to_string()),
            Worry::Fault { fault, from, odd, .. } => {
                let at = from.unwrap_or(id);
                let was = text(self, at);
                match (fault, odd) {
                    (Fault::Name, Some((odd, Some(like)))) => {
                        let Some(i) = was.to_uppercase().find(&odd.to_uppercase()).filter(|i| was.is_char_boundary(*i)) else { return vec![] };
                        (at, format!("{}{like}{}", &was[..i], was.get(i + odd.len()..).unwrap_or_default()))
                    }
                    (Fault::Div0, _) => (at, format!("IFERROR({was},\"\")")),
                    (Fault::Na, _) => (at, format!("IFNA({was},\"\")")),
                    _ => return vec![],
                }
            }
        };
        self.put(new.0, &format!("={}", new.1));
        vec![new.0]
    }

    /// Whether `mend` would do anything.
    pub fn is_mendable(&self, worry: &Worry) -> bool {
        match worry {
            Worry::Fault { fault, odd, .. } => matches!(fault, Fault::Div0 | Fault::Na) || matches!(odd, Some((_, Some(_)))),
            Worry::Unlisted(near) => near.is_some(),
            _ => true,
        }
    }

    /// The pattern a result is best shown with, after those of the cells it is made from. Nothing if these do not say.
    pub fn format_from(&self, id: Id) -> Option<Arc<str>> {
        fn keeps(e: &Expr) -> bool {
            match e {
                Expr::Place(_) | Expr::Is(_) => true,
                Expr::Minus(a) | Expr::One(a) => keeps(a),
                Expr::Two(Sign::Plus | Sign::Minus | Sign::Times, a, b) => keeps(a) && keeps(b),
                Expr::Call(n, g) => {
                    matches!(&**n, "SUM" | "MAX" | "MIN" | "AVERAGE" | "ROUND" | "ABS" | "LARGE" | "SMALL" | "SUMIF" | "SUMIFS" | "SUBTOTAL")
                        && g.iter().all(keeps)
                }
                _ => false,
            }
        }
        // A part of a sum it is in itself is a share.
        if let Some(Formula { expr: Expr::Two(Sign::Over, a, b), .. }) = self.formula(id)
            && let (Expr::Place(a), Expr::Place(b)) = (&**a, &**b)
            && b.sheet.is_none()
            && let Some(sum) = self.formula((id.0, b.area.from))
            && sum.places.iter().any(|(_, n)| !n.one && n.sheet.is_none() && n.area.has(a.area.from))
        {
            return Some("0.0%".into());
        }
        let f = self.formula(id).filter(|f| keeps(&f.expr))?;
        let mut found: Option<Arc<str>> = None;
        for (_, n) in &f.places {
            let sheet = n.sheet.as_ref().map_or(Some(id.0), |s| self.sheet_by_name(s))?;
            let mut first = None;
            self.each_in(sheet, n.area, |at, v| {
                if first.is_none() && matches!(v, Value::Number(_)) {
                    first = Some(self.style_at((sheet, at)).format.clone());
                }
            });
            match first? {
                None => {}
                Some(f) if found.as_ref().is_none_or(|o| *o == f) => found = Some(f),
                // Two that say different things say nothing.
                Some(_) => return None,
            }
        }
        // Days less days are no day, and percent of something no percent.
        let is_alone = matches!(&f.expr, Expr::Place(_)) || matches!(&f.expr, Expr::Call(n, _) if matches!(&**n, "MAX" | "MIN"));
        found.filter(|f| {
            let format = crate::Format::read(f);
            is_alone || !format.is_moment() && !format.is_percent()
        })
    }

    /// The words over columns and before rows of a sheet, by which a formula may call them, the nearest to a cell first.
    pub fn headings(&self, id: Id) -> Vec<(At, Arc<str>)> {
        let Some(s) = self.sheet(id.0) else { return vec![] };
        let mut made: Vec<(At, Arc<str>)> = vec![];
        for (r, row) in s.rows.iter().take(300) {
            for (c, cell) in &row.cells {
                let at = At::new(*r, *c);
                let below = |n: u32| self.see((id.0, At::new(r + n, *c)));
                if let (Value::Text(t), What::Plain) = (&cell.value, &cell.what)
                    && t.chars().count() < 30
                    && matches!(below(1), Value::Number(_))
                    && !matches!(below(2), Value::Empty)
                    && !made.iter().any(|m| m.1.trim() == t.trim())
                {
                    made.push((at, t.clone()));
                }
            }
        }
        // Rows with a number of their own, as sums are.
        for (r, _) in s.rows.iter().take(300) {
            let is_own = |c: u32| matches!(self.formula((id.0, At::new(*r, c))), Some(f) if f.places.iter().any(|(_, n)| n.area.from.row != *r));
            let last = s.rows.get(r).and_then(|x| x.cells.iter().rfind(|c| matches!(c.1.value, Value::Number(_)))).map(|c| c.0);
            if let Some(c) = last.filter(|c| is_own(*c))
                && let Some(t) = s.label_of(At::new(*r, c))
                && !made.iter().any(|m| m.1.trim() == t.trim())
            {
                made.push((At::new(*r, c), t));
            }
        }
        made.sort_by_key(|(at, _)| at.row.abs_diff(id.1.row) + 4 * at.column.abs_diff(id.1.column));
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(cells: &[(&str, &str)]) -> Book {
        let mut b = Book::new("a");
        for (at, text) in cells {
            b.type_in((0, crate::at(at).unwrap()), text);
        }
        b
    }

    fn at(a: &str) -> Id {
        (0, crate::at(a).unwrap())
    }

    #[test]
    fn a_cell_unlike_those_around_it_is_told() {
        let mut b = book(&[
            ("A1", "2"),
            ("A2", "3"),
            ("A3", "4"),
            ("A4", "5"),
            ("B1", "=A1*2"),
            ("B2", "=A2*2"),
            ("B3", "99"),
            ("B4", "=A4*2"),
            ("B5", "=SUM(B1:B4)"),
            ("C1", "=A1*2"),
            ("C2", "=A2*3"),
            ("C3", "=A3*2"),
        ]);
        assert!(matches!(b.worry(at("B3")), Some(Worry::Typed(f)) if &*f.text == "A3*2"));
        assert!(matches!(b.worry(at("C2")), Some(Worry::Unlike(f)) if &*f.text == "A2*2"));
        assert_eq!((b.worry(at("B5")), b.worry(at("B1")), b.worry(at("A2"))), (None, None, None));
        b.step(|b| b.mend(at("B3")));
        assert_eq!(*b.see(at("B3")), Value::Number(8.));
        assert_eq!(b.worry(at("B3")), None);
    }

    #[test]
    fn a_sum_that_leaves_the_last_out_is_told() {
        let mut b = book(&[("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "=SUM(A1:A2)"), ("A5", "=ROUND(A4*5%,0)")]);
        assert!(matches!(b.worry(at("A4")), Some(Worry::Short(a, f)) if a.to_string() == "A3" && &*f.text == "SUM(A1:A3)"));
        b.step(|b| b.mend(at("A4")));
        assert_eq!((b.worry(at("A4")), b.see(at("A4")).clone()), (None, Value::Number(6.)));
    }

    #[test]
    fn numbers_kept_as_words_are_told() {
        let mut b = book(&[("A1", "數量"), ("A2", "'12"), ("A3", "5"), ("A4", "'1,200"), ("B1", "電話"), ("B2", "'0912345678"), ("B3", "7")]);
        assert_eq!((b.worry(at("A2")), b.worry(at("A1")), b.worry(at("B2"))), (Some(Worry::Words(2)), None, None));
        b.step(|b| b.mend(at("A2")));
        assert_eq!((b.see(at("A2")).clone(), b.see(at("A4")).clone()), (Value::Number(12.), Value::Number(1200.)));
    }

    #[test]
    fn what_cannot_be_reckoned_says_why() {
        let mut b = book(&[("A1", "=1/0"), ("A2", "=A1+1"), ("A3", "=SUMM(B1:B2)"), ("B1", "三箱"), ("A4", "=B1*2"), ("A5", "=ROUND(\"a\",2)")]);
        assert!(matches!(b.worry(at("A2")), Some(Worry::Fault { fault: Fault::Div0, from: Some(f), .. }) if f == at("A1")));
        assert!(matches!(b.worry(at("A3")), Some(Worry::Fault { odd: Some((o, Some("SUM"))), .. }) if &*o == "SUMM"));
        assert!(matches!(b.worry(at("A4")), Some(Worry::Fault { words: Some(w), .. }) if w == at("B1")));
        b.step(|b| b.mend(at("A3")));
        b.step(|b| b.mend(at("A2")));
        assert_eq!((b.see(at("A3")).clone(), b.formula(at("A1")).unwrap().text.to_string()), (Value::Number(0.), "IFERROR(1/0,\"\")".into()));
    }

    #[test]
    fn a_result_looks_like_what_it_is_made_from() {
        let b = book(&[
            ("A1", "$1,200"),
            ("A2", "$80"),
            ("B1", "2026/1/5"),
            ("B2", "2026/1/9"),
            ("C1", "=A1+A2"),
            ("C2", "=B2-B1"),
            ("C3", "=A1/A2"),
            ("C4", "=MAX(B1:B2)"),
        ]);
        let format = |a| b.format_from(at(a)).map(|f| f.to_string());
        assert!(format("C1").is_some_and(|f| f.contains('$')) && format("C4").is_some_and(|f| f.contains('y')));
        assert_eq!((format("C2"), format("C3")), (None, None));
        let b = book(&[("A1", "3"), ("A2", "1"), ("A3", "=SUM(A1:A2)"), ("B1", "=A1/$A$3")]);
        assert_eq!(b.format_from(at("B1")).as_deref(), Some("0.0%"));
    }
}
