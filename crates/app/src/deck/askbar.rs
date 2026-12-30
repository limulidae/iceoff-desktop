//! The line under the page in which the AI is asked, and what is said above a page the AI has changed.

use std::path::Path;

use gpui::{
    AnyElement, App, Context, CursorStyle, Div, Entity, FontWeight, MouseButton, PathPromptOptions, SharedString, Stateful, Window, div, prelude::*,
    px, svg,
};
use iceoff_ai::Why;

use super::stage::Stage;
use super::wish::{About, Ask, Matters};
use crate::ask::State;
use crate::bar::{hint, pressable};
use crate::look::Light;
use crate::note::{beating, drop, small};
use crate::words;

fn does(stage: &Entity<Stage>, b: Stateful<Div>, what: impl Fn(&mut Stage, &mut Window, &mut Context<Stage>) + 'static) -> Stateful<Div> {
    let stage = stage.clone();
    b.on_click(move |_, window, cx| stage.update(cx, |s, cx| what(s, window, cx)))
}

/// Something that is on or off, like how long somebody is going to speak.
fn choice(id: &'static str, name: String, on: bool, light: Light) -> Stateful<Div> {
    let b = small(id, name, light, false);
    if on { b.bg(light.wet.opacity(0.13)).border_color(light.wet.opacity(0.7)) } else { b }
}

/// The words of a file, if it is one that has any.
fn read(path: &Path) -> Option<Matters> {
    let name: SharedString = path.file_name()?.to_string_lossy().into_owned().into();
    let is = |all: &[&str]| path.extension().is_some_and(|e| all.iter().any(|a| e.eq_ignore_ascii_case(a)));
    let text = if is(&["txt", "md", "csv", "tsv"]) {
        String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned()
    } else if super::is_deck(path) {
        super::wish::told(&iceoff_power::Power::open(std::fs::read(path).ok()?).ok()?.1)
    } else if crate::ledger::is_book(path) {
        crate::ledger::told(path)?
    } else {
        iceoff_ai::text(&crate::store::Store::open(path.to_owned()).1?.into_iter().map(std::sync::Arc::new).collect::<Vec<_>>(), &mut 0)
    };
    (!text.trim().is_empty()).then(|| Matters { name, text: text.into() })
}

/// Has a file chosen that the presentation is made from.
fn choose(stage: &Entity<Stage>, window: &mut Window, cx: &mut App) {
    let asked = cx.prompt_for_paths(PathPromptOptions { directories: false, files: true, multiple: false, prompt: None });
    let stage = stage.clone();
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let found = paths.first().and_then(|p| read(p));
            let _ = stage.update_in(cx, |s, window, cx| {
                if s.asking.is_none() {
                    s.ask(window, cx);
                }
                match found {
                    Some(f) => s.made_from(Some(f), cx),
                    None => cx.emit(super::stage::Told::Say(words::nothing_in_it().into())),
                }
            });
        })
        .detach();
}

fn row() -> Div {
    div().flex().items_center().gap(px(6.))
}

pub fn line(stage: &Entity<Stage>, light: Light, cx: &App) -> Option<AnyElement> {
    let s = stage.read(cx);
    let place = |inner: AnyElement| div().absolute().bottom(px(10.)).left_0().right_0().flex().justify_center().child(inner).into_any_element();
    let Some(a) = &s.asking else {
        // On an empty presentation it is said that all of it can be asked for.
        if s.typing.is_some() || !s.is_blank() || s.deck.pages.len() != 1 {
            return None;
        }
        let ask = small("ask", words::ask_for_all(), light, true).h(px(34.)).px(px(14.)).rounded(px(17.)).gap(px(6.));
        let from = small("from", words::from_a_file(), light, false).h(px(34.)).px(px(14.)).rounded(px(17.));
        let stage_ = stage.clone();
        let both =
            row().gap(px(8.)).pb(px(18.)).child(does(stage, ask, |s, window, cx| s.ask(window, cx))).child(from.on_click(move |_, window, cx| {
                stage_.update(cx, |s, cx| s.ask(window, cx));
                choose(&stage_, window, cx);
            }));
        return Some(place(both.into_any_element()));
    };
    let card = div()
        .id("ask")
        .occlude()
        .w(px(s.ask_wide()))
        .rounded(px(14.))
        .bg(light.raised)
        .border_1()
        .border_color(light.line)
        .shadow(vec![gpui::BoxShadow {
            blur_radius: px(22.),
            color: light.shadow,
            inset: false,
            offset: gpui::point(px(0.), px(5.)),
            spread_radius: px(0.),
        }])
        .text_size(px(14.))
        .line_height(px(21.))
        .cursor(CursorStyle::Arrow)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    Some(place(state(stage, a, s, card, light, cx)))
}

fn state(stage: &Entity<Stage>, a: &Ask, s: &Stage, card: Stateful<Div>, light: Light, cx: &App) -> AnyElement {
    let close = |name: &'static str| does(stage, small("leave", name, light, false), |s, window, cx| s.leave_ask(window, cx));
    let again = || does(stage, small("again", words::again(), light, true), |s, window, cx| s.ask_again(window, cx));
    let told = |text: String| div().flex_1().min_w_0().child(text);
    let one = || row().gap(px(10.)).px(px(14.)).py(px(12.));
    match &a.state {
        State::Wishing => wishing(stage, a, s, card, light, cx),
        State::Working(pages) => {
            let what = match (*pages, a.about) {
                (0, _) => words::thinking().to_owned(),
                (n, About::All) => words::writing_page(n),
                _ => words::working().to_owned(),
            };
            card.child(
                one()
                    .child(beating(light.wet))
                    .child(div().flex_none().text_color(light.wet).child(what))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(light.faint).child(format!("「{}」", a.wish)))
                    .child(close(words::stop())),
            )
            .into_any_element()
        }
        State::Missing => {
            let get = small("get", words::owl_get(), light, true).on_click(|_, _, cx| cx.open_url(iceoff_ai::get_it()));
            card.child(one().child(told(words::owl_missing().to_owned())).child(get).child(close(words::close()))).into_any_element()
        }
        State::Allowing { check, open } => {
            let open = open.clone().map(|o| small("open", words::owl_open(), light, true).on_click(move |_, _, cx| cx.open_url(&o)));
            let signs = div().flex_none().text_size(px(24.)).line_height(px(30.)).font_weight(FontWeight::SEMIBOLD).text_color(light.wet);
            card.child(one().child(told(words::owl_allow().to_owned())).child(signs.child(check.clone())).children(open).child(close(words::stop())))
                .into_any_element()
        }
        State::Told(text) => card.child(one().child(told(text.clone())).child(close(words::fine()))).into_any_element(),
        State::Failed(why) => {
            let why = match why {
                Why::Refused => words::ai_refused(),
                Why::NoAi => words::ai_none(),
                Why::UsedUp => words::ai_used_up(),
                Why::Paused => words::ai_paused(),
                Why::TooLong | Why::TookTooLong => words::ai_too_long(),
                Why::Stopped | Why::Other => words::ai_failed(),
            };
            card.child(one().child(told(why.to_owned())).child(again()).child(close(words::close()))).into_any_element()
        }
    }
}

fn wishing(stage: &Entity<Stage>, a: &Ask, s: &Stage, card: Stateful<Div>, light: Light, cx: &App) -> AnyElement {
    let blank = s.is_blank();
    let empty = a.field.read(cx).text().trim().is_empty() && a.from.is_none();
    let send = pressable("send", false, light)
        .flex_none()
        .size(px(28.))
        .rounded(px(14.))
        .justify_center()
        .bg(light.wet.opacity(if empty { 0.25 } else { 1. }))
        .child(svg().path("up").size(px(20.)).text_color(light.sheet));
    let typed = div()
        .flex()
        .items_start()
        .gap(px(10.))
        .px(px(14.))
        .pt(px(11.))
        .child(div().pt(px(2.)).child(drop(light.wet)))
        .child(div().flex_1().min_w_0().py(px(1.)).child(a.field.clone()))
        .child(does(stage, send, |s, window, cx| s.send_wish(None, window, cx)));
    let mut foot = row().px(px(10.)).pt(px(7.)).pb(px(10.)).overflow_hidden();
    if !blank {
        let about = if a.about == About::Page { words::this_page() } else { words::all_pages_of_it() };
        let scope = pressable("scope", false, light)
            .flex_none()
            .h(px(27.))
            .px(px(8.))
            .gap(px(3.))
            .text_size(px(13.))
            .text_color(light.wet)
            .tooltip(hint(words::wider().to_owned(), light))
            .child(about)
            .child(svg().path("swap").size(px(15.)).text_color(light.wet));
        foot = foot.child(does(stage, scope, |s, window, cx| s.ask(window, cx)));
        foot = foot.child(div().flex_none().w(px(1.)).h(px(16.)).bg(light.line));
    }
    if let Some(f) = &a.from {
        let b = small("from", f.name.clone(), light, false)
            .max_w(px(240.))
            .gap(px(5.))
            .bg(light.wet.opacity(0.13))
            .child(svg().path("close").size(px(14.)).flex_none().text_color(light.wet));
        foot = foot.child(does(stage, b, |s, _, cx| s.made_from(None, cx)));
    } else if blank {
        let stage_ = stage.clone();
        foot = foot.child(small("from", words::from_a_file(), light, false).on_click(move |_, window, cx| choose(&stage_, window, cx)));
    }
    if blank {
        foot = foot.child(div().flex_1());
        foot = foot.child(div().text_size(px(13.)).text_color(light.faint).child(words::how_long()));
        for (id, m) in [("short", 3), ("usual", 10), ("long", 20)] {
            let b = choice(id, words::minutes(m), a.minutes == Some(m), light);
            foot = foot.child(does(stage, b, move |s, _, cx| {
                if let Some(a) = &mut s.asking {
                    a.minutes = if a.minutes == Some(m) { None } else { Some(m) };
                }
                cx.notify();
            }));
        }
    } else {
        let has_words = s.now().is_some_and(|p| !p.notes.is_empty());
        let ready: &[&'static str] = match a.about {
            About::Page if has_words => &[words::ready_shorter(), words::ready_clearer(), words::ready_mistakes()],
            About::Page => &[words::ready_said(), words::ready_shorter(), words::ready_clearer(), words::ready_mistakes()],
            About::All => &[words::ready_said_all(), words::ready_other_tongue(), words::ready_mistakes()],
        };
        for r in ready.iter().copied() {
            foot = foot.child(does(stage, small(r, r, light, false), move |s, window, cx| s.send_wish(Some(r), window, cx)));
        }
    }
    card.child(typed).child(foot).into_any_element()
}

/// What there is to look at on the page the AI has changed, above it.
pub fn worry(stage: &Entity<Stage>, light: Light, cx: &App) -> Option<AnyElement> {
    let s = stage.read(cx);
    if s.asking.is_some() {
        return None;
    }
    let all = s.worries();
    let w = s.worry(s.page);
    let gone = s.fresh.as_ref().map_or(0, |f| f.gone.len());
    if all.is_empty() && gone == 0 {
        return None;
    }
    let link = |id: &'static str, name: &str| {
        pressable(id, false, light)
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .rounded(px(12.))
            .text_color(light.wet)
            .whitespace_nowrap()
            .child(name.to_owned())
    };
    let mut line = row().gap(px(2.)).h(px(30.)).pl(px(12.)).pr(px(4.));
    let said = |t: String, ink| div().min_w_0().truncate().pr(px(6.)).text_color(ink).child(t);
    if w.is_none() {
        let mut told = vec![];
        told.extend((!all.is_empty()).then(|| words::pages_to_see(all.len())));
        told.extend((gone > 0).then(|| words::pages_gone(gone)));
        line = line.child(said(told.join(words::and()), light.soft));
        if gone > 0 {
            line = line.child(does(stage, link("gone", words::bring_back()), |s, _, cx| s.put_gone_back(cx)));
        }
        if let Some(n) = all.iter().find(|n| **n > s.page).or(all.first()).copied() {
            line = line.child(does(stage, link("next", words::see_them()), move |s, _, cx| s.open(n, cx)));
        } else {
            line = line.child(does(stage, link("keep", words::fine()), |s, _, cx| s.keep_page(true, cx)));
        }
    } else {
        let has_doubt = !w.figures.is_empty() || !w.missing.is_empty();
        let text = if has_doubt { words::doubts(&w.figures, &w.missing) } else { words::ai_changed().to_owned() };
        line = line.child(said(text, if has_doubt { light.care } else { light.soft }));
        if w.changed {
            let name = if s.peeks { words::see_new() } else { words::see_old() };
            line = line
                .child(does(stage, link("peek", name), |s, _, cx| {
                    s.peeks = !s.peeks;
                    s.picked.clear();
                    cx.notify();
                }))
                .child(does(stage, link("back", words::put_back()), |s, _, cx| s.put_page_back(cx)));
        }
        line = line
            .child(does(stage, link("keep", if w.changed { words::keep_this() } else { words::that_is_right() }), |s, _, cx| s.keep_page(false, cx)));
        if all.len() > 1 {
            line = line.child(does(stage, link("keep-all", &words::keep_every(all.len())), |s, _, cx| s.keep_page(true, cx)));
        }
    }
    let pill = line
        .id("worry")
        .occlude()
        .max_w(px(f32::from(s.view.size.width) - 48.))
        .rounded(px(15.))
        .bg(light.raised)
        .border_1()
        .border_color(light.line)
        .text_size(px(13.))
        .cursor(CursorStyle::Arrow)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    Some(div().absolute().top(px(1.)).left_0().right_0().flex().justify_center().child(pill).into_any_element())
}
