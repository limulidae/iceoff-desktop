//! The small window that puts iceoff on this computer, or takes it away again. Every step is seen, and so is what goes wrong.

use std::ffi::OsString;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, IntoElement, MouseButton, Render, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowControlArea, WindowDecorations, WindowOptions, div, img, point, prelude::*, px, size, svg,
};
use iceoff_settle::Step;

use crate::bar::{framed, is_night, pressable};
use crate::look::{BAR, Light, face};
use crate::words;

#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    /// This one is not in its place yet.
    Install,
    /// An older one is.
    Update,
    /// This very one is there, or a newer one. An old download that is opened again never takes its place.
    There,
    Remove,
}

enum At {
    Asking,
    Doing,
    Done,
    Failed(SharedString),
}

/// Goes on as the program itself.
pub type GoOn = Box<dyn FnOnce(&mut App)>;

pub struct Arrive {
    why: Why,
    at: At,
    steps: Vec<Step>,
    /// What to show once iceoff is there.
    args: Vec<OsString>,
    /// Goes on without being installed.
    without: Option<GoOn>,
}

const WIDE: f32 = 440.;
const HIGH: f32 = 512.;

pub fn show(why: Why, args: Vec<OsString>, without: Option<GoOn>, cx: &mut App) {
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    let options = WindowOptions {
        app_id: Some("ai.iceoff.iceoff".into()),
        is_minimizable: false,
        is_resizable: false,
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            title: Some("iceoff".into()),
            traffic_light_position: Some(point(px(18.), px(17.))),
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(WIDE), px(HIGH)), cx))),
        window_decorations: Some(WindowDecorations::Client),
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, move |_, cx| cx.new(|_| Arrive { args, at: At::Asking, steps: vec![], why, without }));
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            iceoff_settle::log(format!("No window could be opened: {e}"));
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
}

impl Arrive {
    fn go(&mut self, cx: &mut Context<Self>) {
        self.at = At::Doing;
        self.steps.clear();
        cx.notify();
        let remove = self.why == Why::Remove;
        cx.spawn(async move |this, cx| {
            let (tell, told) = std::sync::mpsc::channel();
            let doing = cx.background_spawn(async move {
                if remove { iceoff_settle::remove() } else { iceoff_settle::install(|s| tell.send(s).unwrap_or_default()).map(drop) }
            });
            let done = doing.await;
            // It is over in a moment, but what was done is to be seen one after the other.
            for step in told {
                let _ = this.update(cx, |a, cx| {
                    a.steps.push(step);
                    cx.notify();
                });
                cx.background_executor().timer(Duration::from_millis(280)).await;
            }
            let _ = this.update(cx, |a, cx| {
                a.at = match done {
                    Ok(()) => At::Done,
                    Err(e) => At::Failed(format!("{e:#}").into()),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the iceoff that is in its place, and is done.
    fn open(&mut self, cx: &mut Context<Self>) {
        let args = std::mem::take(&mut self.args);
        match iceoff_settle::start(&args) {
            Ok(_) => cx.quit(),
            Err(e) => {
                self.args = args;
                self.at = At::Failed(format!("{e:#}").into());
                cx.notify();
            }
        }
    }

    /// The one thing to press.
    fn button(name: &'static str, light: Light) -> gpui::Stateful<gpui::Div> {
        pressable("go", true, light)
            .h(px(44.))
            .min_w(px(168.))
            .px(px(30.))
            .justify_center()
            .rounded(px(22.))
            .bg(light.accent)
            .text_color(if light.night { light.sheet } else { gpui::white() })
            .text_size(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .hover(move |s| s.bg(light.accent.opacity(0.88)))
            .child(name)
    }

    fn quiet(id: &'static str, name: &'static str, light: Light) -> gpui::Stateful<gpui::Div> {
        pressable(id, false, light).h(px(32.)).px(px(14.)).text_size(px(13.5)).text_color(light.soft).child(name)
    }

    fn inside(&self, light: Light, cx: &mut Context<Self>) -> AnyElement {
        let why = self.why;
        let (title, says) = match (&self.at, why) {
            (At::Asking | At::Doing, Why::Install) => (words::install_title(), words::install_says()),
            (At::Asking | At::Doing, Why::Update) => (words::update_title(), words::update_says()),
            (At::Asking, Why::There) => (words::there_title(), words::there_says()),
            (At::Asking | At::Doing, Why::Remove) => (words::remove_title(), words::remove_says()),
            (At::Done, Why::Remove) => (words::removed_title(), words::removed_says()),
            (At::Done | At::Doing, _) => (words::installed_title(), words::installed_says()),
            (At::Failed(_), Why::Remove) => (words::not_removed_title(), words::nothing_lost()),
            (At::Failed(_), _) => (words::not_installed_title(), words::nothing_lost()),
        };
        let steps = self.steps.iter().map(|s| {
            let name = match s {
                Step::Closed => words::step_closed(),
                Step::Placed => words::step_placed(),
                Step::Listed => words::step_listed(),
                Step::Files => words::step_files(),
            };
            div().flex().items_center().gap(px(8.)).child(svg().path("check").size(px(18.)).flex_none().text_color(light.accent)).child(name)
        });
        let failed = match &self.at {
            At::Failed(e) => Some(e.clone()),
            _ => None,
        };
        let mut foot = div().flex().flex_col().items_center().gap(px(8.)).h(px(92.));
        match &self.at {
            At::Doing => {}
            At::Asking if why == Why::There => {
                foot = foot.child(Self::button(words::open_iceoff(), light).on_click(cx.listener(|a, _, _, cx| a.open(cx))))
            }
            At::Asking => {
                let name = match why {
                    Why::Remove => words::remove_it(),
                    Why::Update => words::update_it(),
                    _ => words::install_it(),
                };
                foot = foot.child(Self::button(name, light).on_click(cx.listener(|a, _, _, cx| a.go(cx))));
                if why == Why::Remove {
                    foot = foot.child(Self::quiet("no", words::remove_not(), light).on_click(|_, _, cx| cx.quit()));
                } else if self.without.is_some() {
                    foot = foot.child(Self::quiet("no", words::without(), light).on_click(cx.listener(|a, _, window, cx| {
                        if let Some(go_on) = a.without.take() {
                            cx.defer(go_on);
                            window.remove_window();
                        }
                    })));
                }
            }
            At::Done if why == Why::Remove => foot = foot.child(Self::button(words::fine(), light).on_click(|_, _, cx| cx.quit())),
            At::Done => foot = foot.child(Self::button(words::open_iceoff(), light).on_click(cx.listener(|a, _, _, cx| a.open(cx)))),
            At::Failed(_) => {
                foot = foot
                    .child(Self::button(words::again(), light).on_click(cx.listener(|a, _, _, cx| a.go(cx))))
                    .child(Self::quiet("log", words::see_log(), light).on_click(|_, _, cx| cx.open_with_system(&iceoff_settle::log_file())));
            }
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .px(px(36.))
            .child(div().h(px(BAR + 10.)).flex_none())
            .child(img("logo").size(px(76.)).flex_none())
            .child(div().mt(px(20.)).text_size(px(23.)).line_height(px(32.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().mt(px(8.)).text_size(px(14.5)).line_height(px(23.)).text_color(light.soft).text_center().child(says))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(div().flex().flex_col().gap(px(5.)).text_size(px(14.)).when(failed.is_none(), |d| d.children(steps)))
                    .children(failed.map(|e| {
                        div()
                            .id("why")
                            .max_h(px(104.))
                            .overflow_y_scroll()
                            .w_full()
                            .px(px(14.))
                            .py(px(10.))
                            .rounded(px(10.))
                            .bg(light.hover)
                            .text_size(px(12.5))
                            .line_height(px(19.))
                            .child(e)
                    })),
            )
            .child(foot)
            .child(div().h(px(18.)).flex_none())
            .into_any_element()
    }
}

impl Render for Arrive {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = if is_night(window) { Light::night() } else { Light::day() };
        let bar = div()
            .id("bar")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(BAR))
            .flex()
            .justify_end()
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                if !cfg!(target_os = "windows") {
                    window.start_window_move();
                }
            })
            .when(!cfg!(target_os = "macos"), |d| {
                d.child(
                    pressable("close", false, light)
                        .rounded(px(0.))
                        .w(px(44.))
                        .h(px(BAR))
                        .justify_center()
                        .window_control_area(WindowControlArea::Close)
                        .child(svg().path("close").size(px(20.)).text_color(light.ink.opacity(0.82)))
                        .on_click(|_, window, _| window.remove_window()),
                )
            });
        let inner = div()
            .size_full()
            .relative()
            .bg(light.sheet)
            .font(face(FontWeight::NORMAL, false, true))
            .text_color(light.ink)
            .child(self.inside(light, cx))
            .child(bar);
        framed(inner, false, light, window)
    }
}
