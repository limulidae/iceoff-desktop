//! Asking the AI about a workbook. It says how something is worked out, and never what comes out: every number in an answer is one iceoff has
//! reckoned itself, over all rows. What it changes is tried on a copy first, and is seen in the cells until somebody is content with it.

use std::collections::HashSet;
use std::time::Instant;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{AppContext, Context, Entity, Focusable, Window};
use iceoff_ai::{Deed, Event, Owl, Piece, Why, deeds, pieces, table_question};
use iceoff_calc::{Area, At, Book, Fault, Format, Held, Id, Style, Value, What, Worry, letters};

use super::cells::{Cells, Told};
use super::{draw, mark, sieve};
use crate::ask::{State, token};
use crate::field::{Field, Said};
use crate::words;

/// A piece of an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Words(String),
    /// What iceoff has worked out, and how.
    Worth {
        shown: String,
        formula: String,
    },
}

pub struct Ask {
    id: u64,
    pub field: Entity<Field>,
    pub state: State,
    pub wish: String,
    owl: Option<Owl>,
    /// An answer that did not work was sent back already.
    again: bool,
    /// What was sent, to tell figures that come from nowhere.
    known: String,
    pub answer: Vec<Vec<Part>>,
    /// Figures in the answer that nobody has worked out.
    pub figures: Vec<String>,
    /// How many cells had something in them before.
    pub over: usize,
    pub since: Instant,
}

/// What the AI has changed, until somebody is content with it.
pub struct Fresh {
    pub was: Book,
    sheet: u32,
    pub cells: HashSet<Id>,
    pub is_new_sheet: bool,
    /// What the workbook was like right after.
    version: u64,
}

/// What became of the lines of an answer.
struct Done {
    book: Book,
    held: Held,
    sheet: u32,
    cells: Vec<Id>,
    charts: Vec<(u32, Area, String)>,
    said: Vec<String>,
    over: usize,
}

pub fn text_of(book: &Book, id: Id) -> String {
    let format = book.style_at(id).format.as_ref().map_or_else(Format::default, |f| Format::read(f));
    format.show(book.see(id), 24).text.trim().to_owned()
}

/// Says what is in a workbook: all of a small sheet, and of a large one how it begins and ends and what each column has in it.
pub fn describe(book: &Book, here: u32) -> String {
    let mut made = String::new();
    let mut all: Vec<_> = book.sheets().iter().filter(|s| !s.hidden && !s.is_other).collect();
    all.sort_by_key(|s| s.id != here);
    for (i, s) in all.into_iter().take(12).enumerate() {
        let Some(used) = s.used() else {
            made.push_str(&format!("Sheet '{}'{}: empty\n\n", s.name, if s.id == here { ", which is open" } else { "" }));
            continue;
        };
        // Of the others it is enough to know what they are about: small AIs have little room.
        let last_column = used.to.column.min(used.from.column + if i == 0 { 25 } else { 9 });
        made.push_str(&format!("Sheet '{}'{}, cells {used}\n", s.name, if s.id == here { ", which is open" } else { "" }));
        let columns = used.from.column..=last_column;
        made.push_str(&format!("row | {}\n", columns.clone().map(letters).collect::<Vec<_>>().join(" | ")));
        let filled: Vec<u32> = s.rows.iter().filter(|(_, r)| r.cells.iter().any(|c| !c.1.value.is_empty())).map(|r| *r.0).collect();
        let (first, last) = if i == 0 { (14, 3) } else { (4, 1) };
        let small = filled.len() * columns.clone().count() <= if i == 0 { 360 } else { 60 };
        if last_column < used.to.column {
            let head = filled.first().map_or(0, |r| *r);
            let ends = text_of(book, (s.id, At::new(head, used.to.column)));
            made.push_str(&format!("(and {} more columns, the last one is {} {ends})\n", used.to.column - last_column, letters(used.to.column)));
        }
        let mut left_out = false;
        for (k, r) in filled.iter().enumerate() {
            if !small && k >= first && k + last < filled.len() {
                if !left_out {
                    made.push_str(&format!("… {} more rows …\n", filled.len() - first - last));
                }
                left_out = true;
                continue;
            }
            let of = |c: u32| {
                let id = (s.id, At::new(*r, c));
                let text: String = text_of(book, id).chars().take(60).collect();
                // One formula of each column is enough to know how it is made.
                match book.formula(id).filter(|_| k <= 2) {
                    Some(f) => format!("{text} (={})", f.text),
                    None => text,
                }
            };
            made.push_str(&format!("{} | {}\n", r + 1, columns.clone().map(of).collect::<Vec<_>>().join(" | ")));
        }
        let table = rows_of(book, s.id, used.from).or_else(|| rows_of(book, s.id, At::new(*filled.get(filled.len() / 2)?, used.from.column)));
        if let Some((head, last, right)) = table {
            made.push_str(&format!("The headings are in row {}, the data in rows {} to {}.", head + 1, head + 2, last + 1));
            let (row, column) = (s.used().is_some_and(|u| u.to.row > last), right.is_some());
            if row && filled.contains(&(last + 1)) && is_total(book, s.id, last + 1, used) {
                made.push_str(&format!(" Row {} has totals.", last + 2));
            }
            if column {
                made.push_str(&format!(" Column {} has totals.", letters(right.unwrap_or(0) + 1)));
            }
            made.push('\n');
        }
        if !small && (i == 0 || filled.len() > 14) {
            made.push_str("What the columns have in them:\n");
            for c in columns {
                let mut texts: Vec<String> = vec![];
                let (mut least, mut most, mut numbers) = (f64::MAX, f64::MIN, 0);
                let mut ends = (String::new(), String::new());
                let data = |r: &&u32| table.map_or(**r > filled[0], |(head, last, _)| **r > head && **r <= last);
                for r in filled.iter().filter(data) {
                    let id = (s.id, At::new(*r, c));
                    match book.see(id) {
                        Value::Number(n) => {
                            numbers += 1;
                            if *n < least {
                                (least, ends.0) = (*n, text_of(book, id));
                            }
                            if *n > most {
                                (most, ends.1) = (*n, text_of(book, id));
                            }
                        }
                        Value::Text(t) if texts.len() < 400 && !texts.iter().any(|o| **o == **t) => texts.push(t.to_string()),
                        _ => {}
                    }
                }
                let mut told = vec![];
                if numbers > 0 {
                    told.push(format!("{numbers} numbers from {} to {}", ends.0, ends.1));
                }
                if texts.len() > 25 && texts.len() * 10 > filled.len() * 8 {
                    told.push(format!("other words in almost every row, such as {}", texts[0]));
                } else if !texts.is_empty() {
                    let some: Vec<String> = texts.iter().take(25).map(|t| t.chars().take(24).collect()).collect();
                    told.push(format!("{} different words: {}{}", texts.len(), some.join(", "), if texts.len() > 25 { ", …" } else { "" }));
                }
                made.push_str(&format!("{}: {}\n", letters(c), if told.is_empty() { "nothing".into() } else { told.join("; ") }));
            }
        }
        if i == 0 {
            made.push_str(&noticed(book, s.id));
        }
        made.push('\n');
    }
    made
}

/// What iceoff itself finds odd about a sheet, for an AI that sees only some of it.
fn noticed(book: &Book, sheet: u32) -> String {
    const MOST: usize = 12;
    let mut all = vec![];
    let cells = book.sheet(sheet).into_iter().flat_map(|s| s.rows.iter().flat_map(|(r, row)| row.cells.iter().map(|c| At::new(*r, c.0))));
    for at in cells.take(30_000) {
        all.extend(book.worry((sheet, at)).map(|w| {
            let what = match w {
                Worry::Fault { fault, .. } => format!("shows {}", fault.code()),
                Worry::Words(_) => "is a number written as text, and is not added up".into(),
                Worry::Unlike(f) => format!("has another formula than the cells around it, which have ={}", f.text),
                Worry::Typed(_) => "has a typed number where the cells around it have a formula".into(),
                Worry::Unlisted(_) => "has something that is not on its list".into(),
                Worry::Short(..) => "leaves out rows right beside those it adds up".into(),
            };
            format!("{at} {what}")
        }));
        if all.len() > MOST {
            break;
        }
    }
    let more = if all.len() > MOST { "; and more" } else { "" };
    all.truncate(MOST);
    if all.is_empty() { String::new() } else { format!("What iceoff finds odd: {}{more}\n", all.join("; ")) }
}

/// Whether a row says of itself that it has totals.
fn is_total(book: &Book, sheet: u32, row: u32, block: Area) -> bool {
    let has_word = (block.from.column..=block.to.column).find_map(|c| match book.see((sheet, At::new(row, c))) {
        Value::Text(t) => Some(draw::is_sum(t)),
        _ => None,
    });
    has_word == Some(true) || book.last_before_sums(sheet, block, block.from.row) < row
}

/// Of the table a cell is in: the row with the headings, the last one with data, and the last column with data if there is one of totals after it.
fn rows_of(book: &Book, sheet: u32, at: At) -> Option<(u32, u32, Option<u32>)> {
    let s = book.sheet(sheet)?;
    let block = s.block(at);
    let head = s.heading_row(block)?;
    let mut last = block.to.row;
    while last > head + 1 && is_total(book, sheet, last, Area { from: At::new(head, block.from.column), to: At::new(last, block.to.column) }) {
        last -= 1;
    }
    let right = block.to.column;
    let sums = right > block.from.column + 1 && matches!(book.see((sheet, At::new(head, right))), Value::Text(t) if draw::is_sum(t));
    Some((head, last, sums.then(|| right - 1)))
}

/// Functions that would count a total once more if it were among what they look at.
const ADDING: &str = " SUM AVERAGE MAX MIN COUNT COUNTA LARGE SMALL MEDIAN SUMIF SUMIFS COUNTIF COUNTIFS AVERAGEIF AVERAGEIFS MAXIFS MINIFS SUMPRODUCT \
    UNIQUE FILTER SORT SORTBY RANK RANK.EQ STDEV STDEV.S STDEV.P VAR PERCENTILE QUARTILE MODE TAKE GROUPBY ";

/// The function that a place in a formula is given to.
fn given_to(text: &str) -> &str {
    let mut deep = 0;
    for (i, c) in text.char_indices().rev() {
        match c {
            ')' => deep += 1,
            '(' if deep > 0 => deep -= 1,
            '(' => {
                let from = text[..i].rfind(|c: char| !c.is_ascii_alphanumeric() && c != '.').map_or(0, |k| k + 1);
                if from < i {
                    return &text[from..i];
                }
            }
            _ => {}
        }
    }
    ""
}

/// Leaves rows and columns of totals out of what is added up, which is the mistake that is made most and seen least.
fn without_totals(book: &Book, read: &mut iceoff_calc::Formula, sheet: u32) {
    for (at, n) in &mut read.places {
        let Some(s) = n.sheet.as_ref().map_or(Some(sheet), |s| book.sheet_by_name(s)) else { continue };
        let by = given_to(&read.text[..at.start]).to_ascii_uppercase();
        if n.one || by.is_empty() || !ADDING.contains(&format!(" {by} ")) {
            continue;
        }
        let whole = n.area.rows() == iceoff_calc::ROWS;
        // A whole column is about the table that has something in it.
        let first = if whole {
            let Some(used) = book.sheet(s).and_then(|s| s.used()) else { continue };
            At::new(used.from.row + (used.to.row - used.from.row) / 2, n.area.from.column)
        } else {
            n.area.from
        };
        let Some((head, last, right)) = rows_of(book, s, first) else { continue };
        let block = book.sheet(s).map_or(n.area, |s| s.block(first));
        if whole && last < block.to.row {
            (n.area.from.row, n.area.to.row) = (head + 1, last);
        } else if n.area.from.row <= last && n.area.to.row > last && n.area.to.row <= block.to.row {
            n.area.to.row = last;
        }
        let lists = matches!(&*by, "UNIQUE" | "FILTER" | "SORT" | "SORTBY" | "TAKE" | "GROUPBY");
        if let Some(r) = right.filter(|r| !lists && n.area.from.column <= *r && n.area.to.column == r + 1) {
            n.area.to.column = r;
        }
    }
}

/// `'Orders'!D2:D99`, or without a name for the sheet that is meant anyway.
fn place(book: &Book, text: &str, here: u32) -> Option<(u32, Area)> {
    let text = text.replace('$', "");
    let (sheet, area) = match text.rsplit_once('!') {
        Some((s, a)) => (book.sheet_by_name(s.trim_matches('\'').replace("''", "'").as_str())?, a.to_owned()),
        None => (here, text),
    };
    let mut a = iceoff_calc::area(&area)?;
    // Whole columns are meant as far as there is something in them.
    if a.rows() > 200_000 {
        a.to.row = book.sheet(sheet)?.used().map_or(0, |u| u.to.row).max(a.from.row);
    }
    if a.columns() > 5_000 {
        a.to.column = book.sheet(sheet)?.used().map_or(0, |u| u.to.column).max(a.from.column);
    }
    (a.rows() as u64 * a.columns() as u64 <= 400_000).then_some((sheet, a))
}

/// A formula as it can be reckoned with, or why it cannot.
fn formula(book: &Book, text: &str, sheet: u32) -> Result<String, String> {
    let f = text.trim().trim_start_matches('=');
    let mut read = iceoff_calc::read(f).map_err(|w| format!("={f} cannot be read, from its character {} on", w.at + 1))?;
    if !iceoff_calc::is_known(book, sheet, &read.expr, &mut vec![]) {
        return Err(format!("={f} uses a function that does not exist"));
    }
    for (_, n) in &read.places {
        if let Some(s) = n.sheet.as_ref().filter(|s| book.sheet_by_name(s).is_none()) {
            return Err(format!("={f} names the sheet '{s}', which does not exist"));
        }
    }
    without_totals(book, &mut read, sheet);
    Ok(format!("={}", super::names::neat(&read)))
}

fn fault(v: &Value) -> Option<Fault> {
    if let Value::Fault(f) = v { Some(*f) } else { None }
}

/// Puts words, or a number, or a formula into cells.
fn put(b: &mut Book, sheet: u32, a: Area, what: &str) -> Result<Vec<Id>, String> {
    let each = || (a.from.row..=a.to.row).flat_map(|r| (a.from.column..=a.to.column).map(move |c| At::new(r, c)));
    // It looks like what stands beside it, or above it.
    let beside = |b: &Book, at: At| {
        let look = |at: Option<At>| at.and_then(|at| b.sheet(sheet)?.cell(at)).filter(|c| c.style != 0).map(|c| c.style);
        let own = b.sheet(sheet).and_then(|s| s.cell(at)).is_some_and(|c| c.style != 0);
        if own { None } else { look(at.column.checked_sub(1).map(|c| At::new(at.row, c))) }
    };
    let dress = |b: &mut Book, at: At| {
        if let Some(style) = beside(b, at) {
            let like = Style { format: None, across: iceoff_calc::Across::ByKind, ..b.style_of(style).clone() };
            let style = b.style(like);
            let was = b.cell((sheet, at)).cloned().unwrap_or_default();
            b.set((sheet, at), iceoff_calc::Cell { style, ..was });
        }
    };
    each().for_each(|at| dress(b, at));
    if what.starts_with('=') {
        let f = formula(b, what, sheet)?;
        let first = (sheet, a.from);
        b.put(first, &f);
        if b.style_at(first).format.is_none()
            && let Some(f) = b.format_from(first)
        {
            b.look(sheet, a, |s| s.format = Some(f.clone()));
        }
        let mut all = vec![first];
        let row = Area { from: a.from, to: At::new(a.from.row, a.to.column) };
        let styles: Vec<(At, u32)> = each().map(|at| (at, b.sheet(sheet).map_or(0, |s| s.style_at(at)))).collect();
        if a.columns() > 1 {
            all.extend(b.go_on(sheet, a.from.into(), row));
        }
        if a.rows() > 1 {
            all.extend(b.go_on(sheet, row, a));
        }
        // Going on takes the look of the first along, which is only right for what is written there.
        for (at, style) in styles {
            if let Some(c) = b.cell((sheet, at)).cloned() {
                b.set((sheet, at), iceoff_calc::Cell { style, ..c });
            }
        }
        return Ok(all);
    }
    let many: Vec<&str> = if a.is_one() { vec![what] } else { what.split(" | ").map(str::trim).collect() };
    if many.len() > 1 && many.len() as u64 != u64::from(a.rows()) * u64::from(a.columns()) {
        return Err(format!("{a} are {} cells, and {} values were given", a.rows() * a.columns(), many.len()));
    }
    let mut all = vec![];
    for (i, at) in each().enumerate() {
        b.put((sheet, at), many.get(i).or(many.first()).copied().unwrap_or(""));
        all.push((sheet, at));
    }
    Ok(all)
}

/// Takes rows off the end of a new sheet that a formula was written into for nothing: a list turned out to be shorter than the AI thought.
fn trim(b: &mut Book, sheet: u32, cells: &mut Vec<Id>) {
    while let Some(used) = b.sheet(sheet).and_then(|s| s.used()).filter(|u| u.rows() > 2) {
        let last = used.to.row;
        let mut idle = true;
        b.each_in(sheet, Area { from: At::new(last, 0), to: used.to }, |at, v| {
            let is_nothing = matches!(v, Value::Empty) || matches!(v, Value::Number(n) if *n == 0.) || matches!(v, Value::Text(t) if t.is_empty());
            idle &= is_nothing && b.formula((sheet, at)).is_some();
        });
        if !idle {
            break;
        }
        b.step(|b| b.empty(sheet, Area { from: At::new(last, 0), to: used.to }));
        cells.retain(|id| *id != (sheet, At::new(last, id.1.column)));
    }
}

/// Does what an answer says on a copy, and tells what did not work.
fn carry(book: &Book, here: u32, all: &[Deed]) -> Result<Done, String> {
    let mut b = book.clone();
    let held = b.hold();
    let mut wrong: Vec<String> = vec![];
    let (mut cells, mut charts, mut said, mut on) = (vec![], vec![], vec![], here);
    for deed in all {
        let sheet = on;
        let mut at = |text: &str| {
            let found = place(&b, text, sheet);
            if found.is_none() {
                wrong.push(format!("{text} is no place in this workbook"));
            }
            found
        };
        match deed {
            Deed::Say(t) => said.push(t.clone()),
            Deed::Sheet(name) => {
                let name = b.free_name(name);
                let mut made = 0;
                b.step(|b| {
                    made = b.add_sheet(&name);
                    let to = b.sheet_number(here) + 1;
                    b.move_sheet(made, to);
                    vec![]
                });
                on = made;
            }
            Deed::Put { area, what } => {
                let Some((s, a)) = at(area) else { continue };
                let mut found = Ok(vec![]);
                b.step(|b| {
                    found = put(b, s, a, what);
                    found.clone().unwrap_or_default()
                });
                match found {
                    Ok(ids) => {
                        let bad = ids.iter().filter_map(|id| fault(b.see(*id))).collect::<Vec<_>>();
                        if what.starts_with('=') && bad.len() * 2 > ids.len() {
                            wrong.push(format!("PUT {area} {what} gives {} in {} of {} cells", bad[0].code(), bad.len(), ids.len()));
                        }
                        cells.extend(ids);
                    }
                    Err(why) => wrong.push(why),
                }
            }
            Deed::Format { area, pattern } => {
                let Some((s, a)) = at(area) else { continue };
                let pattern: std::sync::Arc<str> = pattern.trim_matches('"').into();
                b.step(|b| {
                    b.look(s, a, |st| st.format = Some(pattern.clone()));
                    vec![]
                });
                b.each_in(s, a, |at, _| cells.push((s, at)));
            }
            Deed::Sort { area, column, down } => {
                let Some((s, a)) = at(area) else { continue };
                let Some(c) = iceoff_calc::column_of(&column.to_uppercase()).filter(|c| (a.from.column..=a.to.column).contains(c)) else {
                    wrong.push(format!("SORT {area} {column}: that column is not in the table"));
                    continue;
                };
                let first = b.sheet(s).and_then(|s| s.heading_row(a)).map_or(a.from.row, |r| r + 1);
                let last = b.last_before_sums(s, a, first);
                let rows = Area { from: At::new(first, a.from.column), to: At::new(last, a.to.column) };
                b.step(|b| b.sort(s, rows, &[(c, *down)]));
                (first..=last).for_each(|r| cells.push((s, At::new(r, c))));
            }
            Deed::Mark { area, when } => {
                let Some((s, a)) = at(area) else { continue };
                let with_head = Area { from: At::new(a.from.row.saturating_sub(1), a.from.column), to: a.to };
                let kind = sieve::kind(&b.among(s, with_head, a.from.column));
                let when = when.trim().strip_prefix("contains ").map_or(when.trim().to_owned(), |t| t.trim_matches('"').to_owned());
                match mark::asks(&when, kind, a.from, iceoff_calc::this_year()) {
                    Some(w) => b.step(|b| {
                        b.add_rule(s, vec![a], w, mark::look(0));
                        vec![]
                    }),
                    None => wrong.push(format!("MARK {area} {when} cannot be understood")),
                }
            }
            Deed::Chart { area, kind } => {
                let Some((s, a)) = at(area) else { continue };
                charts.push((s, a, kind.clone()));
            }
        }
    }
    if on != here {
        trim(&mut b, on, &mut cells);
    }
    let over = cells.iter().collect::<HashSet<_>>().into_iter().filter(|id| !book.see(**id).is_empty() && book.see(**id) != b.see(**id)).count();
    if wrong.is_empty() { Ok(Done { book: b, cells, charts, held, over, said, sheet: on }) } else { Err(wrong.join("\n")) }
}

/// Works out the formulas in what is said, somewhere on the sheet where nothing is.
fn answer(book: &Book, sheet: u32, said: &[String]) -> Result<Vec<Vec<Part>>, String> {
    let mut b = book.clone();
    let row = b.sheet(sheet).and_then(|s| s.used()).map_or(0, |u| u.to.row) + 50;
    let mut wrong = vec![];
    let mut made = vec![];
    for line in said.iter().flat_map(|s| s.lines()) {
        let mut parts = vec![];
        for p in pieces(line) {
            match p {
                Piece::Words(w) => parts.push(Part::Words(w.replace("**", ""))),
                Piece::Formula(f) => {
                    let id = (sheet, At::new(row, 0));
                    let f = match formula(&b, &f, sheet) {
                        Ok(f) => f,
                        Err(why) => {
                            wrong.push(why);
                            continue;
                        }
                    };
                    b.step(|b| {
                        b.empty(sheet, Area { from: id.1, to: At::new(row + 200, 30) });
                        b.put(id, &f);
                        vec![id]
                    });
                    if let Some(code) = fault(b.see(id)) {
                        wrong.push(format!("{f} gives {}", code.code()));
                        continue;
                    }
                    parts.push(Part::Worth { shown: told(&b, id), formula: f });
                }
            }
        }
        made.push(parts);
    }
    if wrong.is_empty() { Ok(made) } else { Err(wrong.join("\n")) }
}

/// What a formula in an answer comes to, written as the cells are that it is from.
fn told(b: &Book, id: Id) -> String {
    let v = b.see(id);
    let Value::Number(n) = v else { return text_of(b, id) };
    let first = || {
        let f = b.formula(id)?;
        // A share of two sums is none of what they are made of.
        if matches!(f.expr, iceoff_calc::Expr::Two(..)) || ["COUNT", "ROWS", "MONTH", "YEAR", "DAY", "MATCH"].iter().any(|w| f.text.starts_with(w)) {
            return None;
        }
        f.places.iter().find_map(|(_, p)| {
            let s = p.sheet.as_ref().map_or(Some(id.0), |s| b.sheet_by_name(s))?;
            let mut found = None;
            let to = At::new(p.area.to.row.min(p.area.from.row + 60), p.area.to.column.min(p.area.from.column + 20));
            b.each_in(s, Area { from: p.area.from, to }, |at, v| {
                if found.is_none() && matches!(v, Value::Number(_)) {
                    found = b.style_at((s, at)).format.clone();
                }
            });
            found
        })
    };
    match b.format_from(id).or_else(first) {
        Some(f) => Format::read(&f).show(v, 24).text.trim().to_owned(),
        // What nobody has given a form: short, and with a comma after each thousand.
        None => super::grouped((n * 1e4).round() / 1e4),
    }
}

impl Cells {
    /// Opens the line in which somebody asks something about the workbook.
    pub fn wish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_some() && !self.enter(cx) {
            return;
        }
        if let Some(a) = &self.asking {
            if matches!(a.state, State::Wishing) {
                window.focus(&a.field.focus_handle(cx), cx);
                return cx.notify();
            }
            if a.is_working() {
                return;
            }
        }
        let light = self.light;
        let wide = self.wish_wide() - 92.;
        let field = cx.new(|cx| Field::new("", if self.is_blank() { words::wish_new_table() } else { words::wish_table() }, light, cx).wrapped(wide));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |c, _, said: &Said, window, cx| match said {
            Said::Changed => cx.notify(),
            Said::Enter(_) => c.send_wish(None, window, cx),
            Said::Leave => c.leave_wish(window, cx),
        })
        .detach();
        self.asks += 1;
        self.asking = Some(Ask {
            again: false,
            answer: vec![],
            field,
            figures: vec![],
            id: self.asks,
            known: String::new(),
            over: 0,
            owl: None,
            since: Instant::now(),
            state: State::Wishing,
            wish: String::new(),
        });
        cx.notify();
    }

    /// Whether nothing is in the whole workbook yet.
    pub fn is_blank(&self) -> bool {
        self.book.sheets().iter().all(|s| s.used().is_none() && s.drawings.is_empty())
    }

    pub fn wish_wide(&self) -> f32 {
        (f32::from(self.view.size.width) - 48.).clamp(320., 640.)
    }

    pub fn send_wish(&mut self, ready: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = &mut self.asking else { return };
        let typed = a.field.read(cx).text().trim().to_owned();
        let wish = ready.map_or(typed, str::to_owned);
        if wish.is_empty() {
            return;
        }
        (a.wish, a.again) = (wish, false);
        self.ask_table(None, window, cx);
        window.focus(&self.focus.clone(), cx);
    }

    /// Sends the question, or sends an answer back that did not work.
    fn ask_table(&mut self, wrong: Option<(&str, &str)>, window: &mut Window, cx: &mut Context<Self>) {
        let workbook = describe(&self.book, self.sheet);
        let area = self.chosen();
        let chosen = if area.is_one() { format!("The person is in cell {}.", area.from) } else { format!("The person has chosen {area}.") };
        let today = Format::read("yyyy-mm-dd").show(&Value::Number(iceoff_calc::now()), 10).text;
        let Some(a) = &mut self.asking else { return };
        let (system, text) = table_question(&workbook, &chosen, &today, &a.wish, wrong);
        a.known = format!("{workbook}\n{}\n{today}\n{}", a.wish, super::day_in_words(&today));
        let owl = Owl::new(token(), "iceoff", words::about_iceoff());
        a.owl = Some(owl.clone());
        a.since = Instant::now();
        a.state = State::Working(0);
        let (id, wish) = (a.id, a.wish.clone());
        let (to, mut from) = mpsc::unbounded();
        std::thread::spawn(move || {
            owl.ask(&system, &text, &wish, |e| {
                let _ = to.unbounded_send(e);
            });
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = from.next().await {
                if this.update_in(cx, |c, window, cx| c.hear_ai(id, event, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn hear_ai(&mut self, id: u64, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(a) = self.asking.as_mut().filter(|a| a.id == id && !matches!(a.state, State::Wishing)) else { return };
        match event {
            Event::Missing => a.state = State::Missing,
            Event::Asking { check, open } => a.state = State::Allowing { check, open },
            Event::Begun(_) => a.state = State::Working(0),
            Event::Text(text) => a.state = State::Working(text.len()),
            Event::Failed(t) if t.why == Why::Stopped => self.asking = None,
            Event::Failed(t) => {
                eprintln!("iceoff: the AI did not answer: {}", t.said);
                a.state = State::Failed(t.why);
            }
            Event::Done(text) => {
                let again = a.again;
                match self.do_all(&text, window, cx) {
                    Ok(()) => {}
                    Err(why) if !again => {
                        if let Some(a) = &mut self.asking {
                            a.again = true;
                        }
                        self.ask_table(Some((&text, &why)), window, cx);
                    }
                    Err(why) => {
                        eprintln!("iceoff: the answer did not work: {why}");
                        if let Some(a) = &mut self.asking {
                            a.state = State::Told(words::did_not_work().to_owned());
                        }
                    }
                }
            }
        }
    }

    /// Does what an answer says, all of it or nothing.
    fn do_all(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let all = deeds(text, true);
        if all.is_empty() {
            return Err("There was nothing in it that could be done.".into());
        }
        let done = carry(&self.book, self.sheet, &all)?;
        let said = answer(&done.book, done.sheet, &done.said)?;
        let changes = !done.charts.is_empty() || done.book.can_undo();
        if changes {
            self.drawn.borrow_mut().clear();
            let was = std::mem::replace(&mut self.book, done.book);
            if done.sheet != self.sheet {
                self.open_sheet(done.sheet, cx);
            }
            let is_new = was.sheet(done.sheet).is_none_or(|s| s.used().is_none());
            if is_new && let Some(first) = done.cells.iter().find(|c| c.0 == self.sheet) {
                // A table on a sheet of its own looks like one.
                self.choose(first.1, false, cx);
                self.dress(window, cx);
                self.choose(At::new(0, 0), false, cx);
            }
            let mut fitted = HashSet::new();
            for id in &done.cells {
                // The first ones of a column say how wide it has to be.
                if fitted.len() < 400 && fitted.insert(*id) {
                    self.fit(*id);
                }
            }
            self.make_way(&done.cells, cx);
            for (sheet, area, kind) in &done.charts {
                self.draw_asked(*sheet, *area, kind, cx);
            }
            self.book.one_step(done.held);
            if let Some(first) = done.cells.iter().find(|c| c.0 == self.sheet) {
                self.show(first.1);
            }
            self.fresh =
                Some(Fresh { cells: done.cells.into_iter().collect(), is_new_sheet: is_new, sheet: self.sheet, version: self.book.version(), was });
            cx.emit(Told::Sheet);
            cx.emit(Told::Changed);
        }
        let Some(a) = &mut self.asking else { return Ok(()) };
        let words: String =
            said.iter().flatten().filter_map(|p| if let Part::Words(w) = p { Some(w.as_str()) } else { None }).collect::<Vec<_>>().join(" ");
        a.figures = iceoff_doc::unknown(&words, &a.known);
        a.over = done.over;
        a.answer = said;
        a.state = State::Told(String::new());
        cx.notify();
        Ok(())
    }

    /// Moves charts and pictures aside that would lie over what was just written.
    fn make_way(&mut self, cells: &[Id], cx: &mut Context<Self>) {
        const AIR: f64 = 18.;
        let plan = self.plan();
        let mut all: Vec<(u32, [f64; 4])> = self.s().drawings.iter().map(|d| (d.id, self.rect(d))).collect();
        all.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let meets = |a: &[f64; 4], b: &[f64; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
        let written: Vec<[f64; 4]> = cells
            .iter()
            .filter(|id| id.0 == self.sheet && !self.book.see(**id).is_empty())
            .take(20_000)
            .map(|id| {
                let (x, y, w, h) = plan.area(id.1.into());
                [x, y, w, h]
            })
            .collect();
        let mut moved: Vec<[f64; 4]> = vec![];
        for (id, was) in all {
            let mut now = was;
            if let Some(x) = written.iter().filter(|c| meets(c, &was)).map(|c| c[0] + c[2]).reduce(f64::max) {
                now[0] = x + AIR;
            }
            // Not over another that has just made way.
            while let Some(o) = moved.iter().find(|o| meets(o, &now)) {
                now[0] = o[0] + o[2] + AIR;
            }
            if now != was {
                self.place_figure(id, now, false, cx);
                moved.push(now);
            }
        }
        self.figure = None;
    }

    fn draw_asked(&mut self, sheet: u32, area: Area, kind: &str, cx: &mut Context<Self>) {
        let mut area = area;
        // Rows without a name are none.
        while area.rows() > 3 && self.book.see((sheet, At::new(area.to.row, area.from.column))).is_empty() {
            area.to.row -= 1;
        }
        let has_head = self.book.sheet(sheet).is_some_and(|s| s.heading_row(area) == Some(area.from.row));
        let Some(t) = draw::read(&self.book, sheet, area, has_head, None) else { return };
        let kind = kind.to_lowercase();
        let is = |w: &str| kind.contains(w);
        let look = if is("line") {
            draw::Look::Line
        } else if is("area") {
            draw::Look::Area
        } else if is("pie") || is("ring") {
            draw::Look::Ring
        } else if is("bars") {
            draw::Look::Lying
        } else {
            draw::Look::Bars
        };
        let all = draw::offers(&self.book, &t);
        let same = all.iter().find(|o| o.sums.is_none() && draw::look_of(&o.graph.chart) == Some(look));
        let Some(mut offer) = same.or_else(|| all.iter().find(|o| o.sums.is_none())).or(all.first()).cloned() else { return };
        if draw::look_of(&offer.graph.chart) != Some(look) {
            draw::dress(&mut offer.graph.chart, look);
        }
        let here = self.sheet;
        self.sheet = sheet;
        self.draw(&t, &offer, cx);
        self.sheet = here;
        self.figure = None;
    }

    /// Whether a cell was changed by the AI, and nobody has said yet that it is good.
    pub fn is_fresh(&self, at: At) -> bool {
        self.fresh.as_ref().is_some_and(|f| {
            // What a formula fills beyond its own cell came with it.
            let from = self.s().cell(at).and_then(|c| if let What::Filled(from) = c.what { Some(from) } else { None });
            f.cells.contains(&(self.sheet, from.unwrap_or(at)))
        })
    }

    /// Puts the line away. What was changed stays, and is good.
    pub fn leave_wish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(owl) = self.asking.take().and_then(|a| a.owl) {
            owl.stop();
        }
        self.fresh = None;
        window.focus(&self.focus.clone(), cx);
        cx.notify();
    }

    pub fn wish_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = &mut self.asking {
            a.state = State::Wishing;
            let field = a.field.clone();
            window.focus(&field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Everything as it was before the AI has changed it. What a person did since then goes with it, so it is only offered as long as that is
    /// nothing.
    pub fn undo_wish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_undo_wish()
            && let Some(f) = self.fresh.take()
        {
            self.drawn.borrow_mut().clear();
            self.book = f.was;
            self.figure = None;
            if self.book.sheet(self.sheet).is_none() {
                self.open_sheet(f.sheet, cx);
            }
            cx.emit(Told::Sheet);
            cx.emit(Told::Changed);
        }
        self.leave_wish(window, cx);
    }

    /// Chooses the cells a formula is worked out from.
    pub fn show_from(&mut self, formula: &str, cx: &mut Context<Self>) {
        let Some((sheet, area)) = iceoff_calc::read(formula.trim_start_matches('='))
            .ok()
            .and_then(|f| f.places.iter().map(|(_, n)| (n.sheet.clone(), n.area)).max_by_key(|n| n.1.rows()))
        else {
            return;
        };
        if let Some(s) = sheet.and_then(|s| self.book.sheet_by_name(&s)).filter(|s| *s != self.sheet) {
            self.open_sheet(s, cx);
        }
        self.choose_area(area, cx);
        self.show(area.from);
        cx.notify();
    }

    /// Puts what was answered into the cell somebody is in, as a formula, so that it stays right.
    pub fn put_answer(&mut self, formula: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.here();
        self.change(cx, |b| {
            b.put(id, formula);
            if let Some(f) = b.format_from(id) {
                b.look(id.0, id.1.into(), |s| s.format = Some(f.clone()));
            }
            vec![id]
        });
        self.fit(id);
        self.leave_wish(window, cx);
    }

    pub fn can_undo_wish(&self) -> bool {
        self.fresh.as_ref().is_some_and(|f| f.version == self.book.version())
    }
}

impl Ask {
    pub fn is_wishing(&self) -> bool {
        matches!(self.state, State::Wishing)
    }

    pub fn is_working(&self) -> bool {
        matches!(self.state, State::Working(_) | State::Missing | State::Allowing { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> (Book, u32) {
        let mut b = Book::new("訂單");
        let s = b.sheets()[0].id;
        for (r, row) in [["客戶", "成本", "金額"], ["禾木", "60", "100"], ["青田", "30", "120"], ["禾木", "50", "80"]].iter().enumerate()
        {
            for (c, t) in row.iter().enumerate() {
                b.type_in((s, At::new(r as u32, c as u32)), t);
            }
        }
        (b, s)
    }

    fn all(text: &str) -> Vec<Deed> {
        deeds(text, true)
    }

    /// Asks a real AI, through a real AnyOwl. Only when somebody asks for it: `cargo test -p iceoff real_ai -- --ignored --nocapture`.
    #[test]
    #[ignore = "it needs an AI"]
    fn real_ai_and_a_workbook() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.github/look/orders.xlsx");
        let (_, book) = super::super::open(file.into()).ok().unwrap();
        let owl = Owl::new(std::env::temp_dir().join("iceoff-try.token"), "iceoff", "A try");
        let ask = |system: &str, text: &str, wish: &str| {
            let began = Instant::now();
            let mut end = Err(String::new());
            owl.ask(system, text, wish, |e| match e {
                Event::Done(text) => end = Ok(text),
                Event::Failed(t) => end = Err(t.said),
                _ => {}
            });
            println!("--- after {:.0} s", began.elapsed().as_secs_f32());
            end
        };
        for (sheet, wish) in [
            ("訂單", "哪個客戶買最多？"),
            ("訂單", "三月賣了多少錢？比二月多多少？"),
            ("每月", "加一欄毛利率"),
            ("訂單", "做一張新的表，每個品項賣了幾個、多少錢，由多到少，再畫成圖"),
            ("訂單", "把還沒付款的標出來"),
            ("每月", "哪幾個月虧錢？"),
        ] {
            println!("=== {sheet} | {wish}");
            let here = book.sheet_by_name(sheet).unwrap();
            let workbook = describe(&book, here);
            let mut wrong: Option<(String, String)> = None;
            for _ in 0..2 {
                let (system, text) =
                    table_question(&workbook, "The person is in cell A1.", "2026-12-30", wish, wrong.as_ref().map(|w| (w.0.as_str(), w.1.as_str())));
                let raw = match ask(&system, &text, wish) {
                    Ok(raw) => raw,
                    Err(why) => {
                        println!("FAILED {why}");
                        break;
                    }
                };
                println!("{raw}");
                let done = carry(&book, here, &deeds(&raw, true)).and_then(|d| Ok((answer(&d.book, d.sheet, &d.said)?, d)));
                match done {
                    Err(why) => {
                        println!("--- did not work: {why}");
                        wrong = Some((raw, why));
                    }
                    Ok((said, d)) => {
                        for line in said {
                            let words = line.iter().map(|p| match p {
                                Part::Words(w) => w.clone(),
                                Part::Worth { shown, .. } => format!("[{shown}]"),
                            });
                            println!("--- said: {}", words.collect::<String>());
                        }
                        println!("--- {} cells, {} of them had something in them, {} charts", d.cells.len(), d.over, d.charts.len());
                        for id in d.cells.iter().take(24) {
                            print!("{}={} ", id.1, text_of(&d.book, *id));
                        }
                        println!();
                        break;
                    }
                }
            }
        }
    }

    #[test]
    fn what_is_said_is_reckoned_here() {
        let (b, s) = shop();
        let said = answer(&b, s, &["最大的一筆是 {=INDEX(A2:A4,MATCH(MAX(C2:C4),C2:C4,0))}，{=MAX(C2:C4)} 元，占 {=ROUND(C3/SUM(C2:C4),2)}".into()])
            .unwrap();
        let shown: Vec<&str> = said[0].iter().filter_map(|p| if let Part::Worth { shown, .. } = p { Some(shown.as_str()) } else { None }).collect();
        assert_eq!(shown, ["青田", "120", "0.4"]);
        let why = answer(&b, s, &["{=SUMM(C2:C4)} {=C2/0}".into()]).unwrap_err();
        assert!(why.contains("=SUMM") && why.contains("#DIV/0!"), "{why}");
    }

    #[test]
    fn a_new_column_is_one_step() {
        let (b, s) = shop();
        let steps = |b: &Book| {
            let mut b = b.clone();
            std::iter::from_fn(|| b.can_undo().then(|| b.undo())).count()
        };
        let before = steps(&b);
        let mut d = carry(&b, s, &all("PUT D1 毛利率\nPUT D2:D4 =(C2-B2)/C2\nFORMAT D2:D4 0%\nSORT A1:D4 D down\nSAY 加好了")).ok().unwrap();
        let see = |a: &str| text_of(&d.book, (s, iceoff_calc::at(a).unwrap()));
        assert_eq!(["D1", "D2", "D3", "D4", "A2"].map(see), ["毛利率", "75%", "40%", "38%", "青田"]);
        assert!(d.book.one_step(d.held));
        assert_eq!((steps(&d.book), d.over, d.said.len()), (before + 1, 0, 1));
        let why = carry(&b, s, &all("PUT D2:D4 =B2/Z2")).err().unwrap();
        assert!(why.contains("#DIV/0!"), "{why}");
        assert_eq!(carry(&b, s, &all("PUT C2:C4 1 | 2 | 3")).ok().unwrap().over, 3);
        assert!(carry(&b, s, &all("PUT C2:C4 1 | 2")).is_err());
    }

    #[test]
    fn totals_are_not_added_up_again() {
        let (mut b, s) = shop();
        b.type_in((s, At::new(4, 0)), "合計");
        b.type_in((s, At::new(4, 2)), "=SUM(C2:C4)");
        for f in ["=SUM(C2:C5)", "=SUM(C:C)", "=SUM($C$2:$C$5)", "=SUMPRODUCT((A2:A5<>\"\")*C2:C5)", "=SUM('訂單'!C2:C5)"] {
            let said = answer(&b, s, &[format!("{{{f}}}")]).unwrap();
            assert!(matches!(&said[0][0], Part::Worth { shown, .. } if shown == "300"), "{f} {said:?}");
        }
        assert_eq!(formula(&b, "=INDEX(C2:C5,4)", s).unwrap(), "=INDEX(C2:C5,4)");
        assert!(describe(&b, s).contains("The headings are in row 1, the data in rows 2 to 4. Row 5 has totals."), "{}", describe(&b, s));
        // A column of totals too.
        for (r, t) in ["合計", "=SUM(B2:C2)", "=SUM(B3:C3)", "=SUM(B4:C4)"].iter().enumerate() {
            b.type_in((s, At::new(r as u32, 3)), t);
        }
        assert_eq!(formula(&b, "=SUM(B2:D5)", s).unwrap(), "=SUM(B2:C4)");
    }

    #[test]
    fn a_new_sheet_looks_back_at_the_old_one() {
        let (b, s) = shop();
        let d = carry(&b, s, &all("SHEET 每位客戶\nPUT A1:B1 客戶 | 金額\nPUT A2 =UNIQUE('訂單'!A2:A4)\nPUT B2:B9 =SUMIF('訂單'!$A$2:$A$4,A2,'訂單'!$C$2:$C$4)\nCHART A1:B3 bars")).ok().unwrap();
        assert_ne!(d.sheet, s);
        assert_eq!(text_of(&d.book, (d.sheet, At::new(1, 1))), "180");
        assert_eq!(d.book.sheet(d.sheet).unwrap().used().unwrap().to_string(), "A1:B3");
        assert_eq!(d.charts.len(), 1);
        let (s, a, _) = d.charts[0];
        let has_head = d.book.sheet(s).is_some_and(|s| s.heading_row(a) == Some(a.from.row));
        let t = draw::read(&d.book, s, a, has_head, None);
        assert!(has_head && t.is_some(), "{has_head} {t:?}");
        assert!(!draw::offers(&d.book, &t.unwrap()).is_empty());
    }

    #[test]
    fn a_large_table_is_told_and_not_sent() {
        let mut b = Book::new("表");
        let s = b.sheets()[0].id;
        b.put((s, At::new(0, 0)), "城市");
        b.put((s, At::new(0, 1)), "數量");
        for r in 1..3000 {
            b.put((s, At::new(r, 0)), ["台北", "台中", "高雄"][r as usize % 3]);
            b.put((s, At::new(r, 1)), &r.to_string());
        }
        let t = describe(&b, s);
        assert!(t.len() < 4000, "{}", t.len());
        assert!(t.contains("3 different words: 台中, 高雄, 台北") && t.contains("2999 numbers from 1 to 2999"), "{t}");
    }
}
