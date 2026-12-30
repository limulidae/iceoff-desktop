//! Opens PowerPoint files and writes them back with nothing lost.

mod colour;
mod figure;
mod read;
mod styles;
mod theme;
mod words;

use iceoff_office::package::Package;
use iceoff_slides::Deck;

/// A file that was opened, and what is needed to write it again.
pub struct Power {
    package: Package,
    part: String,
}

impl Power {
    pub fn open(file: Vec<u8>) -> anyhow::Result<(Self, Deck)> {
        let package = Package::new(file)?;
        let read = read::Reader::read(&package)?;
        Ok((Self { package, part: read.part }, read.deck))
    }

    pub fn file(&self) -> &[u8] {
        self.package.file()
    }

    pub fn part(&self) -> &str {
        &self.part
    }
}
