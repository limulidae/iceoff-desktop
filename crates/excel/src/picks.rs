//! Lists that cells are chosen from, as the file has them. Everything else a file asks of its cells is kept as it is.

use std::fmt::Write as _;
use std::sync::Arc;

use iceoff_calc::{Area, List, Pick, Sheet};
use iceoff_office::raw::{children, escaped, inside};

use crate::looks::with;
use crate::names::{from_file, to_file};
use crate::rules::where_;
use crate::shift::Shift;
use crate::tags::{Is, Tags, plain};

/// Those that only newer Excels know, because their list is on another sheet, are counted from here on.
const NEWER: u32 = 100_000;

fn places(text: &str) -> Vec<Area> {
    text.split_whitespace().filter_map(iceoff_calc::area).collect()
}

/// `"a,b"` is a list of words, and anything else a formula.
fn list(text: &str) -> List {
    let t = text.trim();
    if let Some(words) = t.strip_prefix('"').and_then(|t| t.strip_suffix('"')).filter(|t| !t.replace("\"\"", "").contains('"')) {
        let words = words.replace("\"\"", "\"");
        return List::Said(words.split(',').map(str::trim).filter(|w| !w.is_empty()).map(Arc::from).collect());
    }
    iceoff_calc::read(&from_file(t.trim_start_matches('='))).map_or(List::Other, List::Cells)
}

fn text_of(xml: &str, name: &str) -> Option<String> {
    let mut tags = Tags::new(xml);
    while let Some(t) = tags.next() {
        if t.name == name && t.is == Is::Open {
            return Some(plain(tags.over(&t)).to_string());
        }
    }
    None
}

/// One of either kind.
fn read_one(raw: &str, from: u32) -> Option<Pick> {
    let t = Tags::new(raw).next()?;
    let is_list = t.get("type").is_some_and(|k| k == "list");
    let areas = t.get("sqref").map(String::from).or_else(|| text_of(raw, "sqref")).map(|s| places(&s))?;
    let said = if from >= NEWER { text_of(raw, "f") } else { text_of(raw, "formula1") };
    let list = said.filter(|_| is_list).map_or(List::Other, |f| list(&f));
    (!areas.is_empty()).then_some(Pick { areas, from: Some(from), list })
}

/// What a sheet asks of its cells: the group of it, and what stands at the sheet's end.
pub fn read(group: Option<&str>, end: Option<&str>) -> Vec<Pick> {
    let own = group.map(inside).unwrap_or_default();
    let older = children(own).into_iter().filter(|c| c.0 == "dataValidation").enumerate();
    let mut made: Vec<Pick> = older.filter_map(|(i, c)| read_one(&own[c.1], i as u32)).collect();
    if let Some(end) = end {
        made.extend(newer(end).into_iter().enumerate().filter_map(|(i, at)| read_one(&end[at], NEWER + i as u32)));
    }
    made
}

/// Where those are that only newer Excels know.
fn newer(end: &str) -> Vec<std::ops::Range<usize>> {
    let mut tags = Tags::new(end);
    let mut made = vec![];
    while let Some(t) = tags.next() {
        if t.name == "dataValidation" && t.is == Is::Open {
            tags.over(&t);
            made.push(t.at.start..tags.at);
        }
    }
    made
}

/// Whether the file has to say something else than the same in other places.
pub fn is_other(now: &Sheet, before: &Sheet, shift: Option<&Shift>) -> bool {
    let moved = |p: &Pick| {
        let areas: Vec<Area> = p.areas.iter().filter_map(|a| shift.map_or(Some(*a), |s| s.area(now.id, *a))).collect();
        (!areas.is_empty()).then_some((p.from, areas))
    };
    let was: Vec<_> = before.picks.iter().filter_map(moved).collect();
    let is: Vec<_> = now.picks.iter().map(|p| (p.from, p.areas.clone())).collect();
    was != is || now.picks.iter().any(|p| as_it_was(p, before).is_none())
}

/// The same one in the file, if it still has the same list. A formula in it may have come to look elsewhere by itself.
fn as_it_was<'a>(p: &Pick, before: &'a Sheet) -> Option<&'a Pick> {
    let was = before.picks.iter().find(|b| b.from.is_some() && b.from == p.from)?;
    let same = match (&was.list, &p.list) {
        (List::Said(a), List::Said(b)) => a == b,
        (List::Cells(_), List::Cells(_)) | (List::Other, List::Other) => true,
        _ => false,
    };
    same.then_some(was)
}

fn one(p: &Pick) -> Option<String> {
    let text = match &p.list {
        List::Said(all) => format!("\"{}\"", all.iter().map(|w| w.replace('"', "\"\"")).collect::<Vec<_>>().join(",")),
        List::Cells(f) => to_file(&f.text),
        List::Other => return None,
    };
    // Something else may be typed all the same: iceoff says so and lets a person decide, and so does Excel then.
    Some(format!(
        "<dataValidation type=\"list\" errorStyle=\"warning\" allowBlank=\"1\" showInputMessage=\"1\" showErrorMessage=\"1\" sqref=\"{}\"><formula1>{}</formula1></dataValidation>",
        where_(&p.areas),
        escaped(&text)
    ))
}

/// The group anew, and the sheet's end without those that are written into the group now.
pub fn write(old: Option<&str>, end: Option<&str>, now: &Sheet, before: &Sheet, shift: Option<&Shift>, of: &str) -> (Option<String>, Option<String>) {
    let shifted = |xml: &str| shift.map_or_else(|| xml.to_owned(), |s| s.xml(now.id, xml));
    let of_now = |from: u32| now.picks.iter().find(|p| p.from == Some(from)).filter(|p| as_it_was(p, before).is_some());
    let known = |from: u32| before.picks.iter().any(|p| p.from == Some(from));
    let mut made = String::new();
    let own = old.map(inside).unwrap_or_default();
    for (i, (_, at)) in children(own).into_iter().filter(|c| c.0 == "dataValidation").enumerate() {
        let raw = shifted(&own[at]);
        match of_now(i as u32) {
            Some(p) if !raw.is_empty() => {
                let open = &raw[..raw.find('>').map_or(0, |i| i + 1)];
                let _ = write!(made, "{}{}", with(open, &[("sqref", Some(where_(&p.areas)))]), &raw[open.len()..]);
            }
            None if !known(i as u32) => made.push_str(&raw),
            _ => {}
        }
    }
    // Those at the end go into the group once anything about them is another.
    let mut left = end.map(str::to_owned);
    let mut taken: Vec<Pick> = vec![];
    if let Some(end) = end {
        let mut gone = vec![];
        let to = |p: &Pick| p.areas.iter().filter_map(|a| shift.map_or(Some(*a), |s| s.area(now.id, *a))).collect::<Vec<_>>();
        // Those whose cells are all gone are no longer in it.
        let all = before.picks.iter().filter(|p| p.from.is_some_and(|f| f >= NEWER) && !to(p).is_empty());
        for (p, at) in all.zip(newer(end)) {
            let (from, was) = (p.from.unwrap_or_default(), Some(to(p)));
            match (of_now(from), was) {
                (Some(p), Some(areas)) if p.areas == areas => {}
                (p, Some(_)) => {
                    taken.extend(p.cloned());
                    gone.push(at);
                }
                (_, None) => {}
            }
        }
        let mut text = end.to_owned();
        for at in gone.into_iter().rev() {
            text.replace_range(at, "");
        }
        left = Some(crate::rules::without_empty(&text, &["dataValidations", "ext", "extLst"]));
    }
    let new = now.picks.iter().filter(|p| p.from.is_none_or(|f| of_now(f).is_none())).chain(&taken);
    new.filter_map(one).for_each(|x| made.push_str(&x));
    let count = children(&made).len();
    // The group says how many there are, and may say more, as where its messages are shown.
    let open = old.map_or_else(|| format!("<dataValidations{of} count=\"0\">"), |o| o[..o.find('>').map_or(0, |i| i + 1)].to_owned());
    let group = (count > 0).then(|| format!("{}{made}</dataValidations>", with(&open, &[("count", Some(count.to_string()))])));
    (group, left.filter(|l| !l.is_empty()))
}
