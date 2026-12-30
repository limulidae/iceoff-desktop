//! Tables: their cells, and what a table's style makes of each.

use std::sync::Arc;

use crate::colour::Colour;
use crate::paint::{Fill, Line};
use crate::words::{Anchor, Body, Look};

/// What a style says of some of the cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zone {
    pub fill: Option<Fill>,
    pub ink: Option<Colour>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// Left, right, top, bottom, between the rows, and between the columns.
    pub edges: [Option<Line>; 6],
}

/// The style of a table: for all of it, rows and columns in turns, the first and last ones, and the corners.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableLook {
    pub ground: Option<Fill>,
    pub whole: Zone,
    pub rows: [Zone; 2],
    pub columns: [Zone; 2],
    pub first_row: Zone,
    pub last_row: Zone,
    pub first_column: Zone,
    pub last_column: Zone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "that is what they are")]
pub struct Flags {
    pub first_row: bool,
    pub last_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub rows: bool,
    pub columns: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub body: Body,
    pub fill: Option<Fill>,
    /// Left, right, top, bottom.
    pub edges: [Option<Line>; 4],
    /// Over how many columns and rows it goes.
    pub over: (u16, u16),
    /// Another one goes over it.
    pub under: bool,
    pub raw: Option<Arc<str>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub high: f32,
    pub cells: Vec<Arc<Cell>>,
    pub raw: Option<Arc<str>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<f32>,
    pub rows: Vec<Row>,
    pub flags: Flags,
    pub look: Option<Arc<TableLook>>,
    /// By what name a file knows that look.
    pub style: Option<Arc<str>>,
}

impl Table {
    /// What the style says of a cell, from the weakest to the strongest.
    fn zones(&self, row: usize, column: usize) -> Vec<&Zone> {
        let Some(l) = &self.look else { return vec![] };
        let f = self.flags;
        let (last_row, last_column) = (self.rows.len().saturating_sub(1), self.columns.len().saturating_sub(1));
        let mut made = vec![&l.whole];
        let head = f.first_row && row == 0;
        let foot = f.last_row && row == last_row;
        if f.columns && !(f.first_column && column == 0) && !(f.last_column && column == last_column) {
            made.push(&l.columns[(column + usize::from(f.first_column)) % 2]);
        }
        if f.rows && !head && !foot {
            made.push(&l.rows[(row + usize::from(f.first_row)) % 2]);
        }
        if f.last_column && column == last_column {
            made.push(&l.last_column);
        }
        if f.first_column && column == 0 {
            made.push(&l.first_column);
        }
        if foot {
            made.push(&l.last_row);
        }
        if head {
            made.push(&l.first_row);
        }
        made
    }

    pub fn fill(&self, row: usize, column: usize) -> Option<&Fill> {
        let own = self.rows.get(row)?.cells.get(column)?.fill.as_ref();
        own.or_else(|| self.zones(row, column).into_iter().rev().find_map(|z| z.fill.as_ref())).filter(|f| **f != Fill::None)
    }

    /// How the style writes a cell's words.
    pub fn letters(&self, row: usize, column: usize) -> Look {
        let mut made = Look::default();
        for z in self.zones(row, column) {
            made = Look { bold: z.bold.or(made.bold), ink: z.ink.clone().map(Fill::Solid).or(made.ink), italic: z.italic.or(made.italic), ..made };
        }
        made
    }

    /// The line on one side of a cell: left, right, top, bottom.
    pub fn edge(&self, row: usize, column: usize, side: usize) -> Option<&Line> {
        let own = |r: usize, c: usize, s: usize| self.rows.get(r)?.cells.get(c)?.edges[s].as_ref();
        // Two cells share it; the one that says something is heard.
        let other = match side {
            0 => column.checked_sub(1).and_then(|c| own(row, c, 1)),
            1 => own(row, column + 1, 0),
            2 => row.checked_sub(1).and_then(|r| own(r, column, 3)),
            _ => own(row + 1, column, 2),
        };
        if let Some(l) = own(row, column, side).or(other) {
            return Some(l).filter(|l| l.is_seen());
        }
        let outer = match side {
            0 => column == 0,
            1 => column + 1 == self.columns.len(),
            2 => row == 0,
            _ => row + 1 == self.rows.len(),
        };
        let f = self.flags;
        let mut found = None;
        let l = self.look.as_deref()?;
        for z in self.zones(row, column) {
            // The whole table has its outer lines at its edges; a row has them on both sides of itself.
            let whole = std::ptr::eq(z, &raw const l.whole);
            let is_row = [&l.first_row, &l.last_row, &l.rows[0], &l.rows[1]].iter().any(|o| std::ptr::eq(z, *o));
            let is_column = [&l.first_column, &l.last_column, &l.columns[0], &l.columns[1]].iter().any(|o| std::ptr::eq(z, *o));
            let at_end = outer || is_row && side >= 2 || is_column && side < 2;
            let line = if at_end { &z.edges[side] } else { &z.edges[if side < 2 { 5 } else { 4 }] };
            if line.is_some() && (whole || is_row || is_column) {
                found = line.as_ref();
            }
        }
        // What the row below the first says of its upper edge gives way to what the first says of its lower one.
        if side == 2 && row == 1 && f.first_row && l.first_row.edges[3].is_some() {
            found = l.first_row.edges[3].as_ref();
        }
        if side == 3 && f.last_row && row + 2 == self.rows.len() && l.last_row.edges[2].is_some() {
            found = l.last_row.edges[2].as_ref();
        }
        found.filter(|l| l.is_seen())
    }

    /// The cell that is seen at some place.
    pub fn seen(&self, row: usize, column: usize) -> (usize, usize) {
        if !self.rows.get(row).and_then(|r| r.cells.get(column)).is_some_and(|c| c.under) {
            return (row, column);
        }
        for r in (0..=row).rev() {
            for c in (0..=column).rev() {
                let Some(cell) = self.rows[r].cells.get(c) else { continue };
                if !cell.under && r + usize::from(cell.over.1.max(1)) > row && c + usize::from(cell.over.0.max(1)) > column {
                    return (r, c);
                }
            }
        }
        (row, column)
    }

    pub fn is_same_shape(&self, o: &Self) -> bool {
        self.columns.len() == o.columns.len() && self.rows.len() == o.rows.len()
    }
}

impl Cell {
    pub fn anchor(&self) -> Anchor {
        self.body.room.anchor
    }
}
