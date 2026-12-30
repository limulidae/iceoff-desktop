//! Opens Excel files and writes them back with nothing lost.
//!
//! What a person changes is written into the file they opened: rows nobody touched, charts, pictures, notes and all that is not known here are
//! copied from it to the letter.

mod charts;
mod drawn;
mod looks;
mod names;
pub mod others;
mod picks;
mod read;
mod rules;
mod shift;
mod sieve;
mod tags;
#[cfg(test)]
mod tests;
mod write;

pub use drawn::chart_alone;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use anyhow::{Context, bail};
use iceoff_calc::{Area, Book, Format, Formula, Name, Sheet, Style, Table, area};
use iceoff_office::package::{Package, Relations};

use looks::Looks;
use tags::{Is, Tags, letters};

/// A chart out of another kind of file, with the colours of that file's theme.
pub fn chart(xml: &str, theme: Option<&str>) -> Option<iceoff_calc::Graph> {
    let mut colours = looks::Colours::read(theme, None);
    colours.kept = true;
    charts::chart(xml, &colours)
}

/// Kinds of workbooks, as the file tells them.
const KINDS: [&str; 2] = ["spreadsheetml.sheet.main", "ms-excel"];

/// The first things right inside the outermost element, each with its name.
fn tops(xml: &str) -> Vec<(&str, &str)> {
    let mut tags = Tags::new(xml);
    let Some(root) = tags.next().filter(|r| r.is == Is::Open) else { return vec![] };
    let _ = root;
    let mut made = vec![];
    while let Some(t) = tags.next() {
        if t.is == Is::Close {
            break;
        }
        tags.over(&t);
        made.push((t.name, &xml[t.at.start..tags.at]));
    }
    made
}

/// Whether the elements of a part have something before their names, as in `<x:row>`.
fn is_named_apart(xml: &str) -> bool {
    Tags::new(xml).next().is_some_and(|t| xml[t.at].split([' ', '>']).next().is_some_and(|n| n.contains(':')))
}

/// A sheet as it was when the file was opened.
struct Leaf {
    id: u32,
    part: String,
    /// Its entry in the workbook.
    raw: String,
    was: Arc<Sheet>,
    rows: Vec<(u32, Range<usize>)>,
    shares: bool,
}

/// A name of the workbook's, as the file has it.
struct Said {
    raw: String,
    /// The number of the sheet it is for, as the file counts them.
    on: Option<usize>,
    name: Option<Name>,
}

/// A table's part in the file.
struct TablePart {
    part: String,
    was: Table,
}

/// The file a workbook came from.
pub struct Excel {
    package: Package,
    workbook: String,
    xml: String,
    relations: Relations,
    leaves: Vec<Leaf>,
    names: Vec<Said>,
    tables: Vec<TablePart>,
    looks: Looks,
    strings: Vec<Arc<str>>,
    /// Letters of single cells that are not all alike.
    inline: HashMap<usize, (Arc<str>, Arc<str>)>,
    since_1904: bool,
    sight: usize,
}

/// Tells the kinds of a file that is none of Excel's own.
fn is_other(file: &[u8]) -> Option<&'static str> {
    match file {
        [0xd0, 0xcf, 0x11, 0xe0, ..] => {
            let locked: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
            Some(if file.windows(locked.len()).any(|w| w == locked) { "locked" } else { "old" })
        }
        _ => None,
    }
}

/// Why a file is not opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum No {
    /// It has a password.
    Locked,
    /// It is from before 2007.
    Old,
}

impl std::fmt::Display for No {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            No::Locked => "the file has a password",
            No::Old => "a file from before 2007",
        })
    }
}

impl std::error::Error for No {}

impl Excel {
    pub fn open(file: Vec<u8>) -> anyhow::Result<(Self, Book)> {
        match is_other(&file) {
            Some("locked") => bail!(No::Locked),
            Some(_) => bail!(No::Old),
            None => {}
        }
        let package = Package::new(file)?;
        let workbook = package.main(&KINDS)?;
        let xml = package.text(&workbook).context("no workbook in it")?;
        let relations = package.relations(&workbook);
        let part = |kind: &str| relations.kind(kind).and_then(|p| package.text(p));
        let strings = part("/sharedStrings").map(|x| read::strings(&x)).unwrap_or_default();
        let looks = Looks::read(part("/styles").unwrap_or_default(), part("/theme").as_deref());
        let dynamic = part("/sheetMetadata").map(|x| dynamic(&x)).unwrap_or_default();

        let mut book = Book::blank();
        book.set_plain(looks.all[0].clone());
        book.digit = Some(looks.digit());
        book.usual = Some(looks.usual.clone());
        let ids: Vec<u32> = looks.all.iter().map(|s| book.style(s.clone())).collect();
        let days: Vec<bool> = looks.all.iter().map(|s| s.format.as_ref().is_some_and(|f| Format::read(f).is_moment())).collect();

        let mut since_1904 = false;
        let mut sight = 0;
        let mut entries: Vec<(String, String, bool, Option<String>)> = vec![];
        let mut names: Vec<Said> = vec![];
        let mut tags = Tags::new(&xml);
        while let Some(t) = tags.next() {
            match (t.name, t.is) {
                (_, Is::Close) => {}
                ("workbookPr", _) => since_1904 = t.is_on("date1904"),
                ("workbookView", _) if entries.is_empty() && sight == 0 => sight = t.number("activeTab").unwrap_or(0),
                ("sheet", _) => {
                    let to = t.get("id").and_then(|id| relations.get(&id)).map(|r| r.to.clone());
                    let is_hidden = t.get("state").is_some_and(|s| s != "visible");
                    entries.push((xml[t.at.clone()].to_owned(), t.get("name").unwrap_or_default().into_owned(), is_hidden, to));
                }
                ("definedName", Is::Open) => {
                    let from = t.at.start;
                    let (name, on) = (t.get("name").unwrap_or_default().into_owned(), t.number::<usize>("localSheetId"));
                    let text = tags.words(&t);
                    let formula: Option<Formula> = iceoff_calc::read(&names::from_file(&text)).ok();
                    let name = formula.map(|formula| Name { formula, name: name.into(), sheet: on.map(|i| i as u32) });
                    names.push(Said { name, on, raw: xml[from..tags.at].to_owned() });
                }
                ("extLst" | "customWorkbookViews", _) => {
                    tags.over(&t);
                }
                _ => {}
            }
        }
        if entries.is_empty() {
            bail!("a workbook without sheets");
        }

        // Each sheet on its own, side by side, for some are large.
        let shared = read::Shared { days: &days, dynamic: &dynamic, looks: &ids, since_1904, strings: &strings };
        let all: Vec<Option<read::Got>> = std::thread::scope(|s| {
            let package = &package;
            let (shared, looks) = (&shared, &looks);
            let waits: Vec<_> = entries
                .iter()
                .map(|e| e.3.clone().filter(|p| !p.contains("chartsheets") && !p.contains("dialogsheets") && !p.contains("macrosheets")))
                .map(|p| {
                    s.spawn(move || {
                        p.and_then(|p| package.text(&p)).map(|x| {
                            let mut got = read::sheet(&x, shared);
                            got.sheet.rules = rules::read(&got.rules.iter().map(|r| &x[r.clone()]).collect::<Vec<_>>(), looks);
                            got.sheet.picks = picks::read(got.picks.clone().map(|r| &x[r]), got.end.clone().map(|r| &x[r]));
                            got
                        })
                    })
                })
                .collect();
            waits.into_iter().map(|w| w.join().ok().flatten()).collect()
        });
        let mut leaves = vec![];
        let mut inline = HashMap::new();
        let mut bare = vec![];
        for ((raw, name, is_hidden, part), got) in entries.into_iter().zip(all) {
            let id = book.add_sheet(&name);
            let is_sheet = got.is_some();
            let got = got.unwrap_or_default();
            if let Some(s) = book.sheet_mut(id) {
                *s = Sheet { hidden: is_hidden, id, is_other: !is_sheet, name: s.name.clone(), ..got.sheet };
            }
            inline.extend(got.inline.into_iter().map(|(t, raw)| (t.as_ptr() as usize, (t, raw))));
            bare.extend(got.bare.into_iter().map(|at| (id, at)));
            leaves.push(Leaf { id, part: part.unwrap_or_default(), raw, rows: got.rows, shares: got.shares, was: Arc::default() });
        }
        names.iter().filter_map(|n| n.name.clone()).for_each(|n| book.add_name(n));
        let mut tables = vec![];
        for leaf in leaves.iter().filter(|l| !l.part.is_empty()) {
            for r in package.relations(&leaf.part).all.iter().filter(|r| r.kind.ends_with("/table")) {
                let Some(xml) = package.text(&r.to) else { continue };
                if let Some(was) = table(&xml, leaf.id) {
                    if let Some(raw) = tops(&xml).into_iter().find(|p| p.0 == "autoFilter")
                        && let Some(f) = sieve::read(raw.1)
                        && let Some(s) = book.sheet_mut(leaf.id)
                    {
                        sieve::take(s, iceoff_calc::Filter { table: Some(was.name.clone()), ..f });
                    }
                    book.add_table(was.clone());
                    tables.push(TablePart { part: r.to.clone(), was });
                }
            }
        }
        for leaf in leaves.iter().filter(|l| !l.part.is_empty()) {
            let Some(part) = package.relations(&leaf.part).all.iter().find(|r| r.kind.ends_with("/drawing")).map(|r| r.to.clone()) else { continue };
            let all = charts::read(&package, &part, &looks.colours);
            if let Some(s) = book.sheet_mut(leaf.id) {
                s.drawings = all;
            }
        }
        read::note_foreign(&mut book);
        book.sight = sight.min(leaves.len() - 1);
        book.tie_all();
        // Results that the file does not have, or that are others each day.
        book.reckon(bare);
        for l in &mut leaves {
            l.was = book.sheets().iter().find(|s| s.id == l.id).cloned().unwrap_or_default();
        }
        Ok((Self { inline, leaves, looks, names, package, relations, sight: book.sight, since_1904, strings, tables, workbook, xml }, book))
    }

    /// A workbook that no file has been made of yet.
    pub fn fresh() -> anyhow::Result<(Self, Book)> {
        Self::open(write::empty()?)
    }

    pub fn file(&self) -> &[u8] {
        self.package.file()
    }

    pub fn rule_looks(&self) -> &[Style] {
        &self.looks.rules
    }
}

/// Which entries for cells mean that a formula fills as many as it needs.
fn dynamic(xml: &str) -> Vec<bool> {
    let mut kinds: Vec<String> = vec![];
    let mut future: Vec<bool> = vec![];
    let mut made = vec![];
    let (mut in_future, mut in_cells) = (false, false);
    for t in Tags::new(xml) {
        match (t.name, t.is) {
            ("metadataType", Is::Open | Is::Alone) => kinds.push(t.get("name").unwrap_or_default().into_owned()),
            ("futureMetadata", is) => in_future = is == Is::Open && t.get("name").as_deref() == Some("XLDAPR"),
            ("cellMetadata", is) => in_cells = is == Is::Open,
            ("dynamicArrayProperties", Is::Open | Is::Alone) if in_future => future.push(t.is_on("fDynamic")),
            ("rc", Is::Open | Is::Alone) if in_cells => {
                let kind = t.number::<usize>("t").and_then(|k| kinds.get(k.checked_sub(1)?));
                made.push(kind.is_some_and(|k| k == "XLDAPR") && t.number::<usize>("v").and_then(|v| future.get(v)) == Some(&true));
            }
            _ => {}
        }
    }
    made
}

fn table(xml: &str, sheet: u32) -> Option<Table> {
    let mut tags = Tags::new(xml);
    let t = tags.next()?;
    let on = |name: &str, usual: u32| t.number::<u32>(name).unwrap_or(usual) > 0;
    let area: Area = area(&t.get("ref")?)?;
    let name: Arc<str> = t.get("displayName").or_else(|| t.get("name"))?.as_ref().into();
    let (has_headings, has_totals) = (on("headerRowCount", 1), on("totalsRowCount", 0));
    let headings = tags
        .filter(|t| t.name == "tableColumn" && t.is != Is::Close)
        .map(|t| t.get("name").map_or_else(Arc::default, |n| letters(&n).into()))
        .collect();
    Some(Table { area, has_headings, has_totals, headings, name, sheet })
}
