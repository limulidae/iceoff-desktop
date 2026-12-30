//! The file itself: a zip of many, of which all but a few are never looked at and go back as they came.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use anyhow::{Context, ensure};
use roxmltree::Document;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::raw::escaped;
use crate::said;
use crate::tree::El;

/// Nobody writes a text longer than this. What says it is wants to fill the computer.
const MOST: u64 = 400 << 20;

#[derive(Clone)]
pub struct Package {
    file: Vec<u8>,
}

/// What is to be exchanged or added.
pub type Changes = BTreeMap<String, Vec<u8>>;

impl Package {
    pub fn new(file: Vec<u8>) -> anyhow::Result<Self> {
        ZipArchive::new(Cursor::new(&file[..]))?;
        Ok(Self { file })
    }

    pub fn file(&self) -> &[u8] {
        &self.file
    }

    pub fn part(&self, name: &str) -> Option<Vec<u8>> {
        let mut zip = ZipArchive::new(Cursor::new(&self.file[..])).ok()?;
        let name = zip.file_names().flatten().find(|n| n.eq_ignore_ascii_case(name))?.into_owned();
        let entry = zip.by_name(&name).ok()?;
        let mut made = vec![];
        entry.take(MOST + 1).read_to_end(&mut made).ok()?;
        (made.len() as u64 <= MOST).then_some(made)
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let part = self.part(name)?;
        // Some programs write two bytes for each letter.
        match part.get(..2) {
            Some([0xff, 0xfe]) => Some(String::from_utf16_lossy(&pairs(&part[2..], u16::from_le_bytes))),
            Some([0xfe, 0xff]) => Some(String::from_utf16_lossy(&pairs(&part[2..], u16::from_be_bytes))),
            _ => String::from_utf8(part).ok().map(|t| t.trim_start_matches('\u{feff}').to_owned()),
        }
    }

    pub fn with(&self, changes: &Changes) -> anyhow::Result<Vec<u8>> {
        self.with_and_without(changes, &[])
    }

    /// Some exchanged or added, and some left out.
    pub fn with_and_without(&self, changes: &Changes, gone: &[String]) -> anyhow::Result<Vec<u8>> {
        let mut zip = ZipArchive::new(Cursor::new(&self.file[..]))?;
        let mut made = ZipWriter::new(Cursor::new(Vec::with_capacity(self.file.len())));
        let mut left = changes.clone();
        // Some files say of each list of ties alone what it is, and of a new one nobody would know.
        if changes.keys().any(|k| k.ends_with(".rels")) {
            const TYPES: &str = "[Content_Types].xml";
            let types = left.get(TYPES).map(|t| String::from_utf8_lossy(t).into_owned()).or_else(|| self.text(TYPES)).unwrap_or_default();
            let knows = Document::parse(&types)
                .is_ok_and(|d| d.root_element().children().any(|n| said(n, "Extension").is_some_and(|e| e.eq_ignore_ascii_case("rels"))));
            if let Some(at) = types.find("<Types").and_then(|i| types[i..].find('>').map(|j| i + j + 1)).filter(|_| !knows) {
                let new = "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>";
                left.insert(TYPES.into(), format!("{}{new}{}", &types[..at], &types[at..]).into_bytes());
            }
        }
        let how = SimpleFileOptions::default().large_file(false);
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i)?;
            let name = entry.name()?.into_owned();
            if gone.iter().any(|g| g.eq_ignore_ascii_case(&name)) {
                continue;
            }
            // Large letters or small make no difference in the name of a part.
            let own = left.keys().find(|k| k.eq_ignore_ascii_case(&name)).cloned();
            match own.and_then(|o| left.remove(&o)) {
                Some(new) => {
                    made.start_file(&name, how)?;
                    made.write_all(&new)?;
                }
                None => made.raw_copy_file(entry)?,
            }
        }
        for (name, new) in left {
            made.start_file(name, how)?;
            made.write_all(&new)?;
        }
        Ok(made.finish()?.into_inner())
    }

    /// The part that is the document itself, if it is of one of these kinds.
    pub fn main(&self, kinds: &[&str]) -> anyhow::Result<String> {
        let all = Relations::read(&self.text("_rels/.rels").context("no list of parts")?, "");
        let main = all.all.iter().find(|r| r.kind.ends_with("/officeDocument")).context("no document in it")?;
        let types = self.text("[Content_Types].xml").context("no kinds of parts")?;
        ensure!(kinds.iter().any(|k| types.contains(k)), "another kind of document");
        Ok(main.to.clone())
    }

    /// What a part refers to.
    pub fn relations(&self, part: &str) -> Relations {
        Relations::read(&self.text(&ties_of(part)).unwrap_or_default(), part.rsplit_once('/').map_or("", |p| p.0))
    }

    pub fn names(&self) -> Vec<String> {
        ZipArchive::new(Cursor::new(&self.file[..])).map(|z| z.file_names().flatten().map(|n| n.into_owned()).collect()).unwrap_or_default()
    }

    pub fn has(&self, name: &str) -> bool {
        ZipArchive::new(Cursor::new(&self.file[..])).is_ok_and(|z| z.file_names().flatten().any(|n| n.eq_ignore_ascii_case(name)))
    }
}

/// Where it is written what a part refers to.
pub fn ties_of(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((folder, name)) => format!("{folder}/_rels/{name}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// The way from one part to another, as a part writes it.
pub fn way(from: &str, to: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (from.split('/').collect(), to.split('/').collect());
    let same = a[..a.len() - 1].iter().zip(&b[..b.len() - 1]).take_while(|(a, b)| a == b).count();
    "../".repeat(a.len() - 1 - same) + &b[same..].join("/")
}

/// A new package of parts written here.
pub fn made(parts: &[(&str, String)]) -> anyhow::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in parts {
        zip.start_file(*name, SimpleFileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

fn pairs(bytes: &[u8], of: fn([u8; 2]) -> u16) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|b| of(*b)).collect()
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub id: String,
    pub kind: String,
    /// Inside the package, or anywhere in the world.
    pub to: String,
    pub outside: bool,
}

/// What a part refers to by names of its own.
#[derive(Clone, Debug, Default)]
pub struct Relations {
    pub all: Vec<Relation>,
    pub xml: String,
    pub changed: bool,
}

const TIES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

impl Relations {
    pub fn read(xml: &str, folder: &str) -> Self {
        let mut all = vec![];
        if let Ok(d) = Document::parse(xml) {
            for n in d.root_element().children().filter(|n| n.tag_name().name() == "Relationship") {
                let (Some(id), Some(to)) = (said(n, "Id"), said(n, "Target")) else { continue };
                let outside = said(n, "TargetMode") == Some("External");
                let to = if outside { to.to_owned() } else { inside(folder, to) };
                all.push(Relation { id: id.into(), kind: said(n, "Type").unwrap_or_default().into(), outside, to });
            }
        }
        Self { all, changed: false, xml: xml.to_owned() }
    }

    pub fn get(&self, id: &str) -> Option<&Relation> {
        self.all.iter().find(|r| r.id == id)
    }

    /// The part of a kind, if there is one.
    pub fn kind(&self, kind: &str) -> Option<&str> {
        self.all.iter().find(|r| r.kind.ends_with(kind)).map(|r| r.to.as_str())
    }

    /// Takes some away.
    pub fn drop(&mut self, ids: &[&str]) {
        if !self.all.iter().any(|r| ids.contains(&r.id.as_str())) {
            return;
        }
        self.all.retain(|r| !ids.contains(&r.id.as_str()));
        if let Some(mut root) = El::parse(&self.xml) {
            root.without(&|e| e.said("Id").is_some_and(|i| ids.contains(&i)));
            self.xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{}", root.write());
        }
        self.changed = true;
    }

    /// Adds one, or finds the one that is there, and gives its name.
    pub fn add(&mut self, kind: &str, to: &str, written: &str, outside: bool) -> String {
        if let Some(r) = self.all.iter().find(|r| r.to == to && r.outside == outside && r.kind.rsplit('/').next() == kind.rsplit('/').next()) {
            return r.id.clone();
        }
        let id = (1..).map(|i| format!("rIdIce{i}")).find(|id| self.get(id).is_none()).unwrap_or_default();
        if self.xml.trim().is_empty() {
            self.xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into();
        }
        // A strict file calls them by another name.
        let ties =
            if self.all.iter().any(|r| r.kind.contains("purl.oclc.org")) { "http://purl.oclc.org/ooxml/officeDocument/relationships" } else { TIES };
        let kind = if kind.contains("://") { kind.to_owned() } else { format!("{ties}/{kind}") };
        let mode = if outside { " TargetMode=\"External\"" } else { "" };
        let new = format!("<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>", escaped(written));
        self.xml = before_end(&self.xml, &new);
        self.all.push(Relation { id: id.clone(), kind, outside, to: to.into() });
        self.changed = true;
        id
    }
}

/// The list of what every part is, with one more. Some files still speak of parts that are long gone, and no part may be named twice.
pub fn with_part(types: &str, part: &str, kind: &str) -> String {
    let mut types = types.to_owned();
    let name = format!("partname=\"/{part}\"").to_ascii_lowercase();
    while let Some(at) = types.to_ascii_lowercase().find(&name) {
        let from = types[..at].rfind('<').unwrap_or(at);
        let Some(to) = types[at..].find('>').map(|n| at + n + 1).filter(|to| types[..*to].ends_with("/>")) else { break };
        types.replace_range(from..to, "");
    }
    before_end(&types, &format!("<Override PartName=\"/{part}\" ContentType=\"{kind}\"/>"))
}

/// XML with something put in before its last tag closes.
pub fn before_end(xml: &str, new: &str) -> String {
    let end = xml.trim_end();
    if let Some(open) = end.strip_suffix("/>") {
        // An empty list has one tag only.
        let from = end.rfind('<').unwrap_or(0);
        let name = end[from + 1..].split([' ', '/', '>']).next().unwrap_or_default();
        return format!("{open}>{new}</{name}>");
    }
    let at = xml.rfind("</").unwrap_or(xml.len());
    format!("{}{new}{}", &xml[..at], &xml[at..])
}

/// A place told from a folder, as one from the top.
fn inside(folder: &str, to: &str) -> String {
    if let Some(to) = to.strip_prefix('/') {
        return to.to_owned();
    }
    let mut all: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for p in to.split('/') {
        match p {
            ".." => {
                all.pop();
            }
            "." | "" => {}
            p => all.push(p),
        }
    }
    all.join("/")
}

#[cfg(test)]
mod tests {
    use super::with_part;

    #[test]
    fn a_part_is_named_once() {
        let was = "<Types><Override PartName=\"/a/B.xml\" ContentType=\"old\"/><Override PartName=\"/c.xml\" ContentType=\"c\"/></Types>";
        let is = "<Types><Override PartName=\"/c.xml\" ContentType=\"c\"/><Override PartName=\"/a/b.xml\" ContentType=\"new\"/></Types>";
        assert_eq!(with_part(was, "a/b.xml", "new"), is);
        assert_eq!(with_part(is, "a/b.xml", "new"), is);
    }
}
