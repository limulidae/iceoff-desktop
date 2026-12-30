//! Keeps the document on this computer, by itself.

use std::fs;
use std::io::Write;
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
}

impl Store {
    /// The file that was named, or else the one document iceoff keeps for now.
    pub fn new(named: Option<PathBuf>) -> Self {
        Self { path: named.unwrap_or_else(|| dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("document.iceoff")) }
    }

    pub fn read(&self) -> Vec<Block> {
        let Ok(file) = fs::read(&self.path) else { return crate::sample::blocks() };
        match serde_json::from_slice::<Read>(&file) {
            Ok(read) => read.blocks.into_iter().filter_map(Block::mended).collect(),
            Err(_) => {
                // What cannot be read is never written over.
                let _ = fs::rename(&self.path, self.path.with_extension("iceoff.unreadable"));
                crate::sample::blocks()
            }
        }
    }

    /// Written beside the old file and only then put in its place, so that a computer that stops halfway loses nothing.
    pub fn write(&self, blocks: &[Arc<Block>]) -> anyhow::Result<()> {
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
