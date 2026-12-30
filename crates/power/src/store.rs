//! The parts of a file while it is being written: what is exchanged, what is new, and what is left out.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use iceoff_office::package::{Changes, Package, Relations, ties_of, way};
use iceoff_office::tree::El;
use roxmltree::Document;

const TYPES: &str = "[Content_Types].xml";
pub const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

pub struct Store<'a> {
    package: &'a Package,
    changes: Changes,
    /// All names that are taken, in small letters.
    names: HashSet<String>,
    types: El,
    types_changed: bool,
    pictures: Vec<(Arc<Vec<u8>>, String)>,
}

/// Those that many may refer to. Of all else each has its own.
pub fn is_shared(kind: &str) -> bool {
    let kind = kind.rsplit('/').next().unwrap_or_default();
    matches!(
        kind,
        "image"
            | "hyperlink"
            | "slide"
            | "video"
            | "audio"
            | "media"
            | "slideLayout"
            | "slideMaster"
            | "notesMaster"
            | "theme"
            | "font"
            | "customXml"
    )
}

fn is_talk(kind: &str) -> bool {
    kind.to_lowercase().contains("comment")
}

/// What kind of picture it is, by its first bytes.
fn ending(file: &[u8]) -> (&'static str, &'static str) {
    match file {
        [0x89, b'P', b'N', b'G', ..] => ("png", "image/png"),
        [0xff, 0xd8, ..] => ("jpeg", "image/jpeg"),
        [b'G', b'I', b'F', ..] => ("gif", "image/gif"),
        [b'B', b'M', ..] => ("bmp", "image/bmp"),
        [b'I', b'I', b'*', 0, ..] | [b'M', b'M', 0, b'*', ..] => ("tiff", "image/tiff"),
        [1, 0, 0, 0, ..] => ("emf", "image/x-emf"),
        [0xd7, 0xcd, 0xc6, 0x9a, ..] => ("wmf", "image/x-wmf"),
        [b'R', b'I', b'F', b'F', ..] => ("webp", "image/webp"),
        _ => ("svg", "image/svg+xml"),
    }
}

impl<'a> Store<'a> {
    pub fn new(package: &'a Package) -> Self {
        let types = package.text(TYPES).as_deref().and_then(El::parse).unwrap_or_default();
        Self {
            changes: Changes::new(),
            names: package.names().iter().map(|n| n.to_lowercase()).collect(),
            package,
            pictures: vec![],
            types,
            types_changed: false,
        }
    }

    pub fn part(&self, name: &str) -> Option<Vec<u8>> {
        self.changes.get(name).cloned().or_else(|| self.package.part(name))
    }

    pub fn text(&self, name: &str) -> Option<String> {
        match self.changes.get(name) {
            Some(c) => String::from_utf8(c.clone()).ok(),
            None => self.package.text(name),
        }
    }

    pub fn ties(&self, part: &str) -> Relations {
        Relations::read(&self.text(&ties_of(part)).unwrap_or_default(), part.rsplit_once('/').map_or("", |p| p.0))
    }

    pub fn put(&mut self, name: &str, part: Vec<u8>) {
        self.names.insert(name.to_lowercase());
        self.changes.insert(name.to_owned(), part);
    }

    /// Something written here, which has to be whole.
    pub fn put_xml(&mut self, name: &str, mut root: El) -> anyhow::Result<()> {
        name_spaces(&mut root);
        let text = format!("{HEAD}{}", root.write());
        Document::parse(&text).map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        self.put(name, text.into_bytes());
        Ok(())
    }

    pub fn put_ties(&mut self, part: &str, ties: &Relations) {
        if ties.changed {
            self.put(&ties_of(part), ties.xml.clone().into_bytes());
        }
    }

    /// A name nobody has, like another one: `ppt/slides/slide7.xml`.
    pub fn free(&self, like: &str) -> String {
        let (stem, end) = like.rsplit_once('.').map_or((like, String::new()), |(s, e)| (s, format!(".{e}")));
        let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        (1..).map(|i| format!("{stem}{i}{end}")).find(|n| !self.names.contains(&n.to_lowercase())).unwrap_or_default()
    }

    fn kind(&self, part: &str) -> Option<&str> {
        let own = self.types.els().find(|e| e.said("PartName").is_some_and(|n| n.trim_start_matches('/').eq_ignore_ascii_case(part)));
        own.and_then(|e| e.said("ContentType"))
    }

    pub fn is(&mut self, part: &str, kind: &str) {
        // Some files still speak of parts that are long gone.
        let same = |e: &El| e.said("PartName").is_some_and(|n| n.trim_start_matches('/').eq_ignore_ascii_case(part));
        self.types.kids.retain(|k| !matches!(k, iceoff_office::tree::Kid::El(e) if same(e)));
        self.types =
            std::mem::take(&mut self.types).holding([El::new("Override").saying("PartName", format!("/{part}")).saying("ContentType", kind)]);
        self.types_changed = true;
    }

    /// Says of all files with an ending what they are.
    fn ending_is(&mut self, ending: &str, kind: &str) {
        if self.types.els().any(|e| e.is("Default") && e.said("Extension").is_some_and(|x| x.eq_ignore_ascii_case(ending))) {
            return;
        }
        let new = El::new("Default").saying("Extension", ending).saying("ContentType", kind);
        self.types.kids.insert(0, iceoff_office::tree::Kid::El(new));
        self.types_changed = true;
    }

    /// The part of a picture, made if there is none with the same points.
    pub fn picture(&mut self, file: &Arc<Vec<u8>>, near: &Relations) -> String {
        if let Some((_, name)) = self.pictures.iter().find(|(f, _)| Arc::ptr_eq(f, file) || f == file) {
            return name.clone();
        }
        let own = near.all.iter().filter(|r| !r.outside && r.kind.ends_with("/image")).find(|r| self.part(&r.to).is_some_and(|p| p == **file));
        let name = own.map(|r| r.to.clone()).unwrap_or_else(|| {
            let (end, kind) = ending(file);
            self.ending_is(end, kind);
            let name = self.free(&format!("ppt/media/image1.{end}"));
            self.put(&name, file.to_vec());
            name
        });
        self.pictures.push((file.clone(), name.clone()));
        name
    }

    /// A new chart, with the workbook that has its numbers. Gives its part.
    pub fn chart(&mut self, f: &iceoff_slides::Figure) -> anyhow::Result<String> {
        let (xml, book) = iceoff_excel::chart_alone(&f.graph, f.size)?;
        let part = self.free("ppt/charts/chart1.xml");
        let numbers = self.free("ppt/embeddings/Microsoft_Excel_Sheet1.xlsx");
        self.ending_is("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
        self.put(&numbers, book);
        self.put(&part, xml.into_bytes());
        self.is(&part, "application/vnd.openxmlformats-officedocument.drawingml.chart+xml");
        let ties = format!(
            "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"{}\"/></Relationships>",
            way(&part, &numbers)
        );
        self.put(&ties_of(&part), ties.into_bytes());
        Ok(part)
    }

    /// A copy of a part and of all that is its own. What people have said to each other about it stays with the first.
    pub fn copy(&mut self, part: &str) -> Option<String> {
        self.copied(part, &mut HashMap::new())
    }

    fn copied(&mut self, part: &str, made: &mut HashMap<String, String>) -> Option<String> {
        if let Some(m) = made.get(part) {
            return Some(m.clone());
        }
        let bytes = self.part(part)?;
        let new = self.free(part);
        self.put(&new, bytes);
        if let Some(kind) = self.kind(part).map(str::to_owned) {
            self.is(&new, &kind);
        }
        made.insert(part.to_owned(), new.clone());
        let ties = self.ties(part);
        if ties.all.is_empty() {
            return Some(new);
        }
        let mut root = El::parse(&ties.xml)?;
        root.without(&|e| e.said("Type").is_some_and(is_talk));
        for e in root.els_mut() {
            let Some(tie) = e.said("Id").and_then(|i| ties.get(i)).filter(|t| !t.outside) else { continue };
            // The notes of a page go with its copy. A page that leads to itself still leads to the first.
            let own = !is_shared(&tie.kind) || made.contains_key(&tie.to) && tie.to != part;
            let to = if own { self.copied(&tie.to, made).unwrap_or_else(|| tie.to.clone()) } else { tie.to.clone() };
            e.say("Target", way(&new, &to));
        }
        self.put(&ties_of(&new), format!("{HEAD}{}", root.write()).into_bytes());
        Some(new)
    }

    /// Whatever was only there for some parts that are gone goes too.
    fn gone(&self, from: &[String]) -> Vec<String> {
        let reach = |from: Vec<String>, without: &HashSet<String>| {
            let (mut seen, mut left) = (HashSet::new(), VecDeque::from(from));
            while let Some(p) = left.pop_front() {
                if without.contains(&p.to_lowercase()) || !seen.insert(p.to_lowercase()) {
                    continue;
                }
                left.extend(self.ties(&p).all.into_iter().filter(|r| !r.outside).map(|r| r.to));
            }
            seen
        };
        let start = Relations::read(&self.text("_rels/.rels").unwrap_or_default(), "").all.into_iter().filter(|r| !r.outside).map(|r| r.to).collect();
        let none = HashSet::new();
        let stay = reach(start, &none);
        // What is reached from there goes, but for what others need.
        reach(from.to_vec(), &stay).into_iter().collect()
    }

    /// The whole file. The parts of `left` are no longer spoken of by those that spoke of them.
    pub fn file(mut self, left: &[String]) -> anyhow::Result<Vec<u8>> {
        let mut gone = if left.is_empty() { vec![] } else { self.gone(left) };
        gone.retain(|g| self.names.contains(g));
        if !gone.is_empty() {
            let is_gone = |n: &str| gone.iter().any(|g| g.eq_ignore_ascii_case(n.trim_start_matches('/')));
            self.types.without(&|e| e.said("PartName").is_some_and(is_gone));
            self.types_changed = true;
            self.changes.retain(|n, _| !is_gone(n));
            let ties: Vec<String> = gone.iter().map(|g| ties_of(g)).collect();
            self.changes.retain(|n, _| !ties.iter().any(|t| t.eq_ignore_ascii_case(n)));
            gone.extend(ties);
        }
        if self.types_changed {
            let types = std::mem::take(&mut self.types);
            self.put(TYPES, format!("{HEAD}{}", types.write()).into_bytes());
        }
        self.package.with_and_without(&self.changes, &gone)
    }

    pub fn is_same(&self) -> bool {
        self.changes.is_empty()
    }
}

/// Names a piece of a presentation may be written with.
pub const NAMES: [(&str, &str); 14] = [
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    ("r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"),
    ("p", "http://schemas.openxmlformats.org/presentationml/2006/main"),
    ("mc", "http://schemas.openxmlformats.org/markup-compatibility/2006"),
    ("m", "http://schemas.openxmlformats.org/officeDocument/2006/math"),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("o", "urn:schemas-microsoft-com:office:office"),
    ("a14", "http://schemas.microsoft.com/office/drawing/2010/main"),
    ("a16", "http://schemas.microsoft.com/office/drawing/2014/main"),
    ("ahyp", "http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor"),
    ("p14", "http://schemas.microsoft.com/office/powerpoint/2010/main"),
    ("p15", "http://schemas.microsoft.com/office/powerpoint/2012/main"),
    ("p16", "http://schemas.microsoft.com/office/powerpoint/2015/main"),
    ("asvg", "http://schemas.microsoft.com/office/drawing/2016/SVG/main"),
];

const STRICT: [(&str, &str); 3] = [
    ("a", "http://purl.oclc.org/ooxml/drawingml/main"),
    ("r", "http://purl.oclc.org/ooxml/officeDocument/relationships"),
    ("p", "http://purl.oclc.org/ooxml/presentationml/main"),
];

/// Tells a part the names it is written with, where it doesn't know them.
fn name_spaces(root: &mut El) {
    let strict = root.says.iter().any(|(_, v)| v.contains("purl.oclc.org/ooxml"));
    let text = root.write();
    for (name, to) in NAMES {
        let own = format!("xmlns:{name}");
        let used = text.contains(&format!("<{name}:")) || text.contains(&format!(" {name}:"));
        if used && root.said(&own).is_none() {
            root.say(&own, STRICT.iter().find(|s| strict && s.0 == name).map_or(to, |s| s.1));
        }
    }
}
