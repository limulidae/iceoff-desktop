//! Functions that reckon.

use crate::format::rounded;
use crate::formula::Expr;
use crate::reckon::{Fun, Got, Reckon, power};
use crate::stats::{Sought, place_of, summed};
use crate::value::{Fault, Grid, Value};

const MANY: usize = 255;

macro_rules! one {
    ($does:expr) => {
        |r, g| {
            let does: fn(f64) -> Result<f64, Fault> = $does;
            r.lift(g, |v| v[0].number().and_then(does).into())
        }
    };
}

macro_rules! two {
    ($does:expr) => {
        |r, g| {
            let does: fn(f64, f64) -> Result<f64, Fault> = $does;
            r.lift(g, |v| v[0].number().and_then(|a| does(a, v.get(1).map_or(Ok(0.), Value::number)?)).into())
        }
    };
}

/// With so many places behind the point, or before it if there are less than none.
pub fn to_places(n: f64, places: f64, how: fn(f64) -> f64) -> Result<f64, Fault> {
    let places = places.trunc().clamp(-300., 300.) as i32;
    if places > 15 {
        return Ok(n);
    }
    let by = 10f64.powi(places.abs());
    let up = if places < 0 { n.abs() / by } else { n.abs() * by };
    // As in `rounded`: what is beyond fifteen digits is not meant.
    let near: f64 = format!("{up:.14e}").parse().unwrap_or(up);
    let whole = how(near);
    Ok(n.signum() * if places < 0 { whole * by } else { whole / by })
}

fn up_to(n: f64, step: f64, up: bool) -> f64 {
    if step == 0. {
        return 0.;
    }
    let q: f64 = format!("{:.13e}", n / step).parse().unwrap_or(n / step);
    let made = (if up { q.ceil() } else { q.floor() }) * step;
    format!("{made:.14e}").parse().unwrap_or(made)
}

fn factorial(n: f64) -> Result<f64, Fault> {
    if !(0. ..171.).contains(&n) { Err(Fault::Num) } else { Ok((1..=n as u64).map(|k| k as f64).product()) }
}

fn choices(n: f64, k: f64) -> Result<f64, Fault> {
    let (n, k) = (n.trunc(), k.trunc());
    if n < 0. || k < 0. || k > n {
        return Err(Fault::Num);
    }
    let k = k.min(n - k);
    Ok((1..=k as u64).fold(1., |all, i| all * (n - k + i as f64) / i as f64).round())
}

fn common(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a.trunc(), b.trunc());
    while b > 0. {
        (a, b) = (b, a % b);
    }
    a
}

fn whole_numbers(r: &mut Reckon, g: &[Expr], join: fn(f64, f64) -> f64) -> Result<Got, Fault> {
    let all = r.numbers(g)?;
    if all.iter().any(|n| *n < 0.) {
        return Err(Fault::Num);
    }
    Ok(all.into_iter().map(f64::trunc).reduce(join).unwrap_or(0.).into())
}

fn sumproduct(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    // Here everybody has always meant each with each.
    let old = std::mem::replace(&mut r.old, false);
    let grids = g.iter().map(|e| r.grid_of(e)).collect::<Result<Vec<_>, _>>();
    r.old = old;
    let grids = grids?;
    let (rows, columns) = (grids[0].rows, grids[0].columns);
    if grids.iter().any(|g| (g.rows, g.columns) != (rows, columns)) {
        return Err(Fault::Value);
    }
    let mut sum = 0.;
    for i in 0..rows * columns {
        let mut product = 1.;
        for g in &grids {
            product *= match &g.values[i] {
                Value::Number(n) => *n,
                Value::Fault(f) => return Err(*f),
                _ => 0.,
            };
        }
        sum += product;
    }
    Ok(sum.into())
}

/// What the numbers at the beginning of SUBTOTAL and AGGREGATE stand for.
const BY_NUMBER: [&str; 19] = [
    "AVERAGE",
    "COUNT",
    "COUNTA",
    "MAX",
    "MIN",
    "PRODUCT",
    "STDEV",
    "STDEVP",
    "SUM",
    "VAR",
    "VARP",
    "MEDIAN",
    "MODE",
    "LARGE",
    "SMALL",
    "PERCENTILE",
    "QUARTILE",
    "PERCENTILE.EXC",
    "QUARTILE.EXC",
];

fn subtotal(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let n = r.number(&g[0])? as usize;
    // From 101 on, rows that a person has hidden are left out too. Those a filter hides always are.
    let name = BY_NUMBER.get((n % 100).wrapping_sub(1)).filter(|_| (1..=11).contains(&(n % 100))).ok_or(Fault::Value)?;
    over_shown(r, name, &g[1..], n > 100, false, None)
}

fn aggregate(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (n, how) = (r.number(&g[0])? as usize, r.number(&g[1])? as usize);
    let name = BY_NUMBER.get(n.wrapping_sub(1)).ok_or(Fault::Value)?;
    let (from, k) = if n >= 14 { (&g[2..3], g.get(3)) } else { (&g[2..], None) };
    over_shown(r, name, from, matches!(how, 1 | 3 | 5 | 7), matches!(how, 2 | 3 | 6 | 7), k)
}

/// Another function over only those values that can be seen, and that are not such sums themselves.
fn over_shown(r: &mut Reckon, name: &str, g: &[Expr], hidden: bool, faults: bool, k: Option<&Expr>) -> Result<Got, Fault> {
    let mut all = vec![];
    for e in g {
        match r.got(e) {
            Got::Place(sheet, area) => r.book.each_in(sheet, area, |at, v| {
                let left_out = r.book.is_filtered(sheet, at.row) || hidden && r.book.is_hidden(sheet, at.row) || r.book.is_subtotal((sheet, at));
                if !left_out && !(faults && matches!(v, Value::Fault(_))) {
                    all.push(v.clone());
                }
            }),
            other => all.extend(r.grid(&other)?.values.iter().filter(|v| !(faults && matches!(v, Value::Fault(_)))).cloned()),
        }
    }
    let list = Expr::List(all.into_iter().map(|v| vec![v]).collect());
    let empty = matches!(&list, Expr::List(l) if l.is_empty());
    let given = [vec![if empty { Expr::Nothing } else { list }], k.cloned().into_iter().collect()].concat();
    r.got(&Expr::Call(name.into(), given)).pipe(Ok)
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}

impl Pipe for Got {}

/// Good enough to throw dice with.
fn chance() -> f64 {
    use std::cell::Cell;
    use std::time::{SystemTime, UNIX_EPOCH};
    thread_local!(static SEED: Cell<u64> = Cell::new(SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1));
    SEED.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

fn sequence(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (rows, columns) = (r.number_or(g, 0, 1.)?, r.number_or(g, 1, 1.)?);
    let (from, step) = (r.number_or(g, 2, 1.)?, r.number_or(g, 3, 1.)?);
    filled(rows, columns, |i| (from + step * i as f64).into())
}

pub fn filled(rows: f64, columns: f64, value: impl FnMut(usize) -> Value) -> Result<Got, Fault> {
    let (rows, columns) = (rows.trunc(), columns.trunc());
    if rows < 1. || columns < 1. || rows * columns > 2e6 {
        return Err(if rows * columns > 2e6 { Fault::Num } else { Fault::Calc });
    }
    let (rows, columns) = (rows as usize, columns as usize);
    Ok(Grid::new(rows, columns, (0..rows * columns).map(value).collect()).into())
}

fn sumif(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let sum = if g.len() > 2 { &g[2] } else { &g[0] };
    let of = place_of(r, sum)?;
    Sought::told(r, &g[..2], |book, sought| Ok(summed(book, of, sought)?.0))
}

fn sumifs(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let of = place_of(r, &g[0])?;
    Sought::told(r, &g[1..], |book, sought| Ok(summed(book, of, sought)?.0))
}

fn mmult(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let (a, b) = (r.grid_of(&g[0])?, r.grid_of(&g[1])?);
    if a.columns != b.rows {
        return Err(Fault::Value);
    }
    let mut all = Vec::with_capacity(a.rows * b.columns);
    for i in 0..a.rows {
        for j in 0..b.columns {
            let sum: Result<f64, Fault> = (0..a.columns).map(|k| Ok(a.get(i, k).number()? * b.get(k, j).number()?)).sum();
            all.push(sum.into());
        }
    }
    Ok(Grid::new(a.rows, b.columns, all).into())
}

fn log(n: f64, base: f64) -> Result<f64, Fault> {
    if n <= 0. || base <= 0. || base == 1. {
        return Err(if base == 1. { Fault::Div0 } else { Fault::Num });
    }
    let made = n.ln() / base.ln();
    // LOG(1000) is 3 and not a little less.
    Ok(if (made - made.round()).abs() < 1e-13 { made.round() } else { made })
}

fn remainder(a: f64, b: f64) -> Result<f64, Fault> {
    if b == 0. {
        return Err(Fault::Div0);
    }
    let left = a - b * (a / b).floor();
    Ok(if left.abs() >= b.abs() || (left / b).abs() < 1e-14 { 0. } else { format!("{left:.13e}").parse().unwrap_or(left) })
}

fn roman(n: f64) -> Result<Value, Fault> {
    let mut n = Some(n as i64).filter(|n| (0..4000).contains(n)).ok_or(Fault::Value)?;
    let signs = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut all = String::new();
    for (worth, sign) in signs {
        while n >= worth {
            all.push_str(sign);
            n -= worth;
        }
    }
    Ok(all.into())
}

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    ("ABS", 1, 1, one!(|n| Ok(n.abs()))),
    ("ACOS", 1, 1, one!(|n| Ok(n.acos()))),
    ("ACOSH", 1, 1, one!(|n| Ok(n.acosh()))),
    ("AGGREGATE", 3, MANY, aggregate),
    ("ASIN", 1, 1, one!(|n| Ok(n.asin()))),
    ("ASINH", 1, 1, one!(|n| Ok(n.asinh()))),
    ("ATAN", 1, 1, one!(|n| Ok(n.atan()))),
    ("ATAN2", 2, 2, two!(|x, y| if x == 0. && y == 0. { Err(Fault::Div0) } else { Ok(y.atan2(x)) })),
    ("ATANH", 1, 1, one!(|n| Ok(n.atanh()))),
    ("CEILING", 1, 2, |r, g| {
        r.lift(g, |v| {
            let made = v[0].number().and_then(|n| Ok((n, v.get(1).map_or(Ok(1.), Value::number)?)));
            made.and_then(|(n, step)| if n > 0. && step < 0. { Err(Fault::Num) } else { Ok(up_to(n, step, true)) }).into()
        })
    }),
    ("CEILING.MATH", 1, 3, |r, g| {
        r.lift(g, |v| {
            let of = |i: usize, or| v.get(i).filter(|v| !v.is_empty()).map_or(Ok(or), Value::number);
            v[0].number().and_then(|n| Ok(up_to(n, of(1, 1.)?.abs(), n >= 0. || of(2, 0.)? == 0.))).into()
        })
    }),
    ("COMBIN", 2, 2, two!(choices)),
    ("COS", 1, 1, one!(|n| Ok(n.cos()))),
    ("COSH", 1, 1, one!(|n| Ok(n.cosh()))),
    ("DEGREES", 1, 1, one!(|n| Ok(n.to_degrees()))),
    ("EVEN", 1, 1, one!(|n| Ok(n.signum() * (n.abs() / 2.).ceil() * 2.))),
    ("EXP", 1, 1, one!(|n| Ok(n.exp()))),
    ("FACT", 1, 1, one!(|n| factorial(n.trunc()))),
    ("FLOOR", 1, 2, |r, g| {
        r.lift(g, |v| {
            let made = v[0].number().and_then(|n| Ok((n, v.get(1).map_or(Ok(1.), Value::number)?)));
            made.and_then(|(n, step)| match () {
                () if n > 0. && step < 0. => Err(Fault::Num),
                () if step == 0. && n != 0. => Err(Fault::Div0),
                () => Ok(up_to(n, step, false)),
            })
            .into()
        })
    }),
    ("FLOOR.MATH", 1, 3, |r, g| {
        r.lift(g, |v| {
            let of = |i: usize, or| v.get(i).filter(|v| !v.is_empty()).map_or(Ok(or), Value::number);
            v[0].number().and_then(|n| Ok(up_to(n, of(1, 1.)?.abs(), n < 0. && of(2, 0.)? != 0.))).into()
        })
    }),
    ("GCD", 1, MANY, |r, g| whole_numbers(r, g, common)),
    ("INT", 1, 1, one!(|n| Ok(n.floor()))),
    ("LCM", 1, MANY, |r, g| whole_numbers(r, g, |a, b| if a == 0. || b == 0. { 0. } else { a / common(a, b) * b })),
    ("LN", 1, 1, one!(|n| if n > 0. { Ok(n.ln()) } else { Err(Fault::Num) })),
    ("LOG", 1, 2, |r, g| r.lift(g, |v| v[0].number().and_then(|n| log(n, v.get(1).map_or(Ok(10.), Value::number)?)).into())),
    ("LOG10", 1, 1, one!(|n| log(n, 10.))),
    ("MMULT", 2, 2, mmult),
    ("MOD", 2, 2, two!(remainder)),
    (
        "MROUND",
        2,
        2,
        two!(|n, step| match () {
            () if step == 0. => Ok(0.),
            () if n * step < 0. => Err(Fault::Num),
            () => Ok((n / step).round() * step),
        }),
    ),
    ("ODD", 1, 1, one!(|n| Ok(if n == 0. { 1. } else { n.signum() * (((n.abs() + 1.) / 2.).ceil() * 2. - 1.) }))),
    ("PERMUT", 2, 2, two!(|n, k| Ok(choices(n, k)? * factorial(k.trunc())?))),
    ("PI", 0, 0, |_, _| Ok(std::f64::consts::PI.into())),
    ("POWER", 2, 2, two!(power)),
    ("PRODUCT", 1, MANY, |r, g| r.numbers(g).map(|n| if n.is_empty() { 0. } else { n.iter().product::<f64>() }.into())),
    ("QUOTIENT", 2, 2, two!(|a, b| if b == 0. { Err(Fault::Div0) } else { Ok((a / b).trunc()) })),
    ("RADIANS", 1, 1, one!(|n| Ok(n.to_radians()))),
    ("RAND", 0, 0, |_, _| Ok(chance().into())),
    ("RANDARRAY", 0, 5, |r, g| {
        let (rows, columns) = (r.number_or(g, 0, 1.)?, r.number_or(g, 1, 1.)?);
        let (least, most, whole) = (r.number_or(g, 2, 0.)?, r.number_or(g, 3, 1.)?, r.truth_or(g, 4, false)?);
        filled(rows, columns, |_| {
            if whole { (least + (chance() * (most - least + 1.)).floor()).into() } else { (least + chance() * (most - least)).into() }
        })
    }),
    ("RANDBETWEEN", 2, 2, two!(|a, b| if b < a { Err(Fault::Num) } else { Ok(a.ceil() + (chance() * (b.floor() - a.ceil() + 1.)).floor()) })),
    ("ROMAN", 1, 2, |r, g| r.lift(&g[..1], |v| v[0].number().and_then(roman).into())),
    (
        "ROUND",
        1,
        2,
        two!(|n, p| if (0. ..=15.).contains(&p) { Ok(rounded(n, p as usize).parse().unwrap_or(n)) } else { to_places(n, p, f64::round) }),
    ),
    ("ROUNDDOWN", 1, 2, two!(|n, p| to_places(n, p, f64::floor))),
    ("ROUNDUP", 1, 2, two!(|n, p| to_places(n, p, f64::ceil))),
    ("SEQUENCE", 1, 4, sequence),
    ("SIGN", 1, 1, one!(|n| Ok(if n == 0. { 0. } else { n.signum() }))),
    ("SIN", 1, 1, one!(|n| Ok(n.sin()))),
    ("SINH", 1, 1, one!(|n| Ok(n.sinh()))),
    ("SQRT", 1, 1, one!(|n| if n < 0. { Err(Fault::Num) } else { Ok(n.sqrt()) })),
    ("SUBTOTAL", 2, MANY, subtotal),
    ("SUM", 1, MANY, |r, g| {
        let mut sum = Sum::default();
        r.values(g, |v, in_cell| {
            match v {
                Value::Number(n) => sum.add(*n),
                Value::Fault(f) => return Err(*f),
                v if !in_cell && !v.is_empty() => sum.add(v.number()?),
                _ => {}
            }
            Ok(())
        })?;
        Ok(sum.all().into())
    }),
    ("SUMIF", 2, 3, sumif),
    ("SUMIFS", 3, MANY, sumifs),
    ("SUMPRODUCT", 1, MANY, sumproduct),
    ("SUMSQ", 1, MANY, |r, g| Ok(r.numbers(g)?.iter().map(|n| n * n).sum::<f64>().into())),
    ("TAN", 1, 1, one!(|n| Ok(n.tan()))),
    ("TANH", 1, 1, one!(|n| Ok(n.tanh()))),
    ("TRUNC", 1, 2, two!(|n, p| to_places(n, p, f64::floor))),
];

/// A sum that keeps what is lost on the way: a thousand times 0.1 is 100.
#[derive(Default)]
pub struct Sum {
    sum: f64,
    lost: f64,
}

impl Sum {
    pub fn add(&mut self, n: f64) {
        let t = self.sum + n;
        self.lost += if self.sum.abs() >= n.abs() { (self.sum - t) + n } else { (n - t) + self.sum };
        self.sum = t;
    }

    pub fn all(&self) -> f64 {
        let all = self.sum + self.lost;
        if all.is_finite() { all } else { self.sum }
    }
}
