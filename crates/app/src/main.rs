//! iceoff on the desktop.
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod arrive;
mod ask;
mod asking;
mod bar;
mod canvas;
mod clip;
mod deck;
mod desk;
mod field;
mod find;
mod frame;
mod keep;
mod leaves;
mod ledger;
mod look;
mod note;
mod outline;
mod paper;
mod photo;
mod press;
mod rail;
mod renew;
mod set;
mod sheet;
mod shelf;
mod store;
mod vector;
mod words;
mod writer;

use std::borrow::Cow;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{Action, App, AppContext, AssetSource, KeyBinding, KeyBindingContextPredicate, SharedString};
use iceoff_doc::{Role, Trait};

use iceoff_settle::{Home, Turn};

use crate::arrive::Why;
use crate::writer::{Do, Go, Way};

/// The pictures on the buttons, inside the program itself.
struct Icons;

macro_rules! icons {
    ($($name:literal)*) => {
        impl AssetSource for Icons {
            fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
                Ok(match path {
                    "logo" => Some(Cow::Borrowed(include_bytes!("../../../assets/logo/iceoff.svg").as_slice())),
                    $($name => Some(Cow::Borrowed(include_bytes!(concat!("../../../assets/icons/", $name, ".svg")).as_slice())),)*
                    _ => None,
                })
            }

            fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
                Ok(vec![$(SharedString::new_static($name)),*])
            }
        }
    };
}

icons!("plus" "down" "before" "after" "bold" "italic" "underline" "strike" "marker" "bullet" "number" "task" "undo" "redo" "moon" "sun" "table" "picture" "quote" "row-add" "column-add" "row-remove" "column-remove" "head" "trash" "close" "minimize" "maximize" "check" "find" "up" "out" "link" "page" "folder" "drop" "print" "ink" "fill" "edges" "left" "middle" "right" "top" "centre" "bottom" "wrap" "merge" "sum" "grow" "shrink" "sheet" "more" "digit-more" "digit-less" "sieve" "pick" "chart" "chart-bars" "chart-lying" "chart-stack" "chart-whole" "chart-line" "chart-area" "chart-pie" "chart-ring" "digits" "title" "slides" "words-box" "shape" "stroke" "slide-add" "palette" "play" "all-pages" "notes" "swap");

/// What this start is about.
#[derive(Default)]
struct Asked {
    documents: Vec<PathBuf>,
    /// Another iceoff made this one take its place, and waits to hear from it there.
    after: Option<String>,
    install: bool,
    remove: bool,
    /// Asked by a program that installs others, so nobody looks at a window.
    quiet: bool,
}

fn asked() -> Asked {
    let mut a = Asked::default();
    let mut all = std::env::args_os().skip(1);
    while let Some(one) = all.next() {
        match one.to_str() {
            Some("--after") => a.after = all.next().and_then(|a| a.into_string().ok()),
            Some("--install") => a.install = true,
            Some("--remove") => a.remove = true,
            Some("--quiet") => a.quiet = true,
            // Another iceoff may be the one that opens it, and that one has a folder of its own.
            _ => a.documents.push(std::path::absolute(&one).unwrap_or_else(|_| one.into())),
        }
    }
    a
}

fn main() -> ExitCode {
    let mut asked = asked();
    if asked.quiet && (asked.install || asked.remove) {
        let done = if asked.remove { iceoff_settle::remove() } else { iceoff_settle::install(|_| {}).map(drop) };
        return if done.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    #[cfg(debug_assertions)]
    if let Some(to) = std::env::var_os("ICEOFF_PAPER") {
        gpui_platform::application().with_assets(Icons).run(move |cx| {
            ready(cx);
            deck::write_all(&asked.documents, to.into(), cx);
        });
        return ExitCode::SUCCESS;
    }
    let why = match iceoff_settle::is_older_there() {
        _ if asked.remove => Some(Why::Remove),
        _ if asked.after.is_some() || iceoff_settle::home() != Home::Elsewhere => None,
        None => Some(Why::Install),
        Some(true) => Some(Why::Update),
        Some(false) => Some(Why::There),
    };
    let app = gpui_platform::application().with_assets(Icons);
    // On a Mac, documents to open do not come with the start of the program but a moment after.
    let (send, mut later) = futures::channel::mpsc::unbounded::<Vec<String>>();
    app.on_open_urls(move |urls| drop(send.unbounded_send(urls)));
    app.on_reopen(|cx| {
        if cx.has_global::<shelf::Shelf>() {
            shelf::come_back(cx);
        }
    });
    if why.is_none() {
        // There is one iceoff. If it runs already, it opens what this one was to open.
        let turn = match &asked.after {
            Some(_) => None,
            None => match Turn::take(&iceoff_settle::Asked::Open(asked.documents.clone())) {
                Some(turn) => Some(turn),
                None => return ExitCode::SUCCESS,
            },
        };
        app.run(move |cx| {
            ready(cx);
            while let Ok(urls) = later.try_recv() {
                asked.documents.extend(urls.iter().filter_map(|u| path_of(u)));
            }
            work(asked.documents, asked.after, turn, later, cx);
        });
        return ExitCode::SUCCESS;
    }
    app.run(move |cx| {
        ready(cx);
        let Some(why) = why else { return };
        let documents = asked.documents;
        let args = documents.iter().map(|d| d.clone().into_os_string()).collect();
        let without = move |cx: &mut App| match Turn::take(&iceoff_settle::Asked::Open(documents.clone())) {
            Some(turn) => work(documents, None, Some(turn), later, cx),
            None => cx.quit(),
        };
        arrive::show(why, args, (why == Why::Install).then(|| Box::new(without) as arrive::GoOn), cx);
    });
    ExitCode::SUCCESS
}

/// What every window needs.
fn ready(cx: &mut App) {
    cx.set_app_identity("ai.iceoff.iceoff", "iceoff");
    let fonts = look::INTERS.map(Cow::Borrowed).to_vec();
    let fonts = [fonts, look::HANS.map(Cow::Borrowed).to_vec()].concat();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("iceoff: its letters could not be loaded: {e}");
    }
}

/// Opens the documents. What else is asked for later comes in by `later`.
fn work(documents: Vec<PathBuf>, after: Option<String>, turn: Option<Turn>, mut later: UnboundedReceiver<Vec<String>>, cx: &mut App) {
    let keys = keys(cx);
    cx.bind_keys(keys);
    cx.on_app_quit(|cx| {
        shelf::save_all(cx);
        renew::close(cx);
        async {}
    })
    .detach();
    let comes_after = after.is_some();
    renew::begin(turn, cx);
    shelf::begin(documents, after, cx);
    if comes_after {
        renew::take_turn(cx);
    }
    cx.background_spawn(async {
        iceoff_settle::settle_in();
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Some(urls) = later.next().await {
            cx.update(|cx| urls.iter().filter_map(|u| path_of(u)).for_each(|p| shelf::open(&p, cx)));
        }
    })
    .detach();
}

/// The file that `file:///Users/…/%E5%A0%B1%E5%91%8A.docx` is about.
fn path_of(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut bytes = vec![];
    let mut left = path.as_bytes();
    while let [first, more @ ..] = left {
        let code = more.get(..2).filter(|_| *first == b'%').and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        left = if code.is_some() { &more[2..] } else { more };
    }
    Some(String::from_utf8(bytes).ok()?.into())
}

fn keys(cx: &App) -> Vec<KeyBinding> {
    let here = KeyBindingContextPredicate::parse("Writer || Field || Cells || Stage").ok().map(Rc::new);
    let one = |key: &str, action: Box<dyn Action>| KeyBinding::load(key, action, here.clone(), false, None, cx).ok();
    let mut made = vec![];
    let mut go = |key: &str, way: Way| {
        made.extend(one(key, Box::new(Go { keep: false, way })));
        made.extend(one(&format!("shift-{key}"), Box::new(Go { keep: true, way })));
    };
    for (key, way) in [
        ("left", Way::Left),
        ("right", Way::Right),
        ("up", Way::Up),
        ("down", Way::Down),
        ("home", Way::LineStart),
        ("end", Way::LineEnd),
        ("pageup", Way::PageUp),
        ("pagedown", Way::PageDown),
    ] {
        go(key, way);
    }
    if cfg!(target_os = "macos") {
        for (key, way) in [
            ("alt-left", Way::WordLeft),
            ("alt-right", Way::WordRight),
            ("alt-up", Way::ParaStart),
            ("alt-down", Way::ParaEnd),
            ("cmd-left", Way::LineStart),
            ("cmd-right", Way::LineEnd),
            ("cmd-up", Way::Start),
            ("cmd-down", Way::End),
            ("ctrl-a", Way::LineStart),
            ("ctrl-e", Way::LineEnd),
        ] {
            go(key, way);
        }
    } else {
        for (key, way) in [
            ("ctrl-left", Way::WordLeft),
            ("ctrl-right", Way::WordRight),
            ("ctrl-up", Way::ParaStart),
            ("ctrl-down", Way::ParaEnd),
            ("ctrl-home", Way::Start),
            ("ctrl-end", Way::End),
        ] {
            go(key, way);
        }
    }
    let word = if cfg!(target_os = "macos") { "alt" } else { "ctrl" };
    let mut act = |key: &str, what: Do| made.extend(one(key, Box::new(what)));
    for (key, what) in [
        ("enter", Do::Enter),
        ("shift-enter", Do::EnterBack),
        ("escape", Do::Leave),
        ("secondary-f", Do::Find),
        ("secondary-k", Do::Link),
        ("secondary-j", Do::Ask),
        ("secondary-=", Do::Zoom(1)),
        ("secondary-+", Do::Zoom(1)),
        ("secondary--", Do::Zoom(-1)),
        ("secondary-0", Do::Zoom(0)),
        ("tab", Do::Tab),
        ("shift-tab", Do::TabBack),
        ("backspace", Do::Erase { forward: false, word: false }),
        ("shift-backspace", Do::Erase { forward: false, word: false }),
        ("delete", Do::Erase { forward: true, word: false }),
        ("secondary-b", Do::Turn(Trait::Bold)),
        ("secondary-i", Do::Turn(Trait::Italic)),
        ("secondary-u", Do::Turn(Trait::Underline)),
        ("secondary-shift-x", Do::Turn(Trait::Strike)),
        ("secondary-z", Do::Undo),
        ("secondary-shift-z", Do::Redo),
        ("secondary-c", Do::Copy),
        ("secondary-x", Do::Cut),
        ("secondary-v", Do::Paste),
        ("secondary-shift-v", Do::PasteWords),
        ("secondary-a", Do::SelectAll),
        ("secondary-alt-0", Do::Be(Role::Title)),
        ("secondary-alt-1", Do::Be(Role::Heading(1))),
        ("secondary-alt-2", Do::Be(Role::Heading(2))),
        ("secondary-alt-3", Do::Be(Role::Heading(3))),
        ("secondary-alt-4", Do::Be(Role::Body)),
        ("secondary-alt-5", Do::Be(Role::Quote)),
        ("alt-shift-up", Do::Shift { down: false }),
        ("alt-shift-down", Do::Shift { down: true }),
    ] {
        act(key, what);
    }
    act(&format!("{word}-backspace"), Do::Erase { forward: false, word: true });
    act(&format!("{word}-delete"), Do::Erase { forward: true, word: true });
    if cfg!(target_os = "macos") {
        act("cmd-backspace", Do::EraseLine);
    } else {
        act("ctrl-y", Do::Redo);
    }
    made.extend(cell_keys(cx));
    made.extend(stage_keys(cx));
    made.extend(deck::show::keys(cx));
    made
}

/// The keys that only cells know, where people are used to them.
fn cell_keys(cx: &App) -> Vec<KeyBinding> {
    use ledger::Cell;
    let cells = KeyBindingContextPredicate::parse("Cells").ok().map(Rc::new);
    let mac = cfg!(target_os = "macos");
    [
        ("f2", Cell::Edit),
        ("secondary-shift-l", Cell::Sieve),
        ("alt-down", Cell::Choose),
        ("ctrl-u", Cell::Edit),
        ("alt-enter", Cell::NewLine),
        ("ctrl-enter", Cell::NewLine),
        ("ctrl-space", Cell::Whole { rows: false }),
        ("shift-space", Cell::Whole { rows: true }),
        ("secondary-d", Cell::Again { down: true }),
        ("secondary-r", Cell::Again { down: false }),
        ("ctrl-;", Cell::Today),
        ("ctrl-shift-;", Cell::Now),
        ("ctrl-:", Cell::Now),
        (if mac { "shift-cmd-t" } else { "alt-=" }, Cell::Sum),
        ("alt-shift-=", Cell::Sum),
        ("ctrl-pageup", Cell::NextSheet(-1)),
        ("ctrl-pagedown", Cell::NextSheet(1)),
        ("ctrl-shift-=", Cell::PutIn { rows: true }),
        // What the same keys do elsewhere, make everything larger, is a turn of the wheel here.
        ("ctrl-+", Cell::PutIn { rows: true }),
        ("ctrl-shift-+", Cell::PutIn { rows: true }),
        ("secondary-shift-1", Cell::Format(Some("#,##0.00"))),
        ("secondary-shift-!", Cell::Format(Some("#,##0.00"))),
        ("secondary-shift-5", Cell::Format(Some("0%"))),
        ("secondary-shift-%", Cell::Format(Some("0%"))),
        ("secondary-shift->", Cell::Size(1)),
        ("secondary-shift-<", Cell::Size(-1)),
    ]
    .into_iter()
    // On other computers this one is for letters.
    .filter(|(key, _)| mac || *key != "ctrl-u")
    .filter_map(|(key, what)| KeyBinding::load(key, Box::new(what), cells.clone(), false, None, cx).ok())
    .collect()
}

fn stage_keys(cx: &App) -> Vec<KeyBinding> {
    use deck::Act;
    use deck::show::Present;
    let stage = KeyBindingContextPredicate::parse("Stage").ok().map(Rc::new);
    [
        ("secondary-m", Act::NewPage),
        ("secondary-d", Act::Again),
        ("secondary-shift->", Act::Grow(1)),
        ("secondary-shift-.", Act::Grow(1)),
        ("secondary-shift-<", Act::Grow(-1)),
        ("secondary-shift-,", Act::Grow(-1)),
        ("secondary-g", Act::Group),
        ("secondary-shift-g", Act::Ungroup),
        ("secondary-l", Act::Align(iceoff_slides::Align::Left)),
        ("secondary-e", Act::Align(iceoff_slides::Align::Middle)),
        ("secondary-r", Act::Align(iceoff_slides::Align::Right)),
        ("secondary-]", Act::Front(true)),
        ("secondary-[", Act::Front(false)),
    ]
    .into_iter()
    .map(|(key, what)| (key, Box::new(what) as Box<dyn gpui::Action>))
    .chain([("f5", Box::new(Present::All) as Box<dyn gpui::Action>), ("shift-f5", Box::new(Present::Here)), ("cmd-enter", Box::new(Present::Here))])
    .filter_map(|(key, what)| KeyBinding::load(key, what, stage.clone(), false, None, cx).ok())
    .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_of_files_are_read() {
        assert_eq!(super::path_of("file:///a%20b/%E5%A0%B1%E5%91%8A.docx"), Some("/a b/報告.docx".into()));
        assert_eq!(super::path_of("https://a.b/c"), None);
    }
}
