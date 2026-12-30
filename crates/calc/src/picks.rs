//! Cells that are chosen from a list rather than typed.

use std::sync::Arc;

use crate::book::{Book, Id, Sheet, What};
use crate::formula::{Expr, Formula};
use crate::place::{Area, At};
use crate::reckon::Reckon;
use crate::value::Value;

/// What may be in some cells.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub areas: Vec<Area>,
    pub list: List,
    /// Where the file has it, counted from the first.
    pub from: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum List {
    /// These words.
    Said(Vec<Arc<str>>),
    /// What is in other cells.
    Cells(Formula),
    /// Something of another kind, as a number between two. It stays in the file as it is.
    Other,
}

impl Pick {
    pub fn has(&self, at: At) -> bool {
        self.areas.iter().any(|a| a.has(at))
    }

    pub(crate) fn with(&mut self, other: impl Fn(&Formula) -> Option<Formula>) {
        if let List::Cells(f) = &mut self.list
            && let Some(new) = other(f)
        {
            *f = new;
        }
    }
}

impl Sheet {
    pub fn pick_at(&self, at: At) -> Option<&Pick> {
        self.picks.iter().find(|p| p.has(at))
    }
}

/// More than this nobody looks through.
const MOST: usize = 5000;

impl Book {
    /// What a cell may be chosen from, as each is typed.
    pub fn choices(&self, (sheet, at): Id) -> Option<Vec<Arc<str>>> {
        let p = self.sheet(sheet)?.pick_at(at)?;
        match &p.list {
            List::Said(all) => Some(all.clone()),
            List::Other => None,
            List::Cells(f) => {
                let row = p.areas.iter().map(|a| a.from.row).min().unwrap_or(0);
                let column = p.areas.iter().map(|a| a.from.column).min().unwrap_or(0);
                let f = f.moved(i64::from(at.row) - i64::from(row), i64::from(at.column) - i64::from(column));
                let mut made: Vec<Arc<str>> = vec![];
                let mut hear = |t: String| {
                    if !t.trim().is_empty() && !made.iter().any(|m| **m == *t) && made.len() < MOST {
                        made.push(t.into());
                    }
                };
                if let Expr::Place(n) = &f.expr {
                    // As they are seen there: a day is a day, and not a number.
                    let from = n.sheet.as_ref().map_or(Some(sheet), |s| self.sheet_by_name(s))?;
                    self.each_in(from, n.area, |at, v| {
                        let format = self.style_at((from, at)).format.as_ref().map(|f| crate::Format::read(f)).unwrap_or_default();
                        hear(format.show(v, 15).text.trim().to_owned());
                    });
                } else {
                    let grid = Reckon::new(self, (sheet, at), false).grid_of(&f.expr).ok()?;
                    grid.values.iter().filter(|v| !matches!(v, Value::Fault(_))).for_each(|v| hear(v.to_string()));
                }
                Some(made)
            }
        }
    }

    /// A cell with something in it that is none of what it is to be chosen from, and which of these may be meant.
    pub(crate) fn unlisted(&self, id: Id) -> Option<Option<Arc<str>>> {
        let Value::Text(t) = self.see(id) else { return None };
        let all = self.choices(id)?;
        if all.is_empty() || all.iter().any(|c| c.trim().to_lowercase() == t.trim().to_lowercase()) {
            return None;
        }
        let near = all.iter().map(|c| (crate::worry::far(t.trim(), c), c)).min_by_key(|c| c.0);
        Some(near.filter(|n| n.0 <= 2 && n.0 * 2 <= t.chars().count().max(2)).map(|n| n.1.clone()))
    }

    /// Lets some cells be chosen from these words, or no longer from any.
    pub fn set_pick(&mut self, sheet: u32, area: Area, list: Option<Vec<Arc<str>>>) {
        let Some(s) = self.sheet_mut(sheet) else { return };
        if let (Some(p), Some(list)) = (s.picks.iter_mut().find(|p| p.areas == [area] && p.list != List::Other), &list) {
            p.list = List::Said(list.clone());
            return;
        }
        for p in &mut s.picks {
            p.areas = std::mem::take(&mut p.areas).into_iter().flat_map(|a| a.without(&area)).collect();
        }
        s.picks.retain(|p| !p.areas.is_empty());
        if let Some(list) = list {
            s.picks.push(Pick { areas: vec![area], from: None, list: List::Said(list) });
        }
    }

    /// The marks and lists of a table go on in a row that somebody has begun under it.
    pub fn stretch(&mut self, (sheet, at): Id) {
        let Some(s) = self.sheet(sheet) else { return };
        if at.row == 0 {
            return;
        }
        let block = s.block(At::new(at.row - 1, at.column));
        // One that already ended before the row above was not meant for the whole table, and one row is no table.
        let longer = |a: &Area| a.to.row + 1 == at.row && a.rows() > 1 && a.from.column >= block.from.column && a.to.column <= block.to.column;
        let any = |all: &[Area]| all.iter().any(longer);
        let taken = |s: &Sheet, c: u32| s.picks.iter().any(|p| p.has(At::new(at.row, c)));
        if !s.rules.iter().any(|r| any(&r.areas)) && !s.picks.iter().any(|p| any(&p.areas)) {
            return;
        }
        let free: Vec<u32> = (block.from.column..=block.to.column).filter(|c| taken(s, *c)).collect();
        let Some(s) = self.sheet_mut(sheet) else { return };
        s.rules.iter_mut().flat_map(|r| &mut r.areas).filter(|a| longer(a)).for_each(|a| a.to.row += 1);
        let of_picks = s.picks.iter_mut().flat_map(|p| &mut p.areas).filter(|a| longer(a));
        of_picks.filter(|a| !(a.from.column..=a.to.column).any(|c| free.contains(&c))).for_each(|a| a.to.row += 1);
    }

    /// The different words in some cells and how often each is there, the most frequent first.
    pub fn words_in(&self, sheet: u32, area: Area) -> Vec<(Arc<str>, usize)> {
        let mut all: Vec<(Arc<str>, usize)> = vec![];
        self.each_in(sheet, area, |at, v| {
            let plain = self.cell((sheet, at)).is_some_and(|c| c.what == What::Plain);
            if let (Value::Text(t), true) = (v, plain)
                && !t.trim().is_empty()
            {
                match all.iter().position(|a| a.0.trim() == t.trim()) {
                    Some(i) => all[i].1 += 1,
                    None if all.len() < 200 => all.push((t.trim().into(), 1)),
                    None => {}
                }
            }
        });
        all.sort_by_key(|a| std::cmp::Reverse(a.1));
        all
    }
}
