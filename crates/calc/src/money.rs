//! Functions of loans, savings and what things are worth.

use crate::formula::Expr;
use crate::reckon::{Fun, Got, Reckon};
use crate::value::{Fault, Value};

const MANY: usize = 255;

/// The numbers a function is given, and what those are that were left out.
fn given(v: &[Value], or: &[f64]) -> Result<Vec<f64>, Fault> {
    (0..or.len()).map(|i| v.get(i).filter(|v| !v.is_empty()).map_or(Ok(or[i]), Value::number)).collect()
}

/// What is there at the end: from a sum `pv` now and `pmt` each time.
fn future(rate: f64, n: f64, pmt: f64, pv: f64, first: f64) -> f64 {
    if rate == 0. {
        return -(pv + pmt * n);
    }
    let grown = (1. + rate).powf(n);
    -(pv * grown + pmt * (1. + rate * first) * (grown - 1.) / rate)
}

fn payment(rate: f64, n: f64, pv: f64, fv: f64, first: f64) -> Result<f64, Fault> {
    if n == 0. {
        return Err(Fault::Num);
    }
    if rate == 0. {
        return Ok(-(pv + fv) / n);
    }
    let grown = (1. + rate).powf(n);
    Ok(-(pv * grown + fv) * rate / ((1. + rate * first) * (grown - 1.)))
}

/// Of one payment, the part that is interest.
fn interest(rate: f64, which: f64, n: f64, pv: f64, fv: f64, first: f64) -> Result<f64, Fault> {
    if which < 1. || which > n {
        return Err(Fault::Num);
    }
    let pmt = payment(rate, n, pv, fv, first)?;
    if first != 0. && which == 1. {
        return Ok(0.);
    }
    Ok(rate * if first != 0. { future(rate, which - 2., pmt, pv, 1.) - pmt } else { future(rate, which - 1., pmt, pv, 0.) })
}

/// Where a function is nothing: from a guess on, and by halves should that run away.
fn root(f: impl Fn(f64) -> f64, guess: f64) -> Result<f64, Fault> {
    let mut x = guess;
    for _ in 0..60 {
        let y = f(x);
        let step = (x.abs() * 1e-6).max(1e-7);
        let slope = (f(x + step) - y) / step;
        let next = x - y / slope;
        if !next.is_finite() || next <= -1. {
            break;
        }
        if (next - x).abs() < 1e-12 {
            return Ok(next);
        }
        x = next;
    }
    let steps: Vec<f64> = (0..400).map(|i| -0.999 + 1.05f64.powi(i) * 0.001).take_while(|x| *x < 1e4).collect();
    for w in steps.windows(2) {
        let (mut low, mut high) = (w[0], w[1]);
        let (a, b) = (f(low), f(high));
        if !a.is_finite() || !b.is_finite() || a.signum() == b.signum() {
            continue;
        }
        for _ in 0..200 {
            let mid = (low + high) / 2.;
            if f(mid).signum() == a.signum() { low = mid } else { high = mid }
        }
        return Ok((low + high) / 2.);
    }
    Err(Fault::Num)
}

fn npv(rate: f64, all: &[f64]) -> f64 {
    all.iter().rev().fold(0., |sum, v| (sum + v) / (1. + rate))
}

fn has_both(all: &[f64]) -> Result<(), Fault> {
    if all.iter().any(|v| *v > 0.) && all.iter().any(|v| *v < 0.) { Ok(()) } else { Err(Fault::Num) }
}

fn irr(r: &mut Reckon, g: &[Expr]) -> Result<Got, Fault> {
    let all = r.numbers(&g[..1])?;
    has_both(&all)?;
    let guess = r.number_or(g, 1, 0.1)?;
    root(|x| npv(x, &all), guess).map(Into::into)
}

fn dated(r: &mut Reckon, values: &Expr, days: &Expr) -> Result<Vec<(f64, f64)>, Fault> {
    let (values, days) = (r.numbers(std::slice::from_ref(values))?, r.numbers(std::slice::from_ref(days))?);
    if values.len() != days.len() || values.is_empty() {
        return Err(Fault::Num);
    }
    let first = days[0];
    Ok(values.into_iter().zip(days).map(|(v, d)| (v, (d - first) / 365.)).collect())
}

fn xnpv(rate: f64, all: &[(f64, f64)]) -> f64 {
    all.iter().map(|(v, years)| v / (1. + rate).powf(*years)).sum()
}

fn cumulated(v: &[Value], interest_part: bool) -> Result<f64, Fault> {
    let [rate, n, pv, from, to, first] = given(v, &[0.; 6])?[..] else { return Err(Fault::Value) };
    if rate <= 0. || n <= 0. || pv <= 0. || from < 1. || to < from || to > n {
        return Err(Fault::Num);
    }
    let pmt = payment(rate, n, pv, 0., first)?;
    let mut sum = 0.;
    let mut k = from;
    while k <= to {
        let i = interest(rate, k, n, pv, 0., first)?;
        sum += if interest_part { i } else { pmt - i };
        k += 1.;
    }
    Ok(sum)
}

/// Written off faster at first: so many times the even rate, on what is left.
fn declining(cost: f64, salvage: f64, life: f64, period: f64, factor: f64) -> Result<f64, Fault> {
    if cost < 0. || salvage < 0. || life <= 0. || period < 1. || period > life || factor <= 0. {
        return Err(Fault::Num);
    }
    let (mut left, mut last) = (cost, 0.);
    let mut k = 0.;
    while k < period {
        last = (left * (factor / life).min(1.)).min((left - salvage).max(0.));
        left -= last;
        k += 1.;
    }
    Ok(last)
}

macro_rules! of {
    ($or:expr, $does:expr) => {
        |r, g| {
            let does: fn(&[f64]) -> Result<f64, Fault> = $does;
            r.lift(g, |v| given(v, &$or).and_then(|n| does(&n)).and_then(|n| if n.is_finite() { Ok(n) } else { Err(Fault::Num) }).into())
        }
    };
}

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    ("CUMIPMT", 6, 6, |r, g| r.lift(g, |v| cumulated(v, true).into())),
    ("CUMPRINC", 6, 6, |r, g| r.lift(g, |v| cumulated(v, false).into())),
    ("DDB", 4, 5, of!([0., 0., 0., 0., 2.], |n| declining(n[0], n[1], n[2], n[3], n[4]))),
    (
        "EFFECT",
        2,
        2,
        of!([0., 0.], |n| if n[0] <= 0. || n[1] < 1. { Err(Fault::Num) } else { Ok((1. + n[0] / n[1].trunc()).powf(n[1].trunc()) - 1.) }),
    ),
    ("FV", 3, 5, of!([0.; 5], |n| Ok(future(n[0], n[1], n[2], n[3], n[4])))),
    ("IPMT", 4, 6, of!([0.; 6], |n| interest(n[0], n[1], n[2], n[3], n[4], n[5]))),
    ("IRR", 1, 2, irr),
    ("MIRR", 3, 3, |r, g| {
        let all = r.numbers(&g[..1])?;
        has_both(&all)?;
        let (pay, get) = (r.number(&g[1])?, r.number(&g[2])?);
        let n = all.len() as f64;
        let part = |sign: f64| all.iter().map(|v| if v * sign > 0. { *v } else { 0. }).collect::<Vec<_>>();
        let (inn, out) = (npv(get, &part(1.)) * (1. + get).powf(n), npv(pay, &part(-1.)) * (1. + pay));
        Ok(((-inn / out).powf(1. / (n - 1.)) - 1.).into())
    }),
    (
        "NOMINAL",
        2,
        2,
        of!([0., 0.], |n| if n[0] <= 0. || n[1] < 1. { Err(Fault::Num) } else { Ok(((1. + n[0]).powf(1. / n[1].trunc()) - 1.) * n[1].trunc()) }),
    ),
    (
        "NPER",
        3,
        5,
        of!([0.; 5], |n| {
            let (rate, pmt, pv, fv, first) = (n[0], n[1], n[2], n[3], n[4]);
            if rate == 0. {
                return if pmt == 0. { Err(Fault::Num) } else { Ok(-(pv + fv) / pmt) };
            }
            let each = pmt * (1. + rate * first) / rate;
            Ok(((each - fv) / (each + pv)).ln() / (1. + rate).ln())
        }),
    ),
    ("NPV", 2, MANY, |r, g| {
        let rate = r.number(&g[0])?;
        Ok(npv(rate, &r.numbers(&g[1..])?).into())
    }),
    ("PMT", 3, 5, of!([0.; 5], |n| payment(n[0], n[1], n[2], n[3], n[4]))),
    ("PPMT", 4, 6, of!([0.; 6], |n| Ok(payment(n[0], n[2], n[3], n[4], n[5])? - interest(n[0], n[1], n[2], n[3], n[4], n[5])?))),
    (
        "PV",
        3,
        5,
        of!([0.; 5], |n| {
            let (rate, count, pmt, fv, first) = (n[0], n[1], n[2], n[3], n[4]);
            if rate == 0. {
                return Ok(-(fv + pmt * count));
            }
            let grown = (1. + rate).powf(count);
            Ok(-(fv + pmt * (1. + rate * first) * (grown - 1.) / rate) / grown)
        }),
    ),
    ("RATE", 3, 6, of!([0., 0., 0., 0., 0., 0.1], |n| root(|x| future(x, n[0], n[1], n[2], n[4]) - n[3], n[5]))),
    ("SLN", 3, 3, of!([0.; 3], |n| if n[2] == 0. { Err(Fault::Div0) } else { Ok((n[0] - n[1]) / n[2]) })),
    (
        "SYD",
        4,
        4,
        of!([0.; 4], |n| if n[2] <= 0. || n[3] < 1. || n[3] > n[2] {
            Err(Fault::Num)
        } else {
            Ok((n[0] - n[1]) * (n[2] - n[3] + 1.) * 2. / (n[2] * (n[2] + 1.)))
        }),
    ),
    ("XIRR", 2, 3, |r, g| {
        let all = dated(r, &g[0], &g[1])?;
        has_both(&all.iter().map(|a| a.0).collect::<Vec<_>>())?;
        let guess = r.number_or(g, 2, 0.1)?;
        root(|x| xnpv(x, &all), guess).map(Into::into)
    }),
    ("XNPV", 3, 3, |r, g| {
        let rate = r.number(&g[0])?;
        Ok(xnpv(rate, &dated(r, &g[1], &g[2])?).into())
    }),
];
