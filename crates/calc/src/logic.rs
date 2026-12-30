//! Functions that decide.

use std::sync::Arc;

use crate::formula::Expr;
use crate::reckon::{Doing, Fun, Got, Reckon};
use crate::value::{Fault, Grid, Value};

const MANY: usize = 255;

fn if_(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let nothing = Expr::Is(false.into());
    let (yes, no) = (&g[1], g.get(2).unwrap_or(&nothing));
    let asked = r.got(&g[0]);
    let several = match &asked {
        Got::Many(_) => !r.old,
        Got::Place(_, a) => !a.is_one() && !r.old,
        _ => false,
    };
    if !several {
        // Only what is chosen is looked at.
        let is = match r.each(&[asked], |v| v[0].clone()) {
            Got::One(v) => v.truth()?,
            _ => return Err(Fault::Value),
        };
        return Ok(match if is { yes } else { no } {
            Expr::Nothing => 0f64.into(),
            e => r.got(e),
        });
    }
    let (a, b) = (r.got(yes), r.got(no));
    Ok(r.each(&[asked, a, b], |v| match v[0].truth() {
        Ok(true) => v[1].clone(),
        Ok(false) => v[2].clone(),
        Err(f) => f.into(),
    }))
}

/// The first, or the second where the first is a fault.
fn or_else(r: &mut Reckon, g: &[Expr], is: fn(Fault) -> bool) -> Result<Got, Fault> {
    let first = r.got(&g[0]);
    let faulty = |v: &Value| matches!(v, Value::Fault(f) if is(*f));
    let grid = r.grid(&first);
    let any = match &grid {
        Ok(g) => g.values.iter().any(faulty),
        Err(f) => is(*f),
    };
    if !any {
        return Ok(first);
    }
    let second = r.got(&g[1]);
    if grid.is_err() {
        return Ok(second);
    }
    Ok(r.each(&[first, second], |v| {
        let made = if faulty(&v[0]) { &v[1] } else { &v[0] };
        if made.is_empty() { 0f64.into() } else { made.clone() }
    }))
}

/// All that is true or false in everything given. Words in cells are passed over.
fn truths(r: &mut Reckon, g: &[Expr]) -> Result<Vec<bool>, Fault> {
    let mut all = vec![];
    r.values(g, |v, in_cell| {
        match v {
            Value::Empty => {}
            Value::Text(_) if in_cell => {}
            v => all.push(v.truth()?),
        }
        Ok(())
    })?;
    if all.is_empty() { Err(Fault::Value) } else { Ok(all) }
}

fn ifs(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    if g.len() % 2 != 0 {
        return Err(Fault::Na);
    }
    for two in g.chunks(2) {
        if r.truth(&two[0])? {
            return Ok(r.got(&two[1]));
        }
    }
    Err(Fault::Na)
}

fn switch(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let value = r.value(&g[0]);
    if let Value::Fault(f) = value {
        return Err(f);
    }
    let mut rest = &g[1..];
    while let [case, then, more @ ..] = rest {
        if r.value(case).order(&value).is_eq() {
            return Ok(r.got(then));
        }
        rest = more;
    }
    rest.first().map(|e| r.got(e)).ok_or(Fault::Na)
}

fn let_(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    if g.len() % 2 == 0 {
        return Err(Fault::Value);
    }
    let had = r.names.len();
    let (last, names) = g.split_last().ok_or(Fault::Value)?;
    for two in names.chunks(2) {
        let Expr::Name(name) = &two[0] else {
            r.names.truncate(had);
            return Err(Fault::Name);
        };
        let is = r.got(&two[1]);
        r.names.push((name.clone(), is));
    }
    let made = r.got(last);
    r.names.truncate(had);
    Ok(made)
}

fn doing(r: &mut Reckon, e: &Expr) -> Result<Arc<Doing>, Fault> {
    match r.got(e) {
        Got::Doing(d) => Ok(d),
        _ => {
            // SUM, for one, may be named without being called.
            let Expr::Name(name) = e else { return Err(Fault::Value) };
            let x: Arc<str> = "\u{1}".into();
            let call = Expr::Call(name.to_ascii_uppercase().into(), vec![Expr::Name(x.clone())]);
            match r.doing(&[Expr::Name(x), call])? {
                Got::Doing(d) => Ok(d),
                _ => Err(Fault::Value),
            }
        }
    }
}

fn one(r: &Reckon, g: Got) -> Value {
    match r.grid(&g) {
        Ok(g) if g.values.len() == 1 => g.values[0].clone(),
        Ok(_) => Fault::Calc.into(),
        Err(f) => f.into(),
    }
}

fn map(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (last, grids) = g.split_last().ok_or(Fault::Value)?;
    let grids = grids.iter().map(|e| r.grid_of(e)).collect::<Result<Vec<_>, _>>()?;
    let does = doing(r, last)?;
    let (rows, columns) = (grids.iter().map(|g| g.rows).max().unwrap_or(1), grids.iter().map(|g| g.columns).max().unwrap_or(1));
    let mut all = Vec::with_capacity(rows * columns);
    for i in 0..rows * columns {
        let given = grids.iter().map(|g| g.wide(i / columns, i % columns).into()).collect();
        let made = r.run(&does, given);
        all.push(one(r, made));
    }
    r.lifted = true;
    Ok(Grid::new(rows, columns, all).into())
}

fn by(r: &mut Reckon, g: &[Expr], rows: bool) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let grid = if rows { grid } else { grid.turned().into() };
    let does = doing(r, &g[1])?;
    let mut all = vec![];
    for i in 0..grid.rows {
        let row = Grid::new(1, grid.columns, grid.row(i).to_vec());
        let made = r.run(&does, vec![if rows { row } else { row.turned() }.into()]);
        all.push(one(r, made));
    }
    r.lifted = true;
    let n = all.len();
    Ok(if rows { Grid::new(n, 1, all) } else { Grid::new(1, n, all) }.into())
}

fn reduce(r: &mut Reckon, g: &[Expr], every: bool) -> Result<Got, Fault> {
    let mut so_far = r.got(&g[0]);
    let grid = r.grid_of(&g[1])?;
    let does = doing(r, &g[2])?;
    let mut all = vec![];
    for v in &grid.values {
        so_far = r.run(&does, vec![so_far, v.clone().into()]);
        if every {
            all.push(one(r, so_far.clone()));
        }
    }
    r.lifted = true;
    Ok(if every { Grid::new(grid.rows, grid.columns, all).into() } else { so_far })
}

fn makearray(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (rows, columns) = (r.number(&g[0])? as usize, r.number(&g[1])? as usize);
    if rows == 0 || columns == 0 || rows * columns > 1_000_000 {
        return Err(Fault::Value);
    }
    let does = doing(r, &g[2])?;
    let mut all = vec![];
    for i in 0..rows * columns {
        let made = r.run(&does, vec![((i / columns + 1) as f64).into(), ((i % columns + 1) as f64).into()]);
        all.push(one(r, made));
    }
    Ok(Grid::new(rows, columns, all).into())
}

macro_rules! is {
    ($does:expr) => {
        |r, g| {
            let does: fn(&Value) -> bool = $does;
            r.lift(g, |v| does(&v[0]).into())
        }
    };
}

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    ("AND", 1, MANY, |r, g| Ok(truths(r, g)?.iter().all(|t| *t).into())),
    ("BYCOL", 2, 2, |r, g| by(r, g, false)),
    ("BYROW", 2, 2, |r, g| by(r, g, true)),
    ("ERROR.TYPE", 1, 1, |r, g| {
        let codes = [Fault::Null, Fault::Div0, Fault::Value, Fault::Ref, Fault::Name, Fault::Num, Fault::Na];
        let Value::Fault(f) = r.value(&g[0]) else { return Err(Fault::Na) };
        codes.iter().position(|c| *c == f).map(|i| (i as f64 + 1.).into()).ok_or(Fault::Na)
    }),
    ("FALSE", 0, 0, |_, _| Ok(false.into())),
    ("IF", 2, 3, if_),
    ("IFERROR", 2, 2, |r, g| or_else(r, g, |_| true)),
    ("IFNA", 2, 2, |r, g| or_else(r, g, |f| f == Fault::Na)),
    ("IFS", 2, MANY, ifs),
    ("ISBLANK", 1, 1, is!(Value::is_empty)),
    ("ISERR", 1, 1, is!(|v| matches!(v, Value::Fault(f) if *f != Fault::Na))),
    ("ISERROR", 1, 1, is!(|v| matches!(v, Value::Fault(_)))),
    ("ISEVEN", 1, 1, |r, g| r.lift(g, |v| v[0].number().map(|n| n.trunc() % 2. == 0.).into())),
    ("ISFORMULA", 1, 1, |r, g| match r.got(&g[0]) {
        Got::Place(s, a) => Ok(r.book.formula((s, a.from)).is_some().into()),
        _ => Err(Fault::Value),
    }),
    ("ISLOGICAL", 1, 1, is!(|v| matches!(v, Value::Bool(_)))),
    ("ISNA", 1, 1, is!(|v| *v == Value::Fault(Fault::Na))),
    ("ISNONTEXT", 1, 1, is!(|v| !matches!(v, Value::Text(_)))),
    ("ISNUMBER", 1, 1, is!(|v| matches!(v, Value::Number(_)))),
    ("ISODD", 1, 1, |r, g| r.lift(g, |v| v[0].number().map(|n| n.trunc() % 2. != 0.).into())),
    ("ISREF", 1, 1, |r, g| Ok(matches!(r.got(&g[0]), Got::Place(..)).into())),
    ("ISTEXT", 1, 1, is!(|v| matches!(v, Value::Text(_)))),
    ("LAMBDA", 1, MANY, |r, g| r.doing(g)),
    ("LET", 3, MANY, let_),
    ("MAKEARRAY", 3, 3, makearray),
    ("MAP", 2, MANY, map),
    ("NA", 0, 0, |_, _| Err(Fault::Na)),
    ("NOT", 1, 1, |r, g| r.lift(g, |v| v[0].truth().map(|t| !t).into())),
    ("OR", 1, MANY, |r, g| Ok(truths(r, g)?.iter().any(|t| *t).into())),
    ("REDUCE", 3, 3, |r, g| reduce(r, g, false)),
    ("SCAN", 3, 3, |r, g| reduce(r, g, true)),
    ("SWITCH", 3, MANY, switch),
    ("TRUE", 0, 0, |_, _| Ok(true.into())),
    ("TYPE", 1, 1, |r, g| {
        if matches!(r.got(&g[0]), Got::Many(_)) {
            return Ok(64f64.into());
        }
        Ok(match r.value(&g[0]) {
            Value::Empty | Value::Number(_) => 1f64,
            Value::Text(_) => 2.,
            Value::Bool(_) => 4.,
            Value::Fault(_) => 16.,
        }
        .into())
    }),
    ("XOR", 1, MANY, |r, g| Ok((truths(r, g)?.iter().filter(|t| **t).count() % 2 == 1).into())),
];
