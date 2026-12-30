//! Days and times as numbers: whole days since the end of 1899, and the part of the day behind the point.

/// The day 1900 did not have but every spreadsheet does.
const NEVER: i64 = 60;

/// Days since 1970 of a day, in the calendar we use.
fn since_1970(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (y.div_euclid(400), y.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn from_1970(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let (era, of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year_of = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of = of_era - (365 * year_of + year_of / 4 - year_of / 100);
    let m = (5 * day_of + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (year_of + era * 400 + i64::from(month <= 2), month as u32, (day_of - (153 * m + 2) / 5 + 1) as u32)
}

const START: i64 = 25_569;

/// The number of a day. Months and days may be more than there are, as in the 14th month: they go on counting.
pub fn serial(year: i64, month: i64, day: i64) -> i64 {
    let (year, month) = (year + (month - 1).div_euclid(12), (month - 1).rem_euclid(12) + 1);
    let n = since_1970(year, month, 1) + day - 1 + START;
    if n <= NEVER { n - 1 } else { n }
}

pub fn date(serial: i64) -> (i64, u32, u32) {
    match serial {
        NEVER => (1900, 2, 29),
        n if n < NEVER => from_1970(n + 1 - START),
        n => from_1970(n - START),
    }
}

/// 0 for Sunday.
pub fn weekday(serial: i64) -> u32 {
    (serial - 1).rem_euclid(7) as u32
}

pub fn days_in(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Whether there is such a day.
pub fn is_day(year: i64, month: u32, day: u32) -> bool {
    (1900..=9999).contains(&year) && (1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day)
}

/// Hour, minute, second of the part behind the point, to the thousandth.
pub fn time(serial: f64) -> (u32, u32, u32, u32) {
    let ms = ((serial - serial.floor()) * 86_400_000.).round() as u64 % 86_400_000;
    ((ms / 3_600_000) as u32, (ms / 60_000 % 60) as u32, (ms / 1000 % 60) as u32, (ms % 1000) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_the_ones_everybody_has() {
        for (n, d) in [
            (1, (1900, 1, 1)),
            (59, (1900, 2, 28)),
            (61, (1900, 3, 1)),
            (45_658, (2025, 1, 1)),
            (46_386, (2026, 12, 30)),
            (2_958_465, (9999, 12, 31)),
        ] {
            assert_eq!(date(n), d);
            assert_eq!(serial(d.0, d.1.into(), d.2.into()), n);
        }
        assert_eq!(date(60), (1900, 2, 29));
        assert_eq!(serial(2026, 14, 1), serial(2027, 2, 1));
        assert_eq!(serial(2026, 3, 0), serial(2026, 2, 28));
        // The 30th of December 2026 is a Wednesday.
        assert_eq!(weekday(46_386), 3);
        assert_eq!(time(0.75), (18, 0, 0, 0));
    }
}
