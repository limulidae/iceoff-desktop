//! Where the caret is, and what is selected.

use std::ops::Range;
use std::sync::Arc;

use crate::block::Block;

/// A place between two letters. Places are in the order they are read in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub block: usize,
    /// Which words of the block: a table's cell, 0 elsewhere.
    pub slot: usize,
    /// In bytes, always between two letters as a person counts them.
    pub at: usize,
}

impl Place {
    pub fn new(block: usize, slot: usize, at: usize) -> Self {
        Self { at, block, slot }
    }

    pub fn same_words(self, other: Place) -> bool {
        (self.block, self.slot) == (other.block, other.slot)
    }
}

/// From where the person began to where they are now. Both the same: only a caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Place,
    pub head: Place,
}

impl Selection {
    pub fn caret(at: Place) -> Self {
        Self { anchor: at, head: at }
    }

    pub fn is_caret(self) -> bool {
        self.anchor == self.head
    }

    pub fn ends(self) -> (Place, Place) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }
}

/// What a selection takes in. From one cell to another it is the cells between; from a table to somewhere outside it is the whole table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Extent {
    /// Letters of one line of words.
    Words { block: usize, slot: usize, range: Range<usize> },
    /// Cells of one table: rows and columns.
    Cells { block: usize, rows: Range<usize>, columns: Range<usize> },
    /// From a place in one block to a place in a later one.
    Across { from: Place, to: Place },
}

impl Extent {
    pub fn of(blocks: &[Arc<Block>], selection: Selection) -> Self {
        let (mut from, mut to) = selection.ends();
        if from.same_words(to) {
            return Extent::Words { block: from.block, range: from.at..to.at, slot: from.slot };
        }
        if from.block == to.block
            && let Some(table) = blocks[from.block].as_table()
        {
            let columns = table.columns();
            let (a, b) = ((from.slot / columns, from.slot % columns), (to.slot / columns, to.slot % columns));
            return Extent::Cells { block: from.block, columns: a.1.min(b.1)..a.1.max(b.1) + 1, rows: a.0.min(b.0)..a.0.max(b.0) + 1 };
        }
        if blocks[from.block].as_table().is_some() {
            from = Place::new(from.block, 0, 0);
        }
        if let Some(table) = blocks[to.block].as_table() {
            let last = table.cells() - 1;
            to = Place::new(to.block, last, table.cell(last).len());
        }
        Extent::Across { from, to }
    }

    /// The part of one line of words that is taken in, if any is.
    pub fn within(&self, blocks: &[Arc<Block>], block: usize, slot: usize) -> Option<Range<usize>> {
        match self {
            Extent::Words { block: b, range, slot: s } => ((*b, *s) == (block, slot)).then(|| range.clone()),
            Extent::Cells { block: b, columns, rows } => {
                let table = blocks[block].as_table().filter(|_| *b == block)?;
                let (r, c) = (slot / table.columns(), slot % table.columns());
                (rows.contains(&r) && columns.contains(&c)).then(|| 0..table.cell(slot).len())
            }
            Extent::Across { from, to } => {
                if block < from.block || block > to.block {
                    return None;
                }
                let len = blocks[block].words(slot).len();
                let start = if block == from.block && blocks[block].as_table().is_none() { from.at } else { 0 };
                let end = if block == to.block && blocks[block].as_table().is_none() { to.at } else { len };
                Some(start..end)
            }
        }
    }
}
