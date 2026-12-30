//! Cells that are chosen from a list. The list is made of what the column has already, and what was mistyped there is found by the way.

use std::sync::Arc;

use gpui::{AnyElement, Context, Div, Entity, Focusable, FontWeight, Window, anchored, deferred, div, point, prelude::*, px, svg};
use iceoff_calc::{Area, At, Book, Compare, Ink, List, Style, When, far, read};

use super::cells::Cells;
use super::{Board, Open, paint};
use crate::bar::pressable;
use crate::field::{Field, Said};
use crate::frame;
use crate::look::Light;
use crate::words;

/// Behind the words and for the words themselves. The first four say what they are: good, waiting, bad, on its way.
const INKS: [(Ink, Ink); 8] = [
    ([0xd8, 0xf2, 0xdf], [0x14, 0x65, 0x35]),
    ([0xfe, 0xee, 0xc0], [0x86, 0x55, 0x00]),
    ([0xfb, 0xdf, 0xdd], [0xa6, 0x1b, 0x1b]),
    ([0xda, 0xe9, 0xfc], [0x1a, 0x4b, 0x91]),
    ([0xe9, 0xe2, 0xfb], [0x5b, 0x32, 0xa8]),
    ([0xd3, 0xf1, 0xef], [0x0f, 0x5f, 0x5c]),
    ([0xfd, 0xe3, 0xd2], [0x95, 0x42, 0x0d]),
    ([0xe8, 0xeb, 0xef], [0x45, 0x50, 0x5c]),
];
/// More than so many different words are names of things, and no list to choose from.
const MOST: usize = 14;

type Choices = Vec<Arc<str>>;

/// Which colour a word asks for by what it says.
fn meant(word: &str) -> Option<usize> {
    let w = word.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|a| w.contains(a));
    match () {
        () if has(&["未", "待", "等", "暫", "尚", "wait", "pending", "todo", "to do", "hold", "unpaid"]) => Some(1),
        () if has(&["取消", "退", "逾", "過期", "失敗", "缺", "停", "錯", "拒", "否", "cancel", "fail", "late", "overdue", "reject", "blocked"]) => {
            Some(2)
        }
        () if has(&["中", "處理", "進行", "progress", "doing", "ongoing", "shipping"]) => Some(3),
        () if has(&["已", "完成", "結案", "成功", "通過", "核准", "是", "done", "paid", "complete", "approved", "shipped", "closed"]) => {
            Some(0)
        }
        () => None,
    }
}

/// A colour for each word: what it says, and otherwise one that no other has.
fn colours(all: &[Arc<str>]) -> Vec<usize> {
    let mut made: Vec<Option<usize>> = vec![];
    for w in all {
        let own = meant(w).filter(|m| !made.contains(&Some(*m)));
        made.push(own);
    }
    let mut next = [3, 4, 5, 6, 1, 0, 2, 7].into_iter().cycle();
    (0..made.len())
        .map(|i| {
            made[i].unwrap_or_else(|| {
                let free = (0..8).find_map(|_| next.next().filter(|n| !made.contains(&Some(*n)))).unwrap_or(7);
                made[i] = Some(free);
                free
            })
        })
        .collect()
}

/// What a column has in it, without what only looks like one of the others and stands there once.
fn found(book: &Book, sheet: u32, area: Area) -> Choices {
    let all = book.words_in(sheet, area);
    let mistyped = |w: &str, n: usize| n == 1 && w.chars().count() > 1 && all.iter().any(|(o, m)| *m > 2 && far(w, o) == 1);
    all.iter().filter(|(w, n)| !mistyped(w, *n) && !w.contains(',')).map(|a| a.0.clone()).collect()
}

fn is(word: &str) -> Option<When> {
    let text = if word.parse::<f64>().is_ok() { word.to_owned() } else { format!("\"{}\"", word.replace('"', "\"\"")) };
    Some(When::Compared(Compare::Is, vec![read(&text).ok()?]))
}

pub struct Picker {
    area: Area,
    name: String,
    field: Entity<Field>,
}

impl Picker {
    pub fn field(&self) -> &Entity<Field> {
        &self.field
    }
}

impl Cells {
    /// What is in the cell that is chosen becomes one of its list.
    pub fn add_choice(&mut self, cx: &mut Context<Self>) {
        let at = self.anchor;
        let Some(p) = self.s().pick_at(at).cloned() else { return };
        let word: Arc<str> = self.source(self.here()).trim().into();
        let List::Said(mut all) = p.list else {
            return cx.emit(super::cells::Told::Say(words::list_elsewhere().to_owned()));
        };
        let Some(area) = p.areas.iter().find(|a| a.has(at)).copied() else { return };
        let coloured = all.iter().any(|w| self.tint(at, w).is_some());
        all.push(word);
        self.set_choices(area, Some(all), coloured, cx);
    }

    /// The words a person chooses from here, if a person has said which.
    fn pick_of(&self, area: Area) -> Option<Choices> {
        match &self.s().picks.iter().find(|p| p.areas.iter().any(|a| area.within(a) == Some(area)))?.list {
            List::Said(all) => Some(all.clone()),
            _ => None,
        }
    }

    /// The colour a word has in some cells.
    pub fn tint(&self, at: At, word: &str) -> Option<(Ink, Ink)> {
        let wanted = is(word)?;
        let r = self.s().rules.iter().find(|r| r.has(at) && super::mark::is_same(&r.when, &wanted))?;
        Some((r.look.fill?, r.look.ink.unwrap_or([0, 0, 0])))
    }

    fn set_choices(&mut self, area: Area, all: Option<Choices>, coloured: bool, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        let had: Vec<When> = self.pick_of(area).unwrap_or_default().iter().filter_map(|w| is(w)).collect();
        let kept: Vec<Option<(Ink, Ink)>> = all.iter().flatten().map(|w| self.tint(area.from, w)).collect();
        self.change(cx, |b| {
            if let Some(s) = b.sheet_mut(sheet) {
                s.rules.retain(|r| r.areas != [area] || !had.iter().any(|w| super::mark::is_same(&r.when, w)));
            }
            if let Some(all) = all.as_ref().filter(|_| coloured) {
                for ((w, new), old) in all.iter().zip(colours(all)).zip(&kept) {
                    let (fill, ink) = old.unwrap_or(INKS[new]);
                    if let Some(when) = is(w) {
                        b.add_rule(sheet, vec![area], when, Style { fill: Some(fill), ink: Some(ink), ..Style::default() });
                    }
                }
            }
            b.set_pick(sheet, area, all.filter(|a| !a.is_empty()));
            vec![]
        });
        self.drawn.borrow_mut().clear();
    }

    /// While a cell with a list is typed into: what of the list has these letters, and which of them the cell has now.
    pub fn choosing(&self) -> Option<Vec<Arc<str>>> {
        let t = self.typing.as_ref().filter(|t| !t.alone && !t.in_line && !t.is_formula())?;
        let all = self.book.choices(t.id)?;
        let typed = t.text().trim().to_lowercase();
        // Before anything is typed over it, all of them.
        if typed.is_empty() || !t.fresh && t.text() == self.source(t.id) {
            return Some(all);
        }
        let mut some: Vec<Arc<str>> = all.into_iter().filter(|c| c.to_lowercase().contains(&typed)).collect();
        some.sort_by_key(|c| !c.to_lowercase().starts_with(&typed));
        Some(some)
    }

    /// Opens the list of the cell that is chosen.
    pub fn open_list(&mut self, cx: &mut Context<Self>) {
        let id = self.here();
        let Some(all) = self.book.choices(id) else { return };
        self.edit(None, cx);
        let now = self.source(id);
        if let Some(t) = &mut self.typing {
            t.offer = all.iter().position(|c| **c == *now).unwrap_or(0);
            t.fresh = false;
        }
        cx.notify();
    }

    pub fn take_choice(&mut self, word: &str, cx: &mut Context<Self>) {
        let Some(t) = &mut self.typing else { return };
        let all = 0..t.text().len();
        t.replace(all, word);
        t.alone = true;
        self.enter(cx);
        cx.notify();
    }
}

impl Board {
    /// Makes the list at once from what is there, and shows it, so that it can be changed.
    pub fn picks(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.cells.read(cx);
        let light = c.light;
        let head = area.from.row.checked_sub(1).map(|r| At::new(r, area.from.column));
        let name = head.filter(|_| area.columns() == 1).map(|h| c.shown((c.sheet, h), 11)).filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| area.to_string());
        let b = c.spot(area);
        let at = point((b.right() + px(12.)).min(c.view.right() - px(290.)), b.top().max(c.view.top() + px(paint::HEAD + 4.)));
        if c.pick_of(area).is_none() {
            let words = found(&c.book, c.sheet, area);
            if (1..=MOST).contains(&words.len()) {
                self.cells.update(cx, |c, cx| c.set_choices(area, Some(words), true, cx));
            }
        }
        let field = cx.new(|cx| Field::new("", words::one_more(), light, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, f, said: &Said, window, cx| match said {
            Said::Changed => cx.notify(),
            Said::Enter(_) => {
                // Several at once, as people write them.
                let text = f.read(cx).text().to_owned();
                let new: Choices = text.split([',', '，', '、', '\n']).map(str::trim).filter(|w| !w.is_empty()).map(Arc::from).collect();
                if new.is_empty() {
                    return d.no_sieve(window, cx);
                }
                f.update(cx, |f, cx| f.empty(cx));
                d.with_choices(cx, |all| {
                    for w in new {
                        if !all.contains(&w) {
                            all.push(w);
                        }
                    }
                });
            }
            Said::Leave => d.no_sieve(window, cx),
        })
        .detach();
        self.picker = Some(Picker { area, field, name });
        self.open = Some((Open::Pick, at));
        cx.notify();
    }

    fn with_choices(&mut self, cx: &mut Context<Self>, does: impl FnOnce(&mut Choices)) {
        let Some(area) = self.picker.as_ref().map(|p| p.area) else { return };
        self.cells.update(cx, |c, cx| {
            let had = c.pick_of(area);
            // They have colours unless somebody took these away.
            let coloured = had.as_ref().is_none_or(|h| h.iter().any(|w| c.tint(area.from, w).is_some()));
            let mut all = had.unwrap_or_default();
            does(&mut all);
            c.set_choices(area, Some(all), coloured, cx);
        });
        cx.notify();
    }

    pub fn pick_card(&self, light: Light, cx: &Context<Self>) -> Option<Div> {
        let p = self.picker.as_ref()?;
        let c = self.cells.read(cx);
        let all = c.pick_of(p.area).unwrap_or_default();
        let area = p.area;
        let coloured = all.iter().any(|w| c.tint(area.from, w).is_some());
        let title = div()
            .h(px(30.))
            .pl(px(10.))
            .pr(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).child(p.name.clone()))
            .children((!all.is_empty()).then(|| {
                pressable("no-list", false, light)
                    .h(px(25.))
                    .px(px(8.))
                    .text_size(px(12.5))
                    .text_color(light.accent)
                    .child(words::no_list())
                    .on_click(cx.listener(move |d, _, window, cx| {
                        d.cells.update(cx, |c, cx| c.set_choices(area, None, false, cx));
                        d.no_sieve(window, cx);
                    }))
            }));
        let mut list = div().id("choices").flex().flex_wrap().gap(px(6.)).px(px(8.)).pt(px(2.)).pb(px(8.)).max_h(px(260.)).overflow_y_scroll();
        for (i, w) in all.iter().enumerate() {
            let (back, front) = c.tint(area.from, w).map_or((light.on, light.ink), |t| (paint::seen(t.0, &light), paint::seen(t.1, &light)));
            let gone = w.clone();
            list = list.child(
                div()
                    .h(px(27.))
                    .pl(px(9.))
                    .pr(px(2.))
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .rounded(px(7.))
                    .bg(back)
                    .text_color(front)
                    .text_size(px(13.5))
                    .child(w.to_string())
                    .child(
                        pressable("take-out", false, light)
                            .id(("take-out", i))
                            .size(px(21.))
                            .justify_center()
                            .child(svg().path("close").size(px(14.)).text_color(front.opacity(0.7)))
                            .on_click(cx.listener(move |d, _, _, cx| d.with_choices(cx, |all| all.retain(|w| *w != gone)))),
                    ),
            );
        }
        let field = div()
            .h(px(34.))
            .flex_none()
            .mx(px(5.))
            .mb(px(5.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(light.sheet)
            .border_1()
            .border_color(light.line)
            .child(p.field.clone());
        let box_ = div().size(px(18.)).rounded(px(5.)).flex().items_center().justify_center();
        let paints = pressable("paints", false, light)
            .w_full()
            .h(px(32.))
            .px(px(10.))
            .child(div().flex_1().child(words::in_colours()))
            .child(if coloured {
                box_.bg(light.accent).child(svg().path("check").size(px(16.)).text_color(light.sheet))
            } else {
                box_.border_1().border_color(light.faint)
            })
            .on_click(cx.listener(move |d, _, _, cx| {
                d.cells.update(cx, |c, cx| {
                    let all = c.pick_of(area);
                    c.set_choices(area, all, !coloured, cx);
                });
                cx.notify();
            }));
        let any = !all.is_empty();
        Some(
            div()
                .p(px(5.))
                .w(px(272.))
                .flex()
                .flex_col()
                .child(title)
                .when(any, |d| d.child(list))
                .when(!any, |d| d.child(div().px(px(10.)).pb(px(8.)).text_size(px(12.5)).text_color(light.soft).child(words::no_choices())))
                .child(field)
                .when(any, |d| d.child(paints)),
        )
    }

    /// The button beside a cell that has a list, and the list itself while the cell is typed into.
    pub fn choices(&self, light: Light, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.cells.read(cx);
        if let Some(some) = c.choosing() {
            let t = c.typing.as_ref()?;
            let b = paint::typed_box(c, window)?;
            let (now, own) = (t.offer.min(some.len().saturating_sub(1)), c.source(t.id));
            if some.is_empty() {
                return None;
            }
            self.choice_at.scroll_to_item(now);
            let mut list = div().id("choice").track_scroll(&self.choice_at).p(px(5.)).min_w(b.size.width.max(px(150.))).max_w(px(360.));
            list = list.max_h(px(290.)).overflow_y_scroll();
            for (i, w) in some.iter().enumerate() {
                let tint = c.tint(t.id.1, w).map(|t| (paint::seen(t.0, &light), paint::seen(t.1, &light)));
                let chip = div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().h(px(23.)).flex().items_center().rounded(px(6.));
                let chip = match tint {
                    Some((back, front)) => chip.px(px(8.)).bg(back).text_color(front),
                    None => chip.px(px(2.)),
                };
                let (word, is_own) = (w.clone(), **w == *own);
                list = list.child(
                    pressable("a-choice", i == now, light)
                        .id(("a-choice", i))
                        .w_full()
                        .h(px(31.))
                        .px(px(6.))
                        .gap(px(8.))
                        .justify_between()
                        .child(chip.child(w.to_string()))
                        .children(is_own.then(|| svg().path("check").size(px(16.)).flex_none().text_color(light.accent)))
                        .on_click(cx.listener(move |d, _, _, cx| d.cells.update(cx, |c, cx| c.take_choice(&word, cx)))),
                );
            }
            let at = point(b.left() - px(1.), b.bottom() + px(5.));
            let card = frame::card(div(), light).child(list);
            return Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(card)).with_priority(1).into_any_element());
        }
        if c.typing.is_some() || c.hold.is_some() || self.open.is_some() || c.figure().is_some() || !c.chosen().is_one() || self.sheaf.is_some() {
            return None;
        }
        c.book.choices(c.here())?;
        let b = c.spot(c.anchor.into());
        if !c.view.contains(&b.center()) {
            return None;
        }
        // Outside the cell, so that it covers nothing.
        let side = px(20.);
        let at = point((b.right() + px(3.)).min(c.view.right() - side), b.center().y - side / 2.);
        let button = pressable("choose", false, light)
            .absolute()
            .left(at.x - c.view.left())
            .top(at.y - c.view.top())
            .size(side)
            .justify_center()
            .border_1()
            .border_color(light.line)
            .child(svg().path("down").size(px(16.)).text_color(light.accent))
            .on_click(cx.listener(|d, _, window, cx| {
                window.focus(&d.cells.focus_handle(cx), cx);
                d.cells.update(cx, |c, cx| c.open_list(cx));
            }));
        Some(button.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_calc::area;

    #[test]
    fn a_list_is_found_in_a_column() {
        let mut b = Book::new("a");
        for (i, t) in ["已出貨", "待付款", "已出貨", "己出貨", "已出貨", "處理中", "取消"].iter().enumerate() {
            b.put((0, At::new(i as u32, 0)), t);
        }
        let all = found(&b, 0, area("A1:A7").unwrap());
        let names: Vec<&str> = all.iter().map(|w| &**w).collect();
        assert_eq!(names, ["已出貨", "待付款", "處理中", "取消"]);
        assert_eq!(colours(&all), [0, 1, 3, 2]);
        let plain: Choices = ["北區", "南區", "東區"].map(Arc::from).to_vec();
        assert_eq!(colours(&plain), [3, 4, 5]);
    }
}
