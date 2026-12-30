//! The cells a person works on: what is chosen, what is typed, and what each key does.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Action, App, Bounds, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable, IntoElement, Pixels, Point, Render,
    UTF16Selection, Window, div, point, prelude::*, px,
};
use iceoff_calc::{
    Across, Area, At, Book, COLUMNS, Clip, Down, Dressed, Format, Id, Move, Only, ROWS, Rule, Rules, Sheet, Style, Sum, Value, What, When, Worry,
};
use iceoff_doc::{Place, Reach, Trait};

use super::paint::{Drawn, Grid};
use super::plan::{POINT, Plan, digits};
use super::typing::{EM, Typing, words};
use crate::look::Light;
use crate::words as say;
use crate::writer::{Do, Go, Way, bytes_of};

/// What only cells know.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = cells, no_json)]
pub enum Cell {
    /// All rows or columns that are chosen a part of.
    Whole {
        rows: bool,
    },
    PutIn {
        rows: bool,
    },
    TakeOut {
        rows: bool,
    },
    /// The first row or column that is chosen, again in the others.
    Again {
        down: bool,
    },
    Sum,
    Today,
    Now,
    Edit,
    /// Colours, lines and patterns, not what is in the cells.
    Clear,
    /// Letters that are not on their way out of the cell.
    NewLine,
    Fill(Option<iceoff_calc::Ink>),
    Ink(Option<iceoff_calc::Ink>),
    Across(Across),
    Down(Down),
    Wrap,
    Merge,
    Format(Option<&'static str>),
    /// More digits behind the point, or fewer.
    Places(i8),
    Edges(Edges),
    Size(i8),
    /// In tenths of a point.
    SizeTo(u16),
    Sort {
        down: bool,
    },
    Freeze,
    /// Asks which rows are to be seen.
    Sieve,
    /// Asks what some cells are chosen from.
    Pick,
    /// Opens the list of a cell.
    Choose,
    /// Asks what is to be marked.
    Mark,
    /// Offers charts.
    Draw,
    /// Only rows with what is in this cell, or all of them again.
    Alike,
    Every,
    /// Looks for a whole table: headings, lines, numbers and sums.
    Dress,
    Hide {
        rows: bool,
    },
    Show {
        rows: bool,
    },
    NextSheet(i8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edges {
    None,
    All,
    Around,
    Under,
    Over,
}

pub enum Told {
    Changed,
    Say(String),
    Menu(Point<Pixels>),
    /// Which rows of a table are to be seen: its place, and the column.
    Sieve(Area, u32),
    /// What these cells are chosen from is to be said.
    Pick(Area),
    /// What in these cells is to be marked.
    Mark(Area),
    /// Which charts could be made of a table.
    Draw(super::draw::Table),
    /// The title of a chart is to be typed.
    Title(u32),
    /// The name of a sheet, or which one is shown, is another.
    Sheet,
}

/// What the mouse is holding.
#[derive(Clone, Copy, PartialEq)]
pub enum Hold {
    Cells,
    Rows,
    Columns,
    /// The corner by which cells go on.
    Corner,
    /// The edge of the chosen cells, by which they are moved, and where in them it was taken.
    Edge(At, At),
    /// The width of a column, or the height of a row: which, where the mouse was, and how wide it was then.
    Size {
        rows: bool,
        which: u32,
        from: f32,
        was: f32,
    },
    /// Cells for the formula that is being typed.
    Pick,
    Letters,
    /// A chart or a picture, by which corner, where the mouse took it and where it was.
    Figure {
        grip: super::figure::Grip,
        from: (f64, f64),
        was: [f64; 4],
    },
    Bar {
        rows: bool,
        off: f32,
    },
}

/// What is written into a cell for a chart, with the number of its style.
enum Note {
    Text(String, u32),
    Formula(String, u32),
}

type Worries = HashMap<Id, Option<Rc<Worry>>>;
/// For which version, sheet and cells it is, the sum, and how it is written.
type Summed = (u64, u32, Vec<Area>, Sum, Arc<Format>);

pub struct Cells {
    pub book: Book,
    pub sheet: u32,
    pub focus: FocusHandle,
    pub light: Light,
    pub view: Bounds<Pixels>,
    pub zoom: f32,
    /// How far each sheet is scrolled.
    scrolls: HashMap<u32, (f64, f64)>,
    /// The cell that is typed into.
    pub anchor: At,
    /// What is chosen goes from one corner to the other.
    pub from: At,
    pub head: At,
    /// Others, chosen before with a key held.
    pub others: Vec<Area>,
    pub typing: Option<Typing>,
    plan: RefCell<Option<(u64, u32, Rc<Plan>)>>,
    pub drawn: RefCell<HashMap<At, Rc<Drawn>>>,
    formats: RefCell<HashMap<Arc<str>, Arc<Format>>>,
    pub hold: Option<Hold>,
    /// Where cells would go if the mouse were let go now.
    pub goes_to: Option<Area>,
    pub clip: Option<(Clip, String)>,
    /// The column where the row was begun, for Enter after some tabs.
    begun: Option<u32>,
    pub mouse: Point<Pixels>,
    scrolling: Option<gpui::Task<()>>,
    /// Where the line over the sheet is, for the mouse and the input method.
    pub line: Bounds<Pixels>,
    /// Where picking cells for a formula began.
    pick_from: Option<At>,
    /// Cells that are likely wrong, as far as they were looked at, for one version of the book.
    worries: RefCell<(u64, Worries)>,
    used: std::cell::Cell<Option<(u64, u32, Option<Area>)>>,
    said: RefCell<Option<(u64, Id, Option<String>)>>,
    /// What a filter would be on, for the cell the mouse is over.
    table: RefCell<Option<(u64, Id, Option<Area>)>>,
    /// How cells look by the rules of the sheet.
    rules: RefCell<(u64, u32, Rules)>,
    /// Rows that no longer are what is asked for.
    missed: std::cell::Cell<Option<(u64, u32, usize)>>,
    /// What is chosen adds up to, and how that is written.
    summed: RefCell<Option<Summed>>,
    /// Those a person has looked at and left as they are.
    pub fine: HashSet<Id>,
    /// The line in which the AI is asked, while there is one, and how many there have been.
    pub asking: Option<super::wish::Ask>,
    pub asks: u64,
    /// What it has changed.
    pub fresh: Option<super::wish::Fresh>,
    /// The chart or picture that is chosen.
    pub figure: Option<u32>,
    /// Where it is while the mouse has it.
    pub moving: Option<(u32, [f64; 4])>,
    pub figures: RefCell<super::figure::Figures>,
    /// One that was copied, and the picture that lies on the clipboard for it.
    figure_clip: Option<(iceoff_calc::Drawing, Vec<u8>)>,
}

impl EventEmitter<Told> for Cells {}

impl Focusable for Cells {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The least and the most a sheet is made larger.
const ZOOMS: [f32; 12] = [0.5, 0.6, 0.7, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5];

impl Cells {
    pub fn new(book: Book, light: Light, cx: &mut Context<Self>) -> Self {
        let shown =
            book.sheets().get(book.sight).filter(|s| !s.hidden && !s.is_other).or_else(|| book.sheets().iter().find(|s| !s.hidden && !s.is_other));
        let sheet = shown.map_or(0, |s| s.id);
        let (chosen, zoom) = shown.map_or((Area::default(), 1.), |s| (s.chosen, s.zoom.map_or(1., |z| f32::from(z) / 100.).clamp(0.5, 2.5)));
        Self {
            anchor: chosen.from,
            asking: None,
            asks: 0,
            fresh: None,
            begun: None,
            book,
            clip: None,
            drawn: RefCell::default(),
            focus: cx.focus_handle(),
            formats: RefCell::default(),
            from: chosen.from,
            goes_to: None,
            head: chosen.to,
            hold: None,
            light,
            line: Bounds::default(),
            mouse: Point::default(),
            others: vec![],
            pick_from: None,
            plan: RefCell::default(),
            scrolling: None,
            scrolls: HashMap::new(),
            sheet,
            typing: None,
            view: Bounds::default(),
            worries: RefCell::default(),
            figure: None,
            figure_clip: None,
            figures: RefCell::default(),
            fine: HashSet::new(),
            moving: None,
            used: std::cell::Cell::default(),
            said: RefCell::default(),
            summed: RefCell::default(),
            table: RefCell::default(),
            rules: RefCell::default(),
            missed: std::cell::Cell::default(),
            zoom,
        }
    }

    // What is where

    pub fn s(&self) -> &Sheet {
        self.book.sheet(self.sheet).unwrap_or_else(|| &self.book.sheets()[0])
    }

    pub fn plan(&self) -> Rc<Plan> {
        let version = self.book.version();
        let mut kept = self.plan.borrow_mut();
        if let Some((v, s, p)) = &*kept
            && (*v, *s) == (version, self.sheet)
        {
            return p.clone();
        }
        let p = Rc::new(Plan::of(self.s(), self.book.digit.unwrap_or(7.)));
        *kept = Some((version, self.sheet, p.clone()));
        p
    }

    /// What the rules of the sheet make of a cell.
    pub fn dressed(&self, at: At) -> Option<Arc<Dressed>> {
        if !self.s().rules.iter().any(|r| r.has(at)) {
            return None;
        }
        let mut kept = self.rules.borrow_mut();
        if (kept.0, kept.1) != (self.book.version(), self.sheet) {
            *kept = (self.book.version(), self.sheet, Rules::default());
        }
        kept.2.at(&self.book, self.sheet, at)
    }

    pub fn format(&self, code: &Arc<str>) -> Arc<Format> {
        self.formats.borrow_mut().entry(code.clone()).or_insert_with(|| Arc::new(Format::read(code))).clone()
    }

    pub fn style(&self) -> &Style {
        self.book.style_at((self.sheet, self.anchor))
    }

    /// All that is chosen last, with every merged cell whole.
    pub fn chosen(&self) -> Area {
        self.whole(Area::new(self.from, self.head))
    }

    pub fn whole(&self, mut a: Area) -> Area {
        let merged = &self.s().merged;
        while let Some(m) = merged.iter().find(|m| m.meets(&a) && a.with(m) != a) {
            a = a.with(m);
        }
        a
    }

    pub fn all_chosen(&self) -> Vec<Area> {
        self.others.iter().copied().chain([self.chosen()]).collect()
    }

    pub fn here(&self) -> Id {
        (self.sheet, self.anchor)
    }

    /// The value of a cell as it is to be typed over.
    pub fn source(&self, id: Id) -> String {
        if let Some(f) = self.book.formula(id) {
            return format!("={}", f.text);
        }
        let style = self.book.style_at(id);
        match self.book.see(id) {
            Value::Number(n) => {
                let format = style.format.as_ref().map(|f| self.format(f));
                match format {
                    Some(f) if f.is_moment() => {
                        let code = match (n.floor() != 0., n.fract() != 0.) {
                            (true, true) => "yyyy/m/d h:mm:ss",
                            (true, false) => "yyyy/m/d",
                            _ => "h:mm:ss",
                        };
                        Format::read(code).show(&Value::Number(*n), 30).text
                    }
                    Some(f) if f.is_percent() => iceoff_calc::general(n * 100., 17) + "%",
                    _ => iceoff_calc::general(*n, 17),
                }
            }
            // What would be read as a number, but is not one.
            Value::Text(t) if matches!(iceoff_calc::typed(t, 2000).value, Value::Number(_) | Value::Bool(_)) || t.starts_with('=') => format!("'{t}"),
            v => v.to_string(),
        }
    }

    /// What is likely wrong with a cell.
    pub fn worry(&self, id: Id) -> Option<Rc<Worry>> {
        if self.fine.contains(&id) {
            return None;
        }
        let mut kept = self.worries.borrow_mut();
        if kept.0 != self.book.version() {
            *kept = (self.book.version(), HashMap::new());
        }
        kept.1.entry(id).or_insert_with(|| self.book.worry(id).map(Rc::new)).clone()
    }

    /// The area of the sheet in which there is anything.
    fn used(&self) -> Option<Area> {
        let now = (self.book.version(), self.sheet);
        if let Some(u) = self.used.get().filter(|u| (u.0, u.1) == now) {
            return u.2;
        }
        let a = self.s().used();
        self.used.set(Some((now.0, now.1, a)));
        a
    }

    /// The formula of the cell that is typed into, in words.
    pub fn said(&self) -> Option<String> {
        let (version, id) = (self.book.version(), self.here());
        let mut kept = self.said.borrow_mut();
        if kept.as_ref().is_none_or(|k| (k.0, k.1) != (version, id)) {
            *kept = Some((version, id, super::names::in_words(&self.book, id)));
        }
        kept.as_ref().and_then(|k| k.2.clone())
    }

    /// What all that is chosen adds up to, in the pattern of its first number.
    /// While not all rows are seen, what one cell is in is worth adding up: its column, as far as it is seen.
    pub fn seen_column(&self) -> Option<Area> {
        if !self.chosen().is_one() || !self.others.is_empty() {
            return None;
        }
        let at = self.anchor;
        let f = self.s().filters.iter().find(|f| f.is_on() && (f.area.from.column..=f.area.to.column).contains(&at.column))?;
        let is_near = at.row >= f.area.from.row && at.row <= f.area.to.row + 3;
        is_near.then(|| Area { from: At::new(f.area.from.row + 1, at.column), to: At::new(f.area.to.row, at.column) })
    }

    pub fn sum_chosen(&self) -> (Sum, Arc<Format>) {
        let areas = self.seen_column().map_or_else(|| self.all_chosen(), |a| vec![a]);
        let version = self.book.version();
        let mut kept = self.summed.borrow_mut();
        if let Some(k) = kept.as_ref().filter(|k| k.0 == version && k.1 == self.sheet && k.2 == areas) {
            return (k.3, k.4.clone());
        }
        let sum = self.book.sum_of(self.sheet, &areas);
        let used = self.used().unwrap_or_default();
        let first = areas.iter().filter_map(|a| a.within(&used)).flat_map(|a| a.cells().take(2000)).map(|at| (self.sheet, at));
        let mut formats = first
            .filter(|id| matches!(self.book.see(*id), Value::Number(_)))
            .map(|id| self.book.style_at(id).format.as_ref().map(|f| self.format(f)).unwrap_or_default());
        let format = formats.find(|f| !f.is_moment()).unwrap_or_default();
        *kept = Some((version, self.sheet, areas, sum, format.clone()));
        (sum, format)
    }

    pub fn mend(&mut self, cx: &mut Context<Self>) {
        let id = self.here();
        self.drawn.borrow_mut().clear();
        self.change(cx, |b| b.mend(id));
    }

    // Moving

    pub fn scroll(&self) -> (f64, f64) {
        self.scrolls.get(&self.sheet).copied().unwrap_or_default()
    }

    /// How far it can be scrolled: past the last cell with something in it, and past what is chosen.
    pub fn most(&self) -> (f64, f64) {
        let p = self.plan();
        let used = self.used().unwrap_or_default().to;
        let (w, h) = self.room();
        let (fw, fh) = self.frozen();
        let x = p.left((used.column.max(self.head.column).min(COLUMNS - 3) + 3).min(COLUMNS)) + 80.;
        let y = p.top((used.row.max(self.head.row).min(ROWS - 12) + 12).min(ROWS)) + 40.;
        // What lies over the cells is to be reached too.
        let (mut x, mut y) = (x, y);
        for r in self.s().drawings.iter().map(|d| self.rect(d)) {
            (x, y) = (x.max(r[0] + r[2] + 60.), y.max(r[1] + r[3] + 60.));
        }
        ((x - fw - (w - fw)).max(0.), (y - fh - (h - fh)).max(0.))
    }

    /// The width and height of what is frozen.
    pub fn frozen(&self) -> (f64, f64) {
        let (rows, columns) = self.s().frozen;
        let p = self.plan();
        (p.left(columns), p.top(rows))
    }

    /// How much of the sheet there is room for, in its own steps.
    pub fn room(&self) -> (f64, f64) {
        let s = self.view.size;
        (
            (f64::from(s.width) - f64::from(self.side())) / f64::from(self.zoom),
            (f64::from(s.height) - f64::from(super::paint::HEAD)) / f64::from(self.zoom),
        )
    }

    /// The width of the numbers beside the rows.
    pub fn side(&self) -> f32 {
        let last = self.plan().row_at(self.scroll().1 + 3000.) + 1;
        (last.to_string().len().max(2) as f32 * 7.6 + 22.).max(44.)
    }

    pub fn scroll_to(&mut self, x: f64, y: f64) {
        let most = self.most();
        self.scrolls.insert(self.sheet, (x.clamp(0., most.0.max(0.)), y.clamp(0., most.1.max(0.))));
    }

    /// Brings a cell into sight.
    pub fn show(&mut self, at: At) {
        let p = self.plan();
        let (x, y, w, h) = p.area(self.s().merge_at(at).unwrap_or(at.into()));
        let (fw, fh) = self.frozen();
        let (rw, rh) = self.room();
        let (mut sx, mut sy) = self.scroll();
        let (rows, columns) = self.s().frozen;
        if at.column >= columns {
            if x - sx < fw {
                sx = x - fw;
            } else if x + w - sx > rw - 14. {
                sx = (x + w - rw + 14.).min(x - fw);
            }
        }
        if at.row >= rows {
            if y - sy < fh {
                sy = y - fh;
            } else if y + h - sy > rh - 14. {
                sy = (y + h - rh + 14.).min(y - fh);
            }
        }
        self.scroll_to(sx, sy);
    }

    pub fn choose(&mut self, at: At, keep: bool, cx: &mut Context<Self>) {
        if !keep {
            self.others.clear();
            self.anchor = at;
            if let Some(m) = self.s().merge_at(at) {
                self.anchor = m.from;
            }
            self.from = self.anchor;
        }
        self.head = at;
        self.show(at);
        cx.notify();
    }

    pub fn choose_area(&mut self, a: Area, cx: &mut Context<Self>) {
        self.others.clear();
        (self.anchor, self.from, self.head) = (a.from, a.from, a.to);
        cx.notify();
    }

    fn step(&self, from: At, way: Way) -> At {
        let p = self.plan();
        let s = self.s();
        let m = s.merge_at(from).unwrap_or(from.into());
        let page = |down: bool| {
            let (_, h) = self.room();
            let (_, fh) = self.frozen();
            let y = p.top(from.row) + if down { h - fh - 30. } else { -(h - fh - 30.) };
            At::new(p.row_at(y.max(0.)), from.column)
        };
        match way {
            Way::Left => At::new(from.row, p.seen(m.from.column.saturating_sub(1), false, true)),
            Way::Right => At::new(from.row, p.seen((m.to.column + 1).min(COLUMNS - 1), false, false)),
            Way::Up => At::new(p.seen(m.from.row.saturating_sub(1), true, true), from.column),
            Way::Down => At::new(p.seen((m.to.row + 1).min(ROWS - 1), true, false), from.column),
            Way::WordLeft => s.jump(from, 0, -1),
            Way::WordRight => s.jump(from, 0, 1),
            Way::ParaStart => s.jump(from, -1, 0),
            Way::ParaEnd => s.jump(from, 1, 0),
            Way::LineStart => At::new(from.row, p.seen(s.frozen.1, false, false)),
            Way::LineEnd => {
                At::new(from.row, s.rows.get(&from.row).and_then(|r| r.cells.iter().rfind(|c| !c.1.value.is_empty())).map_or(from.column, |c| c.0))
            }
            Way::PageUp => page(false),
            Way::PageDown => page(true),
            Way::Start => At::default(),
            Way::End => self.used().map_or(from, |u| u.to),
        }
    }

    pub fn go(&mut self, &Go { way, keep }: &Go, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = &self.typing {
            let picks = t.picked.is_some() || t.wants_place();
            let plain = matches!(way, Way::Left | Way::Right | Way::Up | Way::Down | Way::WordLeft | Way::WordRight | Way::ParaStart | Way::ParaEnd);
            let n = self.choosing().map_or_else(|| self.offers(cx).len(), |c| c.len());
            if n > 0 && matches!(way, Way::Up | Way::Down) {
                if let Some(t) = &mut self.typing {
                    t.offer = if way == Way::Down { (t.offer + 1) % n } else { (t.offer + n - 1) % n };
                }
                return cx.notify();
            }
            // Cells for the formula, without letting go of the keys.
            if picks && plain && t.fresh {
                let (sheet, area) = t.picked.as_ref().map_or((self.sheet, Area::from(t.id.1)), |p| (p.1, p.2));
                let from = if keep { area } else { area.from.into() };
                let next = self.step(if keep { from.to } else { from.from }, way);
                let new = if keep { Area { from: from.from, to: next } } else { next.into() };
                if sheet == self.sheet {
                    self.pick(new, cx);
                    self.show(next);
                }
                return;
            }
            if t.fresh && !t.in_line && plain && !keep && !t.is_formula() {
                self.enter(cx);
                let to = self.step(self.anchor, way);
                return self.choose(to, false, cx);
            }
            return self.go_in_words(way, keep, window, cx);
        }
        self.begun = None;
        let from = if keep { self.head } else { self.anchor };
        let to = self.step(from, way);
        self.choose(to, keep, cx);
    }

    fn go_in_words(&mut self, way: Way, keep: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(t) = &mut self.typing else { return };
        t.fresh = false;
        t.picked = None;
        t.editor.settle();
        let (selection, head) = (t.editor.selection(), t.editor.head());
        let to = match way {
            Way::Left if !keep && !selection.is_caret() => selection.ends().0,
            Way::Right if !keep && !selection.is_caret() => selection.ends().1,
            Way::Left => t.editor.back(head, Reach::Letter),
            Way::Right => t.editor.forth(head, Reach::Letter),
            Way::WordLeft => t.editor.back(head, Reach::Word),
            Way::WordRight => t.editor.forth(head, Reach::Word),
            Way::Up | Way::Down => {
                let w = words(t.rich(), EM, 9999., window);
                let a = w.caret(head.at, false);
                let y = a.y + a.h / 2. + if way == Way::Up { -w.line_height() } else { w.line_height() };
                if y < 0. {
                    Place::default()
                } else if y > w.height() {
                    t.editor.end()
                } else {
                    Place { at: w.place(a.x, y).0, ..Place::default() }
                }
            }
            Way::PageDown | Way::End | Way::LineEnd | Way::ParaEnd => t.editor.end(),
            _ => Place::default(),
        };
        t.editor.go(to, keep);
        cx.notify();
    }

    // Typing

    /// Begins to type into the cell: with what is in it, or with nothing.
    pub fn edit(&mut self, text: Option<&str>, cx: &mut Context<Self>) {
        let id = self.here();
        if let Some(What::Filled(from)) = self.book.cell(id).map(|c| c.what.clone()) {
            cx.emit(Told::Say(say::filled_from(&from.to_string())));
            return;
        }
        let was = self.source(id);
        self.typing = Some(Typing::new(id, text.unwrap_or(&was), text.is_some()));
        self.show(self.anchor);
        cx.notify();
    }

    fn pick(&mut self, area: Area, cx: &mut Context<Self>) {
        let area = self.whole(area);
        let own = self.typing.as_ref().map(|t| t.id.0);
        let sheet = if own == Some(self.sheet) { String::new() } else { iceoff_calc::sheet_name(&self.s().name) + "!" };
        let name = format!("{sheet}{area}");
        let id = self.sheet;
        if let Some(t) = &mut self.typing {
            t.pick(id, area, &name);
        }
        cx.notify();
    }

    /// Takes what was typed into the cell. False if it is a formula that cannot be read, which stays open.
    pub fn enter(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(mut t) = self.typing.take() else { return true };
        t.editor.settle();
        let id = t.id;
        self.sheet = id.0;
        let mut text = t.text().to_owned();
        if text == self.source(id) {
            cx.notify();
            return true;
        }
        if t.is_formula() && text.trim().len() > 1 {
            match self.formula(&text, id) {
                Ok(f) => text = f,
                Err((at, why)) => {
                    let at = at.min(t.text().len());
                    t.editor.go(Place { at, ..Place::default() }, false);
                    (t.fresh, t.picked) = (false, None);
                    self.typing = Some(t);
                    cx.emit(Told::Say(why));
                    cx.notify();
                    return false;
                }
            }
        }
        let grows = self.book.cell(id).is_none_or(|c| c.value.is_empty());
        self.change(cx, move |b| {
            b.put(id, &text);
            if b.style_at(id).format.is_none()
                && let Some(f) = b.format_from(id)
            {
                b.look(id.0, id.1.into(), |s| s.format = Some(f.clone()));
            }
            let mut all = vec![id];
            // The formulas of the rows above go on in a new row.
            if grows && !b.see(id).is_empty() {
                b.stretch(id);
                for (at, f) in b.follow(id) {
                    let style = b.sheet(id.0).and_then(|s| s.cell(At::new(at.row - 1, at.column))).map_or(0, |c| c.style);
                    if let Some(w) = Book::work(&f.text, false) {
                        b.set((id.0, at), iceoff_calc::Cell { style, value: Value::Empty, what: What::Formula(w.into()) });
                        all.push((id.0, at));
                    }
                }
            }
            all
        });
        self.fit(id);
        true
    }

    /// A formula as somebody writes one, as it can be reckoned with: signs as wide as Chinese ones, `×`, headings, a bracket that is not closed.
    fn formula(&self, text: &str, id: Id) -> Result<String, (usize, String)> {
        let mut made = String::new();
        let mut quoted = false;
        for c in text.chars() {
            quoted ^= c == '"' || c == '＂' || c == '“' || c == '”';
            made.push_str(&match c {
                '“' | '”' | '＂' => "\"".to_owned(),
                _ if quoted => c.to_string(),
                '×' => "*".into(),
                '÷' => "/".into(),
                '−' | '–' => "-".into(),
                '≥' => ">=".into(),
                '≤' => "<=".into(),
                '≠' => "<>".into(),
                '、' => ",".into(),
                c => iceoff_calc::narrow(&c.to_string()),
            });
        }
        let mut f = made.trim_start().trim_start_matches('=').to_owned();
        f = super::names::in_english(&f);
        if let Some(named) = self.book.from_words(&f, id) {
            f = named;
        }
        let read = iceoff_calc::read(&f).or_else(|wrong| {
            // Brackets at the end are easily left out.
            let open = f.matches('(').count().saturating_sub(f.matches(')').count());
            if open == 0 {
                return Err(wrong);
            }
            iceoff_calc::read(&format!("{f}{}", ")".repeat(open))).map_err(|_| wrong)
        });
        match read {
            Ok(f) => Ok(format!("={}", super::names::neat(&f))),
            Err(w) => Err((w.at + 1, say::wrong_formula(w.why))),
        }
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if self.typing.take().is_none() {
            self.clip = None;
            self.others.clear();
            (self.from, self.head) = (self.anchor, self.anchor);
        }
        cx.notify();
    }

    /// After typing, goes on: within what is chosen if that is more than one cell, else to the next one.
    fn go_on(&mut self, down: bool, back: bool, cx: &mut Context<Self>) {
        let a = self.chosen();
        let several = !a.is_one() && self.s().merge_at(self.anchor) != Some(a);
        if several {
            let (rows, columns) = (a.rows(), a.columns());
            let (r, c) = (self.anchor.row - a.from.row, self.anchor.column - a.from.column);
            let n = rows * columns;
            let i = if down { c * rows + r } else { r * columns + c };
            let i = if back { (i + n - 1) % n } else { (i + 1) % n };
            let at = if down { At::new(i % rows, i / rows) } else { At::new(i / columns, i % columns) };
            self.anchor = At::new(a.from.row + at.row, a.from.column + at.column);
            self.show(self.anchor);
            return cx.notify();
        }
        let from = self.anchor;
        if !down {
            self.begun.get_or_insert(from.column);
        }
        let way = match (down, back) {
            (true, false) => Way::Down,
            (true, true) => Way::Up,
            (false, false) => Way::Right,
            (false, true) => Way::Left,
        };
        let mut to = self.step(from, way);
        if down && let Some(c) = self.begun.take() {
            to.column = c;
        }
        self.choose(to, false, cx);
    }

    // Changing

    /// Does something to the book as a step that can be taken back.
    pub fn change(&mut self, cx: &mut Context<Self>, does: impl FnOnce(&mut Book) -> Vec<Id>) {
        self.book.step(does);
        cx.emit(Told::Changed);
        cx.notify();
    }

    fn turned(&mut self, place: Option<(u32, Area)>, cx: &mut Context<Self>) {
        self.drawn.borrow_mut().clear();
        if self.book.sheet(self.sheet).is_none() {
            self.sheet = self.book.sheets()[0].id;
        }
        if let Some((sheet, area)) = place {
            self.sheet = sheet;
            self.choose_area(area, cx);
            self.show(area.from);
        }
        cx.emit(Told::Sheet);
        cx.emit(Told::Changed);
        cx.notify();
    }

    /// Makes room for what was just typed: a column nobody has set wide enough for a number, a row high enough for all lines.
    pub fn fit(&mut self, id: Id) {
        let Some(s) = self.book.sheet(id.0) else { return };
        let at = id.1;
        if s.merge_at(at).is_some() {
            return;
        }
        let set = s.column(at.column).is_some_and(|c| c.width.is_some());
        let digit = self.book.digit.unwrap_or(7.);
        if let (Value::Number(_), false) = (self.book.see(id), set) {
            let style = self.book.style_at(id);
            let text = self.shown(id, 11);
            let em = f32::from(style.size.or(self.book.usual.as_ref().map(|u| u.1)).unwrap_or(110)) / 10. * POINT;
            let need = text.chars().map(|c| if crate::look::is_wide(c) { em } else { em * 0.6 }).sum::<f32>() + 14.;
            let now = self.plan().wide(at.column) as f32;
            if need > now
                && let Some(s) = self.book.sheet_mut(id.0)
            {
                s.set_width(at.column, at.column, Some(digits(need.ceil(), digit)));
            }
        }
    }

    /// Makes columns nobody has set as wide as what is in them. They are written with the next change, and not for this alone.
    pub fn fit_all(&mut self) {
        let digit = self.book.digit.unwrap_or(7.);
        let mut new = vec![];
        for s in self.book.sheets().iter().filter(|s| !s.is_other) {
            let usual = f64::from(s.column_width.unwrap_or(9.));
            let mut need: HashMap<u32, f32> = HashMap::new();
            for (r, row) in s.rows.iter().take(1500) {
                for (i, (c, cell)) in row.cells.iter().enumerate() {
                    let at = At::new(*r, *c);
                    // Words may lie over the next cell if that is empty, and long ones go on in the next line.
                    let is_words = matches!(cell.value, Value::Text(_));
                    let next = row.cells.get(i + 1).is_some_and(|n| n.0 == c + 1 && !n.1.value.is_empty());
                    if !matches!(cell.value, Value::Number(_)) && !(is_words && next && !self.book.style_of(cell.style).wraps) {
                        continue;
                    }
                    if s.column(*c).is_some_and(|k| k.width.is_some()) || s.merge_at(at).is_some() {
                        continue;
                    }
                    let em = self.em(self.book.style_of(cell.style));
                    let wide = self.shown((s.id, at), 11).chars().map(|c| if crate::look::is_wide(c) { em } else { em * 0.62 }).sum::<f32>()
                        + 2. * super::paint::PAD;
                    let most = need.entry(*c).or_default();
                    *most = most.max(if is_words { wide.min(230.) } else { wide });
                }
            }
            new.extend(need.into_iter().map(|(c, w)| (s.id, c, digits(w.ceil(), digit))).filter(|n| f64::from(n.2) > usual));
        }
        for (id, c, w) in new {
            if let Some(s) = self.book.sheet_mut(id) {
                s.set_width(c, c, Some(w));
            }
        }
    }

    /// How high rows come out with what is in them, for those nobody has set.
    pub fn fit_rows(&mut self, rows: Range<u32>, window: &Window) {
        let plan = self.plan();
        let usual = (self.s().row_height.unwrap_or(15.) * POINT).round();
        let mut new: Vec<(u32, Option<f32>)> = vec![];
        for r in rows {
            let Some(row) = self.s().rows.get(&r).filter(|r| r.height.is_none()) else { continue };
            let mut need: f32 = 0.;
            for (c, cell) in &row.cells {
                let style = self.book.style_of(cell.style);
                if cell.value.is_empty() || self.s().merge_at(At::new(r, *c)).is_some() {
                    continue;
                }
                let em = self.em(style);
                let mut high = em * 1.38 + 2.;
                if (style.wraps || matches!(&cell.value, Value::Text(t) if t.contains('\n'))) && matches!(cell.value, Value::Text(_)) {
                    let w = (plan.wide(*c) as f32 - 2. * super::paint::PAD).max(10.);
                    let text = self.shown((self.sheet, At::new(r, *c)), 11);
                    high = words(&iceoff_doc::Rich::plain(&text), em, if style.wraps { w } else { 9999. }, window).height() + 5.;
                }
                need = need.max(high);
            }
            let tall = (need > usual).then(|| need.ceil() / POINT);
            if row.tall != tall {
                new.push((r, tall));
            }
        }
        if !new.is_empty()
            && let Some(s) = self.book.sheet_mut(self.sheet)
        {
            new.into_iter().for_each(|(r, tall)| s.row_mut(r).tall = tall);
        }
    }

    /// How large the letters of a style are, in the sheet's steps. Those of iceoff are a little wider than most.
    pub fn em(&self, style: &Style) -> f32 {
        f32::from(style.size.or(self.book.usual.as_ref().map(|u| u.1)).unwrap_or(110)) / 10. * POINT * 0.94
    }

    /// A cell's value as it is seen.
    pub fn shown(&self, id: Id, most: usize) -> String {
        let style = self.book.style_at(id);
        let v = self.book.see(id);
        match &style.format {
            Some(f) => self.format(f).show(v, most).text,
            None => Format::default().show(v, most).text,
        }
    }

    pub fn act(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            return self.act_in_words(what, window, cx);
        }
        if self.figure().is_some() {
            match what {
                Do::Erase { .. } => return self.remove_figure(cx),
                Do::Leave => {
                    self.figure = None;
                    return cx.notify();
                }
                Do::Undo | Do::Redo | Do::Zoom(_) | Do::Paste | Do::PasteWords => {}
                Do::Copy | Do::Cut => return self.copy_figure(*what == Do::Cut, window, cx),
                _ => self.figure = None,
            }
        }
        let (sheet, areas) = (self.sheet, self.all_chosen());
        match *what {
            Do::Enter => {
                self.go_on(true, false, cx);
            }
            Do::EnterBack => self.go_on(true, true, cx),
            Do::Tab => self.go_on(false, false, cx),
            Do::TabBack => self.go_on(false, true, cx),
            Do::Leave => self.leave(cx),
            Do::Erase { forward: false, .. } => self.edit(Some(""), cx),
            Do::Erase { .. } => self.change(cx, |b| {
                areas.iter().flat_map(|a| b.in_sight(sheet, *a)).collect::<Vec<_>>().into_iter().flat_map(|a| b.empty(sheet, a)).collect()
            }),
            Do::Turn(t) => {
                let now = self.style();
                let on = !match t {
                    Trait::Bold => now.bold,
                    Trait::Italic => now.italic,
                    Trait::Underline => now.underline,
                    Trait::Strike => now.strike,
                };
                self.look(cx, |s| match t {
                    Trait::Bold => s.bold = on,
                    Trait::Italic => s.italic = on,
                    Trait::Underline => s.underline = on,
                    Trait::Strike => s.strike = on,
                });
            }
            Do::Ask => self.wish(window, cx),
            Do::Undo => {
                self.fresh = None;
                // What the AI said is about what was just taken back.
                self.asking.take_if(|a| !a.is_working() && !a.is_wishing());
                if self.book.can_undo() {
                    let place = self.book.undo();
                    self.turned(place, cx);
                }
            }
            Do::Redo => {
                if self.book.can_redo() {
                    let place = self.book.redo();
                    self.turned(place, cx);
                }
            }
            Do::Copy | Do::Cut => self.copy(*what == Do::Cut, cx),
            Do::Paste | Do::PasteWords => self.paste(*what == Do::PasteWords, cx),
            Do::SelectAll => {
                let block = self.s().block(self.anchor);
                let all = Area { from: At::default(), to: At::new(ROWS - 1, COLUMNS - 1) };
                let next = if self.chosen() == block || block.is_one() { all } else { block };
                self.choose_area(next, cx);
            }
            Do::Zoom(by) => {
                let now = ZOOMS.iter().position(|z| *z >= self.zoom - 0.01).unwrap_or(5) as i32;
                let next = if by == 0 { 5 } else { (now + i32::from(by)).clamp(0, ZOOMS.len() as i32 - 1) };
                self.set_zoom(ZOOMS[next as usize], cx);
            }
            _ => cx.propagate(),
        }
    }

    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(0.5, 2.5);
        if let Some(s) = self.book.sheet_mut(self.sheet) {
            s.zoom = Some((zoom * 100.).round() as u16).filter(|z| *z != 100);
        }
        let (x, y) = self.scroll();
        self.scroll_to(x, y);
        cx.notify();
    }

    fn act_in_words(&mut self, what: &Do, _: &mut Window, cx: &mut Context<Self>) {
        // What is typed out as it is in the list is what is meant.
        if matches!(what, Do::Enter | Do::Tab)
            && let (Some(some), Some(t)) = (self.choosing().filter(|c| !c.is_empty()), &self.typing)
            && !t.text().trim().is_empty()
            && let Some(word) = some.get(t.offer.min(some.len() - 1)).cloned()
        {
            self.take_choice(&word, cx);
            return self.go_on(*what == Do::Enter, false, cx);
        }
        let offers = self.offers(cx);
        let choosing = self.choosing().is_some_and(|c| !c.is_empty());
        let Some(t) = &mut self.typing else { return };
        let erases = matches!(what, Do::Erase { .. } | Do::EraseLine | Do::Paste | Do::PasteWords | Do::Cut | Do::Undo | Do::Redo);
        if erases {
            (t.picked, t.alone, t.offer) = (None, false, 0);
        }
        match *what {
            Do::Enter | Do::Tab if !offers.is_empty() && (*what == Do::Tab || t.offer > 0) => {
                let i = t.offer.min(offers.len() - 1);
                self.take_offer(&offers[i].clone(), cx);
            }
            Do::Enter | Do::EnterBack | Do::Tab | Do::TabBack => {
                if self.enter(cx) {
                    self.go_on(matches!(what, Do::Enter | Do::EnterBack), matches!(what, Do::EnterBack | Do::TabBack), cx);
                }
            }
            Do::Leave => {
                if (!offers.is_empty() || choosing) && !t.alone {
                    t.alone = true;
                    return cx.notify();
                }
                let home = t.id.0;
                self.typing = None;
                self.sheet = home;
                cx.notify();
            }
            Do::Erase { forward, word } => {
                t.editor.erase(forward, if word { Reach::Word } else { Reach::Letter });
                cx.notify();
            }
            Do::EraseLine => {
                t.editor.go(Place::default(), true);
                t.editor.erase(false, Reach::Letter);
                cx.notify();
            }
            Do::Undo => {
                t.editor.undo();
                cx.notify();
            }
            Do::Redo => {
                t.editor.redo();
                cx.notify();
            }
            Do::SelectAll => {
                t.editor.select_all();
                cx.notify();
            }
            Do::Copy | Do::Cut => {
                let text: String = t.text()[t.range()].to_owned();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    if *what == Do::Cut {
                        t.editor.erase(false, Reach::Letter);
                    }
                }
                cx.notify();
            }
            Do::Paste | Do::PasteWords => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    t.editor.insert(text.trim_end_matches(['\r', '\n']).replace("\r\n", "\n").as_str());
                }
                cx.notify();
            }
            _ => cx.propagate(),
        }
    }

    pub fn look(&mut self, cx: &mut Context<Self>, how: impl Fn(&mut Style)) {
        let (sheet, areas) = (self.sheet, self.all_chosen());
        self.change(cx, |b| {
            for a in areas.iter().flat_map(|a| b.in_sight(sheet, *a)).collect::<Vec<_>>() {
                b.look(sheet, a, &how);
            }
            vec![]
        });
    }

    pub fn cell(&mut self, what: &Cell, window: &mut Window, cx: &mut Context<Self>) {
        let a = self.chosen();
        let sheet = self.sheet;
        if let (Some(t), Cell::NewLine) = (&mut self.typing, what) {
            t.editor.insert("\n");
            t.fresh = false;
            return cx.notify();
        }
        if self.typing.is_some() && !self.enter(cx) {
            return;
        }
        match *what {
            Cell::Whole { rows } => {
                let a = if rows {
                    Area { from: At::new(a.from.row, 0), to: At::new(a.to.row, COLUMNS - 1) }
                } else {
                    Area { from: At::new(0, a.from.column), to: At::new(ROWS - 1, a.to.column) }
                };
                self.choose_area(a, cx);
            }
            Cell::PutIn { rows } | Cell::TakeOut { rows } => {
                let (at, n) = if rows { (a.from.row, a.rows()) } else { (a.from.column, a.columns()) };
                let most = if rows { ROWS } else { COLUMNS };
                if n >= most {
                    return;
                }
                let by = if matches!(what, Cell::PutIn { .. }) { i64::from(n) } else { -i64::from(n) };
                self.drawn.borrow_mut().clear();
                self.change(cx, |b| {
                    if by > 0 || !rows {
                        return b.shift(Move { at, by, rows, sheet });
                    }
                    // Only rows that are seen go, from below, so that the others stay where they are until it is their turn.
                    let mut all = vec![];
                    for a in b.in_sight(sheet, a).into_iter().rev() {
                        all = b.shift(Move { at: a.from.row, by: -i64::from(a.rows()), rows, sheet });
                    }
                    all.extend(b.filter_again(sheet));
                    all
                });
            }
            Cell::Again { down } => {
                let first = if down {
                    Area { from: a.from, to: At::new(a.from.row, a.to.column) }
                } else {
                    Area { from: a.from, to: At::new(a.to.row, a.from.column) }
                };
                // Of one cell alone, what is above it or before it.
                let one = if down { a.rows() == 1 } else { a.columns() == 1 };
                let first = if !one {
                    first
                } else if down && a.from.row > 0 {
                    Area { from: At::new(a.from.row - 1, a.from.column), to: At::new(a.from.row - 1, a.to.column) }
                } else if !down && a.from.column > 0 {
                    Area { from: At::new(a.from.row, a.from.column - 1), to: At::new(a.to.row, a.from.column - 1) }
                } else {
                    return;
                };
                let rest = if one {
                    a
                } else if down {
                    Area { from: At::new(a.from.row + 1, a.from.column), to: a.to }
                } else {
                    Area { from: At::new(a.from.row, a.from.column + 1), to: a.to }
                };
                self.change(cx, |b| {
                    let clip = b.clip(sheet, first, false);
                    b.paste(&clip, sheet, rest, false).0
                });
            }
            Cell::Sum => self.sum(cx),
            Cell::Today | Cell::Now => {
                let id = self.here();
                let text = super::names::today(*what == Cell::Now);
                self.change(cx, |b| {
                    b.put(id, &text);
                    vec![id]
                });
                self.fit(id);
            }
            Cell::Edit => self.edit(None, cx),
            Cell::Clear => {
                let areas = self.all_chosen();
                self.change(cx, |b| {
                    areas.iter().for_each(|a| b.look(sheet, *a, |s| *s = Style { from: Some(0), ..Style::default() }));
                    vec![]
                });
            }
            Cell::NewLine => {}
            Cell::Fill(c) => self.look(cx, |s| s.fill = c),
            Cell::Ink(c) => self.look(cx, |s| s.ink = c),
            Cell::Across(to) => {
                let to = if self.style().across == to { Across::ByKind } else { to };
                self.look(cx, |s| s.across = to);
            }
            Cell::Down(to) => self.look(cx, |s| s.down = to),
            Cell::Wrap => {
                let on = !self.style().wraps;
                self.look(cx, |s| s.wraps = on);
                self.refit(window);
            }
            Cell::Merge => {
                let has = self.s().merged.iter().any(|m| m.meets(&a));
                if a.is_one() && !has {
                    return;
                }
                self.change(cx, |b| {
                    let mut all = vec![];
                    if !has {
                        // Only what stands in the first corner is still seen, so the rest goes.
                        let keep = b.cell((sheet, a.from)).cloned().filter(|c| !c.value.is_empty() || c.what != What::Plain);
                        let first = keep
                            .is_none()
                            .then(|| b.sheet(sheet).and_then(|s| a.cells().take(10_000).find(|at| s.cell(*at).is_some_and(|c| !c.value.is_empty()))))
                            .flatten();
                        if let Some(c) = first.and_then(|f| b.cell((sheet, f)).cloned()) {
                            b.set((sheet, a.from), c);
                        }
                        let rest = [
                            Area { from: At::new(a.from.row, a.from.column + 1), to: At::new(a.from.row, a.to.column) },
                            Area { from: At::new(a.from.row + 1, a.from.column), to: a.to },
                        ];
                        all.extend(rest.iter().filter(|r| r.from.column <= r.to.column && r.from.row <= r.to.row).flat_map(|r| b.empty(sheet, *r)));
                        all.push((sheet, a.from));
                    }
                    if let Some(s) = b.sheet_mut(sheet) {
                        s.merged.retain(|m| !m.meets(&a));
                        if !has {
                            s.merged.push(a);
                        }
                    }
                    if !has {
                        b.look(sheet, a.from.into(), |s| (s.across, s.down) = (Across::Middle, Down::Middle));
                    }
                    all
                });
            }
            Cell::Format(f) => self.look(cx, |s| s.format = f.map(Arc::from)),
            Cell::Places(by) => {
                let now = self.style().format.clone().unwrap_or_else(|| {
                    // From how many the number has.
                    let text = self.shown(self.here(), 11);
                    let places = text.split_once('.').map_or(0, |p| p.1.len());
                    if places == 0 { "0".into() } else { format!("0.{}", "0".repeat(places)).into() }
                });
                let new: Arc<str> = super::names::with_places(&now, by).into();
                self.look(cx, |s| s.format = Some(new.clone()));
            }
            Cell::Edges(e) => self.edges(e, cx),
            Cell::Size(by) => {
                let now = f32::from(self.style().size.or(self.book.usual.as_ref().map(|u| u.1)).unwrap_or(110)) / 10.;
                let all = [8., 9., 10., 11., 12., 14., 16., 18., 20., 24., 28., 32., 40., 48., 64.];
                let next = if by > 0 { all.into_iter().find(|s| *s > now + 0.01) } else { all.into_iter().rev().find(|s| *s < now - 0.01) };
                if let Some(n) = next {
                    let usual = self.book.usual.as_ref().map(|u| u.1);
                    let size = Some((n * 10.) as u16).filter(|s| Some(*s) != usual);
                    self.look(cx, |s| s.size = size);
                    self.refit(window);
                }
            }
            Cell::SizeTo(n) => {
                let size = Some(n).filter(|s| Some(*s) != self.book.usual.as_ref().map(|u| u.1));
                self.look(cx, |s| s.size = size);
                self.refit(window);
            }
            Cell::Sort { down } => self.sort(down, cx),
            Cell::Dress => self.dress(window, cx),
            Cell::Sieve => match self.table_at(self.anchor) {
                Some(t) => cx.emit(Told::Sieve(t, self.anchor.column)),
                None => cx.emit(Told::Say(say::no_table().to_owned())),
            },
            Cell::Pick => match self.to_mark() {
                Some(a) => cx.emit(Told::Pick(a)),
                None => cx.emit(Told::Say(say::no_table().to_owned())),
            },
            Cell::Choose if self.book.choices(self.here()).is_none() => self.cell(&Cell::Sieve, window, cx),
            Cell::Choose => self.open_list(cx),
            Cell::Mark => match self.to_mark() {
                Some(a) => cx.emit(Told::Mark(a)),
                None => cx.emit(Told::Say(say::no_table().to_owned())),
            },
            Cell::Draw => match self.to_draw() {
                Some(t) => cx.emit(Told::Draw(t)),
                None => cx.emit(Told::Say(say::no_chart().to_owned())),
            },
            Cell::Alike => {
                let at = self.anchor;
                if let Some(t) = self.table_at(at).filter(|t| at.row > t.from.row) {
                    self.ask(t, at.column, self.alike(at), cx);
                }
            }
            Cell::Every => self.change(cx, |b| b.filter_none(sheet)),
            Cell::Freeze => {
                let on = self.s().frozen == (0, 0);
                let at = self.anchor;
                // With the first cell chosen, the headings are what is meant.
                let to = if !on {
                    (0, 0)
                } else if at == At::default() {
                    (self.s().heading_row(self.s().block(at)).map_or(1, |r| r + 1), 0)
                } else {
                    (at.row, at.column)
                };
                self.scroll_to(0., 0.);
                self.change(cx, |b| {
                    if let Some(s) = b.sheet_mut(sheet) {
                        s.frozen = to;
                    }
                    vec![]
                });
            }
            Cell::Hide { rows } | Cell::Show { rows } => {
                let hides = matches!(what, Cell::Hide { .. });
                self.change(cx, |b| {
                    if let Some(s) = b.sheet_mut(sheet) {
                        if rows {
                            for r in a.from.row..=a.to.row.min(a.from.row + 100_000) {
                                if s.rows.get(&r).is_some_and(|x| x.hidden) != hides {
                                    s.row_mut(r).hidden = hides;
                                }
                            }
                        } else {
                            s.hide_columns(a.from.column, a.to.column, hides);
                        }
                    }
                    vec![]
                });
            }
            Cell::NextSheet(by) => {
                let all: Vec<u32> = self.book.sheets().iter().filter(|s| !s.hidden && !s.is_other).map(|s| s.id).collect();
                let i = all.iter().position(|s| *s == sheet).unwrap_or(0) as i64 + i64::from(by);
                if let Some(id) = usize::try_from(i).ok().and_then(|i| all.get(i)) {
                    self.open_sheet(*id, cx);
                }
            }
        }
    }

    fn refit(&mut self, window: &Window) {
        let a = self.chosen();
        let last = self.used().map_or(0, |u| u.to.row);
        self.fit_rows(a.from.row..(a.to.row.min(last) + 1), window);
    }

    /// Shows another sheet, where it was left.
    pub fn open_sheet(&mut self, id: u32, cx: &mut Context<Self>) {
        if id == self.sheet {
            return;
        }
        let picks = self.typing.as_ref().is_some_and(|t| t.is_formula());
        if self.typing.is_some() && !picks && !self.enter(cx) {
            return;
        }
        let was = self.chosen();
        let old = self.sheet;
        if let Some(s) = self.book.sheet_mut(old) {
            s.chosen = was;
        }
        self.sheet = id;
        self.drawn.borrow_mut().clear();
        self.book.sight = self.book.sheet_number(id);
        let chosen = self.s().chosen;
        self.zoom = self.s().zoom.map_or(1., |z| f32::from(z) / 100.).clamp(0.5, 2.5);
        self.others.clear();
        (self.anchor, self.from, self.head) = (chosen.from, chosen.from, chosen.to);
        cx.emit(Told::Sheet);
        cx.notify();
    }

    pub fn add_sheet(&mut self, cx: &mut Context<Self>) {
        if self.typing.is_some() && !self.enter(cx) {
            return;
        }
        let name = (self.book.sheets().len() + 1..).map(say::sheet_name).find(|n| self.book.sheet_by_name(n).is_none()).unwrap_or_default();
        let (mut made, here) = (0, self.sheet);
        self.change(cx, |b| {
            made = b.add_sheet(&name);
            // Right after the one in sight.
            let to = b.sheet_number(here) + 1;
            b.move_sheet(made, to);
            vec![]
        });
        self.open_sheet(made, cx);
    }

    /// False if a sheet cannot have this name.
    pub fn rename_sheet(&mut self, id: u32, name: &str, cx: &mut Context<Self>) -> bool {
        if self.book.sheet(id).is_none_or(|s| &*s.name == name) {
            return true;
        }
        let mut done = false;
        self.change(cx, |b| {
            done = b.rename_sheet(id, name);
            vec![]
        });
        done
    }

    pub fn copy_sheet(&mut self, id: u32, cx: &mut Context<Self>) {
        let mut made = None;
        self.change(cx, |b| {
            made = b.copy_sheet(id);
            vec![]
        });
        if let Some(m) = made {
            self.open_sheet(m, cx);
        }
    }

    pub fn move_sheet(&mut self, id: u32, by: i8, cx: &mut Context<Self>) {
        let shown: Vec<usize> = self.book.sheets().iter().enumerate().filter(|(_, s)| !s.hidden).map(|(i, _)| i).collect();
        let now = self.book.sheet_number(id);
        let next = shown.iter().position(|i| *i == now).and_then(|i| shown.get(usize::try_from(i as i64 + i64::from(by)).ok()?)).copied();
        if let Some(to) = next {
            self.change(cx, |b| {
                b.move_sheet(id, to);
                vec![]
            });
        }
    }

    /// Another sheet that can be shown when this one goes.
    fn beside(&self, id: u32) -> Option<u32> {
        let all: Vec<u32> = self.book.sheets().iter().filter(|s| !s.is_other && (!s.hidden || s.id == id)).map(|s| s.id).collect();
        let i = all.iter().position(|s| *s == id)?;
        all.get(i + 1).or_else(|| all.get(i.checked_sub(1)?)).copied()
    }

    pub fn hide_sheet(&mut self, id: u32, hides: bool, cx: &mut Context<Self>) {
        let next = if hides { self.beside(id) } else { Some(id) };
        let Some(next) = next else { return cx.emit(Told::Say(say::last_sheet().to_owned())) };
        self.change(cx, |b| {
            if let Some(s) = b.sheet_mut(id) {
                s.hidden = hides;
            }
            vec![]
        });
        if !hides || id == self.sheet {
            self.open_sheet(next, cx);
        }
    }

    pub fn remove_sheet(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(next) = self.beside(id) else { return cx.emit(Told::Say(say::last_sheet().to_owned())) };
        if id == self.sheet {
            self.open_sheet(next, cx);
        }
        self.change(cx, |b| b.remove_sheet(id).unwrap_or_default());
    }

    /// The line over the sheet was pressed.
    pub fn press_line(&mut self, p: Point<Pixels>, count: usize, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_none() {
            self.edit(None, cx);
        }
        let Some(t) = &mut self.typing else { return };
        (t.in_line, t.fresh, t.picked) = (true, false, None);
        if count > 1 {
            t.editor.select_all();
        }
        let at = super::paint::letter_at(self, p, window);
        if let Some(t) = self.typing.as_mut().filter(|_| count == 1) {
            t.go(at, keep);
        }
        self.hold = Some(Hold::Letters);
        cx.notify();
    }

    fn edges(&mut self, e: Edges, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        let areas = self.all_chosen();
        let line = iceoff_calc::Edge { ink: None, stroke: iceoff_calc::Stroke::Thin };
        self.change(cx, |b| {
            for a in areas {
                let (l, t, r, o) = (a.from.column, a.from.row, a.to.column, a.to.row);
                let side = |i: usize| match i {
                    0 => Area { from: a.from, to: At::new(o, l) },
                    1 => Area { from: At::new(t, r), to: a.to },
                    2 => Area { from: a.from, to: At::new(t, r) },
                    _ => Area { from: At::new(o, l), to: a.to },
                };
                match e {
                    Edges::None => b.look(sheet, a, |s| s.edges = Default::default()),
                    Edges::All => b.look(sheet, a, |s| s.edges = [line; 4]),
                    Edges::Around => (0..4).for_each(|i| b.look(sheet, side(i), |s| s.edges[i] = line)),
                    Edges::Under => b.look(sheet, side(3), |s| s.edges[3] = line),
                    Edges::Over => b.look(sheet, side(2), |s| s.edges[2] = line),
                }
            }
            vec![]
        });
    }

    /// The sum of what is above, or before, or of the columns that are chosen, right under them.
    fn sum(&mut self, cx: &mut Context<Self>) {
        let a = self.chosen();
        let sheet = self.sheet;
        let mut new: Vec<(At, Area)> = vec![];
        let is_day = |at: At| {
            matches!(self.book.see((sheet, at)), Value::Number(n) if *n > 10_000.)
                && self.book.style_at((sheet, at)).format.as_ref().is_some_and(|f| self.format(f).is_moment())
        };
        if is_day(a.from) && (a.is_one() || a.columns() == 1) {
            return cx.emit(Told::Say(say::no_sum_of_days().to_owned()));
        }
        // From a cell with something in it, the sum goes under its column.
        if a.is_one() && matches!(self.book.see((sheet, a.from)), Value::Number(_)) {
            let mut r = a.from.row;
            while r + 1 < ROWS && !self.book.see((sheet, At::new(r + 1, a.from.column))).is_empty() {
                r += 1;
            }
            self.choose(At::new((r + 1).min(ROWS - 1), a.from.column), false, cx);
            let last = At::new(r, a.from.column);
            // There is one already.
            if self
                .book
                .formula((sheet, last))
                .is_some_and(|f| f.places.iter().any(|(_, n)| n.area.rows() > 1 && n.area.to.row < r && n.area.from.column == last.column))
            {
                return self.choose(last, false, cx);
            }
        }
        let a = self.chosen();
        let is_number = |at: At| matches!(self.book.see((sheet, at)), Value::Number(_));
        if a.is_one() {
            let at = a.from;
            let mut r = at.row;
            while r > 0 && is_number(At::new(r - 1, at.column)) {
                r -= 1;
            }
            let mut c = at.column;
            while c > 0 && is_number(At::new(at.row, c - 1)) {
                c -= 1;
            }
            let area = if r < at.row {
                Area { from: At::new(r, at.column), to: At::new(at.row - 1, at.column) }
            } else if c < at.column {
                Area { from: At::new(at.row, c), to: At::new(at.row, at.column - 1) }
            } else {
                self.edit(Some("=SUM()"), cx);
                if let Some(t) = &mut self.typing {
                    t.go(5, false);
                }
                return;
            };
            new.push((at, area));
        } else {
            // The last row may be the one that is meant for the sums.
            let last_empty = a.rows() > 1 && (a.from.column..=a.to.column).all(|c| self.book.see((sheet, At::new(a.to.row, c))).is_empty());
            let (to, at) = if last_empty { (a.to.row - 1, a.to.row) } else { (a.to.row, a.to.row + 1) };
            if a.rows() == 1 {
                let last_empty = self.book.see((sheet, a.to)).is_empty();
                let (to, at) = if last_empty { (a.to.column - 1, a.to.column) } else { (a.to.column, a.to.column + 1) };
                new.push((At::new(a.from.row, at), Area { from: a.from, to: At::new(a.from.row, to) }));
            } else {
                for c in a.from.column..=a.to.column.min(a.from.column + 500) {
                    let own = Area { from: At::new(a.from.row, c), to: At::new(to.min(self.used().map_or(0, |u| u.to.row)), c) };
                    if self.book.sum_of(sheet, &[own]).numbers > 0 {
                        new.push((At::new(at, c), own));
                    }
                }
            }
        }
        let Some(first) = new.first().map(|n| n.0) else { return };
        self.change(cx, |b| {
            let mut all = vec![];
            for (at, area) in new {
                let style = b.sheet(sheet).map_or(0, |s| s.style_at(area.to));
                // Of rows that are seen only in part, the sum is that of what is seen.
                let is_part = area.rows() > 1 && b.in_sight(sheet, area) != [area];
                b.put((sheet, at), &if is_part { format!("=SUBTOTAL(109,{area})") } else { format!("=SUM({area})") });
                let format = b.style_of(style).format.clone();
                b.look(sheet, at.into(), |s| s.format = format.clone().or_else(|| s.format.clone()));
                all.push((sheet, at));
            }
            all
        });
        self.fit((sheet, first));
        if a.is_one() {
            self.choose(first, false, cx);
        }
    }

    /// The table a cell is in, with its headings and without its sums.
    pub fn table_at(&self, at: At) -> Option<Area> {
        let (version, id) = (self.book.version(), (self.sheet, at));
        if let Some((v, i, a)) = *self.table.borrow()
            && (v, i) == (version, id)
        {
            return a;
        }
        let a = self.book.to_filter(self.sheet, at);
        *self.table.borrow_mut() = Some((version, id, a));
        a
    }

    /// The cells a mark would be for: those that are chosen, or the column of the table one is in.
    fn to_mark(&self) -> Option<Area> {
        let (a, used) = (self.chosen(), self.used()?);
        if !a.is_one() {
            return a.within(&used);
        }
        let t = self.table_at(a.from)?;
        Some(Area { from: At::new(t.from.row + 1, a.from.column), to: At::new(t.to.row, a.from.column) })
    }

    /// The table a chart would be of: what is chosen, with the names beside and above it, or the table one is in.
    fn to_draw(&self) -> Option<super::draw::Table> {
        let (a, used, sheet) = (self.chosen(), self.used()?, self.sheet);
        let read = |area: Area, head: bool, some: Option<(u32, u32)>| {
            super::draw::read(&self.book, sheet, area, head, some).filter(|t| !t.numbers.is_empty())
        };
        let table = self.table_at(a.from).or_else(|| self.table_at(At::new(a.from.row, a.to.column)));
        let some = |a: Area| (a.columns() < COLUMNS).then_some((a.from.column, a.to.column));
        if let Some(t) = table {
            let is_part = a.rows() > 1 && a.from.row > t.from.row && a.to.row <= t.to.row && a.rows() < t.rows() - 1;
            if a.rows() == 1 && a.columns() == 1 || !is_part {
                return read(t, true, some(a).filter(|_| a.rows() > 1));
            }
            // Only some of its rows
            let mut made = read(t, true, some(a))?;
            made.rows = (a.from.row, a.to.row);
            return Some(made);
        }
        let area = if a.is_one() { self.s().block(a.from) } else { a.within(&used)? };
        let head = self.s().heading_row(area);
        read(Area { from: At::new(head.unwrap_or(area.from.row), area.from.column), to: area.to }, head.is_some(), None)
    }

    /// Makes a chart, and the sums it needs, beside its table.
    pub fn draw(&mut self, t: &super::draw::Table, offer: &super::draw::Offer, cx: &mut Context<Self>) {
        const SIZE: (f64, f64) = (480., 290.);
        let (sheet, plan) = (t.sheet, self.plan());
        let mut top = t.head.unwrap_or(t.rows.0);
        let table = self.s().block(At::new(t.rows.0, t.label.or(t.numbers.first().copied()).unwrap_or(0)));
        let mut graph = offer.graph.clone();
        let mut column = table.to.column + 1;
        let mut cells: Vec<(At, Note)> = vec![];
        // Beside rows that a filter hides nothing could be seen. Under the table there are none.
        let hides = (t.rows.0..=t.rows.1).any(|r| plan.high(r) == 0.);
        if hides && offer.sums.is_some() {
            (top, column) = (table.to.row + 2, table.from.column);
        }
        if let Some(s) = &offer.sums {
            // The first place to the right that is free for a small table
            let long = s.each.len() as u32;
            let free = |c: u32| {
                let a = Area { from: At::new(top, c.saturating_sub(1)), to: At::new(top + long + 1, c + 2) };
                let (x, y, w, h) = plan.area(a);
                super::figure::is_free(&self.book, sheet, &plan, [x + 1., y, w, h])
            };
            let from = if hides { table.from.column } else { table.to.column + 2 };
            let c = (from..from + 60).find(|c| free(*c)).unwrap_or(from);
            let place = |c: u32| format!("${0}${1}:${0}${2}", iceoff_calc::letters(c), s.rows.0 + 1, s.rows.1 + 1);
            let style = |c: u32, r: u32| self.s().style_at(At::new(r, c));
            let head = t.head.unwrap_or(t.rows.0);
            cells.push((At::new(top, c), Note::Text(s.heads.0.clone(), style(s.by, head))));
            cells.push((At::new(top, c + 1), Note::Text(s.heads.1.clone(), style(s.of.unwrap_or(s.by), head))));
            for (i, (name, span)) in s.each.iter().enumerate() {
                let r = top + 1 + i as u32;
                let day = |d: f64| {
                    let (y, m, d) = iceoff_calc::date(d as i64);
                    format!("DATE({y},{m},{d})")
                };
                let by = place(s.by);
                let formula = match (span, s.of) {
                    (Some((a, b)), Some(of)) => format!("=SUMIFS({},{by},\">=\"&{},{by},\"<\"&{})", place(of), day(*a), day(*b)),
                    (Some((a, b)), None) => format!("=COUNTIFS({by},\">=\"&{},{by},\"<\"&{})", day(*a), day(*b)),
                    (None, Some(of)) => format!("=SUMIF({by},{}{},{})", iceoff_calc::letters(c), r + 1, place(of)),
                    (None, None) => format!("=COUNTIF({by},{}{})", iceoff_calc::letters(c), r + 1),
                };
                cells.push((At::new(r, c), Note::Text(name.clone(), if span.is_some() { 0 } else { style(s.by, s.rows.0) })));
                cells.push((At::new(r, c + 1), Note::Formula(formula, s.of.map_or(0, |of| style(of, s.rows.0)))));
            }
            let name = iceoff_calc::sheet_name(&self.s().name);
            let own = |c: u32, from: u32, to: u32| {
                let c = iceoff_calc::letters(c);
                let text = if from == to { format!("{name}!${c}${}", from + 1) } else { format!("{name}!${c}${}:${c}${}", from + 1, to + 1) };
                iceoff_calc::read(&text).map(|f| vec![f]).unwrap_or_default()
            };
            graph.feeds = vec![iceoff_calc::Feed {
                labels: own(c, top + 1, top + long),
                name: own(c + 1, top, top),
                values: own(c + 1, top + 1, top + long),
                ..Default::default()
            }];
            column = c + 2;
        }
        // Beside it, or under what already lies there
        let mut y = plan.top(if self.s().frozen.0 > top { self.s().frozen.0 } else { top }) + 8.;
        let mut x = plan.left(column) + 26.;
        for _ in 0..24 {
            let r = [x - 8., y, SIZE.0 + 16., SIZE.1 + 8.];
            if super::figure::is_free(&self.book, sheet, &plan, r) {
                break;
            }
            // Under the others as long as nothing is in the cells there, and else further to the right.
            let below = self
                .s()
                .drawings
                .iter()
                .map(|d| self.rect(d))
                .filter(|d| d[0] < x + SIZE.0 && d[0] + d[2] > x && d[1] < y + SIZE.1 && d[1] + d[3] > y);
            match below.map(|d| d[1] + d[3]).reduce(f64::max) {
                Some(b) => y = b + 18.,
                None => x += 80.,
            }
        }
        let id = self.s().drawings.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let drawing = iceoff_calc::Drawing {
            from: super::figure::spot_of(&plan, x, y),
            id,
            nth: None,
            to: iceoff_calc::Reach::Size(SIZE.0 as f32, SIZE.1 as f32),
            what: iceoff_calc::Sketch::Chart(graph.into()),
        };
        let new: Vec<At> = cells.iter().map(|c| c.0).collect();
        let is_month = offer.sums.as_ref().is_some_and(|s| s.each.iter().any(|e| e.1.is_some()));
        self.change(cx, |b| {
            let mut changed = vec![];
            for (i, (at, c)) in cells.into_iter().enumerate() {
                match c {
                    // Over months, which are words, a heading stands where those of words do.
                    Note::Text(text, style) if i == 0 && is_month => {
                        let style = Style { across: Across::ByKind, ..b.style_of(style).clone() };
                        let style = b.style(style);
                        b.set((sheet, at), iceoff_calc::Cell { style, value: Value::Text(text.into()), what: What::Plain });
                    }
                    Note::Text(text, style) => b.set((sheet, at), iceoff_calc::Cell { style, value: Value::Text(text.into()), what: What::Plain }),
                    Note::Formula(text, style) => {
                        b.set((sheet, at), iceoff_calc::Cell { style, ..Default::default() });
                        b.put((sheet, at), &text);
                    }
                }
                changed.push((sheet, at));
            }
            if let Some(s) = b.sheet_mut(sheet) {
                s.drawings.push(drawing);
            }
            changed
        });
        for at in new {
            self.fit((sheet, at));
        }
        self.figure = Some(id);
        // It comes into sight, as far as there is room.
        let (rw, rh) = self.room();
        let (sx, sy) = self.scroll();
        let (fw, fh) = self.frozen();
        let to = |from: f64, long: f64, at: f64, room: f64, stays: f64| {
            if from + long + 24. > at + room { (from + long + 24. - room).min(from - stays - 24.).max(at) } else { at.min((from - stays).max(0.)) }
        };
        self.scroll_to(to(x, SIZE.0, sx, rw, fw), to(y, SIZE.1, sy, rh, fh));
    }

    /// Takes a chart or a picture along. Elsewhere, a chart is the table it is of.
    fn copy_figure(&mut self, cut: bool, window: &Window, cx: &mut Context<Self>) {
        use iceoff_calc::Sketch;
        let Some(d) = self.figure().cloned() else { return };
        let (format, file) = match &d.what {
            // A picture of it for everybody else, twice as fine as it is large here.
            Sketch::Chart(g) => {
                let seen = self.book.seen(self.sheet, g);
                let graph = iceoff_calc::Graph { chart: seen.chart, format: seen.code, ..Default::default() };
                let [_, _, w, h] = self.rect(&d);
                let day = Light::day();
                let made = crate::photo::png((w as f32, h as f32), 2., day.sheet, window, |canvas| {
                    let laid = super::figure::lay_alone(&graph, (w as f32, h as f32), super::figure::EM, window);
                    super::figure::paint(&laid, crate::set::At { origin: Default::default(), zoom: 1. }, &day, canvas);
                });
                let Some(file) = made else { return };
                cx.set_global(crate::clip::ChartClip { file: file.clone(), graph });
                (gpui::ImageFormat::Png, file)
            }
            Sketch::Picture(file) => {
                let format = match file.get(..2) {
                    Some([0xff, 0xd8]) => gpui::ImageFormat::Jpeg,
                    Some(b"GI") => gpui::ImageFormat::Gif,
                    Some(b"BM") => gpui::ImageFormat::Bmp,
                    _ => gpui::ImageFormat::Png,
                };
                (format, file.to_vec())
            }
            Sketch::Other(_) => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_image(&gpui::Image::from_bytes(format, file.clone())));
        self.figure_clip = Some((d, file));
        self.clip = None;
        if cut {
            self.remove_figure(cx);
        }
        cx.notify();
    }

    fn paste_figure(&mut self, d: iceoff_calc::Drawing, cx: &mut Context<Self>) {
        let (sheet, plan) = (self.sheet, self.plan());
        let id = self.s().drawings.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let [mut x, mut y, w, h] = super::figure::rect(&self.book, sheet, &plan, &d);
        // Over one that is chosen or was there it would not be seen.
        while self.s().drawings.iter().any(|o| {
            let r = self.rect(o);
            (r[0] - x).abs() < 4. && (r[1] - y).abs() < 4.
        }) {
            (x, y) = (x + 24., y + 24.);
        }
        let new = iceoff_calc::Drawing {
            from: super::figure::spot_of(&plan, x, y),
            id,
            nth: None,
            to: iceoff_calc::Reach::Size(w as f32, h as f32),
            what: d.what,
        };
        self.change(cx, |b| {
            if let Some(s) = b.sheet_mut(sheet) {
                s.drawings.push(new);
            }
            vec![]
        });
        self.figure = Some(id);
        cx.notify();
    }

    /// Puts a picture where the cell is that is chosen.
    pub fn put_picture(&mut self, file: &[u8], cx: &mut Context<Self>) {
        let Some((file, (w, h))) = crate::clip::for_office(file) else {
            return cx.emit(Told::Say(say::not_a_picture().to_owned()));
        };
        let less = (480. / w as f32).min(360. / h as f32).min(1.);
        let a = self.chosen().from;
        self.paste_figure(
            iceoff_calc::Drawing {
                from: iceoff_calc::Spot { at: a, by: (0., 0.) },
                id: 0,
                nth: None,
                to: iceoff_calc::Reach::Size(w as f32 * less, h as f32 * less),
                what: iceoff_calc::Sketch::Picture(Arc::new(file)),
            },
            cx,
        );
    }

    /// Changes the chart that is chosen.
    pub fn redraw(&mut self, cx: &mut Context<Self>, does: impl FnOnce(&mut iceoff_calc::Graph)) {
        let (sheet, Some(id)) = (self.sheet, self.figure) else { return };
        self.change(cx, |b| {
            if let Some(d) = b.sheet_mut(sheet).and_then(|s| s.drawings.iter_mut().find(|d| d.id == id))
                && let iceoff_calc::Sketch::Chart(g) = &mut d.what
            {
                does(Arc::make_mut(g));
            }
            vec![]
        });
    }

    /// The rules that are for all of an area.
    pub fn marks(&self, area: Area) -> Vec<Rule> {
        self.s().rules.iter().filter(|r| r.areas.iter().any(|a| a.within(&area) == Some(area))).cloned().collect()
    }

    /// Marks something, marks it in another colour, or no longer.
    pub fn mark(&mut self, area: Area, when: When, look: Style, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        let old = self.marks(area).into_iter().find(|r| super::mark::is_same(&r.when, &when));
        let same_again = old.as_ref().is_some_and(|o| o.when == when && *o.look == look);
        self.change(cx, |b| {
            if let Some(s) = b.sheet_mut(sheet) {
                s.rules.retain(|r| {
                    let is_here = r.areas == [area];
                    !(is_here && (super::mark::is_same(&r.when, &when) || super::mark::is_picture(&r.when) && super::mark::is_picture(&when)))
                });
            }
            if !same_again {
                b.add_rule(sheet, vec![area], when, look);
            }
            vec![]
        });
    }

    pub fn no_marks(&mut self, area: Area, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        self.change(cx, |b| {
            b.clear_rules(sheet, &[area]);
            vec![]
        });
    }

    /// What would show only the rows with the same in this column.
    fn alike(&self, at: At) -> Option<Only> {
        let area = Area { from: At::new(at.row - 1, at.column), to: at };
        let one = self.book.among(self.sheet, area, at.column).into_iter().next()?;
        let texts = if one.day.is_none() && !one.text.is_empty() { vec![one.text.clone()] } else { vec![] };
        Some(Only::These { blank: one.text.is_empty(), days: one.day.into_iter().collect(), texts })
    }

    /// Asks something of a column of a table, or nothing any more.
    pub fn ask(&mut self, area: Area, column: u32, only: Option<Only>, cx: &mut Context<Self>) {
        if self.typing.is_some() && !self.enter(cx) {
            return;
        }
        let sheet = self.sheet;
        self.change(cx, |b| b.filter(sheet, area, column, only));
        let head = At::new(area.from.row, column);
        if self.book.is_hidden(sheet, self.anchor.row) {
            self.choose(head, false, cx);
        }
        self.show(head);
    }

    pub fn ask_again(&mut self, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        self.change(cx, |b| b.filter_again(sheet));
    }

    /// How many rows have been changed so that they are not what is asked for any more. Not told of very long sheets.
    pub fn missed(&self) -> usize {
        let version = self.book.version();
        if let Some((v, s, n)) = self.missed.get()
            && (v, s) == (version, self.sheet)
        {
            return n;
        }
        let n = if self.s().rows.len() > 30_000 { 0 } else { self.book.filter_missed(self.sheet) };
        self.missed.set(Some((version, self.sheet, n)));
        n
    }

    /// Sorts the block by the column that is chosen, and leaves its headings and sums where they are.
    fn sort(&mut self, down: bool, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        let column = self.anchor.column;
        let a = self.chosen();
        let block = if a.rows() > 1 && a.columns() > 1 { a } else { self.s().block(self.anchor) };
        let first = self.s().heading_row(block).map_or(block.from.row, |r| r + 1);
        let last = self.book.last_before_sums(sheet, block, first);
        if last <= first {
            return;
        }
        let area = Area { from: At::new(first, block.from.column), to: At::new(last, block.to.column) };
        self.drawn.borrow_mut().clear();
        self.change(cx, |b| b.sort(sheet, area, &[(column, down)]));
        cx.emit(Told::Say(say::sorted(area.rows() as usize)));
    }

    /// Makes a block look like a table with care taken of it. Whoever wants it otherwise changes it, or takes it back.
    pub(super) fn dress(&mut self, window: &Window, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        let a = self.chosen();
        let block = if a.rows() > 1 && a.columns() > 1 { a } else { self.s().block(self.anchor) };
        if block.is_one() {
            return cx.emit(Told::Say(say::no_table().to_owned()));
        }
        let head = self.s().heading_row(block);
        let first = head.map_or(block.from.row, |r| r + 1);
        let last = self.book.last_before_sums(sheet, block, first);
        // Columns of numbers, and whether these are large, or have something behind the point.
        let mut numbers = vec![];
        for c in block.from.column..=block.to.column {
            let (mut n, mut others, mut large, mut parts, mut bare) = (0, 0, false, false, true);
            for r in first..=last.min(first + 2000) {
                match self.book.see((sheet, At::new(r, c))) {
                    Value::Number(x) => {
                        n += 1;
                        large |= x.abs() >= 1000.;
                        parts |= (x - x.round()).abs() > 1e-9;
                        bare &= self.book.style_at((sheet, At::new(r, c))).format.is_none();
                    }
                    Value::Empty => {}
                    _ => others += 1,
                }
            }
            // Years are numbers that nobody wants a comma in.
            let years = (first..=last).all(|r| {
                matches!(self.book.see((sheet, At::new(r, c))), Value::Number(x) if (1900. ..2100.).contains(x) && x.fract() == 0.)
                    || self.book.see((sheet, At::new(r, c))).is_empty()
            });
            if n > others {
                numbers.push((c, (bare && large && !years).then_some(if parts { "#,##0.00" } else { "#,##0" })));
            }
        }
        let line = |ink: u32, stroke| iceoff_calc::Edge { ink: Some([(ink >> 16) as u8, (ink >> 8) as u8, ink as u8]), stroke };
        let row = |r: u32| Area { from: At::new(r, block.from.column), to: At::new(r, block.to.column) };
        self.drawn.borrow_mut().clear();
        self.change(cx, |b| {
            let thin = line(0x00e3_e8ed, iceoff_calc::Stroke::Thin);
            b.look(sheet, Area { from: At::new(first, block.from.column), to: block.to }, |s| {
                s.edges = [Default::default(), Default::default(), Default::default(), thin]
            });
            if let Some(h) = head {
                b.look(sheet, row(h), |s| {
                    (s.bold, s.fill, s.ink, s.down) = (true, Some([0xe4, 0xee, 0xf9]), Some([0x1b, 0x3a, 0x5c]), Down::Middle);
                    s.edges = [Default::default(), Default::default(), Default::default(), line(0x008f_b8e0, iceoff_calc::Stroke::Thin)];
                });
                if let Some(s) = b.sheet_mut(sheet) {
                    if s.rows.get(&h).is_none_or(|r| r.height.is_none()) {
                        s.row_mut(h).height = Some(21.);
                    }
                    if s.frozen == (0, 0) && h < 12 {
                        s.frozen = (h + 1, 0);
                    }
                }
            }
            // Words alone over it are its title.
            let top = head.unwrap_or(block.from.row);
            for r in (top.saturating_sub(3)..top).rev() {
                let Some(row) = b.sheet(sheet).and_then(|s| s.rows.get(&r)) else { continue };
                let full: Vec<_> =
                    row.cells.iter().filter(|x| !x.1.value.is_empty()).map(|x| (x.0, matches!(x.1.value, Value::Text(_)), x.1.style)).collect();
                if let [(c, true, style)] = full[..]
                    && b.style_of(style).size.is_none_or(|s| s <= 120)
                {
                    b.look(sheet, At::new(r, c).into(), |s| (s.size, s.bold) = (Some(160), true));
                    if let Some(s) = b.sheet_mut(sheet) {
                        s.row_mut(r).height = Some(26.);
                    }
                }
                break;
            }
            for (c, format) in &numbers {
                if let Some(h) = head {
                    b.look(sheet, At::new(h, *c).into(), |s| s.across = Across::Right);
                }
                if let Some(f) = format {
                    b.look(sheet, Area { from: At::new(first, *c), to: At::new(block.to.row, *c) }, |s| {
                        s.format = s.format.clone().or_else(|| Some((*f).into()))
                    });
                }
            }
            for r in last + 1..=block.to.row {
                let is_first = r == last + 1;
                b.look(sheet, row(r), |s| {
                    s.bold = is_first || r == block.to.row;
                    if is_first {
                        s.edges[2] = line(0x007a_8794, iceoff_calc::Stroke::Thin);
                    }
                    if r == block.to.row {
                        s.fill = Some([0xf4, 0xf7, 0xfa]);
                    }
                });
            }
            vec![]
        });
        // As wide as they need to be, with some air.
        let digit = self.book.digit.unwrap_or(7.);
        let top = head.unwrap_or(block.from.row);
        let wide: Vec<_> = (block.from.column..=block.to.column).map(|c| (c, self.need(c, top..block.to.row + 1, window))).collect();
        if let Some(s) = self.book.sheet_mut(sheet) {
            for (c, need) in wide.into_iter().filter(|w| w.1 > 0.) {
                s.set_width(c, c, Some(digits((need + 16.).ceil().clamp(64., 420.), digit)));
            }
        }
        self.show(self.anchor);
    }

    /// How wide a column has to be for what is in some of its rows.
    fn need(&self, c: u32, rows: Range<u32>, window: &Window) -> f32 {
        let mut need: f32 = 0.;
        for (r, row) in self.s().rows.range(rows) {
            let Some(cell) = row.get(c).filter(|x| !x.value.is_empty()) else { continue };
            let at = At::new(*r, c);
            let style = self.book.style_of(cell.style);
            if self.s().merge_at(at).is_some() || row.hidden || row.filtered {
                continue;
            }
            let text = self.shown((self.sheet, at), 11);
            // Only the longest few are measured.
            let about = text.chars().map(|c| if crate::look::is_wide(c) { 1. } else { 0.62 }).sum::<f32>() * self.em(style);
            if about + 14. > need {
                let w = words(&iceoff_doc::Rich::plain(&text), self.em(style), 9999., window);
                let long = (0..w.lines.lines.len()).map(|l| w.end_of(l)).fold(0., f32::max) * if style.bold { 1.06 } else { 1. };
                need = need.max(long + 2. * super::paint::PAD + 3.);
            }
        }
        need
    }

    // Copies

    pub fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let a = self.chosen();
        let used = self.used().unwrap_or_default().to;
        let to = At::new(a.to.row.min(used.row.max(a.from.row)), a.to.column.min(used.column.max(a.from.column)));
        let area = Area { from: a.from, to };
        let mut text = String::new();
        for r in area.from.row..=area.to.row {
            if self.s().rows.get(&r).is_some_and(|x| x.filtered || x.hidden) {
                continue;
            }
            for c in area.from.column..=area.to.column {
                if c > area.from.column {
                    text.push('\t');
                }
                let t = self.shown((self.sheet, At::new(r, c)), 17);
                if t.contains(['\t', '\n', '"']) { text.push_str(&format!("\"{}\"", t.replace('"', "\"\""))) } else { text.push_str(&t) }
            }
            text.push('\n');
        }
        if a.is_one() {
            text.pop();
        }
        let clip = self.book.clip(self.sheet, a, cut);
        let blocks = super::clip::blocks(self, area);
        if !crate::clip::put(&blocks, &text) {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        }
        self.clip = Some((clip, text));
        cx.notify();
    }

    pub fn paste(&mut self, values: bool, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        let there = item.as_ref().and_then(|c| c.text()).unwrap_or_default();
        let picture =
            item.iter().flat_map(|i| i.entries()).find_map(|e| if let gpui::ClipboardEntry::Image(i) = e { Some(i.bytes.clone()) } else { None });
        if let Some((d, _)) = self.figure_clip.as_ref().filter(|c| picture.as_ref() == Some(&c.1)) {
            return self.paste_figure(d.clone(), cx);
        }
        // From another workbook, with the numbers it had there.
        if let Some(graph) = picture.as_ref().and_then(|p| crate::clip::chart(p, cx)) {
            let at = self.anchor;
            let what = iceoff_calc::Sketch::Chart(graph.into());
            let from = iceoff_calc::Spot { at, by: (0., 0.) };
            return self.paste_figure(iceoff_calc::Drawing { from, id: 0, nth: None, to: iceoff_calc::Reach::Size(480., 290.), what }, cx);
        }
        if let Some(p) = picture.filter(|_| there.is_empty()) {
            return self.put_picture(&p, cx);
        }
        self.figure = None;
        let (sheet, to) = (self.sheet, self.chosen());
        let same = |a: &str, b: &str| a.replace("\r\n", "\n").trim_end_matches('\n') == b.trim_end_matches('\n');
        if let Some((clip, _)) = self.clip.clone().filter(|(_, t)| same(&there, t)) {
            self.drawn.borrow_mut().clear();
            let mut filled = to;
            self.change(cx, |b| {
                let (all, area) = b.paste(&clip, sheet, to, values);
                filled = area;
                all
            });
            if clip.cut {
                self.clip = None;
            }
            for at in filled.cells().take(500) {
                self.fit((sheet, at));
            }
            return self.choose_area(filled, cx);
        }
        // From elsewhere: a table keeps its looks where it brings some.
        let blocks = if values { vec![] } else { crate::clip::take() };
        let cells = super::clip::cells(&blocks).unwrap_or_else(|| super::clip::from_text(&there));
        if cells.is_empty() {
            return;
        }
        let (rows, columns) = (cells.len() as u32, cells.iter().map(Vec::len).max().unwrap_or(1) as u32);
        let area = Area { from: to.from, to: At::new((to.from.row + rows - 1).min(ROWS - 1), (to.from.column + columns - 1).min(COLUMNS - 1)) };
        self.change(cx, |b| {
            let mut all = vec![];
            for (r, row) in cells.iter().enumerate() {
                for (c, one) in row.iter().enumerate() {
                    let at = At::new(to.from.row + r as u32, to.from.column + c as u32);
                    if !area.has(at) {
                        continue;
                    }
                    b.put((sheet, at), &one.text);
                    if one.bold || one.italic {
                        b.look(sheet, at.into(), |s| (s.bold, s.italic) = (one.bold, one.italic));
                    }
                    all.push((sheet, at));
                }
            }
            all
        });
        for c in area.from.column..=area.to.column {
            for r in area.from.row..=area.to.row.min(area.from.row + 200) {
                self.fit((sheet, At::new(r, c)));
            }
        }
        self.choose_area(area, cx);
    }

    // Offers while a formula is typed

    pub fn offers(&self, _: &App) -> Vec<super::names::Offer> {
        let Some(t) = self.typing.as_ref().filter(|t| !t.alone) else { return vec![] };
        let Some((_, half)) = t.half() else { return vec![] };
        super::names::offers(half, &self.book, t.id)
    }

    pub fn take_offer(&mut self, o: &super::names::Offer, cx: &mut Context<Self>) {
        let Some(t) = &mut self.typing else { return };
        let Some((range, _)) = t.half() else { return };
        t.replace(range.clone(), &o.put);
        // Between the brackets.
        t.go(range.start + o.put.len() - usize::from(o.put.ends_with("()")), false);
        (t.offer, t.fresh) = (0, true);
        cx.notify();
    }

    // The mouse

    /// The cell under a point, also where the point is beyond the sheet's edge.
    pub fn at(&self, p: Point<Pixels>) -> At {
        let (x, y) = self.inside(p);
        self.plan().at(x, y)
    }

    /// A point of the window in the sheet's own steps.
    pub fn inside(&self, p: Point<Pixels>) -> (f64, f64) {
        let (fw, fh) = self.frozen();
        let (sx, sy) = self.scroll();
        let x = (f64::from(p.x - self.view.left()) - f64::from(self.side())) / f64::from(self.zoom);
        let y = (f64::from(p.y - self.view.top()) - f64::from(super::paint::HEAD)) / f64::from(self.zoom);
        (if x < fw { x } else { x + sx }, if y < fh { y } else { y + sy })
    }

    /// Where an area is in the window. What is frozen does not scroll.
    pub fn spot(&self, a: Area) -> Bounds<Pixels> {
        let p = self.plan();
        let (sx, sy) = self.scroll();
        let (rows, columns) = self.s().frozen;
        let z = f64::from(self.zoom);
        let x = |c: u32, edge: f64| (edge - if c >= columns { sx } else { 0. }) * z;
        let y = |r: u32, edge: f64| (edge - if r >= rows { sy } else { 0. }) * z;
        let (l, t) = (x(a.from.column, p.left(a.from.column)), y(a.from.row, p.top(a.from.row)));
        let (r, b) = (x(a.to.column, p.left(a.to.column + 1)), y(a.to.row, p.top(a.to.row) + p.high(a.to.row)));
        let origin = self.view.origin + point(px(self.side()), px(super::paint::HEAD));
        // Beyond what can be seen the numbers get too large for a screen.
        let cap = |n: f64| n.clamp(-20_000., 40_000.) as f32;
        Bounds::from_corners(origin + point(px(cap(l)), px(cap(t))), origin + point(px(cap(r)), px(cap(b))))
    }

    pub fn press(&mut self, p: Point<Pixels>, count: usize, keep: bool, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let q = p - self.view.origin;
        let (x, y) = (f32::from(q.x), f32::from(q.y));
        let (side, head) = (self.side(), super::paint::HEAD);
        if let Some(hold) = super::paint::bar_at(self, x, y) {
            self.hold = Some(hold);
            return;
        }
        let picks = self.typing.as_ref().is_some_and(|t| (t.picked.is_some() || t.wants_place()) && !super::paint::is_in_editor(self, p));
        if self.typing.is_some() && super::paint::is_in_editor(self, p) {
            let at = super::paint::letter_at(self, p, window);
            if let Some(t) = &mut self.typing {
                (t.in_line, t.fresh, t.picked) = (false, false, None);
                if count == 2 {
                    t.editor.select_all();
                } else {
                    t.go(at, keep);
                }
            }
            self.hold = Some(Hold::Letters);
            return cx.notify();
        }
        let plan = self.plan();
        if let Some((rows, which)) = super::paint::border_at(self, x, y) {
            if count == 2 {
                return self.fit_size(rows, which, window, cx);
            }
            let was = if rows { plan.high(which) } else { plan.wide(which) } as f32;
            self.hold = Some(Hold::Size { from: if rows { y } else { x }, rows, was, which });
            return;
        }
        if let Some((id, grip)) = self.figure_at(p).filter(|_| !picks && x >= side && y >= head) {
            if self.typing.is_some() && !self.enter(cx) {
                return;
            }
            if count == 2 && self.figure == Some(id) && matches!(self.figure().map(|d| &d.what), Some(iceoff_calc::Sketch::Chart(_))) {
                self.hold = None;
                return cx.emit(Told::Title(id));
            }
            self.figure = Some(id);
            if let Some(was) = self.figure().map(|d| self.rect(d)) {
                self.hold = Some(Hold::Figure { from: self.inside(p), grip, was });
            }
            return cx.notify();
        }
        self.figure = None;
        let at = self.at(p);
        if x < side || y < head {
            let (rows, columns) = (x < side, y < head);
            let a = match (rows, columns) {
                (true, true) => Area { from: At::default(), to: At::new(ROWS - 1, COLUMNS - 1) },
                (true, _) => Area { from: At::new(if keep { self.from.row } else { at.row }, 0), to: At::new(at.row, COLUMNS - 1) },
                _ => Area { from: At::new(0, if keep { self.from.column } else { at.column }), to: At::new(ROWS - 1, at.column) },
            };
            if picks {
                self.hold = Some(if rows { Hold::Rows } else { Hold::Columns });
                return self.pick(Area::new(a.from, a.to), cx);
            }
            if self.typing.is_some() && !self.enter(cx) {
                return;
            }
            if more {
                let now = self.chosen();
                self.others.push(now);
            } else {
                self.others.clear();
            }
            if !keep {
                self.anchor = a.from;
            }
            (self.from, self.head) = (a.from, a.to);
            self.hold = Some(if rows { Hold::Rows } else { Hold::Columns });
            return cx.notify();
        }
        if picks {
            let a = match (&self.typing, keep) {
                (Some(Typing { picked: Some(p), .. }), true) => Area::new(p.2.from, at),
                _ => at.into(),
            };
            self.hold = Some(Hold::Pick);
            return self.pick(a, cx);
        }
        if self.typing.is_some() && !self.enter(cx) {
            return;
        }
        if count == 2 && self.anchor == self.s().merge_at(at).map_or(at, |m| m.from) {
            self.hold = None;
            return self.edit(None, cx);
        }
        if super::paint::is_on_corner(self, p) {
            if count == 2 {
                return self.fill_down(cx);
            }
            self.hold = Some(Hold::Corner);
            return;
        }
        if !keep && !more && super::paint::is_on_edge(self, p) {
            self.hold = Some(Hold::Edge(at, self.chosen().from));
            return;
        }
        self.begun = None;
        if more && !keep {
            let now = self.chosen();
            self.others.push(now);
            (self.anchor, self.from, self.head) = (at, at, at);
            self.hold = Some(Hold::Cells);
            return cx.notify();
        }
        self.hold = Some(Hold::Cells);
        self.choose(at, keep, cx);
    }

    pub fn drag(&mut self, p: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.mouse = p;
        let q = p - self.view.origin;
        let (x, y) = (f32::from(q.x), f32::from(q.y));
        match self.hold {
            None => return,
            Some(Hold::Letters) => {
                let at = super::paint::letter_at(self, p, window);
                if let Some(t) = &mut self.typing {
                    t.go(at, true);
                }
            }
            Some(Hold::Bar { rows, off }) => {
                let to = super::paint::scroll_of(self, rows, if rows { y } else { x } - off);
                let (sx, sy) = self.scroll();
                if rows { self.scroll_to(sx, to) } else { self.scroll_to(to, sy) }
            }
            Some(Hold::Figure { grip, from, was }) => {
                let to = self.inside(p);
                let by = (to.0 - from.0, to.1 - from.1);
                let is_picture = self.figure().is_some_and(|d| matches!(d.what, iceoff_calc::Sketch::Picture(_)));
                // A hand that trembles while it presses moves nothing.
                if self.moving.is_some() || by.0.abs() + by.1.abs() > 4. {
                    self.moving = self.figure.map(|id| (id, self.pulled(grip, was, by, is_picture)));
                }
                self.keep_scrolling(window, cx);
            }
            Some(Hold::Size { rows, which, from, was }) => {
                let new = (was + (if rows { y } else { x } - from) / self.zoom).max(0.);
                let digit = self.book.digit.unwrap_or(7.);
                let a = self.chosen();
                let whole = if rows {
                    a.columns() == COLUMNS && (a.from.row..=a.to.row).contains(&which)
                } else {
                    a.rows() == ROWS && (a.from.column..=a.to.column).contains(&which)
                };
                let (first, last) = if !whole {
                    (which, which)
                } else if rows {
                    (a.from.row, a.to.row.min(a.from.row + 20_000))
                } else {
                    (a.from.column, a.to.column)
                };
                if let Some(s) = self.book.sheet_mut(self.sheet) {
                    if rows {
                        (first..=last).for_each(|r| s.row_mut(r).height = Some(new.round() / POINT));
                    } else {
                        s.set_width(first, last, Some(digits(new.round(), digit)));
                    }
                }
            }
            Some(_) => {
                self.follow(cx);
                self.keep_scrolling(window, cx);
            }
        }
        cx.notify();
    }

    /// What is held goes to where the mouse is.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let at = self.at(self.mouse);
        match self.hold {
            Some(Hold::Cells) => self.head = at,
            Some(Hold::Rows) if self.typing.is_none() => self.head = At::new(at.row, COLUMNS - 1),
            Some(Hold::Columns) if self.typing.is_none() => self.head = At::new(ROWS - 1, at.column),
            Some(h @ (Hold::Pick | Hold::Rows | Hold::Columns)) => {
                let Some(from) = self.typing.as_ref().and_then(|t| t.picked.as_ref()).map(|p| p.2.from) else { return };
                // The end that was pressed first stays.
                let first = self.pick_from.get_or_insert(from);
                let first = *first;
                let a = match h {
                    Hold::Rows => Area { from: At::new(first.row.min(at.row), 0), to: At::new(first.row.max(at.row), COLUMNS - 1) },
                    Hold::Columns => Area { from: At::new(0, first.column.min(at.column)), to: At::new(ROWS - 1, first.column.max(at.column)) },
                    _ => Area::new(first, at),
                };
                self.pick(a, cx);
            }
            Some(Hold::Corner) => {
                let a = self.chosen();
                let rows = (i64::from(at.row) - i64::from(a.to.row)).max(i64::from(a.from.row) - i64::from(at.row));
                let columns = (i64::from(at.column) - i64::from(a.to.column)).max(i64::from(a.from.column) - i64::from(at.column));
                self.goes_to = (rows > 0 || columns > 0).then(|| {
                    if rows >= columns {
                        Area { from: At::new(a.from.row.min(at.row), a.from.column), to: At::new(a.to.row.max(at.row), a.to.column) }
                    } else {
                        Area { from: At::new(a.from.row, a.from.column.min(at.column)), to: At::new(a.to.row, a.to.column.max(at.column)) }
                    }
                });
            }
            Some(Hold::Edge(from, _)) => {
                let a = self.chosen();
                let go = |n: u32, by: i64, long: u32, most: u32| (i64::from(n) + by).clamp(0, i64::from(most - long)) as u32;
                let r = go(a.from.row, i64::from(at.row) - i64::from(from.row), a.rows(), ROWS);
                let c = go(a.from.column, i64::from(at.column) - i64::from(from.column), a.columns(), COLUMNS);
                let to = Area { from: At::new(r, c), to: At::new(r + a.rows() - 1, c + a.columns() - 1) };
                self.goes_to = (to != a).then_some(to);
            }
            _ => {}
        }
    }

    /// While something is held beyond the edge, the sheet goes on by itself.
    fn keep_scrolling(&mut self, window: &Window, cx: &mut Context<Self>) {
        let way = |c: &Self| {
            let q = c.mouse - c.view.origin;
            let (x, y) = (f32::from(q.x), f32::from(q.y));
            let (w, h) = (f32::from(c.view.size.width), f32::from(c.view.size.height));
            let of = |v: f32, least: f32, most: f32| {
                if v < least {
                    (v - least) / 3.
                } else if v > most {
                    (v - most) / 3.
                } else {
                    0.
                }
            };
            let (fw, fh) = c.frozen();
            let (sx, sy) = c.scroll();
            let left = c.side() + if sx > 0. { fw as f32 * c.zoom } else { 0. };
            let top = super::paint::HEAD + if sy > 0. { fh as f32 * c.zoom } else { 0. };
            (of(x, left, w - 12.).clamp(-40., 40.), of(y, top, h - 12.).clamp(-40., 40.))
        };
        if way(self) == (0., 0.) {
            self.scrolling = None;
            return;
        }
        if self.scrolling.is_some() {
            return;
        }
        self.scrolling = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(16)).await;
                let goes = this.update(cx, |c, cx| {
                    let (dx, dy) = way(c);
                    if (dx, dy) == (0., 0.) || c.hold.is_none() {
                        c.scrolling = None;
                        return false;
                    }
                    let (x, y) = c.scroll();
                    c.scroll_to(x + f64::from(dx), y + f64::from(dy));
                    c.follow(cx);
                    cx.notify();
                    true
                });
                if !matches!(goes, Ok(true)) {
                    return;
                }
            }
        }));
    }

    pub fn let_go(&mut self, copies: bool, cx: &mut Context<Self>) {
        let (hold, to) = (self.hold.take(), self.goes_to.take());
        self.pick_from = None;
        self.scrolling = None;
        let (a, sheet) = (self.chosen(), self.sheet);
        match (hold, to) {
            (Some(Hold::Corner), Some(to)) => {
                self.change(cx, |b| b.go_on(sheet, a, to));
                self.choose_area(to, cx);
            }
            (Some(Hold::Edge(..)), Some(to)) => {
                self.drawn.borrow_mut().clear();
                self.change(cx, |b| {
                    let clip = b.clip(sheet, a, !copies);
                    b.paste(&clip, sheet, to, false).0
                });
                self.choose_area(to, cx);
            }
            (Some(Hold::Edge(at, _)), None) => self.choose(at, false, cx),
            (Some(Hold::Size { .. }), _) => cx.emit(Told::Changed),
            (Some(Hold::Figure { grip, .. }), _) => {
                if let Some((id, r)) = self.moving.take() {
                    self.place_figure(id, r, grip != (0, 0), cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Puts a chart or a picture somewhere else.
    pub fn place_figure(&mut self, id: u32, [x, y, w, h]: [f64; 4], is_new_size: bool, cx: &mut Context<Self>) {
        let (sheet, plan) = (self.sheet, self.plan());
        self.change(cx, |b| {
            let was = b.sheet(sheet).and_then(|s| s.drawings.iter().find(|d| d.id == id)).map(|d| super::figure::rect(b, sheet, &plan, d));
            if let Some(d) = b.sheet_mut(sheet).and_then(|s| s.drawings.iter_mut().find(|d| d.id == id)) {
                d.from = super::figure::spot_of(&plan, x, y);
                let (w, h) = if is_new_size { (w, h) } else { was.map_or((w, h), |r| (r[2], r[3])) };
                d.to = match d.to {
                    iceoff_calc::Reach::Spot(_) => iceoff_calc::Reach::Spot(super::figure::spot_of(&plan, x + w, y + h)),
                    iceoff_calc::Reach::Size(..) => iceoff_calc::Reach::Size(w as f32, h as f32),
                };
            }
            vec![]
        });
    }

    pub fn remove_figure(&mut self, cx: &mut Context<Self>) {
        let (sheet, Some(id)) = (self.sheet, self.figure.take()) else { return };
        self.change(cx, |b| {
            if let Some(s) = b.sheet_mut(sheet) {
                s.drawings.retain(|d| d.id != id);
            }
            vec![]
        });
    }

    /// A double press on the corner: down as far as the column beside goes.
    fn fill_down(&mut self, cx: &mut Context<Self>) {
        let (a, sheet) = (self.chosen(), self.sheet);
        let s = self.s();
        let full = |r: u32, c: u32| s.cell(At::new(r, c)).is_some_and(|c| !c.value.is_empty());
        let beside = [a.from.column.checked_sub(1), Some(a.to.column + 1)].into_iter().flatten().find(|c| full(a.to.row + 1, *c));
        let Some(c) = beside else { return };
        let mut last = a.to.row + 1;
        while full(last + 1, c) && last + 1 < ROWS - 1 {
            last += 1;
        }
        let to = Area { from: a.from, to: At::new(last, a.to.column) };
        self.change(cx, |b| b.go_on(sheet, a, to));
        self.choose_area(to, cx);
    }

    /// As wide, or as high, as what is in it.
    fn fit_size(&mut self, rows: bool, which: u32, window: &Window, cx: &mut Context<Self>) {
        let a = self.chosen();
        let digit = self.book.digit.unwrap_or(7.);
        let sheet = self.sheet;
        if rows {
            let whole = a.columns() == COLUMNS && (a.from.row..=a.to.row).contains(&which);
            let last = self.used().map_or(0, |u| u.to.row);
            let all = if whole { a.from.row..a.to.row.min(last) + 1 } else { which..which + 1 };
            if let Some(s) = self.book.sheet_mut(sheet) {
                all.clone().for_each(|r| s.row_mut(r).height = None);
            }
            self.fit_rows(all, window);
        } else {
            let whole = a.rows() == ROWS && (a.from.column..=a.to.column).contains(&which);
            let last = self.used().map_or(0, |u| u.to.column);
            let all = if whole { a.from.column..a.to.column.min(last) + 1 } else { which..which + 1 };
            let new: Vec<_> = all.map(|c| (c, self.need(c, 0..ROWS, window))).collect();
            if let Some(s) = self.book.sheet_mut(sheet) {
                for (c, need) in new {
                    s.set_width(c, c, (need > 0.).then(|| digits(need.ceil().min(640.), digit)));
                }
            }
        }
        cx.emit(Told::Changed);
        cx.notify();
    }

    // For the input method

    fn units(&self, r: &Range<usize>) -> Range<usize> {
        let text = self.typing.as_ref().map_or("", |t| t.text());
        let start = text[..r.start].encode_utf16().count();
        start..start + text[r.clone()].encode_utf16().count()
    }

    fn take(&mut self, range: Option<Range<usize>>) {
        if let (Some(r), Some(t)) = (range, &mut self.typing) {
            let r = bytes_of(t.text(), r.start)..bytes_of(t.text(), r.end.max(r.start));
            t.editor.select(Place { at: r.start, ..Place::default() }, Place { at: r.end, ..Place::default() });
        }
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = &mut self.typing {
            (t.picked, t.alone, t.offer) = (None, false, 0);
        }
        cx.notify();
    }
}

impl EntityInputHandler for Cells {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let t = self.typing.as_ref()?;
        let bytes = bytes_of(t.text(), range.start)..bytes_of(t.text(), range.end.max(range.start));
        let made = t.text()[bytes.clone()].to_owned();
        adjusted.replace(self.units(&bytes));
        Some(made)
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let Some(t) = &self.typing else { return Some(UTF16Selection { range: 0..0, reversed: false }) };
        let s = t.editor.selection();
        Some(UTF16Selection { range: self.units(&t.range()), reversed: s.head < s.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.typing.as_ref()?.editor.making().map(|r| self.units(&r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = &mut self.typing {
            t.editor.settle();
        }
        self.typed(cx);
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_none() {
            if text.is_empty() {
                return;
            }
            self.edit(Some(""), cx);
        }
        let making = self.typing.as_ref().is_some_and(|t| t.editor.making().is_some());
        if !making {
            self.take(range);
        }
        if let Some(t) = &mut self.typing {
            if making {
                t.editor.unmake();
            }
            t.editor.insert(&text.replace("\r\n", "\n").replace('\r', "\n"));
        }
        self.typed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.typing.is_none() {
            if text.is_empty() {
                return;
            }
            self.edit(Some(""), cx);
        }
        if self.typing.as_ref().is_some_and(|t| t.editor.making().is_none()) {
            self.take(range);
        }
        if let Some(t) = &mut self.typing {
            t.editor.make(text, selected.map_or(text.len(), |s| bytes_of(text, s.end)));
        }
        self.typed(cx);
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        // Before anything is typed, where it will be.
        let Some(t) = &self.typing else { return Some(self.spot(self.anchor.into())) };
        let at = bytes_of(t.text(), range.start);
        Some(super::paint::caret(self, at, window))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        self.typing.as_ref()?;
        let at = super::paint::letter_at(self, at, window);
        Some(self.units(&(at..at)).start)
    }
}

impl Render for Cells {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("cells")
            .key_context("Cells")
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(Self::go))
            .on_action(cx.listener(Self::act))
            .on_action(cx.listener(Self::cell))
            .child(Grid { cells: cx.entity() })
    }
}
