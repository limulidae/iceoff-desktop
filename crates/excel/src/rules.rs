//! Cells that look as what is in them says, as the file has them.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use iceoff_calc::{Area, At, Compare, Days, Formula, Has, Ink, Mark, Rule, Sheet, Signs, Style, When, area};
use iceoff_office::raw::{children, escaped, inside};
use iceoff_office::{child, said};
use roxmltree::{Document, Node};

use crate::looks::{Looks, dressed};
use crate::names::{from_file, to_file};
use crate::shift::{Shift, place};
use crate::tags::{Tags, plain};

fn number(n: Node, name: &str) -> Option<f64> {
    said(n, name).and_then(|s| s.trim().parse().ok())
}

fn is_on(n: Node, name: &str, usual: bool) -> bool {
    said(n, name).map_or(usual, |s| matches!(s, "1" | "true"))
}

fn formula(text: &str) -> Option<Formula> {
    iceoff_calc::read(&from_file(text.trim().trim_start_matches('='))).ok()
}

fn mark(n: Node) -> Option<Mark> {
    let val = || number(n, "val");
    Some(match said(n, "type")? {
        "min" | "autoMin" => Mark::Least,
        "max" | "autoMax" => Mark::Most,
        "percent" => Mark::Percent(val()?),
        "percentile" => Mark::Part(val()?),
        "num" => match val() {
            Some(n) => Mark::Number(n),
            None => Mark::Formula(formula(said(n, "val")?)?),
        },
        "formula" => Mark::Formula(formula(said(n, "val")?)?),
        _ => return None,
    })
}

fn signs(name: &str) -> Signs {
    match name {
        n if n.ends_with("ArrowsGray") => Signs::GreyArrows,
        n if n.ends_with("Arrows") || n.ends_with("Triangles") => Signs::Arrows,
        n if n.ends_with("RedToBlack") => Signs::RedToBlack,
        n if n.contains("Symbols") => Signs::Ticks,
        n if n.ends_with("Flags") => Signs::Flags,
        n if n.ends_with("Stars") => Signs::Stars,
        n if n.ends_with("Rating") || n.ends_with("Boxes") => Signs::Levels,
        n if n.ends_with("Quarters") => Signs::Quarters,
        _ => Signs::Dots,
    }
}

fn when(n: Node, looks: &Looks) -> Option<When> {
    let formulas = || n.children().filter(|c| c.tag_name().name() == "formula").filter_map(|c| formula(c.text()?)).collect::<Vec<_>>();
    let words = |how| Some(When::Words(how, said(n, "text")?.into()));
    let inner = |name: &str| child(n, name);
    let marks = |n: Node| n.children().filter(|c| c.tag_name().name() == "cfvo").map(mark).collect::<Option<Vec<_>>>();
    Some(match said(n, "type")? {
        "cellIs" => {
            let how = match said(n, "operator")? {
                "lessThan" => Compare::Less,
                "lessThanOrEqual" => Compare::AtMost,
                "equal" => Compare::Is,
                "notEqual" => Compare::IsNot,
                "greaterThanOrEqual" => Compare::AtLeast,
                "greaterThan" => Compare::More,
                "between" => Compare::Between,
                "notBetween" => Compare::Outside,
                _ => return None,
            };
            let with = formulas();
            if with.is_empty() {
                return None;
            }
            When::Compared(how, with)
        }
        "expression" => When::True(formulas().into_iter().next()?),
        "top10" => When::Top { least: is_on(n, "bottom", false), many: number(n, "rank")?, percent: is_on(n, "percent", false) },
        "aboveAverage" => {
            When::Mean { above: is_on(n, "aboveAverage", true), by: number(n, "stdDev").unwrap_or(0.), equal: is_on(n, "equalAverage", false) }
        }
        "duplicateValues" => When::Twice(true),
        "uniqueValues" => When::Twice(false),
        "containsText" => return words(Has::In),
        "notContainsText" => return words(Has::NotIn),
        "beginsWith" => return words(Has::First),
        "endsWith" => return words(Has::Last),
        "containsBlanks" => When::Blank(true),
        "notContainsBlanks" => When::Blank(false),
        "containsErrors" => When::Fault(true),
        "notContainsErrors" => When::Fault(false),
        "timePeriod" => When::Days(match said(n, "timePeriod")? {
            "yesterday" => Days::Yesterday,
            "today" => Days::Today,
            "tomorrow" => Days::Tomorrow,
            "last7Days" => Days::LastSeven,
            "lastWeek" => Days::Week(-1),
            "thisWeek" => Days::Week(0),
            "nextWeek" => Days::Week(1),
            "lastMonth" => Days::Month(-1),
            "thisMonth" => Days::Month(0),
            "nextMonth" => Days::Month(1),
            _ => return None,
        }),
        "colorScale" => {
            let s = inner("colorScale")?;
            let inks = s.children().filter(|c| c.tag_name().name() == "color").map(|c| looks.colours.of(c));
            When::Shade(marks(s)?.into_iter().zip(inks.collect::<Option<Vec<_>>>()?).collect())
        }
        "dataBar" => {
            let b = inner("dataBar")?;
            let mut m = marks(b)?.into_iter();
            When::Bar { alone: !is_on(b, "showValue", true), from: m.next()?, ink: looks.colours.of(child(b, "color")?)?, to: m.next()? }
        }
        "iconSet" => {
            let s = inner("iconSet")?;
            let equal = s.children().filter(|c| c.tag_name().name() == "cfvo").map(|c| is_on(c, "gte", true));
            When::Signs {
                alone: !is_on(s, "showValue", true),
                back: is_on(s, "reverse", false),
                from: marks(s)?.into_iter().zip(equal).collect(),
                kind: signs(said(s, "iconSet").unwrap_or("3TrafficLights1")),
            }
        }
        _ => return None,
    })
}

/// Reads all `<conditionalFormatting>` of a sheet. What is not known here stays in the file as it is.
pub fn read(all: &[&str], looks: &Looks) -> Vec<Rule> {
    const NAMES: &str = "xmlns:x=\"x\" xmlns:x14=\"x14\" xmlns:x14ac=\"x14ac\" xmlns:xm=\"xm\" xmlns:xr=\"xr\" xmlns:mc=\"mc\" xmlns:r=\"r\"";
    let mut made = vec![];
    let mut count = 0;
    for raw in all {
        let text = format!("<a {NAMES}>{raw}</a>");
        let Ok(d) = Document::parse(&text) else { continue };
        let Some(group) = d.root_element().first_element_child() else { continue };
        let areas: Vec<Area> = said(group, "sqref").unwrap_or_default().split_whitespace().filter_map(area).collect();
        for n in group.children().filter(|c| c.tag_name().name() == "cfRule") {
            let from = Some(count);
            count += 1;
            let Some(when) = when(n, looks).filter(|_| !areas.is_empty()) else { continue };
            let look = said(n, "dxfId").and_then(|i| looks.rules.get(i.parse::<usize>().ok()?)).cloned().unwrap_or_default();
            let turn = number(n, "priority").unwrap_or(1e6) as i64;
            made.push(Rule { areas: areas.clone(), from, look: Arc::new(look), stops: is_on(n, "stopIfTrue", false), turn, when });
        }
    }
    made.sort_by_key(|r| r.turn);
    made
}

/// Whether somebody has put rules in, taken some out, or changed what cells they are for.
pub fn is_other(now: &Sheet, before: &Sheet, shift: Option<&Shift>) -> bool {
    let known = |s: &Sheet| s.rules.iter().map(|r| r.from).collect::<Vec<_>>();
    let as_it_was = |r: &Rule| {
        let Some(was) = before.rules.iter().find(|b| b.from == r.from) else { return false };
        match shift {
            None => was.areas == r.areas,
            Some(s) => was.areas.iter().filter_map(|a| s.area(now.id, *a)).collect::<Vec<_>>() == r.areas,
        }
    };
    // Rules whose cells have all gone are taken out by whoever takes the cells out.
    let gone = |b: &&Rule| shift.is_none_or(|s| b.areas.iter().any(|a| s.area(now.id, *a).is_some()));
    now.rules.iter().any(|r| r.from.is_none()) || known(now).len() != before.rules.iter().filter(gone).count() || !now.rules.iter().all(as_it_was)
}

pub fn where_(areas: &[Area]) -> String {
    areas.iter().map(|a| place(*a)).collect::<Vec<_>>().join(" ")
}

/// All `<conditionalFormatting>` of a sheet anew, and the ids of those that are told more of elsewhere and have gone.
pub fn write(old: &[&str], now: &Sheet, before: &Sheet, shift: Option<&Shift>, marks: &HashMap<Style, u32>, of: &str) -> (String, Vec<String>) {
    let mut made = String::new();
    let mut gone = vec![];
    // Numbers of turns begin with one.
    let by = 1 - now.rules.iter().map(|r| r.turn).min().unwrap_or(1).min(1);
    let shifted = |xml: &str| shift.map_or_else(|| xml.to_owned(), |s| s.xml(now.id, xml));
    for r in now.rules.iter().filter(|r| r.from.is_none()) {
        let one = rule(r, marks);
        let _ = write!(
            made,
            "<conditionalFormatting{of} sqref=\"{}\">{}</conditionalFormatting>",
            where_(&r.areas),
            dressed(&one, &[("priority", Some((r.turn + by).to_string()))])
        );
    }
    let mut count = 0;
    for group in old {
        let own = inside(group);
        let open = &group[..group.find('>').map_or(0, |i| i + 1)];
        let close = group.rfind("</").map_or("", |i| &group[i..]);
        for (name, at) in children(own) {
            let raw = &own[at];
            if name != "cfRule" {
                continue;
            }
            let from = Some(count);
            count += 1;
            let whole = shifted(&format!("{open}{raw}{close}"));
            if whole.is_empty() {
                continue;
            }
            let Some(was) = before.rules.iter().find(|r| r.from == from) else {
                let turn = Tags::new(raw).next().and_then(|t| t.number::<i64>("priority")).map(|p| (p + by).to_string());
                made.push_str(&whole.replacen(raw_open(&whole), &crate::looks::with(raw_open(&whole), &[("priority", turn)]), 1));
                continue;
            };
            let Some(r) = now.rules.iter().find(|r| r.from == from) else {
                gone.extend(raw.split("id>").nth(1).and_then(|t| t.split('<').next()).filter(|t| t.starts_with('{')).map(str::to_owned));
                continue;
            };
            let mut one = inside(&whole).to_owned();
            // Its formulas are written for the first cell.
            let first =
                Rule { areas: was.areas.iter().filter_map(|a| shift.map_or(Some(*a), |s| s.area(now.id, *a))).collect(), ..r.clone() }.first();
            let by_cells = (i64::from(r.first().row) - i64::from(first.row), i64::from(r.first().column) - i64::from(first.column));
            if by_cells != (0, 0) {
                let within = inside(&one).to_owned();
                for (_, at) in children(&within).into_iter().filter(|c| c.0 == "formula") {
                    let text = inside(&within[at.clone()]);
                    if let Some(f) = formula(&plain(text)) {
                        let new = within[at.clone()].replacen(text, &escaped(&to_file(&f.moved(by_cells.0, by_cells.1).text)), 1);
                        one = one.replacen(&within[at], &new, 1);
                    }
                }
            }
            let turn = Some((r.turn + by).to_string());
            let _ = write!(made, "{}{}{close}", crate::looks::with(open, &[("sqref", Some(where_(&r.areas)))]), dressed(&one, &[("priority", turn)]));
        }
    }
    (made, gone)
}

/// The first tag of the rule in a group of one.
fn raw_open(group: &str) -> &str {
    let own = inside(group);
    &own[..own.find('>').map_or(0, |i| i + 1)]
}

fn ink([r, g, b]: Ink) -> String {
    format!("<color rgb=\"FF{r:02X}{g:02X}{b:02X}\"/>")
}

fn value(m: &Mark, equal: bool) -> String {
    let or = if equal { "" } else { " gte=\"0\"" };
    match m {
        Mark::Least => "<cfvo type=\"min\"/>".into(),
        Mark::Most => "<cfvo type=\"max\"/>".into(),
        Mark::Number(n) => format!("<cfvo type=\"num\" val=\"{n}\"{or}/>"),
        Mark::Percent(n) => format!("<cfvo type=\"percent\" val=\"{n}\"{or}/>"),
        Mark::Part(n) => format!("<cfvo type=\"percentile\" val=\"{n}\"{or}/>"),
        Mark::Formula(f) => format!("<cfvo type=\"formula\" val=\"{}\"{or}/>", escaped(&to_file(&f.text))),
    }
}

/// A rule nobody but iceoff has written yet.
fn rule(r: &Rule, marks: &HashMap<Style, u32>) -> String {
    let look = marks.get(&*r.look).map(|i| format!(" dxfId=\"{i}\"")).unwrap_or_default();
    let at: At = r.first();
    let f = |t: &str| format!("<formula>{}</formula>", escaped(t));
    let quoted = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let (kind, more, inner) = match &r.when {
        When::Compared(how, with) => {
            let how = match how {
                Compare::Less => "lessThan",
                Compare::AtMost => "lessThanOrEqual",
                Compare::Is => "equal",
                Compare::IsNot => "notEqual",
                Compare::AtLeast => "greaterThanOrEqual",
                Compare::More => "greaterThan",
                Compare::Between => "between",
                Compare::Outside => "notBetween",
            };
            ("cellIs", format!(" operator=\"{how}\""), with.iter().map(|w| f(&to_file(&w.text))).collect())
        }
        When::True(t) => ("expression", String::new(), f(&to_file(&t.text))),
        When::Top { many, percent, least } => {
            let more = format!("{}{} rank=\"{many}\"", if *percent { " percent=\"1\"" } else { "" }, if *least { " bottom=\"1\"" } else { "" });
            ("top10", more, String::new())
        }
        When::Mean { above, equal, by } => {
            let mut more = String::new();
            for (is, text) in [(!*above, " aboveAverage=\"0\""), (*equal, " equalAverage=\"1\"")] {
                if is {
                    more.push_str(text);
                }
            }
            if *by != 0. {
                let _ = write!(more, " stdDev=\"{by}\"");
            }
            ("aboveAverage", more, String::new())
        }
        When::Twice(more) => (if *more { "duplicateValues" } else { "uniqueValues" }, String::new(), String::new()),
        When::Words(how, t) => {
            let q = quoted(t);
            let (kind, how, text) = match how {
                Has::In => ("containsText", "containsText", format!("NOT(ISERROR(SEARCH({q},{at})))")),
                Has::NotIn => ("notContainsText", "notContains", format!("ISERROR(SEARCH({q},{at}))")),
                Has::First => ("beginsWith", "beginsWith", format!("LEFT({at},LEN({q}))={q}")),
                Has::Last => ("endsWith", "endsWith", format!("RIGHT({at},LEN({q}))={q}")),
            };
            (kind, format!(" operator=\"{how}\" text=\"{}\"", escaped(t)), f(&text))
        }
        When::Blank(is) => {
            (if *is { "containsBlanks" } else { "notContainsBlanks" }, String::new(), f(&format!("LEN(TRIM({at})){}0", if *is { "=" } else { ">" })))
        }
        When::Fault(is) => {
            let test = if *is { format!("ISERROR({at})") } else { format!("NOT(ISERROR({at}))") };
            (if *is { "containsErrors" } else { "notContainsErrors" }, String::new(), f(&test))
        }
        When::Days(_) => ("expression", String::new(), f("FALSE")),
        When::Shade(all) => {
            let marks: String = all.iter().map(|(m, _)| value(m, true)).collect();
            let inks: String = all.iter().map(|(_, c)| ink(*c)).collect();
            ("colorScale", String::new(), format!("<colorScale>{marks}{inks}</colorScale>"))
        }
        When::Bar { from, to, ink: c, alone } => {
            let hides = if *alone { " showValue=\"0\"" } else { "" };
            ("dataBar", String::new(), format!("<dataBar{hides}>{}{}{}</dataBar>", value(from, true), value(to, true), ink(*c)))
        }
        When::Signs { kind, from, back, alone } => {
            let n = from.len();
            let name = match (kind, n) {
                (Signs::Arrows, _) => format!("{n}Arrows"),
                (Signs::GreyArrows, _) => format!("{n}ArrowsGray"),
                (Signs::Ticks, _) => "3Symbols2".into(),
                (Signs::Flags, _) => "3Flags".into(),
                (Signs::RedToBlack, _) => "4RedToBlack".into(),
                (Signs::Quarters, _) => "5Quarters".into(),
                (Signs::Levels, _) => format!("{n}Rating"),
                (_, 4) => "4TrafficLights".into(),
                _ => "3TrafficLights1".into(),
            };
            let more = format!("{}{}", if *back { " reverse=\"1\"" } else { "" }, if *alone { " showValue=\"0\"" } else { "" });
            let marks: String = from.iter().map(|(m, e)| value(m, *e)).collect();
            ("iconSet", String::new(), format!("<iconSet iconSet=\"{name}\"{more}>{marks}</iconSet>"))
        }
    };
    let look = if matches!(r.when, When::Shade(_) | When::Bar { .. } | When::Signs { .. }) { String::new() } else { look };
    let stops = if r.stops { " stopIfTrue=\"1\"" } else { "" };
    if inner.is_empty() {
        format!("<cfRule type=\"{kind}\"{look} priority=\"1\"{stops}{more}/>")
    } else {
        format!("<cfRule type=\"{kind}\"{look} priority=\"1\"{stops}{more}>{inner}</cfRule>")
    }
}

/// The end of a sheet without what it says of a rule that has gone.
pub fn without(ext: &str, id: &str) -> String {
    let Some(at) = ext.find(&format!("id=\"{id}\"")) else { return ext.to_owned() };
    let mut tags = Tags::new(ext);
    let mut around = None;
    while let Some(t) = tags.next() {
        if t.name == "conditionalFormatting" && t.is == crate::tags::Is::Open {
            tags.over(&t);
            if (t.at.start..tags.at).contains(&at) {
                around = Some(t.at.start..tags.at);
                break;
            }
        }
    }
    let Some(r) = around else { return ext.to_owned() };
    without_empty(&format!("{}{}", &ext[..r.start], &ext[r.end..]), &["conditionalFormattings", "ext", "extLst"])
}

/// A list with nothing in it is one that Excel does not take.
pub fn without_empty(xml: &str, names: &[&str]) -> String {
    let mut made = xml.to_owned();
    for name in names {
        let mut tags = Tags::new(&made);
        let mut empty = None;
        while let Some(t) = tags.next() {
            if t.name == *name && t.is == crate::tags::Is::Open {
                let from = tags.at;
                if tags.over(&t).trim().is_empty() {
                    empty = Some(t.at.start..tags.at);
                    break;
                }
                tags.at = from;
            }
        }
        if let Some(e) = empty {
            made.replace_range(e, "");
        }
    }
    made
}
