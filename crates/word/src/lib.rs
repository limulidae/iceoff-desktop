//! Word files, opened and written back with nothing lost.
//!
//! Most programs that open a Word file make their own document of it and write a new file from that, and what they do not know is gone.
//! Here the file stays what it is. What nobody touched goes back letter by letter, and of a paragraph that was changed only the letters that
//! are other ones are written. What iceoff cannot change, such as a formula or the number of a footnote, is shown and stays in its place.
//! Changes nobody has decided on are the same in both: Word shows them as tracked changes, and iceoff shows Word's as wet ink.

mod align;
mod flat;
mod fresh;
mod raw;
mod read;
mod styles;
mod write;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::sync::Arc;

use anyhow::{Context, ensure};
use iceoff_doc::{Block, Look, Rich};
use roxmltree::Document;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use flat::{Eyes, Flat};
use iceoff_office::package::{Package, Relations};
use read::{Origin, Part, Reader};
use styles::{Lists, Styles};

/// Where the parts are that are looked at.
#[derive(Clone, Default)]
struct Places {
    styles: String,
    numbering: String,
    ties: String,
}

/// A Word file that is open.
pub struct Word {
    package: Package,
    /// The part that is the document, and what is in it.
    main: String,
    xml: String,
    places: Places,
    relations: Relations,
    styles: Styles,
    parts: Vec<Part>,
    origins: Vec<Origin>,
    /// The blocks as they were read.
    old: Vec<Arc<Block>>,
    cells: HashMap<usize, Vec<Flat>>,
    /// What is shown and otherwise left alone, and the letters it is shown by.
    pieces: HashMap<Arc<str>, String>,
    /// Where in the text the body has its place for paragraphs, should there be none.
    inside: usize,
}

impl Word {
    /// Opens a file and gives what is in it. `size` tells how large a picture is, and nothing for one that cannot be shown.
    pub fn open(file: Vec<u8>, size: impl Fn(&[u8]) -> Option<(u32, u32)>) -> anyhow::Result<(Self, Vec<Block>)> {
        let package = Package::new(file)?;
        let main = package.main(&["wordprocessingml", "ms-word"])?;
        let xml = package.text(&main).context("the document is not in it")?;
        let (folder, name) = main.rsplit_once('/').unwrap_or(("", &main));
        let slash = if folder.is_empty() { "" } else { "/" };
        let ties = format!("{folder}{slash}_rels/{name}.rels");
        let relations = Relations::read(&package.text(&ties).unwrap_or_default(), folder);
        let of = |kind: &str, usual: &str| relations.kind(kind).map_or_else(|| format!("{folder}{slash}{usual}"), str::to_owned);
        let places = Places { numbering: of("/numbering", "numbering.xml"), styles: of("/styles", "styles.xml"), ties };
        let styles = Styles::read(&package.text(&places.styles).unwrap_or_default());
        let lists = Lists::read(&package.text(&places.numbering).unwrap_or_default());
        let d = Document::parse(&xml)?;
        ensure!(d.root_element().tag_name().name() == "document", "not a document");
        let body = read::body(&d).context("the document has no body")?;
        // Other prefixes are allowed, and nobody uses them. Such a file is not touched.
        ensure!(xml[body.range()].starts_with("<w:"), "it is written in a way iceoff does not know");
        let links = |id: &str| relations.get(id).filter(|r| r.outside).map(|r| r.to.clone());
        let pictures = |id: &str| {
            let file = package.part(&relations.get(id).filter(|r| !r.outside)?.to)?;
            let size = size(&file)?;
            Some((Arc::new(file), size))
        };
        let mut reader = Reader::new(Eyes { links: &links, styles: &styles, xml: &xml }, lists, &pictures);
        let found = reader.read(body);
        let cells = std::mem::take(&mut reader.cells);
        let inside = body.range().start + raw::open(&xml[body.range()]).len();
        let mut pieces = HashMap::new();
        let flats = found.origins.iter().filter_map(|o| if let Origin::Para { flat, .. } = o { Some(&**flat) } else { None });
        for f in flats.chain(cells.values().flatten()) {
            for s in &f.segs {
                pieces.extend(s.look.kept.clone().map(|k| (k, f.text[s.range.clone()].to_owned())));
            }
        }
        let old = found.blocks.iter().cloned().map(Arc::new).collect();
        let made = Self {
            cells,
            inside,
            main: main.clone(),
            old,
            origins: found.origins,
            package: package.clone(),
            parts: found.parts,
            pieces,
            places,
            relations: relations.clone(),
            styles: Styles::read(&package.text(&of("/styles", "styles.xml")).unwrap_or_default()),
            xml: xml.clone(),
        };
        Ok((made, found.blocks))
    }

    /// A new file with nothing in it yet.
    pub fn new(language: &str, letter: bool) -> anyhow::Result<Self> {
        let mut zip = ZipWriter::new(Cursor::new(vec![]));
        for (name, text) in fresh::parts(language, letter) {
            zip.start_file(name, SimpleFileOptions::default())?;
            zip.write_all(text.as_bytes())?;
        }
        Ok(Self::open(zip.finish()?.into_inner(), |_| None)?.0)
    }

    /// The numbers that Word counts by itself, where they are others now than the document shows: which block it is, and it as it should be.
    pub fn recount(&self, blocks: &[Arc<Block>], size: impl Fn(&[u8]) -> Option<(u32, u32)>) -> anyhow::Result<Vec<(usize, Block)>> {
        let counted = |b: &Block| (0..b.slots()).any(|s| b.words(s).has(Look::is_counted));
        if !blocks.iter().any(|b| counted(b)) {
            return Ok(vec![]);
        }
        let bare = |b: &Block| {
            (0..b.slots()).map(|s| lines(b.words(s)).iter().map(|l| l.text()[l.lead()..].to_owned() + "\n").collect::<String>()).collect::<Vec<_>>()
        };
        let again = Self::open(self.write(blocks)?, size)?.1;
        let (mut made, mut at) = (vec![], 0);
        for (i, b) in blocks.iter().enumerate() {
            let own = bare(b);
            // An empty line may be more or fewer, no more than that.
            let Some(there) = again.iter().skip(at).take(4).position(|n| bare(n) == own) else { continue };
            let new = &again[at + there];
            at += there + 1;
            if counted(b) && (0..b.slots()).any(|s| b.words(s).text() != new.words(s).text()) {
                let mut now = (**b).clone();
                for s in 0..now.slots() {
                    let all: Vec<Rich> = lines(b.words(s)).iter().zip(lines(new.words(s))).map(|(l, n)| l.led(&n)).collect();
                    let w = now.words_mut(s);
                    *w = Rich::default();
                    for (k, l) in all.iter().enumerate() {
                        if k > 0 {
                            w.push(&Rich::plain("\u{2028}"));
                        }
                        w.push(l);
                    }
                }
                made.push((i, now));
            }
        }
        Ok(made)
    }

    /// The file with the document as it is now.
    pub fn write(&self, blocks: &[Arc<Block>]) -> anyhow::Result<Vec<u8>> {
        if blocks.len() == self.old.len() && blocks.iter().zip(&self.old).all(|(a, b)| a == b) {
            return Ok(self.package.file().to_vec());
        }
        let d = Document::parse(&self.xml)?;
        let links = |id: &str| self.relations.get(id).filter(|r| r.outside).map(|r| r.to.clone());
        let mut writer = write::Writer::new(self, &d, &links).context("the document has no body")?;
        let xml = writer.write(blocks);
        // What Word could not open must never take the place of what it can.
        Document::parse(&xml).context("the new file would not be whole")?;
        let mut changes = std::mem::take(&mut writer.changes);
        if writer.relations.changed {
            changes.insert(self.places.ties.clone(), writer.relations.xml.clone().into_bytes());
        }
        changes.insert(self.main.clone(), xml.into_bytes());
        self.package.with(&changes)
    }
}

fn lines(words: &Rich) -> Vec<Rich> {
    let mut made = vec![];
    let mut from = 0;
    for (i, c) in words.text().match_indices('\u{2028}') {
        made.push(words.slice(from..i));
        from = i + c.len();
    }
    made.push(words.slice(from..words.len()));
    made
}
