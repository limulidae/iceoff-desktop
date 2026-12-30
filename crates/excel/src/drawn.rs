//! Charts and pictures, written to where a file keeps them. What nobody touched stays as it is, to the letter.

use std::fmt::Write;
use std::sync::Arc;

use anyhow::Context as _;
use iceoff_calc::{At, Book, Cell, Drawing, Feed, Graph, Reach, Seen, Sheet, Sketch, Source, Spot, Value};
use iceoff_chart::{Colour, DAY, Kind, Series, Stack};
use iceoff_office::package::{Changes, Package, Relations, before_end, with_part};
use iceoff_office::raw::escaped;

use crate::charts::EMU;
use crate::names::to_file;
use crate::tags::{Is, Tags};

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const TIES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const LINES: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PLACES: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const CHARTS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

/// What a file is written with besides its sheets.
pub struct Desk<'a> {
    pub package: &'a Package,
    pub book: &'a Book,
    pub changes: &'a mut Changes,
    pub types: &'a mut String,
    pub gone: &'a mut Vec<String>,
}

fn emu(n: f32) -> i64 {
    (n * EMU).round() as i64
}

/// The four numbers inside `<xdr:from>`.
fn numbers(s: &Spot) -> [(&'static str, i64); 4] {
    [("col", i64::from(s.at.column)), ("colOff", emu(s.by.0)), ("row", i64::from(s.at.row)), ("rowOff", emu(s.by.1))]
}

fn spot(name: &str, s: &Spot) -> String {
    let inside: String = numbers(s).iter().map(|(n, v)| format!("<xdr:{n}>{v}</xdr:{n}>")).collect();
    format!("<xdr:{name}>{inside}</xdr:{name}>")
}

/// Where the relations of a part are kept.
fn ties_of(part: &str) -> String {
    let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
    format!("{dir}/_rels/{file}.rels").trim_start_matches('/').to_owned()
}

impl Desk<'_> {
    fn is_free(&self, part: &str) -> bool {
        !self.package.has(part) && !self.changes.contains_key(part)
    }

    fn free(&self, like: &str, end: &str) -> String {
        (1..).map(|i| format!("{like}{i}{end}")).find(|p| self.is_free(p)).unwrap_or_default()
    }

    fn take_out(&mut self, part: &str) {
        if let Some(at) = Tags::new(self.types).find(|t| t.get("PartName").is_some_and(|p| p.trim_start_matches('/') == part)).map(|t| t.at) {
            self.types.replace_range(at, "");
        }
        self.changes.remove(part);
        self.gone.push(part.to_owned());
        self.gone.push(ties_of(part));
    }

    fn note(&mut self, part: &str, kind: &str) {
        *self.types = with_part(self.types, part, kind);
    }

    /// Everything that lies on a sheet. `was` is how it was in the file.
    pub fn sheet(&mut self, part: &str, s: &Sheet, was: &[Drawing]) {
        if s.drawings == was {
            return;
        }
        let mut ties = self.package.relations(part);
        let old = ties.kind("/drawing").map(str::to_owned);
        let place = old.clone().unwrap_or_else(|| self.free("xl/drawings/drawing", ".xml"));
        let mut own = if old.is_some() { self.package.relations(&place) } else { Relations::default() };
        let mut xml = old
            .as_ref()
            .and_then(|p| self.changes.get(p).map(|c| String::from_utf8_lossy(c).into_owned()).or_else(|| self.package.text(p)))
            .unwrap_or_else(|| format!("{HEAD}<xdr:wsDr xmlns:xdr=\"{PLACES}\" xmlns:a=\"{LINES}\"></xdr:wsDr>"));
        // From the last to the first, so that places further up stay true.
        let anchors = anchors(&xml);
        for d in was.iter().rev() {
            let Some((nth, at)) = d.nth.and_then(|n| Some((n, anchors.get(n)?.clone()))) else { continue };
            let raw = xml[at.clone()].to_owned();
            match s.drawings.iter().find(|n| n.nth == Some(nth)) {
                Some(now) if now == d => {}
                Some(now) => {
                    if (now.from, now.to) != (d.from, d.to) {
                        xml.replace_range(at, &elsewhere(&raw, now));
                    }
                    if let (Sketch::Chart(a), Sketch::Chart(b)) = (&now.what, &d.what)
                        && a != b
                        && a.is_made_anew(b)
                        && let Some(to) = link(&raw, "chart").and_then(|id| own.get(&id)).map(|r| r.to.clone())
                    {
                        self.changes.insert(to, chart(self.book, s.id, a).into_bytes());
                    }
                }
                None => {
                    xml.replace_range(at, "");
                    let Some(id) = link(&raw, "chart").or_else(|| link(&raw, "blip")) else { continue };
                    let Some(r) = own.get(&id).cloned().filter(|r| !r.outside) else { continue };
                    if s.drawings.iter().chain(was.iter().filter(|w| w.nth != Some(nth))).any(|o| o.what == d.what) {
                        continue;
                    }
                    if let Some(t) = Tags::new(&own.xml).find(|t| t.get("Id").as_deref() == Some(&id)).map(|t| t.at) {
                        own.xml.replace_range(t, "");
                        own.changed = true;
                    }
                    if matches!(d.what, Sketch::Chart(_)) {
                        for sub in self.package.relations(&r.to).all.iter().filter(|s| !s.outside && !s.kind.ends_with("/package")) {
                            self.take_out(&sub.to);
                        }
                        self.take_out(&r.to);
                    }
                }
            }
        }
        let mut number = Tags::new(&xml).filter(|t| t.name == "cNvPr").filter_map(|t| t.number::<u32>("id")).max().unwrap_or(1);
        for d in s.drawings.iter().filter(|d| !was.iter().any(|w| w.nth.is_some() && w.nth == d.nth)) {
            number += 1;
            let inside = match &d.what {
                Sketch::Chart(g) => {
                    let to = self.free("xl/charts/chart", ".xml");
                    self.changes.insert(to.clone(), chart(self.book, s.id, g).into_bytes());
                    self.note(&to, "application/vnd.openxmlformats-officedocument.drawingml.chart+xml");
                    let id = own.add("chart", &to, &format!("/{to}"), false);
                    format!(
                        "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{number}\" name=\"Chart {number}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{CHARTS}\"><c:chart xmlns:c=\"{CHARTS}\" xmlns:r=\"{TIES}\" r:id=\"{id}\"/></a:graphicData></a:graphic></xdr:graphicFrame>"
                    )
                }
                Sketch::Picture(file) => {
                    let Some(kind) = kind_of(file) else { continue };
                    let to = self.picture(file, kind);
                    let id = own.add("image", &to, &format!("/{to}"), false);
                    let (w, h) = if let Reach::Size(w, h) = d.to { (emu(w), emu(h)) } else { (0, 0) };
                    format!(
                        "<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{number}\" name=\"Picture {number}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r=\"{TIES}\" r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"
                    )
                }
                Sketch::Other(_) => continue,
            };
            let (name, to) = match &d.to {
                Reach::Spot(s) => ("twoCellAnchor", spot("to", s)),
                Reach::Size(w, h) => ("oneCellAnchor", format!("<xdr:ext cx=\"{}\" cy=\"{}\"/>", emu(*w), emu(*h))),
            };
            // Its names are said once more, for the file may call them otherwise.
            let new =
                format!("<xdr:{name} xmlns:xdr=\"{PLACES}\" xmlns:a=\"{LINES}\">{}{to}{inside}<xdr:clientData/></xdr:{name}>", spot("from", &d.from));
            xml = before_end(&xml, &new);
        }
        self.changes.insert(place.clone(), xml.into_bytes());
        if own.changed {
            self.changes.insert(ties_of(&place), own.xml.into_bytes());
        }
        if old.is_none() {
            self.note(&place, "application/vnd.openxmlformats-officedocument.drawing+xml");
            let id = ties.add("drawing", &place, &format!("/{place}"), false);
            self.changes.insert(ties_of(part), ties.xml.into_bytes());
            let sheet = self.changes.get(part).map(|c| String::from_utf8_lossy(c).into_owned()).or_else(|| self.package.text(part));
            if let Some(sheet) = sheet {
                let new = crate::write::put_in(&sheet, "drawing", &format!(" xmlns:r=\"{TIES}\" r:id=\"{id}\""));
                self.changes.insert(part.to_owned(), new.into_bytes());
            }
        }
    }

    /// Where a picture is kept: the same one once only.
    fn picture(&mut self, file: &Arc<Vec<u8>>, kind: (&str, &str)) -> String {
        let (end, says) = kind;
        if let Some((p, _)) = self.changes.iter().find(|(p, c)| p.starts_with("xl/media/") && c.as_slice() == file.as_slice()) {
            return p.clone();
        }
        let to = self.free("xl/media/image", &format!(".{end}"));
        self.changes.insert(to.clone(), file.to_vec());
        if !Tags::new(self.types).any(|t| t.name == "Default" && t.get("Extension").is_some_and(|e| e.eq_ignore_ascii_case(end))) {
            // Those for endings come before those for single parts.
            let at = Tags::new(self.types).find(|t| matches!(t.name, "Default" | "Override")).map_or(self.types.len(), |t| t.at.start);
            self.types.insert_str(at, &format!("<Default Extension=\"{end}\" ContentType=\"{says}\"/>"));
        }
        to
    }
}

fn kind_of(file: &[u8]) -> Option<(&'static str, &'static str)> {
    Some(match file {
        [0x89, b'P', b'N', b'G', ..] => ("png", "image/png"),
        [0xff, 0xd8, ..] => ("jpeg", "image/jpeg"),
        [b'G', b'I', b'F', ..] => ("gif", "image/gif"),
        [b'B', b'M', ..] => ("bmp", "image/bmp"),
        [b'I', b'I', 42, ..] | [b'M', b'M', 0, 42, ..] => ("tiff", "image/tiff"),
        _ => return None,
    })
}

/// Where each thing is that is held somewhere, in the order in which they are read.
fn anchors(xml: &str) -> Vec<std::ops::Range<usize>> {
    let mut made = vec![];
    let mut tags = Tags::new(xml);
    while let Some(t) = tags.next() {
        if t.is == Is::Open && matches!(t.name, "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor") {
            tags.over(&t);
            made.push(t.at.start..tags.at);
        }
    }
    made
}

fn link(raw: &str, name: &str) -> Option<String> {
    let t = Tags::new(raw).find(|t| t.name == name && t.is != Is::Close && t.each().any(|e| matches!(e.0, "id" | "embed") && e.2.contains(':')))?;
    t.each().find(|e| matches!(e.0, "id" | "embed") && e.2.contains(':')).map(|e| e.1.to_owned())
}

/// The same thing at another place, or of another size.
fn elsewhere(raw: &str, d: &Drawing) -> String {
    let mut made = raw.to_owned();
    let mut put = |name: &str, s: &Spot| {
        let mut tags = Tags::new(&made);
        let Some(t) = tags.find(|t| t.name == name && t.is == Is::Open) else { return };
        let from = tags.at;
        let inside = tags.over(&t).to_owned();
        let mut new = inside.clone();
        for (n, v) in numbers(s) {
            let mut tags = Tags::new(&new);
            let Some(t) = tags.find(|t| t.name == n && t.is == Is::Open) else { continue };
            let at = tags.at;
            let long = tags.over(&t).len();
            new.replace_range(at..at + long, &v.to_string());
        }
        made.replace_range(from..from + inside.len(), &new);
    };
    put("from", &d.from);
    match &d.to {
        Reach::Spot(s) => put("to", s),
        Reach::Size(w, h) => {
            let t = Tags::new(&made).find(|t| t.name == "ext").map(|t| t.at);
            if let Some(at) = t {
                let new = crate::looks::with(&made[at.clone()], &[("cx", Some(emu(*w).to_string())), ("cy", Some(emu(*h).to_string()))]);
                made.replace_range(at, &new);
            }
        }
    }
    made
}

fn fill(c: Colour) -> String {
    let [r, g, b] = match c {
        Colour::Own(c) => c,
        Colour::Nth(i) => DAY[i % 8],
        _ => [0x5c, 0x68, 0x75],
    };
    format!("<a:solidFill><a:srgbClr val=\"{r:02X}{g:02X}{b:02X}\"/></a:solidFill>")
}

/// As a chart refers to cells: several places in brackets.
fn refers(s: &Source) -> Option<String> {
    let all: Vec<String> = s.iter().map(|f| to_file(&f.text)).collect();
    match &all[..] {
        [] => None,
        [one] => Some(escaped(one)),
        _ => Some(escaped(&format!("({})", all.join(",")))),
    }
}

fn numbers_of(name: &str, s: &Source, values: &[Option<f64>], format: &str) -> String {
    let points: String = values.iter().enumerate().filter_map(|(i, v)| v.map(|v| format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>"))).collect();
    let inside = format!("<c:formatCode>{}</c:formatCode><c:ptCount val=\"{}\"/>{points}", escaped(format), values.len());
    match refers(s) {
        Some(f) => format!("<c:{name}><c:numRef><c:f>{f}</c:f><c:numCache>{inside}</c:numCache></c:numRef></c:{name}>"),
        None => format!("<c:{name}><c:numLit>{inside}</c:numLit></c:{name}>"),
    }
}

fn words_of(name: &str, s: &Source, words: &[String]) -> String {
    let points: String = words.iter().enumerate().map(|(i, v)| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escaped(v))).collect();
    let inside = format!("<c:ptCount val=\"{}\"/>{points}", words.len());
    match (refers(s), name) {
        (Some(f), _) => format!("<c:{name}><c:strRef><c:f>{f}</c:f><c:strCache>{inside}</c:strCache></c:strRef></c:{name}>"),
        (None, "tx") => words.first().map_or_else(String::new, |w| format!("<c:tx><c:v>{}</c:v></c:tx>", escaped(w))),
        (None, _) => format!("<c:{name}><c:strLit>{inside}</c:strLit></c:{name}>"),
    }
}

/// How words in a chart look: their size in hundredths of a point, and whether they are heavy.
fn letters(size: u16, bold: bool, ink: &str) -> String {
    format!("<a:defRPr sz=\"{size}\" b=\"{}\"><a:solidFill><a:srgbClr val=\"{ink}\"/></a:solidFill></a:defRPr>", u8::from(bold))
}

fn said_by_hand(text: &str, size: u16, bold: bool, ink: &str) -> String {
    let look = letters(size, bold, ink);
    let run = look.replace("a:defRPr", "a:rPr").replacen("<a:rPr", "<a:rPr lang=\"zh-TW\"", 1);
    let lines: String = text.lines().map(|l| format!("<a:p><a:pPr>{look}</a:pPr><a:r>{run}<a:t>{}</a:t></a:r></a:p>", escaped(l))).collect();
    format!("<c:tx><c:rich><a:bodyPr/><a:lstStyle/>{lines}</c:rich></c:tx>")
}

fn series(i: usize, seen: &Seen, g: &Graph) -> String {
    let c = &seen.chart;
    let (s, f): (&Series, Feed) = (&c.series[i], g.feeds.get(i).cloned().unwrap_or_default());
    let mut made = format!("<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>");
    if !s.name.is_empty() || !f.name.is_empty() {
        made += &words_of("tx", &f.name, std::slice::from_ref(&s.name));
    }
    let ink = s.ink.unwrap_or(Colour::Nth(i));
    let line = |wide: u32| format!("<a:ln w=\"{wide}\" cap=\"rnd\">{}<a:round/></a:ln>", fill(ink));
    let none = "<a:ln><a:noFill/></a:ln>";
    let dot = |size: u8| {
        format!(
            "<c:marker><c:symbol val=\"circle\"/><c:size val=\"{size}\"/><c:spPr>{}<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill></a:ln></c:spPr></c:marker>",
            fill(ink)
        )
    };
    let bare = "<c:marker><c:symbol val=\"none\"/></c:marker>";
    match s.kind {
        Kind::Bars => {
            let _ = write!(made, "<c:spPr>{}{none}</c:spPr><c:invertIfNegative val=\"0\"/>", fill(ink));
        }
        Kind::Area => {
            let see = fill(ink).replace("/></a:solidFill>", "><a:alpha val=\"45000\"/></a:srgbClr></a:solidFill>");
            let _ = write!(made, "<c:spPr>{see}{}</c:spPr>", line(25400));
        }
        Kind::Line | Kind::Web => {
            let _ = write!(made, "<c:spPr>{}</c:spPr>{}", line(28575), if s.dots { dot(6) } else { bare.into() });
        }
        Kind::Range => {
            let _ =
                write!(made, "<c:spPr><a:ln w=\"28575\"><a:noFill/></a:ln></c:spPr>{}", if i + 1 == c.series.len() { dot(5) } else { bare.into() });
        }
        Kind::Dots => {
            let look = if s.line { line(28575) } else { "<a:ln w=\"19050\"><a:noFill/></a:ln>".into() };
            let _ = write!(made, "<c:spPr>{look}</c:spPr>{}", if s.dots || !s.line { dot(7) } else { bare.into() });
        }
        Kind::Pie => {}
    }
    let n = if s.kind == Kind::Pie { s.values.len().min(64) } else { 0 };
    let edge = "<a:ln w=\"19050\"><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill></a:ln>";
    let own = |k: usize| s.inks.iter().find(|p| p.0 == k).map(|p| p.1);
    let single = (0..n).map(|k| (k, own(k).unwrap_or(Colour::Nth(k)))).chain(s.inks.iter().copied().filter(|p| p.0 >= n));
    for (k, ink) in single.collect::<Vec<_>>() {
        let more = match s.kind {
            Kind::Bars => "<c:invertIfNegative val=\"0\"/>",
            Kind::Line | Kind::Dots | Kind::Web | Kind::Range => bare,
            _ => "",
        };
        let edge = if s.kind == Kind::Pie { edge } else { "" };
        // Paler where the colours come round again.
        let pale = if k >= 8 { "><a:lumMod val=\"60000\"/><a:lumOff val=\"40000\"/></a:srgbClr></a:solidFill>" } else { "/></a:solidFill>" };
        let _ = write!(
            made,
            "<c:dPt><c:idx val=\"{k}\"/>{more}<c:bubble3D val=\"0\"/><c:spPr>{}{edge}</c:spPr></c:dPt>",
            fill(ink).replace("/></a:solidFill>", pale)
        );
    }
    let format = seen.code.as_deref().filter(|_| !s.second).unwrap_or("General");
    if s.kind == Kind::Dots {
        made += &numbers_of("xVal", &f.along, &s.along, "General");
        made += &numbers_of("yVal", &f.values, &s.values, format);
        let _ = write!(made, "<c:smooth val=\"{}\"/>", u8::from(s.smooth));
    } else {
        made += &words_of("cat", &f.labels, &c.labels);
        made += &numbers_of("val", &f.values, &s.values, format);
        if matches!(s.kind, Kind::Line | Kind::Range) {
            let _ = write!(made, "<c:smooth val=\"{}\"/>", u8::from(s.smooth));
        }
    }
    made + "</c:ser>"
}

/// The words beside bars and in parts.
fn labels(value: bool, share: bool) -> String {
    format!(
        "<c:dLbls>{}<c:showLegendKey val=\"0\"/><c:showVal val=\"{}\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"{}\"/><c:showBubbleSize val=\"0\"/>{}</c:dLbls>",
        format_args!(
            "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr lang=\"zh-TW\"/></a:p></c:txPr>",
            letters(900, false, "404B57")
        ),
        u8::from(value),
        u8::from(share),
        if share { "<c:showLeaderLines val=\"0\"/>" } else { "" }
    )
}

/// A chart by itself, for a page of a presentation: as a part of a file, and the workbook its numbers are in. It is drawn in the colours of
/// that presentation, on nothing, with letters of this many points.
pub fn chart_alone(g: &Graph, size: f32) -> anyhow::Result<(String, Vec<u8>)> {
    let (excel, mut book) = crate::Excel::fresh()?;
    let sheet = book.sheets()[0].id;
    let name = iceoff_calc::sheet_name(&book.sheets()[0].name.clone());
    let c = &g.chart;
    let of = |column: u32, from: u32, to: u32| {
        let l = iceoff_calc::letters(column);
        let to = if from == to { String::new() } else { format!(":${l}${}", to + 1) };
        iceoff_calc::read(&format!("{name}!${l}${}{to}", from + 1)).map(|f| vec![f]).unwrap_or_default()
    };
    let mut cells: Vec<(At, Value)> = vec![];
    let mut own = g.clone();
    (own.title, own.feeds) = (vec![], vec![]);
    let long = |n: usize| (n as u32).max(1);
    for (i, l) in c.labels.iter().enumerate() {
        cells.push((At::new(i as u32 + 1, 0), Value::Text(l.as_str().into())));
    }
    for (i, s) in c.series.iter().enumerate() {
        // Dots have a place of their own each, in two directions.
        let is_dots = s.kind == Kind::Dots;
        let column = if is_dots { i as u32 * 2 + 1 } else { i as u32 + 1 };
        cells.push((At::new(0, column), Value::Text(s.name.as_str().into())));
        let mut put = |column: u32, all: &[Option<f64>]| {
            cells.extend(all.iter().enumerate().filter_map(|(k, v)| v.map(|v| (At::new(k as u32 + 1, column), Value::Number(v)))));
        };
        put(column, &s.values);
        put(column - 1, if is_dots { &s.along } else { &[] });
        own.feeds.push(iceoff_calc::Feed {
            along: if is_dots { of(column - 1, 1, long(s.along.len())) } else { vec![] },
            labels: if is_dots || c.labels.is_empty() { vec![] } else { of(0, 1, long(c.labels.len())) },
            name: of(column, 0, 0),
            values: of(column, 1, long(s.values.len())),
        });
    }
    book.step(|b| cells.into_iter().map(|(at, value)| (b.set((sheet, at), Cell { value, ..Cell::default() }), (sheet, at)).1).collect());
    let xml = chart(&book, sheet, &own);
    // The colours of the presentation, and its letters.
    let mut xml = xml;
    for (i, [r, g, b]) in DAY.iter().enumerate() {
        let new = match i / 6 {
            0 => format!("<a:schemeClr val=\"accent{}\"/>", i + 1),
            _ => format!("<a:schemeClr val=\"accent{}\"><a:lumMod val=\"65000\"/></a:schemeClr>", i % 6 + 1),
        };
        xml = xml.replace(&format!("<a:srgbClr val=\"{r:02X}{g:02X}{b:02X}\"/>"), &new);
    }
    let shade =
        |part: u32| format!("<a:schemeClr val=\"tx1\"><a:lumMod val=\"{}\"/><a:lumOff val=\"{}\"/></a:schemeClr>", part * 1000, (100 - part) * 1000);
    for (was, new) in [
        ("1A2027", "<a:schemeClr val=\"tx1\"/>".to_owned()),
        ("404B57", shade(75)),
        ("5C6875", shade(65)),
        ("E3E8ED", shade(15)),
        ("A9B3BD", shade(35)),
    ] {
        xml = xml.replace(&format!("<a:srgbClr val=\"{was}\"/>"), &new);
    }
    let points = |k: f32| format!("sz=\"{}\"", (size * k * 100.).round());
    xml = xml.replace("sz=\"900\"", &points(1.)).replace("sz=\"1200\"", &points(1.3));
    let ground = xml.rfind("<c:spPr>").context("a chart has a ground")?;
    xml.truncate(ground);
    xml +=
        "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr><c:externalData r:id=\"rId1\"><c:autoUpdate val=\"0\"/></c:externalData></c:chartSpace>";
    Ok((xml, excel.save(&book)?))
}

/// A whole chart as Excel keeps it, with what the cells hold now for those who can't look at them.
pub fn chart(book: &Book, sheet: u32, g: &Graph) -> String {
    let seen = book.seen(sheet, g);
    let c = &seen.chart;
    let grouping = |bars: bool| match c.stack {
        Stack::Beside if bars => "clustered",
        Stack::Beside => "standard",
        Stack::Up => "stacked",
        Stack::Whole => "percentStacked",
    };
    let mut plot = String::new();
    let (first_axes, second_axes) =
        ("<c:axId val=\"111111101\"/><c:axId val=\"111111102\"/>", "<c:axId val=\"111111103\"/><c:axId val=\"111111104\"/>");
    let first = c.series.first().map_or(Kind::Bars, |s| s.kind);
    let mut has_second = false;
    for second in [false, true] {
        for kind in [Kind::Area, Kind::Bars, Kind::Line, Kind::Range, Kind::Dots, Kind::Web, Kind::Pie] {
            let own = || (0..c.series.len()).filter(|i| c.series[*i].kind == kind && c.series[*i].second == second);
            let (count, all) = (own().count(), own().map(|i| series(i, &seen, g)).collect::<String>());
            if all.is_empty() {
                continue;
            }
            has_second |= second;
            let axes = if second { second_axes } else { first_axes };
            let values = if c.values { labels(true, false) } else { String::new() };
            plot += &match kind {
                Kind::Bars => format!(
                    "<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"{}\"/><c:varyColors val=\"{}\"/>{all}{values}<c:gapWidth val=\"60\"/>{}{axes}</c:barChart>",
                    if c.lies { "bar" } else { "col" },
                    grouping(true),
                    u8::from(c.varies),
                    if c.stack == Stack::Beside { "<c:overlap val=\"-5\"/>" } else { "<c:overlap val=\"100\"/>" }
                ),
                Kind::Line => format!(
                    "<c:lineChart><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{all}{values}<c:marker val=\"1\"/>{axes}</c:lineChart>",
                    grouping(false)
                ),
                Kind::Area => {
                    format!("<c:areaChart><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{all}{values}{axes}</c:areaChart>", grouping(false))
                }
                // Excel knows days with three or four prices only.
                Kind::Range if !matches!(count, 3 | 4) => format!(
                    "<c:lineChart><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{all}<c:hiLowLines/><c:marker val=\"1\"/>{axes}</c:lineChart>",
                    grouping(false)
                ),
                Kind::Range => format!("<c:stockChart>{all}<c:hiLowLines/>{axes}</c:stockChart>"),
                Kind::Dots => format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{all}{axes}</c:scatterChart>"),
                Kind::Web => format!("<c:radarChart><c:radarStyle val=\"marker\"/><c:varyColors val=\"0\"/>{all}{axes}</c:radarChart>"),
                Kind::Pie if c.hole > 0. => format!(
                    "<c:doughnutChart><c:varyColors val=\"1\"/>{all}{}<c:firstSliceAng val=\"0\"/><c:holeSize val=\"{}\"/></c:doughnutChart>",
                    labels(false, true),
                    ((c.hole * 100.).round() as u8).clamp(10, 90)
                ),
                Kind::Pie => format!("<c:pieChart><c:varyColors val=\"1\"/>{all}{}<c:firstSliceAng val=\"0\"/></c:pieChart>", labels(false, true)),
            };
        }
    }
    let small =
        format!("<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr lang=\"zh-TW\"/></a:p></c:txPr>", letters(900, false, "5C6875"));
    let hair = |ink: &str| format!("<c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"{ink}\"/></a:solidFill></a:ln></c:spPr>");
    let name = |n: &Option<String>| {
        n.as_ref()
            .filter(|n| !n.trim().is_empty())
            .map_or_else(String::new, |n| format!("<c:title>{}<c:overlay val=\"0\"/></c:title>", said_by_hand(n, 900, false, "5C6875")))
    };
    let ends = |turned: bool, from: Option<f64>, to: Option<f64>| {
        format!(
            "<c:scaling><c:orientation val=\"{}\"/>{}{}</c:scaling>",
            if turned { "maxMin" } else { "minMax" },
            to.map_or_else(String::new, |n| format!("<c:max val=\"{n}\"/>")),
            from.map_or_else(String::new, |n| format!("<c:min val=\"{n}\"/>"))
        )
    };
    if first != Kind::Pie {
        let turned = c.lies && !c.climbs;
        let (below, beside) = if c.lies { ("l", "b") } else { ("b", "l") };
        let is_dots = first == Kind::Dots;
        let grid = format!("<c:majorGridlines>{}</c:majorGridlines>", hair("E3E8ED"));
        plot += &if is_dots {
            format!(
                "<c:valAx><c:axId val=\"111111101\"/>{}<c:delete val=\"0\"/><c:axPos val=\"b\"/>{grid}{}<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"low\"/>{}{small}<c:crossAx val=\"111111102\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/></c:valAx>",
                ends(false, c.from_x, c.to_x),
                name(&c.names.0),
                hair("A9B3BD")
            )
        } else {
            format!(
                "<c:catAx><c:axId val=\"111111101\"/>{}<c:delete val=\"0\"/><c:axPos val=\"{below}\"/>{}<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"low\"/>{}{small}<c:crossAx val=\"111111102\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>",
                ends(turned, None, None),
                name(&c.names.0),
                hair("A9B3BD")
            )
        };
        let format = g.format.as_ref().map_or_else(
            || "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>".to_owned(),
            |f| format!("<c:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", escaped(f)),
        );
        // Bars that lie have the numbers at their foot, wherever the first of them is.
        let crosses = if turned { "max" } else { "autoZero" };
        let _ = write!(
            plot,
            "<c:valAx><c:axId val=\"111111102\"/>{}<c:delete val=\"0\"/><c:axPos val=\"{beside}\"/>{grid}{}{format}<c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr>{small}<c:crossAx val=\"111111101\"/><c:crosses val=\"{crosses}\"/><c:crossBetween val=\"{}\"/></c:valAx>",
            ends(false, c.from, c.to),
            name(&c.names.1),
            if is_dots { "midCat" } else { "between" }
        );
        if has_second {
            let _ = write!(
                plot,
                "<c:catAx><c:axId val=\"111111103\"/>{0}<c:delete val=\"1\"/><c:axPos val=\"b\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"111111104\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx><c:valAx><c:axId val=\"111111104\"/>{0}<c:delete val=\"0\"/><c:axPos val=\"r\"/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr>{small}<c:crossAx val=\"111111103\"/><c:crosses val=\"max\"/><c:crossBetween val=\"between\"/></c:valAx>",
                ends(false, None, None)
            );
        }
    }
    let has_title = c.title.as_ref().is_some_and(|t| !t.trim().is_empty());
    let title = if !has_title {
        String::new()
    } else {
        let tx = match refers(&g.title) {
            Some(f) => format!(
                "<c:tx><c:strRef><c:f>{f}</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>",
                escaped(c.title.as_deref().unwrap_or_default())
            ),
            None => said_by_hand(c.title.as_deref().unwrap_or_default(), 1200, true, "1A2027"),
        };
        let look = if g.title.is_empty() {
            String::new()
        } else {
            format!(
                "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr lang=\"zh-TW\"/></a:p></c:txPr>",
                letters(1200, true, "1A2027")
            )
        };
        format!(
            "<c:title>{tx}<c:layout><c:manualLayout><c:xMode val=\"edge\"/><c:yMode val=\"edge\"/><c:x val=\"0.02\"/><c:y val=\"0.025\"/></c:manualLayout></c:layout><c:overlay val=\"0\"/>{look}</c:title>"
        )
    };
    let legend = if c.legend && c.series.len() > 1 || first == Kind::Pie {
        format!("<c:legend><c:legendPos val=\"{}\"/><c:overlay val=\"0\"/>{small}</c:legend>", if first == Kind::Pie { "r" } else { "t" })
    } else {
        String::new()
    };
    format!(
        "{HEAD}<c:chartSpace xmlns:c=\"{CHARTS}\" xmlns:a=\"{LINES}\" xmlns:r=\"{TIES}\"><c:roundedCorners val=\"0\"/><c:chart>{title}<c:autoTitleDeleted val=\"{}\"/><c:plotArea><c:layout/>{plot}</c:plotArea>{legend}<c:plotVisOnly val=\"{}\"/><c:dispBlanksAs val=\"gap\"/></c:chart><c:spPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"DFE4EA\"/></a:solidFill></a:ln></c:spPr></c:chartSpace>",
        u8::from(!has_title),
        u8::from(!g.hidden_too)
    )
}
