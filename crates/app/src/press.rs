//! Asks how something is to be printed: which printer, how often, and on how many sides. Nothing else has to be decided before a page can
//! come out.

use gpui::{App, Context, Div, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement, Render, Window, div, prelude::*, px, svg};
use iceoff_press::{Job, Printer};

use crate::bar::pressable;
use crate::leaves::Draft;
use crate::look::Light;
use crate::words;

pub enum Wish {
    Leave,
    Pdf,
    Print(Printer, Job),
    /// Other pages are to be looked at: so many further on.
    Turn(isize),
}

pub struct Press {
    title: String,
    pages: usize,
    /// None as long as they are looked for.
    printers: Option<Vec<Printer>>,
    which: usize,
    copies: u16,
    both_sides: bool,
    /// What should be known before it is printed.
    note: Option<String>,
    focus: FocusHandle,
    light: Light,
}

impl EventEmitter<Wish> for Press {}

impl Focusable for Press {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// A button that says what will be done, in the colour of what matters.
fn main_button(id: &'static str, name: &'static str, light: Light) -> gpui::Stateful<Div> {
    pressable(id, true, light)
        .h(px(32.))
        .px(px(20.))
        .rounded(px(9.))
        .bg(light.accent)
        .text_color(light.sheet)
        .font_weight(FontWeight::MEDIUM)
        .hover(move |s| s.bg(light.accent.opacity(0.88)))
        .child(name)
}

impl Press {
    pub fn new(title: String, pages: usize, note: Option<String>, light: Light, cx: &mut Context<Self>) -> Self {
        let found = cx.background_spawn(async { iceoff_press::printers() });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |p, cx| {
                p.printers = Some(found);
                cx.notify();
            });
        })
        .detach();
        Self { both_sides: false, copies: 1, focus: cx.focus_handle(), light, note, pages, printers: None, title, which: 0 }
    }

    pub fn has(&mut self, pages: usize, cx: &mut Context<Self>) {
        self.pages = pages;
        cx.notify();
    }

    pub fn lit(&mut self, light: Light, cx: &mut Context<Self>) {
        self.light = light;
        cx.notify();
    }

    fn go(&self, cx: &mut Context<Self>) {
        let Some(printer) = self.printers.as_ref().and_then(|all| all.get(self.which)).cloned() else { return };
        let both_sides = self.both_sides && printer.both_sides && self.pages > 1;
        let job = Job { both_sides, copies: self.copies, printer: printer.id.clone(), title: self.title.clone() };
        cx.emit(Wish::Print(printer, job));
    }
}

/// Sends pages to a printer, and says in a few words how that went.
pub async fn send(draft: Draft, printer: Printer, job: Job, cx: &mut gpui::AsyncApp) -> String {
    match cx.background_spawn(async move { iceoff_press::print(&draft.write()?, &job) }).await {
        Ok(()) => words::sent(&printer.name),
        Err(e) => {
            eprintln!("iceoff: not printed: {e}");
            words::not_printed().to_owned()
        }
    }
}

impl Render for Press {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = self.light;
        let row = || div().w_full().h(px(34.)).px(px(10.)).flex().items_center().gap(px(8.));
        let head = row()
            .h(px(30.))
            .justify_between()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(words::print_it()))
            .child(div().text_size(px(12.5)).text_color(light.faint).child(words::pages(self.pages)));
        let keys = cx.listener(|p: &mut Self, e: &gpui::KeyDownEvent, _, cx| match &*e.keystroke.key {
            "enter" => p.go(cx),
            "escape" => cx.emit(Wish::Leave),
            "left" | "up" | "pageup" => cx.emit(Wish::Turn(-1)),
            "right" | "down" | "pagedown" | "space" => cx.emit(Wish::Turn(1)),
            "home" => cx.emit(Wish::Turn(isize::MIN / 2)),
            "end" => cx.emit(Wish::Turn(isize::MAX / 2)),
            _ => {}
        });
        let made = div().w(px(312.)).p(px(6.)).track_focus(&self.focus).on_key_down(keys).child(head).when_some(self.note.clone(), |d, note| {
            d.child(div().px(px(10.)).pb(px(6.)).text_size(px(12.5)).line_height(px(18.)).text_color(light.wet).child(note))
        });
        let pdf = |alone: bool| {
            let one = if alone {
                main_button("instead", words::make_pdf(), light)
            } else {
                pressable("instead", false, light).h(px(32.)).px(px(12.)).text_color(light.soft).child(words::make_pdf())
            };
            one.on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Pdf)))
        };
        let foot = || div().flex().items_center().justify_end().gap(px(4.)).pt(px(8.)).pb(px(4.)).px(px(6.));
        let Some(all) = &self.printers else {
            return made.child(row().text_color(light.soft).child(words::looking())).child(foot().child(pdf(false)));
        };
        let Some(now) = all.get(self.which) else {
            return made.child(div().px(px(10.)).py(px(4.)).text_color(light.soft).child(words::no_printer())).child(foot().child(pdf(true)));
        };
        let set = |with: fn(&mut Self)| {
            cx.listener(move |p: &mut Self, _: &gpui::ClickEvent, _, cx| {
                with(p);
                cx.notify();
            })
        };
        let list = all.iter().enumerate().fold(div().id("printers").max_h(px(180.)).overflow_y_scroll(), |list, (i, one)| {
            let on = i == self.which;
            let dot = div().size(px(16.)).rounded(px(8.)).flex_none().border_color(if on { light.accent } else { light.faint });
            list.child(
                pressable("printer", on, light)
                    .id(("printer", i))
                    .w_full()
                    .h(px(34.))
                    .px(px(10.))
                    .gap(px(10.))
                    .child(if on { dot.border_5() } else { dot.border_1() })
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(one.name.clone()))
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.which = i;
                        cx.notify();
                    })),
            )
        });
        let step = |id: &'static str, sign: &'static str| {
            pressable(id, false, light).size(px(28.)).rounded(px(8.)).justify_center().text_size(px(17.)).text_color(light.soft).child(sign)
        };
        let copies = row()
            .child(div().flex_1().child(words::copies()))
            .child(step("fewer", "−").on_click(set(|p| p.copies = p.copies.max(2) - 1)))
            .child(div().w(px(30.)).flex().justify_center().font_weight(FontWeight::MEDIUM).child(self.copies.to_string()))
            .child(step("more", "+").on_click(set(|p| p.copies = (p.copies + 1).min(999))));
        let both = pressable("both", false, light)
            .w_full()
            .h(px(34.))
            .px(px(10.))
            .child(div().flex_1().child(words::both_sides()))
            .child(
                div()
                    .size(px(18.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(self.both_sides, |d| d.bg(light.accent).child(svg().path("check").size(px(16.)).text_color(light.sheet)))
                    .when(!self.both_sides, |d| d.border_1().border_color(light.faint)),
            )
            .on_click(set(|p| p.both_sides = !p.both_sides));
        let go = main_button("go", words::print_it(), light).on_click(cx.listener(|p, _, _, cx| p.go(cx)));
        made.child(list)
            .child(div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line))
            .child(copies)
            .when(now.both_sides && self.pages > 1, |d| d.child(both))
            .child(foot().child(pdf(false)).child(go))
    }
}

/// What was just made, and the way to it.
pub fn made(path: &std::path::Path, undecided: usize, light: Light, gone: impl Fn(&mut Window, &mut App) + Clone + 'static) -> Div {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (a, b) = (path.to_owned(), path.to_owned());
    let one = |id: &'static str, name: &'static str| {
        pressable(id, false, light).h(px(28.)).px(px(10.)).rounded(px(8.)).font_weight(FontWeight::MEDIUM).text_color(light.accent).child(name)
    };
    let gone_too = gone.clone();
    div()
        .occlude()
        .max_w(px(620.))
        .flex()
        .items_center()
        .gap(px(4.))
        .pl(px(16.))
        .pr(px(8.))
        .py(px(8.))
        .rounded(px(12.))
        .bg(light.raised)
        .border_1()
        .border_color(light.line)
        .shadow(vec![gpui::BoxShadow {
            blur_radius: px(24.),
            color: light.shadow,
            inset: false,
            offset: gpui::point(px(0.), px(6.)),
            spread_radius: px(0.),
        }])
        .child(div().min_w_0().mr(px(8.)).child(words::pdf_made(&name, undecided)))
        .child(one("open-made", words::open_it()).on_click(move |_, window, cx| {
            cx.open_with_system(&a);
            gone(window, cx);
        }))
        .child(one("show-made", words::see_folder()).on_click(move |_, window, cx| {
            cx.reveal_path(&b);
            gone_too(window, cx);
        }))
}
