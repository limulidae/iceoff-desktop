//! Formulas: read from what a person or a file has written, and changed without touching anything but the places in them.

use std::ops::Range;
use std::sync::Arc;

use crate::place::{Area, At, COLUMNS, ROWS, column_of, letters};
use crate::value::{Fault, Value};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sign {
    Plus,
    Minus,
    Times,
    Over,
    Power,
    Join,
    Equal,
    Unequal,
    Less,
    More,
    AtMost,
    AtLeast,
}

/// Places a formula names. What has a `$` before it stays when the formula is copied elsewhere.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Named {
    /// Nothing for the sheet the formula is on.
    pub sheet: Option<Arc<str>>,
    pub area: Area,
    /// Of the first cell its row and column, then of the last.
    pub fixed: [bool; 4],
    /// `A1` rather than `A1:A1`.
    pub one: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Is(Value),
    Place(Named),
    /// All that the formula in this cell fills.
    Spilled(Named),
    /// A name of the workbook, or one that LET has given.
    Name(Arc<str>),
    /// A column of a table by its name, as in `Sales[Amount]`: the table, and what stands in the brackets.
    Table(Arc<str>, Arc<str>),
    Minus(Box<Expr>),
    Percent(Box<Expr>),
    Two(Sign, Box<Expr>, Box<Expr>),
    /// From where the first is to where the second is.
    Span(Box<Expr>, Box<Expr>),
    /// `{1,2;3,4}`
    List(Vec<Vec<Value>>),
    Call(Arc<str>, Vec<Expr>),
    /// Nothing between two commas.
    Nothing,
    /// Only the value in the formula's own row or column.
    One(Box<Expr>),
}

/// A formula, without the `=` before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub text: Arc<str>,
    pub expr: Expr,
    /// The places it names, and where in the text each is.
    pub places: Vec<(Range<usize>, Named)>,
}

/// What is wrong with a formula, and where.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wrong {
    pub at: usize,
    pub why: Why,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    /// It ends too early.
    Ends,
    /// A bracket has no other half.
    Bracket,
    /// Words without their other quotation mark.
    Quote,
    /// Something that cannot stand there.
    Odd,
}

/// Unlike other languages, a formula nested a thousand deep is a broken one.
const DEEPEST: usize = 200;

struct Reader<'a> {
    text: &'a str,
    at: usize,
    deep: usize,
    places: Vec<(Range<usize>, Named)>,
}

type Read<T> = Result<T, Wrong>;

pub fn read(text: &str) -> Read<Formula> {
    let mut r = Reader { at: 0, deep: 0, places: vec![], text };
    let expr = r.compared()?;
    r.space();
    if r.at < text.len() {
        return Err(r.wrong(if r.is(')') { Why::Bracket } else { Why::Odd }));
    }
    Ok(Formula { expr, places: r.places, text: text.into() })
}

fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\\' | '.' | '?')
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn is(&self, c: char) -> bool {
        self.rest().starts_with(c)
    }

    fn wrong(&self, why: Why) -> Wrong {
        Wrong { at: self.at, why }
    }

    fn space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\n', '\r', '\t', '\u{a0}', '\u{3000}']).len();
    }

    fn take(&mut self, what: &str) -> bool {
        self.space();
        let is = self.rest().starts_with(what);
        if is {
            self.at += what.len();
        }
        is
    }

    fn compared(&mut self) -> Read<Expr> {
        const SIGNS: [(&str, Sign); 6] =
            [("<>", Sign::Unequal), ("<=", Sign::AtMost), (">=", Sign::AtLeast), ("<", Sign::Less), (">", Sign::More), ("=", Sign::Equal)];
        self.deep += 1;
        if self.deep > DEEPEST {
            return Err(self.wrong(Why::Odd));
        }
        let mut left = self.joined()?;
        while let Some((_, s)) = SIGNS.into_iter().find(|(t, _)| self.take(t)) {
            left = Expr::Two(s, left.into(), self.joined()?.into());
        }
        self.deep -= 1;
        Ok(left)
    }

    fn joined(&mut self) -> Read<Expr> {
        let mut left = self.sum()?;
        while self.take("&") {
            left = Expr::Two(Sign::Join, left.into(), self.sum()?.into());
        }
        Ok(left)
    }

    fn sum(&mut self) -> Read<Expr> {
        let mut left = self.product()?;
        while let Some((_, s)) = [("+", Sign::Plus), ("-", Sign::Minus)].into_iter().find(|(t, _)| self.take(t)) {
            left = Expr::Two(s, left.into(), self.product()?.into());
        }
        Ok(left)
    }

    fn product(&mut self) -> Read<Expr> {
        let mut left = self.power()?;
        while let Some((_, s)) = [("*", Sign::Times), ("/", Sign::Over)].into_iter().find(|(t, _)| self.take(t)) {
            left = Expr::Two(s, left.into(), self.power()?.into());
        }
        Ok(left)
    }

    fn power(&mut self) -> Read<Expr> {
        let mut left = self.signed()?;
        while self.take("^") {
            left = Expr::Two(Sign::Power, left.into(), self.signed()?.into());
        }
        Ok(left)
    }

    fn signed(&mut self) -> Read<Expr> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return Err(self.wrong(Why::Odd));
        }
        let made = if self.take("-") {
            Expr::Minus(self.signed()?.into())
        } else if self.take("+") {
            self.signed()?
        } else if self.take("@") {
            Expr::One(self.signed()?.into())
        } else {
            let mut one = self.spanned()?;
            while self.take("%") {
                one = Expr::Percent(one.into());
            }
            one
        };
        self.deep -= 1;
        Ok(made)
    }

    fn spanned(&mut self) -> Read<Expr> {
        let mut left = self.one()?;
        while self.take(":") {
            left = Expr::Span(left.into(), self.one()?.into());
        }
        Ok(left)
    }

    fn one(&mut self) -> Read<Expr> {
        self.space();
        let Some(c) = self.rest().chars().next() else { return Err(self.wrong(Why::Ends)) };
        match c {
            '(' => {
                let open = self.wrong(Why::Bracket);
                self.at += 1;
                let inner = self.compared()?;
                if self.take(")") { Ok(inner) } else { Err(if self.at == self.text.len() { open } else { self.wrong(Why::Odd) }) }
            }
            '"' => self.quoted('"').map(|t| Expr::Is(t.into())),
            '{' => self.list(),
            '#' => {
                let fault = Fault::at(self.rest()).ok_or(self.wrong(Why::Odd))?;
                self.at += fault.code().len();
                Ok(Expr::Is(fault.into()))
            }
            '\'' => {
                let from = self.at;
                let sheet = self.quoted('\'')?;
                if self.is('!') {
                    self.at += 1;
                    return self.on_sheet(from, sheet.into());
                }
                Err(self.wrong(Why::Odd))
            }
            '[' => {
                let inside = self.bracketed()?;
                Ok(Expr::Table("".into(), inside))
            }
            '$' => self.place(self.at, None)?.ok_or(self.wrong(Why::Odd)),
            c if c.is_ascii_digit() || c == '.' => self.figure(),
            c if is_letter(c) => self.word(),
            _ => Err(self.wrong(Why::Odd)),
        }
    }

    fn figure(&mut self) -> Read<Expr> {
        // Whole rows, as in 2:3.
        if let Some(rows) = self.place(self.at, None)? {
            return Ok(rows);
        }
        let b = self.rest().as_bytes();
        let digits = |from: usize| b[from.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
        let mut end = digits(0);
        if b.get(end) == Some(&b'.') {
            end += 1 + digits(end + 1);
        }
        if matches!(b.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
            let power = digits(end + 1 + sign);
            end += if power > 0 { 1 + sign + power } else { 0 };
        }
        let n = self.rest()[..end].parse::<f64>().map_err(|_| self.wrong(Why::Odd))?;
        self.at += end;
        if self.rest().starts_with(is_letter) {
            return Err(self.wrong(Why::Odd));
        }
        Ok(Expr::Is(n.into()))
    }

    /// What is between two marks. Two of them within stand for one.
    fn quoted(&mut self, mark: char) -> Read<String> {
        let open = self.wrong(Why::Quote);
        self.at += 1;
        let mut all = String::new();
        loop {
            let rest = self.rest();
            let Some(end) = rest.find(mark) else { return Err(open) };
            all.push_str(&rest[..end]);
            self.at += end + 1;
            if !self.is(mark) {
                return Ok(all);
            }
            all.push(mark);
            self.at += 1;
        }
    }

    fn list(&mut self) -> Read<Expr> {
        let open = self.wrong(Why::Bracket);
        self.at += 1;
        let mut rows = vec![vec![]];
        loop {
            self.space();
            let minus = self.take("-");
            let value = match self.one()? {
                Expr::Is(Value::Number(n)) => Value::Number(if minus { -n } else { n }),
                Expr::Is(v) if !minus => v,
                Expr::Name(n) if n.eq_ignore_ascii_case("true") => true.into(),
                Expr::Name(n) if n.eq_ignore_ascii_case("false") => false.into(),
                _ => return Err(self.wrong(Why::Odd)),
            };
            if let Some(r) = rows.last_mut() {
                r.push(value);
            }
            match () {
                () if self.take(",") => {}
                () if self.take(";") => rows.push(vec![]),
                () if self.take("}") => return Ok(Expr::List(rows)),
                () => return Err(if self.at == self.text.len() { open } else { self.wrong(Why::Odd) }),
            }
        }
    }

    /// Everything up to the bracket that closes the one that is next.
    fn bracketed(&mut self) -> Read<Arc<str>> {
        let open = self.wrong(Why::Bracket);
        let rest = self.rest();
        let (mut deep, mut skip) = (0, false);
        for (i, c) in rest.char_indices() {
            match c {
                _ if skip => skip = false,
                '\'' => skip = true,
                '[' => deep += 1,
                ']' if deep == 1 => {
                    let inside = rest[1..i].into();
                    self.at += i + 1;
                    return Ok(inside);
                }
                ']' => deep -= 1,
                _ => {}
            }
        }
        Err(open)
    }

    fn word(&mut self) -> Read<Expr> {
        let from = self.at;
        if let Some(place) = self.place(from, None)? {
            return Ok(place);
        }
        let len = self.rest().find(|c| !is_letter(c)).unwrap_or(self.rest().len());
        let word: Arc<str> = self.rest()[..len].into();
        self.at += len;
        if self.is('!') {
            self.at += 1;
            return self.on_sheet(from, word);
        }
        if self.is('[') {
            let inside = self.bracketed()?;
            return Ok(Expr::Table(word, inside));
        }
        if self.is('(') {
            let open = self.wrong(Why::Bracket);
            self.at += 1;
            let mut given = vec![];
            if self.take(")") {
                return Ok(Expr::Call(bare(&word), given));
            }
            loop {
                self.space();
                given.push(if self.is(',') || self.is(')') { Expr::Nothing } else { self.compared()? });
                match () {
                    () if self.take(",") => {}
                    () if self.take(")") => return Ok(Expr::Call(bare(&word), given)),
                    () => return Err(if self.at == self.text.len() { open } else { self.wrong(Why::Odd) }),
                }
            }
        }
        match &*word.to_ascii_uppercase() {
            "TRUE" => Ok(Expr::Is(true.into())),
            "FALSE" => Ok(Expr::Is(false.into())),
            _ => Ok(Expr::Name(word)),
        }
    }

    fn on_sheet(&mut self, from: usize, sheet: Arc<str>) -> Read<Expr> {
        if self.rest().starts_with("#REF!") {
            self.at += 5;
            return Ok(Expr::Is(Fault::Ref.into()));
        }
        self.place(from, Some(sheet))?.ok_or(self.wrong(Why::Odd))
    }

    /// Cells, if some are named here. `from` is where the name of their sheet begins.
    fn place(&mut self, from: usize, sheet: Option<Arc<str>>) -> Read<Option<Expr>> {
        let Some((a, one)) = half(self.rest()) else { return Ok(None) };
        let more = &self.rest()[one..];
        let second = more.strip_prefix(':').and_then(half).filter(|(b, _)| b.kind() == a.kind());
        let (area, fixed, len) = match (&a, &second) {
            (a, Some((b, two))) => {
                let (from, to) = (a.first(), b.last());
                // Written the wrong way round, they are the same cells.
                let area = Area::new(from, to);
                let (rows, columns) = (area.from.row == from.row, area.from.column == from.column);
                let [ar, ac, br, bc] = [a.fixed.0, a.fixed.1, b.fixed.0, b.fixed.1];
                (
                    area,
                    [if rows { ar } else { br }, if columns { ac } else { bc }, if rows { br } else { ar }, if columns { bc } else { ac }],
                    one + 1 + two,
                )
            }
            (Half { row: Some(_), column: Some(_), fixed }, None) => (a.first().into(), [fixed.0, fixed.1, fixed.0, fixed.1], one),
            _ => return Ok(None),
        };
        // LOG10( is no cell, and neither is Q1.total.
        if self.rest()[len..].starts_with(|c| is_letter(c) || matches!(c, '(' | '!' | '[')) {
            return Ok(None);
        }
        self.at += len;
        let named = Named { area, fixed, one: second.is_none(), sheet };
        self.places.push((from..self.at, named.clone()));
        if self.is('#') && Fault::at(self.rest()).is_none() {
            self.at += 1;
            return Ok(Some(Expr::Spilled(named)));
        }
        Ok(Some(Expr::Place(named)))
    }
}

/// A function by its own name. Files write newer ones with where they are from before it.
fn bare(name: &str) -> Arc<str> {
    let up = name.to_ascii_uppercase();
    let own = up.strip_prefix("_XLFN.").unwrap_or(&up);
    own.strip_prefix("_XLWS.").unwrap_or(own).into()
}

/// One side of `A1:B2`, `A:B` or `1:2`.
struct Half {
    row: Option<u32>,
    column: Option<u32>,
    fixed: (bool, bool),
}

impl Half {
    fn kind(&self) -> (bool, bool) {
        (self.row.is_some(), self.column.is_some())
    }

    fn first(&self) -> At {
        At::new(self.row.unwrap_or(0), self.column.unwrap_or(0))
    }

    fn last(&self) -> At {
        At::new(self.row.unwrap_or(ROWS - 1), self.column.unwrap_or(COLUMNS - 1))
    }
}

fn half(text: &str) -> Option<(Half, usize)> {
    let b = text.as_bytes();
    let mut i = 0;
    let dollar = |i: &mut usize| {
        let is = b.get(*i) == Some(&b'$');
        *i += usize::from(is);
        is
    };
    let mut first = dollar(&mut i);
    let from = i;
    while b.get(i).is_some_and(u8::is_ascii_alphabetic) {
        i += 1;
    }
    let column = if i > from { Some(column_of(&text[from..i])?) } else { None };
    let mut second = false;
    if column.is_some() {
        second = dollar(&mut i);
    } else {
        std::mem::swap(&mut first, &mut second);
    }
    let from = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let row = if i > from { Some(text[from..i].parse::<u32>().ok().filter(|r| (1..=ROWS).contains(r))? - 1) } else { None };
    if column.is_none() && row.is_none() || (row.is_none() && second) {
        return None;
    }
    Some((Half { column, fixed: (second, first), row }, i))
}

/// The name of a sheet as it stands before a `!`.
pub fn sheet_name(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        && crate::place::at(name).is_none()
        && column_of(name).is_none()
        && !matches!(&*name.to_ascii_uppercase(), "R" | "C" | "TRUE" | "FALSE");
    if plain { name.to_owned() } else { format!("'{}'", name.replace('\'', "''")) }
}

impl Named {
    pub fn text(&self) -> String {
        let sheet = self.sheet.as_ref().map(|s| sheet_name(s) + "!").unwrap_or_default();
        let d = |is: bool| if is { "$" } else { "" };
        let [ar, ac, br, bc] = self.fixed;
        let Area { from, to } = self.area;
        if self.one {
            return format!("{sheet}{}{}{}{}", d(ac), letters(from.column), d(ar), from.row + 1);
        }
        if from.row == 0 && to.row == ROWS - 1 {
            return format!("{sheet}{}{}:{}{}", d(ac), letters(from.column), d(bc), letters(to.column));
        }
        if from.column == 0 && to.column == COLUMNS - 1 {
            return format!("{sheet}{}{}:{}{}", d(ar), from.row + 1, d(br), to.row + 1);
        }
        format!("{sheet}{}{}{}{}:{}{}{}{}", d(ac), letters(from.column), d(ar), from.row + 1, d(bc), letters(to.column), d(br), to.row + 1)
    }

    /// The same as seen from another cell, so far down and to the right. Nothing if that is off the sheet.
    pub fn moved(&self, rows: i64, columns: i64) -> Option<Named> {
        let whole_rows = self.area.from.column == 0 && self.area.to.column == COLUMNS - 1 && !self.one;
        let whole_columns = self.area.from.row == 0 && self.area.to.row == ROWS - 1 && !self.one;
        let go = |n: u32, by: i64, fixed: bool, most: u32| {
            if fixed { Some(n) } else { u32::try_from(i64::from(n) + by).ok().filter(|n| *n < most) }
        };
        let [ar, ac, br, bc] = self.fixed;
        let Area { from, to } = self.area;
        let a = At::new(go(from.row, rows, ar || whole_columns, ROWS)?, go(from.column, columns, ac || whole_rows, COLUMNS)?);
        let b = At::new(go(to.row, rows, br || whole_columns, ROWS)?, go(to.column, columns, bc || whole_rows, COLUMNS)?);
        Some(Named { area: Area::new(a, b), ..self.clone() })
    }
}

impl Formula {
    /// The same with other places in it. Everything else, spaces too, stays as it is written.
    pub fn with(&self, mut other: impl FnMut(&Named) -> Option<Named>) -> Option<Formula> {
        let mut text = String::new();
        let mut done = 0;
        for (at, named) in &self.places {
            let new = other(named);
            if new.as_ref() == Some(named) {
                continue;
            }
            text.push_str(&self.text[done..at.start]);
            match new {
                Some(n) => text.push_str(&n.text()),
                None => text.push_str("#REF!"),
            }
            done = at.end;
        }
        if done == 0 {
            return None;
        }
        text.push_str(&self.text[done..]);
        read(&text).ok()
    }

    /// As it is when it is copied so far down and to the right.
    pub fn moved(&self, rows: i64, columns: i64) -> Formula {
        self.with(|n| n.moved(rows, columns)).unwrap_or_else(|| self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(text: &str) -> Vec<String> {
        read(text).unwrap().places.iter().map(|(at, n)| format!("{}={}", &text[at.clone()], n.text())).collect()
    }

    #[test]
    fn places_are_found() {
        assert_eq!(places("SUM(A1:B2)+$C$3*Sheet2!D4"), ["A1:B2=A1:B2", "$C$3=$C$3", "Sheet2!D4=Sheet2!D4"]);
        assert_eq!(places("VLOOKUP(a1,'價 目''表'!$A:$C,2,0)"), ["a1=A1", "'價 目''表'!$A:$C='價 目''表'!$A:$C"]);
        assert_eq!(places("合約!B2+LOG10(3)+SUM(2:3)"), ["合約!B2=合約!B2", "2:3=2:3"]);
        assert!(places("稅率*2+\"A1\"").is_empty());
        assert_eq!(places("B2:A$1"), ["B2:A$1=A$1:B2"]);
    }

    #[test]
    fn copies_look_elsewhere() {
        let f = read("IF( B2>0, B2 * $E$1 , SUM(B$2:B2) )").unwrap();
        assert_eq!(&*f.moved(1, 1).text, "IF( C3>0, C3 * $E$1 , SUM(C$2:C3) )");
        assert_eq!(&*read("A1+1").unwrap().moved(-1, 0).text, "#REF!+1");
        assert_eq!(&*read("SUM(A:A)").unwrap().moved(5, 1).text, "SUM(B:B)");
    }

    #[test]
    fn signs_bind_as_they_do_elsewhere() {
        let two = |s, a, b| Expr::Two(s, Box::new(a), Box::new(b));
        let n = |n: f64| Expr::Is(n.into());
        assert_eq!(read("1+2*3").unwrap().expr, two(Sign::Plus, n(1.), two(Sign::Times, n(2.), n(3.))));
        assert_eq!(read("-2^2").unwrap().expr, two(Sign::Power, Expr::Minus(n(2.).into()), n(2.)));
        assert_eq!(read("1-2-3").unwrap().expr, two(Sign::Minus, two(Sign::Minus, n(1.), n(2.)), n(3.)));
        assert!(matches!(read("_xlfn._xlws.SORT(A1:A3,,-1)").unwrap().expr, Expr::Call(f, g) if &*f == "SORT" && g[1] == Expr::Nothing));
        assert!(matches!(read("Sales[[#This Row],[Amount]]*2").unwrap().expr, Expr::Two(_, t, _) if matches!(*t, Expr::Table(..))));
    }

    #[test]
    fn what_is_wrong_is_told() {
        let wrong = |t| read(t).unwrap_err();
        assert_eq!(wrong("SUM(A1"), Wrong { at: 3, why: Why::Bracket });
        assert_eq!(wrong("1+"), Wrong { at: 2, why: Why::Ends });
        assert_eq!(wrong("1)"), Wrong { at: 1, why: Why::Bracket });
        assert_eq!(wrong("\"a"), Wrong { at: 0, why: Why::Quote });
        assert_eq!(wrong("1 2").why, Why::Odd);
        assert!(read(&"(".repeat(5000)).is_err());
        assert!(read(&"-".repeat(5000)).is_err());
    }
}
