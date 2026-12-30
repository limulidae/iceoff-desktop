//! Pages on paper: each on a sheet of its own, several together, or with what is said to them.

use std::rc::Rc;

use gpui::{AnyElement, BoxShadow, Context, Entity, Focusable, FontWeight, ScrollEvent, Window, canvas, deferred, div, point, prelude::*, px, svg};
use iceoff_doc::{Rich, Role};
use iceoff_pdf as pdf;
use iceoff_press::{Job, Printer};
use iceoff_slides::{Affine, Deck, Pen};

use super::leaf::brush;
use super::paint::Easel;
use super::podium::Podium;
use crate::bar::pressable;
use crate::canvas::Canvas;
use crate::frame;
use crate::leaves::{Leaves, Making, language};
use crate::look::{Light, Setting, setting_of};
use crate::press::{self, Press, Wish};
use crate::set::{At, Way, Words};
use crate::words;

/// How pages lie on the paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    One,
    Four,
    Said,
}

/// A page on a sheet: which one, and where it lies there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    page: usize,
    x: f32,
    y: f32,
    /// How much smaller it is.
    k: f32,
}

/// What stands on a sheet of paper.
#[derive(Clone, Default)]
struct Leaf {
    pages: Vec<Laid>,
    said: Vec<(Rc<Words>, f32, f32)>,
}

pub struct Print {
    deck: Deck,
    size: (f32, f32),
    leaves: Vec<Leaf>,
    /// Around each page, where it does not fill the paper.
    framed: bool,
}

const EDGE: f32 = 36.;

fn paper(lies: bool) -> (f32, f32) {
    let (w, h) = if crate::look::is_letter() { (612., 792.) } else { (595.28, 841.89) };
    if lies { (h, w) } else { (w, h) }
}

impl Print {
    /// `alone` is for a file: each page is a page there, without any paper around it.
    pub fn new(deck: &Deck, how: How, alone: bool, window: &Window) -> Self {
        let shown: Vec<usize> = (0..deck.pages.len()).filter(|i| !deck.pages[*i].hidden).collect();
        let shown = if shown.is_empty() { (0..deck.pages.len()).collect() } else { shown };
        let (w, h) = deck.size;
        let lies = w >= h;
        let within = |x: f32, y: f32, wide: f32, high: f32, page: usize| {
            let k = (wide / w).min(high / h);
            Laid { k, page, x: x + (wide - w * k) / 2., y: y + (high - h * k) / 2. }
        };
        let (size, leaves) = match how {
            How::One if alone => {
                let one = |page| Leaf { pages: vec![Laid { k: 1., page, x: 0., y: 0. }], said: vec![] };
                (deck.size, shown.into_iter().map(one).collect())
            }
            How::One => {
                let (pw, ph) = paper(lies);
                // Printers leave a little free at each side.
                let one = |page| Leaf { pages: vec![within(14., 14., pw - 28., ph - 28., page)], said: vec![] };
                ((pw, ph), shown.into_iter().map(one).collect())
            }
            How::Four => {
                let (pw, ph) = paper(lies);
                let gap = 20.;
                let (cw, ch) = ((pw - 2. * EDGE - gap) / 2., (ph - 2. * EDGE - gap) / 2.);
                let four = |all: &[usize]| {
                    let at =
                        |(i, page): (usize, &usize)| within(EDGE + (i % 2) as f32 * (cw + gap), EDGE + (i / 2) as f32 * (ch + gap), cw, ch, *page);
                    Leaf { pages: all.iter().enumerate().map(at).collect(), said: vec![] }
                };
                ((pw, ph), shown.chunks(4).map(four).collect())
            }
            How::Said => {
                let size = paper(false);
                (size, shown.into_iter().flat_map(|p| said(deck, p, size, window)).collect())
            }
        };
        Self { deck: deck.clone(), framed: how != How::One, leaves, size }
    }

    /// `to` leads from the paper to where it is painted.
    fn paint(&self, easel: &Easel, nth: usize, to: Affine, dense: f32, canvas: &mut dyn Canvas) {
        let Some(leaf) = self.leaves.get(nth) else { return };
        let light = Light::paper();
        let (w, h) = self.deck.size;
        for l in &leaf.pages {
            let page = &self.deck.pages[l.page];
            let by = Affine::scaled(l.k, l.k).then(Affine::moved(l.x, l.y)).then(to);
            let [x, y, wide, high] = by.around([0., 0., w, h]);
            canvas
                .within(super::show::area([x, y, wide, high]), &mut |c| brush(easel, &self.deck, page, l.page, dense).page(&self.deck, page, by, c));
            if self.framed {
                let mut edge = Pen::default();
                edge.rect(0., 0., w, h);
                canvas.apart(true);
                canvas.path(&by.steps(&edge.steps), Some(px(0.6 * to.size())), light.line);
                canvas.apart(false);
            }
        }
        for (w, x, y) in &leaf.said {
            let (x, y) = to.at(*x, *y);
            w.paint(At { origin: point(px(x), px(y)), zoom: to.size() }, light.ink, &light, canvas);
        }
    }

    fn pages(&self, title: String) -> pdf::Pages {
        let words: Vec<String> =
            self.deck.pages.iter().flat_map(|p| p.things.iter().filter_map(|t| t.body().map(iceoff_slides::Body::text))).collect();
        pdf::Pages {
            id: title.clone(),
            language: language(words.iter().map(String::as_str)),
            pages: vec![pdf::Page::default(); self.leaves.len()],
            size: self.size,
            step: 1.,
            title,
            ..pdf::Pages::default()
        }
    }
}

/// A page with what is said to it below, and the rest of that on further sheets.
fn said(deck: &Deck, page: usize, (pw, ph): (f32, f32), window: &Window) -> Vec<Leaf> {
    let edge = 54.;
    let wide = pw - 2. * edge;
    let k = (wide / deck.size.0).min(ph * 0.42 / deck.size.1);
    let (x, high) = (edge + (wide - deck.size.0 * k) / 2., deck.size.1 * k);
    let mut made = vec![Leaf { pages: vec![Laid { k, page, x, y: edge }], said: vec![] }];
    let mut y = edge + high + 26.;
    let setting = Setting { line: 19., size: 11.5, ..setting_of(Role::Body) };
    let way = Way { balance: false, figures: false, fine: true, hang: false, margin: 0., width: wide };
    for text in deck.pages[page].notes.iter().flat_map(|n| n.split('\n')) {
        let w = Words::new(&Rich::plain(text), setting, &way, window);
        // One that is longer than a whole sheet begins on this one all the same.
        if y + w.height() > ph - edge && y > edge {
            made.push(Leaf::default());
            y = edge;
        }
        let h = w.height();
        if let Some(l) = made.last_mut() {
            l.said.push((Rc::new(w), edge, y));
        }
        y += h + 5.;
    }
    made
}

enum To {
    Pdf,
    Printer(Printer, Job),
}

/// The pages before they are printed.
pub struct Sheaf {
    press: Entity<Press>,
    all: Rc<Print>,
    easel: Rc<Easel>,
    at: usize,
    how: How,
    turned: f32,
    _heard: gpui::Subscription,
}

impl Sheaf {
    pub fn lit(&self, light: Light, cx: &mut gpui::App) {
        self.press.update(cx, |p, cx| p.lit(light, cx));
    }
}

impl Podium {
    pub fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu();
        let (deck, light, page) = {
            let s = self.stage().read(cx);
            (s.deck.clone(), s.light, s.page)
        };
        let all = Print::new(&deck, How::One, false, window);
        let at = all.leaves.iter().position(|l| l.pages.iter().any(|p| p.page == page)).unwrap_or(0);
        let press = cx.new(|cx| Press::new(self.name(cx), all.leaves.len(), None, light, cx));
        window.focus(&press.focus_handle(cx), cx);
        let heard = cx.subscribe_in(&press, window, |d, _, wish: &Wish, window, cx| match wish {
            Wish::Leave => d.no_print(window, cx),
            Wish::Pdf => d.put_out(To::Pdf, window, cx),
            Wish::Print(printer, job) => d.put_out(To::Printer(printer.clone(), job.clone()), window, cx),
            Wish::Turn(by) => d.turn_leaf(*by, cx),
        });
        let easel = Easel::default();
        easel.pots.borrow_mut().at_once = true;
        self.sheaf = Some(Sheaf { _heard: heard, all: Rc::new(all), at, easel: Rc::new(easel), how: How::One, press, turned: 0. });
        cx.notify();
    }

    fn no_print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheaf = None;
        window.focus(&self.stage().focus_handle(cx), cx);
        cx.notify();
    }

    fn turn_leaf(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.sheaf {
            s.at = s.at.saturating_add_signed(by).min(s.all.leaves.len() - 1);
        }
        cx.notify();
    }

    fn print_how(&mut self, how: How, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = &mut self.sheaf else { return };
        let page = s.all.leaves[s.at].pages.first().map_or(0, |p| p.page);
        let all = Print::new(&s.all.deck, how, false, window);
        let n = all.leaves.len();
        s.at = all.leaves.iter().rposition(|l| l.pages.first().is_some_and(|p| p.page <= page)).unwrap_or(0);
        (s.all, s.how) = (Rc::new(all), how);
        s.press.update(cx, |p, cx| p.has(n, cx));
        window.focus(&s.press.focus_handle(cx), cx);
        cx.notify();
    }

    /// Paints all pages, one after the other, and then writes or prints them.
    fn put_out(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sheaf.take() else { return };
        window.focus(&self.stage().focus_handle(cx), cx);
        let all = if matches!(to, To::Pdf) && s.how == How::One { Rc::new(Print::new(&s.all.deck, s.how, true, window)) } else { s.all };
        let title = self.name(cx);
        let count = all.leaves.len();
        self.say(words::making_pages(0, count), cx);
        self.printing = Some(cx.spawn_in(window, async move |this, cx| {
            let easel = Easel::default();
            easel.pots.borrow_mut().at_once = true;
            let mut making = Making::default();
            making.made = all.pages(title.clone());
            // Two points of a picture for each of a page is what is seen on paper, and no more than that.
            let dense = (3200. / all.deck.size.0.max(all.deck.size.1)).clamp(1., 3.);
            let mut told = std::time::Instant::now();
            for k in 0..count {
                // First it says so, and only then is it busy.
                cx.background_executor().timer(std::time::Duration::from_millis(8)).await;
                let went = this.update_in(cx, |d, window, cx| {
                    let deck = &all.deck;
                    for p in &all.leaves[k].pages {
                        if let Some(name) = deck.pages[p.page].title() {
                            making.made.chapters.push(pdf::Chapter { depth: 0, name, page: k, y: 0. });
                        }
                    }
                    let mut paper = Leaves::new(&mut making, window);
                    paper.fixed = Some((k, 0.));
                    all.paint(&easel, k, Affine::default(), dense, &mut paper);
                    easel.next();
                    if told.elapsed().as_millis() > 300 {
                        told = std::time::Instant::now();
                        d.say(words::making_pages(k + 1, count), cx);
                    }
                });
                if went.is_err() {
                    return;
                }
            }
            let draft = making.done();
            match to {
                To::Printer(printer, job) => {
                    let went = press::send(draft, printer, job, cx).await;
                    let _ = this.update(cx, |d, cx| d.say(went, cx));
                }
                To::Pdf => {
                    let Ok(path) = this.update(cx, |d, _| d.path().map(std::path::Path::to_owned)) else { return };
                    let id = crate::store::id_of(path.as_deref());
                    let made = cx.background_spawn(async move { crate::store::put_pdf(path.as_deref(), &title, &id, &draft.write()?) }).await;
                    let _ = this.update(cx, |d, cx| match made {
                        Ok(path) => d.tell(path, cx),
                        Err(e) => {
                            eprintln!("iceoff: no PDF: {e}");
                            d.say(words::no_pdf(), cx);
                        }
                    });
                }
            }
        }));
        cx.notify();
    }

    pub fn sheaf(&self, light: Light, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        const ASKS: f32 = 324.;
        let s = self.sheaf.as_ref()?;
        let all = window.viewport_size();
        let (wide, high) = ((f32::from(all.width) - 70.).clamp(480., 1080.), (f32::from(all.height) - 90.).clamp(320., 720.));
        let count = s.all.leaves.len();
        let foot = if count > 1 { 46. } else { 0. };
        let (w, h) = s.all.size;
        let one = ((wide - ASKS - 56.) / w).min((high - foot - 52.) / h);
        let (print, easel, at) = (s.all.clone(), s.easel.clone(), s.at);
        let drawing = canvas(
            |_, _, _| (),
            move |b, (), window, _| {
                let k = f32::from(b.size.width) / print.size.0;
                let to = Affine::scaled(k, k).then(Affine::moved(b.origin.x.into(), b.origin.y.into()));
                print.paint(&easel, at, to, window.scale_factor(), window);
            },
        );
        let page = div()
            .w(px((w * one).round()))
            .h(px((h * one).round()))
            .bg(gpui::white())
            .shadow(vec![BoxShadow { blur_radius: px(18.), color: light.shadow, inset: false, offset: point(px(0.), px(4.)), spread_radius: px(0.) }])
            .child(drawing.size_full());
        let step = |id: &'static str, icon: &'static str, on: bool, by: isize| {
            pressable(id, false, light)
                .size(px(30.))
                .justify_center()
                .child(svg().path(icon).size(px(18.)).text_color(if on { light.ink.opacity(0.8) } else { light.faint.opacity(0.5) }))
                .on_click(cx.listener(move |d, _, _, cx| d.turn_leaf(by, cx)))
        };
        let number = div().min_w(px(64.)).flex().justify_center().text_size(px(13.)).text_color(light.soft).child(format!("{} / {count}", at + 1));
        let nav = div().h(px(foot)).flex().items_center().gap(px(4.)).child(step("leaf-before", "before", at > 0, -1)).child(number).child(step(
            "leaf-after",
            "after",
            at + 1 < count,
            1,
        ));
        let look = div()
            .id("leaf")
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(light.desk)
            .rounded_l(px(11.))
            .child(div().flex_1().flex().items_center().justify_center().child(page))
            .when(count > 1, |d| d.child(nav))
            .on_scroll(cx.listener(|d, e: &ScrollEvent, _, cx| {
                let Some(s) = &mut d.sheaf else { return };
                s.turned -= f32::from(e.delta.pixel_delta(px(40.)).y);
                if s.turned.abs() >= 60. {
                    let by = if s.turned > 0. { 1 } else { -1 };
                    s.turned = 0.;
                    d.turn_leaf(by, cx);
                }
            }));
        let has_notes = s.all.deck.pages.iter().any(|p| !p.notes.is_empty());
        let mut hows = vec![(How::One, words::one_a_sheet())];
        if s.all.deck.pages.len() > 1 {
            hows.push((How::Four, words::four_a_sheet()));
        }
        if has_notes {
            hows.push((How::Said, words::with_notes()));
        }
        let choices: Vec<_> = hows
            .into_iter()
            .enumerate()
            .map(|(i, (how, name))| {
                let on = how == s.how;
                let dot = div().size(px(16.)).rounded(px(8.)).flex_none().border_color(if on { light.accent } else { light.faint });
                pressable("how", on, light)
                    .id(("how", i))
                    .w_full()
                    .h(px(34.))
                    .px(px(10.))
                    .gap(px(10.))
                    .child(if on { dot.border_5() } else { dot.border_1() })
                    .child(name)
                    .on_click(cx.listener(move |d, _, window, cx| d.print_how(how, window, cx)))
            })
            .collect();
        let ask = div()
            .w(px(ASKS))
            .flex_none()
            .p(px(6.))
            .flex()
            .flex_col()
            .justify_between()
            .child(div().when(choices.len() > 1, |d| {
                let head = div().px(px(10.)).h(px(30.)).flex().items_center().font_weight(FontWeight::SEMIBOLD).child(words::on_paper());
                d.child(div().p(px(6.)).child(head).children(choices)).child(div().h(px(1.)).mx(px(15.)).my(px(2.)).bg(light.line))
            }))
            .child(div().flex_1().child(s.press.clone()));
        let card = frame::card(div(), light).w(px(wide)).h(px(high)).flex().child(look).child(ask);
        let over = div()
            .occlude()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(if light.night { 0.5 } else { 0.28 }))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|d, _, window, cx| d.no_print(window, cx)))
            .child(card.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()));
        Some(deferred(over).into_any_element())
    }
}
