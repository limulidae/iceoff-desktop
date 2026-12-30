//! The window of a presentation: one bar, all pages at the left, and the one that is worked on.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Hsla, IntoElement, ParentElement, PathPromptOptions,
    Pixels, Point, Render, SharedString, Stateful, Styled, Subscription, Task, Window, WindowBounds, anchored, canvas, deferred, div, prelude::*, px,
    svg,
};
use iceoff_doc::Trait;
use iceoff_slides::{Affine, Align, Anchor, Body, Colour, Come, Deck, Form, Mod, Slot, Spot, Toward, What};

use super::keep::{self, Keep};
use super::notes::Notes;
use super::scene::Target;
use super::sheet::Sheet;
use super::show::{Over, Present, Show};
use super::stage::{Act, Points, Stage, Told};
use super::strip::{self, Strip};
use super::typing::{Typing, has};
use crate::bar::{button, framed, hint, is_night, pressable};
use crate::canvas::{Canvas, hsla};
use crate::field::{Field, Said};
use crate::frame::{self, below};
use crate::look::{Light, face};
use crate::renew::{self, Stage as Newer};
use crate::shelf::{self, CloseWindow, Left, ShowFile};
use crate::words::{self, keys};
use crate::writer::Do;

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Aligned,
    Document,
    /// The look of all pages.
    Dress,
    Edge,
    Fill,
    Ink,
    /// For what the other button was pressed on.
    Things,
    More,
    Points,
    /// How it is shown.
    Present,
    Renew,
    Shape,
    Size,
}

/// Where some words were found.
type Found = (usize, Target, std::ops::Range<Spot>);

pub struct Podium {
    stage: Entity<Stage>,
    notes: Entity<Notes>,
    keep: Arc<Mutex<Keep>>,
    path: Option<PathBuf>,
    before: Option<PathBuf>,
    open: Option<(Open, Point<Pixels>)>,
    finding: Option<Entity<Field>>,
    found: (Vec<Found>, usize),
    sorry: Option<SharedString>,
    saving: Option<Task<()>>,
    unsaved: bool,
    warned: bool,
    place: Option<WindowBounds>,
    pressed: Option<Point<Pixels>>,
    rest: FocusHandle,
    leaving: Option<Task<()>>,
    chosen: bool,
    showing: Option<(Show, Subscription)>,
    pub sheaf: Option<super::print::Sheaf>,
    pub printing: Option<Task<()>>,
    /// The file that was just made of it.
    made: Option<PathBuf>,
    _heard: Vec<Subscription>,
}

/// Forms that are offered, the ones most needed first.
const FORMS: [&str; 15] = [
    "rect",
    "roundRect",
    "ellipse",
    "line",
    "straightConnector1",
    "triangle",
    "diamond",
    "hexagon",
    "homePlate",
    "chevron",
    "rightArrow",
    "leftRightArrow",
    "wedgeRoundRectCallout",
    "star5",
    "rightBrace",
];

impl Podium {
    pub fn new(keep: Keep, deck: Deck, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let light = if is_night(window) { Light::night() } else { Light::day() };
        let stage = cx.new(|cx| Stage::new(deck, light, cx));
        window.focus(&stage.read(cx).focus.clone(), cx);
        let heard = vec![
            cx.observe(&stage, |_, _, cx| cx.notify()),
            cx.observe_in(&renew::the(cx), window, |d, r, window, cx| {
                if let (Newer::Failed(_), Some(at)) = (&r.read(cx).stage, d.pressed) {
                    d.pressed = None;
                    d.open = Some((Open::Renew, at));
                }
                if r.read(cx).is_still() {
                    d.open = None;
                    window.focus(&d.rest, cx);
                } else if d.rest.is_focused(window) {
                    window.focus(&d.stage.focus_handle(cx), cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&stage, window, |d, _, told: &Told, window, cx| match told {
                Told::Changed => d.save_soon(window, cx),
                Told::Say(what) => d.say(what.clone(), cx),
                Told::Menu(at) => {
                    d.open = Some((Open::Things, *at));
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
        let path = keep.path().map(Path::to_owned);
        Self {
            _heard: heard,
            before: None,
            chosen: false,
            finding: None,
            found: (vec![], 0),
            keep: Arc::new(Mutex::new(keep)),
            leaving: None,
            made: None,
            notes: cx.new(|cx| Notes::new(stage.clone(), window, cx)),
            open: None,
            path,
            place: None,
            pressed: None,
            printing: None,
            rest: cx.focus_handle(),
            saving: None,
            sheaf: None,
            showing: None,
            sorry: None,
            stage,
            unsaved: false,
            warned: false,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn stage(&self) -> &Entity<Stage> {
        &self.stage
    }

    pub fn close_menu(&mut self) {
        self.open = None;
    }

    pub fn name(&self, cx: &App) -> String {
        let now = keep::title(&self.stage.read(cx).deck);
        match self.path.as_deref().and_then(Path::file_stem) {
            Some(s) => s.to_string_lossy().into_owned(),
            None if now.is_empty() => words::untitled_deck().to_owned(),
            None => now,
        }
    }

    // Keeping

    fn save_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.unsaved = true;
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let mut wait = 700;
            loop {
                cx.background_executor().timer(Duration::from_millis(wait)).await;
                // A large one takes a while to write, and nobody should have to wait for it.
                let job = this.update(cx, |d, cx| (d.keep.clone(), d.stage.read(cx).deck.clone(), d.stage.read(cx).version));
                let Ok((keep, deck, version)) = job else { return };
                let done = cx.background_spawn(async move { keep.lock().unwrap_or_else(PoisonError::into_inner).write(&deck) }).await;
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
            (keep.path().map(Path::to_owned), keep.before().map(Path::to_owned))
        };
        let first = self.before.is_none() && before.is_some();
        self.before = before;
        if path != self.path {
            self.path = path;
            cx.defer(|cx| shelf::remember(cx));
        }
        cx.notify();
        match done {
            Ok(()) => {
                if version == self.stage.read(cx).version {
                    (self.unsaved, self.warned) = (false, false);
                }
                if first {
                    self.say(words::deck_kept(), cx);
                }
                false
            }
            Err(e) => {
                eprintln!("iceoff: not written: {e:#}");
                self.say(if self.path.is_some() { words::excel_is_open() } else { words::not_saved() }, cx);
                true
            }
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        self.stage.update(cx, |s, cx| s.settle(cx));
        if !self.unsaved {
            return;
        }
        self.saving = None;
        let (deck, version) = (self.stage.read(cx).deck.clone(), self.stage.read(cx).version);
        let done = self.keep.lock().unwrap_or_else(PoisonError::into_inner).write(&deck);
        self.wrote(done, version, cx);
    }

    /// Whether everything is written, so that the window may go. If not, the person is told why it stays, or under what other name it is kept.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.save(cx);
        if !self.unsaved || self.warned {
            return true;
        }
        let (deck, version) = (self.stage.read(cx).deck.clone(), self.stage.read(cx).version);
        let aside = self.keep.lock().unwrap_or_else(PoisonError::into_inner).aside(&deck);
        if aside.is_ok() {
            self.wrote(Ok(()), version, cx);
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
        self.path.is_none() && !self.unsaved && !self.stage.read(cx).can_undo()
    }

    pub fn left(&self, cx: &App) -> Option<Left> {
        let b = self.place?.get_bounds();
        let window = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
        Some(Left { path: self.path.clone()?, row: (self.stage.read(cx).page, 0.), window, ..Left::default() })
    }

    /// Asks what is to be made of something, which the person has chosen already.
    pub fn make_from(&mut self, from: super::Matters, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.update(cx, |s, cx| {
            s.ask(window, cx);
            s.made_from(Some(from), cx);
        });
    }

    /// Goes back to the page it was left at.
    pub fn resume(&mut self, page: usize, cx: &mut Context<Self>) {
        self.stage.update(cx, |s, cx| s.open(page, cx));
    }

    // What the window itself does

    fn set_light(&mut self, light: Light, cx: &mut Context<Self>) {
        self.stage.update(cx, |s, cx| {
            s.light = light;
            cx.notify();
        });
        if let Some(f) = &self.finding {
            f.update(cx, |f, _| f.light = light);
        }
        if let Some(sheaf) = &self.sheaf {
            sheaf.lit(light, cx);
        }
        cx.notify();
    }

    pub fn say(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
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
            Do::Zoom(_) => self.stage.update(cx, |s, cx| s.act(what, window, cx)),
            _ => {}
        }
        cx.notify();
    }

    fn act(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.stage.update(cx, |s, cx| {
            window.focus(&s.focus.clone(), cx);
            s.act(what, window, cx);
        });
        cx.notify();
    }

    fn does(&mut self, what: &Act, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.stage.update(cx, |s, cx| {
            window.focus(&s.focus.clone(), cx);
            s.does(what, window, cx);
        });
        cx.notify();
    }

    fn with(&self, what: Act, cx: &Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |d, _, window, cx| d.does(&what, window, cx))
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

    fn ask_picture(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        let asked = cx.prompt_for_paths(PathPromptOptions { directories: false, files: true, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let files: Vec<Vec<u8>> = paths.iter().filter_map(|p| std::fs::read(p).ok()).collect();
            let _ = this.update(cx, |d, cx| d.stage.update(cx, |s, cx| files.iter().for_each(|f| s.put_picture(f, cx))));
        })
        .detach();
    }

    /// Says that a file was made, and how to get to it.
    pub fn tell(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.sorry = None;
        self.made = Some(path);
        self.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(15)).await;
            let _ = this.update(cx, |d, cx| {
                d.made = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn made(&self, light: Light, cx: &mut Context<Self>) -> Option<Div> {
        let this = cx.weak_entity();
        let card = crate::press::made(self.made.as_deref()?, 0, light, move |_, cx| {
            let _ = this.update(cx, |d, cx| {
                d.made = None;
                cx.notify();
            });
        });
        Some(div().absolute().bottom(px(62.)).left_0().right_0().flex().justify_center().child(card))
    }

    // Showing

    fn present(&mut self, how: &Present, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.stage.update(cx, |s, cx| s.leave_words(cx));
        let s = self.stage.read(cx);
        if s.deck.pages.is_empty() || self.showing.is_some() {
            return;
        }
        let page = if *how == Present::All { 0 } else { s.page };
        let show = Show::start(s.deck.clone(), page, self.name(cx), *how == Present::Inside, window, cx);
        let heard = cx.subscribe_in(&show.play, window, |d, _, over: &Over, window, cx| {
            d.showing = None;
            d.stage.update(cx, |s, cx| s.open(over.0, cx));
            window.activate_window();
            window.focus(&d.stage.focus_handle(cx), cx);
            cx.notify();
        });
        self.showing = Some((show, heard));
        cx.notify();
    }

    // Finding

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &self.finding {
            f.update(cx, |f, cx| f.select_all(cx));
            return window.focus(&f.focus_handle(cx), cx);
        }
        let light = self.stage.read(cx).light;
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

    fn look_for(&mut self, text: &str, cx: &mut Context<Self>) {
        let s = self.stage.read(cx);
        let now = s.page;
        let all = found(&s.deck, text.trim());
        let first = all.iter().position(|f| f.0 >= now).unwrap_or(0);
        self.found = (all, first);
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
        if let Some((page, target, range)) = self.found.0.get(self.found.1).cloned() {
            self.stage.update(cx, |s, cx| {
                if s.page != page {
                    s.open(page, cx);
                }
                s.picked.clear();
                let mut t = Typing::at(target, range.end);
                t.anchor = range.start;
                s.typing = Some(t);
                cx.notify();
            });
        }
        cx.notify();
    }

    fn stop_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = None;
        self.found = (vec![], 0);
        window.focus(&self.stage.focus_handle(cx), cx);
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
        Some(div().absolute().top(px(10.)).right(px(24.)).child(frame::card(row, light)).into_any_element())
    }

    // The bar

    /// A button that opens something.
    fn opener(&self, icon: &'static str, tip: &str, what: Open, light: Light, cx: &Context<Self>) -> Stateful<Div> {
        let is_open = self.open.is_some_and(|o| o.0 == what);
        button(icon, if is_open { String::new() } else { tip.to_owned() }, is_open, light)
            .on_click(cx.listener(move |d, e: &ClickEvent, _, cx| d.opens(what, below(e.position()), cx)))
    }

    /// The tools, in the order they stand in, each with how soon it goes where there is no room.
    fn tools(&self, light: Light, cx: &Context<Self>) -> Vec<(u8, f32, AnyElement)> {
        let s = self.stage.read(cx);
        let look = s.look();
        let has_words = look.is_some();
        let look = look.unwrap_or_default();
        let has_shape = s.typing.is_some() || !s.picked.is_empty();
        let set = s.set().unwrap_or_default();
        let gap = || div().w(px(1.)).h(px(18.)).mx(px(5.)).flex_none().bg(light.line).into_any_element();
        // One that has nothing to work on can't be pressed.
        let only = |can: bool, b: Stateful<Div>| {
            div().relative().when(!can, |d| d.opacity(0.35)).child(b).when(!can, |d| d.child(div().absolute().inset_0().occlude())).into_any_element()
        };
        let does = |icon, tip: String, what: Act| button(icon, tip, false, light).on_click(self.with(what, cx));
        let turn = |icon, name: &str, key: String, t: Trait| {
            let b = button(icon, format!("{name}  {key}"), has(&look, t), light);
            only(has_words, b.on_click(cx.listener(move |d, _, window, cx| d.act(&Do::Turn(t), window, cx))))
        };
        let size = look.size.map_or(String::new(), |s| format!("{}", (s * 10.).round() / 10.));
        let size = pressable("size", self.open.is_some_and(|o| o.0 == Open::Size), light)
            .h(px(32.))
            .w(px(56.))
            .pl(px(9.))
            .pr(px(3.))
            .text_size(px(13.5))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(size))
            .child(svg().path("down").size(px(16.)).flex_none().text_color(light.faint))
            .on_click(cx.listener(move |d, e: &ClickEvent, _, cx| d.opens(Open::Size, below(e.position()), cx)));
        let across = match set.align {
            Some(Align::Middle) => "middle",
            Some(Align::Right) => "right",
            _ => "left",
        };
        let picture = button("picture", words::a_picture().to_owned(), false, light).on_click(cx.listener(|d, _, _, cx| d.ask_picture(cx)));
        let mut all = vec![(0, 32., only(true, does("slide-add", format!("{}  {}", words::new_page(), keys("⌘M", "Ctrl+M")), Act::NewPage)))];
        if s.can_dress() {
            all.push((1, 32., only(true, self.opener("palette", words::slides_look(), Open::Dress, light, cx))));
        }
        all.extend([
            (0, 11., gap()),
            (
                0,
                32.,
                only(
                    true,
                    button("drop", format!("{}  {}", words::ask_the_ai(), keys("⌘J", "Ctrl+J")), s.asking.is_some(), light)
                        .on_click(cx.listener(|d, _, window, cx| d.act(&Do::Ask, window, cx))),
                ),
            ),
            (0, 11., gap()),
            (0, 32., only(true, does("words-box", words::words_box().to_owned(), Act::PutWords))),
            (0, 32., only(true, self.opener("shape", words::a_shape(), Open::Shape, light, cx))),
            (0, 32., only(true, picture)),
            (2, 32., only(true, does("table", words::table().to_owned(), Act::PutTable))),
            (1, 11., gap()),
            (1, 56., only(has_words, size)),
            (1, 32., turn("bold", words::bold(), keys("⌘B", "Ctrl+B"), Trait::Bold)),
            (4, 32., turn("italic", words::italic(), keys("⌘I", "Ctrl+I"), Trait::Italic)),
            (5, 32., turn("underline", words::underline(), keys("⌘U", "Ctrl+U"), Trait::Underline)),
            (2, 32., only(has_words, self.opener("ink", words::ink(), Open::Ink, light, cx))),
            (3, 32., only(has_words, self.opener(across, words::aligned(), Open::Aligned, light, cx))),
            (3, 32., only(has_words, self.opener("bullet", words::points(), Open::Points, light, cx))),
            (3, 11., gap()),
            (2, 32., only(has_shape, self.opener("fill", words::fill(), Open::Fill, light, cx))),
            (4, 32., only(has_shape, self.opener("stroke", words::stroke(), Open::Edge, light, cx))),
        ]);
        all
    }

    /// The tools there is room for, and the others for a card of their own.
    fn sorted(&self, room: f32, light: Light, cx: &Context<Self>) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let all = self.tools(light, cx);
        let wide = |last: u8| all.iter().filter(|t| t.0 <= last).map(|t| t.1 + 1.).sum::<f32>();
        let last = (0..=5).rev().find(|l| wide(*l) + if *l < 5 { 33. } else { 0. } <= room).unwrap_or(0);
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

    /// The room for the tools, and how long the name may be.
    fn room(&self, cx: &App) -> (f32, f32) {
        let wide = self.place.map_or(1240., |p| f32::from(p.get_bounds().size.width));
        let mac = cfg!(target_os = "macos");
        let newer = !matches!(renew::the(cx).read(cx).stage, Newer::Quiet);
        let room = wide - 4. * 33. - 110. - if mac { 10. } else { 140. } - if newer { 130. } else { 0. } - 60. - if mac { 78. } else { 8. };
        let named = (room - if self.stage.read(cx).can_dress() { 688. } else { 655. }).clamp(72., 260.);
        (room - named, named)
    }

    fn bar(&self, window: &Window, light: Light, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let s = self.stage.read(cx);
        let (undo, redo) = (s.can_undo(), s.can_redo());
        let mine = frame::has_controls(window);
        let (room, named) = self.room(cx);
        let newer = frame::newer(self.open.is_some_and(|o| o.0 == Open::Renew), light, cx)
            .map(|p| p.on_click(cx.listener(|d, e: &ClickEvent, _, cx| d.opens(Open::Renew, below(e.position()), cx))));
        let (tools, others) = self.sorted(room, light, cx);
        let does = |icon: &'static str, tip: &str, key: String, what: Do, can: bool| {
            let b = button(icon, format!("{tip}  {key}"), false, light).on_click(cx.listener(move |d, _, window, cx| d.act(&what, window, cx)));
            div().when(!can, |d| d.opacity(0.35)).child(b)
        };
        let half = |id: &'static str| {
            let keeps = |_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
                window.prevent_default();
                cx.stop_propagation();
            };
            div()
                .id(id)
                .flex()
                .items_center()
                .h_full()
                .cursor_pointer()
                .hover(|d| d.bg(gpui::white().opacity(0.14)))
                .active(|d| d.opacity(0.7))
                .on_mouse_down(gpui::MouseButton::Left, keeps)
        };
        frame::bar(window, light)
            .child(
                pressable("document", self.open.is_some_and(|o| o.0 == Open::Document), light)
                    .h(px(32.))
                    .max_w(px(named + 50.))
                    .pl(px(6.))
                    .pr(px(4.))
                    .gap(px(5.))
                    .child(svg().path("slides").size(px(20.)).flex_none().text_color(light.ink.opacity(0.85)))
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
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .h(px(32.))
                            .mr(px(8.))
                            .rounded(px(7.))
                            .overflow_hidden()
                            .bg(light.accent)
                            .text_color(gpui::white())
                            .child(
                                half("present")
                                    .pl(px(8.))
                                    .pr(px(8.))
                                    .gap(px(5.))
                                    .tooltip(hint(format!("{}  {}", words::show_here(), keys("⌘↩", "Shift+F5")), light))
                                    .child(svg().path("play").size(px(18.)).flex_none().text_color(gpui::white()))
                                    .child(words::show())
                                    .on_click(cx.listener(|d, _, window, cx| d.present(&Present::Here, window, cx))),
                            )
                            .child(div().w(px(1.)).h(px(18.)).bg(gpui::white().opacity(0.3)))
                            .child(
                                half("present-how")
                                    .px(px(4.))
                                    .child(svg().path("down").size(px(16.)).flex_none().text_color(gpui::white()))
                                    .on_click(cx.listener(|d, e: &ClickEvent, _, cx| d.opens(Open::Present, below(e.position()), cx))),
                            ),
                    )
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
                            let night = d.stage.read(cx).light.night;
                            d.set_light(if night { Light::day() } else { Light::night() }, cx);
                        })),
                    )
                    .when(mine, |d| d.child(frame::controls(light))),
            )
    }

    // What buttons open

    fn row(&self, id: &'static str, name: &str, key: String, light: Light) -> Stateful<Div> {
        pressable(id, false, light)
            .w_full()
            .h(px(32.))
            .px(px(10.))
            .gap(px(24.))
            .child(div().flex_1().child(name.to_owned()))
            .child(div().text_size(px(12.)).text_color(light.faint).child(key))
    }

    fn things_menu(&self, light: Light, cx: &Context<Self>) -> Div {
        let s = self.stage.read(cx);
        let line = || div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line);
        let does = |id: &'static str, name: &str, key: String, what: Do| {
            self.row(id, name, key, light).on_click(cx.listener(move |d, _, window, cx| d.act(&what, window, cx)))
        };
        let act = |id: &'static str, name: &str, key: String, what: Act| self.row(id, name, key, light).on_click(self.with(what, cx));
        let mut list = div().p(px(5.)).w(px(236.));
        let on_page = s.on_strip || s.picked.is_empty() && s.typing.is_none();
        if on_page {
            let hidden = s.now().is_some_and(|p| p.hidden);
            return list
                .child(act("new-page", words::new_page(), keys("⌘M", "Ctrl+M"), Act::NewPage))
                .child(act("again", words::twice(), keys("⌘D", "Ctrl+D"), Act::Again))
                .child(line())
                .child(does("cut", words::cut(), keys("⌘X", "Ctrl+X"), Do::Cut))
                .child(does("copy", words::copy(), keys("⌘C", "Ctrl+C"), Do::Copy))
                .child(does("paste", words::paste(), keys("⌘V", "Ctrl+V"), Do::Paste))
                .child(line())
                .child(act("hide", if hidden { words::show_page() } else { words::hide_page() }, String::new(), Act::HidePage))
                .child(self.row("remove", words::remove_page(), String::new(), light).on_click(cx.listener(|d, _, window, cx| {
                    d.stage.update(cx, |s, _| s.on_strip = true);
                    d.act(&Do::Erase { forward: true, word: false }, window, cx);
                })));
        }
        list = list
            .child(does("cut", words::cut(), keys("⌘X", "Ctrl+X"), Do::Cut))
            .child(does("copy", words::copy(), keys("⌘C", "Ctrl+C"), Do::Copy))
            .child(does("paste", words::paste(), keys("⌘V", "Ctrl+V"), Do::Paste))
            .child(line());
        if s.is_table() && s.typing.is_some() {
            return list
                .child(act("add-row", words::add_row(), String::new(), Act::AddRow))
                .child(act("add-column", words::add_column(), String::new(), Act::AddColumn))
                .child(act("remove-row", words::remove_row(), String::new(), Act::RemoveRow))
                .child(act("remove-column", words::remove_column(), String::new(), Act::RemoveColumn));
        }
        let is_group = s.one().is_some_and(|t| matches!(t.what, What::Group(..)));
        list.child(act("again", words::twice(), keys("⌘D", "Ctrl+D"), Act::Again))
            .child(act("front", words::to_front(), keys("⌘]", "Ctrl+]"), Act::Front(true)))
            .child(act("back", words::to_back(), keys("⌘[", "Ctrl+["), Act::Front(false)))
            .when(s.picked.len() > 1, |d| d.child(act("group", words::group(), keys("⌘G", "Ctrl+G"), Act::Group)))
            .when(is_group, |d| d.child(act("ungroup", words::ungroup(), keys("⇧⌘G", "Ctrl+Shift+G"), Act::Ungroup)))
            .child(line())
            .child(self.row("remove", words::remove(), String::new(), light).on_click(cx.listener(|d, _, window, cx| {
                d.stage.update(cx, |s, cx| s.leave_words(cx));
                d.act(&Do::Erase { forward: true, word: false }, window, cx);
            })))
    }

    /// The colours of the presentation, each with some lighter and darker ones of it.
    fn colours(&self, what: Open, light: Light, cx: &Context<Self>) -> Div {
        let s = self.stage.read(cx);
        let palette = s.now().map_or_else(iceoff_slides::Palette::default, |p| s.deck.palette(p));
        const SLOTS: [Slot; 10] = [
            Slot::Ground,
            Slot::Text,
            Slot::Ground2,
            Slot::Text2,
            Slot::Accent(0),
            Slot::Accent(1),
            Slot::Accent(2),
            Slot::Accent(3),
            Slot::Accent(4),
            Slot::Accent(5),
        ];
        let shades = |s: Slot| -> [Vec<(Mod, f32)>; 5] {
            let lighter = |a: f32| vec![(Mod::LumMod, 1. - a), (Mod::LumOff, a)];
            let darker = |a: f32| vec![(Mod::LumMod, 1. - a)];
            let base = palette.get(s).light();
            if base > 0.75 {
                [vec![], darker(0.05), darker(0.15), darker(0.35), darker(0.5)]
            } else if base < 0.03 {
                [vec![], lighter(0.5), lighter(0.35), lighter(0.25), lighter(0.15)]
            } else {
                [vec![], lighter(0.8), lighter(0.6), lighter(0.4), darker(0.25)]
            }
        };
        let make = |c: Colour| match what {
            Open::Ink => Act::Ink(c),
            Open::Edge => Act::Edge(Some(c)),
            _ => Act::Fill(Some(c)),
        };
        let mut all = div().flex().gap(px(4.));
        for (i, slot) in SLOTS.into_iter().enumerate() {
            let mut column = div().flex().flex_col().gap(px(3.));
            for (k, mods) in shades(slot).into_iter().enumerate() {
                let c = Colour { mods, ..slot.into() };
                let seen: Hsla = hsla(c.ink(&palette));
                column = column.child(
                    pressable("colour", false, light)
                        .id(("colour", i * 10 + k))
                        .size(px(24.))
                        .rounded(px(6.))
                        .bg(seen)
                        .border_1()
                        .border_color(light.ink.opacity(0.14))
                        .when(k == 0, |d| d.mb(px(4.)))
                        .on_click(self.with(make(c), cx)),
                );
            }
            all = all.child(column);
        }
        let card = div().p(px(11.)).flex().flex_col().gap(px(8.)).child(all);
        let none = |id: &'static str, act: Act| {
            pressable(id, false, light)
                .h(px(28.))
                .px(px(9.))
                .text_size(px(13.))
                .text_color(light.soft)
                .child(words::no_fill())
                .on_click(self.with(act, cx))
        };
        match what {
            Open::Fill => card.child(div().flex().child(none("no-fill", Act::Fill(None)))),
            Open::Edge => {
                let thick = |i: usize, w: f32| {
                    pressable("thick", false, light)
                        .id(("thick", i))
                        .w(px(40.))
                        .h(px(28.))
                        .justify_center()
                        .child(div().w(px(24.)).h(px(w)).rounded(px(w / 2.)).bg(light.ink))
                        .on_click(self.with(Act::Thick(w), cx))
                };
                let all = [0.75, 1.5, 3., 4.5, 6.].into_iter().enumerate().map(|(i, w)| thick(i, w));
                card.child(div().flex().items_center().child(none("no-edge", Act::Edge(None))).children(all))
            }
            _ => card,
        }
    }

    fn shapes(&self, light: Light, cx: &Context<Self>) -> Div {
        let one = |i: usize, name: &'static str| {
            let drawing = canvas(
                |_, _, _| {},
                move |b, (), window, _| {
                    let form = Form::named(name);
                    let is_line = form.is_line();
                    let (w, h) = if is_line { (20., 14.) } else { (24., 18.) };
                    let at = Affine::moved(f32::from(b.center().x) - w / 2., f32::from(b.center().y) - h / 2.);
                    for p in form.draw(w, h).parts.into_iter().filter(|p| !p.bare) {
                        let steps = at.steps(&p.steps);
                        window.path(&steps, Some(px(1.5)), light.ink.opacity(0.82));
                    }
                    if name == "straightConnector1" {
                        let (x, y) = at.at(w, h);
                        let tip =
                            [iceoff_slides::Step::Go(x - 1., y - 7.), iceoff_slides::Step::Line(x, y), iceoff_slides::Step::Line(x - 7., y - 1.)];
                        window.path(&tip, Some(px(1.5)), light.ink.opacity(0.82));
                    }
                },
            );
            pressable("form", false, light).id(("form", i)).size(px(42.)).child(drawing.size_full()).on_click(self.with(Act::PutShape(name), cx))
        };
        div().p(px(7.)).w(px(5. * 42. + 16.)).flex().flex_wrap().children(FORMS.into_iter().enumerate().map(|(i, n)| one(i, n)))
    }

    /// The page that is seen, in every look it could have. The card stays, so that one can be tried after the other.
    fn dresses(&self, light: Light, window: &Window, cx: &Context<Self>) -> Div {
        const WIDE: f32 = 164.;
        let s = self.stage.read(cx);
        let now = s.dress_now();
        let high = (WIDE * s.deck.size.1 / s.deck.size.0.max(1.)).round();
        let all = s.dresses(window);
        let one = |i: usize| {
            let (all, stage) = (all.clone(), self.stage.clone());
            let drawing = canvas(
                |_, _, _| {},
                move |b, (), window, cx| {
                    let s = stage.read(cx);
                    let (deck, page) = &all[i];
                    let k = f32::from(b.size.width) / deck.size.0.max(1.);
                    let to = Affine::scaled(k, k).then(Affine::moved(b.origin.x.into(), b.origin.y.into()));
                    window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |window| {
                        super::leaf::brush(&s.easel, deck, page, s.page, window.scale_factor()).page(deck, page, to, window);
                    });
                },
            );
            let ring = if now == Some(i) { light.accent } else { gpui::transparent_black() };
            div()
                .id(("dress", i))
                .p(px(3.))
                .rounded(px(7.))
                .border_2()
                .border_color(ring)
                .cursor_pointer()
                .when(now != Some(i), |d| d.hover(|d| d.border_color(light.accent.opacity(0.4))))
                .child(div().border_1().border_color(light.line).child(drawing.w(px(WIDE)).h(px(high))))
                .on_click(cx.listener(move |d, _, window, cx| {
                    d.stage.update(cx, |s, cx| s.wear(i, window, cx));
                    cx.notify();
                }))
        };
        div().p(px(8.)).w(px(2. * (WIDE + 12.) + 20.)).flex().flex_wrap().gap(px(2.)).children((0..all.len()).map(one))
    }

    /// Everything about showing it: from where, and how pages and their points come.
    fn presents(&self, light: Light, cx: &Context<Self>) -> Div {
        let s = self.stage.read(cx);
        let line = || div().h(px(1.)).mx(px(9.)).my(px(6.)).bg(light.line);
        let row = |id: &'static str, icon: &'static str, name: &str, key: String, how: Present| {
            pressable(id, false, light)
                .w_full()
                .h(px(34.))
                .px(px(9.))
                .gap(px(9.))
                .child(svg().path(icon).size(px(20.)).flex_none().text_color(light.ink.opacity(0.82)))
                .child(div().flex_1().child(name.to_owned()))
                .child(div().text_size(px(12.)).text_color(light.faint).child(key))
                .on_click(cx.listener(move |d, _, window, cx| d.present(&how, window, cx)))
        };
        let head = |t: &str| div().px(px(10.)).pt(px(4.)).pb(px(5.)).text_size(px(12.)).text_color(light.faint).child(t.to_owned());
        let pill = |id: (&'static str, usize), name: &str, on: bool| {
            pressable("pill", on, light)
                .id(id)
                .h(px(30.))
                .px(px(11.))
                .border_1()
                .border_color(if on { light.accent } else { light.line })
                .when(on, |d| d.text_color(light.accent))
                .child(name.to_owned())
        };
        let mut card = div()
            .p(px(5.))
            .w(px(312.))
            .child(row("show-all", "play", words::show_all(), keys("F5", "F5"), Present::All))
            .child(row("show-here", "slides", words::show_here(), keys("⌘↩", "Shift+F5"), Present::Here))
            .child(row("show-inside", "notes", words::show_inside(), String::new(), Present::Inside));
        if let Some(now) = s.comes() {
            let ways = [
                (words::comes_cut(), Come::Cut),
                (words::comes_fade(), Come::Fade),
                (words::comes_push(), Come::Push(Toward::Left)),
                (words::comes_morph(), Come::Morph),
            ];
            let all = ways.into_iter().enumerate().map(|(i, (name, how))| {
                pill(("come", i), name, now == how).on_click(cx.listener(move |d, _, _, cx| d.stage.update(cx, |s, cx| s.come(how, cx))))
            });
            card = card.child(line()).child(head(words::comes_how())).child(div().px(px(8.)).pb(px(6.)).flex().flex_wrap().gap(px(5.)).children(all));
        }
        let steps = [(false, words::on_this_page()), (true, words::on_all_pages())];
        let steps: Vec<_> = steps.into_iter().filter_map(|(all, name)| Some((all, name, s.is_stepped(all)?))).collect();
        if !steps.is_empty() {
            let all = steps.into_iter().map(|(all, name, on)| {
                pill(("step", usize::from(all)), name, on)
                    .on_click(cx.listener(move |d, _, _, cx| d.stage.update(cx, |s, cx| s.step_points(all, !on, cx))))
            });
            card = card.child(line()).child(head(words::one_by_one())).child(div().px(px(8.)).pb(px(6.)).flex().gap(px(5.)).children(all));
        }
        card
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
        list = list
            .child(line())
            .child(one("print", "print", words::print_or_pdf(), keys("⌘P", "Ctrl+P")).on_click(cx.listener(|d, _, window, cx| d.print(window, cx))));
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
        let others = shelf::lately(self.path());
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

    fn menu(&self, light: Light, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, at) = self.open?;
        let inner = match open {
            Open::Things => self.things_menu(light, cx),
            Open::Document => self.documents(light, cx),
            Open::Dress => self.dresses(light, window, cx),
            Open::Ink | Open::Fill | Open::Edge => self.colours(open, light, cx),
            Open::Shape => self.shapes(light, cx),
            Open::More => {
                let (_, others) = self.sorted(self.room(cx).0, light, cx);
                div().p(px(5.)).max_w(px(300.)).flex().flex_wrap().items_center().gap(px(2.)).children(others)
            }
            Open::Size => {
                let now = self.stage.read(cx).look().and_then(|l| l.size).unwrap_or(0.);
                let sizes = [12., 14., 16., 18., 20., 24., 28., 32., 40., 48., 60., 80.];
                sizes.into_iter().enumerate().fold(div().p(px(5.)).w(px(84.)), |d, (i, n)| {
                    d.child(
                        self.row("one-size", &n.to_string(), String::new(), light)
                            .id(("one-size", i))
                            .h(px(30.))
                            .when((now - n).abs() < 0.05, |d| d.bg(light.on))
                            .on_click(self.with(Act::Size(n), cx)),
                    )
                })
            }
            Open::Aligned => {
                let s = self.stage.read(cx);
                let now = s.set().unwrap_or_default().align.unwrap_or_default();
                let down = s.body().or_else(|| s.one()?.body()).map(|b| b.room.anchor);
                let one = |icon, tip: &str, what: Act, on| button(icon, tip.to_owned(), on, light).on_click(self.with(what, cx));
                let row = || div().flex().gap(px(2.));
                div()
                    .p(px(5.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        row()
                            .child(one("left", words::left(), Act::Align(Align::Left), now == Align::Left))
                            .child(one("middle", words::middle(), Act::Align(Align::Middle), now == Align::Middle))
                            .child(one("right", words::right(), Act::Align(Align::Right), now == Align::Right)),
                    )
                    .child(
                        row()
                            .child(one("top", words::top(), Act::Anchor(Anchor::Top), down == Some(Anchor::Top)))
                            .child(one("centre", words::centre(), Act::Anchor(Anchor::Middle), down == Some(Anchor::Middle)))
                            .child(one("bottom", words::bottom(), Act::Anchor(Anchor::Bottom), down == Some(Anchor::Bottom))),
                    )
            }
            Open::Points => {
                let one = |id: &'static str, icon: &'static str, name: &str, kind: Points| {
                    pressable(id, false, light)
                        .w_full()
                        .h(px(33.))
                        .px(px(9.))
                        .gap(px(9.))
                        .child(svg().path(icon).size(px(20.)).flex_none().text_color(light.ink.opacity(0.82)))
                        .child(name.to_owned())
                        .on_click(self.with(Act::Points(kind), cx))
                };
                div()
                    .p(px(5.))
                    .w(px(180.))
                    .child(one("signs", "bullet", words::bullets(), Points::Signs))
                    .child(one("counted", "number", words::numbers(), Points::Numbers))
                    .child(one("no-points", "wrap", words::body(), Points::None))
            }
            Open::Present => self.presents(light, cx),
            Open::Renew => frame::renewal(
                light,
                cx.listener(|d, _, _, cx| {
                    d.pressed = d.open.take().map(|o| o.1);
                    renew::the(cx).update(cx, |r, cx| r.go(cx));
                }),
                cx,
            ),
        };
        let card = frame::card(inner, light).on_mouse_down_out(cx.listener(|d, _, _, cx| {
            d.open = None;
            cx.notify();
        }));
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(card)).with_priority(1).into_any_element())
    }
}

/// Every place in which some words stand, page by page.
fn found(deck: &Deck, text: &str) -> Vec<Found> {
    let wanted: String = text.to_lowercase();
    let mut made = vec![];
    if wanted.is_empty() {
        return made;
    }
    let mut look = |page: usize, target: Target, b: &Body| {
        for (i, p) in b.paras.iter().enumerate() {
            // Small letters may take more room than large ones: then only what is the same is found.
            let own = p.text.to_lowercase();
            let own = if own.len() == p.text.len() { own } else { p.text.clone() };
            for (at, w) in own.match_indices(&wanted) {
                made.push((page, target.clone(), Spot::new(i, at)..Spot::new(i, at + w.len())));
            }
        }
    };
    fn inside(t: &iceoff_slides::Thing, path: &[u32], page: usize, look: &mut dyn FnMut(usize, Target, &Body)) {
        let path = [path, &[t.id]].concat();
        match &t.what {
            What::Shape(s) => s.body.iter().for_each(|b| look(page, Target { cell: None, path: path.clone() }, b)),
            What::Table(table) => {
                for (i, r) in table.rows.iter().enumerate() {
                    for (k, c) in r.cells.iter().enumerate() {
                        look(page, Target { cell: Some((i, k)), path: path.clone() }, &c.body);
                    }
                }
            }
            What::Group(all, _) => all.iter().for_each(|t| inside(t, &path, page, look)),
            _ => {}
        }
    }
    for (i, p) in deck.pages.iter().enumerate() {
        p.things.iter().for_each(|t| inside(t, &[], i, &mut look));
    }
    made
}

impl Render for Podium {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = self.stage.read(cx).light;
        self.place = Some(window.window_bounds());
        self.stage.update(cx, |s, _| s.freshen(window));
        for old in self.stage.read(cx).easel.next() {
            let _ = window.drop_image(old);
        }
        let bar = self.bar(window, light, cx);
        let menu = self.menu(light, window, cx);
        let finder = self.finder(light, cx);
        let still = renew::the(cx).read(cx).is_still();
        window.set_window_edited(self.unsaved);
        let stage = self.stage.clone();
        let focus = stage.read(cx).focus.clone();
        let on = |s: &Entity<Stage>| s.clone();
        let (a, b, c) = (on(&stage), on(&stage), on(&stage));
        let body = div()
            .id("stage")
            .key_context("Stage")
            .track_focus(&focus)
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .flex()
            .on_action(move |g: &crate::writer::Go, window, cx| a.update(cx, |s, cx| s.go(g, window, cx)))
            .on_action(cx.listener(move |d, what: &Do, window, cx| match what {
                Do::Find => d.find(window, cx),
                _ => b.update(cx, |s, cx| s.act(what, window, cx)),
            }))
            .on_action(move |what: &Act, window, cx| c.update(cx, |s, cx| s.does(what, window, cx)))
            .child(
                div()
                    .w(px(strip::WIDE))
                    .h_full()
                    .flex_none()
                    .border_r_1()
                    .border_color(light.line)
                    .bg(light.note)
                    .child(Strip { stage: stage.clone() }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .relative()
                            .child(Sheet { stage: stage.clone() })
                            .children(super::askbar::worry(&stage, light, cx))
                            .children(super::askbar::line(&stage, light, cx)),
                    )
                    .child(self.notes.clone()),
            )
            .children(finder);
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
            .child(body)
            .on_action(cx.listener(Self::asked))
            .on_action(cx.listener(Self::show_file))
            .on_action(cx.listener(Self::present))
            .on_action(cx.listener(|d, _: &shelf::Print, window, cx| d.print(window, cx)))
            .on_action(cx.listener(|d, _: &shelf::MakePdf, window, cx| d.print(window, cx)))
            .on_action(cx.listener(Self::close_window))
            .children(menu)
            .children(self.sheaf(light, window, cx))
            .children(self.made(light, cx))
            .children(self.sorry.clone().map(|s| frame::toast(s, light).bottom(px(140.))))
            .children(still.then(|| frame::resting(&self.rest, light)));
        framed(inner, true, light, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_slides::{Fill, Look, Page, Para, Place, Room, Shape, Thing};

    #[test]
    fn words_are_found_on_all_pages_and_in_groups() {
        let shape = |text: &str| {
            let body = Body::new(vec![Para::with(text, Look::default())], Room::default(), Arc::default());
            What::Shape(Shape { body: Some(body), fill: Fill::None, ..Shape::default() })
        };
        let inside = Thing::new(3, Place::default(), shape("Plan b, plan"));
        let group = Thing::new(2, Place::default(), What::Group(vec![inside], [0.; 4]));
        let page = |t: Thing| Arc::new(Page { things: vec![Arc::new(t)], ..Page::default() });
        let deck = Deck { pages: vec![page(Thing::new(2, Place::default(), shape("計畫 PLAN"))), page(group)], ..Deck::default() };
        let all = found(&deck, "plan");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], (0, Target { cell: None, path: vec![2] }, Spot::new(0, 7)..Spot::new(0, 11)));
        assert_eq!((all[2].0, all[2].1.path.clone(), all[2].2.start.at), (1, vec![2, 3], 8));
    }
}
