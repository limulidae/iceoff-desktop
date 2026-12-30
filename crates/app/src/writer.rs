//! The sheet a person writes on: what they press, what it does, and where it leaves the caret.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Action, Bounds, ClipboardEntry, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement,
    PathPromptOptions, Pixels, Point, Render, Styled, Task, UTF16Selection, Window, div, point, prelude::*, px,
};
use iceoff_doc::{Block, Editor, Extent, Line, Look, Marker, Picture, Place, Reach, Role, Table, Trait};

use crate::ask::{Ask, Fresh};
use crate::clip;
use crate::find::{Hit, find};
use crate::look::{COLUMN, Light, MARGIN};
use crate::paper::Paper;
use crate::set::{Area, At};
use crate::sheet::{Body, Sheet};

/// Where a key takes the caret.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    ParaStart,
    ParaEnd,
    PageUp,
    PageDown,
    Start,
    End,
}

/// Goes somewhere, and with `keep` selects what is on the way.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = writer, no_json)]
pub struct Go {
    pub way: Way,
    pub keep: bool,
}

/// Everything else a key or a button does to the words.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = writer, no_json)]
pub enum Do {
    Enter,
    /// Enter with Shift: the same on the sheet, the other way round where it goes from one thing to the next.
    EnterBack,
    Leave,
    Tab,
    TabBack,
    Erase {
        forward: bool,
        word: bool,
    },
    EraseLine,
    Turn(Trait),
    Mark(Option<Marker>),
    Be(Role),
    Shift {
        down: bool,
    },
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    /// Only the words, looking like those around them.
    PasteWords,
    SelectAll,
    PutTable,
    PutPicture,
    AddRow,
    AddColumn,
    RemoveRow,
    RemoveColumn,
    Head,
    RemoveBlock,
    Find,
    Link,
    /// The AI, about what is selected or where the caret is.
    Ask,
    /// Larger or smaller by so many tenths; 0 is back to its own size.
    Zoom(i8),
}

/// For one version of a document: which stretches of it lose something, and what, in words.
type Losses = (u64, Vec<(Range<usize>, String)>);
/// Totals that do not add up any more, for one state of the document, by their block.
type Offs = (u64, iceoff_doc::Sums, Vec<(usize, Vec<iceoff_doc::Off>)>);

/// What the writer tells the window around it.
pub enum Told {
    /// The words changed and want saving.
    Changed,
    /// Something was done that they may not see.
    Did(String),
    /// Something could not be done.
    Sorry(&'static str),
    /// The name in the margin was pressed.
    Style(Point<Pixels>),
    /// The other button was pressed.
    Menu(Point<Pixels>),
}

fn is_away(from: Point<Pixels>, at: Point<Pixels>) -> bool {
    let d = at - from;
    f32::from(d.x).hypot(f32::from(d.y)) > 4.
}

/// What is being looked for, and where it stands.
pub struct Found {
    pub text: String,
    pub hits: Vec<Hit>,
    pub now: usize,
    version: u64,
}

/// What the mouse is holding.
#[derive(Clone)]
pub enum Hold {
    /// Selecting, by letters, words or paragraphs, from what was pressed first.
    Words {
        unit: usize,
        first: (Place, Place),
    },
    /// What is selected, to be put down elsewhere, once the mouse has left where it was pressed.
    Text {
        from: Point<Pixels>,
        to: Option<(Place, bool)>,
    },
    /// Blocks, by the name in the margin, and the one they would come to stand before.
    Blocks {
        from: Point<Pixels>,
        blocks: Range<usize>,
        to: Option<usize>,
    },
    /// A chapter, by its name in the margin, and the block it would come to stand before.
    Chapter {
        block: usize,
        from: Point<Pixels>,
        to: Option<usize>,
    },
    /// The line between two columns of a table.
    Column {
        block: usize,
        column: usize,
        from: f32,
        widths: Vec<f32>,
    },
    /// The side of a picture.
    Side {
        block: usize,
        from: f32,
        share: f32,
        sign: f32,
    },
    Rail {
        grip: f32,
    },
}

/// The sheet in its window, all in the window's own measure.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Frame {
    pub view: Bounds<Pixels>,
    /// The left of the words, from the view's left.
    pub left: f32,
    pub width: f32,
    /// From the words to the sheet's edge.
    pub margin: f32,
    /// How large the sheet is shown. The other measures are the sheet's own.
    pub zoom: f32,
}

/// From the view's top to the sheet's, and from there to the first words.
pub const DESK: f32 = 0.;
pub const HEAD: f32 = crate::look::BAR + 58.;
pub const FOOT: f32 = 96.;

impl Frame {
    fn new(view: Bounds<Pixels>, zoom: f32) -> Self {
        let whole = f32::from(view.size.width) / zoom;
        let margin = ((whole - COLUMN - 72.) / 2.).clamp(if whole < 560. { 24. } else { 56. }, 100.);
        let width = (whole - 2. * margin - if whole < 760. { 0. } else { 72. }).clamp(120., COLUMN);
        Self { left: ((whole - width) / 2.).round(), margin, view, width, zoom }
    }

    pub fn high(&self) -> f32 {
        f32::from(self.view.size.height) / self.zoom
    }
}

pub struct Writer {
    pub editor: Editor,
    pub sheet: Sheet,
    pub focus: FocusHandle,
    pub light: Light,
    pub frame: Frame,
    /// What the AI was asked and has not done yet, and the ink that is new.
    pub asks: Vec<Ask>,
    /// The row to show first, and how far its top is from the view's.
    back: Option<(usize, f32)>,
    pub fresh: Vec<Fresh>,
    pub drying: Vec<(Vec<Arc<Block>>, Instant)>,
    /// Blocks in which only the numbers of articles were made to follow. Those were counted, so nothing is lost in them.
    pub counted: Vec<Arc<Block>>,
    /// What the wet ink leaves out, for one state of the document.
    pub losses: std::cell::RefCell<Losses>,
    pub offs: std::cell::RefCell<Offs>,
    /// Totals that were put right, and may still be told in the text as they were.
    pub echoes: Vec<iceoff_doc::Echo>,
    pub hold: Option<Hold>,
    pub mouse: Point<Pixels>,
    pub was_named: usize,
    pub was_over: Option<usize>,
    /// The wet piece under the mouse.
    pub pointed: Option<Place>,
    /// The caret is at the end of a line that was broken there, not at the start of the next.
    pub late: bool,
    goal: Option<f32>,
    pub scroll: f32,
    pub zoom: f32,
    /// The paragraph that was written in last, while the caret is still in it.
    writing: Option<usize>,
    target: f32,
    /// The caret is to be brought into view.
    follow: bool,
    pub caret: Caret,
    /// 1 while only the words matter: the person is typing.
    pub quiet: Slide,
    /// 1 while the headings at the side are open.
    pub rail: Slide,
    /// Where on it the mouse was last.
    pub rail_at: f32,
    /// What was just gone to or moved, which stays marked for a moment.
    pub marked: (std::ops::Range<usize>, Slide),
    pub found: Option<Found>,
    stepped: Instant,
    typed: Instant,
    laying: Option<Task<()>>,
    waking: Option<Task<()>>,
    copied: Option<(String, Vec<Block>)>,
}

/// Something that goes from where it is to where it should be.
#[derive(Clone, Copy, Default)]
pub struct Slide {
    pub now: f32,
    pub to: f32,
}

impl Slide {
    fn step(&mut self, passed: f32, time: f32) -> bool {
        let left = self.to - self.now;
        if left.abs() < 0.004 {
            self.now = self.to;
            return false;
        }
        self.now += left * (1. - (-passed / time).exp());
        true
    }
}

/// The caret glides to where it goes, and rests lit while there is work.
pub struct Caret {
    from: Area,
    to: Area,
    moved: Instant,
    /// When it was last disturbed; it is lit for a while after that.
    lit: Instant,
}

const GLIDE: f32 = 0.085;

impl Caret {
    pub fn area(&self, now: Instant) -> Area {
        let t = (now.duration_since(self.moved).as_secs_f32() / GLIDE).min(1.);
        let t = 1. - (1. - t).powi(3);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Area { h: mix(self.from.h, self.to.h), w: 0., x: mix(self.from.x, self.to.x), y: mix(self.from.y, self.to.y) }
    }

    fn go(&mut self, to: Area, now: Instant) {
        if self.to == to {
            return;
        }
        let from = self.area(now);
        // Over a long way there is nothing to see of it but a streak.
        self.from = if (from.y - to.y).abs() > 90. || (from.x - to.x).abs() > 260. { to } else { from };
        self.to = to;
        self.moved = now;
    }

    /// How lit it is, and in how long that changes; nothing where it is changing now.
    pub fn glow(&self, now: Instant) -> (f32, Option<Duration>) {
        const LIT: f32 = 0.62;
        const FADE: f32 = 0.13;
        const DARK: f32 = 0.36;
        let t = now.duration_since(self.lit).as_secs_f32();
        let round = LIT + DARK + 2. * FADE;
        // Nobody has touched it for a while: it stays lit, and the computer rests.
        if t > round * 12. {
            return (1., Some(Duration::from_secs(3600)));
        }
        let t = t % round;
        let wait = |s: f32| Some(Duration::from_secs_f32(s.max(0.004)));
        if t < LIT {
            (1., wait(LIT - t))
        } else if t < LIT + FADE {
            (1. - (t - LIT) / FADE, None)
        } else if t < LIT + FADE + DARK {
            (0., wait(LIT + FADE + DARK - t))
        } else {
            ((t - LIT - FADE - DARK) / FADE, None)
        }
    }
}

impl EventEmitter<Told> for Writer {}

impl Focusable for Writer {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Writer {
    pub fn new(blocks: Vec<Block>, light: Light, cx: &mut Context<Self>) -> Self {
        let now = Instant::now();
        Self {
            asks: vec![],
            back: None,
            drying: vec![],
            counted: vec![],
            losses: std::cell::RefCell::new((u64::MAX, vec![])),
            echoes: vec![],
            offs: std::cell::RefCell::new((u64::MAX, iceoff_doc::Sums::default(), vec![])),
            fresh: vec![],
            caret: Caret { from: Area::default(), lit: now, moved: now, to: Area::default() },
            copied: None,
            editor: Editor::new(blocks),
            focus: cx.focus_handle(),
            follow: false,
            found: None,
            frame: Frame { zoom: 1., ..Frame::default() },
            goal: None,
            hold: None,
            writing: None,
            late: false,
            laying: None,
            light,
            mouse: Point::default(),
            marked: (0..0, Slide::default()),
            quiet: Slide::default(),
            rail: Slide::default(),
            rail_at: 0.,
            scroll: 0.,
            sheet: Sheet::default(),
            stepped: now,
            target: 0.,
            typed: now,
            waking: None,
            was_named: 0,
            was_over: None,
            pointed: None,
            zoom: 1.,
        }
    }

    // Before each picture of the window

    /// Lays out what is to be seen, and brings everything that moves one step on.
    pub fn prepare(&mut self, view: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let frame = Frame::new(view, self.zoom);
        // A window made wider or narrower goes on showing the same words.
        let still = (frame.width - self.frame.width).abs() > 0.01 && self.sheet.width() > 0.;
        let anchor = still.then(|| self.anchor());
        self.frame = frame;
        self.dry_out(cx);
        self.sheet.sync(&self.editor, frame.width, frame.left >= MARGIN + 8.);
        self.writing = self.writing.filter(|b| *b == self.editor.head().block);
        self.sheet.write_in(self.writing);
        // The words changed under what was found: it is looked for again, and the caret stays.
        if let Some(f) = self.found.as_mut().filter(|f| f.version != self.editor.version()) {
            f.hits = find(self.editor.blocks(), &f.text);
            f.now = f.now.min(f.hits.len().saturating_sub(1));
            f.version = self.editor.version();
        }
        if let Some((i, off)) = self.back.take()
            && i < self.sheet.rows.len()
        {
            self.sheet.lay(i, window);
            self.scroll = (self.sheet.rows[i].top - off).max(0.);
            self.target = self.scroll;
        }
        if let Some(a) = anchor {
            self.sheet.lay(a.0, window);
            self.hold_to(a);
        }
        if std::mem::take(&mut self.follow) {
            self.bring_caret(window);
        }
        let passed = now.duration_since(self.stepped).as_secs_f32().min(0.05);
        self.stepped = now;
        let high = self.most();
        self.target = self.target.clamp(0., high);
        let left = self.target - self.scroll;
        let mut moving = false;
        if left.abs() < 0.4 {
            self.scroll = self.target;
        } else {
            self.scroll += left * (1. - (-passed.max(0.004) / 0.055).exp());
            moving = true;
        }
        let (top, bottom) = (self.scroll - DESK - HEAD, self.scroll - DESK - HEAD + frame.high());
        let mut i = self.sheet.row_at(top - 40.);
        while i < self.sheet.rows.len() && self.sheet.rows[i].top < bottom + 40. {
            self.sheet.lay(i, window);
            i += 1;
        }
        moving |= self.quiet.step(passed, 0.12) | self.rail.step(passed, 0.07) | self.marked.1.step(passed, 0.35);
        if let Some(to) = self.sheet.caret(self.editor.head(), self.late) {
            self.caret.go(to, now);
        }
        moving |= self.is_ink_moving();
        moving |= now.duration_since(self.caret.moved).as_secs_f32() < GLIDE;
        let (_, wait) = self.caret.glow(now);
        if self.focus.is_focused(window) && self.editor.selection().is_caret() {
            match wait {
                None => moving = true,
                Some(wait) => {
                    self.waking = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(wait).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    }));
                }
            }
        }
        if moving {
            window.request_animation_frame();
        }
        self.lay_rest(window, cx);
    }

    /// Where the person is in the document: what is on the screen, and where the caret is.
    pub fn left_at(&self) -> (usize, f32, Place) {
        let (row, off) = if self.scroll > 0. { self.anchor() } else { (0, 0.) };
        (row, off, self.editor.head())
    }

    /// Goes on where they were the last time.
    pub fn go_on_at(&mut self, (row, off, at): (usize, f32, Place)) {
        if at.block < self.editor.blocks().len() {
            self.editor.go(at, false);
        }
        self.back = (row > 0 || off < 0.).then_some((row, off));
    }

    /// The first row on the screen, and how far its top is from the view's.
    fn anchor(&self) -> (usize, f32) {
        let i = self.sheet.row_at(self.scroll - DESK - HEAD);
        (i, self.sheet.rows.get(i).map_or(0., |r| r.top - self.scroll))
    }

    fn hold_to(&mut self, (i, off): (usize, f32)) {
        if self.scroll <= 0. {
            return;
        }
        if let Some(r) = self.sheet.rows.get(i) {
            let moved = r.top - off - self.scroll;
            self.scroll += moved;
            self.target += moved;
        }
    }

    /// Lays out the rest of the document a little at a time, while the person goes on.
    fn lay_rest(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.laying.is_some() || self.sheet.is_whole() {
            return;
        }
        self.laying = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(6)).await;
                let done = this.update_in(cx, |w, window, cx| {
                    let start = Instant::now();
                    let anchor = w.anchor();
                    let done = w.sheet.lay_more(window, || start.elapsed() > Duration::from_millis(5));
                    w.hold_to(anchor);
                    if done {
                        w.sheet.paginate();
                        w.laying = None;
                        cx.notify();
                    }
                    done
                });
                if done.unwrap_or(true) {
                    break;
                }
            }
        }));
    }

    pub fn most(&self) -> f32 {
        (self.sheet.height() + DESK + HEAD + FOOT + DESK - self.frame.high()).max(0.)
    }

    fn bring_caret(&mut self, window: &Window) {
        let head = self.editor.head();
        self.sheet.lay(head.block, window);
        let Some(caret) = self.sheet.caret(head, self.late) else { return };
        let high = self.frame.high();
        let (above, below) = (crate::look::BAR + (high * 0.12).min(70.), (high * 0.2).min(90.));
        let (y, bottom) = (caret.y + DESK + HEAD, caret.bottom() + DESK + HEAD);
        if y - above < self.target {
            self.target = (y - above).max(0.);
        } else if bottom + below > self.target + high {
            self.target = bottom + below - high;
        }
    }

    pub fn scroll_by(&mut self, by: f32, smooth: bool, cx: &mut Context<Self>) {
        self.target = (self.target + by).clamp(0., self.most());
        if !smooth {
            self.scroll = self.target;
        }
        cx.notify();
    }

    pub fn scroll_to(&mut self, y: f32, smooth: bool, cx: &mut Context<Self>) {
        self.scroll_by(y - self.target, smooth, cx);
    }

    /// Right under the caret, in the window.
    pub fn caret_foot(&self) -> Point<Pixels> {
        let a = self.sheet.caret(self.editor.selection().ends().0, false).unwrap_or_default();
        // Where it will be, should the sheet still be on its way.
        self.at().point(a.x, a.bottom() + 6. + self.scroll - self.target)
    }

    /// The top left of what is selected, and its foot, in the window.
    pub fn selected_area(&self) -> (Point<Pixels>, Pixels) {
        let (a, b) = self.editor.selection().ends();
        let (from, to) = (self.sheet.caret(a, false).unwrap_or_default(), self.sheet.caret(b, true).unwrap_or_default());
        let at = self.at();
        (at.point(if from.y == to.y { (from.x + to.x) / 2. - 200. } else { from.x }, from.y - 4.), at.point(0., to.bottom() + 4.).y)
    }

    /// The page the view is on, and how many there are.
    pub fn page(&self) -> (usize, usize) {
        (self.page_of(self.scroll + self.frame.high() / 2. - DESK - HEAD), self.sheet.pages.len() + 1)
    }

    /// The page a height of the sheet is on.
    pub fn page_of(&self, y: f32) -> usize {
        self.sheet.pages.partition_point(|p| p.from <= y) + 1
    }

    // The mouse

    /// A point of the window on the sheet.
    pub fn inside(&self, p: Point<Pixels>) -> (f32, f32) {
        let p = p - self.frame.view.origin;
        let zoom = self.frame.zoom;
        (f32::from(p.x) / zoom - self.frame.left, f32::from(p.y) / zoom + self.scroll - DESK - HEAD)
    }

    /// Where the sheet's words begin in the window, on a whole point so that letters stay sharp.
    pub fn at(&self) -> At {
        let (zoom, view) = (self.frame.zoom, self.frame.view.origin);
        At { origin: view + point(px((self.frame.left * zoom).round()), px(((DESK + HEAD - self.scroll) * zoom).round())), zoom }
    }

    /// Shows the sheet larger or smaller. What is in the middle of the view stays there.
    pub fn zoom(&mut self, to: f32, cx: &mut Context<Self>) {
        let to = ((to * 100.).round() / 100.).clamp(0.5, 3.);
        let y = self.scroll + self.frame.high() / 2.;
        let high = f32::from(self.frame.view.size.height) / to;
        self.scroll = (y - high / 2.).max(0.);
        self.target = self.scroll;
        self.zoom = to;
        cx.notify();
    }

    pub fn press(&mut self, at: Point<Pixels>, clicks: usize, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (x, y) = self.inside(at);
        if let Some(hold) = self.grip(x, y) {
            self.hold = Some(hold);
            return cx.notify();
        }
        // A box to tick.
        let row = self.sheet.row_at(y);
        if let Some(p) = self.sheet.rows[row].block.as_para()
            && matches!(p.role, Role::Task(_))
            && y >= self.sheet.rows[row].top
        {
            let left = crate::look::STEP * f32::from(p.depth);
            if x >= left - 4. && x < left + crate::look::STEP - 3. && y < self.sheet.rows[row].top + 30. {
                self.editor.tick(row);
                return self.changed(cx);
            }
        }
        let (place, late) = self.sheet.place_at(x, y, window);
        if clicks == 1 && !keep && self.is_on_selection(x, y) {
            self.hold = Some(Hold::Text { from: at, to: None });
            return;
        }
        let unit = clicks.clamp(1, 3);
        let first = self.unit(place, unit);
        if keep {
            self.editor.go(place, true);
            let from = self.editor.selection().anchor;
            self.hold = Some(Hold::Words { first: (from, from), unit });
        } else {
            self.editor.select(first.0, first.1);
            self.hold = Some(Hold::Words { first, unit });
        }
        self.late = late && unit == 1;
        self.moved(cx);
        self.follow = false;
    }

    /// Whether a point is on what is selected.
    fn is_on_selection(&self, x: f32, y: f32) -> bool {
        if self.editor.selection().is_caret() {
            return false;
        }
        let i = self.sheet.row_at(y);
        let (r, extent) = (&self.sheet.rows[i], self.editor.extent());
        let Some(shown) = &r.shown else { return false };
        shown.slots.iter().enumerate().any(|(s, (sx, sy, words))| {
            let range = extent.within(self.editor.blocks(), i, s);
            range.is_some_and(|range| words.areas(&range, false).iter().any(|a| a.has(x - sx, y - r.top - sy)))
        })
    }

    /// The block whose name stands in the margin: the one under the mouse, or else the one with the caret.
    pub fn named(&self) -> usize {
        let (x, y) = self.inside(self.mouse);
        let on = x > -self.frame.margin && x < self.frame.width + self.frame.margin && y > -20. && y < self.sheet.height() + 20.;
        if on && self.frame.view.contains(&self.mouse) { self.sheet.row_at(y) } else { self.editor.head().block }
    }

    /// Whether the mouse is in the margin before the words, where each paragraph says what it is.
    pub fn is_beside(&self) -> bool {
        let (x, _) = self.inside(self.mouse);
        x < 0. && x > -self.frame.margin && self.frame.view.contains(&self.mouse)
    }

    /// Takes hold of the block with a name in the margin, and of what belongs to it.
    pub fn hold_block(&mut self, block: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.hold = Some(Hold::Blocks { blocks: self.editor.section(block), from: at, to: None });
        cx.notify();
    }

    fn unit(&self, place: Place, unit: usize) -> (Place, Place) {
        let words = self.editor.words_at(place);
        let r = match unit {
            1 => place.at..place.at,
            2 => words.word_at(place.at),
            _ => 0..words.len(),
        };
        (Place { at: r.start, ..place }, Place { at: r.end, ..place })
    }

    /// What of a table or a picture can be taken hold of at a point.
    pub fn grip(&self, x: f32, y: f32) -> Option<Hold> {
        let i = self.sheet.row_at(y);
        let r = self.sheet.rows.get(i)?;
        let y = y - r.top;
        match &r.shown.as_ref()?.body {
            Body::Table(g) if y >= 0. => {
                let column = (0..g.columns.len() - 1).find(|c| (g.columns[*c].0 + g.columns[*c].1 - x).abs() < 4.5)?;
                Some(Hold::Column { block: i, column, from: x, widths: r.block.as_table()?.widths.clone() })
            }
            Body::Picture(_, a) if y >= 0. && y < a.h => {
                let sign = [(a.x, -1.), (a.right(), 1.)].into_iter().find(|s| (s.0 - x).abs() < 9.)?.1;
                let Block::Picture(p) = &*r.block else { return None };
                Some(Hold::Side { block: i, from: x, share: p.share, sign })
            }
            _ => None,
        }
    }

    pub fn drag(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.mouse = at;
        let (x, y) = self.inside(at);
        match self.hold.clone() {
            Some(Hold::Words { first, unit }) => {
                let (place, late) = self.sheet.place_at(x, y, window);
                let here = self.unit(place, unit);
                let (anchor, head) = if here.0 < first.0 { (first.1, here.0) } else { (first.0, here.1.max(first.1)) };
                self.editor.select(anchor, head);
                self.late = late && unit == 1;
                self.moved(cx);
                self.follow = false;
                self.come_along(at, window, cx);
            }
            Some(Hold::Text { from, to }) => {
                if to.is_some() || is_away(from, at) {
                    let to = self.sheet.place_at(x, y, window);
                    self.hold = Some(Hold::Text { from, to: Some(to) });
                    self.come_along(at, window, cx);
                    cx.notify();
                }
            }
            Some(Hold::Blocks { blocks, from, to }) => {
                if to.is_some() || is_away(from, at) {
                    let rows = &self.sheet.rows;
                    let near = |i: &usize| rows.get(*i).map_or_else(|| (rows[rows.len() - 1].bottom() - y).abs(), |r| (r.top - y).abs());
                    let may = (0..=rows.len()).filter(|i| self.editor.may_stand(blocks.start, *i));
                    let to = may.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(blocks.start);
                    // Where it would come to stand is always to be seen.
                    let line = rows.get(to).map_or_else(|| rows[rows.len() - 1].bottom(), |r| r.top) + DESK + HEAD - self.target;
                    let out = (line - 64.).min(0.) + (line - self.frame.high() + 48.).max(0.);
                    self.hold = Some(Hold::Blocks { blocks, from, to: Some(to) });
                    if out != 0. {
                        self.scroll_by(out, true, cx);
                    }
                    self.come_along(at, window, cx);
                    cx.notify();
                }
            }
            Some(Hold::Chapter { block, from, to }) => {
                if to.is_some() || is_away(from, at) {
                    let to = crate::outline::target(self, f32::from(at.y - self.frame.view.top()));
                    self.hold = Some(Hold::Chapter { block, from, to });
                    cx.notify();
                }
            }
            Some(Hold::Column { block, column, from, widths }) => {
                let least = (46. / self.frame.width).min(widths[column]).min(widths[column + 1]);
                let by = ((x - from) / self.frame.width).clamp(least - widths[column], widths[column + 1] - least);
                self.editor.change_table(block, |t| {
                    t.widths.clone_from(&widths);
                    t.widths[column] += by;
                    t.widths[column + 1] -= by;
                });
                self.editor.join();
                self.changed(cx);
                self.follow = false;
            }
            Some(Hold::Side { block, from, share, sign }) => {
                let mut share = (share + 2. * sign * (x - from) / self.frame.width).clamp(0.2, 1.);
                // It comes to rest at full width and at half.
                for rest in [1., 0.75, 0.5] {
                    if (share - rest).abs() < 0.018 {
                        share = rest;
                    }
                }
                self.editor.change_picture(block, |p| p.share = share);
                self.editor.join();
                self.changed(cx);
                self.follow = false;
            }
            Some(Hold::Rail { grip }) => {
                let y = crate::rail::scroll_at(self, f32::from(at.y - self.frame.view.top()) - grip);
                self.scroll_to(y, false, cx);
            }
            None => {}
        }
    }

    /// Past the edge of the view the sheet comes along with what is dragged, faster the further out.
    fn come_along(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let top = f32::from(at.y - self.frame.view.top());
        let out = if top < 12. { top - 12. } else { (top - f32::from(self.frame.view.size.height) + 12.).max(0.) };
        if out == 0. {
            return;
        }
        self.scroll_by(out.clamp(-80., 80.) * 0.35, false, cx);
        cx.on_next_frame(window, move |w, window, cx| {
            if w.hold.is_some() && w.mouse == at {
                w.drag(at, window, cx);
            }
        });
    }

    pub fn mark(&mut self, blocks: std::ops::Range<usize>) {
        self.marked = (blocks, Slide { now: 1.8, to: 0. });
    }

    /// Shows a chapter from its beginning.
    pub fn visit(&mut self, block: usize, cx: &mut Context<Self>) {
        self.mark(block..block + 1);
        let y = self.sheet.rows[block].top + HEAD + DESK - (self.frame.high() * 0.14).max(crate::look::BAR + 40.);
        self.scroll_to(y, true, cx);
    }

    pub fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = match self.hold.take() {
            Some(Hold::Chapter { block, to: None, .. }) => return self.visit(block, cx),
            Some(Hold::Chapter { block, from, to }) => Some(Hold::Blocks { blocks: self.editor.section(block), from, to }),
            other => other,
        };
        match held {
            Some(Hold::Column { .. } | Hold::Side { .. }) => self.editor.pause(),
            Some(Hold::Text { to: Some((to, _)), .. }) => {
                self.editor.move_selected(to);
                self.changed(cx);
                self.follow = false;
            }
            // Pressed and let go where it was: the caret goes there after all.
            Some(Hold::Text { from, to: None }) => {
                let (x, y) = self.inside(from);
                let (place, late) = self.sheet.place_at(x, y, window);
                self.editor.go(place, false);
                self.late = late;
                self.moved(cx);
                self.follow = false;
            }
            Some(Hold::Blocks { blocks, to: Some(to), .. }) => {
                if to < blocks.start || to > blocks.end {
                    // The caret goes along, and so taking it back shows where it was.
                    let head = self.editor.head();
                    if !blocks.contains(&head.block) {
                        self.editor.go(Place::new(blocks.start, 0, 0), false);
                    }
                    let into = self.editor.head().block - blocks.start;
                    let count = blocks.len();
                    let mut places = 0;
                    if self.editor.level(blocks.start).is_some_and(|l| l > 0) {
                        let before: Vec<_> = self.editor.blocks().iter().map(Arc::as_ptr).collect();
                        places = self.editor.carry_chapter(blocks, to);
                        let wet = self.editor.wet().into_iter().flat_map(|r| &self.editor.blocks()[r]);
                        self.counted.extend(wet.filter(|b| !before.contains(&Arc::as_ptr(b))).cloned());
                    } else {
                        self.editor.carry(blocks, to)
                    }
                    let first = self.editor.head().block - into;
                    self.mark(first..first + count);
                    self.changed(cx);
                    self.follow = false;
                    if places > 0 {
                        cx.emit(Told::Did(crate::words::counted(places)));
                    }
                }
            }
            Some(Hold::Blocks { blocks, from, to: None }) => {
                window.focus(&self.focus, cx);
                if self.editor.head().block != blocks.start {
                    let end = self.editor.forth(Place::new(blocks.start, 0, 0), Reach::Words);
                    self.editor.go(end, false);
                    self.moved(cx);
                    self.follow = false;
                }
                if self.editor.blocks()[blocks.start].as_para().is_some() {
                    cx.emit(Told::Style(from));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    // The keyboard

    pub fn go(&mut self, &Go { keep, way }: &Go, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        self.sheet.sync(&self.editor, self.frame.width, self.frame.left >= MARGIN + 8.);
        let selection = self.editor.selection();
        let head = selection.head;
        let mut late = false;
        let goal = self.goal.take();
        let to = match way {
            Way::Left if !keep && !selection.is_caret() => selection.ends().0,
            Way::Right if !keep && !selection.is_caret() => selection.ends().1,
            Way::Left => self.editor.back(head, Reach::Letter),
            Way::Right => self.editor.forth(head, Reach::Letter),
            Way::WordLeft => self.editor.back(head, Reach::Word),
            Way::WordRight => self.editor.forth(head, Reach::Word),
            Way::ParaStart => self.editor.back(head, Reach::Words),
            Way::ParaEnd => self.editor.forth(head, Reach::Words),
            Way::Start => self.editor.back(head, Reach::Document),
            Way::End => self.editor.forth(head, Reach::Document),
            Way::LineStart | Way::LineEnd => {
                self.sheet.lay(head.block, window);
                let Some(shown) = self.sheet.rows[head.block].shown.clone() else { return };
                let (_, _, words) = &shown.slots[head.slot];
                let line = words.lines.line_of(head.at, self.late);
                let (at, l) = words.place_on(if way == Way::LineStart { -1e6 } else { 1e6 }, line);
                late = l;
                Place { at, ..head }
            }
            Way::Up | Way::Down | Way::PageUp | Way::PageDown => {
                self.sheet.lay(head.block, window);
                let x = goal.unwrap_or_else(|| self.sheet.caret(head, self.late).map_or(0., |c| c.x));
                self.goal = Some(x);
                let down = matches!(way, Way::Down | Way::PageDown);
                if matches!(way, Way::Up | Way::Down) {
                    // At the very top or bottom the caret goes to the end there is.
                    let next = self.sheet.next_line(head, self.late, down, x, window);
                    let (to, l) = next.unwrap_or_else(|| (if down { self.editor.end() } else { Place::default() }, false));
                    late = l;
                    to
                } else {
                    let by = (self.frame.high() - 90.) * if down { 1. } else { -1. };
                    let y = self.sheet.caret(head, self.late).map_or(0., |c| c.y + c.h / 2.);
                    self.scroll_by(by, true, cx);
                    let (to, l) = self.sheet.place_at(x, (y + by).clamp(0., self.sheet.height()), window);
                    late = l;
                    to
                }
            }
        };
        self.editor.go(to, keep);
        self.late = late;
        let goal = self.goal;
        self.moved(cx);
        self.goal = goal;
    }

    pub fn act(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        let table = self.editor.blocks()[self.editor.head().block]
            .as_table()
            .map(|t| (self.editor.head().block, self.editor.head().slot / t.columns(), self.editor.head().slot % t.columns()));
        match *what {
            Do::Enter | Do::EnterBack => self.editor.enter(),
            Do::Ask => return self.ask(window, cx),
            Do::Zoom(by) => return self.zoom(if by == 0 { 1. } else { self.zoom + f32::from(by) / 10. }, cx),
            Do::Leave | Do::Find | Do::Link => return cx.propagate(),
            Do::Tab => {
                if !self.editor.tab(false) {
                    // Two characters' room, as Chinese paragraphs begin with; one em in other scripts.
                    let chinese = self.editor.words().text().chars().any(|c| iceoff_typeset::Kind::of(c) == iceoff_typeset::Kind::Han)
                        || crate::words::is_chinese();
                    // Further on in a line, a tab sends what comes after it to the line's end: a date, a price, a page.
                    let begins = self.editor.selection().ends().0.at == 0;
                    self.editor.insert(if !begins {
                        "\t"
                    } else if chinese {
                        "\u{3000}\u{3000}"
                    } else {
                        "\u{2003}"
                    });
                }
            }
            Do::TabBack => {
                self.editor.tab(true);
            }
            Do::Erase { forward, word } => self.editor.erase(forward, if word { Reach::Word } else { Reach::Letter }),
            Do::EraseLine => {
                if self.editor.selection().is_caret() {
                    self.go(&Go { keep: true, way: Way::LineStart }, window, cx);
                }
                self.editor.erase(false, Reach::Letter);
            }
            Do::Turn(t) => self.editor.toggle(t),
            Do::Mark(m) => {
                let m = if self.editor.look().marker == m { None } else { m };
                self.editor.mark(m);
            }
            Do::Be(role) => self.editor.set_role(role),
            Do::Shift { down } => self.editor.shift(down),
            Do::Undo => self.editor.undo(),
            Do::Redo => self.editor.redo(),
            Do::Copy => return self.copy(cx),
            Do::Cut => {
                if self.editor.selection().is_caret() {
                    return;
                }
                self.copy(cx);
                self.editor.erase(false, Reach::Letter);
            }
            Do::Paste => return self.paste_clip(false, cx),
            Do::PasteWords => return self.paste_clip(true, cx),
            Do::SelectAll => {
                self.editor.select_all();
                self.moved(cx);
                self.follow = false;
                return;
            }
            Do::PutTable => self.editor.put(Block::Table(Table::new(3, 3))),
            Do::PutPicture => return self.pick(cx),
            _ => {
                let here = self.editor.head().block;
                match (what, table) {
                    (Do::RemoveBlock, _) => self.editor.erase_block(here),
                    (Do::AddRow, Some((b, r, _))) => self.editor.add_line(b, Line::Row, r + 1),
                    (Do::AddColumn, Some((b, _, c))) => self.editor.add_line(b, Line::Column, c + 1),
                    (Do::RemoveRow, Some((b, r, _))) => self.editor.remove_line(b, Line::Row, r),
                    (Do::RemoveColumn, Some((b, _, c))) => self.editor.remove_line(b, Line::Column, c),
                    (Do::Head, Some((b, ..))) => self.editor.change_table(b, |t| t.head = !t.head),
                    _ => return,
                }
            }
        }
        if matches!(what, Do::Enter | Do::EnterBack | Do::Erase { .. } | Do::EraseLine) {
            self.quiet.to = 1.;
        }
        self.changed(cx);
    }

    /// The caret went somewhere.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.goal = None;
        self.follow = true;
        self.caret.lit = Instant::now();
        cx.notify();
    }

    /// The words changed.
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.late = false;
        self.typed = Instant::now();
        self.writing = Some(self.editor.head().block);
        self.moved(cx);
        cx.emit(Told::Changed);
    }

    // Finding

    /// Looks for a text from where the caret is; nothing stops looking.
    pub fn look_for(&mut self, text: Option<&str>, cx: &mut Context<Self>) {
        cx.notify();
        let Some(text) = text else {
            self.found = None;
            return;
        };
        let hits = find(self.editor.blocks(), text);
        let here = self.editor.selection().ends().0;
        let now = hits.iter().position(|h| h.ends().0 >= here).unwrap_or(0);
        self.found = Some(Found { hits, now, text: text.to_owned(), version: self.editor.version() });
        self.show_found(cx);
    }

    pub fn next_found(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(f) = self.found.as_mut().filter(|f| !f.hits.is_empty()) else { return };
        f.now = (f.now + if back { f.hits.len() - 1 } else { 1 }) % f.hits.len();
        self.show_found(cx);
    }

    fn show_found(&mut self, cx: &mut Context<Self>) {
        let Some(h) = self.found.as_ref().and_then(|f| f.hits.get(f.now)) else { return };
        let (from, to) = h.ends();
        self.editor.select(from, to);
        self.late = false;
        self.moved(cx);
    }

    // Copying

    fn copy(&mut self, cx: &mut Context<Self>) {
        let blocks = self.editor.copy();
        if blocks.is_empty() {
            return;
        }
        let text = plain(&blocks);
        if !clip::put(&blocks, &text) {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        }
        self.copied = Some((text, blocks));
    }

    fn paste_clip(&mut self, bare: bool, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        // Windows ends its lines with two signs.
        let text = item.as_ref().and_then(|i| i.text()).map(|t| t.replace("\r\n", "\n")).filter(|t| !t.is_empty());
        let own = self.copied.as_ref().filter(|(was, _)| Some(was) == text.as_ref()).map(|c| c.1.clone());
        let to = text.as_deref().and_then(address).filter(|_| !self.editor.selection().is_caret());
        if bare || to.is_some() {
            match (to, text) {
                (Some(to), _) if !bare => self.editor.link(Some(to)),
                (_, Some(text)) => self.editor.insert(&text),
                _ => return,
            }
        } else {
            let blocks = own.unwrap_or_else(clip::take);
            if blocks.is_empty() {
                for entry in item.iter().flat_map(|i| i.entries()) {
                    match entry {
                        ClipboardEntry::Image(i) => return self.put_picture(i.bytes.clone(), cx),
                        ClipboardEntry::ExternalPaths(p) => return self.put_files(p.paths(), cx),
                        ClipboardEntry::String(_) => {}
                    }
                }
                let Some(text) = text else { return };
                self.editor.insert(&text);
            } else {
                self.editor.paste(blocks);
            }
        }
        self.editor.pause();
        self.changed(cx);
    }

    // Pictures

    fn pick(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { directories: false, files: true, multiple: true, prompt: None });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                let _ = this.update(cx, |w, cx| w.put_files(&paths, cx));
            }
        })
        .detach();
    }

    pub fn put_files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        for p in paths {
            match std::fs::read(p) {
                Ok(file) => self.put_picture(file, cx),
                Err(_) => cx.emit(Told::Sorry(crate::words::not_a_picture())),
            }
        }
    }

    fn put_picture(&mut self, file: Vec<u8>, cx: &mut Context<Self>) {
        let Some(size) = clip::size_of(&file) else {
            return cx.emit(Told::Sorry(crate::words::not_a_picture()));
        };
        // A small picture stays its own size, and a tall one fits on the screen.
        let share = (size.0 as f32 / COLUMN).min(620. * size.0 as f32 / size.1 as f32 / COLUMN).clamp(0.2, 1.);
        self.editor.put(Block::Picture(Picture { caption: "".into(), file: Arc::new(file), share, size }));
        self.changed(cx);
    }

    /// The other button: what is selected stays so where it was pressed, else the caret goes there.
    pub fn press_other(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (x, y) = self.inside(at);
        let (place, late) = self.sheet.place_at(x, y, window);
        let inside =
            self.editor.extent().within(self.editor.blocks(), place.block, place.slot).is_some_and(|r| r.start <= place.at && place.at <= r.end);
        if self.editor.selection().is_caret() || !inside {
            self.editor.go(place, false);
            self.late = late;
            self.moved(cx);
            self.follow = false;
        }
        cx.emit(Told::Menu(at));
    }

    // Links

    /// The link the caret is in, and all of its letters.
    pub fn linked(&self) -> Option<(Arc<str>, Range<usize>)> {
        let words = self.editor.words();
        let at = self.editor.head().at;
        let (_, look) = words.runs_in(0..words.len()).find(|(r, l)| l.link.is_some() && r.start <= at && at <= r.end)?;
        let to = look.link.clone()?;
        let mut whole: Option<Range<usize>> = None;
        for (r, _) in words.runs_in(0..words.len()).filter(|(_, l)| l.link.as_ref() == Some(&to)) {
            whole = match whole {
                Some(w) if w.end == r.start => Some(w.start..r.end),
                Some(w) if w.start <= at && at <= w.end => Some(w),
                _ => Some(r),
            };
        }
        Some((to, whole?))
    }

    /// Makes what is selected a link, or the link the caret is in another one. An address on its own is written out.
    pub fn link_to(&mut self, to: Option<Arc<str>>, cx: &mut Context<Self>) {
        let head = self.editor.head();
        if self.editor.selection().is_caret() {
            if let Some((_, r)) = self.linked() {
                self.editor.select(Place { at: r.start, ..head }, Place { at: r.end, ..head });
            } else if let Some(to) = &to {
                let shown = to.trim_start_matches("https://").trim_start_matches("mailto:").to_owned();
                self.editor.insert(&shown);
                let end = self.editor.head();
                self.editor.select(Place { at: end.at - shown.len(), ..end }, end);
            }
        }
        self.editor.link(to);
        let end = self.editor.selection().ends().1;
        self.editor.go(end, false);
        self.changed(cx);
    }

    // What the window around it asks

    pub fn look(&self) -> Look {
        self.editor.look()
    }

    /// The figures in the cells that are selected, for their sum.
    pub fn figures(&self) -> Option<Vec<f64>> {
        let Extent::Cells { block, columns, rows } = self.editor.extent() else { return None };
        let t = self.editor.blocks()[block].as_table()?;
        let found: Vec<f64> = rows.flat_map(|r| columns.clone().map(move |c| (r, c))).filter_map(|(r, c)| figure(t.rows[r][c].text())).collect();
        (found.len() > 1).then_some(found)
    }

    pub fn selected(&self) -> usize {
        self.editor.copy().iter().map(|b| (0..b.slots()).map(|s| crate::words::length(b.words(s).text())).sum::<usize>()).sum()
    }

    /// What the document is called: its first title, or else its first words.
    pub fn name(&self) -> Option<String> {
        let first = self.editor.blocks().iter().filter_map(|b| b.as_para()).find(|p| !p.words.text().trim().is_empty())?;
        let text = first.words.text().trim();
        Some(if text.chars().count() > 28 { text.chars().take(27).chain(['…']).collect() } else { text.to_owned() })
    }

    // Between the bytes of the text and the units input methods count in

    fn units(&self, range: &Range<usize>) -> Range<usize> {
        let text = self.editor.words().text();
        let start = text[..range.start].encode_utf16().count();
        start..start + text[range.clone()].encode_utf16().count()
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        let text = self.editor.words().text();
        bytes_of(text, range.start)..bytes_of(text, range.end.max(range.start))
    }

    /// The person is typing: what is not the words steps back, and a word after a rest is a step of its own.
    fn typing(&mut self) {
        if self.typed.elapsed() > Duration::from_millis(1600) {
            self.editor.pause();
        }
        self.quiet.to = 1.;
    }
}

pub fn bytes_of(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    for (i, c) in text.char_indices() {
        if seen >= unit {
            return i;
        }
        seen += c.len_utf16();
    }
    text.len()
}

/// An address a link can lead to, if a text is one. Only to the web and to mail: nothing a document says can start anything else.
pub fn address(text: &str) -> Option<Arc<str>> {
    let t = text.trim();
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let low = t.to_lowercase();
    if ["https://", "http://", "mailto:"].iter().any(|s| low.starts_with(s) && t.len() > s.len()) {
        return Some(t.into());
    }
    let host = low.split(['/', '?', '#']).next().unwrap_or_default();
    let named = host.rsplit_once('.').is_some_and(|(a, b)| !a.is_empty() && b.len() >= 2 && b.chars().all(char::is_alphabetic));
    if !named || low.contains(':') {
        return None;
    }
    Some(if host.contains('@') { format!("mailto:{t}") } else { format!("https://{t}") }.into())
}

/// A cell's text as a figure, if it is one: "1,200", "NT$ 35", "12%".
fn figure(text: &str) -> Option<f64> {
    let t: String = text.chars().filter(|c| !c.is_whitespace() && !",$€£¥NT".contains(*c)).collect();
    let (t, part) = t.strip_suffix('%').map_or((t.as_str(), 1.), |t| (t, 1.));
    t.replace(['−', '–'], "-").parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| x * part)
}

fn plain(blocks: &[Block]) -> String {
    let lines = blocks.iter().map(|b| match b {
        Block::Table(t) => t.rows.iter().map(|r| r.iter().map(|c| c.text()).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n"),
        b => b.words(0).text().to_owned(),
    });
    lines.collect::<Vec<_>>().join("\n")
}

impl EntityInputHandler for Writer {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let bytes = self.bytes(&range);
        adjusted.replace(self.units(&bytes));
        Some(self.editor.words().text()[bytes].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let s = self.editor.selection();
        // An input method knows only the words the caret is in.
        let (a, b) = if s.anchor.same_words(s.head) { s.ends() } else { (s.head, s.head) };
        Some(UTF16Selection { range: self.units(&(a.at..b.at)), reversed: s.head < s.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor.making().map(|r| self.units(&r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        self.changed(cx);
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.typing();
        // What an input method came to is a step of its own.
        let made = self.editor.making().is_some();
        if made {
            self.editor.unmake();
            self.editor.pause();
        } else if let Some(r) = range {
            let r = self.bytes(&r);
            let head = self.editor.head();
            self.editor.select(Place { at: r.start, ..head }, Place { at: r.end, ..head });
        }
        if !text.is_empty() {
            self.editor.insert(text);
            if made {
                self.editor.pause();
            }
        } else if !self.editor.selection().is_caret() {
            self.editor.erase(false, Reach::Letter);
        }
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.typing();
        if self.editor.making().is_none()
            && let Some(r) = range
        {
            let r = self.bytes(&r);
            let head = self.editor.head();
            self.editor.select(Place { at: r.start, ..head }, Place { at: r.end, ..head });
        }
        let caret = selected.map_or(text.len(), |s| bytes_of(text, s.end));
        self.editor.make(text, caret);
        self.changed(cx);
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let r = self.bytes(&range);
        self.sheet.sync(&self.editor, self.frame.width, self.frame.left >= MARGIN + 8.);
        let head = self.editor.head();
        self.sheet.lay(head.block, window);
        let a = self.sheet.caret(Place { at: r.start, ..head }, false)?;
        let b = self.sheet.caret(Place { at: r.end, ..head }, true)?;
        let w = if (a.y - b.y).abs() < 1. { (b.x - a.x).max(1.) } else { 1. };
        // A little lower than the letters, so that the candidates do not touch them.
        Some(self.at().area(Area { h: a.h + 5., w, ..a }))
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let (x, y) = self.inside(p);
        let (place, _) = self.sheet.place_at(x, y, window);
        place.same_words(self.editor.head()).then(|| self.units(&(place.at..place.at)).start)
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        let r = self.bytes(&range);
        let head = self.editor.head();
        self.editor.select(Place { at: r.start, ..head }, Place { at: r.end, ..head });
        self.moved(cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.editor.words().text().encode_utf16().count())
    }
}

impl Render for Writer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("writer")
            .key_context("Writer")
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(Self::go))
            .on_action(cx.listener(Self::act))
            .on_drop(cx.listener(|w, p: &gpui::ExternalPaths, window, cx| {
                let (x, y) = w.inside(window.mouse_position());
                let (place, _) = w.sheet.place_at(x, y, window);
                w.editor.go(place, false);
                w.put_files(p.paths(), cx);
            }))
            .child(Paper { writer: cx.entity() })
    }
}
