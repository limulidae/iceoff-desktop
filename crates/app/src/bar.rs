//! Buttons, and the short words that say what each does.

use gpui::{
    AnyElement, AnyView, App, BoxShadow, Context, CursorStyle, Decorations, Div, IntoElement, MouseButton, Pixels, Point, Render, ResizeEdge,
    SharedString, Stateful, Window, div, point, prelude::*, px, svg,
};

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

pub fn is_night(window: &Window) -> bool {
    matches!(window.appearance(), gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
}

/// How far from a window's edge its shadow reaches, where it draws that itself.
const EDGE: f32 = 10.;

/// What is in a window, with the frame, the round corners and the shadow the computer leaves to it.
pub fn framed(inner: Div, resizable: bool, light: Light, window: &mut Window) -> AnyElement {
    let round =
        matches!(window.window_decorations(), Decorations::Client { tiling } if !(tiling.top || tiling.bottom || tiling.left || tiling.right));
    let inner = inner.when(round && cfg!(target_os = "linux"), |d| d.rounded(px(10.)));
    // Where the computer draws no frame around the window, the window brings its own.
    match window.window_decorations() {
        Decorations::Client { tiling } if cfg!(target_os = "linux") => {
            window.set_client_inset(px(EDGE));
            let free = !(tiling.top || tiling.bottom || tiling.left || tiling.right);
            div()
                .size_full()
                .when(!tiling.top, |d| d.pt(px(EDGE)))
                .when(!tiling.bottom, |d| d.pb(px(EDGE)))
                .when(!tiling.left, |d| d.pl(px(EDGE)))
                .when(!tiling.right, |d| d.pr(px(EDGE)))
                .on_mouse_down(MouseButton::Left, move |e, window, _| {
                    if !resizable {
                        return;
                    }
                    if let Some(edge) = edge_at(e.position, window) {
                        window.start_window_resize(edge);
                    }
                })
                .on_mouse_move(|_, window, _| window.refresh())
                .cursor(match edge_at(window.mouse_position(), window).filter(|_| resizable) {
                    Some(ResizeEdge::Top | ResizeEdge::Bottom) => CursorStyle::ResizeUpDown,
                    Some(ResizeEdge::Left | ResizeEdge::Right) => CursorStyle::ResizeLeftRight,
                    Some(ResizeEdge::TopLeft | ResizeEdge::BottomRight) => CursorStyle::ResizeUpLeftDownRight,
                    Some(_) => CursorStyle::ResizeUpRightDownLeft,
                    None => CursorStyle::Arrow,
                })
                .child(
                    div()
                        .size_full()
                        .overflow_hidden()
                        .on_mouse_move(|_, _, cx| cx.stop_propagation())
                        .when(free, |d| {
                            d.rounded(px(11.)).border_1().border_color(light.shadow).shadow(vec![BoxShadow {
                                blur_radius: px(EDGE),
                                color: light.shadow,
                                inset: false,
                                offset: point(px(0.), px(2.)),
                                spread_radius: px(0.),
                            }])
                        })
                        .child(inner),
                )
                .into_any_element()
        }
        _ => inner.into_any_element(),
    }
}

fn edge_at(p: Point<Pixels>, window: &Window) -> Option<ResizeEdge> {
    let s = window.viewport_size();
    let (l, r) = (p.x < px(EDGE), p.x > s.width - px(EDGE));
    let (t, b) = (p.y < px(EDGE), p.y > s.height - px(EDGE));
    Some(match (l, r, t, b) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (_, true, true, _) => ResizeEdge::TopRight,
        (true, _, _, true) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Left,
        (_, true, ..) => ResizeEdge::Right,
        (_, _, true, _) => ResizeEdge::Top,
        (.., true) => ResizeEdge::Bottom,
        _ => return None,
    })
}
