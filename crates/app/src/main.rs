//! iceoff on the desktop.
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod bar;
mod desk;
mod field;
mod find;
mod look;
mod paper;
mod rail;
mod sample;
mod set;
mod sheet;
mod store;
mod words;
mod writer;

use std::borrow::Cow;
use std::rc::Rc;

use gpui::{
    Action, App, AssetSource, Bounds, KeyBinding, KeyBindingContextPredicate, SharedString, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, point, prelude::*, px, size,
};
use iceoff_doc::{Role, Trait};

use crate::writer::{Do, Go, Way};

/// The pictures on the buttons, inside the program itself.
struct Icons;

macro_rules! icons {
    ($($name:literal)*) => {
        impl AssetSource for Icons {
            fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
                Ok(match path {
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

icons!("plus" "down" "bold" "italic" "underline" "strike" "marker" "bullet" "number" "task" "undo" "redo" "moon" "sun" "table" "picture" "quote" "row-add" "column-add" "row-remove" "column-remove" "head" "trash" "close" "minimize" "maximize" "check" "find" "up" "out" "link" "more");

macro_rules! fonts {
    ($($name:literal)*) => { vec![$(Cow::Borrowed(include_bytes!(concat!("../../../assets/fonts/Inter-", $name, ".ttf")).as_slice())),*] };
}

fn main() {
    let named = std::env::args_os().nth(1).map(Into::into);
    gpui_platform::application().with_assets(Icons).run(move |cx: &mut App| {
        let fonts = fonts!("Regular" "Italic" "Medium" "SemiBold" "SemiBoldItalic");
        // A Mac has a Chinese typeface that is as good. Windows' own is too thin beside Inter, and on Linux there may be none.
        #[cfg(not(target_os = "macos"))]
        let fonts = [
            fonts,
            vec![
                Cow::Borrowed(include_bytes!("../../../assets/han/IceoffHan-Regular.otf").as_slice()),
                Cow::Borrowed(include_bytes!("../../../assets/han/IceoffHan-Bold.otf").as_slice()),
            ],
        ]
        .concat();
        if let Err(e) = cx.text_system().add_fonts(fonts) {
            eprintln!("iceoff: its letters could not be loaded: {e}");
        }
        let keys = keys(cx);
        cx.bind_keys(keys);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1240.), px(860.)), cx);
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
        let store = store::Store::new(named);
        let opened = cx.open_window(options, |window, cx| {
            let desk = cx.new(|cx| desk::Desk::new(store, window, cx));
            let last = desk.downgrade();
            // What was typed a moment ago is written before the window goes.
            window.on_window_should_close(cx, move |_, cx| {
                let _ = last.update(cx, |d, cx| d.save(cx));
                true
            });
            desk
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                eprintln!("iceoff: no window could be opened: {e}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}

fn keys(cx: &App) -> Vec<KeyBinding> {
    let here = KeyBindingContextPredicate::parse("Writer || Field").ok().map(Rc::new);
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
    made
}
