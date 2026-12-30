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

impl Table {
    /// The same kind of cell with nothing in it.
    fn like(c: &Arc<Cell>) -> Arc<Cell> {
        let first = c.body.paras.first();
        let look = first.map(|p| p.look_at(0)).unwrap_or_default();
        let para = crate::words::Para {
            end: Arc::new(Look { link: None, ..(*look).clone() }),
            set: first.map(|p| p.set.clone()).unwrap_or_default(),
            ..crate::words::Para::default()
        };
        let body = Body { raw: None, ..Body::new(vec![para], c.body.room.clone(), c.body.base.clone()) };
        Arc::new(Cell { body, edges: c.edges.clone(), fill: c.fill.clone(), over: (1, 1), raw: None, under: false })
    }

    /// The cell that goes over a place.
    fn origin(&mut self, (row, column): (usize, usize)) -> &mut Cell {
        Arc::make_mut(&mut self.rows[row].cells[column])
    }

    /// A row like the one before it. Cells that go over the place get larger.
    pub fn add_row(&mut self, at: usize) {
        let at = at.min(self.rows.len());
        let like = at.saturating_sub(1);
        let Some(row) = self.rows.get(like) else { return };
        let mut cells: Vec<Arc<Cell>> = row.cells.iter().map(Self::like).collect();
        let high = row.high;
        for (k, new) in cells.iter_mut().enumerate() {
            let is_inside = at > 0 && at < self.rows.len();
            let above = self.seen(like, k);
            if is_inside && above == self.seen(at, k) {
                Arc::make_mut(new).under = true;
                if above.1 == k {
                    self.origin(above).over.1 += 1;
                }
            }
        }
        self.rows.insert(at, Row { cells, high, raw: None });
    }

    pub fn add_column(&mut self, at: usize) {
        let at = at.min(self.columns.len());
        let like = at.saturating_sub(1);
        let Some(wide) = self.columns.get(like).copied() else { return };
        let mut grown = vec![];
        let mut new = vec![];
        for r in 0..self.rows.len() {
            let is_inside = at > 0 && at < self.columns.len();
            let left = self.seen(r, like);
            let mut c = self.rows[r].cells.get(like).map(Self::like).unwrap_or_default();
            if is_inside && left == self.seen(r, at) {
                Arc::make_mut(&mut c).under = true;
                if left.0 == r {
                    grown.push(left);
                }
            }
            new.push(c);
        }
        grown.into_iter().for_each(|o| self.origin(o).over.0 += 1);
        for (r, c) in self.rows.iter_mut().zip(new) {
            let at = at.min(r.cells.len());
            r.cells.insert(at, c);
        }
        self.columns.insert(at, wide);
    }

    pub fn remove_row(&mut self, at: usize) {
        if at >= self.rows.len() || self.rows.len() == 1 {
            return;
        }
        for k in 0..self.rows[at].cells.len() {
            let from = self.seen(at, k);
            if from.1 != k {
                continue;
            }
            if from.0 < at {
                self.origin(from).over.1 -= 1;
            } else if self.rows[at].cells[k].over.1 > 1 && at + 1 < self.rows.len() {
                // What was in it goes on in the next row.
                let mut c = (*self.rows[at].cells[k]).clone();
                c.over.1 -= 1;
                self.rows[at + 1].cells[k] = Arc::new(c);
            }
        }
        self.rows.remove(at);
    }

    pub fn remove_column(&mut self, at: usize) {
        if at >= self.columns.len() || self.columns.len() == 1 {
            return;
        }
        for r in 0..self.rows.len() {
            if at >= self.rows[r].cells.len() {
                continue;
            }
            let from = self.seen(r, at);
            if from.0 == r && from.1 < at {
                self.origin(from).over.0 -= 1;
            } else if from == (r, at) && self.rows[r].cells[at].over.0 > 1 && at + 1 < self.rows[r].cells.len() {
                let mut c = (*self.rows[r].cells[at]).clone();
                c.over.0 -= 1;
                self.rows[r].cells[at + 1] = Arc::new(c);
            }
        }
        for r in &mut self.rows {
            if at < r.cells.len() {
                r.cells.remove(at);
            }
        }
        self.columns.remove(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: usize, columns: usize) -> Table {
        let cell = || Arc::new(Cell { body: Body::new(vec![], crate::Room::default(), Arc::default()), over: (1, 1), ..Cell::default() });
        let row = || Row { cells: (0..columns).map(|_| cell()).collect(), high: 20., raw: None };
        Table { columns: vec![50.; columns], rows: (0..rows).map(|_| row()).collect(), ..Table::default() }
    }

    /// One that goes over two rows and two columns, from the second of each.
    fn merged() -> Table {
        let mut t = table(4, 4);
        t.origin((1, 1)).over = (2, 2);
        for at in [(1, 2), (2, 1), (2, 2)] {
            t.origin(at).under = true;
        }
        t
    }

    fn whole(t: &Table) -> bool {
        // Each place belongs to one cell, and each cell has all of its places.
        let mut n = 0;
        for r in 0..t.rows.len() {
            for c in 0..t.columns.len() {
                let (a, b) = t.seen(r, c);
                let o = &t.rows[a].cells[b];
                n += usize::from((a, b) == (r, c)) * usize::from(o.over.0) * usize::from(o.over.1);
                if t.rows[r].cells[c].under == ((a, b) == (r, c)) {
                    return false;
                }
            }
        }
        n == t.rows.len() * t.columns.len() && t.rows.iter().all(|r| r.cells.len() == t.columns.len())
    }

    #[test]
    fn rows_and_columns_come_and_go_around_cells_that_go_over_several() {
        for at in 0..=4 {
            let (mut a, mut b) = (merged(), merged());
            a.add_row(at);
            b.add_column(at);
            assert!(whole(&a) && whole(&b), "{at}");
            assert_eq!((a.rows.len(), b.columns.len()), (5, 5));
        }
        for at in 0..4 {
            let (mut a, mut b) = (merged(), merged());
            a.remove_row(at);
            b.remove_column(at);
            assert!(whole(&a) && whole(&b), "{at}");
        }
        let mut t = merged();
        t.add_row(2);
        assert_eq!(t.rows[1].cells[1].over, (2, 3), "it was put into the middle of it");
    }
}
