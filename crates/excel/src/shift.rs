//! What a file has that is not read here, but says where on a sheet it belongs: it goes along when rows and columns do.

use std::borrow::Cow;
use std::fmt::Write;

use iceoff_calc::{Area, At, Book, COLUMNS, Move, Named, ROWS, area, letters};
use iceoff_office::raw::escaped;

use crate::looks::with;
use crate::tags::{Is, Tags, plain};

pub struct Shift<'a> {
    pub book: &'a Book,
    /// The names the sheets had when the file was opened.
    pub was: Vec<(u32, String)>,
}

/// As it stands in a file, where whole columns are told by their first and last cell.
pub fn place(a: Area) -> String {
    let cell = |at: At| format!("{}{}", letters(at.column), at.row + 1);
    if a.is_one() { cell(a.from) } else { format!("{}:{}", cell(a.from), cell(a.to)) }
}

impl Shift<'_> {
    /// Whether anything is elsewhere than it was.
    pub fn is_needed(&self) -> bool {
        !self.book.moves().is_empty() || self.was.iter().any(|(id, name)| self.book.sheet(*id).is_none_or(|s| *s.name != **name))
    }

    fn all(&self, sheet: u32) -> impl Iterator<Item = &Move> {
        self.book.moves().iter().filter(move |m| m.sheet == sheet)
    }

    pub fn area(&self, sheet: u32, a: Area) -> Option<Area> {
        self.all(sheet).try_fold(a, |a, m| m.area(a))
    }

    /// `A1:B2 C5`
    fn places(&self, sheet: u32, text: &str) -> Option<String> {
        let all: Vec<String> = text.split_whitespace().filter_map(|t| Some(self.area(sheet, area(t)?).map(place))).flatten().collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    fn named(&self, own: u32, n: &Named) -> Option<Named> {
        let id = match &n.sheet {
            None => Some(own),
            Some(s) => self.was.iter().find(|w| w.1.to_lowercase() == s.to_lowercase()).map(|w| w.0),
        };
        // A sheet of another workbook, or none at all.
        let Some(id) = id else { return Some(n.clone()) };
        let sheet = self.book.sheet(id)?;
        Some(Named { area: self.area(id, n.area)?, sheet: n.sheet.as_ref().map(|_| sheet.name.clone()), ..n.clone() })
    }

    /// A formula as it stands in the file. Nothing if it stays as it is.
    pub fn formula(&self, own: u32, text: &str) -> Option<String> {
        if let Ok(f) = iceoff_calc::read(text) {
            return f.with(|n| self.named(own, n)).map(|f| f.text.to_string());
        }
        // Several places, as for the rows and columns that are printed on each page.
        let parts: Vec<&str> = split(text);
        if parts.len() < 2 {
            return None;
        }
        let new: Vec<Option<String>> = parts.iter().map(|p| self.formula(own, p)).collect();
        new.iter()
            .any(Option::is_some)
            .then(|| parts.iter().zip(new).map(|(p, n)| n.unwrap_or_else(|| (*p).to_owned())).collect::<Vec<_>>().join(","))
    }

    /// Everything in a piece of XML that says where it belongs. What belongs nowhere any more is left out.
    pub fn xml(&self, sheet: u32, xml: &str) -> String {
        const WHERE: [&str; 5] = ["ref", "sqref", "activeCell", "topLeftCell", "pivotSelection"];
        // Of these there may be none without a place.
        const GOES: [&str; 11] = [
            "conditionalFormatting",
            "dataValidation",
            "hyperlink",
            "comment",
            "threadedComment",
            "protectedRange",
            "ignoredError",
            "cfRule",
            "sortState",
            "sortCondition",
            "cellWatch",
        ];
        const FORMULAS: [&str; 9] = ["formula", "formula1", "formula2", "f", "calculatedColumnFormula", "totalsRowFormula", "sqref", "ref", "cfvo"];
        let mut made = String::with_capacity(xml.len());
        let mut done = 0;
        let mut tags = Tags::new(xml);
        while let Some(t) = tags.next() {
            if t.is == Is::Close {
                continue;
            }
            let mut new: Vec<(&str, Option<String>)> = vec![];
            let mut gone = false;
            for (n, v, _) in t.each() {
                if n == "location" && t.name == "hyperlink" {
                    new.extend(self.formula(sheet, &plain(v)).map(|f| (n, Some(f))));
                } else if t.name == "cfvo" && n == "val" {
                    new.extend(self.formula(sheet, &plain(v)).map(|f| (n, Some(f))));
                } else if WHERE.contains(&n) || t.name == "cellWatch" && n == "r" {
                    let to = self.places(sheet, &plain(v));
                    gone |= to.is_none() && GOES.contains(&t.name);
                    if let Some(to) = to.filter(|to| *to != plain(v)) {
                        new.push((n, Some(to)));
                    }
                }
            }
            if gone {
                made.push_str(&xml[done..t.at.start]);
                tags.over(&t);
                done = tags.at;
                continue;
            }
            if !new.is_empty() {
                made.push_str(&xml[done..t.at.start]);
                made.push_str(&with(&xml[t.at.clone()], &new));
                done = t.at.end;
            }
            if t.is == Is::Open && FORMULAS.contains(&t.name) {
                let from = tags.at;
                let raw = tags.over(&t);
                if raw.contains('<') {
                    tags.at = from;
                    continue;
                }
                let text = plain(raw);
                let to = if t.name == "sqref" { self.places(sheet, &text) } else { self.formula(sheet, &text) };
                if let Some(to) = to {
                    made.push_str(&xml[done..from]);
                    made.push_str(&escaped(&to));
                    done = from + raw.len();
                }
            }
        }
        made.push_str(&xml[done..]);
        // Counted lists that have lost some.
        made
    }

    /// Where pictures and charts are held: `<xdr:col>` and `<xdr:row>`, and in old notes `<x:Row>` and `<x:Column>`.
    pub fn anchors(&self, sheet: u32, xml: &str) -> String {
        let mut made = String::with_capacity(xml.len());
        let mut done = 0;
        let mut tags = Tags::new(xml);
        while let Some(t) = tags.next() {
            let rows = match t.name {
                "row" | "Row" => true,
                "col" | "Column" => false,
                "Anchor" if t.is == Is::Open => {
                    let from = tags.at;
                    let raw = tags.over(&t);
                    let mut all: Vec<i64> = raw.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                    if all.len() == 8 {
                        for (i, rows) in [(0, false), (2, true), (4, false), (6, true)] {
                            all[i] = i64::from(self.line(sheet, rows, all[i].max(0) as u32));
                        }
                        made.push_str(&xml[done..from]);
                        made.push_str(&all.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "));
                        done = from + raw.len();
                    }
                    continue;
                }
                _ => continue,
            };
            if t.is != Is::Open {
                continue;
            }
            let from = tags.at;
            let raw = tags.over(&t);
            if let Ok(n) = raw.trim().parse::<u32>() {
                made.push_str(&xml[done..from]);
                let _ = write!(made, "{}", self.line(sheet, rows, n));
                done = from + raw.len();
            }
        }
        made.push_str(&xml[done..]);
        made
    }

    /// Where a row or column is now, or the one that took its place.
    fn line(&self, sheet: u32, rows: bool, n: u32) -> u32 {
        let most = if rows { ROWS } else { COLUMNS } - 1;
        self.all(sheet).filter(|m| m.rows == rows).fold(n, |n, m| m.one(n).unwrap_or(m.at)).min(most)
    }

    /// Places where a page ends.
    pub fn breaks(&self, sheet: u32, rows: bool, xml: &str) -> String {
        let mut made = String::new();
        let mut done = 0;
        for t in Tags::new(xml).filter(|t| t.name == "brk") {
            let Some(n) = t.number::<u32>("id") else { continue };
            made.push_str(&xml[done..t.at.start]);
            made.push_str(&with(&xml[t.at.clone()], &[("id", Some(self.line(sheet, rows, n).to_string()))]));
            done = t.at.end;
        }
        made.push_str(&xml[done..]);
        made
    }

    /// Names a sheet by the name it has now.
    pub fn sheet_name(&self, was: &str) -> Option<Cow<'_, str>> {
        let id = self.was.iter().find(|w| w.1 == was)?.0;
        self.book.sheet(id).map(|s| Cow::Borrowed(&*s.name))
    }

    pub fn id(&self, was: &str) -> Option<u32> {
        self.was.iter().find(|w| w.1 == was).map(|w| w.0)
    }
}

/// At the commas that are in no bracket and no quotation marks.
pub fn split(text: &str) -> Vec<&str> {
    let (mut made, mut from, mut deep, mut quote) = (vec![], 0, 0, None);
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '(' | '{') => deep += 1,
            (None, ')' | '}') => deep -= 1,
            (None, ',') if deep == 0 => {
                made.push(&text[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    made.push(&text[from..]);
    made
}
