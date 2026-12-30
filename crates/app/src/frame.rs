//! What every window of iceoff has around what is in it: the bar, cards, short words at the foot, and the news of a newer iceoff.

use std::time::SystemTime;

use gpui::{
    App, BoxShadow, ClickEvent, Decorations, Div, FocusHandle, FontWeight, IntoElement, MouseButton, ParentElement, Pixels, Point, SharedString,
    Stateful, Styled, Window, WindowControlArea, div, point, prelude::*, px, svg,
};

use crate::bar::{hint, pressable};
use crate::look::{BAR, Light};
use crate::renew::{self, Stage};
use crate::shelf::CloseWindow;
use crate::words;

pub fn has_controls(window: &Window) -> bool {
    !cfg!(target_os = "macos") && (cfg!(target_os = "windows") || matches!(window.window_decorations(), Decorations::Client { .. }))
}

/// Under the bar, wherever on the button the mouse was.
pub fn below(p: Point<Pixels>) -> Point<Pixels> {
    point(p.x - px(22.), p.y.max(px(BAR)) + px(4.))
}

/// The bar at the top, by which the window is moved.
pub fn bar(window: &Window, light: Light) -> Stateful<Div> {
    let mac = cfg!(target_os = "macos") && !window.is_fullscreen();
    div()
        .id("bar")
        .h(px(BAR))
        .flex_none()
        .w_full()
        .flex()
        .items_center()
        .text_color(light.ink)
        .pl(px(if mac { 78. } else { 8. }))
        .pr(px(if has_controls(window) { 0. } else { 10. }))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |e, window, _| {
            window.prevent_default();
            if e.click_count == 2 {
                window.zoom_window();
            } else if !cfg!(target_os = "windows") {
                window.start_window_move();
            }
        })
}

/// The three buttons of a window, where the computer leaves them to it.
pub fn controls(light: Light) -> impl IntoElement {
    let one = |id: &'static str, tip: &str, area: WindowControlArea| {
        pressable(id, false, light)
            .rounded(px(0.))
            .w(px(44.))
            .h(px(BAR))
            .justify_center()
            .tooltip(hint(tip.to_owned(), light))
            .window_control_area(area)
            .child(svg().path(SharedString::new_static(id)).size(px(20.)).text_color(light.ink.opacity(0.82)))
    };
    div()
        .flex()
        .ml(px(8.))
        .child(one("minimize", words::minimize(), WindowControlArea::Min).on_click(|_, window, _| window.minimize_window()))
        .child(one("maximize", words::maximize(), WindowControlArea::Max).on_click(|_, window, _| window.zoom_window()))
        .child(one("close", words::close(), WindowControlArea::Close).on_click(|_, window, cx| window.dispatch_action(Box::new(CloseWindow), cx)))
}

/// What a button opens lies on this.
pub fn card(inner: Div, light: Light) -> Div {
    inner.occlude().rounded(px(11.)).bg(light.raised).border_1().border_color(light.line).shadow(vec![BoxShadow {
        blur_radius: px(30.),
        color: light.shadow,
        inset: false,
        offset: point(px(0.), px(8.)),
        spread_radius: px(0.),
    }])
}

/// A few words at the foot of the window, that go again.
pub fn toast(what: SharedString, light: Light) -> Div {
    let words = div().px(px(16.)).py(px(10.)).rounded(px(10.)).bg(light.ink).text_color(light.sheet).child(what);
    div().absolute().bottom(px(28.)).left_0().right_0().flex().justify_center().child(words)
}

/// Lies over everything while another iceoff takes over.
pub fn resting(focus: &FocusHandle, light: Light) -> impl IntoElement + use<> {
    let words = div().px(px(22.)).py(px(14.)).rounded(px(12.)).bg(light.raised).border_1().border_color(light.line).text_size(px(15.));
    div()
        .id("rest")
        .track_focus(focus)
        .occlude()
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(light.desk.opacity(0.72))
        .child(words.child(crate::words::swapping()))
}

/// One of those that were open lately, in a menu.
pub fn kept(i: usize, name: String, when: SystemTime, light: Light) -> Stateful<Stateful<Div>> {
    pressable("kept", false, light)
        .id(("kept", i))
        .w_full()
        .h(px(31.))
        .px(px(10.))
        .gap(px(12.))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
        .child(div().flex_none().text_size(px(12.)).text_color(light.faint).child(words::ago(when)))
}

/// That there is a newer iceoff, and how far it is.
pub fn newer(open: bool, light: Light, cx: &mut App) -> Option<Stateful<Div>> {
    let renew = renew::the(cx);
    let r = renew.read(cx);
    let (name, color) = match &r.stage {
        Stage::Quiet => return None,
        Stage::There => (words::there_is_new().to_owned(), light.accent),
        Stage::Coming(part) => (words::coming(*part), light.accent),
        Stage::Swapping => (words::coming(1.), light.accent),
        Stage::Failed(_) => (words::not_renewed().to_owned(), light.care),
    };
    let pill = pressable("renew", open, light)
        .h(px(27.))
        .px(px(11.))
        .mr(px(8.))
        .rounded(px(14.))
        .border_1()
        .border_color(color.opacity(0.3))
        .text_size(px(13.))
        .text_color(color)
        .child(name);
    Some(pill)
}

/// What is new, and the one button that brings it here.
pub fn renewal(light: Light, goes: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &mut App) -> Div {
    let renew = renew::the(cx);
    let r = renew.read(cx);
    let title = |t: &'static str| div().text_size(px(15.5)).font_weight(FontWeight::SEMIBOLD).child(t);
    let small = |t: String| div().text_size(px(12.5)).line_height(px(19.)).text_color(light.soft).child(t);
    let go = move |name: &'static str| {
        pressable("go", true, light)
            .h(px(36.))
            .justify_center()
            .rounded(px(18.))
            .bg(light.accent)
            .text_color(if light.night { light.sheet } else { gpui::white() })
            .font_weight(FontWeight::MEDIUM)
            .hover(move |s| s.bg(light.accent.opacity(0.88)))
            .child(name)
            .on_click(goes)
    };
    let card = div().p(px(16.)).w(px(300.)).flex().flex_col().gap(px(10.));
    match &r.stage {
        Stage::Quiet => card,
        Stage::There => card
            .child(title(words::new_iceoff()))
            .children((!r.told().is_empty()).then(|| {
                div().flex().flex_col().gap(px(5.)).children(r.told().iter().map(|t| {
                    div()
                        .flex()
                        .gap(px(8.))
                        .text_size(px(13.5))
                        .line_height(px(20.))
                        .child(div().flex_none().text_color(light.accent).child("•"))
                        .child(div().flex_1().min_w_0().child(SharedString::from(t.clone())))
                }))
            }))
            .child(small(words::renew_says().to_owned()))
            .child(go(words::renew_it())),
        Stage::Coming(_) | Stage::Swapping => {
            let part = if let Stage::Coming(p) = r.stage { p } else { 1. };
            card.child(title(words::fetching()))
                .child(
                    div()
                        .h(px(5.))
                        .rounded(px(3.))
                        .bg(light.line)
                        .child(div().h_full().rounded(px(3.)).bg(light.accent).w(gpui::relative(part.clamp(0.02, 1.)))),
                )
                .child(small(words::go_on_writing().to_owned()))
        }
        Stage::Failed(why) => card
            .child(title(words::not_renewed_title()))
            .child(small(words::still_the_old().to_owned()))
            .child(
                div()
                    .id("reason")
                    .max_h(px(120.))
                    .overflow_y_scroll()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(light.hover)
                    .text_size(px(12.5))
                    .line_height(px(19.))
                    .child(SharedString::from(why.clone())),
            )
            .child(go(words::again()))
            .child(
                pressable("log", false, light)
                    .h(px(28.))
                    .justify_center()
                    .text_size(px(13.))
                    .text_color(light.soft)
                    .child(words::see_log())
                    .on_click(|_, _, cx| cx.open_with_system(&iceoff_settle::log_file())),
            ),
    }
}
