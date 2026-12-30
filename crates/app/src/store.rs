//! Keeps a document on this computer, by itself.
//!
//! A person never names a file or saves one. What they call the document is its title, and its file in the folder of documents goes by that.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iceoff_doc::Block;
use serde::{Deserialize, Serialize};

pub const ENDING: &str = "iceoff";

#[derive(Serialize)]
struct Written<'a> {
    iceoff: u32,
    blocks: &'a [Arc<Block>],
}

#[derive(Deserialize)]
struct Read {
    #[allow(dead_code)]
    iceoff: u32,
    blocks: Vec<Block>,
}

/// Where documents are kept: among the person's own, where they would look for them.
pub fn folder() -> PathBuf {
    let own = std::env::var_os("ICEOFF_FOLDER").map(PathBuf::from).or_else(|| Some(dirs::document_dir()?.join("iceoff")));
    match own {
        Some(f) if fs::create_dir_all(&f).is_ok() => f,
        _ => dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("documents"),
    }
}

/// The documents in the folder, the last written first.
pub fn kept() -> Vec<(PathBuf, SystemTime)> {
    let mut found: Vec<_> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == ENDING))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    found
}

#[derive(Default)]
pub struct Store {
    /// None until there is something to keep.
    path: Option<PathBuf>,
    /// The file goes by the title. Not so if a person gave it a name, or keeps it somewhere else.
    follows: bool,
    /// The file is something else, or cannot be read. It is not ours to write over.
    closed: bool,
}

impl Store {
    pub fn new() -> Self {
        Self { follows: true, ..Self::default() }
    }

    /// A file, and what is in it.
    pub fn open(path: PathBuf) -> (Self, Option<Vec<Block>>) {
        let read = match fs::read(&path) {
            Ok(file) => serde_json::from_slice::<Read>(&file).ok().map(|r| r.blocks.into_iter().filter_map(Block::mended).collect()),
            Err(e) if e.kind() == ErrorKind::NotFound => Some(vec![]),
            Err(_) => None,
        };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let named_after = |blocks: &Vec<Block>| stem == file_name(&title(blocks.iter())) || numbered(&stem) == file_name(&title(blocks.iter()));
        let follows = path.parent() == Some(&folder()) && read.as_ref().is_some_and(named_after);
        (Self { closed: read.is_none(), follows, path: Some(path) }, read)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Written beside the old file and only then put in its place, so that a computer that stops halfway loses nothing.
    pub fn write(&mut self, blocks: &[Arc<Block>]) -> anyhow::Result<()> {
        anyhow::ensure!(!self.closed, "this file is not one of iceoff's");
        let name = file_name(&title(settled(blocks).iter()));
        let path = match &self.path {
            Some(p) if !self.follows || p.file_stem().is_some_and(|s| s == name.as_str() || numbered(&s.to_string_lossy()) == name) => p.clone(),
            Some(p) => {
                let new = free(&folder(), &name, ENDING, |_| false);
                fs::rename(p, &new)?;
                new
            }
            None if blocks.iter().all(|b| b.is_empty()) => return Ok(()),
            None => free(&folder(), &name, ENDING, |_| false),
        };
        if let Some(folder) = path.parent().filter(|p| *p != Path::new("")) {
            fs::create_dir_all(folder)?;
        }
        let beside = path.with_extension("iceoff.new");
        let mut file = fs::File::create(&beside)?;
        file.write_all(&serde_json::to_vec(&Written { blocks, iceoff: 1 })?)?;
        file.sync_all()?;
        fs::rename(&beside, &path)?;
        self.path = Some(path);
        Ok(())
    }
}

/// The document as it is once the ink is dry.
pub fn settled(blocks: &[Arc<Block>]) -> Vec<Block> {
    blocks.iter().filter_map(|b| b.settled()).collect()
}

/// What a document is called: its first words.
pub fn title<'a>(blocks: impl Iterator<Item = &'a Block>) -> String {
    blocks.filter_map(|b| b.as_para()).map(|p| p.words.text().trim()).find(|t| !t.is_empty()).unwrap_or_default().to_owned()
}

/// A title as every computer takes it for a file.
pub fn file_name(title: &str) -> String {
    let kept = title.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).take(60).collect::<String>();
    let words = kept.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let name = words.trim_matches(['.', ' ']);
    // Names that Windows keeps for itself.
    let taken = ["con", "prn", "aux", "nul"].contains(&name.to_lowercase().as_str())
        || (name.len() == 4 && ["com", "lpt"].iter().any(|d| name.to_lowercase().starts_with(d)) && name.ends_with(|c: char| c.is_ascii_digit()));
    match name {
        "" => crate::words::untitled().to_owned(),
        _ if taken => format!("{name}_"),
        _ => name.to_owned(),
    }
}

/// A name without the number that told it from another.
fn numbered(name: &str) -> &str {
    name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(name, |(n, _)| n)
}

/// A place in a folder where nothing is.
pub fn free(folder: &Path, name: &str, ending: &str, may: impl Fn(&Path) -> bool) -> PathBuf {
    let of = |name: String| folder.join(format!("{name}.{ending}"));
    let all = std::iter::once(of(name.to_owned())).chain((2..).map(|n| of(format!("{name} {n}"))));
    all.into_iter().find(|p| !p.exists() || may(p)).unwrap_or_else(|| of(name.to_owned()))
}

/// Puts a PDF beside the document it was made from, in place of an older one of the same document but never of any other file.
pub fn put_pdf(document: Option<&Path>, name: &str, id: &str, file: &[u8]) -> anyhow::Result<PathBuf> {
    let folder = document.and_then(Path::parent).map_or_else(folder, Path::to_owned);
    fs::create_dir_all(&folder)?;
    let ours = |p: &Path| fs::read(p).is_ok_and(|f| f.windows(id.len()).any(|w| w == id.as_bytes()));
    let path = free(&folder, &file_name(name), "pdf", ours);
    let beside = path.with_extension("pdf.new");
    // The last line of a PDF may be a remark, which nobody who reads it sees.
    fs::write(&beside, [file, b"\n% ", id.as_bytes(), b"\n"].concat())?;
    fs::rename(&beside, &path)?;
    Ok(path)
}

/// What tells a document's PDF from other files, and says nothing about the document.
pub fn id_of(document: Option<&Path>) -> String {
    let path = document.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    // FNV-1a: the same tomorrow as today.
    let sum = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("iceoff-{sum:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_doc::{Editor, Role, Table};

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("iceoff-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn what_is_written_is_read_again() {
        let path = place("again").join("deep").join("letter.iceoff");
        let blocks = vec![Block::para(Role::Title, "合約"), Block::Table(Table::new(2, 2)), Block::para(Role::Quote, "冰")];
        let (mut store, read) = Store::open(path.clone());
        assert_eq!(read, Some(vec![]));
        store.write(Editor::new(blocks.clone()).blocks()).unwrap();
        assert_eq!(Store::open(path).1, Some(blocks));
    }

    #[test]
    fn what_was_not_decided_yet_is_still_open_the_next_day() {
        let path = place("wet").join("a.iceoff");
        let mut e = Editor::new(vec![Block::para(Role::Body, "One. Two."), Block::para(Role::Body, "Three.")]);
        let new = iceoff_doc::soak(e.blocks(), &[Block::para(Role::Body, "Won.")], false);
        e.exchange(0..2, new, 0);
        let (mut store, _) = Store::open(path.clone());
        store.write(e.blocks()).unwrap();
        let mut e = Editor::new(Store::open(path).1.unwrap());
        assert_eq!(settled(e.blocks()), [Block::para(Role::Body, "Won.")]);
        e.unwet(0..e.blocks().len());
        assert_eq!(settled(e.blocks()), [Block::para(Role::Body, "One. Two."), Block::para(Role::Body, "Three.")]);
    }

    #[test]
    fn a_file_that_is_not_ours_is_never_written_over() {
        let path = place("other").join("notes.txt");
        fs::write(&path, "my notes").unwrap();
        let (mut store, read) = Store::open(path.clone());
        assert!(read.is_none());
        assert!(store.write(&[]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "my notes");
    }

    #[test]
    fn a_pdf_takes_the_place_of_its_own_older_one_only() {
        let folder = place("pdf");
        let document = folder.join("Letter.iceoff");
        let put = |id: &str| put_pdf(Some(&document), "Letter", id, b"%PDF-").unwrap().file_name().unwrap().to_owned();
        let id = id_of(Some(&document));
        assert_eq!((put(&id), put(&id)), ("Letter.pdf".into(), "Letter.pdf".into()));
        assert_eq!(put(&id_of(Some(&folder.join("Other.iceoff")))), "Letter 2.pdf");
        fs::write(folder.join("Letter.pdf"), "somebody else's").unwrap();
        assert_eq!(put(&id), "Letter 3.pdf");
    }

    #[test]
    fn a_title_becomes_a_name_any_computer_takes() {
        let names = ["  冬天/的湖: 為什麼？ ", "a\\b", "...", "", "CON", "Com1", "report 2026"].map(file_name);
        assert_eq!(names[..2], ["冬天 的湖 為什麼？", "a b"]);
        assert_eq!(names[2..], [crate::words::untitled(), crate::words::untitled(), "CON_", "Com1_", "report 2026"]);
        assert_eq!((numbered("Letter 2"), numbered("Letter"), numbered("Letter two")), ("Letter", "Letter", "Letter two"));
        let folder = place("free");
        fs::write(folder.join("Letter.iceoff"), "").unwrap();
        assert_eq!(free(&folder, "Letter", ENDING, |_| false).file_name().unwrap(), "Letter 2.iceoff");
    }
}
