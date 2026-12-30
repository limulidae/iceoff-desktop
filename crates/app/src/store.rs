//! Keeps a document on this computer, by itself.
//!
//! A person never names a file or saves one. What they call the document is its title, and its file in the folder of documents goes by that.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iceoff_doc::Block;
use iceoff_word::Word;
use serde::{Deserialize, Serialize};

pub const ENDING: &str = "iceoff";
/// The ending of a Word file. One that was opened stays one.
pub const WORD: &str = "docx";

fn is_word(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(WORD) || e.eq_ignore_ascii_case("docm"))
}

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
        .filter(|e| {
            e.path().extension().is_some_and(|x| x == ENDING)
                || ((is_word(&e.path()) || crate::ledger::is_excel(&e.path()) || crate::deck::is_deck(&e.path()))
                    && !e.file_name().to_string_lossy().starts_with("~$"))
        })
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
    word: Option<Opened>,
}

/// A Word file that is open. It stays the file it is, and only what is changed in it is written.
struct Opened {
    word: Word,
    /// What it was when it was last read or written here.
    seen: u64,
    /// As it was before anything was changed in it.
    first: Vec<u8>,
    /// Where that is kept, from the first change on.
    before: Option<PathBuf>,
    /// The numbers that Word counts, as they were when they were last asked for.
    points: Vec<String>,
}

impl Store {
    pub fn new() -> Self {
        Self { follows: true, ..Self::default() }
    }

    /// A file, and what is in it.
    pub fn open(path: PathBuf) -> (Self, Option<Vec<Block>>) {
        if is_word(&path) {
            let read = fs::read(&path).map_err(anyhow::Error::from).and_then(|file| Ok((Word::open(file.clone(), crate::clip::size_of)?, file)));
            return match read {
                Ok(((word, blocks), first)) => {
                    let word = Some(Opened { before: None, points: vec![], seen: sum(&first), first, word });
                    (Self { path: Some(path), word, ..Self::default() }, Some(blocks))
                }
                Err(e) => {
                    eprintln!("iceoff: this Word file was not opened: {e:#}");
                    (Self { closed: true, path: Some(path), ..Self::default() }, None)
                }
            };
        }
        let read = match fs::read(&path) {
            Ok(file) => serde_json::from_slice::<Read>(&file).ok().map(|r| r.blocks.into_iter().filter_map(Block::mended).collect()),
            Err(e) if e.kind() == ErrorKind::NotFound => Some(vec![]),
            Err(_) => None,
        };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let named_after = |blocks: &Vec<Block>| stem == file_name(&title(blocks.iter())) || numbered(&stem) == file_name(&title(blocks.iter()));
        let follows = path.parent() == Some(&folder()) && read.as_ref().is_some_and(named_after);
        (Self { closed: read.is_none(), follows, path: Some(path), word: None }, read)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_word(&self) -> bool {
        self.word.is_some()
    }

    /// The copy of a Word file as it was before it was changed here.
    pub fn before(&self) -> Option<&Path> {
        self.word.as_ref()?.before.as_deref()
    }

    /// Written back into the file it came from. Should that have been changed by someone else meanwhile, both stay.
    /// The blocks of a Word file in which another number is to be shown than is. Asked anew only when the points or their order changed.
    pub fn recount(&mut self, blocks: &[Arc<Block>]) -> Vec<(usize, Block)> {
        let Some(open) = &mut self.word else { return vec![] };
        let of = |b: &Arc<Block>| b.words(0).text()[..b.words(0).lead()].to_owned();
        let points: Vec<String> = blocks.iter().filter(|b| b.as_para().is_some()).map(of).collect();
        if points == open.points || points.iter().all(String::is_empty) {
            return vec![];
        }
        let new = open.word.recount(blocks, crate::clip::size_of).unwrap_or_default();
        open.points = points;
        for (i, b) in &new {
            let at = blocks[..*i].iter().filter(|b| b.as_para().is_some()).count();
            if let Some(p) = open.points.get_mut(at).filter(|_| b.as_para().is_some()) {
                *p = b.words(0).text()[..b.words(0).lead()].to_owned();
            }
        }
        new
    }

    fn write_word(&mut self, blocks: &[Arc<Block>]) -> anyhow::Result<()> {
        let (Some(open), Some(path)) = (&mut self.word, &mut self.path) else { return Ok(()) };
        let new = open.word.write(blocks)?;
        let there = fs::read(&*path);
        if there.as_ref().is_ok_and(|t| *t == new) {
            return Ok(());
        }
        if there.is_ok_and(|t| sum(&t) != open.seen)
            && let (Some(folder), Some(name)) = (path.parent(), path.file_stem())
        {
            *path = free(folder, &name.to_string_lossy(), WORD, |_| false);
        }
        if open.before.is_none() {
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let folder = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("before").join(id_of(Some(path)));
            fs::create_dir_all(&folder)?;
            let copy = folder.join(format!("{}.{WORD}", crate::words::before(&name)));
            fs::write(&copy, &open.first)?;
            open.before = Some(copy);
        }
        put(path, &new)?;
        open.seen = sum(&new);
        Ok(())
    }

    /// Where a Word file cannot be written, because Word has it open for one, it goes on under another name beside it.
    pub fn aside(&mut self, blocks: &[Arc<Block>]) -> anyhow::Result<()> {
        let (Some(open), Some(path)) = (&mut self.word, &mut self.path) else { anyhow::bail!("only for Word files") };
        let new = open.word.write(blocks)?;
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let beside = path.parent().map_or_else(folder, Path::to_owned);
        let to = [beside, folder()].into_iter().map(|f| free(&f, &name, WORD, |_| false)).find(|to| put(to, &new).is_ok());
        *path = to.ok_or_else(|| anyhow::anyhow!("nowhere to put it"))?;
        open.seen = sum(&new);
        Ok(())
    }

    pub fn write(&mut self, blocks: &[Arc<Block>]) -> anyhow::Result<()> {
        anyhow::ensure!(!self.closed, "this file is not one of iceoff's");
        if self.word.is_some() {
            return self.write_word(blocks);
        }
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
        put(&path, &serde_json::to_vec(&Written { blocks, iceoff: 1 })?)?;
        self.path = Some(path);
        Ok(())
    }
}

/// Written beside the old file and only then put in its place, so that a computer that stops halfway loses nothing.
pub fn put(path: &Path, new: &[u8]) -> std::io::Result<()> {
    let mut ending = path.extension().unwrap_or_default().to_owned();
    ending.push(".new");
    let beside = path.with_extension(ending);
    let mut file = fs::File::create(&beside)?;
    file.write_all(new)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&beside, path).inspect_err(|_| {
        let _ = fs::remove_file(&beside);
    })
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
pub fn numbered(name: &str) -> &str {
    name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(name, |(n, _)| n)
}

/// A place in a folder where nothing is.
pub fn free(folder: &Path, name: &str, ending: &str, may: impl Fn(&Path) -> bool) -> PathBuf {
    let of = |name: String| folder.join(format!("{name}.{ending}"));
    let all = std::iter::once(of(name.to_owned())).chain((2..).map(|n| of(format!("{name} {n}"))));
    all.into_iter().find(|p| !p.exists() || may(p)).unwrap_or_else(|| of(name.to_owned()))
}

/// Puts what was made of a document beside it, in place of an older one made of the same but never of any other file.
fn put_beside(document: Option<&Path>, name: &str, ending: &str, id: &str, file: &[u8]) -> anyhow::Result<PathBuf> {
    let folder = document.and_then(Path::parent).map_or_else(folder, Path::to_owned);
    fs::create_dir_all(&folder)?;
    let ours = |p: &Path| fs::read(p).is_ok_and(|f| f.windows(id.len()).any(|w| w == id.as_bytes()));
    let path = free(&folder, &file_name(name), ending, ours);
    put(&path, file)?;
    Ok(path)
}

pub fn put_pdf(document: Option<&Path>, name: &str, id: &str, file: &[u8]) -> anyhow::Result<PathBuf> {
    // The last line of a PDF may be a remark, which nobody who reads it sees.
    put_beside(document, name, "pdf", id, &[file, b"\n% ", id.as_bytes(), b"\n"].concat())
}

/// Makes a Word file of a document.
pub fn put_word(document: Option<&Path>, name: &str, id: &str, blocks: &[Arc<Block>]) -> anyhow::Result<PathBuf> {
    let file = Word::new(&crate::words::locale(), crate::look::is_letter())?.write(blocks)?;
    // A zip may end with a remark as well, and says before it how long that is.
    let (file, none) = file.split_at(file.len() - 2);
    anyhow::ensure!(none == [0, 0], "the file has a remark already");
    put_beside(document, name, WORD, id, &[file, &(id.len() as u16).to_le_bytes(), id.as_bytes()].concat())
}

pub fn sum(bytes: &[u8]) -> u64 {
    // FNV-1a: the same tomorrow as today.
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// What tells a document's PDF from other files, and says nothing about the document.
pub fn id_of(document: Option<&Path>) -> String {
    let path = document.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    format!("iceoff-{:016x}", sum(path.as_bytes()))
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
    fn a_word_file_stays_the_file_it_is() {
        let folder = place("word");
        let blocks = [Block::para(Role::Title, "合約"), Block::para(Role::Body, "第一段。")].map(Arc::new);
        let path = put_word(Some(&folder.join("合約.iceoff")), "合約", "iceoff-1", &blocks).unwrap();
        assert_eq!(path.file_name().unwrap(), "合約.docx");
        assert_eq!(put_word(Some(&folder.join("合約.iceoff")), "合約", "iceoff-1", &blocks).unwrap(), path);
        let first = fs::read(&path).unwrap();
        let (mut store, read) = Store::open(path.clone());
        let mut read: Vec<Arc<Block>> = read.unwrap().into_iter().map(Arc::new).collect();
        assert_eq!(read, blocks);
        store.write(&read).unwrap();
        assert!(fs::read(&path).unwrap() == first && store.before().is_none());
        // A change goes into the file, and what it was is kept.
        read.push(Arc::new(Block::para(Role::Body, "第二段。")));
        store.write(&read).unwrap();
        assert_eq!(Store::open(path.clone()).1.unwrap().len(), 3);
        assert_eq!(fs::read(store.before().unwrap()).unwrap(), first);
        // Someone else writes in it too: theirs stays as well.
        fs::write(&path, &first).unwrap();
        read.pop();
        read.push(Arc::new(Block::para(Role::Body, "別的。")));
        store.write(&read).unwrap();
        assert_eq!((fs::read(&path).unwrap() == first, store.path().unwrap().file_name().unwrap().to_owned()), (true, "合約 2.docx".into()));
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
