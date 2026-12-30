//! The card that offers charts, each already drawn with the person's own numbers, and what can be done with one that is chosen.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, Focusable, FontWeight, IntoElement, MouseButton, ParentElement, Pixels, Styled, Window, canvas,
    div, point, prelude::*, px, svg,
};
use iceoff_calc::Sketch;

use super::draw::{self, Look, Offer, Table};
use super::figure::{self, Laid};
use super::{Board, Open, paint};
use crate::bar::{hint, pressable};
use crate::field::{Field, Said};
use crate::look::Light;
use crate::set::At as Place;
use crate::words;

/// A chart on the card is drawn as large as this, and seen smaller.
const DRAWN: (f32, f32) = (330., 204.);
const SMALL: f32 = 0.6;

pub struct Drawer {
    table: Table,
    offers: Vec<(Offer, Rc<Laid>)>,
}

/// The title of a chart while it is typed.
pub struct Titled {
    pub id: u32,
    pub field: Entity<Field>,
}

fn name_of(look: Look, many: bool) -> (&'static str, &'static str) {
    match look {
        Look::Bars => ("chart-bars", if many { words::beside() } else { words::columns() }),
        Look::Lying => ("chart-lying", words::lying()),
        Look::Stacked => ("chart-stack", words::stacked()),
        Look::Whole => ("chart-whole", words::whole()),
        Look::Line => ("chart-line", words::a_line()),
        Look::Area => ("chart-area", words::an_area()),
        Look::Pie => ("chart-pie", words::a_pie()),
        Look::Ring => ("chart-ring", words::a_ring()),
        Look::Dots => ("chart", words::together()),
    }
}

fn seen(laid: Rc<Laid>, light: Light, small: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |window| {
                figure::paint(&laid, Place { origin: point(b.left().round(), b.top().round()), zoom: small }, &light, window);
            });
        },
    )
    .size_full()
}

impl Board {
    pub fn draws(&mut self, table: &Table, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.cells.read(cx);
        let offers: Vec<_> = draw::offers(&c.book, table)
            .into_iter()
            .map(|o| {
                let laid = Rc::new(figure::lay(&c.book, table.sheet, &o.graph, DRAWN, window));
                (o, laid)
            })
            .collect();
        if offers.is_empty() {
            return self.say(words::no_chart(), cx);
        }
        // Beside the table, which one goes on seeing.
        let last = table.numbers.iter().copied().max().unwrap_or(0).max(table.label.unwrap_or(0));
        let top = table.head.unwrap_or(table.rows.0);
        let b = c.spot(iceoff_calc::At::new(top, last).into());
        let wide = 3. * (DRAWN.0 * SMALL + 14.) + 26.;
        let at = point((b.right() + px(26.)).min(c.view.right() - px(wide)), b.top().max(c.view.top() + px(paint::HEAD + 4.)));
        self.drawer = Some(Drawer { offers, table: table.clone() });
        self.open = Some((Open::Draw, at));
        cx.notify();
    }

    pub fn draw_card(&self, light: Light, cx: &Context<Self>) -> Option<Div> {
        let d = self.drawer.as_ref()?;
        let (w, h) = (px(DRAWN.0 * SMALL), px(DRAWN.1 * SMALL));
        let all = d.offers.iter().enumerate().map(|(i, (o, laid))| {
            pressable("offer", false, light)
                .id(("offer", i))
                .flex_col()
                .items_start()
                .p(px(5.))
                .gap(px(3.))
                .rounded(px(9.))
                .child(div().w(w).h(h).rounded(px(6.)).overflow_hidden().bg(light.sheet).border_1().border_color(light.line).child(seen(
                    laid.clone(),
                    light,
                    SMALL,
                )))
                .child(div().w(w).px(px(3.)).flex().justify_between().text_size(px(12.5)).line_height(px(18.)).child(o.name.clone()))
                .on_click(cx.listener(move |d, _, window, cx| {
                    d.open = None;
                    let Some(drawer) = d.drawer.take() else { return };
                    d.cells.update(cx, |c, cx| {
                        window.focus(&c.focus.clone(), cx);
                        c.draw(&drawer.table, &drawer.offers[i].0, cx);
                    });
                    cx.notify();
                }))
        });
        let wide = d.offers.len().min(3) as f32 * (DRAWN.0 * SMALL + 14.) + 10.;
        let sums = d
            .offers
            .iter()
            .any(|o| o.0.sums.is_some())
            .then(|| div().px(px(9.)).pt(px(2.)).pb(px(5.)).text_size(px(12.)).text_color(light.soft).child(words::makes_sums()));
        Some(div().p(px(5.)).w(px(wide)).flex().flex_col().child(div().flex().flex_wrap().gap(px(2.)).children(all)).children(sums))
    }

    /// What can be done with the chart that is chosen, right over it.
    pub fn figure_bar(&self, light: Light, cx: &Context<Self>) -> Option<AnyElement> {
        let c = self.cells.read(cx);
        let d = c.figure().filter(|_| c.hold.is_none() && self.open.is_none())?;
        let b = c.figure_box(d);
        let mut bar = div().h(px(38.)).px(px(3.)).flex().items_center().gap(px(1.));
        let mut wide = 40.;
        if let Sketch::Chart(g) = &d.what {
            let chart = c.book.seen(c.sheet, g).chart;
            let (now, many) = (draw::look_of(&chart), chart.series.len() > 1);
            let tool = |icon: &'static str, tip: &str, on: bool| {
                pressable(icon, on, light)
                    .size(px(32.))
                    .justify_center()
                    .tooltip(hint(tip.to_owned(), light))
                    .child(svg().path(icon).size(px(20.)).text_color(if on { light.accent } else { light.ink.opacity(0.82) }))
            };
            let looks = draw::looks_for(&chart);
            for look in looks.iter().copied() {
                let (icon, name) = name_of(look, many);
                wide += 33.;
                bar = bar.child(tool(icon, name, now == Some(look)).on_click(cx.listener(move |d, _, _, cx| {
                    d.cells.update(cx, |c, cx| c.redraw(cx, |g| draw::dress(&mut g.chart, look)));
                })));
            }
            if !looks.is_empty() {
                wide += 11.;
                bar = bar.child(div().w(px(1.)).h(px(18.)).mx(px(5.)).bg(light.line));
            }
            if !matches!(now, Some(Look::Pie | Look::Ring | Look::Dots) | None) {
                let on = chart.values;
                wide += 33.;
                bar = bar.child(tool("digits", words::with_values(), on).on_click(cx.listener(move |d, _, _, cx| {
                    d.cells.update(cx, |c, cx| c.redraw(cx, |g| g.chart.values = !on));
                })));
            }
            let id = d.id;
            wide += 33.;
            bar = bar.child(tool("title", words::chart_title(), false).on_click(cx.listener(move |d, _, window, cx| d.titles(id, window, cx))));
        }
        bar = bar.child(
            pressable("no-figure", false, light)
                .size(px(32.))
                .justify_center()
                .tooltip(hint(words::take_away().to_owned(), light))
                .child(svg().path("trash").size(px(20.)).text_color(light.ink.opacity(0.82)))
                .on_click(cx.listener(|d, _, window, cx| {
                    d.cells.update(cx, |c, cx| c.remove_figure(cx));
                    window.focus(&d.cells.focus_handle(cx), cx);
                })),
        );
        let v = c.view;
        let room = v.top() + px(paint::HEAD + 4.);
        // Over it, or within its upper edge where there is no room for that.
        let y = if b.top() - px(48.) >= room { b.top() - px(48.) } else { (b.bottom() + px(10.)).min(v.bottom() - px(48.)).max(room) };
        if b.bottom() < room || b.top() > v.bottom() || b.right() < v.left() + px(c.side()) || b.left() > v.right() {
            return None;
        }
        let x = (b.center().x - px(wide / 2.)).min(v.right() - px(wide + 14.)).max(v.left() + px(c.side() + 4.));
        Some(
            crate::frame::card(bar, light)
                .absolute()
                .left(x - v.left())
                .top(y - v.top())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .into_any_element(),
        )
    }

    /// Types the title of a chart where it stands.
    pub fn titles(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.cells.read(cx);
        let light = c.light;
        let Some(d) = c.s().drawings.iter().find(|d| d.id == id) else { return };
        let Sketch::Chart(g) = &d.what else { return };
        let now = c.book.seen(c.sheet, g).chart.title.unwrap_or_default();
        let field = cx.new(|cx| Field::new(&now, words::chart_title(), light, cx));
        field.update(cx, |f, cx| f.select_all(cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, _, said: &Said, window, cx| match said {
            Said::Changed => cx.notify(),
            Said::Enter(_) => d.titled(true, window, cx),
            Said::Leave => d.titled(false, window, cx),
        })
        .detach();
        cx.on_blur(&field.focus_handle(cx), window, |d, window, cx| d.titled(true, window, cx)).detach();
        self.title = Some(Titled { field, id });
        cx.notify();
    }

    fn titled(&mut self, keeps: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.title.take() else { return };
        let text = t.field.read(cx).text().trim().to_owned();
        self.cells.update(cx, |c, cx| {
            let was = c.figure().and_then(|d| if let Sketch::Chart(g) = &d.what { c.book.seen(c.sheet, g).chart.title } else { None });
            if keeps && c.figure == Some(t.id) && was.unwrap_or_default() != text {
                c.redraw(cx, |g| (g.title, g.chart.title) = (vec![], (!text.is_empty()).then_some(text)));
            }
        });
        if t.field.focus_handle(cx).is_focused(window) {
            window.focus(&self.cells.focus_handle(cx), cx);
        }
        cx.notify();
    }

    pub fn title_field(&self, light: Light, cx: &Context<Self>) -> Option<AnyElement> {
        let t = self.title.as_ref()?;
        let c = self.cells.read(cx);
        let d = c.s().drawings.iter().find(|d| d.id == t.id)?;
        let b = c.figure_box(d);
        Some(
            div()
                .absolute()
                .left(b.left() - c.view.left() + px(5.))
                .top(b.top() - c.view.top() + px(5.))
                .w((b.size.width - px(10.)).max(px(120.)))
                .h(px(32.))
                .px(px(8.))
                .flex()
                .items_center()
                .occlude()
                .rounded(px(7.))
                .bg(light.raised)
                .border_2()
                .border_color(light.accent)
                .font_weight(FontWeight::SEMIBOLD)
                .child(t.field.clone())
                .into_any_element(),
        )
    }
}
