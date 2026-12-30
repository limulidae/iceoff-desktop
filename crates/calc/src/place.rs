//! Where a cell is, and how people write it.

use std::fmt;

use serde::{Deserialize, Serialize};

pub const ROWS: u32 = 1 << 20;
pub const COLUMNS: u32 = 1 << 14;

/// A cell of one sheet. Counted from zero.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct At {
    pub row: u32,
    pub column: u32,
}

impl At {
    pub fn new(row: u32, column: u32) -> Self {
        Self { column, row }
    }
}

/// `C7`.
impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", letters(self.column), self.row + 1)
    }
}

/// A column by its letters: A, B … Z, AA …
pub fn letters(column: u32) -> String {
    let (mut n, mut all) = (column + 1, vec![]);
    while n > 0 {
        all.push(b'A' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    all.iter().rev().map(|b| *b as char).collect()
}

pub fn column_of(letters: &str) -> Option<u32> {
    if letters.is_empty() || letters.len() > 3 || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let n = letters.bytes().fold(0, |n, b| n * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1);
    (n <= COLUMNS).then(|| n - 1)
}

/// `C7`, or nothing.
pub fn at(text: &str) -> Option<At> {
    let cut = text.bytes().position(|b| b.is_ascii_digit())?;
    let row: u32 = text[cut..].parse().ok().filter(|r| (1..=ROWS).contains(r))?;
    Some(At { column: column_of(&text[..cut])?, row: row - 1 })
}

/// From one cell to another, both in it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct Area {
    pub from: At,
    pub to: At,
}

impl From<At> for Area {
    fn from(at: At) -> Self {
        Self { from: at, to: at }
    }
}

impl Area {
    /// Between two cells, whichever way round they are.
    pub fn new(a: At, b: At) -> Self {
        let from = At::new(a.row.min(b.row), a.column.min(b.column));
        Self { from, to: At::new(a.row.max(b.row), a.column.max(b.column)) }
    }

    pub fn has(&self, at: At) -> bool {
        (self.from.row..=self.to.row).contains(&at.row) && (self.from.column..=self.to.column).contains(&at.column)
    }

    pub fn meets(&self, other: &Area) -> bool {
        self.from.row <= other.to.row && other.from.row <= self.to.row && self.from.column <= other.to.column && other.from.column <= self.to.column
    }

    pub fn rows(&self) -> u32 {
        self.to.row - self.from.row + 1
    }

    pub fn columns(&self) -> u32 {
        self.to.column - self.from.column + 1
    }

    pub fn is_one(&self) -> bool {
        self.from == self.to
    }

    pub fn cells(self) -> impl Iterator<Item = At> {
        (self.from.row..=self.to.row).flat_map(move |r| (self.from.column..=self.to.column).map(move |c| At::new(r, c)))
    }

    /// As much of it as is in the other.
    pub fn within(&self, other: &Area) -> Option<Area> {
        self.meets(other).then(|| Area {
            from: At::new(self.from.row.max(other.from.row), self.from.column.max(other.from.column)),
            to: At::new(self.to.row.min(other.to.row), self.to.column.min(other.to.column)),
        })
    }

    /// What is left of it without the other, in up to four pieces.
    pub fn without(self, other: &Area) -> Vec<Area> {
        let Some(o) = self.within(other) else { return vec![self] };
        let mut made = vec![];
        if o.from.row > self.from.row {
            made.push(Area { from: self.from, to: At::new(o.from.row - 1, self.to.column) });
        }
        if o.from.column > self.from.column {
            made.push(Area { from: At::new(o.from.row, self.from.column), to: At::new(o.to.row, o.from.column - 1) });
        }
        if o.to.column < self.to.column {
            made.push(Area { from: At::new(o.from.row, o.to.column + 1), to: At::new(o.to.row, self.to.column) });
        }
        if o.to.row < self.to.row {
            made.push(Area { from: At::new(o.to.row + 1, self.from.column), to: self.to });
        }
        made
    }

    pub fn with(&self, other: &Area) -> Area {
        Area {
            from: At::new(self.from.row.min(other.from.row), self.from.column.min(other.from.column)),
            to: At::new(self.to.row.max(other.to.row), self.to.column.max(other.to.column)),
        }
    }
}

/// `A1:B3`, `A:B` for whole columns, `2:3` for whole rows.
impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_one() {
            self.from.fmt(f)
        } else if self.from.row == 0 && self.to.row == ROWS - 1 {
            write!(f, "{}:{}", letters(self.from.column), letters(self.to.column))
        } else if self.from.column == 0 && self.to.column == COLUMNS - 1 {
            write!(f, "{}:{}", self.from.row + 1, self.to.row + 1)
        } else {
            write!(f, "{}:{}", self.from, self.to)
        }
    }
}

/// `A1:B3` or `C7`, or nothing.
pub fn area(text: &str) -> Option<Area> {
    let Some((a, b)) = text.split_once(':') else { return at(text).map(Into::into) };
    if let (Some(a), Some(b)) = (column_of(a), column_of(b)) {
        return Some(Area::new(At::new(0, a), At::new(ROWS - 1, b)));
    }
    if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
        let is_row = |r: u32| (1..=ROWS).contains(&r);
        return (is_row(a) && is_row(b)).then(|| Area::new(At::new(a - 1, 0), At::new(b - 1, COLUMNS - 1)));
    }
    Some(Area::new(at(a)?, at(b)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_read_and_written() {
        for (n, l) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA"), (16383, "XFD")] {
            assert_eq!(letters(n), l);
            assert_eq!(column_of(l), Some(n));
        }
        assert_eq!(column_of("XFE"), None);
        for t in ["A1", "XFD1048576", "B2:D9", "A:C", "3:3"] {
            assert_eq!(area(t).unwrap().to_string(), t);
        }
        for t in ["A0", "A1048577", "1A", "合計", "A1:"] {
            assert_eq!(area(t), None);
        }
    }
}
