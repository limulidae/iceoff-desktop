//! Functions of days and hours.

use crate::date::{date, days_in, serial, time, weekday};
use crate::formula::Expr;
use crate::reckon::{Fun, Got, Reckon};
use crate::typed::number_in;
use crate::value::{Fault, Value};

const LAST: f64 = 2_958_465.;

fn day(v: &Value) -> Result<i64, Fault> {
    let n = v.number()?;
    if (0. ..LAST + 1.).contains(&n) { Ok(n.floor() as i64) } else { Err(Fault::Num) }
}

fn made(n: i64) -> Result<f64, Fault> {
    if (0..=LAST as i64).contains(&n) { Ok(n as f64) } else { Err(Fault::Num) }
}

fn months_on(from: i64, by: f64, end: bool) -> Result<f64, Fault> {
    let (y, m, d) = date(from);
    let to = y * 12 + i64::from(m) - 1 + by.trunc() as i64;
    let (y, m) = (to.div_euclid(12), to.rem_euclid(12) as u32 + 1);
    if !(1900..=9999).contains(&y) {
        return Err(Fault::Num);
    }
    let last = days_in(y, m);
    made(serial(y, m.into(), if end { last } else { d.min(last) }.into()))
}

fn datedif(v: &[Value]) -> Result<f64, Fault> {
    let (a, b, unit) = (day(&v[0])?, day(&v[1])?, v[2].text()?.to_ascii_uppercase());
    if a > b {
        return Err(Fault::Num);
    }
    let ((y1, m1, d1), (y2, m2, d2)) = (date(a), date(b));
    let months = (y2 - y1) * 12 + i64::from(m2) - i64::from(m1) - i64::from(d2 < d1);
    Ok(match &*unit {
        "Y" => months.div_euclid(12) as f64,
        "M" => months as f64,
        "D" => (b - a) as f64,
        "YM" => months.rem_euclid(12) as f64,
        "MD" => {
            let from = if d2 >= d1 { serial(y2, m2.into(), d1.into()) } else { serial(y2, i64::from(m2) - 1, d1.into()) };
            (b - from) as f64
        }
        "YD" => {
            let this = serial(y2, m1.into(), d1.into());
            (b - if this <= b { this } else { serial(y2 - 1, m1.into(), d1.into()) }) as f64
        }
        _ => return Err(Fault::Num),
    })
}

fn days360(a: i64, b: i64, european: bool) -> f64 {
    let ((y1, m1, mut d1), (y2, m2, mut d2)) = (date(a), date(b));
    if european {
        (d1, d2) = (d1.min(30), d2.min(30));
    } else {
        let is_last = |y, m, d| m == 2 && d == days_in(y, m);
        if is_last(y1, m1, d1) && is_last(y2, m2, d2) {
            d2 = 30;
        }
        if is_last(y1, m1, d1) || d1 == 31 {
            d1 = 30;
        }
        if d2 == 31 && d1 >= 30 {
            d2 = 30;
        }
    }
    ((y2 - y1) * 360 + (i64::from(m2) - i64::from(m1)) * 30 + i64::from(d2) - i64::from(d1)) as f64
}

fn yearfrac(v: &[Value]) -> Result<f64, Fault> {
    let (a, b) = (day(&v[0])?, day(&v[1])?);
    let (a, b) = (a.min(b), a.max(b));
    let days = (b - a) as f64;
    Ok(match v.get(2).map_or(Ok(0.), Value::number)? as i32 {
        0 => days360(a, b, false) / 360.,
        1 => {
            let ((y1, m1, d1), (y2, m2, d2)) = (date(a), date(b));
            let leap = |y| days_in(y, 2) == 29;
            let within_a_year = y1 == y2 || y2 == y1 + 1 && (m2, d2) <= (m1, d1);
            let year = if within_a_year {
                let has = if y1 == y2 { leap(y1) } else { leap(y1) && (m1, d1) <= (2, 29) || leap(y2) && (m2, d2) >= (2, 29) };
                if has { 366. } else { 365. }
            } else {
                (y1..=y2).map(|y| if leap(y) { 366. } else { 365. }).sum::<f64>() / (y2 - y1 + 1) as f64
            };
            days / year
        }
        2 => days / 360.,
        3 => days / 365.,
        4 => days360(a, b, true) / 360.,
        _ => return Err(Fault::Num),
    })
}

/// Which days of the week are free, from Monday on: a number that stands for two of them, or seven signs.
fn free(v: Option<Value>) -> Result<[bool; 7], Fault> {
    let days = |all: &[usize]| {
        let mut f = [false; 7];
        all.iter().for_each(|d| f[*d] = true);
        f
    };
    match v {
        None | Some(Value::Empty) => Ok(days(&[5, 6])),
        Some(Value::Text(t)) if t.len() == 7 && t.bytes().all(|b| matches!(b, b'0' | b'1')) => {
            let mut f = [false; 7];
            t.bytes().enumerate().for_each(|(i, b)| f[i] = b == b'1');
            if f.iter().all(|f| *f) { Err(Fault::Value) } else { Ok(f) }
        }
        Some(v) => match v.number()? as usize {
            n @ 1..=7 => Ok(days(&[(n + 4) % 7, (n + 5) % 7])),
            n @ 11..=17 => Ok(days(&[(n - 11 + 6) % 7])),
            _ => Err(Fault::Num),
        },
    }
}

fn holidays(r: &mut Reckon, e: Option<&Expr>) -> Result<Vec<i64>, Fault> {
    let mut all = vec![];
    if let Some(e) = e.filter(|e| **e != Expr::Nothing) {
        r.values(std::slice::from_ref(e), |v, _| {
            if !v.is_empty() {
                all.push(day(v)?);
            }
            Ok(())
        })?;
    }
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

fn networkdays(r: &mut Reckon, g: &[Expr], free: [bool; 7], off: Option<&Expr>) -> Result<Got, Fault> {
    let off = holidays(r, off)?;
    r.lift(&g[..2], |v| {
        let made = day(&v[0]).and_then(|a| Ok((a, day(&v[1])?))).map(|(a, b)| {
            let (from, to, sign) = if a <= b { (a, b, 1.) } else { (b, a, -1.) };
            let works = |d: i64| !free[(weekday(d) as usize + 6) % 7];
            let weeks = (to - from + 1) / 7;
            let in_week = free.iter().filter(|f| !**f).count() as i64;
            let rest = (from + weeks * 7..=to).filter(|d| works(*d)).count() as i64;
            let lost = off.iter().filter(|d| (from..=to).contains(d) && works(**d)).count() as i64;
            sign * (weeks * in_week + rest - lost) as f64
        });
        made.into()
    })
}

fn workday(r: &mut Reckon, g: &[Expr], free: [bool; 7], off: Option<&Expr>) -> Result<Got, Fault> {
    let off = holidays(r, off)?;
    r.lift(&g[..2], |v| {
        let made = day(&v[0]).and_then(|a| Ok((a, v[1].number()?.trunc() as i64))).and_then(|(mut d, n)| {
            let (step, mut left) = (n.signum(), n.abs());
            while left > 0 {
                d += step;
                if !(0..=LAST as i64).contains(&d) {
                    return Err(Fault::Num);
                }
                if !free[(weekday(d) as usize + 6) % 7] && off.binary_search(&d).is_err() {
                    left -= 1;
                }
            }
            made(d)
        });
        made.into()
    })
}

fn iso_week(d: i64) -> f64 {
    // The week its Thursday is in.
    let thursday = d - (i64::from(weekday(d)) + 6) % 7 + 3;
    let (y, ..) = date(thursday);
    ((thursday - serial(y, 1, 1)) / 7 + 1) as f64
}

fn weeknum(v: &[Value]) -> Result<f64, Fault> {
    let d = day(&v[0])?;
    let first = match v.get(1).map_or(Ok(1.), Value::number)? as i64 {
        1 | 17 => 0,
        2 | 11 => 1,
        n @ 12..=16 => n - 10,
        21 => return Ok(iso_week(d)),
        _ => return Err(Fault::Num),
    };
    let start = serial(date(d).0, 1, 1);
    let into = (i64::from(weekday(start)) - first).rem_euclid(7);
    Ok(((d - start + into) / 7 + 1) as f64)
}

pub fn now() -> f64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64());
    (since + crate::book::zone() as f64) / 86_400. + 25_569.
}

pub fn today() -> i64 {
    now().floor() as i64
}

pub fn this_year() -> i64 {
    date(now().floor() as i64).0
}

macro_rules! of_day {
    ($does:expr) => {
        |r, g| {
            let does: fn((i64, u32, u32)) -> f64 = $does;
            r.lift(g, |v| day(&v[0]).map(|d| does(if d == 0 { (1900, 1, 0) } else { date(d) })).into())
        }
    };
}

macro_rules! of_time {
    ($does:expr) => {
        |r, g| {
            let does: fn((u32, u32, u32, u32)) -> u32 = $does;
            r.lift(g, |v| {
                v[0].number().and_then(|n| if n < 0. { Err(Fault::Num) } else { Ok(f64::from(does(time((n * 86_400.).round() / 86_400.)))) }).into()
            })
        }
    };
}

pub const ALL: &[(&str, usize, usize, Fun)] = &[
    ("DATE", 3, 3, |r, g| {
        r.lift(g, |v| {
            let made = v[0].number().and_then(|y| Ok((y.trunc() as i64, v[1].number()?.trunc() as i64, v[2].number()?.trunc() as i64)));
            made.and_then(|(y, m, d)| {
                if !(0..10_000).contains(&y) || m.abs() > 200_000 {
                    Err(Fault::Num)
                } else {
                    self::made(serial(if y < 1900 { y + 1900 } else { y }, m, d))
                }
            })
            .into()
        })
    }),
    ("DATEDIF", 3, 3, |r, g| r.lift(g, |v| datedif(v).into())),
    ("DATEVALUE", 1, 1, |r, g| r.lift(g, |v| v[0].text().and_then(|t| number_in(&t).map(f64::floor).ok_or(Fault::Value)).into())),
    ("DAY", 1, 1, of_day!(|d| f64::from(d.2))),
    ("DAYS", 2, 2, |r, g| r.lift(g, |v| day(&v[0]).and_then(|b| Ok((b - day(&v[1])?) as f64)).into())),
    ("DAYS360", 2, 3, |r, g| r.lift(g, |v| day(&v[0]).and_then(|a| Ok(days360(a, day(&v[1])?, v.get(2).map_or(Ok(false), Value::truth)?))).into())),
    ("EDATE", 2, 2, |r, g| r.lift(g, |v| day(&v[0]).and_then(|d| months_on(d, v[1].number()?, false)).into())),
    ("EOMONTH", 2, 2, |r, g| r.lift(g, |v| day(&v[0]).and_then(|d| months_on(d, v[1].number()?, true)).into())),
    ("HOUR", 1, 1, of_time!(|t| t.0)),
    ("ISOWEEKNUM", 1, 1, |r, g| r.lift(g, |v| day(&v[0]).map(iso_week).into())),
    ("MINUTE", 1, 1, of_time!(|t| t.1)),
    ("MONTH", 1, 1, of_day!(|d| f64::from(d.1))),
    ("NETWORKDAYS", 2, 3, |r, g| networkdays(r, g, free(None)?, g.get(2))),
    ("NETWORKDAYS.INTL", 2, 4, |r, g| {
        let f = g.get(2).map(|e| r.value(e));
        networkdays(r, g, free(f)?, g.get(3))
    }),
    ("NOW", 0, 0, |_, _| Ok(now().into())),
    ("SECOND", 1, 1, of_time!(|t| t.2)),
    ("TIME", 3, 3, |r, g| {
        r.lift(g, |v| {
            let made = v[0].number().and_then(|h| Ok(h.trunc() * 3600. + v[1].number()?.trunc() * 60. + v[2].number()?.trunc()));
            made.and_then(|s| if s < 0. { Err(Fault::Num) } else { Ok(s / 86_400. % 1.) }).into()
        })
    }),
    ("TIMEVALUE", 1, 1, |r, g| r.lift(g, |v| v[0].text().and_then(|t| number_in(&t).map(f64::fract).ok_or(Fault::Value)).into())),
    ("TODAY", 0, 0, |_, _| Ok(now().floor().into())),
    ("WEEKDAY", 1, 2, |r, g| {
        r.lift(g, |v| {
            let made = day(&v[0]).and_then(|d| {
                let w = i64::from(weekday(d));
                Ok(match v.get(1).map_or(Ok(1.), Value::number)? as i64 {
                    1 | 17 => w + 1,
                    2 | 11 => (w + 6) % 7 + 1,
                    3 => (w + 6) % 7,
                    n @ 12..=16 => (w - (n - 10)).rem_euclid(7) + 1,
                    _ => return Err(Fault::Num),
                } as f64)
            });
            made.into()
        })
    }),
    ("WEEKNUM", 1, 2, |r, g| r.lift(g, |v| weeknum(v).into())),
    ("WORKDAY", 2, 3, |r, g| workday(r, g, free(None)?, g.get(2))),
    ("WORKDAY.INTL", 2, 4, |r, g| {
        let f = g.get(2).map(|e| r.value(e));
        workday(r, g, free(f)?, g.get(3))
    }),
    ("YEAR", 1, 1, of_day!(|d| d.0 as f64)),
    ("YEARFRAC", 2, 3, |r, g| r.lift(g, |v| yearfrac(v).into())),
];
