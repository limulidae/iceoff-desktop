//! A sheet as the file has it.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use iceoff_calc::{Area, At, Book, COLUMNS, Cell, Columns, Fault, Formula, Kept, ROWS, Row, Sheet, Value, What, Worked, area, at};

use crate::names::from_file;
use crate::tags::{Is, Tag, Tags, letters};

/// What sheets refer to.
pub struct Shared<'a> {
    pub strings: &'a [Arc<str>],
    /// By the number a cell gives: whether its formula fills as many cells as it needs.
    pub dynamic: &'a [bool],
    /// By the number a cell gives: how it looks, as the workbook counts.
    pub looks: &'a [u32],
    /// Which of them show a day.
    pub days: &'a [bool],
    /// Days are counted from 1904, as old Macs did.
    pub since_1904: bool,
}

#[derive(Default)]
pub struct Got {
    pub sheet: Sheet,
    /// Where in the XML each row is.
    pub rows: Vec<(u32, Range<usize>)>,
    /// Formulas without their results.
    pub bare: Vec<At>,
    /// Letters of cells that are not all alike, as they stand in the cell itself.
    pub inline: Vec<(Arc<str>, Arc<str>)>,
    /// Some rows have formulas that are only told once for many cells.
    pub shares: bool,
    /// Where it is told how cells look by what is in them.
    pub rules: Vec<Range<usize>>,
    pub picks: Option<Range<usize>>,
    pub end: Option<Range<usize>>,
}

/// The letters of an entry, without those that say how a word is read aloud.
pub fn words(tags: &mut Tags, open: &Tag) -> (String, bool) {
    let (mut made, mut rich) = (String::new(), false);
    if open.is != Is::Open {
        return (made, rich);
    }
    while let Some(t) = tags.next() {
        match (t.name, t.is) {
            ("t", Is::Open) => {
                let raw = tags.over(&t);
                made.push_str(&letters(raw));
            }
            ("rPh", _) => {
                tags.over(&t);
            }
            ("r", Is::Open) => rich = true,
            (n, Is::Close) if n == open.name => break,
            _ => {}
        }
    }
    (made, rich)
}

pub fn strings(xml: &str) -> Vec<Arc<str>> {
    let mut tags = Tags::new(xml);
    let mut made = vec![];
    while let Some(t) = tags.next() {
        if t.name == "si" && t.is != Is::Close {
            made.push(words(&mut tags, &t).0.into());
        }
    }
    made
}

/// The formula of a cell while its sheet is being read.
struct Told<'a> {
    tag: Tag<'a>,
    text: &'a str,
}

fn hex(text: &str) -> Option<[u8; 3]> {
    let n = u32::from_str_radix(text.get(text.len().checked_sub(6)?..)?, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn sheet(xml: &str, with: &Shared) -> Got {
    let mut got = Got::default();
    let mut tags = Tags::new(xml);
    let mut arrays: Vec<(At, Area)> = vec![];
    while let Some(t) = tags.next() {
        if t.is == Is::Close {
            continue;
        }
        match t.name {
            "sheetData" => {
                if t.is == Is::Open {
                    rows(&mut tags, with, &mut got, &mut arrays);
                }
            }
            "tabColor" => got.sheet.tab = t.get("rgb").and_then(|c| hex(&c)),
            "sheetView" => {
                got.sheet.no_lines = t.get("showGridLines").is_some_and(|s| matches!(&*s, "0" | "false"));
                got.sheet.zoom = t.number("zoomScale").filter(|z| *z != 100);
            }
            "pane" if matches!(t.get("state").as_deref(), Some("frozen" | "frozenSplit")) => {
                let n = |name: &str| t.number::<f64>(name).map_or(0, |n| n as u32);
                got.sheet.frozen = (n("ySplit"), n("xSplit"));
            }
            "selection" => {
                if let Some(a) = t.get("sqref").and_then(|s| area(s.split(' ').next().unwrap_or_default())) {
                    got.sheet.chosen = a;
                }
            }
            "sheetFormatPr" => {
                got.sheet.row_height = t.number("defaultRowHeight");
                got.sheet.column_width = t.number("defaultColWidth");
            }
            "col" => {
                let (Some(from), Some(to)) = (t.number::<u32>("min"), t.number::<u32>("max")) else { continue };
                if from == 0 || from > to || from > COLUMNS {
                    continue;
                }
                got.sheet.columns.push(Columns {
                    from: from - 1,
                    to: to.min(COLUMNS) - 1,
                    width: t.number("width"),
                    hidden: t.is_on("hidden"),
                    style: t.number::<usize>("style").and_then(|s| with.looks.get(s)).copied().unwrap_or(0),
                    deep: t.number("outlineLevel").unwrap_or(0),
                    folded: t.is_on("collapsed"),
                });
            }
            "mergeCell" => got.sheet.merged.extend(t.get("ref").and_then(|r| area(&r)).filter(|a| !a.is_one())),
            "autoFilter" => {
                tags.over(&t);
                if let Some(f) = crate::sieve::read(&xml[t.at.start..tags.at]) {
                    crate::sieve::take(&mut got.sheet, f);
                }
            }
            "conditionalFormatting" => {
                tags.over(&t);
                got.rules.push(t.at.start..tags.at);
            }
            "dataValidations" => {
                tags.over(&t);
                got.picks = Some(t.at.start..tags.at);
            }
            "extLst" => {
                tags.over(&t);
                got.end = Some(t.at.start..tags.at);
            }
            // Told elsewhere how these differ from the sheet's own.
            "customSheetViews" => {
                tags.over(&t);
            }
            _ => {}
        }
    }
    got.sheet.columns.sort_by_key(|c| c.from);
    got.sheet.columns.dedup_by(|b, a| b.from <= a.to);
    for (from, area) in arrays {
        for a in area.cells().filter(|a| *a != from).take(1_000_000) {
            if let Some(row) = got.sheet.rows.get_mut(&a.row) {
                let row = Arc::make_mut(row);
                if let Ok(i) = row.cells.binary_search_by_key(&a.column, |c| c.0)
                    && row.cells[i].1.what == What::Plain
                {
                    row.cells[i].1.what = What::Filled(from);
                }
            }
        }
    }
    got
}

fn rows(tags: &mut Tags, with: &Shared, got: &mut Got, arrays: &mut Vec<(At, Area)>) {
    let mut next = 0;
    // Formulas told once for many cells, by their number.
    let mut once: HashMap<u32, (At, Formula)> = HashMap::new();
    while let Some(t) = tags.next() {
        if t.name == "sheetData" {
            break;
        }
        if t.name != "row" || t.is == Is::Close {
            continue;
        }
        let number = t.number::<u32>("r").and_then(|r| r.checked_sub(1)).filter(|r| *r < ROWS).unwrap_or(next);
        next = (number + 1).min(ROWS - 1);
        let mut row = Row {
            deep: t.number("outlineLevel").unwrap_or(0),
            folded: t.is_on("collapsed"),
            hidden: t.is_on("hidden"),
            style: if t.is_on("customFormat") { t.number::<usize>("s").and_then(|s| with.looks.get(s)).copied().unwrap_or(0) } else { 0 },
            height: t.number("ht").filter(|_| t.is_on("customHeight")),
            tall: t.number("ht").filter(|_| !t.is_on("customHeight")),
            cells: vec![],
            ..Row::default()
        };
        let from = t.at.start;
        if t.is == Is::Open {
            let mut column = 0;
            while let Some(c) = tags.next() {
                if c.name == "row" {
                    break;
                }
                if c.name != "c" || c.is == Is::Close {
                    continue;
                }
                let place = c.get("r").and_then(|r| at(&r)).map_or(column, |a| a.column);
                column = (place + 1).min(COLUMNS - 1);
                let place = At::new(number, place);
                if let Some(made) = cell(tags, &c, place, with, &mut once, got, arrays) {
                    // Some programs write them in no order.
                    match row.cells.last() {
                        Some(l) if l.0 >= place.column => match row.cells.binary_search_by_key(&place.column, |c| c.0) {
                            Ok(i) => row.cells[i].1 = made,
                            Err(i) => row.cells.insert(i, (place.column, made)),
                        },
                        _ => row.cells.push((place.column, made)),
                    }
                }
            }
        }
        got.rows.push((number, from..tags.at));
        row.cells.shrink_to_fit();
        if row != Row::default() {
            got.sheet.rows.insert(number, row.into());
        }
    }
}

/// `2024-03-01T00:00:00` as a number, which only the strictest programs write.
fn moment(text: &str) -> Option<f64> {
    let typed = iceoff_calc::typed(&text.replace('T', " ").replace('Z', ""), 2000);
    if let Value::Number(n) = typed.value { Some(n) } else { None }
}

fn cell(
    tags: &mut Tags,
    c: &Tag,
    place: At,
    with: &Shared,
    once: &mut HashMap<u32, (At, Formula)>,
    got: &mut Got,
    arrays: &mut Vec<(At, Area)>,
) -> Option<Cell> {
    let (mut look, mut kind, mut meta, mut more) = (0_usize, "n", 0_usize, false);
    for (n, v, _) in c.each() {
        match n {
            "s" => look = v.parse().unwrap_or(0),
            "t" => kind = v,
            "cm" => meta = v.parse().unwrap_or(0),
            "vm" => more = true,
            _ => {}
        }
    }
    let style = with.looks.get(look).copied().unwrap_or(0);
    let mut made = Cell { style, ..Cell::default() };
    if c.is == Is::Alone {
        return (style != 0).then_some(made);
    }
    let inside = tags.at;
    let mut end = inside;
    let (mut told, mut value, mut is_there) = (None, "", false);
    while let Some(t) = tags.next() {
        end = t.at.start;
        match (t.name, t.is) {
            ("c", _) => break,
            ("f", Is::Open | Is::Alone) => {
                let text = tags.over(&t);
                told = Some(Told { tag: t, text });
            }
            ("v", Is::Open) => {
                value = tags.over(&t);
                is_there = true;
            }
            ("is", Is::Open) => {
                let from = tags.at;
                let (text, rich) = words(tags, &t);
                let raw = &tags.xml[from..tags.at];
                let text: Arc<str> = text.into();
                if rich {
                    got.inline.push((text.clone(), raw[..raw.rfind("</").unwrap_or(raw.len())].into()));
                }
                made.value = Value::Text(text);
            }
            _ => {}
        }
    }
    let raw = &tags.xml[inside..end];
    let mut kept = more && told.is_none();
    made.value = match kind {
        "s" => value.trim().parse::<usize>().ok().and_then(|i| with.strings.get(i)).map_or(Value::Empty, |s| Value::Text(s.clone())),
        "str" => {
            if is_there || told.is_none() {
                Value::Text(letters(value).into())
            } else {
                Value::Empty
            }
        }
        "inlineStr" => std::mem::take(&mut made.value),
        "b" => Value::Bool(matches!(value.trim(), "1" | "true")),
        "e" => Fault::at(value.trim()).map_or_else(
            || {
                kept |= told.is_none();
                Fault::Value.into()
            },
            Value::Fault,
        ),
        "d" => moment(value.trim()).map_or_else(|| Value::Text(letters(value).into()), Value::Number),
        _ => match value.trim().parse::<f64>() {
            Ok(n) if n.is_finite() => Value::Number(if with.since_1904 && with.days.get(look) == Some(&true) { n + 1462. } else { n }),
            _ => Value::Empty,
        },
    };
    let keep = |inside: &str| {
        let said: String = c.each().filter(|(n, _, _)| !matches!(*n, "r" | "s")).map(|(_, _, all)| format!(" {all}")).collect();
        What::Kept(Kept { inside: inside.into(), said: said.into() }.into())
    };
    if kept {
        made.what = keep(raw);
        return Some(made);
    }
    let Some(told) = told else { return Some(made) };
    let of = told.tag.get("t");
    let share = told.tag.number::<u32>("si").filter(|_| of.as_deref() == Some("shared"));
    let read = |text: &str| iceoff_calc::read(from_file(&letters(text)).trim().trim_start_matches('=')).ok();
    let formula = match (share, told.text.is_empty()) {
        (Some(i), true) => {
            got.shares = true;
            once.get(&i).map(|(at, f)| f.moved(i64::from(place.row) - i64::from(at.row), i64::from(place.column) - i64::from(at.column)))
        }
        (Some(i), false) => {
            got.shares = true;
            let f = read(told.text);
            once.extend(f.clone().map(|f| (i, (place, f))));
            f
        }
        _ if of.as_deref() == Some("dataTable") => None,
        _ => read(told.text),
    };
    let Some(formula) = formula else {
        if told.text.is_empty() && of.is_none() {
            return Some(made);
        }
        made.what = keep(raw);
        return Some(made);
    };
    let is_array = of.as_deref() == Some("array");
    let is_dynamic = is_array && meta > 0 && with.dynamic.get(meta - 1) == Some(&true);
    let fills = told.tag.get("ref").filter(|_| is_array).and_then(|r| area(&r)).filter(|a| a.from == place).unwrap_or(place.into());
    let size = (fills.rows(), fills.columns());
    if !fills.is_one() {
        arrays.push((place, fills));
    }
    if made.value.is_empty() {
        got.bare.push(place);
    }
    // What it says beside this that is not told here: a picture that a formula brings, for one.
    let said: String = c.each().filter(|(n, _, _)| *n == "vm").map(|(_, _, all)| format!(" {all}")).collect();
    made.what = What::Formula(
        Worked {
            formula,
            old: !is_dynamic,
            fixed: (is_array && !is_dynamic).then_some(size),
            foreign: false,
            fills: size,
            lifted: is_dynamic,
            more: (!said.is_empty()).then(|| said.into()),
        }
        .into(),
    );
    Some(made)
}

/// Formulas with something in them that is not known here. Their results stay as the file has them.
pub fn note_foreign(book: &mut Book) {
    let all: Vec<_> = book.formulas().collect();
    let mut known: HashMap<*const u8, bool> = HashMap::new();
    for id in all {
        let Some(w) = book.worked(id).cloned() else { continue };
        let is = *known
            .entry(w.formula.text.as_ptr())
            .or_insert_with(|| w.more.is_none() && iceoff_calc::is_known(book, id.0, &w.formula.expr, &mut vec![]));
        if !is && let Some(s) = book.sheet_mut(id.0) {
            let row = s.row_mut(id.1.row);
            if let Ok(i) = row.cells.binary_search_by_key(&id.1.column, |c| c.0) {
                let cell = &mut row.cells[i].1;
                // One without a result has never been reckoned by anybody.
                if cell.value.is_empty() && w.more.is_none() {
                    cell.value = Value::Fault(Fault::Name);
                }
                cell.what = What::Formula(Worked { foreign: true, ..(*w).clone() }.into());
            }
        }
    }
}
