//! The pages of a workbook before they are printed: as they will be, with nothing to set but which sheets.

use std::path::Path;
use std::rc::Rc;

use gpui::{AnyElement, BoxShadow, Context, Entity, Focusable, FontWeight, ScrollEvent, Window, canvas, deferred, div, point, prelude::*, px, svg};
use iceoff_calc::Area;
use iceoff_press::{Job, Printer};

use super::Board;
use super::cells::Cells;
use super::leaf::{Print, Work};
use crate::bar::pressable;
use crate::frame;
use crate::look::Light;
use crate::press::{self, Press, Wish};
use crate::shelf;
use crate::words;

/// What of a workbook is to be printed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Which {
    This,
    All,
    Chosen(Area),
}

pub struct Sheaf {
    press: Entity<Press>,
    /// The workbook as it was when it was asked for, on a white sheet of paper.
    cells: Entity<Cells>,
    all: Rc<Print>,
    at: usize,
    title: String,
    which: Which,
    choices: Vec<Which>,
    /// How far the wheel has turned towards the next page.
    turned: f32,
    _heard: gpui::Subscription,
}

impl Sheaf {
    pub fn lit(&self, light: Light, cx: &mut gpui::App) {
        self.press.update(cx, |p, cx| p.lit(light, cx));
    }
}

enum To {
    Pdf,
    Printer(Printer, Job),
}

impl Board {
    fn arranged(cells: &Entity<Cells>, sheet: u32, which: Which, window: &Window, cx: &mut Context<Self>) -> Print {
        cells.update(cx, |c, _| {
            let sheets: Vec<u32> = match which {
                Which::All => c.book.sheets().iter().filter(|s| !s.hidden && !s.is_other).map(|s| s.id).collect(),
                _ => vec![sheet],
            };
            c.arrange(&sheets, if let Which::Chosen(a) = which { Some(a) } else { None }, window)
        })
    }

    pub fn print(&mut self, _: &shelf::Print, window: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        let title = self.name(cx);
        let (book, sheet, chosen, light) = {
            let c = self.cells.read(cx);
            (c.book.clone(), c.sheet, c.chosen(), c.light)
        };
        let used = book.sheet(sheet).and_then(iceoff_calc::Sheet::used);
        let mut choices = vec![Which::This];
        if book.sheets().iter().filter(|s| !s.hidden && !s.is_other && (s.used().is_some() || !s.drawings.is_empty())).count() > 1 {
            choices.push(Which::All);
        }
        if let Some(a) = used.and_then(|u| chosen.within(&u)).filter(|a| a.rows() > 1 && Some(*a) != used) {
            choices.push(Which::Chosen(a));
        }
        let cells = cx.new(|cx| Cells::new(book, Light::paper(), cx));
        let mut which = Which::This;
        let mut all = Self::arranged(&cells, sheet, which, window, cx);
        if all.leaves.is_empty() && choices.contains(&Which::All) {
            which = Which::All;
            all = Self::arranged(&cells, sheet, which, window, cx);
        }
        if all.leaves.is_empty() {
            return self.say(words::nothing_yet(), cx);
        }
        let press = cx.new(|cx| Press::new(title.clone(), all.leaves.len(), None, light, cx));
        window.focus(&press.focus_handle(cx), cx);
        let heard = cx.subscribe_in(&press, window, |d, _, wish: &Wish, window, cx| match wish {
            Wish::Leave => d.no_print(window, cx),
            Wish::Pdf => d.put_out(To::Pdf, window, cx),
            Wish::Print(printer, job) => d.put_out(To::Printer(printer.clone(), job.clone()), window, cx),
            Wish::Turn(by) => d.turn_leaf(*by, cx),
        });
        self.open = None;
        self.sheaf = Some(Sheaf { _heard: heard, all: Rc::new(all), at: 0, cells, choices, press, title, turned: 0., which });
        cx.notify();
    }

    pub fn no_print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheaf = None;
        window.focus(&self.cells.focus_handle(cx), cx);
        cx.notify();
    }

    fn turn_leaf(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.sheaf {
            s.at = s.at.saturating_add_signed(by).min(s.all.leaves.len() - 1);
        }
        cx.notify();
    }

    fn print_which(&mut self, which: Which, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = self.cells.read(cx).sheet;
        let Some(cells) = self.sheaf.as_ref().map(|s| s.cells.clone()) else { return };
        let all = Self::arranged(&cells, sheet, which, window, cx);
        let Some(s) = &mut self.sheaf else { return };
        if !all.leaves.is_empty() {
            let n = all.leaves.len();
            (s.all, s.at, s.which) = (Rc::new(all), 0, which);
            s.press.update(cx, |p, cx| p.has(n, cx));
        }
        window.focus(&s.press.focus_handle(cx), cx);
        cx.notify();
    }

    /// Paints all pages, a few at a time, and then writes or prints them.
    fn put_out(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sheaf.take() else { return };
        window.focus(&self.cells.focus_handle(cx), cx);
        let id = crate::store::id_of(self.path());
        let mut work = Work::new((*s.all).clone(), s.title.clone(), id.clone(), s.cells.read(cx));
        let (cells, title) = (s.cells, s.title);
        self.say(words::making_pages(0, s.all.leaves.len()), cx);
        self.printing = Some(cx.spawn_in(window, async move |this, cx| {
            let mut told = std::time::Instant::now();
            loop {
                // First it says so, and only then is it busy.
                cx.background_executor().timer(std::time::Duration::from_millis(12)).await;
                let Ok((done, count)) = cells.update_in(cx, |c, window, _| work.go_on(c, window)) else { return };
                if done == count {
                    break;
                }
                if told.elapsed().as_millis() > 300 {
                    told = std::time::Instant::now();
                    let _ = this.update(cx, |d, cx| d.say(words::making_pages(done, count), cx));
                }
            }
            let draft = work.done();
            match to {
                To::Printer(printer, job) => {
                    let went = press::send(draft, printer, job, cx).await;
                    let _ = this.update(cx, |d, cx| d.say(went, cx));
                }
                To::Pdf => {
                    let Ok(path) = this.update(cx, |d, _| d.path.clone()) else { return };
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

    /// Writes the sheet that is shown as plain text beside the workbook, for programs that take nothing else.
    pub fn put_text(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        self.save(cx);
        let (name, folder) = (self.name(cx), self.path.as_deref().and_then(Path::parent).map_or_else(crate::store::folder, Path::to_owned));
        let c = self.cells.read(cx);
        if c.s().used().is_none() {
            return self.say(words::nothing_yet(), cx);
        }
        let several = c.book.sheets().iter().filter(|s| !s.is_other).count() > 1;
        let name = if several { format!("{name} {}", c.s().name) } else { name };
        let path = crate::store::free(&folder, &crate::store::file_name(&name), "csv", |_| false);
        let made = iceoff_excel::others::as_text(&c.book, c.sheet).and_then(|t| Ok(crate::store::put(&path, &t)?));
        match made {
            Ok(()) => self.tell(path, cx),
            Err(e) => {
                eprintln!("iceoff: no CSV: {e:#}");
                self.say(words::not_saved(), cx);
            }
        }
    }

    fn tell(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.sorry = None;
        self.made = Some(path);
        self.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(15)).await;
            let _ = this.update(cx, |d, cx| {
                d.made = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// What was just made, at the foot of the window.
    pub fn made(&self, light: Light, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let this = cx.weak_entity();
        let card = press::made(self.made.as_deref()?, 0, light, move |_, cx| {
            let _ = this.update(cx, |d, cx| {
                d.made = None;
                cx.notify();
            });
        });
        Some(div().absolute().bottom(px(super::FOOT + 14.)).left_0().right_0().flex().justify_center().child(card))
    }

    pub fn sheaf(&self, light: Light, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        const ASKS: f32 = 324.;
        let s = self.sheaf.as_ref()?;
        let all = window.viewport_size();
        let (wide, high) = ((f32::from(all.width) - 70.).clamp(480., 1040.), (f32::from(all.height) - 90.).clamp(320., 780.));
        // The page as large as there is room for it.
        let count = s.all.leaves.len();
        let foot = if count > 1 { 46. } else { 0. };
        let (w, h) = s.all.size(s.at);
        let one = ((wide - ASKS - 56.) / w).min((high - foot - 52.) / h);
        let (cells, pages, at, title) = (s.cells.clone(), s.all.clone(), s.at, s.title.clone());
        let page = div()
            .w(px((w * one).round()))
            .h(px((h * one).round()))
            .bg(gpui::white())
            .shadow(vec![BoxShadow { blur_radius: px(18.), color: light.shadow, inset: false, offset: point(px(0.), px(4.)), spread_radius: px(0.) }])
            .child(canvas(|_, _, _| (), move |b, (), window, cx| cells.update(cx, |c, _| c.look_at(&pages, at, &title, b, window))).size_full());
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
        let sheets = s.all.parts.iter().map(|p| p.sheet).collect::<std::collections::HashSet<_>>().len();
        let choices = s.choices.iter().enumerate().map(|(i, w)| {
            let (on, which) = (*w == s.which, *w);
            let dot = div().size(px(16.)).rounded(px(8.)).flex_none().border_color(if on { light.accent } else { light.faint });
            let name = match w {
                Which::This => self.cells.read(cx).s().name.to_string(),
                Which::All => words::all_sheets(),
                Which::Chosen(a) => words::chosen_cells(&a.to_string()),
            };
            pressable("which", on, light)
                .id(("which", i))
                .w_full()
                .h(px(34.))
                .px(px(10.))
                .gap(px(10.))
                .child(if on { dot.border_5() } else { dot.border_1() })
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
                .when(on && *w == Which::All, |d| d.child(div().text_size(px(12.5)).text_color(light.faint).child(sheets.to_string())))
                .on_click(cx.listener(move |d, _, window, cx| d.print_which(which, window, cx)))
        });
        let choices: Vec<_> = choices.collect();
        let ask = div()
            .w(px(ASKS))
            .flex_none()
            .p(px(6.))
            .flex()
            .flex_col()
            .justify_between()
            .child(div().when(choices.len() > 1, |d| {
                d.child(
                    div()
                        .p(px(6.))
                        .child(div().px(px(10.)).h(px(30.)).flex().items_center().font_weight(FontWeight::SEMIBOLD).child(words::print_what()))
                        .children(choices),
                )
                .child(div().h(px(1.)).mx(px(15.)).my(px(2.)).bg(light.line))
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
