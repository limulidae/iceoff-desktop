//! All documents: which are open, which were lately, and opening more of them. Each has a window of its own.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui::{
    AnyView, AnyWindowHandle, App, Bounds, Context, Global, KeyBinding, Menu, MenuItem, OsAction, PathPromptOptions, Pixels, Render, TitlebarOptions,
    WeakEntity, Window, WindowBounds, WindowDecorations, WindowOptions, actions, point, prelude::*, px, size,
};
use iceoff_doc::{Block, Role, Trait};
use serde::{Deserialize, Serialize};

use crate::deck::{self, Podium};
use crate::desk::Desk;
use crate::ledger::{self, Board};
use crate::store::{self, Store};
use crate::words;
use crate::writer::Do;

actions!(iceoff, [New, NewBook, NewDeck, Open, ShowFile, MakePdf, MakeWord, Print, CloseWindow, Quit, Hide]);

/// How many are listed.
const LISTED: usize = 7;

/// What is in a window.
#[derive(Clone)]
enum One {
    Document(WeakEntity<Desk>),
    Workbook(WeakEntity<Board>),
    Presentation(WeakEntity<Podium>),
}

/// The same for all of them, as long as it is there.
macro_rules! both {
    ($one:expr, $cx:ident, |$d:ident, $c:ident| $does:expr) => {
        match $one {
            One::Document(d) => d.upgrade().map(|d| d.update($cx, |$d, $c| $does)),
            One::Workbook(d) => d.upgrade().map(|d| d.update($cx, |$d, $c| $does)),
            One::Presentation(d) => d.upgrade().map(|d| d.update($cx, |$d, $c| $does)),
        }
    };
}

impl One {
    fn path(&self, cx: &App) -> Option<PathBuf> {
        match self {
            One::Document(d) => d.upgrade()?.read(cx).store.path().map(Path::to_owned),
            One::Workbook(d) => d.upgrade()?.read(cx).path().map(Path::to_owned),
            One::Presentation(d) => d.upgrade()?.read(cx).path().map(Path::to_owned),
        }
    }

    fn left(&self, cx: &App) -> Option<Left> {
        match self {
            One::Document(d) => d.upgrade()?.read(cx).left(cx),
            One::Workbook(d) => d.upgrade()?.read(cx).left(),
            One::Presentation(d) => d.upgrade()?.read(cx).left(cx),
        }
    }

    fn is_untouched(&self, cx: &App) -> bool {
        match self {
            One::Document(d) => d.upgrade().is_some_and(|d| d.read(cx).is_untouched(cx)),
            One::Workbook(d) => d.upgrade().is_some_and(|d| d.read(cx).is_untouched(cx)),
            One::Presentation(d) => d.upgrade().is_some_and(|d| d.read(cx).is_untouched(cx)),
        }
    }

    fn may_close(&self, cx: &mut App) -> bool {
        both!(self, cx, |d, c| d.may_close(c)).unwrap_or(true)
    }

    fn say(&self, what: &'static str, cx: &mut App) {
        both!(self, cx, |d, c| d.say(what, c));
    }

    fn settle(&self, cx: &mut App) -> Result<(), String> {
        both!(self, cx, |d, c| d.settle(c)).unwrap_or(Ok(()))
    }
}

#[derive(Default)]
pub struct Shelf {
    open: Vec<(AnyWindowHandle, One)>,
    /// How many windows are about to open.
    coming: usize,
    /// The iceoff whose place this one takes waits there until the windows are open.
    after: Option<String>,
    /// Another iceoff takes over what is open here.
    leaving: bool,
}

impl Global for Shelf {}

/// What is remembered from one day to the next.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Remembered {
    open: Vec<PathBuf>,
    /// Those that are not in the folder of documents.
    elsewhere: Vec<PathBuf>,
    left: Vec<Left>,
}

/// How a document was left.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Left {
    pub path: PathBuf,
    /// Its window: left, top, width, height.
    pub window: [f32; 4],
    /// What was on top of it, and how far above.
    pub row: (usize, f32),
    /// Block, words within it, and bytes.
    pub caret: (usize, usize, usize),
}

fn memory() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("open.json")
}

fn remembered() -> Remembered {
    std::fs::read(memory()).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_default()
}

/// Notes which documents are open, for the next time.
pub fn remember(cx: &App) {
    if cx.global::<Shelf>().leaving {
        return;
    }
    let open: Vec<PathBuf> = all(cx).iter().filter_map(|d| d.path(cx)).collect();
    let folder = store::folder();
    let was = remembered();
    let mut elsewhere: Vec<PathBuf> = open.iter().filter(|p| p.parent() != Some(&folder)).cloned().collect();
    elsewhere.extend(was.elsewhere.into_iter().filter(|p| !open.contains(p)));
    elsewhere.truncate(20);
    let mut left: Vec<Left> = all(cx).iter().filter_map(|d| d.left(cx)).collect();
    left.extend(was.left.into_iter().filter(|l| !open.contains(&l.path)));
    left.truncate(200);
    let file = memory();
    let written = serde_json::to_vec(&Remembered { elsewhere, left, open }).unwrap_or_default();
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, written));
    }
}

/// The documents written last, on top of the list: where each is, its name, and when it was written.
pub fn lately(but: Option<&Path>) -> Vec<(PathBuf, String, SystemTime)> {
    let elsewhere = remembered().elsewhere.into_iter().filter_map(|p| Some((p.clone(), p.metadata().ok()?.modified().ok()?)));
    let mut all: Vec<_> = store::kept().into_iter().chain(elsewhere).filter(|(p, _)| Some(p.as_path()) != but).collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.1));
    all.truncate(LISTED);
    all.into_iter().map(|(p, when)| (p.clone(), p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), when)).collect()
}

/// Opens what the person asked for, or what was open last, or an empty page.
pub fn begin(asked: Vec<PathBuf>, after: Option<String>, cx: &mut App) {
    cx.set_global(Shelf { after, ..Shelf::default() });
    cx.on_window_closed(|cx, id| {
        let shelf = cx.global_mut::<Shelf>();
        shelf.open.retain(|(w, _)| w.window_id() != id);
        // The last to be closed is the one to come back to.
        if !shelf.open.is_empty() {
            remember(cx);
        } else if !cfg!(target_os = "macos") {
            cx.quit();
        }
    })
    .detach();
    cx.on_action(|_: &New, cx| new(cx));
    cx.on_action(|_: &NewBook, cx| new_book(cx));
    cx.on_action(|_: &NewDeck, cx| new_deck(cx));
    cx.on_action(|_: &Open, cx| ask(cx));
    cx.on_action(|_: &Quit, cx| {
        // One that cannot be written keeps iceoff open, and says why.
        if all(cx).iter().filter(|d| !d.may_close(cx)).count() == 0 {
            cx.quit();
        }
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.bind_keys(
        [
            KeyBinding::load("secondary-n", Box::new(New), None, false, None, cx),
            KeyBinding::load("secondary-shift-n", Box::new(NewBook), None, false, None, cx),
            KeyBinding::load("secondary-alt-n", Box::new(NewDeck), None, false, None, cx),
            KeyBinding::load("secondary-o", Box::new(Open), None, false, None, cx),
            KeyBinding::load("secondary-p", Box::new(Print), None, false, None, cx),
            KeyBinding::load("secondary-w", Box::new(CloseWindow), None, false, None, cx),
            KeyBinding::load("secondary-q", Box::new(Quit), None, false, None, cx),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>(),
    );
    cx.set_menus(menus());
    let last: Vec<PathBuf> = if asked.is_empty() { remembered().open.into_iter().filter(|p| p.exists()).collect() } else { asked };
    match last.is_empty() {
        true => match store::kept().into_iter().next() {
            Some((path, _)) => open(&path, cx),
            None => new(cx),
        },
        false => last.iter().for_each(|p| open(p, cx)),
    }
    cx.activate(true);
}

/// The program's own picture was pressed while no window was open.
pub fn come_back(cx: &mut App) {
    if cx.global::<Shelf>().open.is_empty() {
        match lately(None).into_iter().next() {
            Some((path, ..)) => open(&path, cx),
            None => new(cx),
        }
    }
}

pub fn new(cx: &mut App) {
    put(Store::new(), vec![Block::para(Role::Title, "")], None, cx);
}

/// An empty workbook.
pub fn new_book(cx: &mut App) {
    match ledger::fresh() {
        Ok((keep, book)) => put_book(keep, book, cx),
        Err(e) => eprintln!("iceoff: no new workbook: {e:#}"),
    }
}

/// An empty presentation.
pub fn new_deck(cx: &mut App) {
    match deck::fresh() {
        Ok((keep, deck)) => put_deck(keep, deck, cx),
        Err(e) => eprintln!("iceoff: no new presentation: {e:#}"),
    }
}

/// A presentation that is to be made from something.
pub fn slides_of(from: deck::Matters, cx: &mut App) {
    match deck::fresh() {
        Ok((keep, deck)) => put_deck_from(keep, deck, Some(from), cx),
        Err(e) => eprintln!("iceoff: no new presentation: {e:#}"),
    }
}

/// Shows a document: in the window it has, or else in a new one.
pub fn open(path: &Path, cx: &mut App) {
    let there = cx.global::<Shelf>().open.iter().find(|(_, d)| d.path(cx).as_deref() == Some(path)).map(|o| o.0);
    if let Some(window) = there {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    // Told on a sheet that is open already, or else on an empty page.
    let sorry = |why: &'static str, cx: &mut App| match all(cx).last() {
        Some(d) => d.say(why, cx),
        None => put(Store::new(), vec![], Some(why), cx),
    };
    if ledger::is_book(path) {
        return match ledger::open(path.to_owned()) {
            Ok((keep, book)) => put_book(keep, book, cx),
            Err(why) => sorry(why, cx),
        };
    }
    if deck::is_deck(path) || deck::is_old(path) {
        return match deck::open(path.to_owned()) {
            Ok((keep, deck)) => put_deck(keep, deck, cx),
            Err(why) => sorry(why, cx),
        };
    }
    let (store, blocks) = Store::open(path.to_owned());
    match blocks {
        Some(blocks) => put(store, blocks, None, cx),
        // It is left as it is, and the person is told so on an empty page.
        None => {
            let old = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("doc"));
            put(Store::new(), vec![], Some(if old { words::old_word() } else { words::not_ours() }), cx);
        }
    }
}

/// Has the person pick documents to open.
fn ask(cx: &mut App) {
    let asked = cx.prompt_for_paths(PathPromptOptions { directories: false, files: true, multiple: true, prompt: None });
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = asked.await {
            cx.update(|cx| paths.iter().for_each(|p| open(p, cx)));
        }
    })
    .detach();
}

fn put(store: Store, blocks: Vec<Block>, sorry: Option<&'static str>, cx: &mut App) {
    let path = store.path().map(Path::to_owned);
    show(path, cx, move |left, window, cx| {
        let desk = cx.new(|cx| Desk::new(store, blocks, left, sorry, window, cx));
        (desk.clone().into(), One::Document(desk.downgrade()))
    });
}

fn put_book(keep: ledger::Keep, book: iceoff_calc::Book, cx: &mut App) {
    let path = keep.path().map(Path::to_owned);
    show(path, cx, move |_, window, cx| {
        let board = cx.new(|cx| Board::new(keep, book, window, cx));
        (board.clone().into(), One::Workbook(board.downgrade()))
    });
}

fn put_deck(keep: deck::Keep, deck: iceoff_slides::Deck, cx: &mut App) {
    put_deck_from(keep, deck, None, cx);
}

fn put_deck_from(keep: deck::Keep, deck: iceoff_slides::Deck, from: Option<deck::Matters>, cx: &mut App) {
    let path = keep.path().map(Path::to_owned);
    show(path, cx, move |left, window, cx| {
        let podium = cx.new(|cx| {
            let mut p = Podium::new(keep, deck, window, cx);
            if let Some(l) = left {
                p.resume(l.row.0, cx);
            }
            if let Some(from) = from {
                p.make_from(from, window, cx);
            }
            p
        });
        (podium.clone().into(), One::Presentation(podium.downgrade()))
    });
}

/// What is shown in every window.
struct Shown(AnyView);

impl Render for Shown {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

/// Opens a window for something, where that had one the last time.
fn show(path: Option<PathBuf>, cx: &mut App, make: impl FnOnce(Option<Left>, &mut Window, &mut App) -> (AnyView, One) + 'static) {
    let already = cx.global::<Shelf>().open.len();
    let left = remembered().left.into_iter().find(|l| Some(&l.path) == path.as_ref());
    // An empty one nobody has touched makes way for it.
    let empty = cx.global::<Shelf>().open.iter().find(|(_, d)| d.is_untouched(cx)).map(|o| o.0);
    let there = empty.and_then(|w| w.update(cx, |_, window, _| window.window_bounds().get_bounds()).ok());
    let bounds = left.as_ref().and_then(|l| placed(l, cx)).or(there).unwrap_or_else(|| {
        let mut b = Bounds::centered(None, size(px(1240.), px(860.)), cx);
        // Each a little lower than the one before, so that all of them can be seen.
        b.origin += point(px(28.), px(28.)) * (already % 6) as f32;
        b
    });
    let options = WindowOptions {
        app_id: Some("ai.iceoff.iceoff".into()),
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            title: Some("iceoff".into()),
            traffic_light_position: Some(point(px(18.), px(17.))),
        }),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(640.), px(420.))),
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let (view, last) = make(left, window, cx);
        cx.global_mut::<Shelf>().open.push((window.window_handle(), last.clone()));
        // What was typed a moment ago is written before the window goes.
        window.on_window_should_close(cx, move |_, cx| {
            let goes = last.may_close(cx);
            remember(cx);
            goes
        });
        cx.new(|_| Shown(view))
    });
    cx.global_mut::<Shelf>().coming += 1;
    cx.spawn(async move |cx| match opened.await {
        Ok(_) => cx.update(|cx| {
            if let Some(w) = empty {
                let _ = w.update(cx, |_, window, _| window.remove_window());
            }
            remember(cx);
            let shelf = cx.global_mut::<Shelf>();
            shelf.coming -= 1;
            if shelf.coming == 0
                && let Some(before) = shelf.after.take()
            {
                crate::renew::arrived(before, cx);
                if let Some(d) = all(cx).first() {
                    d.say(words::is_new(), cx);
                }
            }
        }),
        Err(e) => {
            eprintln!("iceoff: no window could be opened: {e}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn all(cx: &App) -> Vec<One> {
    cx.global::<Shelf>().open.iter().map(|o| o.1.clone()).collect()
}

/// Before the program ends, whatever is not written yet is, if need be under another name.
pub fn save_all(cx: &mut App) {
    if !cx.has_global::<Shelf>() {
        return;
    }
    all(cx).iter().for_each(|d| {
        d.may_close(cx);
    });
    remember(cx);
}

/// Writes everything, so that iceoff could leave. If something would be lost, this says what.
pub fn settle(cx: &mut App) -> Result<(), String> {
    all(cx).iter().try_for_each(|d| d.settle(cx))?;
    remember(cx);
    Ok(())
}

/// The documents that are open. Whatever is opened with them has them in the same order.
pub fn open_paths(cx: &App) -> Vec<PathBuf> {
    all(cx).iter().filter_map(|d| d.path(cx)).collect()
}

/// Goes for good. What is open is remembered by whoever comes after.
pub fn leave(cx: &mut App) {
    cx.global_mut::<Shelf>().leaving = true;
    cx.quit();
}

/// Where a document's window was the last time, if that is still on a screen.
fn placed(left: &Left, cx: &App) -> Option<Bounds<Pixels>> {
    let [x, y, w, h] = left.window;
    let b = Bounds { origin: point(px(x), px(y)), size: size(px(w.max(640.)), px(h.max(420.))) };
    // Its bar has to be in reach.
    let bar = Bounds { origin: b.origin + point(px(60.), px(0.)), size: size(b.size.width - px(120.), px(40.)) };
    cx.displays().iter().any(|d| d.bounds().intersects(&bar)).then_some(b)
}

/// The menus at the top of a Mac's screen. Other computers show none; everything in them is in the window too.
fn menus() -> Vec<Menu> {
    let of = |name: &'static str, items: Vec<MenuItem>| Menu::new(name).items(items);
    let turn = |name: &'static str, t: Trait| MenuItem::action(name, Do::Turn(t));
    let be = |name: &'static str, r: Role| MenuItem::action(name, Do::Be(r));
    vec![
        of("iceoff", vec![MenuItem::action(words::hide(), Hide), MenuItem::separator(), MenuItem::action(words::quit(), Quit)]),
        of(
            words::file(),
            vec![
                MenuItem::action(words::new_one(), New),
                MenuItem::action(words::new_book(), NewBook),
                MenuItem::action(words::new_deck(), NewDeck),
                MenuItem::action(words::open_one(), Open),
                MenuItem::separator(),
                MenuItem::action(words::make_pdf(), MakePdf),
                MenuItem::action(words::make_word(), MakeWord),
                MenuItem::action(words::print(), Print),
                MenuItem::separator(),
                MenuItem::action(words::show_file(), ShowFile),
                MenuItem::separator(),
                MenuItem::action(words::close(), CloseWindow),
            ],
        ),
        of(
            words::edit(),
            vec![
                MenuItem::os_action(words::undo(), Do::Undo, OsAction::Undo),
                MenuItem::os_action(words::redo(), Do::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(words::cut(), Do::Cut, OsAction::Cut),
                MenuItem::os_action(words::copy(), Do::Copy, OsAction::Copy),
                MenuItem::os_action(words::paste(), Do::Paste, OsAction::Paste),
                MenuItem::action(words::paste_words(), Do::PasteWords),
                MenuItem::os_action(words::select_all(), Do::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action(words::find(), Do::Find),
            ],
        ),
        of(
            words::insert(),
            vec![
                MenuItem::action(words::table(), Do::PutTable),
                MenuItem::action(words::picture(), Do::PutPicture),
                MenuItem::action(words::link(), Do::Link),
            ],
        ),
        of(
            words::format(),
            vec![
                be(words::title(), Role::Title),
                be(words::heading1(), Role::Heading(1)),
                be(words::heading2(), Role::Heading(2)),
                be(words::heading3(), Role::Heading(3)),
                be(words::body(), Role::Body),
                be(words::quote(), Role::Quote),
                MenuItem::separator(),
                be(words::bullets(), Role::Bullet),
                be(words::numbers(), Role::Number),
                be(words::tasks(), Role::Task(false)),
                MenuItem::separator(),
                turn(words::bold(), Trait::Bold),
                turn(words::italic(), Trait::Italic),
                turn(words::underline(), Trait::Underline),
                turn(words::strike(), Trait::Strike),
            ],
        ),
        of(
            words::view(),
            vec![
                MenuItem::action(words::larger(), Do::Zoom(1)),
                MenuItem::action(words::smaller(), Do::Zoom(-1)),
                MenuItem::action(words::own_size(), Do::Zoom(0)),
            ],
        ),
    ]
}
