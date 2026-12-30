//! What a person does to a workbook, and taking it back.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use crate::book::{Book, Cell, Columns, Id, Sheet, Was, What};
use crate::formula::{Formula, Named};
use crate::place::{Area, At, COLUMNS, ROWS};
use crate::style::Style;
use crate::value::Value;

/// Rows or columns put in or taken out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Move {
    pub sheet: u32,
    pub rows: bool,
    pub at: u32,
    /// How many are put in there. Less than nothing for those taken out from there on.
    pub by: i64,
}

impl Move {
    /// Where a row or a column is afterwards.
    pub fn one(&self, n: u32) -> Option<u32> {
        let most = if self.rows { ROWS } else { COLUMNS };
        if n < self.at {
            return Some(n);
        }
        if self.by < 0 && i64::from(n) < i64::from(self.at) - self.by {
            return None;
        }
        u32::try_from(i64::from(n) + self.by).ok().filter(|n| *n < most)
    }

    pub fn cell(&self, at: At) -> Option<At> {
        Some(if self.rows { At::new(self.one(at.row)?, at.column) } else { At::new(at.row, self.one(at.column)?) })
    }

    /// What becomes of an area. Nothing if none of it is left.
    pub fn area(&self, a: Area) -> Option<Area> {
        let most = if self.rows { ROWS } else { COLUMNS } - 1;
        let (from, to) = if self.rows { (a.from.row, a.to.row) } else { (a.from.column, a.to.column) };
        if from == 0 && to == most {
            return Some(a);
        }
        let new_from = self.one(from).or_else(|| (self.by < 0).then_some(self.at))?;
        let new_to = match self.one(to) {
            Some(to) => to,
            None if self.by < 0 => self.at.checked_sub(1)?,
            None => most,
        };
        if new_from > new_to {
            return None;
        }
        let mut made = a;
        if self.rows {
            (made.from.row, made.to.row) = (new_from, new_to);
        } else {
            (made.from.column, made.to.column) = (new_from, new_to);
        }
        Some(made)
    }
}

/// Which way something goes on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Way {
    Down,
    Right,
    Up,
    Left,
}

/// Cells taken along, as they were where they came from.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    pub sheet: u32,
    pub area: Area,
    pub cells: Vec<(At, Cell)>,
    pub merged: Vec<Area>,
    /// Rows that a filter hid, which do not come along.
    pub without: Vec<u32>,
    /// They go away from there once they are elsewhere.
    pub cut: bool,
}

/// The steps that were there before several become one.
pub struct Held(Vec<super::book::Was>);

/// How far one can go back.
const STEPS: usize = 200;

impl Book {
    // Going back and forth

    /// Does something as one step that can be taken back. What it gives are the cells that have to be reckoned.
    pub fn step(&mut self, does: impl FnOnce(&mut Self) -> Vec<Id>) {
        let was = self.now.clone();
        let changed = does(self);
        self.reckon(changed);
        self.redo.clear();
        self.undo.push(was);
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
    }

    /// From here on, until [`Book::one_step`], everything becomes a single step.
    pub fn hold(&mut self) -> Held {
        Held(std::mem::take(&mut self.undo))
    }

    /// Makes one step of all that was done since. False if that was nothing.
    pub fn one_step(&mut self, held: Held) -> bool {
        let first = std::mem::replace(&mut self.undo, held.0).into_iter().next();
        let some = first.is_some();
        self.undo.extend(first);
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
        some
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes the last step back. Tells where something is another now.
    pub fn undo(&mut self) -> Option<(u32, Area)> {
        let was = self.undo.pop()?;
        let now = self.turn(was);
        self.redo.push(now.0);
        now.1
    }

    pub fn redo(&mut self) -> Option<(u32, Area)> {
        let then = self.redo.pop()?;
        let now = self.turn(then);
        self.undo.push(now.0);
        now.1
    }

    fn turn(&mut self, to: Was) -> (Was, Option<(u32, Area)>) {
        self.version += 1;
        let was = std::mem::replace(&mut self.now, to);
        let same = was.names == self.now.names
            && was.tables == self.now.tables
            && was.sheets.len() == self.now.sheets.len()
            && was.sheets.iter().zip(&self.now.sheets).all(|(a, b)| a.id == b.id && a.name == b.name);
        // The cells of rows that are not the very same.
        let mut all: Vec<Id> = vec![];
        let mut place: Option<(u32, Area)> = None;
        for s in &self.now.sheets {
            let Some(old) = was.sheets.iter().find(|o| o.id == s.id).filter(|o| !Arc::ptr_eq(o, s)) else { continue };
            let empty = Arc::default();
            let rows: std::collections::BTreeSet<u32> = s.rows.keys().chain(old.rows.keys()).copied().collect();
            for r in rows {
                let (a, b) = (old.rows.get(&r).unwrap_or(&empty), s.rows.get(&r).unwrap_or(&empty));
                if Arc::ptr_eq(a, b) {
                    continue;
                }
                let columns: std::collections::BTreeSet<u32> = a.cells.iter().chain(&b.cells).map(|c| c.0).collect();
                for c in columns {
                    let (x, y) = (a.get(c), b.get(c));
                    if x == y {
                        continue;
                    }
                    let at = At::new(r, c);
                    let is_formula = |c: Option<&Cell>| c.is_some_and(|c| matches!(c.what, What::Formula(_)));
                    if is_formula(x) || is_formula(y) {
                        all.push((s.id, at));
                    }
                    // What follows by itself is not what the person did.
                    if !is_formula(x) || !is_formula(y) || x.map(|c| (&c.what, c.style)) != y.map(|c| (&c.what, c.style)) {
                        place = Some(place.filter(|p| p.0 == s.id).map_or((s.id, at.into()), |p| (s.id, p.1.with(&at.into()))));
                    }
                }
            }
            if place.is_none()
                && let Some(d) =
                    s.drawings.iter().find(|d| !old.drawings.contains(d)).or_else(|| old.drawings.iter().find(|d| !s.drawings.contains(d)))
            {
                place = Some((s.id, d.from.at.into()));
            }
        }
        if same {
            all.into_iter().for_each(|id| self.tie(id));
        } else {
            self.tie_all();
        }
        let restless = self.ties.restless.iter().copied().collect();
        self.reckon(restless);
        (was, place)
    }

    // Cells

    /// What somebody typed, as a step.
    pub fn type_in(&mut self, id: Id, text: &str) {
        self.step(|b| {
            b.put(id, text);
            vec![id]
        });
    }

    /// Empties cells, but leaves how they look.
    pub fn empty(&mut self, sheet: u32, area: Area) -> Vec<Id> {
        let Some(s) = self.sheet(sheet) else { return vec![] };
        let mut all = vec![];
        for (r, row) in s.rows.range(area.from.row..=area.to.row) {
            for (c, cell) in &row.cells {
                if (area.from.column..=area.to.column).contains(c) && (!cell.value.is_empty() || cell.what != What::Plain) {
                    all.push((At::new(*r, *c), cell.style));
                }
            }
        }
        for (at, style) in &all {
            // What a formula fills goes only with the formula.
            if !matches!(self.cell((sheet, *at)).map(|c| &c.what), Some(What::Filled(a)) if !area.has(*a)) {
                self.set((sheet, *at), Cell { style: *style, ..Cell::default() });
            }
        }
        all.into_iter().map(|(at, _)| (sheet, at)).collect()
    }

    /// Changes how cells look. Whole rows and columns keep it for what is typed there later.
    pub fn look(&mut self, sheet: u32, area: Area, change: impl Fn(&mut Style)) {
        self.version += 1;
        let mut known: BTreeMap<u32, u32> = BTreeMap::new();
        let mut new = |b: &mut Self, old: u32| {
            *known.entry(old).or_insert_with(|| {
                let mut s = b.style_of(old).clone();
                change(&mut s);
                if s == *b.style_of(old) {
                    return old;
                }
                s.same = false;
                b.style(s)
            })
        };
        let Some(i) = self.now.sheets.iter().position(|s| s.id == sheet) else { return };
        let mut s = Sheet::clone(&self.now.sheets[i]);
        let whole_columns = area.from.row == 0 && area.to.row == ROWS - 1;
        let whole_rows = area.from.column == 0 && area.to.column == COLUMNS - 1;
        if whole_columns {
            s.split_columns(area.from.column, area.to.column);
            for c in s.columns.iter_mut().filter(|c| c.from >= area.from.column && c.to <= area.to.column) {
                c.style = new(self, c.style);
            }
        }
        let rows: Vec<u32> =
            if whole_columns { s.rows.keys().copied().collect() } else { (area.from.row..=area.to.row.min(area.from.row + 100_000)).collect() };
        for r in rows {
            let own = s.rows.get(&r).map_or(0, |r| r.style);
            let row = Arc::make_mut(s.rows.entry(r).or_default());
            if whole_rows {
                row.style = new(self, own);
            }
            if whole_columns || whole_rows {
                for (c, cell) in &mut row.cells {
                    if (area.from.column..=area.to.column).contains(c) {
                        cell.style = new(self, cell.style);
                    }
                }
                // Where a row that looks a way of its own crosses a column, the cell has to say so.
                if whole_columns && own != 0 {
                    for c in area.from.column..=area.to.column {
                        if let Err(i) = row.cells.binary_search_by_key(&c, |c| c.0) {
                            let style = new(self, own);
                            row.cells.insert(i, (c, Cell { style, ..Cell::default() }));
                        }
                    }
                }
            } else {
                for c in area.from.column..=area.to.column {
                    match row.cells.binary_search_by_key(&c, |c| c.0) {
                        Ok(i) => row.cells[i].1.style = new(self, row.cells[i].1.style),
                        Err(i) => {
                            let base = if own != 0 { own } else { s.columns.iter().find(|k| (k.from..=k.to).contains(&c)).map_or(0, |k| k.style) };
                            let style = new(self, base);
                            if style != 0 {
                                row.cells.insert(i, (c, Cell { style, ..Cell::default() }));
                            }
                        }
                    }
                }
            }
        }
        s.rows.retain(|_, r| !r.is_nothing());
        self.now.sheets[i] = s.into();
    }

    /// Puts rows in order by the values in some columns: which, and whether from the largest down. What is alike stays in the order it was.
    pub fn sort(&mut self, sheet: u32, area: Area, by: &[(u32, bool)]) -> Vec<Id> {
        let Some(s) = self.sheet(sheet) else { return vec![] };
        // What a filter hides stays where it is.
        let rows: Vec<u32> = (area.from.row..=area.to.row).filter(|r| s.rows.get(r).is_none_or(|x| !x.filtered && !x.hidden)).collect();
        let mut order = rows.clone();
        order.sort_by(|a, b| {
            for (c, down) in by {
                let (x, y) = (self.see((sheet, At::new(*a, *c))), self.see((sheet, At::new(*b, *c))));
                // Nothing always comes last.
                let made = match (x.is_empty(), y.is_empty()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ if *down => y.order(x),
                    _ => x.order(y),
                };
                if made.is_ne() {
                    return made;
                }
            }
            std::cmp::Ordering::Equal
        });
        if order == rows {
            return vec![];
        }
        let mut new: Vec<(At, Cell)> = vec![];
        for (to, from) in rows.iter().zip(&order) {
            let by_rows = i64::from(*to) - i64::from(*from);
            for c in area.from.column..=area.to.column {
                let mut cell = self.cell((sheet, At::new(*from, c))).cloned().unwrap_or_default();
                if by_rows != 0 {
                    cell.what = match cell.what {
                        // A formula goes on looking at its own row, wherever that is.
                        What::Formula(w) => {
                            let formula = w.formula.moved(by_rows, 0);
                            What::Formula(crate::book::Worked { fills: (1, 1), formula, ..(*w).clone() }.into())
                        }
                        What::Filled(_) => What::Plain,
                        other => other,
                    };
                }
                new.push((At::new(*to, c), cell));
            }
        }
        for (at, cell) in &new {
            self.set((sheet, *at), cell.clone());
        }
        new.into_iter().map(|(at, _)| (sheet, at)).collect()
    }

    // Rows and columns

    /// Puts rows or columns in, or takes them out. All formulas go on looking at what they looked at.
    pub fn shift(&mut self, m: Move) -> Vec<Id> {
        let Some(i) = self.now.sheets.iter().position(|s| s.id == m.sheet) else { return vec![] };
        // What formulas fill is filled anew afterwards.
        let full: Vec<Id> = self.formulas().filter(|id| id.0 == m.sheet && self.worked(*id).is_some_and(|w| w.fills != (1, 1))).collect();
        for id in &full {
            self.unfill(*id);
        }
        self.version += 1;
        let mut s = Sheet::clone(&self.now.sheets[i]);
        if m.rows {
            let tail = s.rows.split_off(&m.at);
            let above = m.at.checked_sub(1).and_then(|r| s.rows.get(&r)).cloned();
            s.rows.extend(tail.into_iter().filter_map(|(r, row)| Some((m.one(r)?, row))));
            // New rows look like the one above them.
            if let Some(above) = above.filter(|_| m.by > 0) {
                let mut like = crate::book::Row { height: above.height, style: above.style, deep: above.deep, ..Default::default() };
                like.cells =
                    above.cells.iter().filter(|c| c.1.style != 0).map(|(c, cell)| (*c, Cell { style: cell.style, ..Cell::default() })).collect();
                if !like.is_nothing() {
                    let like = Arc::new(like);
                    s.rows.extend((0..m.by as u32).map(|n| (m.at + n, like.clone())));
                }
            }
        } else {
            for row in s.rows.values_mut() {
                let beside = m.at.checked_sub(1).and_then(|c| row.get(c)).map_or(0, |c| c.style);
                if row.cells.last().is_none_or(|c| c.0 < m.at) && beside == 0 {
                    continue;
                }
                let row = Arc::make_mut(row);
                row.cells = std::mem::take(&mut row.cells).into_iter().filter_map(|(c, cell)| Some((m.one(c)?, cell))).collect();
                if beside != 0 && m.by > 0 {
                    row.cells.extend((0..m.by as u32).map(|n| (m.at + n, Cell { style: beside, ..Cell::default() })));
                    row.cells.sort_by_key(|c| c.0);
                }
            }
            s.move_columns(m);
        }
        s.merged = s.merged.iter().filter_map(|a| m.area(*a)).filter(|a| !a.is_one()).collect();
        let (rows, columns) = s.frozen;
        let kept = |n: u32, own: bool| if own && n > m.at { (i64::from(n) + m.by).max(i64::from(m.at)) as u32 } else { n };
        s.frozen = (kept(rows, m.rows), kept(columns, !m.rows));
        s.chosen = m.area(s.chosen).unwrap_or_default();
        for r in &mut s.rules {
            r.areas = r.areas.iter().filter_map(|a| m.area(*a)).collect();
        }
        s.rules.retain(|r| !r.areas.is_empty());
        for p in &mut s.picks {
            p.areas = p.areas.iter().filter_map(|a| m.area(*a)).collect();
        }
        s.picks.retain(|p| !p.areas.is_empty());
        s.drawings.iter_mut().for_each(|d| m.drawing(d));
        let mut named: Vec<(At, Arc<str>)> = vec![];
        for t in self.now.tables.iter_mut().filter(|t| t.sheet == m.sheet) {
            if !m.rows {
                let old = std::mem::take(&mut t.headings);
                let from = t.area.from.column;
                let mut new: Vec<(u32, Arc<str>)> = old.into_iter().enumerate().filter_map(|(i, h)| Some((m.one(from + i as u32)?, h))).collect();
                if let Some(area) = m.area(t.area) {
                    for c in area.from.column..=area.to.column {
                        if !new.iter().any(|n| n.0 == c) {
                            let name = (1..).map(|i| format!("欄{i}")).find(|n| new.iter().all(|h| *h.1 != **n)).unwrap_or_default();
                            let name: Arc<str> = name.into();
                            if t.has_headings {
                                named.push((At::new(area.from.row, c), name.clone()));
                            }
                            new.push((c, name));
                        }
                    }
                }
                new.sort_by_key(|n| n.0);
                t.headings = new.into_iter().map(|n| n.1).collect();
            }
            t.area = m.area(t.area).unwrap_or(Area { from: At::new(ROWS, 0), to: At::new(ROWS, 0) });
        }
        for (at, name) in named {
            let style = s.style_at(at);
            s.put(at, Cell { style, value: Value::Text(name), what: What::Plain });
        }
        self.now.sheets[i] = s.into();
        self.now.tables.retain(|t| t.area.from.row < ROWS);
        let mut all = self.look_after(
            |n, on, here| {
                if on != m.sheet {
                    return Some(n.clone());
                }
                let mut area = m.area(n.area);
                // Rows put in right under a sum's last one, before the sum itself, are meant to be summed too.
                if let Some(Id2 { sheet, at }) = here
                    && m.by > 0
                    && sheet == m.sheet
                    && !n.one
                    && let Some(a) = &mut area
                {
                    if m.rows && a.to.row + 1 == m.at && at.row == m.at && a.to.row > a.from.row {
                        a.to.row += m.by as u32;
                    } else if !m.rows && a.to.column + 1 == m.at && at.column == m.at && a.to.column > a.from.column {
                        a.to.column += m.by as u32;
                    }
                }
                Some(Named { area: area?, ..n.clone() })
            },
            Some(m),
        );
        self.now.moves.push(m);
        self.move_filters(m);
        self.tie_all();
        all.extend(full.into_iter().filter_map(|id| Some((id.0, m.cell(id.1)?))));
        all
    }

    pub fn moves(&self) -> &[Move] {
        &self.now.moves
    }

    /// Gives all places in all formulas and names to somebody who may change them. Tells which cells have another formula now.
    /// Formulas on the sheet a move is on are where they are after it.
    fn look_after(&mut self, other: impl Fn(&Named, u32, Option<Id2>) -> Option<Named>, moved: Option<Move>) -> Vec<Id> {
        let ids: BTreeMap<String, u32> = self.now.sheets.iter().map(|s| (s.name.to_lowercase(), s.id)).collect();
        let on = |n: &Named, own: u32| n.sheet.as_ref().map_or(Some(own), |s| ids.get(&s.to_lowercase()).copied());
        let new = |f: &Formula, own: u32, here: Option<Id2>| -> Option<Formula> {
            let is = |n: &Named| on(n, own).map_or_else(|| Some(n.clone()), |on| other(n, on, here));
            f.places.iter().any(|(_, n)| is(n).as_ref() != Some(n)).then(|| f.with(is)).flatten()
        };
        let mut all = vec![];
        for s in &mut self.now.sheets {
            let mut rows: Vec<(u32, Vec<(usize, Formula)>)> = vec![];
            for (r, row) in &s.rows {
                let mut these = vec![];
                for (i, (c, cell)) in row.cells.iter().enumerate() {
                    if let What::Formula(w) = &cell.what {
                        // Where it was before.
                        let was = moved
                            .filter(|m| m.sheet == s.id)
                            .map_or(At::new(*r, *c), |m| Move { by: -m.by, ..m }.cell(At::new(*r, *c)).unwrap_or(At::new(*r, *c)));
                        if let Some(f) = new(&w.formula, s.id, Some(Id2 { at: was, sheet: s.id })) {
                            these.push((i, f));
                            all.push((s.id, At::new(*r, *c)));
                        }
                    }
                }
                if !these.is_empty() {
                    rows.push((*r, these));
                }
            }
            if !s.rules.is_empty() {
                let own = s.id;
                Arc::make_mut(s).rules.iter_mut().for_each(|r| r.with(|f| new(f, own, None)));
            }
            if !s.picks.is_empty() {
                let own = s.id;
                Arc::make_mut(s).picks.iter_mut().for_each(|p| p.with(|f| new(f, own, None)));
            }
            let (own, graph) = (s.id, |d: &crate::chart::Drawing| if let crate::chart::Sketch::Chart(g) = &d.what { Some(g.clone()) } else { None });
            let other = |f: &Formula| new(f, own, None);
            for i in 0..s.drawings.len() {
                if let Some(mut g) = graph(&s.drawings[i]).filter(|g| g.is_other_by(&other)) {
                    Arc::make_mut(&mut g).with(other);
                    Arc::make_mut(s).drawings[i].what = crate::chart::Sketch::Chart(g);
                }
            }
            if rows.is_empty() {
                continue;
            }
            let s = Arc::make_mut(s);
            for (r, these) in rows {
                let Some(row) = s.rows.get_mut(&r).map(Arc::make_mut) else { continue };
                for (i, formula) in these {
                    if let What::Formula(w) = &row.cells[i].1.what {
                        row.cells[i].1.what = What::Formula(crate::book::Worked { formula, ..(**w).clone() }.into());
                    }
                }
            }
        }
        for n in &mut self.now.names {
            if let Some(f) = new(&n.formula, n.sheet.unwrap_or(u32::MAX), None) {
                n.formula = f;
            }
        }
        all
    }

    // Sheets

    pub fn rename_sheet(&mut self, id: u32, name: &str) -> bool {
        let name = name.trim();
        let bad = name.is_empty()
            || name.chars().count() > 31
            || name.contains([':', '\\', '/', '?', '*', '[', ']'])
            || name.starts_with('\'')
            || name.ends_with('\'');
        if bad || self.sheet_by_name(name).is_some_and(|o| o != id) {
            return false;
        }
        let new: Arc<str> = name.into();
        self.look_after(
            |n, on, _| if on == id && n.sheet.is_some() { Some(Named { sheet: Some(new.clone()), ..n.clone() }) } else { Some(n.clone()) },
            None,
        );
        if let Some(s) = self.sheet_mut(id) {
            s.name = new.clone();
        }
        self.tie_all();
        true
    }

    /// Takes a sheet out, unless it is the last that can be seen.
    pub fn remove_sheet(&mut self, id: u32) -> Option<Vec<Id>> {
        if !self.now.sheets.iter().any(|s| s.id != id && !s.hidden) {
            return None;
        }
        let all = self.look_after(|n, on, _| (on != id).then(|| n.clone()), None);
        self.version += 1;
        self.now.sheets.retain(|s| s.id != id);
        self.now.tables.retain(|t| t.sheet != id);
        self.now.names.retain(|n| n.sheet != Some(id));
        self.tie_all();
        Some(all.into_iter().filter(|a| a.0 != id).collect())
    }

    /// The same sheet once more, after it.
    pub fn copy_sheet(&mut self, id: u32) -> Option<u32> {
        let i = self.now.sheets.iter().position(|s| s.id == id)?;
        let name = self.free_name(&self.now.sheets[i].name);
        let mut new = Sheet { id: self.next_id, name: name.into(), ..Sheet::clone(&self.now.sheets[i]) };
        // The tables with names stay where they are, and what is asked of them.
        if new.filters.iter().any(|f| f.table.is_some() && f.is_on()) {
            new.rows.values_mut().filter(|r| r.filtered).for_each(|r| Arc::make_mut(r).filtered = false);
            new.filters.iter_mut().for_each(|f| f.only.clear());
        }
        new.filters.retain(|f| f.table.is_none());
        // Its charts look at the new one's cells.
        let (old, own) = (self.now.sheets[i].name.to_lowercase(), new.name.clone());
        for d in &mut new.drawings {
            d.nth = None;
            if let crate::chart::Sketch::Chart(g) = &mut d.what {
                let here = |n: &Named| n.sheet.as_ref().is_some_and(|s| s.to_lowercase() == old);
                Arc::make_mut(g).with(|f| {
                    let any = f.places.iter().any(|(_, n)| here(n));
                    any.then(|| f.with(|n| Some(if here(n) { Named { sheet: Some(own.clone()), ..n.clone() } } else { n.clone() }))).flatten()
                });
            }
        }
        self.next_id += 1;
        self.version += 1;
        let made = new.id;
        self.now.sheets.insert(i + 1, new.into());
        self.tie_all();
        Some(made)
    }

    pub fn move_sheet(&mut self, id: u32, to: usize) {
        if let Some(i) = self.now.sheets.iter().position(|s| s.id == id) {
            self.version += 1;
            let s = self.now.sheets.remove(i);
            self.now.sheets.insert(to.min(self.now.sheets.len()), s);
        }
    }

    /// A name like this one that no sheet has yet.
    pub fn free_name(&self, like: &str) -> String {
        if self.sheet_by_name(like).is_none() {
            return like.to_owned();
        }
        let base = like.trim_end_matches(')').trim_end_matches(|c: char| c.is_ascii_digit());
        let base = if like.ends_with(')') && base.ends_with(" (") { base.trim_end_matches(" (") } else { like };
        let base: String = base.chars().take(26).collect();
        (2..).map(|i| format!("{base} ({i})")).find(|n| self.sheet_by_name(n).is_none()).unwrap_or_default()
    }

    // Copies

    pub fn clip(&self, sheet: u32, area: Area, cut: bool) -> Clip {
        let (mut cells, mut without) = (vec![], vec![]);
        let Some(s) = self.sheet(sheet) else { return Clip::default() };
        for (r, row) in s.rows.range(area.from.row..=area.to.row) {
            if row.filtered && !cut {
                without.push(*r);
                continue;
            }
            cells.extend(
                row.cells.iter().filter(|c| (area.from.column..=area.to.column).contains(&c.0)).map(|(c, cell)| (At::new(*r, *c), cell.clone())),
            );
        }
        Clip { merged: s.merged.iter().filter(|m| m.within(&area).as_ref() == Some(*m)).copied().collect(), area, cells, cut, sheet, without }
    }

    /// Puts cells taken along into a place, as often as they go into it. Gives what has to be reckoned and what they fill now.
    pub fn paste(&mut self, clip: &Clip, sheet: u32, to: Area, values: bool) -> (Vec<Id>, Area) {
        let (rows, columns) = ((clip.area.rows() - clip.without.len() as u32).max(1), clip.area.columns());
        let times = |n: u32, of: u32| if !clip.cut && n.is_multiple_of(of) { n / of } else { 1 };
        // Rows that a filter hides are gone past: nobody means to write where they cannot see it.
        let hidden: Vec<u32> = match self.sheet(sheet).filter(|_| !clip.cut) {
            Some(s) => s.rows.range(to.from.row..).filter(|r| r.1.filtered).map(|r| *r.0).collect(),
            None => vec![],
        };
        let seen = to.rows() - hidden.iter().filter(|r| **r <= to.to.row).count() as u32;
        let (down, right) = (times(seen.max(1), rows), times(to.columns(), columns));
        let row_of = |n: u32| {
            let mut row = to.from.row + n;
            for h in &hidden {
                if *h > row {
                    break;
                }
                row += 1;
            }
            row
        };
        let is_plain = hidden.is_empty() && clip.without.is_empty();
        let last = At::new(row_of(rows * down - 1).min(ROWS - 1), (to.from.column + columns * right - 1).min(COLUMNS - 1));
        let whole = Area { from: to.from, to: last };
        let mut all = vec![];
        if clip.cut {
            all.extend(self.empty(clip.sheet, clip.area));
            if let Some(s) = self.sheet_mut(clip.sheet) {
                s.merged.retain(|m| !clip.merged.contains(m));
            }
            for (at, _) in &clip.cells {
                self.set((clip.sheet, *at), Cell::default());
            }
        }
        for a in if clip.cut { vec![whole] } else { self.in_sight(sheet, whole) } {
            all.extend(self.empty(sheet, a));
        }
        let merged: HashSet<Area> = clip.merged.iter().copied().collect();
        for (i, j) in (0..down).flat_map(|i| (0..right).map(move |j| (i, j))) {
            // Where a row of theirs goes, after those before it that come along.
            let row_to = |r: u32| {
                let n = r - clip.area.from.row - clip.without.partition_point(|w| *w < r) as u32;
                Some(row_of(i * rows + n)).filter(|r| *r < ROWS)
            };
            let by_columns = i64::from(to.from.column + j * columns) - i64::from(clip.area.from.column);
            let place = |at: At| {
                let column = u32::try_from(i64::from(at.column) + by_columns).ok().filter(|n| *n < COLUMNS)?;
                Some(At::new(row_to(at.row)?, column))
            };
            for (at, cell) in &clip.cells {
                let Some(new) = place(*at) else { continue };
                let by_rows = i64::from(new.row) - i64::from(at.row);
                let mut cell = cell.clone();
                cell.what = match cell.what {
                    What::Formula(w) if !values => {
                        let formula = if clip.cut { w.formula.clone() } else { w.formula.moved(by_rows, by_columns) };
                        What::Formula(crate::book::Worked { fills: (1, 1), formula, ..(*w).clone() }.into())
                    }
                    What::Kept(k) => What::Kept(k),
                    // It is filled again by its formula, if that comes along.
                    What::Filled(a) if !values && clip.area.has(a) => {
                        cell.value = Value::Empty;
                        What::Plain
                    }
                    _ => What::Plain,
                };
                if values {
                    cell.style = self.sheet(sheet).map_or(0, |s| s.style_at(new));
                }
                self.set((sheet, new), cell);
                all.push((sheet, new));
            }
            if !values
                && is_plain
                && let Some(s) = self.sheet_mut(sheet)
            {
                s.merged.retain(|m| !m.meets(&whole));
                s.merged.extend(merged.iter().filter_map(|m| Some(Area { from: place(m.from)?, to: place(m.to)? })));
            }
        }
        if clip.cut {
            // Whoever looked at them looks at them where they are now.
            let (from, area) = (clip.sheet, clip.area);
            let name = self.sheet(sheet).map(|s| s.name.clone());
            let by = (i64::from(to.from.row) - i64::from(area.from.row), i64::from(to.from.column) - i64::from(area.from.column));
            let own = self.now.sheets.iter().map(|s| (s.id, s.name.clone())).collect::<BTreeMap<_, _>>();
            all.extend(self.look_after(
                |n, on, here| {
                    // A formula that has gone to another sheet still means the old one by what it does not name.
                    let on = if n.sheet.is_none() && here.is_some_and(|h| h.sheet == sheet && whole.has(h.at)) { from } else { on };
                    let inside = on == from && n.area.within(&area) == Some(n.area);
                    let on_now = if inside { sheet } else { on };
                    let free = Named { fixed: [false; 4], ..n.clone() };
                    let area = if inside { free.moved(by.0, by.1)?.area } else { n.area };
                    let named = if here.is_some_and(|h| h.sheet == on_now) && n.sheet.is_none() {
                        None
                    } else if inside {
                        name.clone()
                    } else {
                        own.get(&on).cloned()
                    };
                    let named = if n.sheet.is_some() && !inside { n.sheet.clone() } else { named };
                    Some(Named { area, sheet: named, ..n.clone() })
                },
                None,
            ));
            self.tie_all();
        }
        (all, whole)
    }
}

/// A cell, for whoever changes the places in its formula.
#[derive(Clone, Copy)]
struct Id2 {
    sheet: u32,
    at: At,
}

impl Sheet {
    /// Sees to it that no run of columns goes beyond the ends of this one, and that all of it is in some run.
    pub fn split_columns(&mut self, from: u32, to: u32) {
        let mut made: Vec<Columns> = vec![];
        let mut next = from;
        for c in std::mem::take(&mut self.columns) {
            let mut c = c;
            if c.to < from || c.from > to {
                made.push(c);
                continue;
            }
            if c.from < from {
                made.push(Columns { to: from - 1, ..c.clone() });
                c.from = from;
            }
            if c.from > next {
                made.push(Columns { from: next, to: c.from - 1, ..Columns::default() });
            }
            let after = (c.to > to).then(|| Columns { from: to + 1, ..c.clone() });
            c.to = c.to.min(to);
            next = c.to + 1;
            made.push(c);
            made.extend(after);
        }
        if next <= to {
            made.push(Columns { from: next, to, ..Columns::default() });
        }
        made.sort_by_key(|c| c.from);
        self.columns = made;
    }

    pub fn set_width(&mut self, from: u32, to: u32, width: Option<f32>) {
        self.split_columns(from, to);
        for c in self.columns.iter_mut().filter(|c| c.from >= from && c.to <= to) {
            (c.width, c.hidden) = (width, false);
        }
        self.tidy_columns();
    }

    pub fn hide_columns(&mut self, from: u32, to: u32, hidden: bool) {
        self.split_columns(from, to);
        self.columns.iter_mut().filter(|c| c.from >= from && c.to <= to).for_each(|c| c.hidden = hidden);
        self.tidy_columns();
    }

    fn tidy_columns(&mut self) {
        let mut made: Vec<Columns> = vec![];
        for c in std::mem::take(&mut self.columns) {
            let plain = Columns { from: c.from, to: c.to, ..Columns::default() };
            match made.last_mut() {
                _ if c == plain => {}
                Some(l) if l.to + 1 == c.from && Columns { from: l.from, to: c.to, ..c.clone() } == (Columns { to: c.to, ..l.clone() }) => {
                    l.to = c.to
                }
                _ => made.push(c),
            }
        }
        self.columns = made;
    }

    fn move_columns(&mut self, m: Move) {
        let old = std::mem::take(&mut self.columns);
        let beside = m.at.checked_sub(1).and_then(|b| old.iter().find(|c| (c.from..=c.to).contains(&b))).cloned();
        for c in old {
            if m.by > 0 && c.from < m.at && c.to >= m.at {
                self.columns.push(Columns { to: m.at - 1, ..c.clone() });
                self.columns.extend(m.one(m.at).map(|from| Columns { from, to: m.one(c.to).unwrap_or(COLUMNS - 1), ..c }));
                continue;
            }
            let area = Area { from: At::new(0, c.from), to: At::new(0, c.to) };
            // An area over all columns stays one, which is right here too.
            self.columns.extend(m.area(area).map(|a| Columns { from: a.from.column, to: a.to.column, ..c }));
        }
        if let Some(b) = beside.filter(|b| m.by > 0 && !b.hidden) {
            self.columns.push(Columns { from: m.at, to: m.at + m.by as u32 - 1, ..b });
        }
        self.columns.sort_by_key(|c| c.from);
        self.columns.dedup_by(|b, a| b.from <= a.to);
        self.tidy_columns();
    }

    pub fn row_mut(&mut self, row: u32) -> &mut crate::book::Row {
        Arc::make_mut(self.rows.entry(row).or_default())
    }
}
