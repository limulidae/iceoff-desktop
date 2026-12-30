//! Buttons, and the short words that say what each does.

use gpui::{AnyView, App, Context, Div, IntoElement, MouseButton, Render, SharedString, Stateful, Window, div, prelude::*, px, svg};

use crate::look::Light;

/// A button with a picture on it. Pressing it never takes the caret away from the words. While what it opens is open, it has no tip,
/// which would lie on top.
pub fn button(icon: &'static str, tip: String, on: bool, light: Light) -> Stateful<Div> {
    pressable(icon, on, light)
        .size(px(32.))
        .justify_center()
        .when(!tip.is_empty(), |d| d.tooltip(hint(tip, light)))
        .child(svg().path(SharedString::new_static(icon)).size(px(20.)).text_color(if on { light.accent } else { light.ink.opacity(0.82) }))
}

pub fn pressable(id: &'static str, on: bool, light: Light) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(7.))
        .when(on, |d| d.bg(light.on))
        .when(!on, |d| d.hover(move |s| s.bg(light.hover)))
        .active(|s| s.opacity(0.7))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}

pub fn hint(text: String, light: Light) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = SharedString::from(text);
    move |_, cx| cx.new(|_| Hint { light, text: text.clone() }).into()
}

struct Hint {
    text: SharedString,
    light: Light,
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Dark on a light window and light on a dark one, so that it is never taken for part of the sheet.
        let (back, front) = if self.light.night { (self.light.ink, self.light.sheet) } else { (self.light.ink, gpui::white()) };
        div().pt(px(8.)).child(
            div()
                .font_family(crate::look::FAMILY)
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .bg(back)
                .text_color(front)
                .text_size(px(12.))
                .line_height(px(18.))
                .child(self.text.clone()),
        )
    }
}
