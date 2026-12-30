//! The notes beside the words: what the AI is asked there and how it is getting on, what to do with ink that is still wet, and what stood
//! where a wet piece stands now.

use gpui::{
    Animation, AnimationExt, AnyElement, App, BoxShadow, CursorStyle, Div, ElementId, Entity, FontWeight, Hsla, IntoElement, MouseButton, Pixels,
    Point, SharedString, Stateful, div, point, prelude::*, px, svg,
};
use iceoff_ai::Why;
use iceoff_doc::Place;

use crate::ask::{Ask, NOTE, State};
use crate::bar::{hint, pressable};
use crate::look::{BAR, Light};
use crate::words;
use crate::writer::Writer;

/// From the words to a note beside them.
const APART: f32 = 24.;

type Placed = (AnyElement, Point<Pixels>);

/// Whether there is room for notes beside the words, or else they lie under them.
fn is_roomy(w: &Writer) -> bool {
    let right = f32::from(w.frame.view.size.width) - (w.frame.left + w.frame.width) * w.frame.zoom;
    right >= NOTE + APART + 14.
}

pub fn all(writer: &Entity<Writer>, cx: &App) -> Vec<Placed> {
    let w = writer.read(cx);
    let mut made = vec![];
    // Where the last note ended, so that none lies on another.
    let mut free = f32::MIN;
    let roomy = is_roomy(w);
    // Room for what leads to ink out of sight, above and below.
    let kept = std::cell::Cell::new((0., 0.));
    let mut place = |top: f32, bottom: f32, high: f32| {
        let at = w.at();
        let y = if roomy { f32::from(at.point(0., top).y) - 6. } else { f32::from(at.point(0., bottom).y) + 10. };
        let view = w.frame.view;
        // A note stays in sight as long as what it is about is.
        let least = f32::from(view.top()) + BAR + 12. + kept.get().0;
        let most = f32::from(view.bottom()) - high - 16. - kept.get().1;
        let y = if roomy && f32::from(at.point(0., bottom).y) > least { y.max(least) } else { y };
        let y = y.min(most.max(least)).max(free);
        free = y + high + 10.;
        let x = f32::from(at.point(w.frame.width, 0.).x) + if roomy { APART } else { -NOTE };
        point(px(x), px(y))
    };
    let blocks = w.editor.blocks();
    let mut asked: Vec<_> = w.asks.iter().filter_map(|a| Some((a.place(blocks)?, a))).collect();
    asked.sort_by_key(|a| a.0.start);
    let rows = &w.sheet.rows;
    let near = |top: f32, bottom: f32| bottom > w.scroll - 600. && top < w.scroll + w.frame.high() + 200.;
    let mut notes: Vec<(f32, f32, f32, AnyElement)> = vec![];
    for (range, a) in &asked {
        let (top, bottom) = (rows[range.start].top, rows[range.end - 1].bottom());
        if near(top, bottom) {
            notes.push((top, bottom, 118., note(writer, a, w, !roomy, cx)));
        }
    }
    let (mut above, mut below) = (vec![], vec![]);
    for range in w.editor.wet() {
        let busy = asked.iter().any(|(r, _)| r.start < range.end && range.start < r.end) || w.dried(&blocks[range.start]) > 0.;
        let (top, bottom) = (rows[range.start].top, rows[range.end - 1].bottom());
        // What can be done to ink that nobody sees is not offered.
        let foot = f32::from(w.frame.view.bottom()) - 30.;
        if busy {
            continue;
        }
        if f32::from(w.at().point(0., top).y) >= foot {
            below.push(top);
        } else if f32::from(w.at().point(0., bottom).y) <= f32::from(w.frame.view.top()) + BAR + 14. {
            above.push(top);
        } else {
            let loss = w.loss(&range);
            let off = range.clone().find_map(|b| Some((b, w.off(b))).filter(|o| !o.1.is_empty()));
            let high = if loss.is_some() { 74. } else { 32. } + if off.is_some() { 34. } else { 0. };
            notes.push((top, bottom, high, ink(writer, range.clone(), loss, off, w, !roomy)));
        }
    }
    // A total that was right until a figure above it was changed by hand.
    for (i, t) in blocks.iter().enumerate().filter(|(_, b)| b.as_table().is_some()) {
        let wet = || (0..t.slots()).any(|s| t.words(s).has(|l| l.wet.is_some() || l.gone));
        let off = w.off(i);
        if !off.is_empty() && !wet() && !asked.iter().any(|(r, _)| r.contains(&i)) {
            let (top, bottom) = (rows[i].bottom() - 30., rows[i].bottom());
            if near(top, bottom) {
                notes.push((
                    top,
                    bottom,
                    32.,
                    card(("sum", i), w, false)
                        // Past the table's own buttons, while they are there.
                        .when(roomy && w.editor.head().block == i, |d| d.ml(px(36.)))
                        .w_auto()
                        .bg(gpui::transparent_black())
                        .child(sums(writer, i, &off, w))
                        .into_any_element(),
                ));
            }
        }
    }
    // And where the text still tells an old total.
    for echo in &w.echoes {
        let mut places = echo.places(blocks);
        places.dedup_by_key(|p| p.0);
        for (i, range) in places {
            // Beside the line the figure is in, so that nobody changes what they do not see.
            let line = rows[i].shown.as_deref().and_then(|s| s.slots.first()?.2.areas(&range, false).first().map(|a| (a.y, a.h)));
            let (top, bottom) = line.map_or((rows[i].top, rows[i].bottom()), |(y, h)| (rows[i].top + y, rows[i].top + y + h));
            if f32::from(w.at().point(0., top).y) >= f32::from(w.frame.view.bottom()) - 30. {
                below.push(top);
            } else if f32::from(w.at().point(0., bottom).y) <= f32::from(w.frame.view.top()) + BAR + 14. {
                above.push(top);
            } else {
                notes.push((top, bottom, 32., told(writer, i, echo, w, !roomy)));
            }
        }
    }
    above.sort_by(f32::total_cmp);
    below.sort_by(f32::total_cmp);
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    kept.set((if above.is_empty() { 0. } else { 44. }, if below.is_empty() { 0. } else { 50. }));
    for (top, bottom, high, one) in notes {
        made.push((one, place(top, bottom, high)));
    }
    made.extend(above.last().map(|to| away(writer, w, false, above.len(), *to)));
    made.extend(below.first().map(|to| away(writer, w, true, below.len(), *to)));
    made.extend(turning(writer, w));
    made
}

/// Says that there is new ink out of sight. A press goes to the nearest.
fn away(writer: &Entity<Writer>, w: &Writer, below: bool, places: usize, to: f32) -> Placed {
    const WIDE: f32 = 186.;
    let light = w.light;
    let one = div()
        .id(if below { "wet-below" } else { "wet-above" })
        .block_mouse_except_scroll()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .w(px(WIDE))
        .h(px(32.))
        .rounded(px(16.))
        .bg(light.raised)
        .border_1()
        .border_color(light.line)
        .shadow(shadow(&light))
        .text_size(px(13.))
        .text_color(light.wet)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(light.raised.blend(light.hover)))
        .child(svg().path(if below { "down" } else { "up" }).size(px(17.)).text_color(light.wet))
        .child(words::wet_away(below, places));
    let one = does(writer, one, move |w, _, cx| {
        let to = to - 120.;
        w.scroll_to(to, true, cx);
    });
    let view = w.frame.view;
    let middle = f32::from(w.at().point(w.frame.width / 2., 0.).x);
    // Beside the words where there is room, so that it covers none of them.
    let x = if is_roomy(w) { f32::from(w.at().point(w.frame.width, 0.).x) + APART } else { middle - WIDE / 2. };
    let y = if below { f32::from(view.bottom()) - 54. } else { f32::from(view.top()) + BAR + 14. };
    (one.into_any_element(), point(px(x), px(y)))
}

fn shadow(light: &Light) -> Vec<BoxShadow> {
    vec![BoxShadow { blur_radius: px(22.), color: light.shadow, inset: false, offset: point(px(0.), px(6.)), spread_radius: px(0.) }]
}

fn card(id: impl Into<ElementId>, w: &Writer, over: bool) -> Stateful<Div> {
    let light = w.light;
    div()
        .id(id)
        .block_mouse_except_scroll()
        .w(px(NOTE))
        .rounded(px(12.))
        .bg(light.note)
        .text_size(px(13.5))
        .line_height(px(20.))
        .text_color(light.ink)
        .cursor(CursorStyle::Arrow)
        .when(over, |d| d.border_1().border_color(light.line).shadow(shadow(&light)))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}

pub fn drop(color: Hsla) -> gpui::Svg {
    svg().path("drop").size(px(18.)).flex_none().text_color(color)
}

/// A drop that swells and falls back while the AI is at it.
pub fn beating(color: Hsla) -> impl IntoElement {
    drop(color).with_animation("beat", Animation::new(std::time::Duration::from_millis(1300)).repeat(), move |d, t| {
        let t = (t * std::f32::consts::TAU).sin();
        d.text_color(color.opacity(0.7 + 0.3 * t)).size(px(17.5 + 1.2 * t))
    })
}

/// A press that does something to the sheet.
fn does(
    writer: &Entity<Writer>,
    b: Stateful<Div>,
    what: impl Fn(&mut Writer, &mut gpui::Window, &mut gpui::Context<Writer>) + 'static,
) -> Stateful<Div> {
    let writer = writer.clone();
    b.on_click(move |_, window, cx| writer.update(cx, |w, cx| what(w, window, cx)))
}

pub fn small(id: &'static str, name: impl Into<SharedString>, light: Light, strong: bool) -> Stateful<Div> {
    let plain = pressable(id, strong, light).h(px(27.)).px(px(10.)).rounded(px(14.)).text_size(px(13.)).whitespace_nowrap().child(name.into());
    if strong {
        plain.bg(light.wet).text_color(light.sheet).hover(move |s| s.bg(light.wet.opacity(0.88)))
    } else {
        plain.border_1().border_color(light.wet.opacity(0.28)).text_color(light.wet)
    }
}

fn note(writer: &Entity<Writer>, a: &Ask, w: &Writer, over: bool, cx: &App) -> AnyElement {
    let light = w.light;
    let id = a.id;
    let line = |text: String| div().px(px(12.)).pt(px(10.)).pb(px(2.)).child(text);
    let foot = || div().flex().flex_wrap().gap(px(6.)).p(px(10.));
    let close = || does(writer, small("leave", words::fine(), light, false), move |w, window, cx| w.leave(id, window, cx));
    let said = |text: &str| div().px(px(12.)).pt(px(8.)).text_size(px(12.5)).line_height(px(18.)).text_color(light.soft).child(format!("「{text}」"));
    let base = card(("note", id as usize), w, over);
    match &a.state {
        State::Wishing => {
            let scope = pressable("scope", false, light)
                .h(px(24.))
                .px(px(7.))
                .ml(px(-3.))
                .gap(px(5.))
                .text_size(px(12.5))
                .text_color(light.wet)
                .tooltip(hint(words::wider().to_owned(), light))
                .child(drop(light.wet))
                .child(a.about());
            let ready: &[&'static str] = if a.is_blank() {
                &[words::ready_go_on(), words::ready_outline()]
            } else if a.is_table() {
                &[words::ready_total(), words::ready_in_words()]
            } else {
                &[words::ready_shorter(), words::ready_clearer(), words::ready_mistakes()]
            };
            let empty = a.field.read(cx).text().trim().is_empty();
            let send = pressable("send", false, light)
                .size(px(26.))
                .rounded(px(13.))
                .justify_center()
                .bg(light.wet.opacity(if empty { 0.25 } else { 1. }))
                .child(svg().path("up").size(px(20.)).text_color(light.sheet));
            base.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(9.))
                    .pt(px(8.))
                    .child(does(writer, scope, move |w, _, cx| w.widen(id, cx)))
                    .child(does(writer, send, move |w, window, cx| w.send(id, None, window, cx))),
            )
            .child(div().px(px(12.)).pt(px(5.)).pb(px(4.)).child(a.field.clone()))
            .child(ready.iter().fold(foot().pt(px(6.)), |d, r| {
                let r = *r;
                d.child(does(writer, small(r, r, light, false), move |w, window, cx| w.send(id, Some(r), window, cx)))
            }))
            .into_any_element()
        }
        State::Working(so_far) => {
            let told = if *so_far == 0 { words::thinking().to_owned() } else { format!("{}　{}", words::working(), words::count(*so_far)) };
            base.child(said(&a.wish))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .px(px(10.))
                        .pt(px(5.))
                        .pb(px(9.))
                        .child(beating(light.wet))
                        .child(div().flex_1().text_color(light.wet).child(told))
                        .child(does(writer, small("stop", words::stop(), light, false), move |w, window, cx| w.leave(id, window, cx))),
                )
                .into_any_element()
        }
        State::Missing => base
            .child(line(words::owl_missing().to_owned()))
            .child(foot().child(small("get", words::owl_get(), light, true).on_click(|_, _, cx| cx.open_url(iceoff_ai::get_it()))).child(does(
                writer,
                small("leave", words::close(), light, false),
                move |w, window, cx| w.leave(id, window, cx),
            )))
            .into_any_element(),
        State::Allowing { check, open } => {
            let open = open.clone();
            base.child(line(words::owl_allow().to_owned()))
                .child(
                    div()
                        .px(px(12.))
                        .py(px(6.))
                        .text_size(px(27.))
                        .line_height(px(34.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(light.wet)
                        .child(check.clone()),
                )
                .child(
                    foot()
                        .pt(px(2.))
                        .children(open.map(|o| small("open", words::owl_open(), light, true).on_click(move |_, _, cx| cx.open_url(&o))))
                        .child(does(writer, small("stop", words::stop(), light, false), move |w, window, cx| w.leave(id, window, cx))),
                )
                .into_any_element()
        }
        State::Told(text) => base.child(said(&a.wish)).child(line(text.clone())).child(foot().child(close())).into_any_element(),
        State::Failed(why) => {
            let told = match why {
                Why::Refused => words::ai_refused(),
                Why::NoAi => words::ai_none(),
                Why::UsedUp => words::ai_used_up(),
                Why::Paused => words::ai_paused(),
                Why::TooLong | Why::TookTooLong => words::ai_too_long(),
                Why::Stopped | Why::Other => words::ai_failed(),
            };
            let again = small("again", words::again(), light, true);
            base.child(line(told.to_owned()))
                .child(foot().child(does(writer, again, move |w, window, cx| w.again(id, window, cx))).child(does(
                    writer,
                    small("leave", words::close(), light, false),
                    move |w, window, cx| w.leave(id, window, cx),
                )))
                .into_any_element()
        }
    }
}

/// What to do with a stretch of wet ink.
/// Totals that no longer add up are put right with a press.
fn sums(writer: &Entity<Writer>, block: usize, off: &[iceoff_doc::Off], w: &Writer) -> AnyElement {
    let light = w.light;
    let one = small("sum", words::add_up(off), light, false).bg(light.sheet);
    div().flex().child(does(writer, one, move |w, _, cx| w.add_up(block, cx))).into_any_element()
}

/// An old total in a paragraph: tell the new one, or leave it.
fn told(writer: &Entity<Writer>, block: usize, echo: &iceoff_doc::Echo, w: &Writer, over: bool) -> AnyElement {
    let light = w.light;
    let (new, old) = (echo.clone(), echo.clone());
    let buttons = div()
        .flex()
        .gap(px(6.))
        .child(does(writer, small("tell", words::tell(echo), light, false).bg(light.sheet), move |w, _, cx| w.tell_total(block, &new, cx)))
        .child(does(writer, small("leave", words::leave(), light, false).bg(light.sheet), move |w, _, cx| {
            w.echoes.retain(|e| *e != old);
            cx.notify();
        }));
    card(("told", block), w, over)
        .w_auto()
        .rounded(px(20.))
        .when(over, |d| d.p(px(6.)))
        .when(!over, |d| d.bg(gpui::transparent_black()))
        .child(buttons)
        .into_any_element()
}

fn ink(
    writer: &Entity<Writer>,
    range: std::ops::Range<usize>,
    loss: Option<String>,
    off: Option<(usize, Vec<iceoff_doc::Off>)>,
    w: &Writer,
    over: bool,
) -> AnyElement {
    let light = w.light;
    let (keep, back) = (range.clone(), range.clone());
    let buttons = div()
        .flex()
        .gap(px(6.))
        .child(does(writer, small("keep", words::keep_it(), light, true), move |w, _, cx| w.dry(keep.clone(), cx)))
        .child(does(writer, small("back", words::put_back(), light, false).bg(light.sheet), move |w, _, cx| w.unwet(back.clone(), cx)));
    let bare = loss.is_none() && off.is_none();
    card(("ink", range.start), w, over)
        .when(bare || over, |d| d.w_auto().max_w(px(NOTE)))
        .when(bare, |d| d.rounded(px(20.)))
        .p(px(6.))
        .when(!over, |d| d.bg(gpui::transparent_black()).p(px(0.)))
        .children(loss.map(|told| {
            // Facts that are gone are looked at before anything is pressed, so they stand first.
            div().pb(px(7.)).when(over, |d| d.pt(px(4.)).px(px(6.))).text_size(px(13.)).line_height(px(19.)).text_color(light.care).child(told)
        }))
        .children(off.map(|(block, off)| div().pb(px(7.)).child(sums(writer, block, &off, w))))
        .child(buttons)
        .into_any_element()
}

/// Over the wet piece under the mouse: what stood there. A press turns it.
fn turning(writer: &Entity<Writer>, w: &Writer) -> Option<Placed> {
    let light = w.light;
    let p = w.pointed.filter(|_| w.hold.is_none())?;
    let (range, other) = w.editor.wet_at(p)?;
    let row = &w.sheet.rows[p.block];
    let (x, y, words) = row.shown.as_deref()?.slots.get(p.slot)?;
    let first = *words.areas(&range, false).first()?;
    let text = other.text().trim();
    let block = &w.editor.blocks()[p.block];
    let out = block.words(p.slot).runs_in(range.clone()).any(|(_, l)| l.gone);
    let gone = text.is_empty();
    let shown: String = if out {
        words::put_in_again().to_owned()
    } else if gone {
        words::was_nothing().to_owned()
    } else if text.chars().count() > 90 {
        text.chars().take(89).chain(['…']).collect()
    } else {
        text.to_owned()
    };
    let one = div()
        .id("turn")
        .block_mouse_except_scroll()
        .max_w(px(440.))
        .px(px(11.))
        .py(px(6.))
        .rounded(px(10.))
        .bg(light.raised)
        .border_1()
        .border_color(light.line)
        .shadow(shadow(&light))
        .text_size(px(14.))
        .line_height(px(21.))
        .text_color(if gone { light.soft } else { light.ink })
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(light.raised.blend(light.hover)))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(
            div().flex().gap(px(8.)).when(!gone, |d| d.child(div().flex_none().text_color(light.wet).child(words::turn_to()))).child(shown.clone()),
        );
    let one = does(writer, one, move |w, _, cx| w.turn(p, cx));
    // About how many lines it takes, to stand right on top of the words.
    let lines = (shown.chars().map(|c| if c.is_ascii() { 7.5 } else { 14. }).sum::<f32>() / 380.).ceil().max(1.);
    let at = w.at().point(x + first.x, row.top + y + first.y) - point(px(6.), px(lines * 21. + 16.));
    Some((one.into_any_element(), at))
}

/// The drop beside the paragraph the person is at: the way to the AI for whoever does not know the key.
pub fn beside(writer: &Entity<Writer>, w: &Writer, named: usize, shown: f32) -> Option<Placed> {
    let light = w.light;
    let r = w.sheet.rows.get(named)?;
    let blocks = w.editor.blocks();
    let block = blocks.get(named)?;
    let busy = w.asks.iter().any(|a| a.place(blocks).is_some_and(|p| p.contains(&named))) || w.editor.wet().iter().any(|p| p.contains(&named));
    if busy
        || w.hold.is_some()
        || f32::from(w.frame.view.size.width) - (w.frame.left + w.frame.width) * w.frame.zoom < 52.
        || matches!(**block, iceoff_doc::Block::Picture(_))
    {
        return None;
    }
    // A note beside a paragraph above may reach down to here.
    if w.asks.iter().filter_map(|a| a.place(blocks)).any(|p| (0. ..150.).contains(&(r.top - rows_top(w, p.start)))) {
        return None;
    }
    let s = r.shown.as_deref()?.slots.first()?;
    if blocks.len() == 1 && block.is_empty() {
        // A page nothing is on yet says it in words.
        let first = pressable("begin", false, light)
            .h(px(34.))
            .px(px(8.))
            .gap(px(6.))
            .text_size(px(16.))
            .text_color(light.soft)
            .child(drop(light.wet))
            .child(words::begin_with_ai());
        let first = does(writer, first.block_mouse_except_scroll(), move |w, window, cx| w.ask_about(0, window, cx));
        return Some((first.into_any_element(), w.at().point(-8., r.bottom() + 58.)));
    }
    let middle = s.1 + s.2.base() - s.2.size() * 0.36;
    if w.at().point(0., r.top + middle).y < w.frame.view.top() + px(BAR + 14.) {
        return None;
    }
    // A table has its own buttons there.
    let aside = if block.as_table().is_some() { 52. } else { 12. };
    let button = pressable("ask", false, light)
        .size(px(30.))
        .rounded(px(15.))
        .justify_center()
        .tooltip(hint(format!("{}  {}", words::ask_here(), words::keys("⌘J", "Ctrl+J")), light))
        .child(drop(light.wet.opacity(0.75 * shown)));
    let button = does(writer, button.block_mouse_except_scroll(), move |w, window, cx| w.ask_about(named, window, cx));
    Some((button.into_any_element(), w.at().point(w.frame.width, r.top + middle) + point(px(aside), px(-15.))))
}

fn rows_top(w: &Writer, i: usize) -> f32 {
    w.sheet.rows[i].top
}

impl Writer {
    /// Asks about a paragraph the caret may not be in.
    fn ask_about(&mut self, block: usize, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        let (from, to) = self.editor.selection().ends();
        if !(from.block..=to.block).contains(&block) {
            self.editor.go(Place::new(block, 0, usize::MAX), false);
        }
        window.focus(&self.focus.clone(), cx);
        self.ask(window, cx);
    }

    /// Turns the wet piece at a place into what stood there.
    fn turn(&mut self, p: Place, cx: &mut gpui::Context<Self>) {
        self.editor.flip(p);
        self.pointed = None;
        cx.emit(crate::writer::Told::Changed);
        cx.notify();
    }

    /// Notes which wet piece the mouse is on. On the way up to what is shown over it, it is still that one.
    pub fn point(&mut self, p: Point<Pixels>, window: &gpui::Window) -> bool {
        let before = self.pointed;
        let (x, y) = self.inside(p);
        let within = y >= 0. && y <= self.sheet.height() && x >= -4. && x <= self.frame.width + 4. && self.frame.view.contains(&p);
        let now = if within { Some(self.sheet.place_at(x, y, window).0) } else { None };
        let now = now.filter(|n| {
            let Some((range, _)) = self.editor.wet_at(*n) else { return false };
            let row = &self.sheet.rows[n.block];
            let Some((sx, sy, words)) = row.shown.as_deref().and_then(|s| s.slots.get(n.slot)) else { return false };
            words.areas(&range, false).iter().any(|a| a.has(x - sx, y - row.top - sy))
        });
        let near = |b: Place| {
            let row = self.sheet.rows.get(b.block)?;
            let (range, _) = self.editor.wet_at(b)?;
            let (sx, sy, words) = row.shown.as_deref()?.slots.get(b.slot)?;
            let a = *words.areas(&range, false).first()?;
            let (dx, dy) = (x - sx - a.x, y - row.top - sy - a.y);
            ((-10. ..450.).contains(&dx) && (-92. ..4.).contains(&dy)).then_some(b)
        };
        self.pointed = before.and_then(near).or(now);
        // A place within the same piece is the same.
        let same = match (before, self.pointed) {
            (Some(a), Some(b)) => a.same_words(b) && self.editor.wet_at(a).map(|w| w.0) == self.editor.wet_at(b).map(|w| w.0),
            (None, None) => true,
            _ => false,
        };
        if same {
            self.pointed = before;
        }
        !same
    }
}
