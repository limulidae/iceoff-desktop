//! The card at the foot of a window in which the AI is asked, as far as it is the same for a presentation and a workbook.

use gpui::{AnyElement, Context, CursorStyle, Div, Entity, FontWeight, MouseButton, Stateful, Window, div, prelude::*, px, svg};
use iceoff_ai::Why;

use crate::ask::State;
use crate::bar::pressable;
use crate::look::Light;
use crate::note::{beating, small};
use crate::words;

pub fn does<V: 'static>(view: &Entity<V>, b: Stateful<Div>, what: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static) -> Stateful<Div> {
    let view = view.clone();
    b.on_click(move |_, window, cx| view.update(cx, |v, cx| what(v, window, cx)))
}

pub fn row() -> Div {
    div().flex().items_center().gap(px(6.))
}

pub fn card(wide: f32, light: Light) -> Stateful<Div> {
    div()
        .id("ask")
        .occlude()
        .w(px(wide))
        .rounded(px(14.))
        .bg(light.raised)
        .border_1()
        .border_color(light.line)
        .shadow(vec![gpui::BoxShadow {
            blur_radius: px(22.),
            color: light.shadow,
            inset: false,
            offset: gpui::point(px(0.), px(5.)),
            spread_radius: px(0.),
        }])
        .text_size(px(14.))
        .line_height(px(21.))
        .cursor(CursorStyle::Arrow)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// At the foot of what it is over.
pub fn place(inner: impl IntoElement) -> AnyElement {
    div().absolute().bottom(px(10.)).left_0().right_0().flex().justify_center().child(inner).into_any_element()
}

/// The round button that sends what is typed.
pub fn send(empty: bool, light: Light) -> Stateful<Div> {
    pressable("send", false, light)
        .flex_none()
        .size(px(28.))
        .rounded(px(14.))
        .justify_center()
        .bg(light.wet.opacity(if empty { 0.25 } else { 1. }))
        .child(svg().path("up").size(px(20.)).text_color(light.sheet))
}

/// What the card says once something was asked: how far it is, what was asked and what is being done. `leave` takes the card away, `again` asks once more.
pub fn state<V: 'static>(
    view: &Entity<V>,
    (state, wish, working): (&State, &str, String),
    card: Stateful<Div>,
    light: Light,
    leave: fn(&mut V, &mut Window, &mut Context<V>),
    again: fn(&mut V, &mut Window, &mut Context<V>),
) -> AnyElement {
    let close = |name: &'static str| does(view, small("leave", name, light, false), leave);
    let told = |text: String| div().flex_1().min_w_0().child(text);
    let one = row().gap(px(10.)).px(px(14.)).py(px(12.));
    let line = match state {
        State::Wishing => one,
        State::Working(_) => one
            .child(beating(light.wet))
            .child(div().flex_none().text_color(light.wet).child(working))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(light.faint).child(format!("「{wish}」")))
            .child(close(words::stop())),
        State::Missing => {
            let get = small("get", words::owl_get(), light, true).on_click(|_, _, cx| cx.open_url(iceoff_ai::get_it()));
            one.child(told(words::owl_missing().to_owned())).child(get).child(close(words::close()))
        }
        State::Allowing { check, open } => {
            let open = open.clone().map(|o| small("open", words::owl_open(), light, true).on_click(move |_, _, cx| cx.open_url(&o)));
            let signs = div().flex_none().text_size(px(24.)).line_height(px(30.)).font_weight(FontWeight::SEMIBOLD).text_color(light.wet);
            one.child(told(words::owl_allow().to_owned())).child(signs.child(check.clone())).children(open).child(close(words::stop()))
        }
        State::Told(text) => one.child(told(text.clone())).child(close(words::fine())),
        State::Failed(why) => {
            let why = match why {
                Why::Refused => words::ai_refused(),
                Why::NoAi => words::ai_none(),
                Why::UsedUp => words::ai_used_up(),
                Why::Paused => words::ai_paused(),
                Why::TooLong | Why::TookTooLong => words::ai_too_long(),
                Why::Stopped | Why::Other => words::ai_failed(),
            };
            let more = does(view, small("again", words::again(), light, true), again);
            one.child(told(why.to_owned())).child(more).child(close(words::close()))
        }
    };
    card.child(line).into_any_element()
}
