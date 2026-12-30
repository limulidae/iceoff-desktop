//! The workbook: its sheets and cells, and reckoning again what has to be.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use crate::edit::Move;
use crate::format::Format;
use crate::formula::{Expr, Formula, read};
use crate::place::{Area, At, COLUMNS, ROWS};
use crate::reckon::{Got, Reckon, functions, is_restless};
use crate::style::Style;
use crate::ties::{Ties, rest_of};
use crate::value::{Fault, Grid, Value};

/// A cell of the workbook: the number of its sheet, which stays the same whatever becomes of the others, and where it is on it.
pub type Id = (u32, At);

/// How far this computer's clock is ahead of universal time, in seconds.
static ZONE: AtomicI64 = AtomicI64::new(0);

pub fn set_zone(seconds: i64) {
    ZONE.store(seconds, Ordering::Relaxed);
}

pub fn zone() -> i64 {
    ZONE.load(Ordering::Relaxed)
}

/// A formula in its cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Worked {
    pub formula: Formula,
    /// Written before 2019, when one value of a row was meant where today all are.
    pub old: bool,
    /// The cells an old formula of several cells was given.
    pub fixed: Option<(u32, u32)>,
    /// Something in it is unknown here. Its value stays as the file had it.
    pub foreign: bool,
    /// How many rows and columns its result fills.
    pub fills: (u32, u32),
    /// It does something with several values at once.
    pub lifted: bool,
    /// What a file says of its cell that means nothing here.
    pub more: Option<Arc<str>>,
}

/// Something in a cell that only the file understands, and goes back into it as it came.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    /// What it says of its cell.
    pub said: Arc<str>,
    /// And what stands there before the value.
    pub inside: Arc<str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum What {
    #[default]
    Plain,
    Formula(Arc<Worked>),
    /// Part of what the formula in another cell comes to.
    Filled(At),
    Kept(Arc<Kept>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub value: Value,
    pub style: u32,
    pub what: What,
}

impl Cell {
    fn is_nothing(&self) -> bool {
        self.value.is_empty() && self.style == 0 && self.what == What::Plain
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// By column, in order.
    pub cells: Vec<(u32, Cell)>,
    /// As somebody has set it.
    pub height: Option<f32>,
    /// As it comes out by what is in it.
    pub tall: Option<f32>,
    pub hidden: bool,
    /// A filter hides it.
    pub filtered: bool,
    pub style: u32,
    /// How deep it is in groups that can be folded.
    pub deep: u8,
    pub folded: bool,
}

impl Row {
    pub fn get(&self, column: u32) -> Option<&Cell> {
        self.cells.binary_search_by_key(&column, |c| c.0).ok().map(|i| &self.cells[i].1)
    }

    pub(crate) fn is_nothing(&self) -> bool {
        self.cells.is_empty()
            && self.height.is_none()
            && self.tall.is_none()
            && !self.hidden
            && !self.filtered
            && self.style == 0
            && self.deep == 0
            && !self.folded
    }
}

/// Some columns side by side that are alike.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Columns {
    pub from: u32,
    pub to: u32,
    pub width: Option<f32>,
    pub hidden: bool,
    pub style: u32,
    pub deep: u8,
    pub folded: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub id: u32,
    pub name: Arc<str>,
    pub rows: BTreeMap<u32, Arc<Row>>,
    /// In order, none over another.
    pub columns: Vec<Columns>,
    pub merged: Vec<Area>,
    /// One of its own, and one for each table with a name that has one.
    pub filters: Vec<crate::sieve::Filter>,
    /// How cells look by what is in them, those that come first at the front.
    pub rules: Vec<crate::rules::Rule>,
    /// Cells that are chosen from a list.
    pub picks: Vec<crate::picks::Pick>,
    /// Those at the end are on top.
    pub drawings: Vec<crate::chart::Drawing>,
    /// Rows and columns that stay in sight.
    pub frozen: (u32, u32),
    pub hidden: bool,
    /// Not one with cells: a chart that fills a sheet, for example.
    pub is_other: bool,
    pub row_height: Option<f32>,
    pub column_width: Option<f32>,
    pub no_lines: bool,
    pub tab: Option<crate::style::Ink>,
    /// In hundredths.
    pub zoom: Option<u16>,
    /// What was chosen when it was last seen.
    pub chosen: Area,
}

impl Sheet {
    pub fn cell(&self, at: At) -> Option<&Cell> {
        self.rows.get(&at.row)?.get(at.column)
    }

    pub fn column(&self, column: u32) -> Option<&Columns> {
        self.columns.iter().find(|c| (c.from..=c.to).contains(&column))
    }

    /// The style a cell has, its own or that of its row or column.
    pub fn style_at(&self, at: At) -> u32 {
        let row = self.rows.get(&at.row);
        let own = row.and_then(|r| r.get(at.column)).map(|c| c.style);
        own.or_else(|| row.map(|r| r.style).filter(|s| *s != 0)).unwrap_or_else(|| self.column(at.column).map_or(0, |c| c.style))
    }

    /// The area in which there is anything.
    pub fn used(&self) -> Option<Area> {
        let mut all: Option<Area> = None;
        for (r, row) in &self.rows {
            let full = |c: &&(u32, Cell)| !c.1.value.is_empty() || c.1.what != What::Plain;
            if let (Some(a), Some(b)) = (row.cells.iter().find(full), row.cells.iter().rfind(full)) {
                let this = Area { from: At::new(*r, a.0), to: At::new(*r, b.0) };
                all = Some(all.map_or(this, |a| a.with(&this)));
            }
        }
        all
    }

    pub(crate) fn put(&mut self, at: At, cell: Cell) {
        if cell.is_nothing() {
            let Some(row) = self.rows.get_mut(&at.row) else { return };
            if let Ok(i) = row.cells.binary_search_by_key(&at.column, |c| c.0) {
                let row = Arc::make_mut(row);
                row.cells.remove(i);
                if row.is_nothing() {
                    self.rows.remove(&at.row);
                }
            }
            return;
        }
        let row = Arc::make_mut(self.rows.entry(at.row).or_default());
        match row.cells.binary_search_by_key(&at.column, |c| c.0) {
            Ok(i) => row.cells[i].1 = cell,
            Err(i) => row.cells.insert(i, (at.column, cell)),
        }
    }

    pub fn merge_at(&self, at: At) -> Option<Area> {
        self.merged.iter().find(|m| m.has(at)).copied()
    }
}

/// A table with a name, as Excel has them.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: Arc<str>,
    pub sheet: u32,
    /// With its headings and totals.
    pub area: Area,
    pub headings: Vec<Arc<str>>,
    pub has_headings: bool,
    pub has_totals: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub name: Arc<str>,
    /// If only one sheet knows it.
    pub sheet: Option<u32>,
    pub formula: Formula,
}

/// All that a change may change.
#[derive(Clone, Debug, Default)]
pub(crate) struct Was {
    pub sheets: Vec<Arc<Sheet>>,
    pub names: Vec<Name>,
    pub tables: Vec<Table>,
    /// Rows and columns that were put in and taken out, one after the other. A file needs it for what is not read here.
    pub moves: Vec<Move>,
}

#[derive(Clone, Debug, Default)]
pub struct Book {
    pub(crate) now: Was,
    styles: Vec<Style>,
    by_style: HashMap<Style, u32>,
    formats: HashMap<Arc<str>, Arc<Format>>,
    pub(crate) ties: Ties,
    pub(crate) undo: Vec<Was>,
    pub(crate) redo: Vec<Was>,
    /// The sheet that was in sight.
    pub sight: usize,
    /// How wide a digit of the usual letters is. Widths of columns are counted in them.
    pub digit: Option<f32>,
    /// The letters that are used where a style names none, and their size in tenths of a point.
    pub usual: Option<(Arc<str>, u16)>,
    pub(crate) version: u64,
    pub(crate) next_id: u32,
}

const NOTHING: Value = Value::Empty;

impl Book {
    /// One empty sheet.
    pub fn new(sheet: &str) -> Self {
        let mut b = Self::blank();
        b.add_sheet(sheet);
        b
    }

    /// Nothing at all, for whoever reads one from a file.
    pub fn blank() -> Self {
        let mut b = Self::default();
        b.style(Style::default());
        b
    }

    /// How everything looks that says nothing of it.
    pub fn set_plain(&mut self, s: Style) {
        self.by_style.remove(&self.styles[0]);
        self.by_style.insert(s.clone(), 0);
        self.styles[0] = s;
    }

    pub fn add_sheet(&mut self, name: &str) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.now.sheets.push(Sheet { id, name: name.into(), ..Sheet::default() }.into());
        id
    }

    pub fn sheets(&self) -> &[Arc<Sheet>] {
        &self.now.sheets
    }

    pub fn sheet(&self, id: u32) -> Option<&Sheet> {
        self.now.sheets.iter().find(|s| s.id == id).map(|s| &**s)
    }

    /// For reading files and for changes. Whoever changes cells by this has to have them reckoned again.
    pub fn sheet_mut(&mut self, id: u32) -> Option<&mut Sheet> {
        self.version += 1;
        self.now.sheets.iter_mut().find(|s| s.id == id).map(Arc::make_mut)
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn sheet_by_name(&self, name: &str) -> Option<u32> {
        let same = |s: &&Arc<Sheet>| alike(&s.name, name);
        self.now.sheets.iter().find(same).map(|s| s.id)
    }

    pub fn sheet_number(&self, id: u32) -> usize {
        self.now.sheets.iter().position(|s| s.id == id).unwrap_or(0)
    }

    pub fn cell(&self, (sheet, at): Id) -> Option<&Cell> {
        self.sheet(sheet)?.cell(at)
    }

    pub fn see(&self, id: Id) -> &Value {
        self.cell(id).map_or(&NOTHING, |c| &c.value)
    }

    pub fn value(&self, id: Id) -> Value {
        self.see(id).clone()
    }

    pub fn worked(&self, id: Id) -> Option<&Arc<Worked>> {
        match &self.cell(id)?.what {
            What::Formula(w) => Some(w),
            _ => None,
        }
    }

    pub fn formula(&self, id: Id) -> Option<&Formula> {
        self.worked(id).map(|w| &w.formula)
    }

    /// All that a formula fills, if its result is more than one value.
    pub fn filled(&self, id: Id) -> Option<Area> {
        let w = self.worked(id)?;
        Some(Area { from: id.1, to: At::new(id.1.row + w.fills.0.max(1) - 1, id.1.column + w.fills.1.max(1) - 1) })
    }

    pub fn is_filtered(&self, sheet: u32, row: u32) -> bool {
        self.sheet(sheet).and_then(|s| s.rows.get(&row)).is_some_and(|r| r.filtered)
    }

    pub fn is_hidden(&self, sheet: u32, row: u32) -> bool {
        self.sheet(sheet).and_then(|s| s.rows.get(&row)).is_some_and(|r| r.hidden || r.filtered)
    }

    pub fn is_subtotal(&self, id: Id) -> bool {
        self.formula(id).is_some_and(|f| matches!(&f.expr, Expr::Call(n, _) if matches!(&**n, "SUBTOTAL" | "AGGREGATE")))
    }

    pub fn last_row(&self, sheet: u32) -> u32 {
        self.sheet(sheet).and_then(|s| s.rows.last_key_value()).map_or(0, |r| *r.0)
    }

    /// Hears of every cell in an area that is not empty, row by row.
    pub fn each_in(&self, sheet: u32, area: Area, mut hear: impl FnMut(At, &Value)) {
        let Some(s) = self.sheet(sheet) else { return };
        for (r, row) in s.rows.range(area.from.row..=area.to.row) {
            let from = row.cells.partition_point(|c| c.0 < area.from.column);
            for (c, cell) in row.cells[from..].iter().take_while(|c| c.0 <= area.to.column) {
                if !cell.value.is_empty() {
                    hear(At::new(*r, *c), &cell.value);
                }
            }
        }
    }

    /// All values of an area. Of whole columns only as far down as anything is.
    pub fn grid(&self, sheet: u32, area: Area) -> Result<Grid, Fault> {
        let mut to = area.to;
        if area.rows() > 10_000 {
            to.row = to.row.min(self.last_row(sheet).max(area.from.row));
        }
        if area.columns() > 1_000 {
            let last = self.sheet(sheet).and_then(Sheet::used).map_or(0, |u| u.to.column);
            to.column = to.column.min(last.max(area.from.column));
        }
        let area = Area { from: area.from, to };
        let (rows, columns) = (area.rows() as usize, area.columns() as usize);
        if rows * columns > 20_000_000 {
            return Err(Fault::Calc);
        }
        let mut values = vec![Value::Empty; rows * columns];
        self.each_in(sheet, area, |at, v| values[(at.row - area.from.row) as usize * columns + (at.column - area.from.column) as usize] = v.clone());
        Ok(Grid::new(rows, columns, values))
    }

    pub fn names(&self) -> &[Name] {
        &self.now.names
    }

    pub fn name(&self, sheet: u32, name: &str) -> Option<&Name> {
        let mut all = self.now.names.iter().filter(|n| alike(&n.name, name));
        let first = all.clone().find(|n| n.sheet == Some(sheet));
        first.or_else(|| all.find(|n| n.sheet.is_none()))
    }

    pub fn add_name(&mut self, name: Name) {
        self.now.names.push(name);
    }

    pub fn tables(&self) -> &[Table] {
        &self.now.tables
    }

    pub fn add_table(&mut self, table: Table) {
        self.now.tables.push(table);
    }

    /// What `Sales[Amount]` is, as seen from a cell.
    pub fn column_of_table(&self, table: &str, inside: &str, here: Id) -> Option<(u32, Area)> {
        let t = if table.is_empty() {
            self.now.tables.iter().find(|t| t.sheet == here.0 && t.area.has(here.1))?
        } else {
            self.now.tables.iter().find(|t| alike(&t.name, table))?
        };
        let (mut top, mut bottom) = (t.area.from.row + u32::from(t.has_headings), t.area.to.row - u32::from(t.has_totals));
        let (mut left, mut right) = (t.area.from.column, t.area.to.column);
        let column = |name: &str| {
            let name: String = plain_name(name);
            t.headings.iter().position(|h| alike(h, &name)).map(|i| t.area.from.column + i as u32)
        };
        let mut parts: Vec<&str> = vec![];
        let own_row = inside.starts_with('@');
        let text = inside.strip_prefix('@').unwrap_or(inside);
        if text.starts_with('[') {
            // [[#This Row],[Amount]:[Tax]]
            let mut deep = 0;
            let mut from = 0;
            for (i, c) in text.char_indices() {
                match c {
                    '[' if i == 0 || !text[..i].ends_with('\'') => {
                        deep += 1;
                        if deep == 1 {
                            from = i + 1;
                        }
                    }
                    ']' if !text[..i].ends_with('\'') => {
                        deep -= 1;
                        if deep == 0 {
                            parts.push(&text[from..i]);
                            // A colon between two columns means all from one to the other.
                            if text[i + 1..].starts_with(':') {
                                parts.push(":");
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else if !text.is_empty() {
            parts.push(text);
        }
        if own_row {
            parts.insert(0, "#This Row");
        }
        let [mut rows, mut columns]: [Option<(u32, u32)>; 2] = [None, None];
        let mut to = false;
        for p in parts {
            let add = |r: Option<(u32, u32)>, a, b| Some(r.map_or((a, b), |(x, y): (u32, u32)| (x.min(a), y.max(b))));
            match &*p.to_ascii_lowercase() {
                ":" => to = true,
                "#all" => rows = add(rows, t.area.from.row, t.area.to.row),
                "#data" => rows = add(rows, top, bottom),
                "#headers" => rows = add(rows, t.area.from.row, t.area.from.row),
                "#totals" => rows = add(rows, t.area.to.row, t.area.to.row),
                "#this row" => rows = (here.0 == t.sheet && (top..=bottom).contains(&here.1.row)).then_some((here.1.row, here.1.row)),
                _ => {
                    let c = column(p)?;
                    columns = if to { columns.map(|(a, _)| (a.min(c), a.max(c))) } else { Some((c, c)) };
                }
            }
        }
        if own_row && rows.is_none() {
            return None;
        }
        (top, bottom) = rows.unwrap_or((top, bottom));
        (left, right) = columns.unwrap_or((left, right));
        Some((t.sheet, Area::new(At::new(top, left), At::new(bottom, right))))
    }

    /// Puts what somebody typed into a cell, a formula if it begins with `=`. Nothing is reckoned yet.
    pub fn put(&mut self, id: Id, text: &str) {
        let style = self.sheet(id.0).map_or(0, |s| s.style_at(id.1));
        let formula = text.strip_prefix('=').filter(|f| !f.is_empty()).and_then(|f| Self::work(f, false));
        let cell = match formula {
            Some(w) => Cell { style, value: Value::Empty, what: What::Formula(w.into()) },
            // The headings of a table are always words.
            None if self.now.tables.iter().any(|t| t.sheet == id.0 && t.has_headings && t.area.from.row == id.1.row && t.area.has(id.1)) => {
                Cell { style, value: if text.is_empty() { Value::Empty } else { Value::Text(text.into()) }, what: What::Plain }
            }
            None => {
                let typed = crate::typed::read(text, crate::times::this_year());
                let mut look = self.style_of(style).clone();
                // A pattern the person has chosen stays; one is only given where there was none.
                let style = match typed.format {
                    Some(f) if look.format.is_none() => {
                        (look.format, look.same) = (Some(f.into()), false);
                        self.style(look)
                    }
                    _ => style,
                };
                Cell { style, value: typed.value, what: What::Plain }
            }
        };
        self.set(id, cell);
    }

    /// Puts a cell there. Nothing is reckoned yet.
    pub fn set(&mut self, id: Id, cell: Cell) {
        self.version += 1;
        // What a formula elsewhere had filled is no longer its own.
        if let Some(anchor) = self.cell(id).and_then(|c| if let What::Filled(a) = c.what { Some(a) } else { None }) {
            self.unfill((id.0, anchor));
        }
        if self.filled(id).is_some_and(|a| !a.is_one()) {
            self.unfill(id);
        }
        let ties = matches!(cell.what, What::Formula(_)) || self.worked(id).is_some();
        if let Some(s) = self.now.sheets.iter_mut().find(|s| s.id == id.0) {
            Arc::make_mut(s).put(id.1, cell);
        }
        if ties {
            self.tie(id);
        }
    }

    // How things look

    /// The number of a style, which is made if there is none yet.
    pub fn style(&mut self, s: Style) -> u32 {
        if let Some(i) = self.by_style.get(&s) {
            return *i;
        }
        let i = self.styles.len() as u32;
        self.styles.push(s.clone());
        self.by_style.insert(s, i);
        i
    }

    pub fn style_of(&self, i: u32) -> &Style {
        self.styles.get(i as usize).unwrap_or(&self.styles[0])
    }

    pub fn styles(&self) -> &[Style] {
        &self.styles
    }

    pub fn style_at(&self, (sheet, at): Id) -> &Style {
        self.style_of(self.sheet(sheet).map_or(0, |s| s.style_at(at)))
    }

    /// A pattern, read once.
    pub fn format(&mut self, code: &Arc<str>) -> Arc<Format> {
        if let Some(f) = self.formats.get(code) {
            return f.clone();
        }
        let f = Arc::new(Format::read(code));
        self.formats.insert(code.clone(), f.clone());
        f
    }

    // Reckoning

    /// A formula as it is to stand in a cell.
    pub fn work(text: &str, old: bool) -> Option<Worked> {
        let formula = read(text).ok()?;
        Some(Worked { fills: (1, 1), fixed: None, foreign: false, formula, lifted: false, more: None, old })
    }

    /// What a formula looks at, and whether it has to be reckoned again each time.
    fn looks(&self, id: Id, e: &Expr, deep: usize, all: &mut Vec<(u32, Area)>, restless: &mut bool) {
        let mut inside = |e: &Expr| self.looks(id, e, deep, all, restless);
        match e {
            Expr::Place(n) | Expr::Spilled(n) => {
                if let Some(sheet) = n.sheet.as_ref().map_or(Some(id.0), |s| self.sheet_by_name(s)) {
                    all.push((sheet, n.area));
                }
            }
            Expr::Name(name) if deep < 20 => {
                if let Some(n) = self.name(id.0, name) {
                    self.looks(id, &n.formula.expr, deep + 1, all, restless);
                }
            }
            Expr::Table(t, inside) => all.extend(self.column_of_table(t, inside, id)),
            Expr::Minus(a) | Expr::Percent(a) | Expr::One(a) => inside(a),
            Expr::Two(_, a, b) | Expr::Span(a, b) => {
                inside(a);
                inside(b);
            }
            Expr::Call(name, given) => {
                // Where a place is does not hang on what is in it.
                let only_where = matches!(&**name, "ROW" | "ROWS" | "COLUMN" | "COLUMNS");
                given.iter().filter(|e| !only_where || !matches!(e, Expr::Place(_))).for_each(&mut inside);
                *restless |= is_restless(name);
                if deep < 20
                    && let Some(n) = self.name(id.0, name)
                {
                    self.looks(id, &n.formula.expr, deep + 1, all, restless);
                }
            }
            Expr::Is(_) | Expr::List(_) | Expr::Nothing | Expr::Name(_) => {}
        }
    }

    /// Notes what the formula in a cell looks at, if there is one.
    pub(crate) fn tie(&mut self, id: Id) {
        let Some(w) = self.worked(id).cloned() else { return self.ties.untie(id) };
        let (mut all, mut restless) = (vec![], false);
        self.looks(id, &w.formula.expr, 0, &mut all, &mut restless);
        if self.see(id) == &Value::Fault(Fault::Spill) {
            // Should what is in the way go away, it is tried again.
            let to = At::new((id.1.row + w.fills.0 - 1).min(ROWS - 1), (id.1.column + w.fills.1 - 1).min(COLUMNS - 1));
            all.extend(rest_of(Area { from: id.1, to }).into_iter().map(|a| (id.0, a)));
        }
        self.ties.tie(id, all);
        if restless {
            self.ties.restless.insert(id);
        }
    }

    /// Notes it for the whole workbook, as after reading a file. The values stay as they are.
    pub fn tie_all(&mut self) {
        self.ties = Ties::default();
        let all: Vec<Id> = self.formulas().collect();
        for id in all {
            self.tie(id);
        }
    }

    pub fn formulas(&self) -> impl Iterator<Item = Id> + '_ {
        self.now.sheets.iter().flat_map(|s| {
            s.rows.iter().flat_map(move |(r, row)| {
                row.cells.iter().filter(|(_, c)| matches!(c.what, What::Formula(_))).map(move |(c, _)| (s.id, At::new(*r, *c)))
            })
        })
    }

    pub fn reckon_all(&mut self) {
        let all = self.formulas().collect();
        self.reckon(all);
    }

    /// Reckons whatever follows from these cells, and those of them that are formulas themselves.
    pub fn reckon(&mut self, changed: Vec<Id>) {
        self.version += 1;
        let mut next = changed;
        for round in 0..12 {
            next = self.once(&next);
            if round == 0 || !next.is_empty() {
                // Those that may be other ones each time come last, when everything they could look at is right.
                next.extend(self.ties.restless.iter().copied());
            }
            if next.is_empty() || round > 0 && next.iter().all(|i| self.ties.restless.contains(i)) && round > 2 {
                break;
            }
        }
    }

    /// One time through. Gives back cells that were filled or emptied by the result of a formula elsewhere.
    fn once(&mut self, changed: &[Id]) -> Vec<Id> {
        // First, who may be concerned, and by how many of the others.
        let mut waits: HashMap<Id, u32> = HashMap::new();
        let mut queue: VecDeque<Id> = VecDeque::new();
        let mut seen: HashSet<Id> = HashSet::new();
        for id in changed {
            if seen.insert(*id) {
                queue.push_back(*id);
            }
        }
        while let Some(id) = queue.pop_front() {
            self.ties.lookers(id, |l| {
                *waits.entry(l).or_default() += 1;
                if seen.insert(l) {
                    queue.push_back(l);
                }
            });
        }
        // Then one after the other, each when all it looks at is right.
        let mut other: HashSet<Id> = changed.iter().copied().collect();
        let mut ready: VecDeque<Id> = changed.iter().copied().filter(|id| !waits.contains_key(id)).collect();
        let mut filled = vec![];
        let mut done: HashSet<Id> = HashSet::new();
        while let Some(id) = ready.pop_front() {
            if !done.insert(id) {
                continue;
            }
            // If nothing it looks at has become something else, neither has it.
            let moved = other.contains(&id);
            let moves = moved && (self.work_out(id, &mut filled) || changed.contains(&id) || self.worked(id).is_none());
            let ties = std::mem::take(&mut self.ties);
            ties.lookers(id, |l| {
                if moves {
                    other.insert(l);
                }
                if let Some(n) = waits.get_mut(&l) {
                    *n -= 1;
                    if *n == 0 {
                        ready.push_back(l);
                    }
                }
            });
            self.ties = ties;
        }
        // Whoever still waits looks at itself, by whatever detour.
        let round: Vec<Id> = waits.into_iter().filter(|(id, n)| *n > 0 && !done.contains(id)).map(|(id, _)| id).collect();
        for id in round {
            if self.worked(id).is_some_and(|w| !w.foreign) {
                self.write(id, Fault::Round.into());
            }
        }
        filled
    }

    fn write(&mut self, (sheet, at): Id, value: Value) {
        if let Some(s) = self.now.sheets.iter_mut().find(|s| s.id == sheet) {
            let s = Arc::make_mut(s);
            let mut cell = s.cell(at).cloned().unwrap_or_default();
            cell.value = value;
            s.put(at, cell);
        }
    }

    /// Reckons one formula. Tells whether its value is another one now.
    fn work_out(&mut self, id: Id, filled: &mut Vec<Id>) -> bool {
        let Some(w) = self.worked(id).cloned() else { return true };
        if w.foreign {
            return false;
        }
        let mut r = Reckon::new(self, id, w.old && w.fixed.is_none());
        let got = r.all(&w.formula.expr);
        let lifted = r.lifted;
        let grid = match &got {
            Got::Many(g) if !w.old || w.fixed.is_some() => Some(g.clone()),
            _ => None,
        };
        let first = match (&grid, got_value(&got)) {
            (Some(g), _) => shown(g.values[0].clone()),
            (None, v) => shown(v),
        };
        let had = self.filled(id).filter(|a| !a.is_one());
        let size = match (w.fixed, &grid) {
            (Some(f), _) => f,
            (None, Some(g)) => (g.rows as u32, g.columns as u32),
            _ => (1, 1),
        };
        let was = self.value(id);
        if had.is_none() && size == (1, 1) {
            let new = Worked { fills: size, lifted, ..(*w).clone() };
            if new != *w {
                self.set_worked(id, new);
            }
            let is_other = !same(&was, &first);
            if is_other {
                self.write(id, first);
                if was == Value::Fault(Fault::Spill) {
                    self.tie(id);
                }
            }
            return is_other;
        }
        self.fill(id, &w, lifted, size, grid.as_deref(), first, had, filled)
    }

    /// Takes back all a formula has filled but its own cell. It is to be reckoned again.
    pub(crate) fn unfill(&mut self, id: Id) {
        let Some((area, w)) = self.filled(id).zip(self.worked(id).cloned()) else { return };
        let Some(s) = self.now.sheets.iter_mut().find(|s| s.id == id.0).map(Arc::make_mut) else { return };
        for at in area.cells().filter(|c| *c != id.1) {
            if let Some(mut cell) = s.cell(at).filter(|c| c.what == What::Filled(id.1)).cloned() {
                (cell.value, cell.what) = (Value::Empty, What::Plain);
                s.put(at, cell);
            }
        }
        if let Some(mut cell) = s.cell(id.1).cloned() {
            cell.value = Fault::Spill.into();
            cell.what = What::Formula(w);
            s.put(id.1, cell);
        }
        self.tie(id);
    }

    fn set_worked(&mut self, (sheet, at): Id, w: Worked) {
        if let Some(s) = self.now.sheets.iter_mut().find(|s| s.id == sheet) {
            let s = Arc::make_mut(s);
            let mut cell = s.cell(at).cloned().unwrap_or_default();
            cell.what = What::Formula(w.into());
            s.put(at, cell);
        }
    }

    /// Writes a result of several values into the cells around, if they are free.
    #[allow(clippy::too_many_arguments)]
    fn fill(
        &mut self,
        id: Id,
        w: &Worked,
        lifted: bool,
        size: (u32, u32),
        grid: Option<&Grid>,
        first: Value,
        had: Option<Area>,
        filled: &mut Vec<Id>,
    ) -> bool {
        let (sheet, at) = id;
        let was = self.value(id);
        let fits = at.row + size.0 <= ROWS && at.column + size.1 <= COLUMNS;
        let to = At::new((at.row + size.0 - 1).min(ROWS - 1), (at.column + size.1 - 1).min(COLUMNS - 1));
        let area = Area { from: at, to };
        let own = |c: &Cell| c.what == What::Filled(at);
        let is_free = |b: &Book| {
            let Some(s) = b.sheet(sheet) else { return false };
            let in_way = s.rows.range(area.from.row..=area.to.row).any(|(r, row)| {
                let from = row.cells.partition_point(|c| c.0 < area.from.column);
                let mut cells = row.cells[from..].iter().take_while(|c| c.0 <= area.to.column);
                cells.any(|(c, cell)| At::new(*r, *c) != at && !own(cell) && (!cell.value.is_empty() || cell.what != What::Plain))
            });
            !in_way && !s.merged.iter().any(|m| m.meets(&area))
        };
        let goes = fits && is_free(self);
        let value = |r: u32, c: u32| shown(grid.map_or_else(|| first.clone(), |g| g.wide(r as usize, c as usize)));
        let mut new: Vec<(At, Value)> = vec![];
        if goes {
            new.extend(area.cells().filter(|c| *c != at).map(|c| (c, value(c.row - at.row, c.column - at.column))));
        }
        self.set_worked(id, Worked { fills: size, lifted, ..w.clone() });
        let Some(s) = self.now.sheets.iter_mut().find(|s| s.id == sheet).map(Arc::make_mut) else { return false };
        for old in had.into_iter().flat_map(Area::cells).filter(|c| *c != at && !(goes && area.has(*c))) {
            if let Some(mut cell) = s.cell(old).filter(|c| own(c)).cloned() {
                (cell.value, cell.what) = (Value::Empty, What::Plain);
                s.put(old, cell);
                filled.push((sheet, old));
            }
        }
        for (place, v) in new {
            let mut cell = s.cell(place).cloned().unwrap_or_default();
            if !same(&cell.value, &v) || cell.what == What::Plain {
                (cell.value, cell.what) = (v, What::Filled(at));
                s.put(place, cell);
                filled.push((sheet, place));
            }
        }
        let first = if goes { first } else { Fault::Spill.into() };
        // Whoever asks for all of it is concerned by how much that is.
        let is_other = !same(&was, &first) || w.fills != size;
        self.write(id, first);
        if !goes || was == Value::Fault(Fault::Spill) {
            self.tie(id);
        }
        is_other
    }
}

/// Whether two names are one, large letters or small.
fn alike(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || !(a.is_ascii() && b.is_ascii()) && a.to_lowercase() == b.to_lowercase()
}

fn got_value(g: &Got) -> Value {
    match g {
        Got::One(v) => v.clone(),
        Got::Many(g) => g.values[0].clone(),
        _ => Fault::Value.into(),
    }
}

/// A formula never comes to nothing: what is empty is shown as 0.
fn shown(v: Value) -> Value {
    if v.is_empty() { Value::Number(0.) } else { v }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.to_bits() == b.to_bits() || a == b,
        _ => a == b,
    }
}

/// In a table's formula, a `'` stands before what would mean something else.
fn plain_name(name: &str) -> String {
    let mut skip = false;
    name.chars()
        .filter(|c| {
            let is = *c == '\'' && !skip;
            skip = is;
            !is
        })
        .collect()
}

/// Whether every function in it is known here.
pub fn is_known(book: &Book, sheet: u32, e: &Expr, names: &mut Vec<Arc<str>>) -> bool {
    match e {
        Expr::Minus(a) | Expr::Percent(a) | Expr::One(a) => is_known(book, sheet, a, names),
        Expr::Two(_, a, b) | Expr::Span(a, b) => is_known(book, sheet, a, names) && is_known(book, sheet, b, names),
        Expr::Call(name, given) => {
            if matches!(&**name, "LET" | "LAMBDA") {
                names.extend(given.iter().filter_map(|g| if let Expr::Name(n) = g { Some(n.clone()) } else { None }));
            }
            let known = functions().contains_key(&**name) || book.name(sheet, name).is_some() || names.iter().any(|n| n.eq_ignore_ascii_case(name));
            known && given.iter().all(|g| is_known(book, sheet, g, names))
        }
        _ => true,
    }
}
