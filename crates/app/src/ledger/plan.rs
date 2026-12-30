//! Where each row and column of a sheet is, in the sheet's own steps, which are the points of a screen at its usual size.

use iceoff_calc::{Area, At, COLUMNS, ROWS, Sheet};

/// How many points of a screen there are in one of print.
pub const POINT: f32 = 96. / 72.;

pub struct Plan {
    /// Where each column begins, and where the last ends.
    columns: Vec<f64>,
    row: f64,
    /// Rows that are not as high as the others: which, how high, and by how much all until its end are higher than usual.
    odd: Vec<(u32, f64, f64)>,
}

/// The width of a column in points, from how many digits it holds.
pub fn wide(digits: f32, digit: f32) -> f32 {
    ((256. * digits + (128. / digit).trunc()) / 256. * digit).trunc()
}

/// And back, as Excel writes it.
pub fn digits(wide: f32, digit: f32) -> f32 {
    (wide / digit * 256.).trunc() / 256.
}

impl Plan {
    pub fn of(s: &Sheet, digit: f32) -> Self {
        // Without a word on it, eight digits and a little, up to the next eight points.
        let usual = s.column_width.map_or_else(|| ((8. * digit + 5.) / 8.).ceil() * 8., |w| wide(w, digit));
        let mut columns = Vec::with_capacity(COLUMNS as usize + 1);
        let mut x = 0.;
        let mut runs = s.columns.iter().peekable();
        for c in 0..COLUMNS {
            columns.push(x);
            while runs.peek().is_some_and(|r| r.to < c) {
                runs.next();
            }
            let run = runs.peek().filter(|r| r.from <= c);
            x += match run {
                Some(r) if r.hidden => 0.,
                Some(r) => f64::from(r.width.map_or(usual, |w| wide(w, digit))),
                None => f64::from(usual),
            };
        }
        columns.push(x);
        let row = f64::from((s.row_height.unwrap_or(15.) * POINT).round());
        let (mut odd, mut more) = (vec![], 0.);
        for (r, one) in &s.rows {
            let high = match () {
                () if one.hidden || one.filtered => 0.,
                () => one.height.or(one.tall).map_or(row, |h| f64::from((h * POINT).round())),
            };
            if high != row {
                more += high - row;
                odd.push((*r, high, more));
            }
        }
        Self { columns, odd, row }
    }

    pub fn left(&self, column: u32) -> f64 {
        self.columns[(column as usize).min(self.columns.len() - 1)]
    }

    pub fn wide(&self, column: u32) -> f64 {
        self.left(column + 1) - self.left(column)
    }

    pub fn top(&self, row: u32) -> f64 {
        let before = self.odd.partition_point(|o| o.0 < row);
        f64::from(row) * self.row + before.checked_sub(1).map_or(0., |i| self.odd[i].2)
    }

    pub fn high(&self, row: u32) -> f64 {
        self.odd.binary_search_by_key(&row, |o| o.0).map_or(self.row, |i| self.odd[i].1)
    }

    pub fn column_at(&self, x: f64) -> u32 {
        (self.columns.partition_point(|c| *c <= x).max(1) as u32 - 1).min(COLUMNS - 1)
    }

    pub fn row_at(&self, y: f64) -> u32 {
        // Between two odd rows all are alike.
        let i = self.odd.partition_point(|(r, _, more)| f64::from(*r + 1) * self.row + more <= y);
        let more = i.checked_sub(1).map_or(0., |i| self.odd[i].2);
        let plain = ((y - more) / self.row.max(1.)).floor().max(0.) as u32;
        // The odd one that comes next may be where it is.
        let row = self.odd.get(i).map_or(plain, |o| plain.min(o.0));
        row.min(ROWS - 1)
    }

    /// Left, top, width, height.
    pub fn area(&self, a: Area) -> (f64, f64, f64, f64) {
        let (x, y) = (self.left(a.from.column), self.top(a.from.row));
        (x, y, self.left(a.to.column + 1) - x, self.top(a.to.row) + self.high(a.to.row) - y)
    }

    pub fn at(&self, x: f64, y: f64) -> At {
        At::new(self.row_at(y.max(0.)), self.column_at(x.max(0.)))
    }

    /// The next row or column in sight from one on, which may be itself.
    pub fn seen(&self, n: u32, rows: bool, back: bool) -> u32 {
        let most = if rows { ROWS } else { COLUMNS } - 1;
        let is = |n: u32| if rows { self.high(n) > 0. } else { self.wide(n) > 0. };
        let mut at = n;
        while !is(at) {
            if back && at == 0 || !back && at == most {
                return n;
            }
            at = if back { at - 1 } else { at + 1 };
        }
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_calc::Book;

    #[test]
    fn rows_and_columns_are_found_where_they_are() {
        let mut b = Book::new("a");
        b.sheet_mut(0).unwrap().row_height = Some(15.);
        b.sheet_mut(0).unwrap().row_mut(2).height = Some(30.);
        b.sheet_mut(0).unwrap().row_mut(4).hidden = true;
        b.sheet_mut(0).unwrap().set_width(1, 2, Some(20.));
        let p = Plan::of(b.sheet(0).unwrap(), 7.);
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|r| p.top(r)), [0., 20., 40., 80., 100., 100., 120.]);
        assert_eq!([0., 19., 20., 45., 79., 80., 99., 100., 125.].map(|y| p.row_at(y)), [0, 0, 1, 2, 2, 3, 3, 5, 6]);
        assert_eq!((p.left(1), p.wide(1), p.column_at(70.), p.column_at(64. + 141.)), (64., 140., 1, 2));
        assert_eq!((p.seen(4, true, false), p.seen(4, true, true)), (5, 3));
        for r in [0, 3, 5, 700, ROWS - 1] {
            assert_eq!(p.row_at(p.top(r)), r);
        }
    }
}
