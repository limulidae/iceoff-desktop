//! The card at the foot of the sheet in which the AI is asked, and in which it answers.

use gpui::{AnyElement, App, Div, Entity, FontWeight, HighlightStyle, InteractiveText, Stateful, StyledText, div, prelude::*, px};
use iceoff_calc::Value;

use super::cells::Cells;
use super::wish::{Ask, Part};
use crate::ask::State;
use crate::asking::{card, does, place, row, send, state};
use crate::bar::hint;
use crate::look::Light;
use crate::note::{drop, small};
use crate::words;

pub fn line(cells: &Entity<Cells>, light: Light, cx: &App) -> Option<AnyElement> {
    let c = cells.read(cx);
    let Some(a) = c.asking.as_ref() else {
        // An empty workbook says that all of it can be asked for.
        if c.typing.is_some() || !c.is_blank() {
            return None;
        }
        let ask = small("ask", words::ask_for_table(), light, true).h(px(34.)).px(px(14.)).rounded(px(17.));
        return Some(place(div().pb(px(18.)).child(does(cells, ask, |c, window, cx| c.wish(window, cx)))));
    };
    let card = card(c.wish_wide(), light);
    Some(place(match &a.state {
        State::Wishing => wishing(cells, c, a, card, light, cx),
        State::Told(text) if text.is_empty() => told(cells, c, a, card, light),
        s => {
            let working = if matches!(s, State::Working(0)) { words::thinking() } else { words::working() };
            state(cells, (s, &a.wish, working.to_owned()), card, light, Cells::leave_wish, Cells::wish_again)
        }
    }))
}

fn wishing(cells: &Entity<Cells>, c: &Cells, a: &Ask, card: Stateful<Div>, light: Light, cx: &App) -> AnyElement {
    let empty = a.field.read(cx).text().trim().is_empty();
    let typed = div()
        .flex()
        .items_start()
        .gap(px(10.))
        .px(px(14.))
        .pt(px(11.))
        .child(div().pt(px(2.)).child(drop(light.wet)))
        .child(div().flex_1().min_w_0().py(px(1.)).child(a.field.clone()))
        .child(does(cells, send(empty, light), |c, window, cx| c.send_wish(None, window, cx)));
    let mut foot = row().flex_wrap().px(px(10.)).pt(px(7.)).pb(px(10.));
    let ready = if c.is_blank() {
        [words::ready_budget(), words::ready_quote(), words::ready_plan()]
    } else {
        [words::ready_stands_out(), words::ready_chart(), words::ready_check()]
    };
    for r in ready {
        foot = foot.child(does(cells, small(r, r, light, false), move |c, window, cx| c.send_wish(Some(r), window, cx)));
    }
    card.child(typed).child(foot).into_any_element()
}

/// One line of an answer. What iceoff has worked out can be pressed, and shows where it is from.
fn said(cells: &Entity<Cells>, i: usize, parts: &[Part], light: Light) -> AnyElement {
    let mut text = String::new();
    let (mut spans, mut formulas) = (vec![], vec![]);
    for p in parts {
        match p {
            Part::Words(w) => text.push_str(w),
            Part::Worth { shown, formula } => {
                let from = text.len();
                text.push_str(shown);
                spans.push(from..text.len());
                formulas.push(formula.clone());
            }
        }
    }
    let look = HighlightStyle { background_color: Some(light.wet.opacity(0.13)), font_weight: Some(FontWeight::MEDIUM), ..Default::default() };
    let styled = StyledText::new(text).with_highlights(spans.iter().map(|s| (s.clone(), look)).collect::<Vec<_>>());
    let (cells, all, places) = (cells.clone(), formulas.clone(), spans.clone());
    InteractiveText::new(("said", i), styled)
        .on_click(spans, move |n, _, cx| {
            if let Some(f) = all.get(n).cloned() {
                cells.update(cx, |c, cx| c.show_from(&f, cx));
            }
        })
        .tooltip(move |at, window, cx| {
            let n = places.iter().position(|s| s.contains(&at))?;
            Some(hint(format!("{}\n{}", formulas[n], words::from_here()), light)(window, cx))
        })
        .into_any_element()
}

fn told(cells: &Entity<Cells>, c: &Cells, a: &Ask, card: Stateful<Div>, light: Light) -> AnyElement {
    let wish =
        div().px(px(14.)).pt(px(10.)).truncate().text_size(px(12.5)).line_height(px(18.)).text_color(light.faint).child(format!("「{}」", a.wish));
    let mut lines = div().id("answer").max_h(px(220.)).overflow_y_scroll().px(px(14.)).pt(px(4.)).flex().flex_col().gap(px(3.));
    for (i, parts) in a.answer.iter().enumerate() {
        lines = lines.child(div().child(said(cells, i, parts, light)));
    }
    let small_line = |t: String, ink| div().px(px(14.)).pt(px(6.)).text_size(px(13.)).text_color(ink).child(t);
    let doubt = (!a.figures.is_empty()).then(|| small_line(words::not_from_cells(&a.figures), light.care));
    let mut foot = row().px(px(10.)).pt(px(9.)).pb(px(10.));
    if let Some(f) = &c.fresh {
        let mut text = if f.is_new_sheet { words::sheet_added().to_owned() } else { words::cells_changed(f.cells.len()) };
        if a.over > 0 {
            text.push_str(if words::is_chinese() { "，" } else { ", " });
            text.push_str(&words::cells_over(a.over));
        }
        // Of the cell somebody is in, what it was.
        let id = c.here();
        let was = f.was.see(id);
        if f.cells.contains(&id) && !was.is_empty() && was != c.book.see(id) {
            text = words::it_was(&id.1.to_string(), &super::wish::text_of(&f.was, id));
        }
        foot = foot.child(div().flex_1().min_w_0().truncate().pl(px(4.)).text_size(px(13.)).text_color(light.soft).child(text));
        if c.can_undo_wish() {
            foot = foot.child(does(cells, small("back", words::put_back(), light, false), Cells::undo_wish));
        }
        foot = foot.child(does(cells, small("keep", words::keep_this(), light, true), Cells::leave_wish));
    } else {
        foot = foot.child(div().flex_1());
        let mut worth = a.answer.iter().flatten().filter_map(|p| if let Part::Worth { formula, .. } = p { Some(formula) } else { None });
        if let (Some(f), None) = (worth.next().cloned(), worth.next())
            && matches!(c.book.see(c.here()), Value::Empty)
            && c.book.formula(c.here()).is_none()
        {
            foot = foot.child(does(cells, small("into", words::into_cell(), light, false), move |c, window, cx| c.put_answer(&f, window, cx)));
        }
        foot = foot
            .child(does(cells, small("more", words::another(), light, false), |c, window, cx| {
                c.asking = None;
                c.wish(window, cx);
            }))
            .child(does(cells, small("fine", words::fine(), light, true), Cells::leave_wish));
    }
    card.child(wish).child(lines).children(doubt).child(foot).into_any_element()
}
