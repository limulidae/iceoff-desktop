//! What whoever speaks sees: the page, what comes next, what they wanted to say, and how long they have been talking.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, Focusable, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, ParentElement,
    Pixels, Render, ScrollHandle, Styled, Subscription, Task, Window, canvas, div, prelude::*, px,
};
use iceoff_slides::Affine;

use super::hall::{light, worded};
use super::play::{Layer, Over, Play};
use super::{Rooms, Walk, clock, fetch, fit, paint, small, swap};
use crate::bar::{button, framed};
use crate::deck::paint::Easel;
use crate::frame;
use crate::look::{Light, face};
use crate::shelf::CloseWindow;
use crate::words;

pub struct Speaker {
    play: Entity<Play>,
    rooms: Rc<RefCell<Rooms>>,
    easel: Rc<Easel>,
    focus: FocusHandle,
    /// How large the notes are.
    em: f32,
    /// Where the page lies in the window.
    room: Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    strip: ScrollHandle,
    at: usize,
    _beat: Task<()>,
    _heard: Vec<Subscription>,
}

impl Focusable for Speaker {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Speaker {
    pub fn new(play: Entity<Play>, rooms: Rc<RefCell<Rooms>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let heard = vec![
            cx.observe(&play, |s, p, cx| {
                let now = p.read(cx).now.0;
                if s.at != now {
                    s.at = now;
                    s.strip.scroll_to_item(now);
                }
                cx.notify();
            }),
            cx.subscribe_in(&play, window, |_, _, _: &Over, window, _| window.remove_window()),
        ];
        let beat = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        let at = play.read(cx).now.0;
        let strip = ScrollHandle::new();
        strip.scroll_to_item(at);
        Self { _beat: beat, _heard: heard, at, easel: Rc::default(), em: 22., focus, play, room: Rc::default(), rooms, strip }
    }

    fn walk(&mut self, what: &Walk, _: &mut Window, cx: &mut Context<Self>) {
        match what {
            Walk::Closer(by) => self.larger(f32::from(*by), cx),
            _ => self.play.update(cx, |p, cx| p.walk(*what, cx)),
        }
    }

    fn larger(&mut self, by: f32, cx: &mut Context<Self>) {
        self.em = (self.em + by * 3.).clamp(13., 52.);
        cx.notify();
    }

    fn typed(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(n) = e.keystroke.key.parse::<usize>().ok().filter(|n| *n < 10) {
            self.play.update(cx, |p, _| p.type_digit(n));
        }
    }

    /// Who points on their own page points for all to see.
    fn points(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let r = self.room.get();
        let on = e.pressed_button == Some(MouseButton::Left) && r.contains(&e.position);
        let to = fit(self.play.read(cx).deck.size, r, window.scale_factor()).back();
        let (x, y) = to.at(e.position.x.into(), e.position.y.into());
        self.play.update(cx, |p, cx| {
            let now = on.then_some((x / p.deck.size.0, y / p.deck.size.1));
            if p.light != now {
                p.light = now;
                cx.notify();
            }
        });
    }

    /// A page, still, as it is at some point.
    fn page(&self, at: Option<super::At>, cx: &Context<Self>) -> Div {
        let high = self.play.read(cx).deck.size;
        let frame = div().relative().w_full().rounded(px(6.)).overflow_hidden().bg(gpui::black());
        let Some(at) = at else {
            return frame;
        };
        let (deck, easel, view) = (self.play.read(cx).deck.clone(), self.easel.clone(), cx.entity_id());
        let drawing = canvas(
            |_, _, _| {},
            move |b, (), window, cx| {
                paint(&deck, &easel, &Layer::whole(&deck, at), Affine::default(), b, window);
                fetch(&easel, Some(view), cx);
            },
        );
        frame.child(drawing.w_full().h_full()).when(high.0 > 0., |d| d.aspect_ratio(high.0 / high.1.max(1.)))
    }

    fn strip(&self, light: Light, cx: &mut Context<Self>) -> AnyElement {
        const HIGH: f32 = 62.;
        let p = self.play.read(cx);
        let (deck, now, view) = (p.deck.clone(), p.now.0, cx.entity_id());
        let wide = (HIGH * deck.size.0 / deck.size.1.max(1.)).round();
        let one = |i: usize| {
            let on = i == now;
            div()
                .id(("small", i))
                .flex_none()
                .p(px(2.))
                .rounded(px(5.))
                .border_2()
                .border_color(if on { light.accent } else { gpui::transparent_black() })
                .cursor_pointer()
                .when(deck.pages[i].hidden, |d| d.opacity(0.35))
                .when(!on, |d| d.hover(|d| d.border_color(light.faint)))
                .on_click(cx.listener(move |s, _, _, cx| s.play.update(cx, |p, cx| p.go(i, cx))))
                .child(small(&deck, &self.easel, i, view).w(px(wide)).h(px(HIGH)))
        };
        div()
            .id("strip")
            .flex_none()
            .w_full()
            .flex()
            .gap(px(4.))
            .px(px(16.))
            .py(px(10.))
            .border_t_1()
            .border_color(light.line)
            .overflow_x_scroll()
            .track_scroll(&self.strip)
            .children((0..deck.pages.len()).map(one))
            .into_any_element()
    }
}

/// A letter that says how large the others will be.
fn letter(id: &'static str, size: f32, tip: &str, light: Light) -> gpui::Stateful<Div> {
    crate::bar::pressable(id, false, light)
        .size(px(32.))
        .justify_center()
        .text_size(px(size))
        .tooltip(crate::bar::hint(tip.to_owned(), light))
        .child("A")
}

/// The time on the wall.
fn wall() -> String {
    let now = iceoff_calc::now();
    let minutes = (now.fract() * 1440.).floor() as u32;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

impl Render for Speaker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for old in self.easel.next() {
            let _ = window.drop_image(old);
        }
        let light_ = Light::night();
        let (now, next, veil, count, begun, notes, spot) = {
            let p = self.play.read(cx);
            (p.now, p.next_at(), p.veil, p.count(), p.begun.elapsed().as_secs(), p.page().notes.clone(), p.light)
        };
        let does = |what: Walk| cx.listener(move |s: &mut Self, _: &gpui::ClickEvent, window, cx| s.walk(&what, window, cx));
        let two = self.rooms.borrow().hall.is_some() && cx.displays().len() > 1;
        let size = self.play.read(cx).deck.size;
        let (room, deck) = (self.room.clone(), size);
        let over = canvas(
            move |b, _, _| room.set(b),
            move |b, (), window, _| {
                if let Some((x, y)) = spot {
                    let (x, y) = fit(deck, b, window.scale_factor()).at(x * deck.0, y * deck.1);
                    light(x, y, window);
                }
            },
        );
        let page = self
            .page(Some(now), cx)
            .id("now")
            .child(div().absolute().inset_0().child(over.size_full()))
            .children(veil.map(|w| {
                let ink = if w { gpui::black() } else { gpui::white() };
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(if w { gpui::white() } else { gpui::black() }.opacity(0.78))
                    .text_color(ink)
                    .child(words::covered())
            }))
            .on_mouse_move(cx.listener(Self::points))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.play.update(cx, |p, cx| {
                        p.light = None;
                        cx.notify();
                    })
                }),
            );
        let steps = self.play.read(cx).page().presses();
        let dots = (steps > 0).then(|| {
            let dot = |i: usize| div().size(px(7.)).rounded_full().bg(if i < now.1 { light_.accent } else { light_.faint.opacity(0.5) });
            div().flex().gap(px(5.)).children((0..steps.min(24)).map(dot))
        });
        let left = div().flex_1().min_w_0().flex().flex_col().gap(px(12.)).child(page).child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(button("before", words::page_back().to_owned(), false, light_).size(px(40.)).bg(light_.raised).on_click(does(Walk::Back)))
                .child(button("after", words::next_page().to_owned(), false, light_).size(px(40.)).bg(light_.raised).on_click(does(Walk::Next)))
                .child(div().px(px(8.)).text_size(px(15.)).child(words::page_of(count.0, count.1)))
                .children(dots)
                .child(div().flex_1())
                .child(
                    worded(
                        "dark",
                        if veil.is_some() { "sun" } else { "moon" },
                        if veil.is_some() { words::go_light() } else { words::go_dark() },
                        veil.is_some(),
                        light_,
                    )
                    .on_click(does(if veil.is_some() { Walk::Next } else { Walk::Cover { white: false } })),
                )
                .when(two, |d| {
                    d.child(worded("swap", "swap", words::swap_screens(), false, light_).on_click(cx.listener(|s, _, _, cx| {
                        let (play, rooms) = (s.play.clone(), s.rooms.clone());
                        cx.defer(move |cx| swap(&play, &rooms, cx));
                    })))
                }),
        );
        let has_notes = notes.iter().any(|n| !n.trim().is_empty());
        let said = notes.iter().map(|n| div().min_h(px(self.em * 0.7)).child(n.to_string()));
        let said = div()
            .id("said")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(self.em * 0.45))
            .text_size(px(self.em))
            .line_height(px(self.em * 1.5))
            .children(said)
            .when(!has_notes, |d| d.text_size(px(14.)).line_height(px(22.)).text_color(light_.faint).child(words::no_notes()));
        let label = |t: &str| div().text_size(px(13.)).text_color(light_.soft).child(t.to_owned());
        let wide = f32::from(window.viewport_size().width);
        let right = div()
            .w(px((wide * 0.36).clamp(250., 620.)))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(label(if next.is_some() { words::comes_next() } else { words::last_page() }))
            .children(next.map(|n| div().w(gpui::relative(if has_notes { 0.62 } else { 1. })).child(self.page(Some(n), cx))))
            .child(div().mt(px(10.)).flex().items_center().child(label(words::notes())).child(div().flex_1()).when(has_notes, |d| {
                d.child(letter("smaller-notes", 13., words::smaller(), light_).on_click(does(Walk::Closer(-1))))
                    .child(letter("larger-notes", 18., words::larger(), light_).on_click(does(Walk::Closer(1))))
            }))
            .child(said);
        let time = div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(
                div()
                    .id("begun")
                    .cursor_pointer()
                    .rounded(px(7.))
                    .px(px(8.))
                    .py(px(3.))
                    .hover(|d| d.bg(light_.hover))
                    .text_size(px(22.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(clock(begun))
                    .tooltip(crate::bar::hint(words::from_zero().to_owned(), light_))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.play.update(cx, |p, cx| {
                            p.begun = std::time::Instant::now();
                            cx.notify();
                        });
                    })),
            )
            .child(div().text_size(px(14.)).text_color(light_.soft).child(wall()));
        let bar = frame::bar(window, light_)
            .child(worded("stop", "close", words::stop_showing(), false, light_).on_click(does(Walk::Leave)))
            .child(time)
            .child(div().w(px(if frame::has_controls(window) { 0. } else { 100. })))
            .when(frame::has_controls(window), |d| d.child(frame::controls(light_)));
        let strip = self.strip(light_, cx);
        let inner = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(light_.desk)
            .font(face(FontWeight::NORMAL, false, true))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(light_.ink)
            .child(bar)
            .child(
                div()
                    .id("speaker")
                    .key_context("Hall")
                    .track_focus(&self.focus)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .on_action(cx.listener(Self::walk))
                    .on_key_down(cx.listener(Self::typed))
                    .child(div().flex_1().min_h_0().flex().gap(px(22.)).px(px(20.)).pt(px(6.)).pb(px(14.)).child(left).child(right))
                    .child(strip),
            )
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()));
        framed(inner, true, light_, window)
    }
}
