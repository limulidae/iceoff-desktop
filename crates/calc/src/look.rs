//! Functions that look something up, and those that choose from many values.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::formula::Expr;
use crate::place::{Area, At, COLUMNS, ROWS, letters};
use crate::reckon::{Fun, Got, Reckon};
use crate::stats::Like;
use crate::value::{Fault, Grid, Value};

const MANY: usize = 255;

/// How near what is found has to be.
#[derive(Clone, Copy, PartialEq)]
enum Near {
    Same,
    /// The same, or the next smaller.
    Below,
    /// The same, or the next larger.
    Above,
    /// With `*` and `?`.
    Like,
}

/// Where in a row of values something is.
fn find<'a>(values: impl DoubleEndedIterator<Item = &'a Value> + ExactSizeIterator + Clone, what: &Value, near: Near, back: bool) -> Option<usize> {
    let same_kind = |v: &Value| std::mem::discriminant(v) == std::mem::discriminant(what);
    if what.is_empty() && near != Near::Same {
        return find(values, &0f64.into(), near, back);
    }
    let exact = |v: &Value| same_kind(v) && v.order(what).is_eq();
    let like = (near == Near::Like).then(|| {
        Like::of(&match what {
            Value::Text(t) => format!("={t}").into(),
            v => v.clone(),
        })
    });
    let is = |v: &Value| like.as_ref().map_or_else(|| exact(v), |l| l.has(v));
    let mut all = values.clone().enumerate();
    let found = if back { all.rev().find(|(_, v)| is(v)) } else { all.find(|(_, v)| is(v)) };
    if found.is_some() || matches!(near, Near::Same | Near::Like) {
        return found.map(|f| f.0);
    }
    let side = if near == Near::Below { Ordering::Less } else { Ordering::Greater };
    let mut best: Option<(usize, &Value)> = None;
    for (i, v) in values.enumerate().filter(|(_, v)| same_kind(v) && v.order(what) == side) {
        if best.is_none_or(|(_, b)| v.order(b) == side.reverse()) {
            best = Some((i, v));
        }
    }
    best.map(|b| b.0)
}

/// The last that is not larger, in a row that is sorted: what MATCH and VLOOKUP have always done, by halves.
fn halves(values: &[Value], what: &Value) -> Option<usize> {
    let same_kind = |v: &Value| std::mem::discriminant(v) == std::mem::discriminant(what);
    let (mut low, mut high) = (0, values.len());
    while low < high {
        let mid = (low + high) / 2;
        // Values of another kind are passed over.
        let Some(near) = (mid..high).find(|i| same_kind(&values[*i])) else {
            high = mid;
            continue;
        };
        if values[near].order(what).is_gt() { high = mid } else { low = near + 1 }
    }
    values[..low].iter().rposition(same_kind)
}

fn one_row(g: &Grid) -> Result<&[Value], Fault> {
    if g.rows == 1 || g.columns == 1 { Ok(&g.values) } else { Err(Fault::Na) }
}

fn faulty(v: &Value) -> Result<(), Fault> {
    if let Value::Fault(f) = v { Err(*f) } else { Ok(()) }
}

fn vlookup(r: &mut Reckon, g: &[Expr], across: bool) -> Result<Got, Fault> {
    let table = r.grid_of(&g[1])?;
    let table = if across { table.turned().into() } else { table };
    let nearly = r.truth_or(g, 3, true)?;
    let first: Vec<Value> = (0..table.rows).map(|i| table.get(i, 0).clone()).collect();
    let (what, column) = (r.got(&g[0]), r.got(&g[2]));
    Ok(r.each(&[what, column], |v| {
        let made = faulty(&v[0]).and_then(|()| v[1].number()).and_then(|n| {
            if n < 1. {
                return Err(Fault::Value);
            }
            let n = n as usize - 1;
            if n >= table.columns {
                return Err(Fault::Ref);
            }
            let what = if v[0].is_empty() { &Value::Number(0.) } else { &v[0] };
            let row = if nearly { halves(&first, what) } else { find(first.iter(), what, Near::Like, false) };
            row.map(|i| shown(table.get(i, n))).ok_or(Fault::Na)
        });
        made.into()
    }))
}

/// An empty cell that is asked for is a zero.
fn shown(v: &Value) -> Value {
    if v.is_empty() { 0f64.into() } else { v.clone() }
}

fn match_(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let row = r.grid_of(&g[1])?;
    if let [Value::Fault(f)] = &row.values[..] {
        return Err(*f);
    }
    let how = r.number_or(g, 2, 1.)?;
    one_row(&row)?;
    r.lift(&g[..1], |v| {
        let made = faulty(&v[0]).and_then(|()| {
            let found = match () {
                () if how == 0. => find(row.values.iter(), &v[0], Near::Like, false),
                () if how > 0. => halves(&row.values, &v[0]),
                // Sorted from the largest down.
                () => row
                    .values
                    .iter()
                    .take_while(|x| {
                        !matches!((x, &v[0]), (Value::Number(_), Value::Number(_)) | (Value::Text(_), Value::Text(_))) || !x.order(&v[0]).is_lt()
                    })
                    .count()
                    .checked_sub(1),
            };
            found.map(|i| i as f64 + 1.).ok_or(Fault::Na)
        });
        made.into()
    })
}

fn near_of(n: f64) -> Result<Near, Fault> {
    Ok(match n as i32 {
        0 => Near::Same,
        -1 => Near::Below,
        1 => Near::Above,
        2 => Near::Like,
        _ => return Err(Fault::Value),
    })
}

fn xmatch(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let row = r.grid_of(&g[1])?;
    let (near, back) = (near_of(r.number_or(g, 2, 0.)?)?, r.number_or(g, 3, 1.)? < 0.);
    one_row(&row)?;
    r.lift(&g[..1], |v| faulty(&v[0]).and_then(|()| find(row.values.iter(), &v[0], near, back).map(|i| i as f64 + 1.).ok_or(Fault::Na)).into())
}

fn xlookup(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let row = r.grid_of(&g[1])?;
    let (near, back) = (near_of(r.number_or(g, 4, 0.)?)?, r.number_or(g, 5, 1.)? < 0.);
    let down = row.columns == 1;
    one_row(&row)?;
    let from = r.got(&g[2]);
    let (rows, columns) = match &from {
        Got::Place(_, a) => (a.rows() as usize, a.columns() as usize),
        other => {
            let g = r.grid(other)?;
            (g.rows, g.columns)
        }
    };
    let what = r.got(&g[0]);
    let many = r.grid(&what)?;
    // The end of a whole column has nothing in it, and is not looked at.
    if if down { rows < row.rows } else { columns < row.columns } {
        return Err(Fault::Value);
    }
    let missing = |r: &mut Reckon| match g.get(3) {
        None | Some(Expr::Nothing) => Fault::Na.into(),
        Some(e) => r.got(e),
    };
    if many.values.len() == 1 {
        faulty(&many.values[0])?;
        let Some(i) = find(row.values.iter(), &many.values[0], near, back) else { return Ok(missing(r)) };
        // A whole row may be asked for, and stays a place that others can go on from.
        return Ok(match from {
            Got::Place(s, a) => {
                let i = i as u32;
                let (a, b) = if down {
                    (At::new(a.from.row + i, a.from.column), At::new(a.from.row + i, a.to.column))
                } else {
                    (At::new(a.from.row, a.from.column + i), At::new(a.to.row, a.from.column + i))
                };
                Got::Place(s, Area::new(a, b))
            }
            other => {
                let g = r.grid(&other)?;
                let g = if down {
                    Grid::new(1, g.columns, g.row(i).to_vec())
                } else {
                    Grid::new(g.rows, 1, (0..g.rows).map(|k| g.get(k, i).clone()).collect())
                };
                g.into()
            }
        });
    }
    let from = r.grid(&from)?;
    r.lifted = true;
    let missing = match missing(r) {
        Got::One(v) => v,
        _ => Fault::Na.into(),
    };
    // One row for each that is sought, if there is one column of those.
    let wide = if down && many.columns == 1 { from.columns } else { 1 };
    let mut all = vec![];
    for w in &many.values {
        let i = if matches!(w, Value::Fault(_)) { None } else { find(row.values.iter(), w, near, back) };
        for k in 0..wide {
            all.push(match i {
                Some(i) if down => shown(from.get(i, k)),
                Some(i) => shown(from.get(0, i)),
                None => missing.clone(),
            });
        }
    }
    Ok(Grid::new(many.rows, many.columns * wide, all).into())
}

fn lookup(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let table = r.grid_of(&g[1])?;
    let (row, made) = match g.get(2) {
        Some(e) => (table.values.clone(), r.grid_of(e)?.values.clone()),
        // Of a table the first row or column is looked at, whichever is longer, and the last gives the answer.
        None => {
            let t = if table.columns > table.rows { table.turned().into() } else { table };
            ((0..t.rows).map(|i| t.get(i, 0).clone()).collect(), (0..t.rows).map(|i| t.get(i, t.columns - 1).clone()).collect())
        }
    };
    r.lift(&g[..1], |v| faulty(&v[0]).and_then(|()| halves(&row, &v[0]).and_then(|i| made.get(i)).map(shown).ok_or(Fault::Na)).into())
}

fn index(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let from = r.got(&g[0]);
    let (rows, columns) = match &from {
        Got::Place(_, a) => (a.rows() as usize, a.columns() as usize),
        other => {
            let g = r.grid(other)?;
            (g.rows, g.columns)
        }
    };
    let (row, column) = (r.got(g.get(1).unwrap_or(&Expr::Nothing)), g.get(2).map(|e| r.got(e)));
    // In a single row, the one number counts across.
    let (row, column) = match column {
        None if rows == 1 && columns > 1 => (Got::One(1f64.into()), row),
        None => (row, Got::One(if columns == 1 { 1f64 } else { 0. }.into())),
        Some(c) => (row, c),
    };
    let single = |r: &Reckon, g: &Got| r.grid(g).ok().filter(|g| g.values.len() == 1).map(|g| g.values[0].clone());
    if let (Some(a), Some(b)) = (single(r, &row), single(r, &column)) {
        let (a, b) = (a.number()?.trunc(), b.number()?.trunc());
        if a < 0. || b < 0. {
            return Err(Fault::Value);
        }
        let (a, b) = (a as usize, b as usize);
        if a > rows || b > columns {
            return Err(Fault::Ref);
        }
        let (top, bottom) = if a == 0 { (0, rows - 1) } else { (a - 1, a - 1) };
        let (left, right) = if b == 0 { (0, columns - 1) } else { (b - 1, b - 1) };
        return Ok(match from {
            Got::Place(s, area) => {
                let at = |r: usize, c: usize| At::new(area.from.row + r as u32, area.from.column + c as u32);
                Got::Place(s, Area::new(at(top, left), at(bottom, right)))
            }
            other => {
                let g = r.grid(&other)?;
                let values = (top..=bottom).flat_map(|i| (left..=right).map(move |k| (i, k))).map(|(i, k)| g.get(i, k).clone()).collect();
                Grid::new(bottom + 1 - top, right + 1 - left, values).into()
            }
        });
    }
    let grid = r.grid(&from)?;
    Ok(r.each(&[row, column], |v| {
        let made = v[0].number().and_then(|a| Ok((a, v[1].number()?))).and_then(|(a, b)| {
            let (a, b) = (a.max(1.) as usize - 1, b.max(1.) as usize - 1);
            if a < grid.rows && b < grid.columns { Ok(grid.get(a, b).clone()) } else { Err(Fault::Ref) }
        });
        made.into()
    }))
}

fn offset(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let Got::Place(sheet, area) = r.got(&g[0]) else { return Err(Fault::Value) };
    let (down, right) = (r.number(&g[1])?.trunc() as i64, r.number(&g[2])?.trunc() as i64);
    let (high, wide) = (r.number_or(g, 3, f64::from(area.rows()))?.trunc() as i64, r.number_or(g, 4, f64::from(area.columns()))?.trunc() as i64);
    if high == 0 || wide == 0 {
        return Err(Fault::Ref);
    }
    let (row, column) = (i64::from(area.from.row) + down, i64::from(area.from.column) + right);
    let end = |from: i64, n: i64| if n > 0 { from + n - 1 } else { from + n + 1 };
    let at = |row: i64, column: i64| {
        let (r, c) = (u32::try_from(row).ok()?, u32::try_from(column).ok()?);
        (r < ROWS && c < COLUMNS).then(|| At::new(r, c))
    };
    let (a, b) = (at(row, column).ok_or(Fault::Ref)?, at(end(row, high), end(column, wide)).ok_or(Fault::Ref)?);
    Ok(Got::Place(sheet, Area::new(a, b)))
}

fn indirect(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let text = r.text(&g[0])?;
    if !r.truth_or(g, 1, true)? {
        return Err(Fault::Ref);
    }
    let f = crate::formula::read(&text).map_err(|_| Fault::Ref)?;
    match r.got(&f.expr) {
        p @ Got::Place(..) => Ok(p),
        _ => Err(Fault::Ref),
    }
}

fn address(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (row, column, how) = (r.number(&g[0])?, r.number(&g[1])?, r.number_or(g, 2, 1.)?);
    if row < 1. || column < 1. || row > f64::from(ROWS) || column > f64::from(COLUMNS) {
        return Err(Fault::Value);
    }
    let sheet = if g.len() > 4 { crate::formula::sheet_name(&r.text(&g[4])?) + "!" } else { String::new() };
    let (r_, c_) = (if how == 1. || how == 2. { "$" } else { "" }, if how == 1. || how == 3. { "$" } else { "" });
    Ok(format!("{sheet}{c_}{}{r_}{}", letters(column as u32 - 1), row as u32).into())
}

/// Row numbers, or column numbers, of a place.
fn counted(r: &mut Reckon, g: &[Expr], rows: bool) -> Result<Got, Fault> {
    let area = match g.first() {
        None | Some(Expr::Nothing) => Area::from(r.here.1),
        Some(e) => match r.got(e) {
            Got::Place(_, a) => a,
            Got::One(Value::Fault(f)) => return Err(f),
            _ => return Err(Fault::Value),
        },
    };
    let (from, n) = if rows { (area.from.row, area.rows()) } else { (area.from.column, area.columns()) };
    if n == 1 || r.old {
        return Ok((f64::from(from) + 1.).into());
    }
    r.lifted = true;
    let all: Vec<Value> = (from..from + n).map(|i| (f64::from(i) + 1.).into()).collect();
    let n = all.len();
    Ok(if rows { Grid::new(n, 1, all) } else { Grid::new(1, n, all) }.into())
}

fn size(r: &mut Reckon, g: &[Expr], rows: bool) -> Result<Got, Fault> {
    let n = match r.got(&g[0]) {
        Got::Place(_, a) => (if rows { a.rows() } else { a.columns() }) as usize,
        other => {
            let g = r.grid(&other)?;
            if rows { g.rows } else { g.columns }
        }
    };
    Ok((n as f64).into())
}

/// Rows of a grid as lists, or its columns.
fn lines(g: &Grid, by_column: bool) -> Vec<Vec<Value>> {
    if by_column {
        (0..g.columns).map(|c| (0..g.rows).map(|r| g.get(r, c).clone()).collect()).collect()
    } else {
        (0..g.rows).map(|r| g.row(r).to_vec()).collect()
    }
}

fn from_lines(all: Vec<Vec<Value>>, by_column: bool) -> Got {
    let g = Grid::from_rows(all);
    if by_column { g.turned() } else { g }.into()
}

fn filter(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let old = std::mem::replace(&mut r.old, false);
    let keep = r.grid_of(&g[1]);
    r.old = old;
    let keep = keep?;
    r.lifted = true;
    let by_column = !(keep.columns == 1 && keep.rows == grid.rows) && keep.rows == 1 && keep.columns == grid.columns;
    if !by_column && !(keep.columns == 1 && keep.rows == grid.rows) {
        return Err(Fault::Value);
    }
    let mut all = vec![];
    for (line, k) in lines(&grid, by_column).into_iter().zip(&keep.values) {
        if k.truth()? {
            all.push(line.iter().map(shown).collect());
        }
    }
    if all.is_empty() {
        return match g.get(2) {
            None | Some(Expr::Nothing) => Err(Fault::Calc),
            Some(e) => Ok(r.got(e)),
        };
    }
    Ok(from_lines(all, by_column))
}

/// What is empty comes last, whichever way it is sorted.
pub fn sort_order(a: &Value, b: &Value, down: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ if down => b.order(a),
        _ => a.order(b),
    }
}

fn sort(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let list = |r: &mut Reckon, i: usize| -> Result<Vec<f64>, Fault> {
        match g.get(i) {
            None | Some(Expr::Nothing) => Ok(vec![1.]),
            Some(e) => r.grid_of(e)?.values.iter().map(Value::number).collect(),
        }
    };
    let (by, way) = (list(r, 1)?, list(r, 2)?);
    let by_column = r.truth_or(g, 3, false)?;
    let mut all = lines(&grid, by_column);
    let most = all.first().map_or(0, Vec::len);
    if by.iter().any(|b| *b < 1. || *b as usize > most) || way.iter().any(|w| w.abs() != 1.) {
        return Err(Fault::Value);
    }
    all.sort_by(|a, b| {
        let mut keys =
            by.iter().enumerate().map(|(i, k)| sort_order(&a[*k as usize - 1], &b[*k as usize - 1], way.get(i).or(way.last()) == Some(&-1.)));
        keys.find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    });
    r.lifted = true;
    Ok(from_lines(all.into_iter().map(|l| l.iter().map(shown).collect()).collect(), by_column))
}

fn sortby(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let mut keys: Vec<(Arc<Grid>, bool)> = vec![];
    for two in g[1..].chunks(2) {
        let down = two.get(1).filter(|e| **e != Expr::Nothing).map_or(Ok(1.), |e| r.number(e))? == -1.;
        keys.push((r.grid_of(&two[0])?, down));
    }
    let by_column = keys[0].0.rows == 1 && grid.rows != 1;
    let n = if by_column { grid.columns } else { grid.rows };
    if keys.iter().any(|(k, _)| k.values.len() != n) {
        return Err(Fault::Value);
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| keys.iter().map(|(k, down)| sort_order(&k.values[*a], &k.values[*b], *down)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
    let all = lines(&grid, by_column);
    r.lifted = true;
    Ok(from_lines(order.into_iter().map(|i| all[i].iter().map(shown).collect()).collect(), by_column))
}

fn unique(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let (by_column, once) = (r.truth_or(g, 1, false)?, r.truth_or(g, 2, false)?);
    let same = |a: &[Value], b: &[Value]| a.iter().zip(b).all(|(a, b)| std::mem::discriminant(a) == std::mem::discriminant(b) && a.order(b).is_eq());
    let mut all: Vec<(Vec<Value>, usize)> = vec![];
    for line in lines(&grid, by_column) {
        match all.iter_mut().find(|(l, _)| same(l, &line)) {
            Some((_, n)) => *n += 1,
            None => all.push((line, 1)),
        }
    }
    all.retain(|(_, n)| !once || *n == 1);
    if all.is_empty() {
        return Err(Fault::Calc);
    }
    r.lifted = true;
    Ok(from_lines(all.into_iter().map(|(l, _)| l.iter().map(shown).collect()).collect(), by_column))
}

/// The first so many, or the last if there are less than none; or all but those.
fn some_of(n: usize, k: f64, drop: bool) -> Result<std::ops::Range<usize>, Fault> {
    let k = k.trunc();
    let m = (k.abs() as usize).min(n);
    let range = match (k >= 0., drop) {
        (true, false) => 0..m,
        (false, false) => n - m..n,
        (true, true) => m..n,
        (false, true) => 0..n - m,
    };
    if range.is_empty() { Err(Fault::Calc) } else { Ok(range) }
}

fn take(r: &mut Reckon, g: &[Expr], drop: bool) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let all = |n: usize| if drop { 0. } else { n as f64 };
    let (rows, columns) = (r.number_or(g, 1, all(grid.rows))?, r.number_or(g, 2, all(grid.columns))?);
    let (rows, columns) = (some_of(grid.rows, rows, drop)?, some_of(grid.columns, columns, drop)?);
    r.lifted = true;
    let values = rows.clone().flat_map(|i| columns.clone().map(move |k| (i, k))).map(|(i, k)| grid.get(i, k).clone()).collect();
    Ok(Grid::new(rows.len(), columns.len(), values).into())
}

fn stack(r: &mut Reckon, g: &[Expr], across: bool) -> Result<Got, Fault> {
    let grids = g.iter().map(|e| r.grid_of(e)).collect::<Result<Vec<_>, _>>()?;
    r.lifted = true;
    let wide = grids.iter().map(|g| if across { g.rows } else { g.columns }).max().unwrap_or(0);
    let mut all = vec![];
    for g in &grids {
        for mut line in lines(g, across) {
            line.resize(wide, Fault::Na.into());
            all.push(line);
        }
    }
    Ok(from_lines(all, across))
}

fn to_line(r: &mut Reckon, g: &[Expr], column: bool) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let (leave, by_column) = (r.number_or(g, 1, 0.)? as i32, r.truth_or(g, 2, false)?);
    let grid = if by_column { grid.turned().into() } else { grid };
    let left_out = |v: &Value| (leave & 1 != 0 && v.is_empty()) || (leave & 2 != 0 && matches!(v, Value::Fault(_)));
    let all: Vec<Value> = grid.values.iter().filter(|v| !left_out(v)).map(shown).collect();
    if all.is_empty() {
        return Err(Fault::Calc);
    }
    r.lifted = true;
    let n = all.len();
    Ok(if column { Grid::new(n, 1, all) } else { Grid::new(1, n, all) }.into())
}

fn choose_lines(r: &mut Reckon, g: &[Expr], columns: bool) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let all = lines(&grid, columns);
    let mut made = vec![];
    for e in &g[1..] {
        for v in &r.grid_of(e)?.values {
            let n = v.number()?.trunc();
            let i = if n < 0. { all.len() as f64 + n } else { n - 1. };
            made.push(all.get(i as usize).filter(|_| i >= 0.).ok_or(Fault::Value)?.clone());
        }
    }
    r.lifted = true;
    Ok(from_lines(made, columns))
}

fn wrap(r: &mut Reckon, g: &[Expr], columns: bool) -> Result<Got, Fault> {
    let grid = r.grid_of(&g[0])?;
    let n = r.number(&g[1])?.trunc();
    if n < 1. {
        return Err(Fault::Num);
    }
    let pad = if g.len() > 2 { r.value(&g[2]) } else { Fault::Na.into() };
    let all = one_row(&grid).map_err(|_| Fault::Value)?.chunks(n as usize).map(|c| {
        let mut c = c.to_vec();
        c.resize(n as usize, pad.clone());
        c
    });
    r.lifted = true;
    Ok(from_lines(all.collect(), columns))
}

fn choose(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    if let Got::Many(which) = r.got(&g[0]) {
        // CHOOSE({1,2}, A:A, C:C) puts columns side by side.
        let grids = g[1..].iter().map(|e| r.grid_of(e)).collect::<Result<Vec<_>, _>>()?;
        let rows = grids.iter().map(|g| g.rows).max().unwrap_or(1).max(which.rows);
        let values = (0..rows)
            .flat_map(|i| (0..which.columns).map(move |k| (i, k)))
            .map(|(i, k)| match which.wide(i, k).number() {
                Ok(n) if n >= 1. && (n as usize) <= grids.len() => grids[n as usize - 1].wide(i, k),
                Ok(_) => Fault::Value.into(),
                Err(f) => f.into(),
            })
            .collect();
        return Ok(Grid::new(rows, which.columns, values).into());
    }
    let n = r.number(&g[0])?.trunc();
    if n < 1. { Err(Fault::Value) } else { g.get(n as usize).map(|e| r.got(e)).ok_or(Fault::Value) }
}

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    ("ADDRESS", 2, 5, address),
    ("AREAS", 1, 1, |_, _| Ok(1f64.into())),
    ("CHOOSE", 2, MANY, choose),
    ("CHOOSECOLS", 2, MANY, |r, g| choose_lines(r, g, true)),
    ("CHOOSEROWS", 2, MANY, |r, g| choose_lines(r, g, false)),
    ("COLUMN", 0, 1, |r, g| counted(r, g, false)),
    ("COLUMNS", 1, 1, |r, g| size(r, g, false)),
    ("DROP", 2, 3, |r, g| take(r, g, true)),
    ("FILTER", 2, 3, filter),
    ("FORMULATEXT", 1, 1, |r, g| match r.got(&g[0]) {
        Got::Place(s, a) => r.book.formula((s, a.from)).map(|f| format!("={}", f.text).into()).ok_or(Fault::Na),
        _ => Err(Fault::Na),
    }),
    ("HLOOKUP", 3, 4, |r, g| vlookup(r, g, true)),
    ("HSTACK", 1, MANY, |r, g| stack(r, g, true)),
    ("HYPERLINK", 1, 2, |r, g| Ok(r.value(g.get(1).unwrap_or(&g[0])).into())),
    ("INDEX", 2, 4, index),
    ("INDIRECT", 1, 2, indirect),
    ("LOOKUP", 2, 3, lookup),
    ("MATCH", 2, 3, match_),
    ("OFFSET", 3, 5, offset),
    ("ROW", 0, 1, |r, g| counted(r, g, true)),
    ("ROWS", 1, 1, |r, g| size(r, g, true)),
    ("SHEET", 0, 1, |r, g| {
        let sheet = match g.first().map(|e| r.got(e)) {
            None => r.here.0,
            Some(Got::Place(s, _)) => s,
            Some(_) => return Err(Fault::Na),
        };
        Ok((r.book.sheet_number(sheet) as f64 + 1.).into())
    }),
    ("SHEETS", 0, 0, |r, _| Ok((r.book.sheets().len() as f64).into())),
    ("SORT", 1, 4, sort),
    ("SORTBY", 2, MANY, sortby),
    ("TAKE", 2, 3, |r, g| take(r, g, false)),
    ("TOCOL", 1, 3, |r, g| to_line(r, g, true)),
    ("TOROW", 1, 3, |r, g| to_line(r, g, false)),
    ("TRANSPOSE", 1, 1, |r, g| {
        r.lifted = true;
        Ok(r.grid_of(&g[0])?.turned().into())
    }),
    ("UNIQUE", 1, 3, unique),
    ("VLOOKUP", 3, 4, |r, g| vlookup(r, g, false)),
    ("VSTACK", 1, MANY, |r, g| stack(r, g, false)),
    ("WRAPCOLS", 2, 3, |r, g| wrap(r, g, true)),
    ("WRAPROWS", 2, 3, |r, g| wrap(r, g, false)),
    ("XLOOKUP", 3, 6, xlookup),
    ("XMATCH", 2, 4, xmatch),
];
