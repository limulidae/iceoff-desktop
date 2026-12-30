//! What rows of a sheet or a table are looked at, as the file says it.

use std::fmt::Write as _;

use std::sync::Arc;

use iceoff_calc::{Area, Filter, Only, Sheet, Span, area};
use iceoff_office::raw::{children, inside};

use crate::shift::place;
use crate::tags::{Is, Tags, letters, written};

const SIGNS: [(&str, &str); 6] =
    [("greaterThanOrEqual", ">="), ("lessThanOrEqual", "<="), ("notEqual", "<>"), ("greaterThan", ">"), ("lessThan", "<"), ("equal", "=")];

/// Reads `<autoFilter>`, all of it.
pub fn read(xml: &str) -> Option<Filter> {
    let first = Tags::new(xml).next()?;
    let area = area(&first.get("ref")?)?;
    let mut only = vec![];
    let own = inside(xml);
    for (name, at) in children(own) {
        if name != "filterColumn" {
            continue;
        }
        let raw = &own[at];
        let Some(n) = Tags::new(raw).next().and_then(|t| t.number::<u32>("colId")) else { continue };
        let column = area.from.column + n;
        if column <= area.to.column
            && let Some(o) = asked(inside(raw))
        {
            only.push((column, o));
        }
    }
    only.sort_by_key(|o| o.0);
    only.dedup_by_key(|o| o.0);
    Some(Filter { area, only, table: None })
}

/// What stands in a `<filterColumn>`.
fn asked(raw: &str) -> Option<Only> {
    let other = || Some(Only::Else(raw.into()));
    let mut tags = Tags::new(raw);
    let first = tags.next()?;
    match first.name {
        "filters" => {
            let (mut texts, mut days) = (vec![], vec![]);
            for t in tags.filter(|t| t.is != Is::Close) {
                match t.name {
                    "filter" => texts.push(letters(&t.get("val")?).into()),
                    "dateGroupItem" => {
                        let year = t.number("year")?;
                        let part = |n: &str| t.number::<u32>(n);
                        days.push(match t.get("dateTimeGrouping").as_deref() {
                            Some("year") => Span { day: None, month: None, year },
                            Some("month") => Span { day: None, month: Some(part("month")?), year },
                            Some("day") => Span { day: Some(part("day")?), month: Some(part("month")?), year },
                            _ => return other(),
                        });
                    }
                    _ => return other(),
                }
            }
            Some(Only::These { blank: first.is_on("blank"), days, texts })
        }
        "customFilters" => {
            let mut tests = vec![];
            for t in tags.filter(|t| t.is != Is::Close) {
                let how = t.get("operator");
                let sign = SIGNS.iter().find(|s| s.0 == how.as_deref().unwrap_or("equal"))?.1;
                let val = t.get("val")?;
                // A space stands for nothing.
                tests.push(format!("{sign}{}", if &*val == " " { "".into() } else { letters(&val) }).into());
            }
            if tests.is_empty() { None } else { Some(Only::Like { all: first.is_on("and") || tests.len() == 1, tests }) }
        }
        "top10" => {
            let is_least = first.get("top").is_some_and(|t| matches!(&*t, "0" | "false"));
            Some(Only::Top { least: is_least, many: first.number("val")?, percent: first.is_on("percent") })
        }
        "dynamicFilter" => match first.get("type").as_deref() {
            Some("aboveAverage") => Some(Only::Mean { above: true }),
            Some("belowAverage") => Some(Only::Mean { above: false }),
            _ => other(),
        },
        _ => other(),
    }
}

/// Writes it, over what stood there before if there was something.
pub fn write(f: &Filter, old: Option<&str>, of: &str) -> String {
    let mut all: Vec<(u32, String)> = vec![];
    let mut rest = String::new();
    if let Some(old) = old {
        let same = Tags::new(old)
            .next()
            .and_then(|t| t.get("ref").and_then(|r| area(&r)))
            .is_some_and(|a| (a.from.column, a.to.column) == (f.area.from.column, f.area.to.column));
        let own = inside(old);
        for (name, at) in children(own) {
            let raw = &own[at];
            if name != "filterColumn" {
                rest.push_str(raw);
            } else if same
                && inside(raw).is_empty()
                && let Some(n) = Tags::new(raw).next().and_then(|t| t.number::<u32>("colId"))
                && f.only.iter().all(|o| o.0 != f.area.from.column + n)
            {
                // It only says that a heading has no button.
                all.push((n, raw.to_owned()));
            }
        }
    }
    for (column, only) in &f.only {
        let n = column - f.area.from.column;
        all.push((n, format!("<filterColumn colId=\"{n}\">{}</filterColumn>", asks(only))));
    }
    all.sort_by_key(|a| a.0);
    let all: String = all.into_iter().map(|a| a.1).collect();
    if all.is_empty() && rest.is_empty() {
        return format!("<autoFilter{of} ref=\"{}\"/>", place(f.area));
    }
    format!("<autoFilter{of} ref=\"{}\">{all}{rest}</autoFilter>", place(f.area))
}

/// Rows that are hidden where something is asked for are hidden by that.
pub fn take(s: &mut Sheet, f: Filter) {
    let Area { from, to } = f.area;
    if f.is_on() && from.row < to.row {
        for (_, row) in s.rows.range_mut(from.row + 1..=to.row).filter(|(_, r)| r.hidden) {
            let row = Arc::make_mut(row);
            (row.hidden, row.filtered) = (false, true);
        }
    }
    s.filters.push(f);
}

fn asks(only: &Only) -> String {
    let said = |t: &str| written(t).replace('"', "&quot;");
    match only {
        Only::These { texts, days, blank } => {
            let mut all = String::new();
            for t in texts {
                let _ = write!(all, "<filter val=\"{}\"/>", said(t));
            }
            for d in days {
                let _ = write!(all, "<dateGroupItem year=\"{}\"", d.year);
                let _ = d.month.map(|m| write!(all, " month=\"{m}\""));
                let _ = d.day.map(|m| write!(all, " day=\"{m}\""));
                let kind = if d.day.is_some() {
                    "day"
                } else if d.month.is_some() {
                    "month"
                } else {
                    "year"
                };
                let _ = write!(all, " dateTimeGrouping=\"{kind}\"/>");
            }
            format!("<filters{}>{all}</filters>", if *blank { " blank=\"1\"" } else { "" })
        }
        Only::Like { all, tests } => {
            let one = |t: &Arc<str>| {
                let (name, val) = SIGNS.iter().find_map(|(n, s)| Some((*n, t.strip_prefix(s)?))).unwrap_or(("equal", t));
                let how = if name == "equal" { String::new() } else { format!(" operator=\"{name}\"") };
                // Nothing is written as a space.
                format!("<customFilter{how} val=\"{}\"/>", said(if val.is_empty() { " " } else { val }))
            };
            let and = if *all && tests.len() > 1 { " and=\"1\"" } else { "" };
            format!("<customFilters{and}>{}</customFilters>", tests.iter().map(one).collect::<String>())
        }
        Only::Top { many, percent, least } => {
            let (top, percent) = (if *least { " top=\"0\"" } else { "" }, if *percent { " percent=\"1\"" } else { "" });
            format!("<top10{top}{percent} val=\"{many}\"/>")
        }
        Only::Mean { above } => format!("<dynamicFilter type=\"{}\"/>", if *above { "aboveAverage" } else { "belowAverage" }),
        Only::Else(raw) => raw.to_string(),
    }
}
