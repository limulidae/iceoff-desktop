//! All pages, small, one below the other: to see where one is, to go somewhere else, and to put them in another order.

use gpui::{
    App, Bounds, ContentMask, CursorStyle, Element, ElementId, Entity, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, TextAlign, TextRun, Window, fill, point, px, relative,
    size,
};
use iceoff_slides::Affine;

use super::leaf;
use super::stage::{Hold, Stage, Told};
use crate::look::face;

pub struct Strip {
    pub stage: Entity<Stage>,
}

/// How wide the strip is, and in it the pages.
pub const WIDE: f32 = 204.;
const LEFT: f32 = 34.;
const PAGE: f32 = WIDE - LEFT - 16.;
const GAP: f32 = 14.;
const TOP: f32 = 16.;
/// The button for one more, under the last.
const MORE: f32 = 34.;

impl Stage {
    fn small(&self) -> f32 {
        (PAGE * self.deck.size.1 / self.deck.size.0.max(1.)).round()
    }

    fn strip_high(&self) -> f32 {
        TOP * 2. + self.deck.pages.len() as f32 * (self.small() + GAP) + MORE
    }

    pub fn scroll_strip(&mut self, to: f32) {
        let most = (self.strip_high() - f32::from(self.strip.size.height)).max(0.);
        self.strip_at = to.clamp(0., most);
    }

    pub fn show_in_strip(&mut self) {
        let (h, room) = (self.small(), f32::from(self.strip.size.height));
        if room < 1. {
            return;
        }
        let top = TOP + self.page as f32 * (h + GAP);
        self.scroll_strip(self.strip_at.max(top + h + TOP - room).min(top - TOP));
    }

    fn small_page(&self, i: usize) -> Bounds<Pixels> {
        let h = self.small();
        let y = TOP + i as f32 * (h + GAP) - self.strip_at;
        Bounds::new(self.strip.origin + point(px(LEFT), px(y)), size(px(PAGE), px(h)))
    }

    fn page_at(&self, p: Point<Pixels>) -> Option<usize> {
        (0..self.deck.pages.len()).find(|i| {
            let b = self.small_page(*i);
            p.y >= b.top() - px(GAP / 2.) && p.y < b.bottom() + px(GAP / 2.)
        })
    }

    /// Where one more page is made.
    fn more(&self) -> Bounds<Pixels> {
        let y = TOP + self.deck.pages.len() as f32 * (self.small() + GAP) - self.strip_at;
        Bounds::new(self.strip.origin + point(px(LEFT), px(y)), size(px(PAGE), px(MORE)))
    }

    /// Before which page something would go that is let go here.
    pub fn page_before(&self, p: Point<Pixels>) -> usize {
        (0..self.deck.pages.len()).position(|i| p.y < self.small_page(i).center().y).unwrap_or(self.deck.pages.len())
    }
}

impl Strip {
    fn draw(stage: &Entity<Stage>, window: &mut Window, cx: &mut App) {
        let s = stage.read(cx);
        let mut numbers = vec![];
        let light = s.light;
        let focused = s.on_strip && s.focus.is_focused(window);
        for (i, page) in s.deck.pages.iter().enumerate() {
            let b = s.small_page(i);
            if b.bottom() < s.strip.top() - px(8.) || b.top() > s.strip.bottom() + px(8.) {
                continue;
            }
            let is_now = i == s.page;
            let carried = matches!(&s.hold, Some(Hold::Page { id, to: Some(_), .. }) if *id == page.id);
            if is_now {
                let ring = Bounds::new(b.origin - point(px(4.), px(4.)), b.size + size(px(8.), px(8.)));
                let ink = if focused { light.accent } else { light.accent.opacity(0.7) };
                window.paint_quad(fill(ring, gpui::transparent_black()).corner_radii(px(6.)).border_widths(px(2.)).border_color(ink));
            }
            let edge = Bounds::new(b.origin - point(px(1.), px(1.)), b.size + size(px(2.), px(2.)));
            window.paint_quad(fill(edge, light.line));
            let k = f32::from(b.size.width) / s.deck.size.0.max(1.);
            let to = Affine::scaled(k, k).then(Affine::moved(b.origin.x.into(), b.origin.y.into()));
            window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
                leaf::brush(&s.easel, &s.deck, page, i, window.scale_factor()).page(&s.deck, page, to, window);
                if page.hidden || carried {
                    window.paint_quad(fill(b, light.desk.opacity(0.62)));
                }
            });
            let number = (s.deck.first as usize + i).to_string();
            let font = face(if is_now { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL }, false, false);
            let ink = if is_now { light.accent } else { light.faint };
            let run = TextRun { background_color: None, color: ink, font, len: number.len(), strikethrough: None, underline: None };
            let line = window.text_system().shape_line(number.into(), px(11.5), &[run], None);
            let (wide, x) = (line.width(), b.left() - px(10.) - line.width());
            numbers.push((line, point(x, b.top() - px(1.))));
            if !s.worry(i).is_none() && s.asking.is_none() {
                // There is something to look at.
                let dot = Bounds::new(point(x + wide / 2. - px(3.5), b.top() + px(21.)), size(px(7.), px(7.)));
                window.paint_quad(fill(dot, light.wet).corner_radii(px(3.5)));
            }
            if page.hidden {
                // Not shown to anybody: its number is struck out.
                window.paint_quad(fill(Bounds::new(point(x - px(2.), b.top() + px(6.5)), size(wide + px(4.), px(1.2))), ink));
            }
        }
        if let Some(Hold::Page { to: Some(to), .. }) = &s.hold {
            let y = if *to < s.deck.pages.len() { s.small_page(*to).top() } else { s.small_page(to - 1).bottom() + px(GAP) } - px(GAP / 2. + 1.);
            let b = Bounds::new(point(s.strip.left() + px(LEFT - 6.), y), size(px(PAGE + 12.), px(2.5)));
            window.paint_quad(fill(b, light.accent).corner_radii(px(1.2)));
        }
        let more = s.more();
        let is_on = s.strip.contains(&s.mouse) && more.contains(&s.mouse);
        let ink = if is_on { light.accent } else { light.faint };
        window.paint_quad(fill(more, if is_on { light.on } else { light.ink.opacity(0.035) }).corner_radii(px(6.)));
        for (w, h) in [(13., 1.5), (1.5, 13.)] {
            window.paint_quad(fill(Bounds::new(more.center() - point(px(w / 2.), px(h / 2.)), size(px(w), px(h))), ink));
        }
        // Where one is in all of it.
        let (all, room) = (s.strip_high(), f32::from(s.strip.size.height));
        if all > room && s.strip.contains(&s.mouse) {
            let h = (room * room / all).max(30.);
            let y = s.strip_at / (all - room) * (room - h);
            let b = Bounds::new(s.strip.origin + point(px(WIDE - 7.), px(y)), size(px(4.), px(h)));
            window.paint_quad(fill(b, light.faint.opacity(0.5)).corner_radii(px(2.)));
        }
        for (line, at) in numbers {
            let _ = line.paint(at, px(16.), TextAlign::Left, None, window, cx);
        }
    }

    fn hear(&self, hitbox: &Hitbox, window: &mut Window) {
        window.set_cursor_style(CursorStyle::Arrow, hitbox);
        let (stage, own) = (self.stage.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || !own.is_hovered(window) {
                return;
            }
            stage.update(cx, |s, cx| {
                window.prevent_default();
                window.focus(&s.focus.clone(), cx);
                if e.button == MouseButton::Left && s.more().contains(&e.position) {
                    let last = s.deck.pages.len() - 1;
                    s.open(last, cx);
                    return s.new_page(cx);
                }
                if let Some(i) = s.page_at(e.position) {
                    if i != s.page || s.typing.is_some() || !s.picked.is_empty() {
                        let at = s.strip_at;
                        s.open(i, cx);
                        // What was pressed doesn't run away from under the mouse.
                        s.scroll_strip(at);
                    }
                    s.on_strip = true;
                    if e.button == MouseButton::Left {
                        s.hold = Some(Hold::Page { from: e.position, id: s.deck.pages[i].id, to: None });
                    }
                }
                if e.button == MouseButton::Right {
                    s.on_strip = true;
                    cx.emit(Told::Menu(e.position));
                }
                cx.notify();
            });
            cx.stop_propagation();
        });
        let (stage, own) = (self.stage.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            stage.update(cx, |s, cx| {
                if matches!(s.hold, Some(Hold::Page { .. })) {
                    if e.dragging() {
                        // At its ends the strip goes on by itself.
                        let (y, top, bottom) = (e.position.y, s.strip.top(), s.strip.bottom());
                        let by = if y < top + px(24.) {
                            -12.
                        } else if y > bottom - px(24.) {
                            12.
                        } else {
                            0.
                        };
                        s.scroll_strip(s.strip_at + by);
                        s.drag(e.position, false, false, window, cx);
                    } else {
                        s.let_go(e.position, window, cx);
                    }
                } else {
                    let seen = |s: &Stage| (s.strip.contains(&s.mouse), s.more().contains(&s.mouse));
                    let was = seen(s);
                    if own.is_hovered(window) || was.0 {
                        s.mouse = e.position;
                        if was != seen(s) {
                            cx.notify();
                        }
                    }
                }
            });
        });
        let (stage, own) = (self.stage.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
            if !phase.bubble() || !own.is_hovered(window) {
                return;
            }
            stage.update(cx, |s, cx| {
                s.scroll_strip(s.strip_at - f32::from(e.delta.pixel_delta(px(40.)).y));
                cx.notify();
            });
            cx.stop_propagation();
        });
        let stage = self.stage.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase.bubble() && matches!(stage.read(cx).hold, Some(Hold::Page { .. })) {
                stage.update(cx, |s, cx| s.let_go(e.position, window, cx));
            }
        });
    }
}

impl Element for Strip {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.stage.update(cx, |s, _| {
            s.strip = bounds;
            s.scroll_strip(s.strip_at);
        });
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| Self::draw(&self.stage, window, cx));
        self.hear(hitbox, window);
    }
}
