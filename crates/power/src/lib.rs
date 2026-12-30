//! Opens PowerPoint files and writes them back with nothing lost.

mod colour;
mod empty;
mod figure;
mod read;
mod say;
mod shown;
mod store;
mod styles;
#[cfg(test)]
mod tests;
mod theme;
mod words;
mod write;

pub use empty::{LOOKS, Look, Names, SIZE};
use std::sync::Arc;

use iceoff_office::package::Package;
use iceoff_slides::{Deck, Layout, Role, TableLook};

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

/// Its look, if a presentation is dressed by iceoff.
pub fn look(deck: &Deck) -> Option<&'static Look> {
    let name = &*deck.layouts.first()?.theme.name;
    LOOKS.iter().find(|l| l.name == name).filter(|_| deck.layouts.len() == 3 && deck.layouts.iter().all(|l| &*l.theme.name == name))
}

/// What a file needs so that a presentation of iceoff's own is dressed like this.
fn clothes(deck: &Deck, look: &Look) -> Option<Vec<(&'static str, String)>> {
    crate::look(deck).filter(|_| deck.size == SIZE)?;
    let [first, own, blank] = deck.layouts.as_slice() else { return None };
    let under = first.places.iter().find(|p| p.holder.is_some_and(|h| h.role == Role::Subtitle))?.body()?.text();
    let names = Names { blank: &blank.name, subtitle: &under, title: &first.name, words: &own.name };
    Some(empty::parts(look, &first.theme.fonts[0].1, "", &names))
}

/// The kinds of pages in another look.
pub fn dressed(deck: &Deck, look: &Look) -> Option<Vec<Arc<Layout>>> {
    let file = iceoff_office::package::made(&clothes(deck, look)?).ok()?;
    Some(Power::open(file).ok()?.1.layouts)
}

impl Power {
    pub fn open(file: Vec<u8>) -> anyhow::Result<(Self, Deck)> {
        let package = Package::new(file)?;
        let read = read::Reader::read(&package)?;
        Ok((Self { package, part: read.part, was: read.deck.clone() }, read.deck))
    }

    /// A new one without any page. Its Chinese letters are of a typeface that those have who will open it.
    pub fn fresh(han: &str, language: &str, names: &Names) -> anyhow::Result<(Self, Deck)> {
        Self::open(empty::file(&LOOKS[0], han, language, names)?)
    }

    pub fn file(&self) -> &[u8] {
        self.package.file()
    }

    pub fn part(&self) -> &str {
        &self.part
    }
}
