//! Which formulas look at which cells.
//!
//! A formula may look at one cell or at a million. Every column of what it looks at is cut into blocks of 1, 2, 4, 8 … rows, as few as will
//! do, so whoever looks at a cell is found by asking for its twenty-one blocks, however many formulas there are.

use std::collections::{HashMap, HashSet};

use crate::book::Id;
use crate::place::{Area, At};

const LEVELS: u32 = 21;
/// Wider than this, columns are not gone through one by one.
const WIDE: u32 = 48;

type Block = (u32, u32, u32, u32);

#[derive(Clone, Debug, Default)]
pub struct Ties {
    looks: HashMap<Id, Vec<(u32, Area)>>,
    looked: HashMap<Block, Vec<Id>>,
    wide: Vec<(u32, Area, Id)>,
    /// Those to be reckoned again each time.
    pub restless: HashSet<Id>,
}

fn blocks(sheet: u32, area: Area, mut hear: impl FnMut(Block)) {
    let (mut low, end) = (area.from.row, area.to.row + 1);
    while low < end {
        // The largest block that begins here and does not go beyond the end.
        let level = low.trailing_zeros().min((end - low).ilog2()).min(LEVELS - 1);
        for column in area.from.column..=area.to.column {
            hear((sheet, column, level, low >> level));
        }
        low += 1 << level;
    }
}

impl Ties {
    pub fn tie(&mut self, id: Id, looks: Vec<(u32, Area)>) {
        self.untie(id);
        for (sheet, area) in &looks {
            if area.columns() > WIDE {
                self.wide.push((*sheet, *area, id));
            } else {
                blocks(*sheet, *area, |b| self.looked.entry(b).or_default().push(id));
            }
        }
        if !looks.is_empty() {
            self.looks.insert(id, looks);
        }
    }

    pub fn untie(&mut self, id: Id) {
        self.restless.remove(&id);
        for (sheet, area) in self.looks.remove(&id).unwrap_or_default() {
            if area.columns() > WIDE {
                self.wide.retain(|(_, _, i)| *i != id);
                continue;
            }
            blocks(sheet, area, |b| {
                if let Some(all) = self.looked.get_mut(&b) {
                    if let Some(i) = all.iter().position(|i| *i == id) {
                        all.swap_remove(i);
                    }
                    if all.is_empty() {
                        self.looked.remove(&b);
                    }
                }
            });
        }
    }

    /// Hears of every formula that looks at a cell, as often as it does.
    pub fn lookers(&self, (sheet, at): Id, mut hear: impl FnMut(Id)) {
        for level in 0..LEVELS {
            if let Some(all) = self.looked.get(&(sheet, at.column, level, at.row >> level)) {
                all.iter().for_each(|i| hear(*i));
            }
        }
        self.wide.iter().filter(|(s, a, _)| *s == sheet && a.has(at)).for_each(|(_, _, i)| hear(*i));
    }
}

/// Everything beside the first cell of an area.
pub fn rest_of(area: Area) -> Vec<Area> {
    let mut all = vec![];
    if area.columns() > 1 {
        all.push(Area { from: At::new(area.from.row, area.from.column + 1), to: At::new(area.from.row, area.to.column) });
    }
    if area.rows() > 1 {
        all.push(Area { from: At::new(area.from.row + 1, area.from.column), to: area.to });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::area;

    #[test]
    fn whoever_looks_is_found() {
        let mut t = Ties::default();
        let id = |c| (0, At::new(0, c));
        t.tie(id(10), vec![(0, area("A1:B7").unwrap()), (0, area("A3").unwrap())]);
        t.tie(id(11), vec![(0, area("A:A").unwrap())]);
        t.tie(id(12), vec![(0, area("3:3").unwrap())]);
        let who = |t: &Ties, at: &str| {
            let mut all = vec![];
            t.lookers((0, crate::place::at(at).unwrap()), |i| all.push(i.1.column));
            all.sort_unstable();
            all
        };
        assert_eq!(who(&t, "A3"), [10, 10, 11, 12]);
        assert_eq!(who(&t, "A8"), [11]);
        assert_eq!(who(&t, "B7"), [10]);
        assert_eq!(who(&t, "A1048576"), [11]);
        assert_eq!(who(&t, "XFD3"), [12]);
        for c in 10..13 {
            t.untie(id(c));
        }
        assert!(t.looked.is_empty() && t.wide.is_empty() && t.looks.is_empty());
    }
}
