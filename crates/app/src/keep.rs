//! Keeps workbooks and presentations on this computer, by themselves: always files of Office, so that others can open them too.

use std::fs;
use std::path::{Path, PathBuf};

use crate::store::{folder, free, id_of, numbered, put, sum};
use crate::words;

/// A kind of file, as it was opened, and what is needed to write it again.
pub trait Kind {
    type What;
    const ENDING: &'static str;
    /// The whole file with all that is new.
    fn save(&self, what: &Self::What) -> anyhow::Result<Vec<u8>>;
    fn is_empty(what: &Self::What) -> bool;
    /// What a file is called that follows its first words.
    fn called(what: &Self::What) -> String;
}

pub struct Keep<K> {
    pub kind: K,
    /// None until there is something to keep.
    path: Option<PathBuf>,
    /// The file goes by the first words in it. Not so if a person gave it a name, or keeps it somewhere else.
    follows: bool,
    /// What the file was when it was last read or written here.
    seen: u64,
    /// As it was before anything was changed in it, unless it was begun here.
    first: Option<Vec<u8>>,
    before: Option<PathBuf>,
    /// The file of another kind that it was made of.
    from: Option<PathBuf>,
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn ending(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()
}

impl<K: Kind> Keep<K> {
    pub fn fresh(kind: K) -> Self {
        Self { before: None, first: None, follows: true, from: None, kind, path: None, seen: 0 }
    }

    /// One that is made of a file of another kind, which stays as it is.
    pub fn made_of(kind: K, from: PathBuf) -> Self {
        Self { follows: false, from: Some(from), ..Self::fresh(kind) }
    }

    pub fn opened(kind: K, file: &[u8], what: &K::What, path: PathBuf) -> Self {
        let name = K::called(what);
        let own = stem(&path);
        let follows = path.parent() == Some(&folder()) && (own == name || numbered(&own) == name);
        Self { first: (!follows).then(|| file.to_vec()), follows, path: Some(path), seen: sum(file), ..Self::fresh(kind) }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The file it was read from, while nothing was written yet.
    pub fn from(&self) -> Option<&Path> {
        self.from.as_deref()
    }

    /// The copy as it was before it was changed here.
    pub fn before(&self) -> Option<&Path> {
        self.before.as_deref()
    }

    pub fn write(&mut self, what: &K::What) -> anyhow::Result<()> {
        let new = match &self.path {
            None if K::is_empty(what) => return Ok(()),
            _ => self.kind.save(what)?,
        };
        let name = K::called(what);
        let path = match &self.path {
            Some(p) if !self.follows || p.file_stem().is_some_and(|s| s == name.as_str() || numbered(&s.to_string_lossy()) == name) => p.clone(),
            Some(p) => {
                let new = free(&folder(), &name, K::ENDING, |_| false);
                fs::rename(p, &new)?;
                self.path = Some(new.clone());
                new
            }
            None => match &self.from {
                Some(from) => free(&from.parent().map_or_else(folder, Path::to_owned), &stem(from), K::ENDING, |_| false),
                None => free(&folder(), &name, K::ENDING, |_| false),
            },
        };
        let there = fs::read(&path);
        if there.as_ref().is_ok_and(|t| *t == new) {
            return Ok(());
        }
        // Should somebody else have changed it meanwhile, both stay.
        let path = match (there, path.parent()) {
            (Ok(t), Some(folder)) if sum(&t) != self.seen => free(folder, &stem(&path), &ending(&path), |_| false),
            _ => path,
        };
        if let (Some(first), None) = (&self.first, &self.before) {
            let folder = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("before").join(id_of(Some(&path)));
            fs::create_dir_all(&folder)?;
            let copy = folder.join(format!("{}.{}", words::before(&stem(&path)), ending(&path)));
            fs::write(&copy, first)?;
            self.before = Some(copy);
        }
        if let Some(folder) = path.parent().filter(|p| *p != Path::new("")) {
            fs::create_dir_all(folder)?;
        }
        put(&path, &new)?;
        self.seen = sum(&new);
        self.path = Some(path);
        Ok(())
    }

    /// Where the file cannot be written, because another program has it open for one, it goes on under another name beside it.
    pub fn aside(&mut self, what: &K::What) -> anyhow::Result<()> {
        let new = self.kind.save(what)?;
        let path = self.path.clone().or_else(|| self.from.clone());
        let path = path.unwrap_or_else(|| folder().join(K::called(what)).with_extension(K::ENDING));
        let beside = path.parent().map_or_else(folder, Path::to_owned);
        let to = [beside, folder()].into_iter().map(|f| free(&f, &stem(&path), K::ENDING, |_| false)).find(|to| put(to, &new).is_ok());
        self.path = Some(to.ok_or_else(|| anyhow::anyhow!("nowhere to put it"))?);
        self.seen = sum(&new);
        Ok(())
    }
}
