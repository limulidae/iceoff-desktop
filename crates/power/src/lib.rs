//! Opens PowerPoint files and writes them back with nothing lost.

mod colour;
mod empty;
mod figure;
mod read;
mod say;
mod store;
mod styles;
#[cfg(test)]
mod tests;
mod theme;
mod words;
mod write;

pub use empty::{Names, SIZE};
use iceoff_office::package::Package;
use iceoff_slides::{Deck, TableLook};

/// A file that was opened, and what is needed to write it again.
pub struct Power {
    package: Package,
    part: String,
    /// How it was read.
    was: Deck,
}

/// One of the looks for tables that everybody has, by its name in files.
pub fn table_look(id: &str) -> Option<std::sync::Arc<TableLook>> {
    styles::known(&id.to_uppercase())
}

impl Power {
    pub fn open(file: Vec<u8>) -> anyhow::Result<(Self, Deck)> {
        let package = Package::new(file)?;
        let read = read::Reader::read(&package)?;
        Ok((Self { package, part: read.part, was: read.deck.clone() }, read.deck))
    }

    /// A new one without any page. Its Chinese letters are of a typeface that those have who will open it.
    pub fn fresh(han: &str, language: &str, names: &Names) -> anyhow::Result<(Self, Deck)> {
        Self::open(empty::file(han, language, names)?)
    }

    pub fn file(&self) -> &[u8] {
        self.package.file()
    }

    pub fn part(&self) -> &str {
        &self.part
    }
}
