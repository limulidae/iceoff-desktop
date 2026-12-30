//! What those who watch see: the page, and nothing else. A few buttons come when the mouse moves, and go again.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, ScrollEvent, Styled, Subscription, Task, Window, canvas, div, hsla, prelude::*, px, svg, white,
};
use iceoff_slides::{Affine, Link};

use super::play::{Over, Play};
use super::{Rooms, Walk, fit, open_speaker, prepare, scene, small};
use crate::bar::{framed, pressable};
use crate::canvas::Canvas;
use crate::deck::leaf;
use crate::deck::paint::Easel;
use crate::deck::scene::{hit, wording};
use crate::field::{Field, Said};
use crate::frame;
use crate::look::{Light, face};
use crate::shelf::CloseWindow;
use crate::words;

/// How long the buttons stay after the mouse has moved.
const STAYS: Duration = Duration::from_millis(2200);

/// Which page is ready, and for how large a window.
type Ready = (super::At, [u32; 2]);

pub struct Hall {
    play: Entity<Play>,
    rooms: Rc<RefCell<Rooms>>,
    easel: Rc<Easel>,
    /// For the small pages, which are made beside everything else.
    little: Rc<Easel>,
    focus: FocusHandle,
    /// It is a window among others, and not the whole screen.
    inside: bool,
    moved: Option<Instant>,
    held: Option<(Point<Pixels>, bool)>,
    wheel: (f32, Instant),
    /// Where in the window pages are shown.
    room: Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    /// So much larger, around this part of the window.
    closer: (f32, (f32, f32)),
    finding: Option<Entity<Field>>,
    /// The page that had to be made ready last.
    ready: Rc<std::cell::Cell<Option<Ready>>>,
    hides: Option<Task<()>>,
    goes_on: Option<Task<()>>,
    waits_at: Option<super::At>,
    _heard: Vec<Subscription>,
}

impl Focusable for Hall {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Hall {
    pub fn new(play: Entity<Play>, rooms: Rc<RefCell<Rooms>>, inside: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let heard = vec![
            cx.observe_in(&play, window, |h, p, window, cx| {
                let all = p.read(cx).all;
                if all != h.finding.is_some() {
                    h.look_over(all, window, cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&play, window, |_, _, _: &Over, window, _| window.remove_window()),
        ];
        let last = play.clone();
        window.on_window_should_close(cx, move |_, cx| {
            last.update(cx, Play::leave);
            true
        });
        let easel = Easel::default();
        easel.pots.borrow_mut().at_once = true;
        Self {
            _heard: heard,
            closer: (1., (0.5, 0.5)),
            easel: Rc::new(easel),
            finding: None,
            focus,
            goes_on: None,
            held: None,
            hides: None,
            inside,
            little: Rc::default(),
            moved: None,
            play,
            ready: Rc::default(),
            room: Rc::default(),
            rooms,
            waits_at: None,
            wheel: (0., Instant::now()),
        }
    }

    fn look_over(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = on.then(|| {
            let field = cx.new(|cx| Field::new("", words::find_page(), Light::night(), cx));
            window.focus(&field.focus_handle(cx), cx);
            cx.subscribe_in(&field, window, |h, _, said: &Said, _, cx| match said {
                Said::Changed => cx.notify(),
                Said::Enter(_) => {
                    let first = h.matching(cx).first().copied();
                    h.play.update(cx, |p, cx| match first {
                        Some(i) => p.go(i, cx),
                        None => cx.notify(),
                    });
                }
                Said::Leave => h.play.update(cx, |p, cx| {
                    p.all = false;
                    cx.notify();
                }),
            })
            .detach();
            field
        });
        if !on {
            window.focus(&self.focus, cx);
        }
    }

    /// The pages in which what was typed stands, or that have this number.
    fn matching(&self, cx: &gpui::App) -> Vec<usize> {
        let deck = &self.play.read(cx).deck;
        let wanted = self.finding.as_ref().map(|f| f.read(cx).text().trim().to_lowercase()).unwrap_or_default();
        let all = 0..deck.pages.len();
        if wanted.is_empty() {
            return all.collect();
        }
        if let Ok(n) = wanted.parse::<usize>()
            && let Some(i) = n.checked_sub(deck.first as usize).filter(|i| *i < deck.pages.len())
        {
            return vec![i];
        }
        all.filter(|i| {
            let mut has = false;
            deck.pages[*i].things.iter().for_each(|t| {
                t.each(&mut |t| {
                    has |= match &t.what {
                        iceoff_slides::What::Table(t) => t.rows.iter().flat_map(|r| &r.cells).any(|c| c.body.text().to_lowercase().contains(&wanted)),
                        _ => t.body().is_some_and(|b| b.text().to_lowercase().contains(&wanted)),
                    };
                });
            });
            has || deck.pages[*i].notes.iter().any(|n| n.to_lowercase().contains(&wanted))
        })
        .collect()
    }

    fn walk(&mut self, what: &Walk, window: &mut Window, cx: &mut Context<Self>) {
        self.moved = None;
        match what {
            Walk::Closer(by) => self.come_closer(f32::from(*by) * 0.5, cx),
            Walk::Speaker => self.speaker(window, cx),
            Walk::Leave if self.closer.0 > 1. => {
                self.closer.0 = 1.;
                cx.notify();
            }
            _ => {
                if !matches!(what, Walk::Cover { .. }) {
                    self.closer.0 = 1.;
                }
                self.play.update(cx, |p, cx| p.walk(*what, cx));
            }
        }
    }

    fn come_closer(&mut self, by: f32, cx: &mut Context<Self>) {
        self.closer.0 = (self.closer.0 + by).clamp(1., 4.);
        cx.notify();
    }

    fn speaker(&mut self, window: &Window, cx: &mut Context<Self>) {
        let on = window.display(cx).map(|d| (d.id(), d.visible_bounds()));
        let (play, rooms) = (self.play.clone(), self.rooms.clone());
        cx.defer(move |cx| open_speaker(&play, &rooms, on, false, cx));
    }

    fn stirred(&mut self, cx: &mut Context<Self>) {
        self.moved = Some(Instant::now());
        self.hides = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAYS + Duration::from_millis(20)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        cx.notify();
    }

    /// Where the page lies in the window, and how large a point of it is.
    fn base(&self, window: &Window, cx: &gpui::App) -> Affine {
        fit(self.play.read(cx).deck.size, self.room.get(), window.scale_factor()).then(self.zoom())
    }

    fn zoom(&self) -> Affine {
        let (k, (x, y)) = self.closer;
        if k <= 1. {
            return Affine::default();
        }
        let r = self.room.get();
        let (x, y) = (f32::from(r.origin.x + r.size.width * x), f32::from(r.origin.y + r.size.height * y));
        Affine::moved(-x, -y).then(Affine::scaled(k, k)).then(Affine::moved(x, y))
    }

    /// Where a link under the mouse leads.
    fn link_at(&self, at: Point<Pixels>, window: &Window, cx: &gpui::App) -> Option<Link> {
        let p = self.play.read(cx);
        let page = p.page();
        let to = self.base(window, cx);
        let brush = leaf::brush(&self.easel, &p.deck, page, p.now.0, window.scale_factor());
        let h = hit(&brush, page, to, (at.x.into(), at.y.into()), window)?;
        if h.words
            && let Some(w) = wording(&brush, page, &h.target, to, window)
        {
            let (x, y) = w.by.back().at(at.x.into(), at.y.into());
            let spot = w.text.place(x, y);
            if let Some(l) = w.body.paras.get(spot.para).and_then(|q| q.look_at(spot.at).link.clone()) {
                return Some((*l).clone());
            }
        }
        let mut found = None;
        let mut all: &[iceoff_slides::Thing] = &[];
        for (i, id) in h.target.path.iter().enumerate() {
            let t = if i == 0 { page.thing(*id)? } else { all.iter().find(|t| t.id == *id)? };
            found = t.link.clone().or(found);
            if let iceoff_slides::What::Group(inside, _) = &t.what {
                all = inside;
            }
        }
        found.map(|l| (*l).clone())
    }

    fn pressed(&mut self, e: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.held = Some((e.position, false));
    }

    fn moves(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let r = self.room.get();
        let (x, y) = ((e.position.x - r.origin.x) / r.size.width.max(px(1.)), (e.position.y - r.origin.y) / r.size.height.max(px(1.)));
        self.closer.1 = (x.clamp(0., 1.), y.clamp(0., 1.));
        if let Some((from, far)) = &mut self.held {
            let d = e.position - *from;
            *far |= f32::from(d.x).hypot(f32::from(d.y)) > 6.;
            if *far {
                let (x, y) = self.base(window, cx).back().at(e.position.x.into(), e.position.y.into());
                self.play.update(cx, |p, cx| {
                    p.light = Some((x / p.deck.size.0, y / p.deck.size.1));
                    cx.notify();
                });
            }
            return;
        }
        self.stirred(cx);
    }

    fn let_go(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, far)) = self.held.take() else { return };
        if far {
            return self.play.update(cx, |p, cx| {
                p.light = None;
                cx.notify();
            });
        }
        let link = self.link_at(e.position, window, cx);
        self.closer.0 = 1.;
        self.play.update(cx, |p, cx| match link {
            Some(l) => p.follow(&l, cx),
            None => p.next(cx),
        });
    }

    fn wheels(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let by = f32::from(e.delta.pixel_delta(px(40.)).y);
        if e.modifiers.secondary(cx) {
            return self.come_closer(by / 160., cx);
        }
        // A finger that glides on is one turn, and not ten.
        if self.wheel.1.elapsed() < Duration::from_millis(350) {
            return;
        }
        self.wheel.0 += by;
        if self.wheel.0.abs() >= 30. {
            let on = self.wheel.0 < 0.;
            self.wheel = (0., Instant::now());
            self.play.update(cx, |p, cx| if on { p.next(cx) } else { p.back(cx) });
        }
    }

    fn typed(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.finding.is_none()
            && let Ok(n) = e.keystroke.key.parse::<usize>()
            && n < 10
        {
            self.play.update(cx, |p, _| p.type_digit(n));
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Option<Div> {
        let is_seen = self.moved.is_some_and(|m| m.elapsed() < STAYS) && self.finding.is_none();
        let light = Light::night();
        let (n, all) = self.play.read(cx).count();
        let one = |icon: &'static str, tip: &str, what: Walk| {
            crate::bar::button(icon, tip.to_owned(), false, light)
                .size(px(38.))
                .on_click(cx.listener(move |h, _, window, cx| h.walk(&what, window, cx)))
        };
        is_seen.then(|| {
            let bar = div()
                .occlude()
                .flex()
                .items_center()
                .gap(px(2.))
                .p(px(5.))
                .rounded(px(14.))
                .bg(hsla(0., 0., 0.09, 0.88))
                .text_color(white())
                .child(one("before", words::page_back(), Walk::Back))
                .child(div().min_w(px(64.)).flex().justify_center().text_size(px(14.)).child(format!("{n} / {all}")))
                .child(one("after", words::next_page(), Walk::Next))
                .child(div().w(px(1.)).h(px(20.)).mx(px(4.)).bg(white().opacity(0.18)))
                .child(one("all-pages", words::all_pages(), Walk::All))
                .child(one("notes", words::speaker(), Walk::Speaker))
                .child(one("close", words::stop_showing(), Walk::Leave));
            div().absolute().bottom(px(22.)).left_0().right_0().flex().justify_center().child(bar)
        })
    }

    /// All pages, side by side.
    fn overview(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = self.finding.clone()?;
        let p = self.play.read(cx);
        let (deck, now) = (p.deck.clone(), p.now.0);
        let wide = f32::from(window.viewport_size().width);
        let columns = ((wide - 80.) / 270.).floor().clamp(2., 6.);
        let one = ((wide - 96. - (columns - 1.) * 22.) / columns).floor();
        let high = (one * deck.size.1 / deck.size.0.max(1.)).round();
        let light = Light::night();
        let found = self.matching(cx);
        let none = found.is_empty();
        let view = cx.entity_id();
        let cards = found.into_iter().map(|i| {
            let on = i == now;
            div()
                .id(("page", i))
                .flex()
                .flex_col()
                .gap(px(7.))
                .cursor_pointer()
                .when(deck.pages[i].hidden, |d| d.opacity(0.45))
                .on_click(cx.listener(move |h, _, _, cx| h.play.update(cx, |p, cx| p.go(i, cx))))
                .child(
                    div()
                        .w(px(one))
                        .h(px(high))
                        .rounded(px(5.))
                        .overflow_hidden()
                        .border_2()
                        .border_color(if on { light.accent } else { gpui::transparent_black() })
                        .hover(|d| d.border_color(if on { light.accent } else { white().opacity(0.6) }))
                        .child(small(&deck, &self.little, i, view).size_full()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(white().opacity(if on { 0.95 } else { 0.6 }))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .w(px(one))
                        .child(format!("{}  {}", deck.first as usize + i, deck.pages[i].title().unwrap_or_default().replace('\n', " "))),
                )
        });
        let list = div().flex().flex_wrap().gap(px(22.)).px(px(48.)).pb(px(48.)).children(cards);
        let search = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .w(px(360.))
            .h(px(40.))
            .px(px(12.))
            .rounded(px(10.))
            .bg(white().opacity(0.1))
            .child(svg().path("find").size(px(20.)).flex_none().text_color(white().opacity(0.6)))
            .child(div().flex_1().min_w_0().child(field));
        let shown = div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .bg(hsla(0., 0., 0.08, 1.))
            .child(div().flex_none().flex().justify_center().py(px(26.)).child(search))
            .child(
                div()
                    .id("pages")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list)
                    .when(none, |d| d.child(div().flex().justify_center().text_color(white().opacity(0.6)).child(words::no_page()))),
            );
        Some(shown.into_any_element())
    }

    /// The light somebody points with.
    fn pointer(&self, to: Affine, cx: &gpui::App) -> Option<AnyElement> {
        let p = self.play.read(cx);
        let (x, y) = p.light?;
        let (x, y) = to.at(x * p.deck.size.0, y * p.deck.size.1);
        let drawing = canvas(|_, _, _| {}, move |_, (), window, _| light(x, y, window));
        Some(div().absolute().inset_0().child(drawing.size_full()).into_any_element())
    }

    /// The next page comes by itself, where nobody is to press.
    fn wait(&mut self, cx: &mut Context<Self>) {
        let p = self.play.read(cx);
        if self.waits_at == Some(p.now) {
            return;
        }
        self.waits_at = Some(p.now);
        self.goes_on = p.waits().map(|t| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(t).await;
                let _ = this.update(cx, |h, cx| h.play.update(cx, |p, cx| p.next(cx)));
            })
        });
    }
}

/// A red light, as a hand holds it.
pub fn light(x: f32, y: f32, window: &mut Window) {
    let red = |a: f32| hsla(0.01, 1., 0.56, a);
    for (r, ink) in [(26., red(0.10)), (19., red(0.14)), (13., red(0.25)), (8., red(1.)), (3., hsla(0., 0., 1., 0.85))] {
        let mut p = iceoff_slides::Pen::default();
        p.oval(x, y, r, r);
        window.path(&p.steps, None, ink);
    }
}

impl Render for Hall {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for old in self.easel.next().into_iter().chain(self.little.next()) {
            let _ = window.drop_image(old);
        }
        self.wait(cx);
        let p = self.play.read(cx);
        let (deck, layers, veil, moves, next) = (p.deck.clone(), p.layers(), p.veil, p.is_moving(), p.next_at());
        if moves {
            window.request_animation_frame();
        }
        let zoom = self.zoom();
        let ahead = next.filter(|_| !moves).map(|at| {
            let (deck, easel, ready) = (deck.clone(), self.easel.clone(), self.ready.clone());
            canvas(
                |_, _, _| {},
                move |b, (), window, cx| {
                    let key = (at, [b.size.width, b.size.height].map(|v| f32::from(v).to_bits()));
                    if ready.replace(Some(key)) != Some(key) {
                        prepare(&deck, &easel, at, b, window, cx);
                    }
                },
            )
            .absolute()
            .size_full()
        });
        let room = self.room.clone();
        let base = self.base(window, cx);
        let pointer = self.pointer(base, cx);
        let buttons = self.buttons(cx);
        let overview = self.overview(window, cx);
        let is_hand = self.held.is_none() && self.link_at(window.mouse_position(), window, cx).is_some();
        let shades = veil.map(|white_| div().absolute().inset_0().bg(if white_ { white() } else { gpui::black() }));
        let page = div()
            .id("hall")
            .when(self.finding.is_none(), |d| d.key_context("Hall"))
            .track_focus(&self.focus)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(gpui::black())
            .on_action(cx.listener(Self::walk))
            .on_key_down(cx.listener(Self::typed))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_down(MouseButton::Right, cx.listener(|h, _, window, cx| h.walk(&Walk::Back, window, cx)))
            .on_mouse_move(cx.listener(Self::moves))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::let_go))
            .on_scroll(cx.listener(Self::wheels))
            .when(is_hand, Styled::cursor_pointer)
            .child(canvas(move |b, _, _| room.set(b), |_, (), _, _| {}).absolute().size_full())
            .children(ahead)
            .child(div().absolute().inset_0().child(scene(&deck, &self.easel, layers, zoom)))
            .children(pointer)
            .children(shades)
            .children(buttons)
            .children(overview);
        let light = Light::night();
        let whole = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(gpui::black())
            .font(face(gpui::FontWeight::NORMAL, false, true))
            .text_size(px(14.))
            .line_height(px(20.))
            .on_action(cx.listener(|h, _: &CloseWindow, _, cx| h.play.update(cx, |p, cx| p.leave(cx))))
            .when(self.inside, |d| {
                let name = self.play.read(cx).name.clone();
                let title = div().flex_1().flex().justify_center().text_size(px(13.)).text_color(light.soft).child(name);
                let bar = frame::bar(window, light).bg(light.desk).child(title);
                d.child(bar.when(frame::has_controls(window), |d| d.child(frame::controls(light))))
            })
            .child(page);
        if self.inside { framed(whole, true, light, window) } else { whole.into_any_element() }
    }
}

/// A button with words on it, for the window of whoever speaks.
pub fn worded(id: &'static str, icon: &'static str, name: &str, on: bool, light: Light) -> gpui::Stateful<Div> {
    pressable(id, on, light)
        .h(px(36.))
        .px(px(11.))
        .gap(px(7.))
        .child(svg().path(icon).size(px(20.)).flex_none().text_color(if on { light.accent } else { light.ink.opacity(0.82) }))
        .child(name.to_owned())
}
