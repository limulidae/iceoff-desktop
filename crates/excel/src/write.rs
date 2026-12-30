//! What was changed, written into the file it was opened from.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

use iceoff_calc::{Area, At, Book, Cell, Columns, FILTERED, Fault, Filter, Name, Row, Sheet, Style, Value, What};
use iceoff_office::package::{Changes, before_end};
use iceoff_office::raw::{children, escaped, inside, open};

use crate::looks::{MAIN, dressed, own, with};
use crate::shift::{Shift, place};
use crate::tags::{Is, Tags, written};
use crate::{Excel, is_named_apart, names::to_file, tops};

const TIES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KIND: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// The order in which a sheet's things have to come.
const ORDER: [&str; 38] = [
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetData",
    "sheetCalcPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "sortState",
    "dataConsolidate",
    "customSheetViews",
    "mergeCells",
    "phoneticPr",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "customProperties",
    "cellWatches",
    "ignoredErrors",
    "smartTags",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "drawingHF",
    "picture",
    "oleObjects",
    "controls",
    "tableParts",
    "extLst",
];

const CHANGED: &str = "xl/worksheets/sheet";

/// The letters of all cells, told once each.
struct Strings<'a> {
    /// Those of the file, by where they are in this computer. Letters that are not all alike stay so wherever their cell goes.
    own: HashMap<usize, u32>,
    plain: HashMap<Arc<str>, u32>,
    inline: &'a HashMap<usize, (Arc<str>, Arc<str>)>,
    new: Vec<Arc<str>>,
    count: u32,
}

impl Strings<'_> {
    fn place(&mut self, t: &Arc<str>) -> u32 {
        if let Some(i) = self.own.get(&(t.as_ptr() as usize)).or_else(|| self.plain.get(t)) {
            return *i;
        }
        let i = self.count + self.new.len() as u32;
        self.new.push(t.clone());
        self.plain.insert(t.clone(), i);
        i
    }
}

/// All that a sheet is written with.
struct Pen<'a, 'b> {
    strings: &'a mut Strings<'b>,
    /// By the workbook's number of a style, the file's.
    looks: &'a HashMap<u32, u32>,
    /// What a cell says whose formula fills as many cells as it needs.
    dynamic: Option<u32>,
    /// Headings of tables have to be words, and all different.
    forced: &'a HashMap<(u32, At), Arc<str>>,
    /// By how cells look that a rule applies to, where the file has that.
    marks: &'a HashMap<Style, u32>,
    /// Put before each new row where the part's own names are written another way.
    of: String,
}

pub fn empty() -> anyhow::Result<Vec<u8>> {
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{KIND}.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{KIND}.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{KIND}.styles+xml\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            format!(
                "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{TIES}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{TIES}\"><bookViews><workbookView/></bookViews><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{TIES}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{TIES}/styles\" Target=\"styles.xml\"/></Relationships>"
            ),
        ),
        ("xl/worksheets/sheet1.xml", bare_sheet()),
        (
            "xl/styles.xml",
            format!(
                "{HEAD}<styleSheet xmlns=\"{MAIN}\"><fonts count=\"1\"><font><sz val=\"12\"/><name val=\"Microsoft JhengHei\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>"
            ),
        ),
    ];
    iceoff_office::package::made(&parts)
}

fn bare_sheet() -> String {
    format!(
        "{HEAD}<worksheet xmlns=\"{MAIN}\" xmlns:r=\"{TIES}\"><sheetViews><sheetView workbookViewId=\"0\"/></sheetViews><sheetFormatPr defaultRowHeight=\"21\" customHeight=\"1\" defaultColWidth=\"12.625\"/><sheetData/></worksheet>"
    )
}

/// How deep a style is in the workbook's list, for all that are used.
fn used(book: &Book) -> Vec<u32> {
    let mut is = vec![false; book.styles().len()];
    for s in book.sheets() {
        s.columns.iter().for_each(|c| is[c.style as usize] = true);
        for row in s.rows.values() {
            is[row.style as usize] = true;
            row.cells.iter().for_each(|c| is[c.1.style as usize] = true);
        }
    }
    (0..is.len() as u32).filter(|i| is[*i as usize]).collect()
}

impl Excel {
    /// The file with all that is another now in the book.
    pub fn save(&self, book: &Book) -> anyhow::Result<Vec<u8>> {
        let mut changes = Changes::new();
        let mut gone: Vec<String> = vec![];
        let shift = Shift { book, was: self.leaves.iter().map(|l| (l.id, l.was.name.to_string())).collect() };
        let moved = shift.is_needed();

        // Looks
        let all = used(book);
        let styles: Vec<&Style> = all.iter().map(|i| book.style_of(*i)).collect();
        let mut ruled: Vec<&Style> = vec![];
        for r in book.sheets().iter().flat_map(|s| &s.rules).filter(|r| r.from.is_none() && *r.look != Style::default()) {
            if !ruled.contains(&&*r.look) {
                ruled.push(&r.look);
            }
        }
        let (numbers, marks, new) = self.looks.write(&styles, &ruled);
        let marks: HashMap<Style, u32> = ruled.into_iter().cloned().zip(marks).collect();
        let looks: HashMap<u32, u32> = all.into_iter().zip(numbers).collect();
        let mut relations = self.relations.clone();
        let mut types = self.package.text("[Content_Types].xml").unwrap_or_default();
        let folder = self.workbook.rsplit_once('/').map_or(String::new(), |f| format!("{}/", f.0));
        let add = |kind: &str, name: &str, of: &str, relations: &mut iceoff_office::package::Relations, types: &mut String| {
            let part = format!("{folder}{name}");
            relations.add(kind, &part, name, false);
            *types = before_end(types, &format!("<Override PartName=\"/{part}\" ContentType=\"{KIND}.{of}+xml\"/>"));
            part
        };
        if let Some(new) = new {
            let part =
                relations.kind("/styles").map(str::to_owned).unwrap_or_else(|| add("styles", "styles.xml", "styles", &mut relations, &mut types));
            changes.insert(part, new.into_bytes());
        }

        // Whether anything is in the workbook that only Excel can reckon, or a formula that needs more cells than it did.
        let fills = |c: &Cell| matches!(&c.what, What::Formula(w) if !w.old && (w.lifted || w.fills != (1, 1)));
        let is_foreign =
            |c: &Cell| matches!(&c.what, What::Formula(w) if w.foreign) || matches!(c.what, What::Kept(_)) || c.value == Value::Fault(Fault::Spill);
        let cells = || book.sheets().iter().flat_map(|s| s.rows.values()).flat_map(|r| &r.cells).map(|c| &c.1);
        let mut dynamic = None;
        if cells().any(fills) {
            let old = relations.kind("/sheetMetadata").map(str::to_owned);
            let (index, new) = metadata(old.as_ref().and_then(|p| self.package.text(p)));
            dynamic = Some(index);
            if let Some(new) = new {
                let part = old.unwrap_or_else(|| add("sheetMetadata", "metadata.xml", "sheetMetadata", &mut relations, &mut types));
                changes.insert(part, new.into_bytes());
            }
        }

        // Tables, whose headings are in cells too.
        let mut forced: HashMap<(u32, At), Arc<str>> = HashMap::new();
        for t in &self.tables {
            let Some(now) = book.tables().iter().find(|n| n.name == t.was.name) else { continue };
            let headings = headings(book, now);
            if now.has_headings {
                for (i, h) in headings.iter().enumerate() {
                    let at = At::new(now.area.from.row, now.area.from.column + i as u32);
                    if !matches!(book.see((now.sheet, at)), Value::Text(t) if **t == **h) {
                        forced.insert((now.sheet, at), h.clone());
                    }
                }
            }
            let filter = |s: Option<&Sheet>| s.and_then(|s| s.filters.iter().find(|f| f.table.as_ref() == Some(&t.was.name)).cloned());
            let asked = filter(book.sheet(now.sheet));
            let asks_other = asked != filter(self.leaves.iter().find(|l| l.id == t.was.sheet).map(|l| &*l.was));
            let is_same = now.area == t.was.area && headings == t.was.headings && !moved && !asks_other;
            if let Some(xml) = self.package.text(&t.part).filter(|_| !is_same) {
                changes.insert(
                    t.part.clone(),
                    table(&shift.xml(now.sheet, &xml), now.area, &headings, &t.was.headings, asked.filter(|_| asks_other)).into_bytes(),
                );
            }
        }

        // The sheets
        let mut strings = Strings {
            count: self.strings.len() as u32,
            inline: &self.inline,
            new: vec![],
            own: self.strings.iter().enumerate().map(|(i, s)| (s.as_ptr() as usize, i as u32)).collect(),
            plain: HashMap::new(),
        };
        let mut formulas_moved = self.since_1904;
        let mut entries: Vec<(u32, String)> = vec![];
        let mut new_parts: HashMap<u32, String> = HashMap::new();
        let mut number = self.leaves.iter().filter_map(|l| Tags::new(&l.raw).next()?.number::<u32>("sheetId")).max().unwrap_or(0);
        let mut part_number = (1..).find(|i| !self.package.has(&format!("{CHANGED}{i}.xml"))).unwrap_or(1);
        for s in book.sheets() {
            let state = |old: &str| dressed(old, &[("name", Some(s.name.to_string())), ("state", s.hidden.then(|| "hidden".to_owned()))]);
            if let Some(leaf) = self.leaves.iter().find(|l| l.id == s.id) {
                let hides = s.hidden != leaf.was.hidden || s.name != leaf.was.name;
                entries.push((s.id, if hides { state(&leaf.raw) } else { leaf.raw.clone() }));
                let is_seen = (book.sheet_number(s.id) == book.sight) == (self.leaves.iter().position(|l| l.id == s.id) == Some(self.sight));
                if s.is_other || Arc::ptr_eq(s, &leaf.was) && !moved && !self.since_1904 && is_seen {
                    continue;
                }
                let Some(old) = self.package.text(&leaf.part) else { continue };
                let mut pen = Pen { dynamic, forced: &forced, looks: &looks, marks: &marks, of: String::new(), strings: &mut strings };
                formulas_moved |= is_other_work(&leaf.was, s);
                let new = sheet(&old, s, Some((&leaf.was, &leaf.rows, leaf.shares)), book, &mut pen, moved.then_some(&shift), self.since_1904);
                changes.insert(leaf.part.clone(), new.into_bytes());
                if moved {
                    self.go_along(&leaf.part, s.id, &shift, &mut changes);
                }
            } else {
                number += 1;
                let name = format!("worksheets/sheet{part_number}.xml");
                part_number += 1;
                let part = add("worksheet", &name, "worksheet", &mut relations, &mut types);
                let id = relations.all.iter().find(|r| r.to == part).map(|r| r.id.clone()).unwrap_or_default();
                let link = self
                    .leaves
                    .first()
                    .and_then(|l| Tags::new(&l.raw).next()?.each().find(|e| e.0 == "id").map(|e| e.2.split('=').next().unwrap_or("r:id").to_owned()));
                entries.push((s.id, state(&format!("<sheet name=\"\" sheetId=\"{number}\" {}=\"{id}\"/>", link.unwrap_or_else(|| "r:id".into())))));
                let mut pen = Pen { dynamic, forced: &forced, looks: &looks, marks: &marks, of: String::new(), strings: &mut strings };
                new_parts.insert(s.id, part.clone());
                changes.insert(part, sheet(&bare_sheet(), s, None, book, &mut pen, None, false).into_bytes());
                formulas_moved = true;
            }
        }

        // Charts and pictures
        for s in book.sheets().iter().filter(|s| !s.is_other) {
            let leaf = self.leaves.iter().find(|l| l.id == s.id);
            let Some(part) = leaf.map(|l| l.part.clone()).or_else(|| new_parts.get(&s.id).cloned()) else { continue };
            let mut desk = crate::drawn::Desk { book, changes: &mut changes, gone: &mut gone, package: &self.package, types: &mut types };
            desk.sheet(&part, s, leaf.map_or(&[], |l| &l.was.drawings));
        }

        // Sheets that are no longer there
        for l in self.leaves.iter().filter(|l| book.sheet(l.id).is_none() && !l.part.is_empty()) {
            formulas_moved = true;
            gone.push(l.part.clone());
            let (dir, file) = l.part.rsplit_once('/').unwrap_or(("", &l.part));
            gone.push(format!("{dir}/_rels/{file}.rels"));
            let tag = |xml: &str, at: &dyn Fn(&crate::tags::Tag) -> bool| Tags::new(xml).find(|t| at(t)).map(|t| t.at);
            if let Some(at) = tag(&types, &|t| t.get("PartName").is_some_and(|p| p.trim_start_matches('/') == l.part)) {
                types.replace_range(at, "");
            }
            if let Some(id) = relations.all.iter().find(|r| r.to == l.part).map(|r| r.id.clone())
                && let Some(at) = tag(&relations.xml, &|t| t.get("Id").as_deref() == Some(&id))
            {
                relations.xml.replace_range(at, "");
                relations.changed = true;
            }
        }
        // The order in which an old Excel reckoned. One that has a cell without a formula in it is taken for damaged.
        if formulas_moved && let Some(part) = relations.kind("/calcChain").map(str::to_owned) {
            if let Some(at) = Tags::new(&relations.xml).find(|t| t.get("Type").is_some_and(|k| k.ends_with("/calcChain"))).map(|t| t.at) {
                relations.xml.replace_range(at, "");
                relations.changed = true;
            }
            if let Some(at) = Tags::new(&types).find(|t| t.get("PartName").is_some_and(|p| p.trim_start_matches('/') == part)).map(|t| t.at) {
                types.replace_range(at, "");
            }
            gone.push(part);
        }

        if !strings.new.is_empty() {
            let new = std::mem::take(&mut strings.new);
            let old = relations.kind("/sharedStrings").map(str::to_owned);
            let xml = old.as_ref().and_then(|p| self.package.text(p)).unwrap_or_else(|| format!("{HEAD}<sst xmlns=\"{MAIN}\"></sst>"));
            let of = if is_named_apart(&xml) { format!(" xmlns=\"{MAIN}\"") } else { String::new() };
            let all: String = new.iter().map(|t| format!("<si{of}><t xml:space=\"preserve\">{}</t></si>", written(t))).collect();
            let mut xml = before_end(&xml, &all);
            if let Some(root) = Tags::new(&xml).next() {
                let tag = with(&xml[root.at.clone()], &[("count", None), ("uniqueCount", Some((strings.count as usize + new.len()).to_string()))]);
                xml.replace_range(root.at, &tag);
            }
            let part = old.unwrap_or_else(|| add("sharedStrings", "sharedStrings.xml", "sharedStrings", &mut relations, &mut types));
            changes.insert(part, xml.into_bytes());
        }

        let again = !changes.is_empty() && cells().any(is_foreign);
        let xml = self.workbook_xml(book, &entries, &shift, again);
        if xml != self.xml {
            changes.insert(self.workbook.clone(), xml.into_bytes());
        }
        if relations.changed {
            let (dir, file) = self.workbook.rsplit_once('/').unwrap_or(("", &self.workbook));
            changes.insert(format!("{dir}/_rels/{file}.rels").trim_start_matches('/').to_owned(), relations.xml.clone().into_bytes());
        }
        if self.package.text("[Content_Types].xml").as_ref() != Some(&types) {
            changes.insert("[Content_Types].xml".into(), types.into_bytes());
        }
        self.package.with_and_without(&changes, &gone)
    }

    /// Charts, pictures, notes and what else is on a sheet, when rows and columns before them have come or gone.
    fn go_along(&self, part: &str, sheet: u32, shift: &Shift, changes: &mut Changes) {
        let mut note = |part: &str, new: &dyn Fn(&str) -> String| {
            let old = changes.get(part).map(|c| String::from_utf8_lossy(c).into_owned()).or_else(|| self.package.text(part));
            if let Some(old) = old {
                let new = new(&old);
                if new != old {
                    changes.insert(part.to_owned(), new.into_bytes());
                }
            }
        };
        for r in self.package.relations(part).all.iter().filter(|r| !r.outside) {
            let kind = r.kind.rsplit('/').next().unwrap_or_default();
            match kind {
                "comments" | "threadedComment" => note(&r.to, &|x| shift.xml(sheet, x)),
                "vmlDrawing" => note(&r.to, &|x| shift.anchors(sheet, x)),
                "drawing" => {
                    for c in self.package.relations(&r.to).all.iter().filter(|r| !r.outside && r.kind.contains("chart")) {
                        // A chart names its sheets, so whose it is makes no difference.
                        note(&c.to, &|x| shift.xml(u32::MAX, x));
                    }
                }
                "pivotTable" => {
                    note(&r.to, &|x| shift.xml(sheet, x));
                    for c in self.package.relations(&r.to).all.iter().filter(|r| r.kind.ends_with("/pivotCacheDefinition")) {
                        note(&c.to, &|x| {
                            let Some(t) = Tags::new(x).find(|t| t.name == "worksheetSource") else { return x.to_owned() };
                            let Some(was) = t.get("sheet") else { return x.to_owned() };
                            let Some(id) = shift.id(&was) else { return x.to_owned() };
                            let mut said = vec![("sheet", shift.sheet_name(&was).map(|s| s.into_owned()))];
                            if let Some(a) = t.get("ref").and_then(|r| shift.area(id, iceoff_calc::area(&r)?)) {
                                said.push(("ref", Some(place(a))));
                            }
                            format!("{}{}{}", &x[..t.at.start], with(&x[t.at.clone()], &said), &x[t.at.end..])
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn workbook_xml(&self, book: &Book, entries: &[(u32, String)], shift: &Shift, again: bool) -> String {
        let of = if is_named_apart(&self.xml) { format!(" xmlns=\"{MAIN}\"") } else { String::new() };
        let mut parts: Vec<(String, String)> = tops(&self.xml).into_iter().map(|(n, x)| (n.to_owned(), x.to_owned())).collect();
        let was: Vec<(u32, &str)> = self.leaves.iter().map(|l| (l.id, l.raw.as_str())).collect();
        let now: Vec<(u32, &str)> = entries.iter().map(|e| (e.0, e.1.as_str())).collect();
        if was != now
            && let Some(p) = parts.iter_mut().find(|p| p.0 == "sheets")
        {
            let all: String = now
                .iter()
                .map(|e| {
                    if e.1.contains("sheetId=") && !was.contains(e) && !of.is_empty() && !e.1.contains(':') { own(e.1, &of) } else { e.1.to_owned() }
                })
                .collect();
            let (open, close) = (open(&p.1).to_owned(), p.1.rfind("</").map_or("", |i| &p.1[i..]).to_owned());
            p.1 = format!("{open}{all}{close}");
        }
        // Names
        let known: Vec<&Name> = self.names.iter().filter_map(|n| n.name.as_ref()).collect();
        if known.len() != book.names().len()
            || known.iter().zip(book.names()).any(|(a, b)| *a != b)
            || was.iter().map(|w| w.0).ne(now.iter().map(|n| n.0))
            || shift.is_needed()
        {
            let on = |id: u32| book.sheets().iter().position(|s| s.id == id);
            let mut all: Vec<String> = vec![];
            let mut left: Vec<&Name> = book.names().iter().collect();
            for n in &self.names {
                let id = n.on.and_then(|i| self.leaves.get(i)).map(|l| l.id);
                let place = id.map(on);
                if place == Some(None) {
                    if let Some(name) = &n.name {
                        left.retain(|l| !(l.name == name.name && l.sheet == name.sheet));
                    }
                    continue;
                }
                let local = ("localSheetId", place.flatten().map(|p| p.to_string()));
                let raw = if n.on.is_some() { dressed(&n.raw, &[local]) } else { n.raw.clone() };
                let text = |new: &str| format!("{}{}</{}>", open(&raw), escaped(new), raw[1..].split([' ', '>']).next().unwrap_or("definedName"));
                match &n.name {
                    Some(name) => {
                        let Some(i) = left.iter().position(|l| l.name == name.name && l.sheet == name.sheet) else { continue };
                        let now = left.remove(i);
                        all.push(if now.formula == name.formula { raw } else { text(&to_file(&now.formula.text)) });
                    }
                    None => {
                        all.push(shift.formula(id.unwrap_or(u32::MAX), &crate::tags::plain(inside(&raw))).map_or_else(|| raw.clone(), |f| text(&f)))
                    }
                }
            }
            for n in left {
                let local = n.sheet.and_then(on).map(|i| format!(" localSheetId=\"{i}\"")).unwrap_or_default();
                let local = if *n.name == *FILTERED { format!("{local} hidden=\"1\"") } else { local };
                all.push(format!("<definedName{of} name=\"{}\"{local}>{}</definedName>", escaped(&n.name), escaped(&to_file(&n.formula.text))));
            }
            let at = parts.iter().position(|p| p.0 == "definedNames");
            match at {
                Some(i) if all.is_empty() => {
                    parts.remove(i);
                }
                Some(i) if parts[i].1.ends_with("/>") => parts[i].1 = format!("<definedNames{of}>{}</definedNames>", all.concat()),
                Some(i) => {
                    let (open, close) = (open(&parts[i].1).to_owned(), parts[i].1.rfind("</").map_or("", |c| &parts[i].1[c..]).to_owned());
                    parts[i].1 = format!("{open}{}{close}", all.concat());
                }
                None if !all.is_empty() => {
                    let after = parts
                        .iter()
                        .rposition(|p| matches!(p.0.as_str(), "sheets" | "functionGroups" | "externalReferences"))
                        .map_or(parts.len(), |i| i + 1);
                    parts.insert(after, ("definedNames".into(), format!("<definedNames{of}>{}</definedNames>", all.concat())));
                }
                None => {}
            }
        }
        if again {
            match parts.iter_mut().find(|p| p.0 == "calcPr") {
                Some(p) => p.1 = dressed(&p.1, &[("fullCalcOnLoad", Some("1".into()))]),
                None => {
                    let after =
                        parts.iter().rposition(|p| matches!(p.0.as_str(), "sheets" | "functionGroups" | "externalReferences" | "definedNames"));
                    parts.insert(
                        after.map_or(parts.len(), |i| i + 1),
                        ("calcPr".into(), format!("<calcPr{of} calcId=\"191029\" fullCalcOnLoad=\"1\"/>")),
                    );
                }
            }
        }
        if self.since_1904
            && let Some(p) = parts.iter_mut().find(|p| p.0 == "workbookPr")
        {
            p.1 = dressed(&p.1, &[("date1904", None)]);
        }
        if (book.sight != self.sight || self.leaves.len() != entries.len())
            && let Some(p) = parts.iter_mut().find(|p| p.0 == "bookViews")
            && let Some(t) = Tags::new(&p.1).find(|t| t.name == "workbookView").map(|t| t.at)
        {
            let new = with(&p.1[t.clone()], &[("activeTab", (book.sight > 0).then(|| book.sight.to_string())), ("firstSheet", None)]);
            p.1.replace_range(t, &new);
        }
        // As it came, with what stands between the elements, if there is nothing new.
        if parts.iter().map(|p| (p.0.as_str(), p.1.as_str())).eq(tops(&self.xml)) { self.xml.clone() } else { put_together(&self.xml, &parts) }
    }
}

/// A sheet with one element more, where it belongs.
pub fn put_in(xml: &str, name: &str, says: &str) -> String {
    let of = if is_named_apart(xml) { format!(" xmlns=\"{MAIN}\"") } else { String::new() };
    let rank = |n: &str| ORDER.iter().position(|o| *o == n).unwrap_or(ORDER.len());
    let mut parts: Vec<(String, String)> = tops(xml).into_iter().map(|(n, x)| (n.to_owned(), x.to_owned())).collect();
    let at = parts.iter().position(|p| rank(&p.0) > rank(name)).unwrap_or(parts.len());
    parts.insert(at, (name.to_owned(), format!("<{name}{of}{says}/>")));
    put_together(xml, &parts)
}

/// A part with other pieces right inside its outermost element.
fn put_together(xml: &str, parts: &[(String, String)]) -> String {
    let Some(root) = Tags::new(xml).next() else { return xml.to_owned() };
    let mut made = xml[..root.at.end].to_owned();
    if root.is == Is::Alone {
        made.truncate(root.at.end - 2);
        made.push('>');
    }
    parts.iter().for_each(|p| made.push_str(&p.1));
    if root.is == Is::Alone {
        let _ = write!(made, "</{}>", xml[root.at.start + 1..].split([' ', '/', '>']).next().unwrap_or_default());
    } else {
        made.push_str(&xml[xml.rfind("</").unwrap_or(xml.len())..]);
    }
    made
}

/// Whether a sheet has formulas in other cells than before.
fn is_other_work(was: &Sheet, now: &Sheet) -> bool {
    let is = |c: &Cell| matches!(c.what, What::Formula(_));
    let empty = Arc::<Row>::default();
    now.rows
        .iter()
        .map(|(r, row)| (was.rows.get(r).unwrap_or(&empty), row))
        .any(|(a, b)| !Arc::ptr_eq(a, b) && a.cells.iter().filter(|c| is(&c.1)).map(|c| c.0).ne(b.cells.iter().filter(|c| is(&c.1)).map(|c| c.0)))
        || was.rows.iter().any(|(r, row)| !now.rows.contains_key(r) && row.cells.iter().any(|c| is(&c.1)))
}

/// What the cells above a table's columns say, with a name for each that has none, and all different.
fn headings(book: &Book, t: &iceoff_calc::Table) -> Vec<Arc<str>> {
    if !t.has_headings {
        return t.headings.clone();
    }
    let mut made: Vec<Arc<str>> = vec![];
    for c in t.area.from.column..=t.area.to.column {
        let own = match book.see((t.sheet, At::new(t.area.from.row, c))) {
            Value::Text(t) if !t.is_empty() => t.clone(),
            Value::Empty | Value::Text(_) => format!("Column{}", c - t.area.from.column + 1).into(),
            v => v.to_string().into(),
        };
        let is_new = |n: &str| made.iter().all(|m| m.to_lowercase() != n.to_lowercase());
        let own = if is_new(&own) { own } else { (2..).map(|i| format!("{own}{i}")).find(|n| is_new(n)).unwrap_or_default().into() };
        made.push(own);
    }
    made
}

fn table(xml: &str, area: Area, headings: &[Arc<str>], was: &[Arc<str>], asked: Option<Filter>) -> String {
    let mut parts: Vec<(String, String)> = tops(xml).into_iter().map(|(n, x)| (n.to_owned(), x.to_owned())).collect();
    if let Some(f) = asked {
        let of = if is_named_apart(xml) { format!(" xmlns=\"{MAIN}\"") } else { String::new() };
        match parts.iter_mut().find(|p| p.0 == "autoFilter") {
            Some(p) => p.1 = crate::sieve::write(&f, Some(&p.1), &of),
            None => parts.insert(0, ("autoFilter".into(), crate::sieve::write(&f, None, &of))),
        }
    }
    if let Some(p) = parts.iter_mut().find(|p| p.0 == "tableColumns") {
        let own = inside(&p.1).to_owned();
        let old: Vec<&str> = children(&own).into_iter().map(|(_, r)| &own[r]).collect();
        let mut next = old.iter().filter_map(|c| Tags::new(c).next()?.number::<u32>("id")).max().unwrap_or(0);
        // One that is called something else now is still the same if there are as many as before.
        let is_same_count = headings.len() == was.len();
        let all: String = headings
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let from = if is_same_count { Some(i) } else { was.iter().position(|w| w == h) };
                let name = Some(written(h).replace('\n', "_x000a_").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">"));
                from.and_then(|i| old.get(i)).map_or_else(
                    || {
                        next += 1;
                        format!("<tableColumn id=\"{next}\" name=\"{}\"/>", escaped(name.as_deref().unwrap_or_default()))
                    },
                    |o| dressed(o, &[("name", name.clone())]),
                )
            })
            .collect();
        p.1 = format!("{}{all}</tableColumns>", with(open(&p.1), &[("count", Some(headings.len().to_string()))]));
    }
    let xml = put_together(xml, &parts);
    let Some(root) = Tags::new(&xml).next().map(|t| t.at) else { return xml };
    let tag = with(&xml[root.clone()], &[("ref", Some(place(area)))]);
    format!("{}{tag}{}", &xml[..root.start], &xml[root.end..])
}

/// The entry that says a formula fills as many cells as it needs, and the part with it if it was not there.
fn metadata(old: Option<String>) -> (u32, Option<String>) {
    const KIND_OF: &str = "<metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\" cellMeta=\"1\"/>";
    const FUTURE: &str = "<futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}\"><xda:dynamicArrayProperties xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\" fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata>";
    let Some(old) = old else {
        return (
            1,
            Some(format!(
                "{HEAD}<metadata xmlns=\"{MAIN}\"><metadataTypes count=\"1\">{KIND_OF}</metadataTypes>{FUTURE}<cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>"
            )),
        );
    };
    if let Some(i) = crate::dynamic(&old).iter().position(|d| *d) {
        return (i as u32 + 1, None);
    }
    let mut parts: Vec<(String, String)> = tops(&old).into_iter().map(|(n, x)| (n.to_owned(), x.to_owned())).collect();
    let mut grow = |name: &str, more: &str, after: &[&str]| -> usize {
        if let Some(p) = parts.iter_mut().find(|p| p.0 == name) {
            let n = children(inside(&p.1)).len() + 1;
            p.1 = dressed(&before_end(&p.1, more), &[("count", Some(n.to_string()))]);
            return n;
        }
        let at = parts.iter().rposition(|p| after.contains(&p.0.as_str())).map_or(0, |i| i + 1);
        parts.insert(at, (name.to_owned(), format!("<{name} count=\"1\">{more}</{name}>")));
        1
    };
    let kind = grow("metadataTypes", KIND_OF, &[]);
    let index =
        grow("cellMetadata", &format!("<bk><rc t=\"{kind}\" v=\"0\"/></bk>"), &["metadataTypes", "metadataStrings", "mdxMetadata", "futureMetadata"]);
    let at = parts
        .iter()
        .rposition(|p| matches!(p.0.as_str(), "metadataTypes" | "metadataStrings" | "mdxMetadata" | "futureMetadata"))
        .map_or(0, |i| i + 1);
    parts.insert(at, ("futureMetadata".into(), FUTURE.into()));
    (index as u32, Some(put_together(&old, &parts)))
}

type Before<'a> = (&'a Arc<Sheet>, &'a [(u32, std::ops::Range<usize>)], bool);

fn sheet(old: &str, now: &Sheet, was: Option<Before>, book: &Book, pen: &mut Pen, shift: Option<&Shift>, days_moved: bool) -> String {
    if is_named_apart(old) {
        pen.of = format!(" xmlns=\"{MAIN}\"");
    }
    let of = pen.of.clone();
    let plain = Sheet::default();
    let before = was.as_ref().map_or(&plain, |w| w.0);
    let mut parts: BTreeMap<(usize, usize), (String, String)> = BTreeMap::new();
    let rank = |name: &str| ORDER.iter().position(|o| *o == name).unwrap_or(ORDER.len());
    for (i, (name, xml)) in tops(old).into_iter().enumerate() {
        let new = match name {
            // Written anew further down.
            "sheetData" | "dimension" => continue,
            "rowBreaks" | "colBreaks" => shift.map_or_else(|| xml.to_owned(), |s| s.breaks(now.id, name == "rowBreaks", xml)),
            "cols" | "mergeCells" => xml.to_owned(),
            _ => shift.map_or_else(|| xml.to_owned(), |s| s.xml(now.id, xml)),
        };
        // An empty list is one that Excel does not take.
        if matches!(name, "dataValidations" | "hyperlinks" | "protectedRanges" | "ignoredErrors" | "cellWatches") && new != xml {
            let n = children(inside(&new)).len();
            if n == 0 {
                continue;
            }
            let count = with(open(&new), &[("count", (name == "dataValidations").then(|| n.to_string()))]);
            let new = format!("{count}{}", &new[open(&new).len()..]);
            parts.insert((rank(name), i + 1), (name.to_owned(), new));
            continue;
        }
        parts.insert((rank(name), i + 1), (name.to_owned(), new));
    }
    let mut set = |name: &str, new: Option<String>| {
        parts.retain(|_, p| p.0 != name);
        if let Some(new) = new {
            parts.insert((rank(name), 0), (name.to_owned(), new));
        }
    };
    if let Some(a) = now.used() {
        set("dimension", Some(format!("<dimension{of} ref=\"{}\"/>", place(a))));
    }
    if now.columns != before.columns || now.column_width != before.column_width {
        let all: String = now.columns.iter().map(|c| column(c, now, book, pen)).collect();
        set("cols", (!all.is_empty()).then(|| format!("<cols{of}>{all}</cols>")));
    }
    if now.merged != before.merged {
        let all: String = now.merged.iter().map(|m| format!("<mergeCell ref=\"{}\"/>", place(*m))).collect();
        set("mergeCells", (!all.is_empty()).then(|| format!("<mergeCells{of} count=\"{}\">{all}</mergeCells>", now.merged.len())));
    }
    if crate::rules::is_other(now, before, shift) {
        let all: Vec<&str> = tops(old).into_iter().filter(|p| p.0 == "conditionalFormatting").map(|p| p.1).collect();
        let (new, gone) = crate::rules::write(&all, now, before, shift, pen.marks, &of);
        parts.retain(|_, p| p.0 != "conditionalFormatting");
        if !new.is_empty() {
            parts.insert((rank("conditionalFormatting"), 0), ("conditionalFormatting".into(), new));
        }
        // What newer Excels know of a rule stands at the end.
        if let Some(p) = parts.values_mut().find(|p| p.0 == "extLst") {
            for id in gone {
                p.1 = crate::rules::without(&p.1, &id);
            }
        }
    }
    if crate::picks::is_other(now, before, shift) {
        let all = tops(old);
        let raw = |name: &str| all.iter().find(|p| p.0 == name).map(|p| p.1);
        // Rules may have changed the end already.
        let end = parts.values().find(|p| p.0 == "extLst").map(|p| p.1.clone());
        let (group, end) = crate::picks::write(raw("dataValidations"), end.as_deref(), now, before, shift, &of);
        for (name, new) in [("dataValidations", group), ("extLst", end)] {
            parts.retain(|_, p| p.0 != name);
            if let Some(new) = new {
                parts.insert((rank(name), 0), (name.to_owned(), new));
            }
        }
    }
    let own = |s: &Sheet| s.filters.iter().find(|f| f.table.is_none()).cloned();
    let asked = own(now);
    if asked != own(before) {
        let old = tops(old).into_iter().find(|p| p.0 == "autoFilter").map(|p| p.1);
        parts.retain(|_, p| p.0 != "autoFilter");
        if let Some(f) = asked {
            parts.insert((rank("autoFilter"), 0), ("autoFilter".into(), crate::sieve::write(&f, old, &of)));
        }
    }
    if let Some(p) = parts.values_mut().find(|p| p.0 == "sheetViews") {
        p.1 = views(&p.1, now, before, book);
    }
    let data = rows(old, now, was, pen, days_moved);
    parts.insert((rank("sheetData"), 0), ("sheetData".into(), format!("<sheetData{of}>{data}</sheetData>")));
    put_together(old, &parts.into_values().collect::<Vec<_>>())
}

fn column(c: &Columns, s: &Sheet, book: &Book, pen: &Pen) -> String {
    let usual = s.column_width.unwrap_or(8.43 + 5. / book.digit.unwrap_or(7.));
    let mut made = format!("<col min=\"{}\" max=\"{}\" width=\"{}\"", c.from + 1, c.to + 1, c.width.unwrap_or(usual).min(255.));
    if let Some(look) = pen.looks.get(&c.style).filter(|_| c.style != 0) {
        let _ = write!(made, " style=\"{look}\"");
    }
    if c.hidden {
        made.push_str(" hidden=\"1\"");
    }
    if c.width.is_some() {
        made.push_str(" customWidth=\"1\"");
    }
    if c.deep > 0 {
        let _ = write!(made, " outlineLevel=\"{}\"", c.deep);
    }
    if c.folded {
        made.push_str(" collapsed=\"1\"");
    }
    made + "/>"
}

fn views(xml: &str, now: &Sheet, before: &Sheet, book: &Book) -> String {
    let is_seen = book.sheet_number(now.id) == book.sight;
    let mut tags = Tags::new(xml);
    let Some(t) = tags.find(|t| t.name == "sheetView") else { return xml.to_owned() };
    let mut said: Vec<(&str, Option<String>)> = vec![("tabSelected", is_seen.then(|| "1".to_owned()))];
    if now.no_lines != before.no_lines {
        said.push(("showGridLines", now.no_lines.then(|| "0".to_owned())));
    }
    if now.zoom != before.zoom {
        said.extend([("zoomScale", now.zoom.map(|z| z.to_string())), ("zoomScaleNormal", now.zoom.map(|z| z.to_string()))]);
    }
    let is_moved = now.frozen != before.frozen;
    if !is_moved && now.chosen == before.chosen {
        let tag = with(&xml[t.at.clone()], &said);
        return format!("{}{tag}{}", &xml[..t.at.start], &xml[t.at.end..]);
    }
    // Which part of the window is in use, and what is chosen there.
    let (rows, columns) = now.frozen;
    let pane = match (rows > 0, columns > 0) {
        (true, true) => " pane=\"bottomRight\"",
        (true, false) => " pane=\"bottomLeft\"",
        (false, true) => " pane=\"topRight\"",
        _ => "",
    };
    let is_whole = t.is == Is::Alone;
    let own = if is_whole { "" } else { tags.over(&t) };
    let end = if is_whole { t.at.end } else { t.at.end + own.len() };
    let mut rest: String =
        children(own).into_iter().filter(|(n, _)| *n != "selection" && !(is_moved && *n == "pane")).map(|(_, r)| &own[r]).collect();
    if is_moved && !pane.is_empty() {
        let mut new = String::from("<pane");
        if columns > 0 {
            let _ = write!(new, " xSplit=\"{columns}\"");
        }
        if rows > 0 {
            let _ = write!(new, " ySplit=\"{rows}\"");
        }
        let _ =
            write!(new, " topLeftCell=\"{}\" activePane{} state=\"frozen\"/>", At::new(rows, columns), pane.trim_start().trim_start_matches("pane"));
        rest = new + &rest;
        said.push(("topLeftCell", None));
    }
    let chosen = format!("<selection{pane} activeCell=\"{}\" sqref=\"{}\"/>", now.chosen.from, place(now.chosen));
    // After the pane, and before pivots.
    let after = children(&rest).into_iter().find(|(n, _)| *n == "pane").map_or(0, |(_, r)| r.end);
    rest.insert_str(after, &chosen);
    let tag = with(xml[t.at.clone()].trim_end_matches("/>").trim_end_matches('>').to_owned().as_str().trim(), &said);
    let tag = tag.trim_end_matches('>').to_owned() + ">";
    let name = xml[t.at.start + 1..].split([' ', '/', '>']).next().unwrap_or("sheetView");
    let close = if is_whole { format!("</{name}>") } else { String::new() };
    format!("{}{tag}{rest}{close}{}", &xml[..t.at.start], &xml[end..])
}

fn rows(old: &str, now: &Sheet, was: Option<Before>, pen: &mut Pen, days_moved: bool) -> String {
    let mut made = String::new();
    let empty: &[(u32, std::ops::Range<usize>)] = &[];
    let (before, places, shares) = was.map_or((None, empty, false), |(s, r, shares)| (Some(s), r, shares));
    let mut places = places.iter().peekable();
    // A formula told once for many rows has to be told for each if any of them changes.
    let is_same = |r: u32, row: &Arc<Row>| before.and_then(|b| b.rows.get(&r)).is_some_and(|b| Arc::ptr_eq(b, row));
    let apart = shares && !now.rows.iter().all(|(r, row)| is_same(*r, row));
    let has_shared = |xml: &str| apart && xml.contains("shared");
    let mut in_order = 0;
    for (r, row) in &now.rows {
        let mut place = None;
        while let Some((n, at)) = places.peek() {
            if n > r {
                break;
            }
            if n == r {
                place = Some(at.clone());
            }
            places.next();
        }
        let raw = place.map(|p| &old[p]);
        if let Some(raw) = raw.filter(|x| !days_moved && is_same(*r, row) && !has_shared(x)) {
            // Rows without a number of their own go by their order.
            if raw[..raw.find('>').unwrap_or(raw.len())].contains(" r=") || in_order == *r {
                made.push_str(raw);
                in_order = r + 1;
                continue;
            }
        }
        in_order = r + 1;
        self::row(&mut made, *r, row, raw, now.id, pen);
    }
    made
}

fn row(made: &mut String, r: u32, row: &Row, raw: Option<&str>, sheet: u32, pen: &mut Pen) {
    let _ = write!(made, "<row{} r=\"{}\"", pen.of, r + 1);
    if let Some(look) = pen.looks.get(&row.style).filter(|_| row.style != 0) {
        let _ = write!(made, " s=\"{look}\" customFormat=\"1\"");
    }
    let old = raw.and_then(|x| Tags::new(x).next());
    // What it says besides, and how high it is without anybody having said so.
    for (name, _, all) in old.iter().flat_map(crate::tags::Tag::each) {
        if matches!(name, "thickTop" | "thickBot" | "ph" | "dyDescent") {
            let _ = write!(made, " {all}");
        }
    }
    if let Some(h) = row.height {
        let _ = write!(made, " ht=\"{h}\" customHeight=\"1\"");
    } else if let Some(h) = row.tall {
        let _ = write!(made, " ht=\"{h}\"");
    }
    if row.hidden || row.filtered {
        made.push_str(" hidden=\"1\"");
    }
    if row.deep > 0 {
        let _ = write!(made, " outlineLevel=\"{}\"", row.deep);
    }
    if row.folded {
        made.push_str(" collapsed=\"1\"");
    }
    if row.cells.is_empty() {
        made.push_str("/>");
        return;
    }
    made.push('>');
    for (c, cell) in &row.cells {
        self::cell(made, At::new(r, *c), cell, sheet, pen);
    }
    made.push_str("</row>");
}

fn cell(made: &mut String, at: At, cell: &Cell, sheet: u32, pen: &mut Pen) {
    let _ = write!(made, "<c r=\"{at}\"");
    // A style of its own, also if it is the usual one, where the row or the column has another.
    if let Some(look) = pen.looks.get(&cell.style).filter(|l| **l != 0) {
        let _ = write!(made, " s=\"{look}\"");
    }
    let forced = pen.forced.get(&(sheet, at)).map(|t| Value::Text(t.clone()));
    let value = forced.as_ref().unwrap_or(&cell.value);
    let mut formula = String::new();
    match &cell.what {
        What::Kept(k) => {
            let _ = write!(made, "{}>{}</c>", k.said, k.inside);
            return;
        }
        What::Formula(w) => {
            let text = escaped(&to_file(&w.formula.text));
            let area = Area { from: at, to: At::new(at.row + w.fills.0.max(1) - 1, at.column + w.fills.1.max(1) - 1) };
            let spilled = cell.value == Value::Fault(Fault::Spill);
            if w.fixed.is_some() {
                let _ = write!(formula, "<f t=\"array\" ref=\"{}\">{text}</f>", place(area));
            } else if !w.old
                && (w.lifted || w.fills != (1, 1))
                && let Some(cm) = pen.dynamic
            {
                let _ = write!(made, " cm=\"{cm}\"");
                let _ = write!(formula, "<f t=\"array\" ref=\"{}\">{text}</f>", place(if spilled { at.into() } else { area }));
            } else {
                let _ = write!(formula, "<f>{text}</f>");
            }
            made.push_str(w.more.as_deref().unwrap_or_default());
        }
        What::Plain | What::Filled(_) => {}
    }
    match value {
        Value::Empty if formula.is_empty() => made.push_str("/>"),
        Value::Empty => {
            let _ = write!(made, ">{formula}</c>");
        }
        Value::Number(n) => {
            let _ = write!(made, ">{formula}<v>{n:?}</v></c>");
            if made.ends_with(".0</v></c>") {
                made.truncate(made.len() - ".0</v></c>".len());
                made.push_str("</v></c>");
            }
        }
        Value::Bool(b) => {
            let _ = write!(made, " t=\"b\">{formula}<v>{}</v></c>", u8::from(*b));
        }
        Value::Fault(Fault::Round) => {
            let _ = write!(made, ">{formula}<v>0</v></c>");
        }
        Value::Fault(f) => {
            let code = if matches!(f, Fault::Spill | Fault::Calc) { Fault::Value.code() } else { f.code() };
            let _ = write!(made, " t=\"e\">{formula}<v>{code}</v></c>");
        }
        Value::Text(t) if !formula.is_empty() => {
            let _ = write!(made, " t=\"str\">{formula}<v>{}</v></c>", written(t));
        }
        Value::Text(t) => {
            if let Some((_, raw)) = pen.strings.inline.get(&(t.as_ptr() as usize)) {
                let _ = write!(made, " t=\"inlineStr\"><is>{raw}</is></c>");
            } else {
                let _ = write!(made, " t=\"s\"><v>{}</v></c>", pen.strings.place(t));
            }
        }
    }
}
