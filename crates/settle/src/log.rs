use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Where iceoff keeps what it needs itself.
pub fn own_folder() -> PathBuf {
    std::env::var_os("ICEOFF_OWN").map_or_else(|| dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("iceoff"), PathBuf::from)
}

pub fn log_file() -> PathBuf {
    own_folder().join("install.log")
}

/// Writes down a step of installing, updating or removing.
pub fn log(line: impl AsRef<str>) {
    let file = log_file();
    let _ = fs::create_dir_all(own_folder());
    // The last few times are enough.
    if file.metadata().is_ok_and(|m| m.len() > 200_000)
        && let Ok(old) = fs::read_to_string(&file)
    {
        let mut from = old.len() - 60_000;
        while !old.is_char_boundary(from) {
            from += 1;
        }
        let _ = fs::write(&file, &old[from..]);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let line = format!("{} {}\n", stamp(now), line.as_ref().trim_end());
    eprint!("{line}");
    let _ = fs::OpenOptions::new().append(true).create(true).open(file).and_then(|mut f| f.write_all(line.as_bytes()));
}

/// Seconds since 1970 as 2026-12-30 04:50:00, in universal time.
fn stamp(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Days since the first of March of the year 0, in turns of 400 years.
    let z = days + 719_468;
    let (era, of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year_of = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of = of_era - (365 * year_of + year_of / 4 - year_of / 100);
    let m = (5 * day_of + 2) / 153;
    let (day, month) = (day_of - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let year = year_of + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02} {:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn days_are_counted_right() {
        assert_eq!(super::stamp(0), "1970-01-01 00:00:00");
        assert_eq!(super::stamp(951_827_696), "2000-02-29 12:34:56");
        assert_eq!(super::stamp(1_798_606_800), "2026-12-30 05:00:00");
    }
}
