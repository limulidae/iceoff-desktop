//! The window of a workbook: one bar, one line for what is in a cell, the sheet, and at the foot the others and what is chosen adds up to.

mod askbar;
mod cells;
mod clip;
mod draw;
mod drawer;
pub mod figure;
mod keep;
mod leaf;
mod mark;
mod names;
mod paint;
mod pick;
mod plan;
mod print;
mod sieve;
mod typing;
mod wish;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, CursorStyle, Div, Entity, FocusHandle, Focusable, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Render, SharedString, Stateful, Styled, Subscription, Task, Window, WindowBounds, anchored, canvas, deferred, div,
    point, prelude::*, px, rgb, svg,
};
use iceoff_calc::{Across, Area, At, Book, COLUMNS, Down, Format, Id, Ink, Only, ROWS, Value, When};
use iceoff_doc::Trait;

use crate::bar::{button, framed, is_night, pressable};
use crate::field::{Field, Said};
use crate::frame::{self, below};
use crate::look::{Light, face};
use crate::renew::{self, Stage};
use crate::shelf::{self, CloseWindow, Left, ShowFile};
use crate::words::{self, keys};
use crate::writer::Do;
pub use cells::Cell;
use cells::{Cells, Edges, Told};
pub use keep::Keep;
pub use keep::{is_book, is_excel};

/// How high the line over the sheet is, and the strip at its foot.
const LINE: f32 = 34.;
const FOOT: f32 = 36.;
/// Where the first row begins in the window.
const HEADS: f32 = 122.;

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Aligned,
    /// For cells, where the mouse was pressed.
    Cells,
    Document,
    /// Charts to choose from.
    Draw,
    Edges,
    Fill,
    Format,
    Ink,
    /// What is to be marked.
    Mark,
    More,
    Renew,
    /// The list some cells are chosen from.
    Pick,
    /// Which rows are to be seen.
    Sieve,
    /// What can be done with a sheet.
    Sheet(u32),
    Size,
}

/// The card for a column of a table.
struct Sieve {
    table: Area,
    column: u32,
    kind: sieve::Kind,
    /// Too many different numbers to pick from.
    is_measured: bool,
    items: Vec<sieve::Item>,
    field: Entity<Field>,
}

/// The card for marking what matters in some cells.
struct Marker {
    area: Area,
    name: String,
    kind: sieve::Kind,
    all: Vec<iceoff_calc::Among>,
    field: Entity<Field>,
    /// Which of the four colours.
    colour: usize,
}

pub struct Board {
    cells: Entity<Cells>,
    keep: Arc<Mutex<Keep>>,
    path: Option<PathBuf>,
    before: Option<PathBuf>,
    open: Option<(Open, Point<Pixels>)>,
    /// The name of a cell to go to, while it is typed.
    going: Option<Entity<Field>>,
    naming: Option<(u32, Entity<Field>)>,
    finding: Option<Entity<Field>>,
    sieve: Option<Sieve>,
    marker: Option<Marker>,
    drawer: Option<drawer::Drawer>,
    picker: Option<pick::Picker>,
    /// How far the list of a cell is scrolled.
    choice_at: gpui::ScrollHandle,
    title: Option<drawer::Titled>,
    /// What is to be printed, while it is looked at, and the pages while they are made.
    sheaf: Option<print::Sheaf>,
    printing: Option<Task<()>>,
    made: Option<PathBuf>,
    found: (Vec<Id>, usize),
    sorry: Option<SharedString>,
    saving: Option<Task<()>>,
    unsaved: bool,
    warned: bool,
    place: Option<WindowBounds>,
    pressed: Option<Point<Pixels>>,
    rest: FocusHandle,
    leaving: Option<Task<()>>,
    chosen: bool,
    _heard: Vec<Subscription>,
}

/// Light colours for behind words, and strong ones for the words themselves, that go with each other.
const FILLS: [u32; 14] =
    [0xf1f3f5, 0xfff3c4, 0xffe3d3, 0xfbdce6, 0xe6e0fa, 0xd9e9fc, 0xd6f0df, 0xc9d1d9, 0xffd966, 0xf6a77b, 0xec8fae, 0xab9bea, 0x86b7f3, 0x86cf9f];
const INKS: [u32; 7] = [0x5c6875, 0xb45309, 0xc81e1e, 0xbe185d, 0x7c3aed, 0x1d5fc4, 0x15803d];

fn ink(c: u32) -> Ink {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Patterns that are offered, each with its name.
fn formats() -> [(&'static str, Option<&'static str>); 10] {
    let zh = words::is_chinese();
    [
        (words::as_it_is(), None),
        (words::a_number(), Some("#,##0")),
        (words::a_decimal(), Some("#,##0.00")),
        (words::money(), Some(if zh { "\"NT$\"#,##0" } else { "\"$\"#,##0.00" })),
        (words::percent(), Some("0%")),
        (words::a_day(), Some("yyyy/m/d")),
        (words::own_year(), Some("[$-404]e/m/d")),
        (words::a_time(), Some("h:mm")),
        (words::only_words(), Some("@")),
        ("", None),
    ]
}

impl Board {
    pub fn new(keep: Keep, book: Book, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let light = if is_night(window) { Light::night() } else { Light::day() };
        let cells = cx.new(|cx| {
            let mut c = Cells::new(book, light, cx);
            c.fit_all();
            c
        });
        window.focus(&cells.read(cx).focus.clone(), cx);
        let heard = vec![
            cx.observe(&cells, |_, _, cx| cx.notify()),
            cx.observe_in(&renew::the(cx), window, |d, r, window, cx| {
                if let (Stage::Failed(_), Some(at)) = (&r.read(cx).stage, d.pressed) {
                    d.pressed = None;
                    d.open = Some((Open::Renew, at));
                }
                if r.read(cx).is_still() {
                    d.open = None;
                    window.focus(&d.rest, cx);
                } else if d.rest.is_focused(window) {
                    window.focus(&d.cells.focus_handle(cx), cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&cells, window, |d, _, told: &Told, window, cx| match told {
                Told::Changed => d.save_soon(window, cx),
                Told::Say(what) => d.say(what.clone(), cx),
                Told::Menu(at) => {
                    d.open = Some((Open::Cells, *at));
                    cx.notify();
                }
                Told::Sieve(table, column) => {
                    if !d.is_sieving(*table, *column) {
                        d.sieves(*table, *column, window, cx);
                    }
                }
                Told::Pick(area) => d.picks(*area, window, cx),
                Told::Mark(area) => d.marks(*area, window, cx),
                Told::Draw(table) => d.draws(table, window, cx),
                Told::Title(id) => d.titles(*id, window, cx),
                Told::Sheet => {
                    d.open = None;
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |d, window, cx| {
                if !d.chosen {
                    let light = if is_night(window) { Light::night() } else { Light::day() };
                    d.set_light(light, cx);
                }
            }),
        ];
        let path = keep.path().or(keep.from()).map(Path::to_owned);
        let sorry = path.as_deref().filter(|p| keep::is_made_anew(p) && !keep::is_text(p)).map(|_| words::from_old().into());
        Self {
            _heard: heard,
            before: None,
            cells,
            chosen: false,
            finding: None,
            sieve: None,
            marker: None,
            drawer: None,
            picker: None,
            choice_at: gpui::ScrollHandle::new(),
            title: None,
            sheaf: None,
            printing: None,
            made: None,
            found: (vec![], 0),
            going: None,
            keep: Arc::new(Mutex::new(keep)),
            leaving: None,
            naming: None,
            open: None,
            path,
            place: None,
            pressed: None,
            rest: cx.focus_handle(),
            saving: None,
            sorry,
            unsaved: false,
            warned: false,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn name(&self, cx: &App) -> String {
        let now = keep::title(&self.cells.read(cx).book);
        match self.path.as_deref().and_then(Path::file_stem) {
            Some(s) => s.to_string_lossy().into_owned(),
            None if now.is_empty() => words::untitled_book().to_owned(),
            None => now,
        }
    }

    // Keeping

    fn save_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        // One picks several things from that card.
        self.open = self.open.filter(|o| matches!(o.0, Open::Sieve | Open::Mark | Open::Pick));
        self.unsaved = true;
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let mut wait = 700;
            loop {
                cx.background_executor().timer(Duration::from_millis(wait)).await;
                // A large workbook takes a while to write, and nobody should have to wait for it.
                let Ok(job) = this.update(cx, |d, cx| (d.keep.clone(), d.cells.read(cx).book.clone())) else { return };
                let version = job.1.version();
                let done = cx.background_spawn(async move { job.0.lock().unwrap_or_else(PoisonError::into_inner).write(&job.1) }).await;
                match this.update(cx, |d, cx| d.wrote(done, version, cx)) {
                    Ok(true) => wait = 4000,
                    _ => return,
                }
            }
        }));
        cx.notify();
    }

    /// Notes how a try to write went. True if it is to be tried again.
    fn wrote(&mut self, done: anyhow::Result<()>, version: u64, cx: &mut Context<Self>) -> bool {
        let (path, before) = {
            let keep = self.keep.lock().unwrap_or_else(PoisonError::into_inner);
            (keep.path().or(keep.from()).map(Path::to_owned), keep.before().map(Path::to_owned))
        };
        let first = self.before.is_none() && before.is_some();
        self.before = before;
        if path != self.path {
            if let (Some(old), Some(new)) = (self.path.as_deref().filter(|p| keep::is_made_anew(p)), &path) {
                let ending = old.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let name = new.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.say(words::kept_as(&name, &ending), cx);
            }
            self.path = path;
            cx.defer(|cx| shelf::remember(cx));
        }
        cx.notify();
        match done {
            Ok(()) => {
                if version == self.cells.read(cx).book.version() {
                    (self.unsaved, self.warned) = (false, false);
                }
                if first {
                    self.say(words::excel_kept(), cx);
                }
                false
            }
            Err(e) => {
                eprintln!("iceoff: not written: {e:#}");
                // Excel lets nobody else write a file it has open. It is tried again until it is closed there.
                self.say(if self.path.is_some() { words::excel_is_open() } else { words::not_saved() }, cx);
                true
            }
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        self.cells.update(cx, |c, cx| c.enter(cx));
        if !self.unsaved {
            return;
        }
        self.saving = None;
        let book = self.cells.read(cx).book.clone();
        let done = self.keep.lock().unwrap_or_else(PoisonError::into_inner).write(&book);
        self.wrote(done, book.version(), cx);
    }

    /// Whether everything is written, so that the window may go. If not, the person is told why it stays, or under what other name it is kept.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.save(cx);
        if !self.unsaved || self.warned {
            return true;
        }
        let book = self.cells.read(cx).book.clone();
        let aside = self.keep.lock().unwrap_or_else(PoisonError::into_inner).aside(&book);
        if aside.is_ok() {
            self.wrote(Ok(()), book.version(), cx);
            self.say(words::kept_aside(&self.name(cx)), cx);
        } else {
            self.warned = true;
            self.say(words::close_unsaved(), cx);
        }
        false
    }

    pub fn settle(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.save(cx);
        if self.unsaved { Err(words::cannot_leave(&self.name(cx))) } else { Ok(()) }
    }

    /// Whether nobody has done anything here yet.
    pub fn is_untouched(&self, cx: &App) -> bool {
        let c = self.cells.read(cx);
        self.path.is_none() && !self.unsaved && !c.book.can_undo() && c.typing.is_none()
    }

    pub fn left(&self) -> Option<Left> {
        let b = self.place?.get_bounds();
        let window = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
        Some(Left { path: self.path.clone()?, window, ..Left::default() })
    }

    // What the window itself does

    fn set_light(&mut self, light: Light, cx: &mut Context<Self>) {
        self.cells.update(cx, |c, cx| {
            c.light = light;
            c.drawn.borrow_mut().clear();
            cx.notify();
        });
        for f in self
            .finding
            .iter()
            .chain(&self.going)
            .chain(self.naming.iter().map(|n| &n.1))
            .chain(self.sieve.iter().map(|s| &s.field))
            .chain(self.marker.iter().map(|m| &m.field))
            .chain(self.picker.iter().map(|p| p.field()))
            .chain(self.title.iter().map(|t| &t.field))
        {
            f.update(cx, |f, _| f.light = light);
        }
        if let Some(s) = &self.sheaf {
            s.lit(light, cx);
        }
        cx.notify();
    }

    pub fn say(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.made = None;
        self.sorry = Some(what.into());
        self.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |d, cx| {
                d.sorry = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn asked(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Do::Find => self.find(window, cx),
            Do::Leave => {
                self.open = None;
                self.stop_finding(window, cx);
            }
            Do::Zoom(_) => self.cells.update(cx, |c, cx| c.act(what, window, cx)),
            _ => {}
        }
        cx.notify();
    }

    fn act(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.cells.update(cx, |c, cx| {
            window.focus(&c.focus.clone(), cx);
            c.act(what, window, cx);
        });
        cx.notify();
    }

    fn cell(&mut self, what: &Cell, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.cells.update(cx, |c, cx| {
            window.focus(&c.focus.clone(), cx);
            c.cell(what, window, cx);
        });
        cx.notify();
    }

    fn opens(&mut self, what: Open, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.open = if self.open.is_some_and(|o| o.0 == what) { None } else { Some((what, at)) };
        cx.notify();
    }

    fn show_file(&mut self, _: &ShowFile, _: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(path) = &self.path {
            cx.reveal_path(path);
        }
        cx.notify();
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(cx) {
            self.place = Some(window.window_bounds());
            window.remove_window();
        }
    }

    // Finding

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &self.finding {
            f.update(cx, |f, cx| f.select_all(cx));
            return window.focus(&f.focus_handle(cx), cx);
        }
        let light = self.cells.read(cx).light;
        let field = cx.new(|cx| Field::new("", words::find(), light, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, f, said: &Said, window, cx| match said {
            Said::Changed => {
                let text = f.read(cx).text().to_owned();
                d.look_for(&text, cx);
            }
            Said::Enter(back) => d.next_found(*back, cx),
            Said::Leave => d.stop_finding(window, cx),
        })
        .detach();
        self.finding = Some(field);
        cx.notify();
    }

    /// All cells with these words in them, on every sheet, beginning with the one in sight.
    fn look_for(&mut self, text: &str, cx: &mut Context<Self>) {
        let c = self.cells.read(cx);
        let wanted = text.trim().to_lowercase();
        let mut all: Vec<Id> = vec![];
        if !wanted.is_empty() {
            let sheets = c.book.sheets().iter().filter(|s| !s.hidden && !s.is_other);
            let (here, others): (Vec<_>, Vec<_>) = sheets.partition(|s| s.id == c.sheet);
            for s in here.into_iter().chain(others) {
                for (r, row) in &s.rows {
                    for (k, cell) in row.cells.iter().filter(|x| !x.1.value.is_empty()) {
                        let id = (s.id, At::new(*r, *k));
                        let has = match &cell.value {
                            Value::Text(t) => t.to_lowercase().contains(&wanted),
                            _ => c.shown(id, 11).to_lowercase().contains(&wanted) || c.source(id).to_lowercase().contains(&wanted),
                        };
                        if has {
                            all.push(id);
                        }
                    }
                }
            }
        }
        self.found = (all, 0);
        self.show_found(cx);
    }

    fn next_found(&mut self, back: bool, cx: &mut Context<Self>) {
        let n = self.found.0.len();
        if n > 0 {
            self.found.1 = if back { (self.found.1 + n - 1) % n } else { (self.found.1 + 1) % n };
            self.show_found(cx);
        }
    }

    fn show_found(&mut self, cx: &mut Context<Self>) {
        if let Some((sheet, at)) = self.found.0.get(self.found.1).copied() {
            self.cells.update(cx, |c, cx| {
                c.open_sheet(sheet, cx);
                c.choose(at, false, cx);
            });
        }
        cx.notify();
    }

    fn stop_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = None;
        self.found = (vec![], 0);
        window.focus(&self.cells.focus_handle(cx), cx);
        cx.notify();
    }

    fn finder(&self, light: Light, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = self.finding.clone()?;
        let empty = field.read(cx).text().is_empty();
        let told = match &self.found {
            (all, now) if !all.is_empty() => words::of(now + 1, all.len()),
            _ if empty => String::new(),
            _ => words::nothing().to_owned(),
        };
        let step = |icon, tip: &str, back| {
            button(icon, tip.to_owned(), false, light).size(px(28.)).on_click(cx.listener(move |d, _, _, cx| d.next_found(back, cx)))
        };
        let row = div().w(px(372.)).h(px(42.)).flex().items_center().gap(px(3.)).pl(px(12.)).pr(px(6.)).child(field);
        let row = row
            .child(div().flex_none().px(px(6.)).text_size(px(12.5)).text_color(light.faint).child(told))
            .child(step("up", words::previous(), true))
            .child(step("down", words::next(), false))
            .child(
                button("close", words::close().to_owned(), false, light)
                    .size(px(28.))
                    .on_click(cx.listener(|d, _, window, cx| d.stop_finding(window, cx))),
            );
        Some(div().absolute().top(px(paint::HEAD + 8.)).right(px(24.)).child(frame::card(row, light)).into_any_element())
    }

    // The bar

    fn tool(&self, icon: &'static str, tip: String, what: Cell, on: bool, light: Light, cx: &Context<Self>) -> AnyElement {
        button(icon, tip, on, light).on_click(cx.listener(move |d, _, window, cx| d.cell(&what, window, cx))).into_any_element()
    }

    /// A button that opens something.
    fn opener(&self, icon: &'static str, tip: &str, what: Open, light: Light, cx: &Context<Self>) -> AnyElement {
        let is_open = self.open.is_some_and(|o| o.0 == what);
        button(icon, if is_open { String::new() } else { tip.to_owned() }, is_open, light)
            .on_click(cx.listener(move |d, e: &ClickEvent, _, cx| d.opens(what, below(e.position()), cx)))
            .into_any_element()
    }

    /// The tools, in the order they stand in, each with how soon it goes where there is no room.
    fn tools(&self, light: Light, cx: &Context<Self>) -> Vec<(u8, f32, AnyElement)> {
        let c = self.cells.read(cx);
        let s = c.style().clone();
        let turn = |icon, name: &str, key: String, t: Trait, on| {
            button(icon, format!("{name}  {key}"), on, light)
                .on_click(cx.listener(move |d, _, window, cx| d.act(&Do::Turn(t), window, cx)))
                .into_any_element()
        };
        let gap = || div().w(px(1.)).h(px(18.)).mx(px(5.)).flex_none().bg(light.line).into_any_element();
        let now = formats().into_iter().find(|f| f.1 == s.format.as_deref()).map_or("…", |f| f.0);
        let label = |id: &'static str, text: String, wide: f32, what: Open| {
            pressable(id, self.open.is_some_and(|o| o.0 == what), light)
                .h(px(32.))
                .w(px(wide))
                .pl(px(9.))
                .pr(px(3.))
                .text_size(px(13.5))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text))
                .child(svg().path("down").size(px(16.)).flex_none().text_color(light.faint))
                .on_click(cx.listener(move |d, e: &ClickEvent, _, cx| d.opens(what, below(e.position()), cx)))
                .into_any_element()
        };
        let size = f32::from(s.size.or(c.book.usual.as_ref().map(|u| u.1)).unwrap_or(110)) / 10.;
        let across = match s.across {
            Across::Middle | Across::Over => "middle",
            Across::Right => "right",
            _ => "left",
        };
        let merged = c.s().merge_at(c.anchor).is_some();
        vec![
            (3, 96., label("format", now.to_owned(), 96., Open::Format)),
            (4, 32., self.tool("digit-less", words::fewer_places().to_owned(), Cell::Places(-1), false, light, cx)),
            (4, 32., self.tool("digit-more", words::more_places().to_owned(), Cell::Places(1), false, light, cx)),
            (4, 11., gap()),
            (7, 52., label("size", size.to_string(), 52., Open::Size)),
            (0, 32., turn("bold", words::bold(), keys("⌘B", "Ctrl+B"), Trait::Bold, s.bold)),
            (8, 32., turn("italic", words::italic(), keys("⌘I", "Ctrl+I"), Trait::Italic, s.italic)),
            (8, 32., turn("underline", words::underline(), keys("⌘U", "Ctrl+U"), Trait::Underline, s.underline)),
            (5, 32., self.opener("ink", words::ink(), Open::Ink, light, cx)),
            (2, 32., self.opener("fill", words::fill(), Open::Fill, light, cx)),
            (2, 11., gap()),
            (3, 32., self.opener("edges", words::edges(), Open::Edges, light, cx)),
            (3, 32., self.opener(across, words::aligned(), Open::Aligned, light, cx)),
            (6, 32., self.tool("wrap", words::wraps().to_owned(), Cell::Wrap, s.wraps, light, cx)),
            (6, 32., self.tool("merge", if merged { words::unmerge() } else { words::merge() }.to_owned(), Cell::Merge, merged, light, cx)),
            (3, 11., gap()),
            (
                0,
                32.,
                button("drop", format!("{}  {}", words::ask_the_ai(), keys("⌘J", "Ctrl+J")), c.asking.is_some(), light)
                    .on_click(cx.listener(|d, _, window, cx| d.act(&Do::Ask, window, cx)))
                    .into_any_element(),
            ),
            (0, 32., self.tool("sum", format!("{}  {}", words::total(), keys("⌥⇧=", "Alt+=")), Cell::Sum, false, light, cx)),
            (1, 32., self.tool("table", words::dress().to_owned(), Cell::Dress, false, light, cx)),
            (1, 32., self.tool("chart", words::charts().to_owned(), Cell::Draw, self.open.is_some_and(|o| o.0 == Open::Draw), light, cx)),
            (4, 32., self.tool("marker", words::mark_out().to_owned(), Cell::Mark, self.open.is_some_and(|o| o.0 == Open::Mark), light, cx)),
            (5, 32., self.tool("pick", words::from_a_list().to_owned(), Cell::Pick, self.open.is_some_and(|o| o.0 == Open::Pick), light, cx)),
            (
                4,
                32.,
                self.tool(
                    "sieve",
                    format!("{}  {}", words::look_at(), keys("⇧⌘L", "Ctrl+Shift+L")),
                    Cell::Sieve,
                    self.open.is_some_and(|o| o.0 == Open::Sieve),
                    light,
                    cx,
                ),
            ),
        ]
    }

    /// The tools there is room for, and the others for a card of their own.
    fn sorted(&self, room: f32, light: Light, cx: &Context<Self>) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let all = self.tools(light, cx);
        let wide = |last: u8| all.iter().filter(|t| t.0 <= last).map(|t| t.1 + 1.).sum::<f32>();
        let last = (0..=8).rev().find(|l| wide(*l) + if *l < 8 { 33. } else { 0. } <= room).unwrap_or(0);
        let (mut shown, mut others) = (vec![], vec![]);
        for (rank, wide, tool) in all {
            if rank <= last {
                shown.push(tool);
            } else if wide > 12. {
                others.push(tool);
            }
        }
        (shown, others)
    }

    fn bar(&self, window: &Window, light: Light, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = self.cells.read(cx);
        let (undo, redo) = (c.book.can_undo() || c.typing.is_some(), c.book.can_redo());
        let wide = f32::from(window.viewport_size().width);
        let mine = frame::has_controls(window);
        let newer = self.newer(light, cx);
        let room = wide
            - 5. * 33.
            - if mine { 140. } else { 10. }
            - if newer.is_some() { 130. } else { 0. }
            - 60.
            - if cfg!(target_os = "macos") { 78. } else { 8. };
        let named = (room - 755.).clamp(72., 230.);
        let (tools, others) = self.sorted(room - named, light, cx);
        let does = |icon: &'static str, tip: &str, key: String, what: Do, can: bool| {
            let b = button(icon, format!("{tip}  {key}"), false, light).on_click(cx.listener(move |d, _, window, cx| d.act(&what, window, cx)));
            div().when(!can, |d| d.opacity(0.35)).child(b)
        };
        frame::bar(window, light)
            .child(
                pressable("document", self.open.is_some_and(|o| o.0 == Open::Document), light)
                    .h(px(32.))
                    .max_w(px(named + 50.))
                    .pl(px(6.))
                    .pr(px(4.))
                    .gap(px(5.))
                    .child(svg().path("sheet").size(px(20.)).flex_none().text_color(light.ink.opacity(0.85)))
                    .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).child(self.name(cx)))
                    .child(svg().path("down").size(px(16.)).flex_none().text_color(light.faint))
                    .on_click(cx.listener(|d, e: &ClickEvent, _, cx| d.opens(Open::Document, below(e.position()), cx))),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(1.))
                    .children(tools)
                    .when(!others.is_empty(), |d| d.child(self.opener("more", words::more(), Open::More, light, cx))),
            )
            .child(div().flex_1())
            .children(newer)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(1.))
                    .child(
                        button("find", format!("{}  {}", words::find(), keys("⌘F", "Ctrl+F")), self.finding.is_some(), light).on_click(
                            cx.listener(|d, _, window, cx| if d.finding.is_some() { d.stop_finding(window, cx) } else { d.find(window, cx) }),
                        ),
                    )
                    .child(does("undo", words::undo(), keys("⌘Z", "Ctrl+Z"), Do::Undo, undo))
                    .child(does("redo", words::redo(), keys("⇧⌘Z", "Ctrl+Y"), Do::Redo, redo))
                    .child(
                        button(
                            if light.night { "sun" } else { "moon" },
                            if light.night { words::to_day() } else { words::to_night() }.to_owned(),
                            false,
                            light,
                        )
                        .on_click(cx.listener(|d, _, _, cx| {
                            d.chosen = true;
                            let night = d.cells.read(cx).light.night;
                            d.set_light(if night { Light::day() } else { Light::night() }, cx);
                        })),
                    )
                    .when(mine, |d| d.child(frame::controls(light))),
            )
    }

    fn newer(&self, light: Light, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pill = frame::newer(self.open.is_some_and(|o| o.0 == Open::Renew), light, cx)?;
        Some(pill.on_click(cx.listener(|d, e: &ClickEvent, _, cx| d.opens(Open::Renew, below(e.position()), cx))).into_any_element())
    }

    /// Which cell it is, and what is really in it.
    fn line(&self, light: Light, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = self.cells.read(cx);
        let a = c.chosen();
        let name = match (a.rows() == ROWS, a.columns() == COLUMNS) {
            _ if c.typing.is_some() => c.typing.as_ref().map(|t| t.id.1.to_string()).unwrap_or_default(),
            (true, true) => "⋯".to_owned(),
            _ if a.is_one() || c.s().merge_at(c.anchor) == Some(a) => c.anchor.to_string(),
            _ => a.to_string(),
        };
        let place = div().w(px(112.)).h_full().flex_none().flex().items_center().px(px(14.)).text_size(px(13.));
        let place = match &self.going {
            Some(f) => place.child(f.clone()).into_any_element(),
            None => place
                .id("place")
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(light.hover))
                .text_color(light.soft)
                .tooltip(crate::bar::hint(words::where_to().to_owned(), light))
                .child(name)
                .on_click(cx.listener(|d, _, window, cx| d.go_to(window, cx)))
                .into_any_element(),
        };
        let seen = self.seen(light, cx);
        let cells = self.cells.clone();
        let content = canvas(
            {
                let cells = cells.clone();
                move |bounds, _, cx| cells.update(cx, |c, _| c.line = bounds)
            },
            move |_, (), window, cx| {
                let c = cells.read(cx);
                paint::paint_line(c, c.focus.is_focused(window), window);
            },
        )
        .size_full();
        div()
            .h(px(LINE))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .bg(light.sheet)
            .border_t_1()
            .border_b_1()
            .border_color(light.line)
            .child(place)
            .child(div().w(px(1.)).h(px(18.)).flex_none().bg(light.line))
            .children(seen)
            .child(div().id("content").flex_1().h_full().mx(px(12.)).cursor(CursorStyle::IBeam).child(content).on_mouse_down(
                MouseButton::Left,
                cx.listener(|d, e: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    d.cells.update(cx, |c, cx| {
                        window.focus(&c.focus.clone(), cx);
                        c.press_line(e.position, e.click_count, e.modifiers.shift, window, cx);
                    });
                }),
            ))
    }

    fn go_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let light = self.cells.read(cx).light;
        let now = self.cells.read(cx).anchor.to_string();
        let field = cx.new(|cx| Field::new(&now, "", light, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, f, said: &Said, window, cx| match said {
            Said::Changed => {}
            Said::Enter(_) => {
                let text = f.read(cx).text().trim().to_uppercase();
                let to = iceoff_calc::area(&text).or_else(|| iceoff_calc::at(&text).map(Area::from));
                // A name somebody has given to cells is a place as well.
                let to = to.map(|a| (None, a)).or_else(|| d.named(f.read(cx).text().trim(), cx));
                let Some((sheet, a)) = to else { return d.say(words::where_to(), cx) };
                d.going = None;
                d.cells.update(cx, |c, cx| {
                    window.focus(&c.focus.clone(), cx);
                    if let Some(s) = sheet {
                        c.open_sheet(s, cx);
                    }
                    c.choose_area(a, cx);
                    c.show(a.from);
                });
            }
            Said::Leave => {
                d.going = None;
                window.focus(&d.cells.focus_handle(cx), cx);
                cx.notify();
            }
        })
        .detach();
        let handle = field.focus_handle(cx);
        cx.on_blur(&handle, window, |d, _, cx| {
            d.going = None;
            cx.notify();
        })
        .detach();
        self.going = Some(field);
        cx.notify();
    }

    fn named(&self, name: &str, cx: &App) -> Option<(Option<u32>, Area)> {
        let c = self.cells.read(cx);
        let n = c.book.name(c.sheet, name)?;
        let (_, place) = n.formula.places.first()?;
        Some((place.sheet.as_ref().and_then(|s| c.book.sheet_by_name(s)), place.area))
    }

    /// The sheets, and what is chosen adds up to.
    fn foot(&self, light: Light, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = self.cells.read(cx);
        let mut tabs = div().id("tabs").h_full().min_w_0().flex().items_center().gap(px(2.)).overflow_x_scroll();
        for (i, s) in c.book.sheets().iter().enumerate().filter(|(_, s)| !s.hidden) {
            let (id, on, other) = (s.id, s.id == c.sheet, s.is_other);
            if let Some((_, f)) = self.naming.as_ref().filter(|n| n.0 == id) {
                tabs = tabs.child(
                    div()
                        .w(px(130.))
                        .h(px(27.))
                        .px(px(10.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .rounded(px(7.))
                        .bg(light.raised)
                        .border_1()
                        .border_color(light.accent)
                        .child(f.clone()),
                );
                continue;
            }
            let colour = s.tab.map(|t| rgb(u32::from(t[0]) << 16 | u32::from(t[1]) << 8 | u32::from(t[2])));
            let tab = pressable("tab", false, light)
                .id(("tab", i))
                .h(px(27.))
                .px(px(12.))
                .gap(px(6.))
                .text_size(px(13.))
                .max_w(px(190.))
                .when(on, |d| d.bg(light.sheet).border_1().border_color(light.line).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.text_color(if other { light.faint } else { light.soft }))
                .children(colour.map(|c| div().size(px(7.)).rounded(px(4.)).flex_none().bg(c)))
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(SharedString::from(s.name.to_string())))
                .on_click(cx.listener(move |d, e: &ClickEvent, window, cx| {
                    if other {
                        return d.say(words::not_here(), cx);
                    }
                    if e.click_count() == 2 {
                        return d.name_sheet(id, window, cx);
                    }
                    d.cells.update(cx, |c, cx| {
                        window.focus(&c.focus.clone(), cx);
                        c.open_sheet(id, cx);
                    });
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        d.open = Some((Open::Sheet(id), e.position));
                        cx.notify();
                    }),
                );
            tabs = tabs.child(tab);
        }
        let add = button("plus", words::add_sheet().to_owned(), false, light).size(px(28.)).on_click(cx.listener(|d, _, window, cx| {
            d.cells.update(cx, |c, cx| {
                window.focus(&c.focus.clone(), cx);
                c.add_sheet(cx);
            });
        }));
        div()
            .h(px(FOOT))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .pl(px(8.))
            .pr(px(10.))
            .gap(px(3.))
            .border_t_1()
            .border_color(light.line)
            .child(tabs)
            .child(add)
            .child(div().flex_1().min_w(px(12.)))
            .children(self.totals(light, cx))
            .when((c.zoom - 1.).abs() > 0.01, |d| {
                let percent = format!("{}%", (c.zoom * 100.).round());
                d.child(
                    pressable("zoom", false, light)
                        .h(px(27.))
                        .px(px(8.))
                        .text_size(px(12.5))
                        .text_color(light.faint)
                        .child(percent)
                        .on_click(cx.listener(|d, _, window, cx| d.act(&Do::Zoom(0), window, cx))),
                )
            })
    }

    fn totals(&self, light: Light, cx: &Context<Self>) -> Vec<AnyElement> {
        let c = self.cells.read(cx);
        let (sum, format) = c.sum_chosen();
        let seen = c.seen_column();
        if sum.full < 2 || seen.is_some() && sum.numbers == 0 {
            return vec![];
        }
        let write = |n: f64| if format.is_general() { grouped((n * 100.).round() / 100.) } else { format.show(&Value::Number(n), 15).text };
        let one = |name: &str, value: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.5))
                .child(div().text_color(light.faint).child(name.to_owned()))
                .child(div().font_weight(FontWeight::MEDIUM).child(value))
        };
        let mut made = vec![];
        if let Some(a) = seen {
            let name = c.shown((c.sheet, At::new(a.from.row - 1, a.from.column)), 11);
            made.push(div().px(px(8.)).text_size(px(12.5)).text_color(light.accent).child(words::seen_of(&name)).into_any_element());
            made.push(one(words::total(), write(sum.sum)).px(px(8.)).into_any_element());
        } else if sum.numbers > 0 {
            let total = pressable("total", false, light).h(px(27.)).px(px(8.)).child(one(words::total(), write(sum.sum)));
            made.push(
                total
                    .tooltip(crate::bar::hint(words::put_sum().to_owned(), light))
                    .on_click(cx.listener(|d, _, window, cx| d.cell(&Cell::Sum, window, cx)))
                    .into_any_element(),
            );
        }
        if sum.numbers > 0 {
            let average = sum.sum / sum.numbers as f64;
            let few = if format.is_general() { grouped((average * 100.).round() / 100.) } else { write(average) };
            made.push(one(words::average(), few).px(px(8.)).into_any_element());
        }
        made.push(one(words::how_many(), sum.full.to_string()).px(px(8.)).into_any_element());
        made
    }

    fn name_sheet(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        let c = self.cells.read(cx);
        let (light, now) = (c.light, c.book.sheet(id).map(|s| s.name.to_string()).unwrap_or_default());
        let field = cx.new(|cx| Field::new(&now, "", light, cx));
        let handle = field.focus_handle(cx);
        window.focus(&handle, cx);
        cx.subscribe_in(&field, window, |d, _, said: &Said, window, cx| match said {
            Said::Changed => {}
            Said::Enter(_) => {
                d.take_name(cx);
                window.focus(&d.cells.focus_handle(cx), cx);
            }
            Said::Leave => {
                d.naming = None;
                window.focus(&d.cells.focus_handle(cx), cx);
                cx.notify();
            }
        })
        .detach();
        cx.on_blur(&handle, window, |d, _, cx| d.take_name(cx)).detach();
        self.naming = Some((id, field));
        cx.notify();
    }

    fn take_name(&mut self, cx: &mut Context<Self>) {
        let Some((id, field)) = self.naming.take() else { return };
        let name = field.read(cx).text().trim().to_owned();
        let done = self.cells.update(cx, |c, cx| c.rename_sheet(id, &name, cx));
        if !done {
            self.say(words::bad_name(), cx);
        }
        cx.notify();
    }

    // What buttons open

    fn row(&self, id: &'static str, name: impl Into<SharedString>, side: String, light: Light) -> Stateful<Div> {
        pressable(id, false, light)
            .w_full()
            .h(px(31.))
            .px(px(10.))
            .gap(px(18.))
            .justify_between()
            .child(div().whitespace_nowrap().child(name.into()))
            .child(div().text_size(px(12.)).text_color(light.faint).whitespace_nowrap().child(side))
    }

    fn with(&self, what: Cell, cx: &Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |d, _: &ClickEvent, window, cx| d.cell(&what, window, cx))
    }

    fn cells_menu(&self, light: Light, cx: &Context<Self>) -> Div {
        let c = self.cells.read(cx);
        let a = c.chosen();
        let (all_rows, all_columns) = (a.columns() == COLUMNS, a.rows() == ROWS);
        let line = || div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line);
        let does = |id: &'static str, name: &'static str, key: String, what: Do| {
            self.row(id, name, key, light).on_click(cx.listener(move |d, _, window, cx| d.act(&what, window, cx)))
        };
        let cell = |id: &'static str, name: String, what: Cell| self.row(id, name, String::new(), light).on_click(self.with(what, cx));
        let mut list = div()
            .p(px(5.))
            .w(px(256.))
            .child(does("cut", words::cut(), keys("⌘X", "Ctrl+X"), Do::Cut))
            .child(does("copy", words::copy(), keys("⌘C", "Ctrl+C"), Do::Copy))
            .child(does("paste", words::paste(), keys("⌘V", "Ctrl+V"), Do::Paste))
            .child(does("values", words::paste_values(), keys("⇧⌘V", "Ctrl+Shift+V"), Do::PasteWords))
            .child(line());
        if !all_columns {
            list = list.child(cell("rows", words::put_rows(a.rows()), Cell::PutIn { rows: true })).child(cell(
                "no-rows",
                words::take_rows(a.rows()),
                Cell::TakeOut { rows: true },
            ));
        }
        if !all_rows {
            list = list.child(cell("columns", words::put_columns(a.columns()), Cell::PutIn { rows: false })).child(cell(
                "no-columns",
                words::take_columns(a.columns()),
                Cell::TakeOut { rows: false },
            ));
        }
        if all_rows && !all_columns {
            list = list.child(line()).child(cell("hide", words::hide_rows().to_owned(), Cell::Hide { rows: true })).child(cell(
                "show",
                words::show_rows().to_owned(),
                Cell::Show { rows: true },
            ));
        }
        if all_columns && !all_rows {
            list = list.child(line()).child(cell("hide", words::hide_columns().to_owned(), Cell::Hide { rows: false })).child(cell(
                "show",
                words::show_columns().to_owned(),
                Cell::Show { rows: false },
            ));
        }
        let freeze = match (c.s().frozen, c.anchor == At::default()) {
            ((0, 0), true) => words::freeze_head(),
            ((0, 0), false) => words::freeze(),
            _ => words::unfreeze(),
        };
        list = list.child(line());
        if let Some(t) = c.table_at(c.anchor).filter(|t| c.anchor.row > t.from.row && a.is_one()) {
            let what = c.shown((c.sheet, c.anchor), 11);
            let short: String = if what.chars().count() > 9 { what.chars().take(8).chain(['…']).collect() } else { what };
            let name = words::see_only(if short.is_empty() { words::blank() } else { &short });
            let _ = t;
            list = list.child(cell("alike", name, Cell::Alike));
        }
        if c.s().filters.iter().any(iceoff_calc::Filter::is_on) {
            list = list.child(cell("every", words::see_all().to_owned(), Cell::Every));
        }
        list.child(cell("up", words::sort_up().to_owned(), Cell::Sort { down: false }))
            .child(cell("down", words::sort_down().to_owned(), Cell::Sort { down: true }))
            .child(line())
            .child(cell("freeze", freeze.to_owned(), Cell::Freeze))
            .child(cell("plain", words::clear_looks().to_owned(), Cell::Clear))
    }

    fn sheet_menu(&self, id: u32, light: Light, cx: &Context<Self>) -> Div {
        let c = self.cells.read(cx);
        let sheets = c.book.sheets();
        let shown = sheets.iter().filter(|s| !s.hidden).count();
        let line = || div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line);
        let one = |name: &'static str, does: fn(&mut Self, u32, &mut Window, &mut Context<Self>)| {
            self.row(name, name, String::new(), light).on_click(cx.listener(move |d, _, window, cx| {
                d.open = None;
                does(d, id, window, cx);
                cx.notify();
            }))
        };
        let mut list = div()
            .p(px(5.))
            .w(px(200.))
            .child(one(words::rename(), |d, id, window, cx| d.name_sheet(id, window, cx)))
            .child(one(words::copy_sheet(), |d, id, _, cx| d.cells.update(cx, |c, cx| c.copy_sheet(id, cx))));
        if shown > 1 {
            list = list
                .child(one(words::move_left(), |d, id, _, cx| d.cells.update(cx, |c, cx| c.move_sheet(id, -1, cx))))
                .child(one(words::move_right(), |d, id, _, cx| d.cells.update(cx, |c, cx| c.move_sheet(id, 1, cx))))
                .child(line())
                .child(one(words::hide_sheet(), |d, id, _, cx| d.cells.update(cx, |c, cx| c.hide_sheet(id, true, cx))))
                .child(one(words::remove_sheet(), |d, id, _, cx| d.cells.update(cx, |c, cx| c.remove_sheet(id, cx))));
        }
        let hidden: Vec<_> = sheets.iter().filter(|s| s.hidden && !s.is_other).collect();
        if !hidden.is_empty() {
            list = list.child(line()).child(div().px(px(10.)).py(px(3.)).text_size(px(12.)).text_color(light.faint).child(words::show_sheet()));
            for (i, s) in hidden.into_iter().enumerate() {
                let id = s.id;
                list = list.child(self.row("hidden", s.name.to_string(), String::new(), light).id(("hidden", i)).on_click(cx.listener(
                    move |d, _, _, cx| {
                        d.open = None;
                        d.cells.update(cx, |c, cx| c.hide_sheet(id, false, cx));
                    },
                )));
            }
        }
        list
    }

    fn colours(&self, fills: bool, light: Light, cx: &Context<Self>) -> Div {
        let s = self.cells.read(cx).style().clone();
        let now = if fills { s.fill } else { s.ink };
        let one = |i: usize, c: u32| {
            let dot = div().size(px(22.)).rounded(px(if fills { 6. } else { 11. })).bg(rgb(c)).border_1().border_color(light.ink.opacity(0.12));
            pressable("colour", false, light)
                .id(("colour", i))
                .size(px(32.))
                .justify_center()
                .child(dot.when(now == Some(ink(c)), |d| d.border_2().border_color(light.accent)))
                .on_click(self.with(if fills { Cell::Fill(Some(ink(c))) } else { Cell::Ink(Some(ink(c))) }, cx))
        };
        let all: &[u32] = if fills { &FILLS } else { &INKS };
        let grid = all.iter().enumerate().fold(div().w(px(7. * 34.)).flex().flex_wrap().gap(px(2.)), |d, (i, c)| d.child(one(i, *c)));
        let none = self.row("no-colour", if fills { words::no_marker() } else { words::usual_ink() }, String::new(), light);
        div().p(px(6.)).child(grid).child(none.on_click(self.with(if fills { Cell::Fill(None) } else { Cell::Ink(None) }, cx)))
    }

    fn menu(&self, light: Light, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, at) = self.open?;
        let inner = match open {
            Open::Cells => self.cells_menu(light, cx),
            Open::Sheet(id) => self.sheet_menu(id, light, cx),
            Open::Sieve => self.sieve_card(light, cx)?,
            Open::Mark => self.mark_card(light, cx)?,
            Open::Pick => self.pick_card(light, cx)?,
            Open::Draw => self.draw_card(light, cx)?,
            Open::Document => self.documents(light, cx),
            Open::Ink => self.colours(false, light, cx),
            Open::Fill => self.colours(true, light, cx),
            Open::More => {
                let (_, others) = self.sorted(self.room_now(), light, cx);
                div().p(px(5.)).max_w(px(300.)).flex().flex_wrap().items_center().gap(px(2.)).children(others)
            }
            Open::Format => {
                let c = self.cells.read(cx);
                let now = c.style().format.clone();
                // What the number in the cell would look like.
                let sample = match c.book.see(c.here()) {
                    v @ Value::Number(_) => v.clone(),
                    _ => Value::Number(1234.5),
                };
                let day = |f: &str| Format::read(f).is_moment() && matches!(sample, Value::Number(n) if !(20_000. ..80_000.).contains(&n));
                let mut list = div().p(px(5.)).w(px(268.));
                for (i, (name, f)) in formats().into_iter().enumerate().filter(|f| !f.1.0.is_empty()) {
                    if f == Some("[$-404]e/m/d") && !words::is_chinese() {
                        continue;
                    }
                    let shown = match f {
                        Some(f) if day(f) => Format::read(f).show(&Value::Number(46_022.604_166_7), 11).text,
                        Some(f) => Format::read(f).show(&sample, 11).text,
                        None => Format::default().show(&sample, 11).text,
                    };
                    let on = now.as_deref() == f;
                    list = list.child(
                        self.row("one-format", name, shown, light)
                            .id(("one-format", i))
                            .when(on, |d| d.bg(light.on))
                            .on_click(self.with(Cell::Format(f), cx)),
                    );
                }
                list
            }
            Open::Size => {
                let c = self.cells.read(cx);
                let now = c.style().size.or(c.book.usual.as_ref().map(|u| u.1)).unwrap_or(110);
                [9, 10, 11, 12, 14, 16, 18, 24, 32, 48].into_iter().enumerate().fold(div().p(px(5.)).w(px(84.)), |d, (i, n)| {
                    d.child(
                        self.row("one-size", n.to_string(), String::new(), light)
                            .id(("one-size", i))
                            .when(now == n * 10, |d| d.bg(light.on))
                            .on_click(self.with(Cell::SizeTo(n * 10), cx)),
                    )
                })
            }
            Open::Edges => {
                // Each with a picture of itself.
                let box_ = || div().size(px(16.)).flex_none();
                let ink = light.ink.opacity(0.82);
                let faint = light.faint.opacity(0.5);
                [
                    (
                        "edges-all",
                        words::edges_all(),
                        Edges::All,
                        box_().border_1().border_color(ink).flex().child(div().w(px(7.)).h_full().border_r_1().border_color(ink)),
                    ),
                    ("edges-around", words::edges_around(), Edges::Around, box_().border_1().border_color(ink)),
                    ("edges-over", words::edges_over(), Edges::Over, box_().border_t_2().border_color(ink)),
                    ("edges-under", words::edges_under(), Edges::Under, box_().border_b_2().border_color(ink)),
                    ("edges-none", words::edges_none(), Edges::None, box_().border_1().border_dashed().border_color(faint)),
                ]
                .into_iter()
                .fold(div().p(px(5.)).w(px(190.)), |d, (id, name, what, picture)| {
                    d.child(
                        pressable(id, false, light)
                            .w_full()
                            .h(px(33.))
                            .px(px(10.))
                            .gap(px(11.))
                            .child(picture)
                            .child(name)
                            .on_click(self.with(Cell::Edges(what), cx)),
                    )
                })
            }
            Open::Aligned => {
                let s = self.cells.read(cx).style().clone();
                let one = |icon, tip: &str, what: Cell, on| self.tool(icon, tip.to_owned(), what, on, light, cx);
                let row = || div().flex().gap(px(2.));
                div()
                    .p(px(5.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        row()
                            .child(one("left", words::left(), Cell::Across(Across::Left), s.across == Across::Left))
                            .child(one("middle", words::middle(), Cell::Across(Across::Middle), s.across == Across::Middle))
                            .child(one("right", words::right(), Cell::Across(Across::Right), s.across == Across::Right)),
                    )
                    .child(
                        row()
                            .child(one("top", words::top(), Cell::Down(Down::Top), s.down == Down::Top))
                            .child(one("centre", words::centre(), Cell::Down(Down::Middle), s.down == Down::Middle))
                            .child(one("bottom", words::bottom(), Cell::Down(Down::Bottom), s.down == Down::Bottom)),
                    )
            }
            Open::Renew => frame::renewal(
                light,
                cx.listener(|d, _, _, cx| {
                    d.pressed = d.open.take().map(|o| o.1);
                    renew::the(cx).update(cx, |r, cx| r.go(cx));
                }),
                cx,
            ),
        };
        let card = frame::card(inner, light).on_mouse_down_out(cx.listener(|d, _, window, cx| {
            if d.open.take().is_some_and(|o| matches!(o.0, Open::Sieve | Open::Mark | Open::Pick)) {
                window.focus(&d.cells.focus_handle(cx), cx);
            }
            cx.notify();
        }));
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(card)).with_priority(1).into_any_element())
    }

    /// The room the tools had on the bar when it was last seen.
    fn room_now(&self) -> f32 {
        let wide = self.place.map_or(1240., |p| f32::from(p.get_bounds().size.width));
        let room = wide - 5. * 33. - if cfg!(target_os = "macos") { 10. } else { 140. } - 60. - if cfg!(target_os = "macos") { 78. } else { 8. };
        room - (room - 755.).clamp(72., 230.)
    }

    fn documents(&self, light: Light, cx: &mut Context<Self>) -> Div {
        let line = || div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line);
        let one = |id: &'static str, icon: &'static str, name: &'static str, key: String| {
            pressable(id, false, light)
                .w_full()
                .h(px(33.))
                .px(px(9.))
                .gap(px(9.))
                .child(svg().path(icon).size(px(20.)).flex_none().text_color(light.ink.opacity(0.82)))
                .child(div().flex_1().child(name))
                .child(div().text_size(px(12.)).text_color(light.faint).child(key))
        };
        let others = shelf::lately(self.path());
        let mut list = div()
            .p(px(5.))
            .w(px(304.))
            .child(one("new", "page", words::new_one(), keys("⌘N", "Ctrl+N")).on_click(cx.listener(|d, _, _, cx| {
                d.open = None;
                shelf::new(cx);
            })))
            .child(one("new-book", "sheet", words::new_book(), keys("⇧⌘N", "Ctrl+Shift+N")).on_click(cx.listener(|d, _, _, cx| {
                d.open = None;
                shelf::new_book(cx);
            })))
            .child(one("new-deck", "slides", words::new_deck(), keys("⌥⌘N", "Ctrl+Alt+N")).on_click(cx.listener(|d, _, _, cx| {
                d.open = None;
                shelf::new_deck(cx);
            })))
            .child(one("open", "folder", words::open_one(), keys("⌘O", "Ctrl+O")).on_click(cx.listener(|d, _, window, cx| {
                d.open = None;
                window.dispatch_action(Box::new(shelf::Open), cx);
            })));
        list = list.child(line()).child(
            one("print", "print", words::print_or_pdf(), keys("⌘P", "Ctrl+P"))
                .on_click(cx.listener(|d, _, window, cx| d.print(&shelf::Print, window, cx))),
        );
        list = list.child(one("as-text", "out", words::as_text(), String::new()).on_click(cx.listener(|d, _, _, cx| d.put_text(cx))));
        if let Some(before) = self.before.clone() {
            list = list.child(one("before", "undo", words::see_before(), String::new()).on_click(cx.listener(move |d, _, _, cx| {
                d.open = None;
                let before = before.clone();
                cx.defer(move |cx| shelf::open(&before, cx));
            })));
        }
        if self.path.is_some() {
            list = list.child(
                one("show", "out", words::show_file(), String::new()).on_click(cx.listener(|d, _, window, cx| d.show_file(&ShowFile, window, cx))),
            );
        }
        if !others.is_empty() {
            list = list
                .child(line())
                .child(div().px(px(10.)).pt(px(3.)).pb(px(4.)).text_size(px(12.)).text_color(light.faint).child(words::documents()));
        }
        others.into_iter().enumerate().fold(list, |list, (i, (path, name, when))| {
            list.child(frame::kept(i, name, when, light).on_click(cx.listener(move |d, _, _, cx| {
                d.open = None;
                let path = path.clone();
                cx.defer(move |cx| shelf::open(&path, cx));
                cx.notify();
            })))
        })
    }

    /// While a formula is typed: what could be meant, and what goes into the function the caret is in.
    fn offers(&self, light: Light, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.cells.read(cx);
        let t = c.typing.as_ref().filter(|t| t.is_formula())?;
        let offers = c.offers(cx);
        let now = t.offer;
        let at = t.editor.head().at;
        let caret = paint::caret(c, at, window);
        let below = point(caret.left() - px(14.), caret.bottom() + px(8.));
        if !offers.is_empty() {
            let mut list = div().p(px(5.)).min_w(px(260.)).max_w(px(440.));
            for (i, o) in offers.into_iter().enumerate() {
                let put = o.clone();
                list = list.child(
                    pressable("offer", i == now, light)
                        .id(("offer", i))
                        .w_full()
                        .h(px(31.))
                        .px(px(10.))
                        .gap(px(9.))
                        .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(o.name))
                        .child(div().flex_none().text_color(light.accent).child(o.called))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(12.5))
                                .text_color(light.faint)
                                .child(o.does),
                        )
                        .on_click(cx.listener(move |d, _, _, cx| d.cells.update(cx, |c, cx| c.take_offer(&put, cx)))),
                );
            }
            return Some(deferred(anchored().position(below).snap_to_window_with_margin(px(8.)).child(frame::card(list, light))).into_any_element());
        }
        let (name, takes, n) = names::takes(t.text(), at)?;
        let parts: Vec<&str> = takes.split(", ").collect();
        let last = parts.len() - 1;
        let mut row = div().flex().items_center().px(px(11.)).py(px(6.)).text_size(px(12.5)).text_color(light.soft).child(format!("{name}("));
        for (i, p) in parts.iter().enumerate() {
            // What repeats stays lit.
            let on = i == n.min(last);
            row = row
                .child(div().when(on, |d| d.text_color(light.accent).font_weight(FontWeight::MEDIUM)).child((*p).to_owned()))
                .when(i < last, |d| d.child(", ".to_owned()));
        }
        Some(deferred(anchored().position(below).snap_to_window_with_margin(px(8.)).child(frame::card(row.child(")"), light))).into_any_element())
    }
}

impl Board {
    // Looking at some rows only

    fn is_sieving(&self, table: Area, column: u32) -> bool {
        self.open.is_some_and(|o| o.0 == Open::Sieve) && self.sieve.as_ref().is_some_and(|s| (s.table, s.column) == (table, column))
    }

    /// Opens the card for a column, under its heading.
    fn sieves(&mut self, table: Area, column: u32, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.cells.read(cx);
        let light = c.light;
        let head = At::new(table.from.row, column);
        let mut b = c.spot(head.into());
        if b.top() < c.view.top() + px(paint::HEAD) {
            // Scrolled away: where the cell is that it was asked from.
            b = c.spot(c.anchor.into());
        }
        let all = c.book.among(c.sheet, table, column);
        let kind = sieve::kind(&all);
        let ghost = match kind {
            sieve::Kind::Words => words::type_words(),
            sieve::Kind::Numbers => words::type_numbers(),
            sieve::Kind::Days => words::type_days(),
        };
        let field = cx.new(|cx| Field::new("", ghost, light, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, f, said: &Said, window, cx| match said {
            Said::Changed => cx.notify(),
            Said::Enter(_) => {
                let text = f.read(cx).text().to_owned();
                if let Some(only) = d.sieve.as_ref().and_then(|s| sieve::asks(&text, s.kind, iceoff_calc::this_year())) {
                    d.asks(Some(only), cx);
                }
                d.no_sieve(window, cx);
            }
            Said::Leave => d.no_sieve(window, cx),
        })
        .detach();
        self.sieve = Some(Sieve { column, field, is_measured: sieve::is_measured(&all), items: sieve::items(&all), kind, table });
        self.open = Some((Open::Sieve, point(b.left() - px(4.), b.bottom() + px(5.))));
        cx.notify();
    }

    fn no_sieve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        window.focus(&self.cells.focus_handle(cx), cx);
        cx.notify();
    }

    fn asks(&mut self, only: Option<Only>, cx: &mut Context<Self>) {
        if let Some((table, column)) = self.sieve.as_ref().map(|s| (s.table, s.column)) {
            self.cells.update(cx, |c, cx| c.ask(table, column, only, cx));
        }
        cx.notify();
    }

    fn sieve_card(&self, light: Light, cx: &Context<Self>) -> Option<Div> {
        const MOST: usize = 200;
        let s = self.sieve.as_ref()?;
        let c = self.cells.read(cx);
        let head = At::new(s.table.from.row, s.column);
        let name = c.shown((c.sheet, head), 11);
        let now = c.book.filter_at(c.sheet, head).and_then(|f| f.only.iter().find(|o| o.0 == s.column)).map(|o| o.1.clone());
        let typed = s.field.read(cx).text().trim().to_owned();
        let line = || div().h(px(1.)).flex_none().mx(px(9.)).my(px(5.)).bg(light.line);
        let sort = |id: &'static str, name: &str, down: bool| {
            let at = At::new(s.table.from.row + 1, s.column);
            pressable(id, false, light)
                .h(px(30.))
                .flex_1()
                .justify_center()
                .gap(px(4.))
                .text_size(px(13.))
                .child(svg().path(id).size(px(18.)).text_color(light.soft))
                .child(name.to_owned())
                .on_click(cx.listener(move |d, _, window, cx| {
                    d.cells.update(cx, |c, cx| c.choose(At::new(at.row - 1, at.column), false, cx));
                    d.cell(&Cell::Sort { down }, window, cx);
                }))
        };
        // How many rows there would be is worth more than a word about it.
        let asks = |id: usize, only: Only| {
            let rows = if id == 9 { words::rows(c.book.would_see(c.sheet, s.table, s.column, &only)) } else { String::new() };
            let text = sieve::said(&only, s.kind);
            let on = now.as_ref() == Some(&only);
            let to = if on { None } else { Some(only.clone()) };
            self.row("asks", text, rows, light)
                .id(("asks", id))
                .when(on, |d| d.bg(light.on).text_color(light.accent))
                .on_click(cx.listener(move |d, _, _, cx| d.asks(to.clone(), cx)))
        };
        let mut list = div().id("among").flex().flex_col().max_h(px(268.)).overflow_y_scroll();
        let mut left = 0;
        if typed.is_empty() && s.is_measured {
            let all = [
                Only::Top { least: false, many: 10., percent: false },
                Only::Top { least: true, many: 10., percent: false },
                Only::Mean { above: true },
                Only::Mean { above: false },
            ];
            for (i, o) in all.into_iter().enumerate() {
                list = list.child(asks(i, o));
            }
        }
        if let Some(o) = sieve::asks(&typed, s.kind, iceoff_calc::this_year()) {
            list = list.child(asks(9, o));
        } else if let Some(o) = now.clone().filter(|o| typed.is_empty() && !matches!(o, Only::These { .. }))
            && !(s.is_measured && matches!(o, Only::Top { many: 10., percent: false, .. } | Only::Mean { .. }))
        {
            list = list.child(asks(10, o));
        }
        if !s.is_measured || !typed.is_empty() {
            let low = typed.to_lowercase();
            let fits: Vec<&sieve::Item> = s.items.iter().filter(|i| low.is_empty() || i.label.to_lowercase().contains(&low)).collect();
            left = fits.len().saturating_sub(MOST);
            for (n, i) in fits.into_iter().take(MOST).enumerate() {
                let on = now.as_ref().is_some_and(|o| sieve::has(o, &i.pick));
                let (one, other) = (i.pick.clone(), i.pick.clone());
                let group = SharedString::from(format!("among{n}"));
                let mark = div().size(px(16.)).flex_none().rounded(px(5.)).flex().items_center().justify_center().map(|d| {
                    if on {
                        d.bg(light.accent).child(svg().path("check").size(px(15.)).text_color(light.sheet))
                    } else {
                        d.border_1().border_color(light.faint.opacity(0.7))
                    }
                });
                list = list.child(
                    pressable("one", false, light)
                        .id(("one", n))
                        .group(group.clone())
                        .w_full()
                        .h(px(31.))
                        .pl(px(9.))
                        .pr(px(5.))
                        .gap(px(9.))
                        .child(mark)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .when(i.pick == sieve::Pick::Blank, |d| d.text_color(light.faint))
                                .child(i.label.clone()),
                        )
                        .child(
                            div()
                                .relative()
                                .h(px(23.))
                                .w(px(58.))
                                .flex()
                                .items_center()
                                .justify_end()
                                .child(
                                    div()
                                        .pr(px(5.))
                                        .text_size(px(12.))
                                        .text_color(light.faint)
                                        .child(i.rows.to_string())
                                        .group_hover(group.clone(), |s| s.opacity(0.)),
                                )
                                .child(
                                    div()
                                        .id(("without", n))
                                        .absolute()
                                        .right_0()
                                        .h(px(23.))
                                        .px(px(7.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(6.))
                                        .text_size(px(12.))
                                        .text_color(light.soft)
                                        .opacity(0.)
                                        .group_hover(group, |s| s.opacity(1.))
                                        .hover(move |s| s.bg(light.on).text_color(light.accent))
                                        .child(words::leave_out())
                                        .on_click(cx.listener(move |d, _, _, cx| {
                                            cx.stop_propagation();
                                            let only = d.sieve_now(cx);
                                            let next = d.sieve.as_ref().and_then(|s| sieve::without(only.as_ref(), &s.items, &other));
                                            d.asks(next, cx);
                                        })),
                                ),
                        )
                        .on_click(cx.listener(move |d, _, _, cx| {
                            let only = d.sieve_now(cx);
                            let next = d.sieve.as_ref().and_then(|s| sieve::pressed(only.as_ref(), &s.items, &one));
                            d.asks(next, cx);
                        })),
                );
            }
        }
        let title = div()
            .h(px(30.))
            .flex_none()
            .pl(px(10.))
            .pr(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).child(name))
            .children(now.is_some().then(|| {
                pressable("all-of-it", false, light)
                    .h(px(25.))
                    .px(px(8.))
                    .text_size(px(12.5))
                    .text_color(light.accent)
                    .child(words::see_all())
                    .on_click(cx.listener(|d, _, _, cx| d.asks(None, cx)))
            }));
        let field = div()
            .h(px(34.))
            .flex_none()
            .mx(px(5.))
            .mb(px(5.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(light.sheet)
            .border_1()
            .border_color(light.line)
            .child(s.field.clone());
        Some(
            div()
                .p(px(5.))
                .w(px(272.))
                .flex()
                .flex_col()
                .child(title)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .child(sort("grow", if s.kind == sieve::Kind::Days { words::early_first() } else { words::small_first() }, false))
                        .child(sort("shrink", if s.kind == sieve::Kind::Days { words::late_first() } else { words::large_first() }, true)),
                )
                .child(line())
                .child(field)
                .child(list)
                .children((left > 0).then(|| div().px(px(10.)).py(px(5.)).text_size(px(12.)).text_color(light.faint).child(words::more_lines(left)))),
        )
    }

    // Marking what matters

    fn marks(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.cells.read(cx);
        let light = c.light;
        let head = area.from.row.checked_sub(1).map(|r| At::new(r, area.from.column));
        let name =
            head.filter(|_| area.columns() == 1).map(|h| c.shown((c.sheet, h), 11)).filter(|n| !n.is_empty()).unwrap_or_else(|| area.to_string());
        let with_head = Area { from: At::new(area.from.row.saturating_sub(1), area.from.column), to: area.to };
        let all =
            (area.from.column..=area.to.column.min(area.from.column + 40)).flat_map(|k| c.book.among(c.sheet, with_head, k)).collect::<Vec<_>>();
        let kind = sieve::kind(&all);
        let colour = c.marks(area).iter().find_map(mark::colour_of).unwrap_or(0);
        let ghost = match kind {
            sieve::Kind::Words => words::mark_words(),
            sieve::Kind::Numbers => words::mark_numbers(),
            sieve::Kind::Days => words::mark_days(),
        };
        // Beside the cells, so that one sees what becomes of them.
        let b = c.spot(area);
        let at = point((b.right() + px(12.)).min(c.view.right() - px(290.)), b.top().max(c.view.top() + px(paint::HEAD + 4.)));
        let field = cx.new(|cx| Field::new("", ghost, light, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, f, said: &Said, window, cx| match said {
            Said::Changed => cx.notify(),
            Said::Enter(_) => {
                let text = f.read(cx).text().to_owned();
                match d.marker.as_ref().and_then(|m| mark::asks(&text, m.kind, m.area.from, iceoff_calc::this_year())) {
                    Some(w) => {
                        d.mark(w, cx);
                        f.update(cx, |f, cx| f.empty(cx));
                    }
                    None => d.no_sieve(window, cx),
                }
            }
            Said::Leave => d.no_sieve(window, cx),
        })
        .detach();
        self.marker = Some(Marker { all, area, colour, field, kind, name });
        self.open = Some((Open::Mark, at));
        cx.notify();
    }

    fn mark(&mut self, when: When, cx: &mut Context<Self>) {
        let Some((area, colour)) = self.marker.as_ref().map(|m| (m.area, m.colour)) else { return };
        let look = if mark::is_picture(&when) { iceoff_calc::Style::default() } else { mark::look(colour) };
        self.cells.update(cx, |c, cx| c.mark(area, when, look, cx));
        cx.notify();
    }

    fn mark_card(&self, light: Light, cx: &Context<Self>) -> Option<Div> {
        let m = self.marker.as_ref()?;
        let now = self.cells.read(cx).marks(m.area);
        let is_on = |w: &When| now.iter().find(|r| mark::is_same(&r.when, w));
        let typed = m.field.read(cx).text().trim().to_owned();
        let seen = |c: Ink| paint::seen(c, &light);
        let title = div()
            .h(px(30.))
            .pl(px(10.))
            .pr(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).child(m.name.clone()))
            .children((!now.is_empty()).then(|| {
                pressable("no-marks", false, light)
                    .h(px(25.))
                    .px(px(8.))
                    .text_size(px(12.5))
                    .text_color(light.accent)
                    .child(words::no_marks())
                    .on_click(cx.listener(|d, _, _, cx| {
                        if let Some(a) = d.marker.as_ref().map(|m| m.area) {
                            d.cells.update(cx, |c, cx| c.no_marks(a, cx));
                        }
                    }))
            }));
        // Which colour what comes next is marked with
        let dots = (0..4).map(|i| {
            let (back, front) = mark::INKS[i];
            let dot = div().size(px(20.)).rounded(px(10.)).bg(seen(back)).border_1().border_color(seen(front).opacity(0.55));
            pressable("dot", false, light)
                .id(("dot", i))
                .size(px(30.))
                .rounded(px(15.))
                .justify_center()
                .child(dot.when(m.colour == i, |d| d.border_2().border_color(light.accent)))
                .on_click(cx.listener(move |d, _, _, cx| {
                    if let Some(m) = &mut d.marker {
                        m.colour = i;
                    }
                    cx.notify();
                }))
        });
        let pictures = (m.kind == sieve::Kind::Numbers).then(|| {
            let all = mark::pictures(&m.all, m.colour);
            let ink = if let When::Bar { ink, .. } = &all[0] { seen(*ink) } else { light.accent };
            let names = [words::bars(), words::shades(), words::lights()];
            div().flex().gap(px(5.)).px(px(5.)).pb(px(8.)).children(all.into_iter().enumerate().map(|(i, w)| {
                let on = is_on(&w).is_some();
                let bit = |k: usize| {
                    let part = [0.45, 1., 0.7][k];
                    let b = div().h(px(6.));
                    match i {
                        0 => b.w(px(46. * part)).rounded(px(2.)).bg(ink.opacity(0.55)),
                        1 => b.w(px(46.)).bg(ink.opacity(0.1 + 0.6 * part)),
                        _ => b.w(px(6.)).rounded(px(3.)).bg(rgb([0xdc4c4c, 0x3fa565, 0xe6b13a][k])),
                    }
                };
                pressable("picture", on, light)
                    .id(("picture", i))
                    .flex_1()
                    .h(px(58.))
                    .flex_col()
                    .justify_center()
                    .gap(px(5.))
                    .border_1()
                    .border_color(if on { light.accent } else { light.line })
                    .child(
                        div().w(px(46.)).h(px(24.)).flex().flex_col().justify_between().when(i == 2, |d| d.items_center()).children((0..3).map(bit)),
                    )
                    .child(div().text_size(px(12.)).line_height(px(16.)).child(names[i]))
                    .on_click(cx.listener(move |d, _, _, cx| d.mark(w.clone(), cx)))
            }))
        });
        let row = |i: usize, w: When| {
            let rule = is_on(&w);
            let (back, front) = mark::INKS[rule.and_then(mark::colour_of).unwrap_or(m.colour)];
            let chip = div().h(px(23.)).px(px(8.)).flex().items_center().rounded(px(5.)).child(mark::said(&w, m.kind));
            let chip = if rule.is_some() { chip.bg(seen(back)).text_color(seen(front)) } else { chip };
            // Pressed in another colour, it takes that. In its own, it goes.
            pressable("markable", false, light)
                .id(("markable", i))
                .w_full()
                .h(px(31.))
                .px(px(4.))
                .justify_between()
                .child(chip)
                .children(rule.is_some().then(|| svg().path("check").size(px(16.)).mr(px(4.)).text_color(light.accent)))
                .on_click(cx.listener(move |d, _, _, cx| d.mark(w.clone(), cx)))
        };
        let mut list = div().id("marks").flex().flex_col().max_h(px(248.)).overflow_y_scroll();
        if let Some(w) = mark::asks(&typed, m.kind, m.area.from, iceoff_calc::this_year()) {
            list = list.child(row(99, w));
        } else {
            let offers = mark::offers(m.kind, m.area.from);
            let is_offered = |w: &When| offers.iter().any(|o| mark::is_same(o, w)) || mark::is_picture(w) && m.kind == sieve::Kind::Numbers;
            let own: Vec<When> = now.iter().map(|r| r.when.clone()).filter(|w| !is_offered(w)).collect();
            for (i, w) in own.into_iter().chain(offers).enumerate() {
                list = list.child(row(i, w));
            }
        }
        let field = div()
            .h(px(34.))
            .flex_none()
            .mx(px(5.))
            .mb(px(5.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(light.sheet)
            .border_1()
            .border_color(light.line)
            .child(m.field.clone());
        let dots = div().flex().px(px(5.)).pb(px(3.)).children(dots);
        Some(div().p(px(5.)).w(px(272.)).flex().flex_col().child(title).child(dots).children(pictures).child(field).child(list))
    }

    /// What is asked of the column whose card is open.
    fn sieve_now(&self, cx: &App) -> Option<Only> {
        let s = self.sieve.as_ref()?;
        let c = self.cells.read(cx);
        let f = c.book.filter_at(c.sheet, At::new(s.table.from.row, s.column))?;
        f.only.iter().find(|o| o.0 == s.column).map(|o| o.1.clone())
    }

    /// The buttons in headings: where something is asked, and where the mouse is.
    fn heads(&self, light: Light, cx: &Context<Self>) -> Vec<AnyElement> {
        let c = self.cells.read(cx);
        let mut all: Vec<(Area, At, bool)> = vec![];
        for f in c.s().filters.iter().filter(|f| f.is_on()) {
            all.extend(f.only.iter().map(|o| (f.area, At::new(f.area.from.row, o.0), true)));
        }
        let (x, y) = c.inside(c.mouse);
        let over = (x >= 0. && y >= 0. && c.view.contains(&c.mouse) && c.hold.is_none() && c.typing.is_none() && c.figure_at(c.mouse).is_none())
            .then(|| c.at(c.mouse));
        let mine = self.sieve.as_ref().filter(|_| self.open.is_some_and(|o| o.0 == Open::Sieve)).map(|s| At::new(s.table.from.row, s.column));
        for at in over.into_iter().chain(mine) {
            // Most cells are no headings, and most of those are not under the mouse.
            let is_word = matches!(c.s().cell(at).map(|x| &x.value), Some(Value::Text(_)));
            if is_word
                && all.iter().all(|a| a.1 != at)
                && let Some(t) = c.table_at(at).filter(|t| t.from.row == at.row)
            {
                all.push((t, at, false));
            }
        }
        let (rows, columns) = c.s().frozen;
        let (fw, fh) = c.frozen();
        let edge = c.view.origin + point(px(c.side() + fw as f32 * c.zoom), px(paint::HEAD + fh as f32 * c.zoom));
        let mut made = vec![];
        for (table, at, on) in all {
            let b = c.spot(at.into());
            if at.row >= rows && b.top() < edge.y - px(4.) || at.column >= columns && b.left() < edge.x - px(1.) || b.left() > c.view.right() {
                continue;
            }
            let wide = px((19. * c.zoom).clamp(15., 24.)).min(b.size.height - px(2.));
            // Beside the words, not on them.
            let is_right = c.book.style_at((c.sheet, at)).across == Across::Right;
            let long = c.drawn.borrow().get(&at).map_or(0., |d| d.long);
            let x =
                if is_right { (b.right() - px((paint::PAD + long + 5.) * c.zoom) - wide).max(b.left() + px(2.)) } else { b.right() - wide - px(3.) };
            let y = b.center().y - wide / 2.;
            let column = at.column;
            made.push(
                div()
                    .id(("heading", at.column as usize))
                    .absolute()
                    .left(x - c.view.left())
                    .top(y - c.view.top())
                    .size(wide)
                    .occlude()
                    .cursor(CursorStyle::PointingHand)
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| {
                        if on {
                            d.bg(light.accent)
                        } else {
                            d.bg(light.raised).border_1().border_color(light.line).hover(move |s| s.border_color(light.accent))
                        }
                    })
                    .child(svg().path(if on { "sieve" } else { "down" }).size(wide - px(3.)).text_color(if on { light.sheet } else { light.ink }))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(
                        move |d, _, window, cx| {
                            if d.is_sieving(table, column) { d.no_sieve(window, cx) } else { d.sieves(table, column, window, cx) }
                        },
                    ))
                    .into_any_element(),
            );
        }
        made
    }

    /// Says all the while that not all rows are there, and why, with a way back.
    fn seen(&self, light: Light, cx: &Context<Self>) -> Option<AnyElement> {
        let c = self.cells.read(cx);
        let on: Vec<_> = c.s().filters.iter().filter(|f| f.is_on()).collect();
        if on.is_empty() {
            return None;
        }
        let zh = words::is_chinese();
        let each = on.iter().flat_map(|f| f.only.iter().map(|(k, o)| (At::new(f.area.from.row, *k), o)));
        let said = each.map(|(at, o)| {
            let is_day = c.book.style_at((c.sheet, At::new(at.row + 1, at.column))).format.as_ref().is_some_and(|f| c.format(f).is_moment());
            let kind = if is_day { sieve::Kind::Days } else { sieve::Kind::Words };
            format!("{}{} {}", c.shown((c.sheet, at), 11), if zh { "：" } else { ":" }, sieve::said(o, kind)).replace("： ", "：")
        });
        let said = said.collect::<Vec<_>>().join(if zh { "，" } else { ", " });
        let (seen, all) = c.book.filter_seen(c.sheet);
        let missed = c.missed();
        let again = (missed > 0).then(|| {
            pressable("again", false, light)
                .h(px(24.))
                .px(px(8.))
                .ml(px(4.))
                .text_size(px(12.5))
                .text_color(light.accent)
                .tooltip(crate::bar::hint(words::has_changed(missed), light))
                .child(words::ask_again())
                .on_click(cx.listener(|d, _, _, cx| d.cells.update(cx, |c, cx| c.ask_again(cx))))
        });
        let pill = div()
            .h(px(24.))
            .min_w_0()
            .pl(px(9.))
            .pr(px(2.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded(px(7.))
            .bg(light.on)
            .text_size(px(12.5))
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(light.accent).child(said))
            .child(div().flex_none().text_color(light.soft).child(words::seen_rows(seen, all)))
            .child(
                pressable("every", false, light)
                    .size(px(20.))
                    .justify_center()
                    .tooltip(crate::bar::hint(words::see_all().to_owned(), light))
                    .child(svg().path("close").size(px(15.)).text_color(light.soft))
                    .on_click(self.with(Cell::Every, cx)),
            );
        Some(div().flex_none().max_w(px(520.)).ml(px(10.)).flex().items_center().child(pill).children(again).into_any_element())
    }

    /// What is likely wrong with the cell that is chosen, and the way to put it right.
    fn worry(&self, light: Light, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.cells.read(cx);
        if c.typing.is_some() || c.hold.is_some() || !c.chosen().is_one() || self.open.is_some() || c.figure().is_some() {
            return None;
        }
        let id = c.here();
        let worry = c.worry(id)?;
        let name = |i: Id| {
            let sheet = c.book.sheet(i.0).filter(|_| i.0 != id.0).map(|s| format!("{}!", s.name)).unwrap_or_default();
            format!("{sheet}{}", i.1)
        };
        let (told, does) = words::worry(&worry, name, |i| c.shown(i, 11));
        let cell = c.spot(c.anchor.into());
        // Not over the edge of what can be seen.
        if !c.view.contains(&cell.center()) {
            return None;
        }
        let one = |id: &'static str, name: String, strong: bool| {
            pressable(id, false, light)
                .h(px(29.))
                .px(px(11.))
                .rounded(px(8.))
                .text_size(px(13.))
                .text_color(if strong { light.accent } else { light.soft })
                .when(strong, |d| d.bg(light.on).font_weight(FontWeight::MEDIUM))
                .child(name)
        };
        let mendable = c.book.is_mendable(&worry);
        let card = div()
            .max_w(px(330.))
            .px(px(13.))
            .py(px(11.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(div().text_size(px(13.)).line_height(px(20.)).child(told))
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .when(mendable, |d| d.child(one("mend", does, true).on_click(cx.listener(|d, _, _, cx| d.cells.update(cx, |c, cx| c.mend(cx))))))
                    .when(matches!(*worry, iceoff_calc::Worry::Unlisted(_)), |d| {
                        d.child(one("list-it", words::put_in_list().to_owned(), !mendable).on_click(cx.listener(|d, _, _, cx| {
                            d.cells.update(cx, |c, cx| c.add_choice(cx));
                        })))
                    })
                    .child(one("fine", words::leave_it().to_owned(), false).on_click(cx.listener(move |d, _, _, cx| {
                        d.cells.update(cx, |c, cx| {
                            c.fine.insert(id);
                            cx.notify();
                        });
                    }))),
            );
        let at = point(cell.right() + px(10.), cell.top());
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(frame::card(card, light))).into_any_element())
    }
}

/// `2026-12-30` as it is written in Chinese, so that nobody asks where it is from.
pub fn day_in_words(day: &str) -> String {
    let mut parts = day.split('-').map(|p| p.trim_start_matches('0'));
    ["年", "月", "日"].iter().filter_map(|u| Some(format!("{} {u} ", parts.next()?))).collect()
}

/// With a comma after each thousand, as no pattern says it.
fn grouped(n: f64) -> String {
    let text = iceoff_calc::general(n, 15);
    if text.contains(['E', 'e']) {
        return text;
    }
    let (whole, rest) = text.split_once('.').map_or((text.as_str(), None), |(a, b)| (a, Some(b)));
    let digits = whole.trim_start_matches('-');
    let mut made = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            made.push(',');
        }
        made.push(d);
    }
    format!("{}{made}{}", if whole.starts_with('-') { "-" } else { "" }, rest.map(|r| format!(".{r}")).unwrap_or_default())
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = self.cells.read(cx).light;
        self.place = Some(window.window_bounds());
        let bar = self.bar(window, light, cx);
        let line = self.line(light, cx);
        let foot = self.foot(light, cx);
        let menu = self.menu(light, cx);
        let offers = self.offers(light, window, cx);
        let finder = self.finder(light, cx);
        let heads = self.heads(light, cx);
        let worry = self.worry(light, cx);
        let ask = askbar::line(&self.cells, light, cx);
        let is_typing = self.cells.read(cx).typing.is_some();
        let choices = if worry.is_none() || is_typing { self.choices(light, window, cx) } else { None };
        let figure = self.figure_bar(light, cx);
        let title = self.title_field(light, cx);
        let made = self.made(light, cx);
        let sheaf = self.sheaf(light, window, cx);
        let still = renew::the(cx).read(cx).is_still();
        window.set_window_edited(self.unsaved);
        let inner = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(light.desk)
            .font(face(FontWeight::NORMAL, false, true))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(light.ink)
            .child(bar)
            .child(line)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .child(self.cells.clone())
                    .children(heads)
                    .children(figure)
                    .children(choices)
                    .children(title)
                    .children(ask)
                    .children(finder),
            )
            .child(foot)
            .on_action(cx.listener(Self::asked))
            .on_action(cx.listener(Self::show_file))
            .on_action(cx.listener(Self::print))
            .on_action(cx.listener(|d, _: &shelf::MakePdf, window, cx| d.print(&shelf::Print, window, cx)))
            .on_action(cx.listener(Self::close_window))
            .children(offers)
            .children(worry)
            .children(menu)
            .children(made)
            .children(sheaf)
            .children(self.sorry.clone().map(|s| {
                let t = frame::toast(s, light);
                // At the foot is where the AI answers.
                if self.cells.read(cx).asking.is_some() { t.bottom_auto().top(px(HEADS)) } else { t.bottom(px(FOOT + 16.)) }
            }))
            .children(still.then(|| frame::resting(&self.rest, light)));
        framed(inner, true, light, window)
    }
}

/// An empty workbook.
pub fn fresh() -> anyhow::Result<(Keep, Book)> {
    keep::fresh()
}

/// What a workbook says, as words: every sheet with its rows.
pub fn told(path: &Path) -> Option<String> {
    let (_, book) = open(path.to_owned()).ok()?;
    Some(keep::words_of(&book))
}

pub fn open(path: PathBuf) -> Result<(Keep, Book), &'static str> {
    keep::open(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_numbers_are_grouped() {
        assert_eq!([1234567.5, -1000., 12., 0.25].map(super::grouped), ["1,234,567.5", "-1,000", "12", "0.25"]);
    }
}
