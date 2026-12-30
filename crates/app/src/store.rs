//! Keeps the document on this computer, by itself.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iceoff_doc::Block;
use serde::{Deserialize, Serialize};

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

pub struct Store {
    path: PathBuf,
    /// A person named the file, so a new one begins empty.
    named: bool,
    /// The file is something else, or cannot be read. It is not ours to write over.
    closed: bool,
}

impl Store {
    /// The file that was named, or else the one document iceoff keeps for now.
    pub fn new(named: Option<PathBuf>) -> Self {
        Self {
            closed: false,
            named: named.is_some(),
            path: named.unwrap_or_else(|| dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("document.iceoff")),
        }
    }

    pub fn read(&mut self) -> Vec<Block> {
        let read = match fs::read(&self.path) {
            Ok(file) => serde_json::from_slice::<Read>(&file).ok(),
            Err(e) if e.kind() == ErrorKind::NotFound => return self.first(),
            Err(_) => None,
        };
        if let Some(read) = read {
            return read.blocks.into_iter().filter_map(Block::mended).collect();
        }
        // Our own file, damaged: it is kept under another name, and a new one takes its place.
        self.closed = self.named || fs::rename(&self.path, self.path.with_extension("damaged")).is_err();
        self.first()
    }

    fn first(&self) -> Vec<Block> {
        if self.named { vec![] } else { crate::sample::blocks() }
    }

    /// Written beside the old file and only then put in its place, so that a computer that stops halfway loses nothing.
    pub fn write(&self, blocks: &[Arc<Block>]) -> anyhow::Result<()> {
        anyhow::ensure!(!self.closed, "this file is not one of iceoff's");
        if let Some(folder) = self.path.parent().filter(|p| *p != Path::new("")) {
            fs::create_dir_all(folder)?;
        }
        let beside = self.path.with_extension("iceoff.new");
        let mut file = fs::File::create(&beside)?;
        file.write_all(&serde_json::to_vec(&Written { blocks, iceoff: 1 })?)?;
        file.sync_all()?;
        fs::rename(&beside, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_doc::{Editor, Role, Table};

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("iceoff-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn what_is_written_is_read_again() {
        let path = folder("again").join("deep").join("letter.iceoff");
        let blocks = [crate::sample::blocks(), vec![Block::Table(Table::new(2, 2)), Block::para(Role::Quote, "冰")]].concat();
        let mut store = Store::new(Some(path));
        assert!(store.read().is_empty());
        store.write(Editor::new(blocks.clone()).blocks()).unwrap();
        assert_eq!(store.read(), blocks);
    }

    #[test]
    fn a_file_that_is_not_ours_is_never_written_over() {
        let path = folder("other").join("notes.txt");
        fs::write(&path, "my notes").unwrap();
        let mut store = Store::new(Some(path.clone()));
        assert!(store.read().is_empty());
        assert!(store.write(&[]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "my notes");
    }
}
