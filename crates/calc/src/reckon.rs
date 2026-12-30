//! What a formula comes to.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::book::{Book, Id};
use crate::formula::{Expr, Named, Sign};
use crate::place::{Area, At};
use crate::value::{Fault, Grid, Value};
use crate::{logic, look, math, money, stats, texts, times};

/// What a part of a formula comes to.
#[derive(Clone, Debug)]
pub enum Got {
    One(Value),
    Many(Arc<Grid>),
    /// Cells, before anybody asks what is in them.
    Place(u32, Area),
    /// What LAMBDA makes: its names, what it does, and what was named around it.
    Doing(Arc<Doing>),
}

#[derive(Debug)]
pub struct Doing {
    names: Vec<Arc<str>>,
    does: Expr,
    around: Vec<(Arc<str>, Got)>,
}

impl<T: Into<Value>> From<T> for Got {
    fn from(v: T) -> Self {
        Got::One(v.into())
    }
}

impl From<Grid> for Got {
    fn from(g: Grid) -> Self {
        match g.values.len() {
            0 => Got::One(Fault::Calc.into()),
            1 => Got::One(g.values[0].clone()),
            _ => Got::Many(g.into()),
        }
    }
}

pub type Fun = fn(&mut Reckon, &[Expr]) -> Result<Got, Fault>;

/// Every function, and how many things it is given at least and at most.
pub fn functions() -> &'static HashMap<&'static str, (usize, usize, Fun)> {
    static ALL: OnceLock<HashMap<&'static str, (usize, usize, Fun)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let all = [math::ALL, stats::ALL, logic::ALL, look::ALL, texts::ALL, times::ALL, money::ALL];
        all.into_iter().flatten().map(|(name, least, most, f)| (*name, (*least, *most, *f))).collect()
    })
}

/// The names of all functions, in order.
pub fn all_functions() -> &'static [&'static str] {
    static ALL: OnceLock<Vec<&'static str>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<&str> = functions().keys().copied().chain(["LET", "LAMBDA"]).collect();
        all.sort_unstable();
        all.dedup();
        all
    })
}

/// Those whose result may be another one although nothing they look at has changed.
pub fn is_restless(name: &str) -> bool {
    matches!(name, "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "OFFSET" | "INDIRECT")
}

pub struct Reckon<'a> {
    pub book: &'a Book,
    /// The cell the formula is in.
    pub here: Id,
    /// Files from before 2019 mean one value of a row or column where newer ones mean all of them.
    pub old: bool,
    /// Something was done with each of several values at once.
    pub lifted: bool,
    pub names: Vec<(Arc<str>, Got)>,
    pub deep: usize,
}

const DEEPEST: usize = 240;

impl<'a> Reckon<'a> {
    pub fn new(book: &'a Book, here: Id, old: bool) -> Self {
        Self { book, deep: 0, here, lifted: false, names: vec![], old }
    }

    /// What the whole formula comes to.
    pub fn all(&mut self, e: &Expr) -> Got {
        match self.got(e) {
            Got::Place(sheet, area) if self.old && !area.is_one() => self.cross(sheet, area).into(),
            Got::Place(sheet, area) => match self.grid(&Got::Place(sheet, area)) {
                Ok(g) => Arc::unwrap_or_clone(g).into(),
                Err(f) => f.into(),
            },
            Got::Doing(_) => Fault::Calc.into(),
            g => g,
        }
    }

    pub fn got(&mut self, e: &Expr) -> Got {
        self.deep += 1;
        let made = if self.deep > DEEPEST { Err(Fault::Calc) } else { self.part(e) };
        self.deep -= 1;
        made.unwrap_or_else(Into::into)
    }

    fn part(&mut self, e: &Expr) -> Result<Got, Fault> {
        Ok(match e {
            Expr::Is(v) => v.clone().into(),
            Expr::Nothing => Value::Empty.into(),
            Expr::Place(n) => {
                let (sheet, area) = self.place(n)?;
                Got::Place(sheet, area)
            }
            Expr::Spilled(n) => {
                let (sheet, area) = self.place(n)?;
                Got::Place(sheet, self.book.filled((sheet, area.from)).ok_or(Fault::Ref)?)
            }
            Expr::Name(name) => {
                if let Some((_, g)) = self.names.iter().rev().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
                    return Ok(g.clone());
                }
                let named = self.book.name(self.here.0, name).ok_or(Fault::Name)?;
                self.got(&named.formula.expr)
            }
            Expr::Table(table, column) => {
                let (sheet, area) = self.book.column_of_table(table, column, self.here).ok_or(Fault::Ref)?;
                Got::Place(sheet, area)
            }
            Expr::Minus(a) => {
                let a = self.got(a);
                self.each(&[a], |v| Value::from(v[0].number().map(|n| -n)))
            }
            Expr::Percent(a) => {
                let a = self.got(a);
                self.each(&[a], |v| Value::from(v[0].number().map(|n| n / 100.)))
            }
            Expr::Two(sign, a, b) => {
                let (a, b, sign) = (self.got(a), self.got(b), *sign);
                self.each(&[a, b], |v| two(sign, &v[0], &v[1]))
            }
            Expr::Span(a, b) => match (self.got(a), self.got(b)) {
                (Got::Place(s, a), Got::Place(t, b)) if s == t => Got::Place(s, a.with(&b)),
                _ => Fault::Ref.into(),
            },
            Expr::List(rows) => Grid::from_rows(rows.clone()).into(),
            Expr::One(a) => match self.got(a) {
                Got::Place(sheet, area) => self.cross(sheet, area).into(),
                Got::Many(g) => g.values[0].clone().into(),
                g => g,
            },
            Expr::Call(name, given) => {
                // A name that LET or LAMBDA gave to something that is done.
                if let Some((_, Got::Doing(d))) = self.names.iter().rev().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
                    let d = d.clone();
                    let given = given.iter().map(|g| self.got(g)).collect();
                    return Ok(self.run(&d, given));
                }
                let Some((least, most, f)) = functions().get(&**name) else {
                    let named = self.book.name(self.here.0, name).ok_or(Fault::Name)?;
                    let Got::Doing(d) = self.got(&named.formula.expr) else { return Err(Fault::Name) };
                    let given = given.iter().map(|g| self.got(g)).collect();
                    return Ok(self.run(&d, given));
                };
                if !(*least..=*most).contains(&given.len()) {
                    return Err(Fault::Value);
                }
                f(self, given)?
            }
        })
    }

    fn place(&self, n: &Named) -> Result<(u32, Area), Fault> {
        let sheet = match &n.sheet {
            None => self.here.0,
            Some(name) => self.book.sheet_by_name(name).ok_or(Fault::Ref)?,
        };
        Ok((sheet, n.area))
    }

    /// The one cell of a row or column that is beside the formula.
    fn cross(&mut self, sheet: u32, area: Area) -> Value {
        let At { row, column } = self.here.1;
        let at = match () {
            () if area.is_one() => Some(area.from),
            () if area.columns() == 1 && (area.from.row..=area.to.row).contains(&row) => Some(At::new(row, area.from.column)),
            () if area.rows() == 1 && (area.from.column..=area.to.column).contains(&column) => Some(At::new(area.from.row, column)),
            () => None,
        };
        at.map_or(Value::Fault(Fault::Value), |at| self.book.value((sheet, at)))
    }

    /// All values of something. Of whole columns, only as far down as there is anything.
    pub fn grid(&self, g: &Got) -> Result<Arc<Grid>, Fault> {
        match g {
            Got::One(v) => Ok(Grid::new(1, 1, vec![v.clone()]).into()),
            Got::Many(g) => Ok(g.clone()),
            Got::Place(sheet, area) => Ok(self.book.grid(*sheet, *area)?.into()),
            Got::Doing(_) => Err(Fault::Value),
        }
    }

    pub fn grid_of(&mut self, e: &Expr) -> Result<Arc<Grid>, Fault> {
        let g = self.got(e);
        self.grid(&g)
    }

    /// Does something with one value, or with every one of several, side by side.
    pub fn each(&mut self, given: &[Got], mut does: impl FnMut(&[Value]) -> Value) -> Got {
        let one = |g: &Got| match g {
            Got::One(v) => Some(v.clone()),
            Got::Place(s, a) if a.is_one() => Some(self.book.value((*s, a.from))),
            _ => None,
        };
        if let Some(all) = given.iter().map(one).collect::<Option<Vec<_>>>() {
            return does(&all).into();
        }
        if self.old {
            let all: Vec<Value> = given
                .iter()
                .map(|g| match g {
                    Got::One(v) => v.clone(),
                    Got::Many(g) => g.values[0].clone(),
                    Got::Place(s, a) => self.cross(*s, *a),
                    Got::Doing(_) => Fault::Value.into(),
                })
                .collect();
            return does(&all).into();
        }
        self.lifted = true;
        let grids: Result<Vec<_>, _> = given.iter().map(|g| self.grid(g)).collect();
        let grids = match grids {
            Ok(g) => g,
            Err(f) => return f.into(),
        };
        let (rows, columns) = (grids.iter().map(|g| g.rows).max().unwrap_or(1), grids.iter().map(|g| g.columns).max().unwrap_or(1));
        let mut values = Vec::with_capacity(rows * columns);
        let mut row = Vec::with_capacity(grids.len());
        for r in 0..rows {
            for c in 0..columns {
                row.clear();
                row.extend(grids.iter().map(|g| g.wide(r, c)));
                values.push(does(&row));
            }
        }
        Grid::new(rows, columns, values).into()
    }

    /// The same for a function whose every part is one value.
    pub fn lift(&mut self, given: &[Expr], does: impl FnMut(&[Value]) -> Value) -> Result<Got, Fault> {
        let given: Vec<Got> = given.iter().map(|e| self.got(e)).collect();
        Ok(self.each(&given, does))
    }

    /// One value, where only one makes sense.
    pub fn value(&mut self, e: &Expr) -> Value {
        match self.got(e) {
            Got::One(v) => v,
            Got::Many(g) => g.values[0].clone(),
            Got::Place(s, a) if a.is_one() => self.book.value((s, a.from)),
            Got::Place(s, a) if self.old => self.cross(s, a),
            Got::Place(s, a) => self.book.value((s, a.from)),
            Got::Doing(_) => Fault::Value.into(),
        }
    }

    pub fn number(&mut self, e: &Expr) -> Result<f64, Fault> {
        self.value(e).number()
    }

    pub fn truth(&mut self, e: &Expr) -> Result<bool, Fault> {
        self.value(e).truth()
    }

    pub fn text(&mut self, e: &Expr) -> Result<Arc<str>, Fault> {
        self.value(e).text()
    }

    /// A number that may be left out.
    pub fn number_or(&mut self, given: &[Expr], i: usize, or: f64) -> Result<f64, Fault> {
        match given.get(i) {
            None | Some(Expr::Nothing) => Ok(or),
            Some(e) => self.number(e),
        }
    }

    pub fn truth_or(&mut self, given: &[Expr], i: usize, or: bool) -> Result<bool, Fault> {
        match given.get(i) {
            None | Some(Expr::Nothing) => Ok(or),
            Some(e) => self.truth(e),
        }
    }

    /// Hears every value in everything given, and whether it stands in a cell rather than in the formula itself.
    pub fn values(&mut self, given: &[Expr], mut hear: impl FnMut(&Value, bool) -> Result<(), Fault>) -> Result<(), Fault> {
        for e in given {
            match self.got(e) {
                Got::One(v) => hear(&v, false)?,
                Got::Many(g) => g.values.iter().try_for_each(|v| hear(v, true))?,
                Got::Place(sheet, area) => {
                    let mut wrong = Ok(());
                    self.book.each_in(sheet, area, |_, v| {
                        if wrong.is_ok() {
                            wrong = hear(v, true);
                        }
                    });
                    wrong?;
                }
                Got::Doing(_) => return Err(Fault::Value),
            }
        }
        Ok(())
    }

    /// The numbers in everything given. Words and true and false count only where they stand in the formula itself.
    pub fn numbers(&mut self, given: &[Expr]) -> Result<Vec<f64>, Fault> {
        let mut all = vec![];
        self.values(given, |v, in_cell| {
            match v {
                Value::Number(n) => all.push(*n),
                Value::Fault(f) => return Err(*f),
                v if !in_cell && !v.is_empty() => all.push(v.number()?),
                _ => {}
            }
            Ok(())
        })?;
        Ok(all)
    }

    /// Does what a LAMBDA says.
    pub fn run(&mut self, d: &Arc<Doing>, given: Vec<Got>) -> Got {
        if given.len() > d.names.len() || self.deep > DEEPEST {
            return Fault::Value.into();
        }
        let kept = std::mem::take(&mut self.names);
        self.names.clone_from(&d.around);
        self.names.extend(d.names.iter().cloned().zip(given));
        let made = self.got(&d.does);
        self.names = kept;
        match made {
            // What is in the cells now, since the names are gone.
            Got::Place(s, a) if a.is_one() => self.book.value((s, a.from)).into(),
            g => g,
        }
    }

    pub fn doing(&mut self, given: &[Expr]) -> Result<Got, Fault> {
        let (does, names) = given.split_last().ok_or(Fault::Value)?;
        let names = names.iter().map(|n| if let Expr::Name(n) = n { Ok(n.clone()) } else { Err(Fault::Value) }).collect::<Result<_, _>>()?;
        Ok(Got::Doing(Arc::new(Doing { around: self.names.clone(), does: does.clone(), names })))
    }
}

fn two(sign: Sign, a: &Value, b: &Value) -> Value {
    if let Value::Fault(f) = a {
        return (*f).into();
    }
    if let Value::Fault(f) = b {
        return (*f).into();
    }
    let compared = |is: fn(Ordering) -> bool| Value::Bool(is(near(a, b)));
    let reckoned = |f: fn(f64, f64) -> Result<f64, Fault>| Value::from(a.number().and_then(|a| f(a, b.number()?)));
    match sign {
        Sign::Plus => reckoned(|a, b| Ok(level(a + b, a, b))),
        Sign::Minus => reckoned(|a, b| Ok(level(a - b, a, b))),
        Sign::Times => reckoned(|a, b| Ok(a * b)),
        Sign::Over => reckoned(|a, b| if b == 0. { Err(Fault::Div0) } else { Ok(a / b) }),
        Sign::Power => reckoned(power),
        Sign::Join => a.text().and_then(|a| Ok(format!("{a}{}", b.text()?))).into(),
        Sign::Equal => compared(Ordering::is_eq),
        Sign::Unequal => compared(Ordering::is_ne),
        Sign::Less => compared(Ordering::is_lt),
        Sign::More => compared(Ordering::is_gt),
        Sign::AtMost => compared(Ordering::is_le),
        Sign::AtLeast => compared(Ordering::is_ge),
    }
}

pub fn power(a: f64, b: f64) -> Result<f64, Fault> {
    match () {
        () if a == 0. && b == 0. => Err(Fault::Num),
        () if a == 0. && b < 0. => Err(Fault::Div0),
        () => Some(a.powf(b)).filter(|n| n.is_finite()).ok_or(Fault::Num),
    }
}

/// What is left where two numbers that are all but the same are taken from each other is nothing: 1.1-1-0.1 is 0.
pub fn level(n: f64, a: f64, b: f64) -> f64 {
    if n != 0. && n.abs() < a.abs().max(b.abs()) * 2e-15 { 0. } else { n }
}

/// Two numbers that are the same to fifteen digits are the same.
fn near(a: &Value, b: &Value) -> Ordering {
    if let (Value::Number(x), Value::Number(y)) = (a, b)
        && x != y
        && (x - y).abs() < x.abs().max(y.abs()) * 5e-16
    {
        return Ordering::Equal;
    }
    a.order(b)
}
