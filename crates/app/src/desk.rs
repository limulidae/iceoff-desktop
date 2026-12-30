//! The window: one slim bar with everything on it, and the sheet.

use std::path::Path;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, BoxShadow, Context, CursorStyle, Decorations, Entity, Focusable, FontWeight, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, ResizeEdge, SharedString, Styled, Subscription, Task, Window, WindowControlArea, anchored, deferred, div,
    point, prelude::*, px, svg,
};
use iceoff_doc::{Block, Extent, Marker, Role, Trait};

use crate::bar::{button, hint, pressable};
use crate::field::{Field, Said};
use crate::look::{BAR, Light, face, setting_of};
use crate::paper::name_of;
use crate::set::small;
use crate::shelf::{self, CloseWindow, ShowFile};
use crate::store::Store;
use crate::words::{self, keys};
use crate::writer::{Do, Told, Writer, address};

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Document,
    Edit,
    Insert,
    Link,
    Marker,
    More,
    Style,
}

/// A button on the bar. The lower its rank, the longer it stays there when the window gets narrow.
struct Tool {
    button: AnyElement,
    /// Whether it changes letters, and so is only there while some are selected.
    letters: bool,
    rank: usize,
}

const TOOLS: usize = 9;
const EACH: f32 = 33.;

fn has_controls(window: &Window) -> bool {
    !cfg!(target_os = "macos") && (cfg!(target_os = "windows") || matches!(window.window_decorations(), Decorations::Client { .. }))
}

/// What the bar needs for everything but the tools and the name.
fn fixed(window: &Window) -> f32 {
    let (insert, style, gaps, others) = (90., 108., 40., 4. * EACH + 12.);
    insert + style + gaps + others + if has_controls(window) { 140. + 18. } else { 94. }
}

pub struct Desk {
    writer: Entity<Writer>,
    pub store: Store,
    open: Option<(Open, Point<Pixels>)>,
    /// The line for finding, while it is open, and the one for an address.
    finding: Option<Entity<Field>>,
    linking: Option<Entity<Field>>,
    sorry: Option<&'static str>,
    saving: Option<Task<()>>,
    leaving: Option<Task<()>>,
    /// The tools of this rank and higher are behind a button of their own.
    more_from: usize,
    /// The person chose this light over the computer's.
    chosen: bool,
    _heard: Vec<Subscription>,
}

const EDGE: f32 = 10.;

impl Desk {
    pub fn new(store: Store, blocks: Vec<Block>, sorry: Option<&'static str>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let light = if is_night(window) { Light::night() } else { Light::day() };
        let writer = cx.new(|cx| Writer::new(blocks, light, cx));
        window.focus(&writer.read(cx).focus.clone(), cx);
        let heard = vec![
            cx.observe(&writer, |_, _, cx| cx.notify()),
            cx.subscribe_in(&writer, window, |d, _, told: &Told, window, cx| match told {
                Told::Changed => d.save_soon(window, cx),
                Told::Sorry(why) => d.say(why, cx),
                Told::Menu(at) => {
                    d.open = Some((Open::Edit, *at));
                    cx.notify();
                }
                Told::Style(at) => {
                    d.open = Some((Open::Style, *at + point(px(-20.), px(16.))));
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |d, window, cx| {
                if !d.chosen {
                    let light = if is_night(window) { Light::night() } else { Light::day() };
                    d.set_light(light, cx);
                }
            }),
        ];
        let mut desk = Self {
            _heard: heard,
            chosen: false,
            finding: None,
            leaving: None,
            linking: None,
            more_from: TOOLS,
            open: None,
            saving: None,
            sorry: None,
            store,
            writer,
        };
        if let Some(what) = sorry {
            desk.say(what, cx);
        }
        desk
    }

    /// What the keys ask of the window rather than of the words.
    fn asked(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Do::Find => self.find(window, cx),
            Do::Link => self.link(None, window, cx),
            Do::Leave => {
                self.open = None;
                self.stop_finding(window, cx);
            }
            Do::Zoom(_) => self.writer.update(cx, |w, cx| w.act(what, window, cx)),
            _ => {}
        }
        cx.notify();
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &self.finding {
            f.update(cx, |f, cx| f.select_all(cx));
            return window.focus(&f.focus_handle(cx), cx);
        }
        // What is selected is what is looked for, if it is a word or two.
        let w = self.writer.read(cx);
        let picked = match &w.editor.copy()[..] {
            [Block::Para(p)] if p.words.text().chars().count() < 40 => p.words.text().to_owned(),
            _ => String::new(),
        };
        let field = cx.new(|cx| Field::new(&picked, words::find(), w_light(&self.writer, cx), cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, f, said: &Said, window, cx| match said {
            Said::Changed => {
                let text = f.read(cx).text().to_owned();
                d.writer.update(cx, |w, cx| w.look_for(Some(&text), cx));
            }
            Said::Enter(back) => d.writer.update(cx, |w, cx| w.next_found(*back, cx)),
            Said::Leave => d.stop_finding(window, cx),
        })
        .detach();
        self.finding = Some(field);
        self.writer.update(cx, |w, cx| w.look_for(Some(&picked), cx));
    }

    fn stop_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.finding.take().is_some() {
            self.writer.update(cx, |w, cx| w.look_for(None, cx));
        }
        window.focus(&self.writer.focus_handle(cx), cx);
        cx.notify();
    }

    fn link(&mut self, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let w = self.writer.read(cx);
        let here = at.unwrap_or_else(|| w.caret_foot());
        let now = w.look().link.or_else(|| w.linked().map(|l| l.0)).map(|l| l.to_string());
        // An address that was copied a moment ago is most likely the one that is wanted.
        let copied = || cx.read_from_clipboard().and_then(|c| c.text()).filter(|t| address(t).is_some());
        let text = now.or_else(copied).unwrap_or_default();
        let field = cx.new(|cx| Field::new(text.trim(), words::link_here(), w_light(&self.writer, cx), cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.subscribe_in(&field, window, |d, _, said: &Said, window, cx| match said {
            Said::Changed => {}
            Said::Enter(_) => d.make_link(window, cx),
            Said::Leave => d.close_menu(window, cx),
        })
        .detach();
        self.linking = Some(field);
        self.open = Some((Open::Link, here));
        cx.notify();
    }

    fn make_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = &self.linking else { return };
        let text = field.read(cx).text().to_owned();
        let to = address(&text);
        if to.is_none() && !text.trim().is_empty() {
            return self.say(words::not_an_address(), cx);
        }
        self.close_menu(window, cx);
        self.writer.update(cx, |w, cx| w.link_to(to, cx));
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.linking = None;
        window.focus(&self.writer.focus_handle(cx), cx);
        cx.notify();
    }

    fn save_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.open = None;
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(700)).await;
            let _ = this.update(cx, |d, cx| d.save(cx));
        }));
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving.take().is_none() {
            return;
        }
        let blocks = self.writer.read(cx).editor.blocks().to_vec();
        let was = self.store.path().map(Path::to_owned);
        if self.store.write(&blocks).is_err() {
            self.say(words::not_saved(), cx);
        }
        if self.store.path() != was.as_deref() {
            cx.defer(|cx| shelf::remember(cx));
        }
    }

    fn set_light(&mut self, light: Light, cx: &mut Context<Self>) {
        self.writer.update(cx, |w, cx| {
            w.light = light;
            cx.notify();
        });
        for f in self.finding.iter().chain(&self.linking) {
            f.update(cx, |f, _| f.light = light);
        }
    }

    fn say(&mut self, what: &'static str, cx: &mut Context<Self>) {
        self.sorry = Some(what);
        self.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |d, cx| {
                d.sorry = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn act(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.writer.update(cx, |w, cx| {
            window.focus(&w.focus.clone(), cx);
            w.act(&what, window, cx);
        });
        cx.notify();
    }

    /// A button on the bar, with its key beside its name.
    fn tool(&self, icon: &'static str, (name, key): (&str, &str), what: Do, on: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let tip = if key.is_empty() { name.to_owned() } else { format!("{name}  {key}") };
        button(icon, tip, on, self.writer.read(cx).light).on_click(cx.listener(move |d, _, window, cx| d.act(what, window, cx)))
    }

    fn opens(&mut self, what: Open, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.open = if self.open.is_some_and(|o| o.0 == what) { None } else { Some((what, at)) };
        cx.notify();
    }

    /// The buttons that change how words look and what a paragraph is, in their order on the bar.
    fn tools(&self, cx: &Context<Self>) -> Vec<Tool> {
        let w = self.writer.read(cx);
        let (light, look, role) = (w.light, w.look(), w.editor.role());
        let be = |icon, name, of: Role| self.tool(icon, (name, ""), Do::Be(of), role == Some(of), cx).into_any_element();
        let turn = |icon, name, key: &str, t: Trait| self.tool(icon, (name, key), Do::Turn(t), look.has(t), cx).into_any_element();
        let is_open = |what| self.open.is_some_and(|o| o.0 == what);
        let tip = |open: bool, text: String| if open { String::new() } else { text };
        let marking = is_open(Open::Marker);
        let marker = button("marker", tip(marking, words::marker().to_owned()), look.marker.is_some() || marking, light)
            .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Marker, below(e.position()), cx)));
        let link = button("link", tip(self.linking.is_some(), format!("{}  {}", words::link(), keys("⌘K", "Ctrl+K"))), look.link.is_some(), light)
            .on_click(cx.listener(|d, e: &gpui::ClickEvent, window, cx| d.link(Some(below(e.position())), window, cx)));
        [
            (1, be("bullet", words::bullets(), Role::Bullet)),
            (2, be("number", words::numbers(), Role::Number)),
            (3, be("task", words::tasks(), Role::Task(false))),
            (0, turn("bold", words::bold(), &keys("⌘B", "Ctrl+B"), Trait::Bold)),
            (4, turn("italic", words::italic(), &keys("⌘I", "Ctrl+I"), Trait::Italic)),
            (7, turn("underline", words::underline(), &keys("⌘U", "Ctrl+U"), Trait::Underline)),
            (8, turn("strike", words::strike(), &keys("⇧⌘X", "Ctrl+Shift+X"), Trait::Strike)),
            (5, marker.into_any_element()),
            (6, link.into_any_element()),
        ]
        .into_iter()
        .map(|(rank, button)| Tool { button, letters: !(1..=3).contains(&rank), rank })
        .collect()
    }

    /// How many of them there is room for.
    fn room(&self, window: &Window) -> usize {
        let left = f32::from(window.viewport_size().width) - fixed(window) - 64.;
        if left >= TOOLS as f32 * EACH { TOOLS } else { ((left / EACH - 1.).max(1.)) as usize }
    }

    fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let w = self.writer.read(cx);
        let light = w.light;
        let role = w.editor.role();
        let (undo, redo) = (w.editor.can_undo(), w.editor.can_redo());
        let wide = f32::from(window.viewport_size().width);
        let name = SharedString::from(w.name().unwrap_or_else(|| words::untitled().to_owned()));
        let gap = || div().w(px(1.)).h(px(18.)).mx(px(7.)).flex_none().bg(light.line);
        let here = |k: &str, o: &str| keys(k, o);
        let style = role.map_or_else(
            || match &*w.editor.blocks()[w.editor.head().block] {
                _ if !w.editor.selection().is_caret() => "—",
                Block::Table(_) => words::table(),
                Block::Picture(_) => words::a_picture(),
                Block::Para(_) => "—",
            },
            name_of,
        );
        let mut tools = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(1.))
            .child(
                pressable("insert", self.open.is_some_and(|o| o.0 == Open::Insert), light)
                    .h(px(32.))
                    .pl(px(6.))
                    .pr(px(11.))
                    .gap(px(3.))
                    .child(svg().path("plus").size(px(20.)).text_color(light.accent))
                    .child(words::insert())
                    .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Insert, below(e.position()), cx))),
            )
            .child(gap())
            .child(
                pressable("styles", self.open.is_some_and(|o| o.0 == Open::Style), light)
                    .h(px(32.))
                    .w(px(108.))
                    .pl(px(11.))
                    .pr(px(5.))
                    .justify_between()
                    .child(style)
                    .child(svg().path("down").size(px(18.)).text_color(light.soft))
                    .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Style, below(e.position()), cx))),
            )
            .child(gap());
        let count = self.room(window);
        // What changes letters comes when there are letters to change, and nothing else moves for it.
        let some = !w.editor.selection().is_caret() || w.editor.is_chosen() || matches!(self.open, Some((Open::Marker | Open::Link | Open::More, _)));
        let mut letters = div().flex().items_center().gap(px(1.)).child(gap());
        for t in self.tools(cx).into_iter().filter(|t| t.rank < count) {
            if t.letters { letters = letters.child(t.button) } else { tools = tools.child(t.button) }
        }
        let more = self.open.is_some_and(|o| o.0 == Open::More);
        let tools = tools.when(some, |d| d.child(letters.with_animation("letters", Animation::new(Duration::from_millis(130)), |d, t| d.opacity(t))));
        let tools = tools.when(count < TOOLS, |d| {
            d.child(
                button("more", if more { String::new() } else { words::more().to_owned() }, more, light)
                    .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::More, below(e.position()), cx))),
            )
        });
        let mine = has_controls(window);
        // Everything but the name has its own room, whether it shows or not. The name takes what is left.
        let spare = wide - fixed(window) - TOOLS as f32 * EACH;
        // The name comes first; what is told beside it has to do with the room there is.
        let wide_of = |text: &str, em: f32, weight| small(text, em, weight, window).end_of(0);
        let left = spare - wide_of(&name, 14., FontWeight::MEDIUM) - 62.;
        let told = self.told(cx).into_iter().find(|t| wide_of(t, 12.5, FontWeight::NORMAL) <= left);
        div()
            .id("bar")
            .h(px(BAR))
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .pl(px(if cfg!(target_os = "macos") && !window.is_fullscreen() { 78. } else { 8. }))
            .pr(px(if mine { 0. } else { 10. }))
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |e, window, _| {
                window.prevent_default();
                if e.click_count == 2 {
                    window.zoom_window();
                } else if !cfg!(target_os = "windows") {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex_none()
                    .w(px(spare.max(64.)))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .pr(px(14.))
                    .child(
                        pressable("document", self.open.is_some_and(|o| o.0 == Open::Document), light)
                            .min_w_0()
                            .flex_shrink(1.)
                            .h(px(32.))
                            .pl(px(9.))
                            .pr(px(4.))
                            .gap(px(2.))
                            .when(spare > 100., |d| {
                                d.child(div().min_w_0().overflow_hidden().text_ellipsis().font_weight(FontWeight::MEDIUM).child(name))
                            })
                            .when(spare <= 100., |d| d.child(svg().path("page").size(px(20.)).flex_none().text_color(light.ink.opacity(0.82))))
                            .child(svg().path("down").size(px(16.)).flex_none().text_color(light.faint))
                            .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Document, below(e.position()), cx))),
                    )
                    .children(told.map(|t| div().flex_none().ml(px(8.)).text_size(px(12.5)).text_color(light.faint).child(t))),
            )
            .child(tools)
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(
                        button("find", format!("{}  {}", words::find(), here("⌘F", "Ctrl+F")), self.finding.is_some(), light).on_click(
                            cx.listener(|d, _, window, cx| if d.finding.is_some() { d.stop_finding(window, cx) } else { d.find(window, cx) }),
                        ),
                    )
                    .child(self.tool("undo", (words::undo(), &here("⌘Z", "Ctrl+Z")), Do::Undo, false, cx).into_any_element().dim(!undo))
                    .child(self.tool("redo", (words::redo(), &here("⇧⌘Z", "Ctrl+Y")), Do::Redo, false, cx).into_any_element().dim(!redo))
                    .child(
                        button(
                            if light.night { "sun" } else { "moon" },
                            if light.night { words::to_day() } else { words::to_night() }.to_owned(),
                            false,
                            light,
                        )
                        .on_click(cx.listener(|d, _, _, cx| {
                            d.chosen = true;
                            d.writer.update(cx, |w, cx| {
                                w.light = if w.light.night { Light::day() } else { Light::night() };
                                cx.notify();
                            });
                        })),
                    )
                    .when(mine, |d| d.child(controls(light))),
            )
    }

    /// What is written, or what is selected of it: all there is to say, and less for where there is less room.
    fn told(&self, cx: &Context<Self>) -> Vec<String> {
        let w = self.writer.read(cx);
        if !w.editor.selection().is_caret() {
            return vec![match w.editor.extent() {
                Extent::Cells { rows, columns, .. } => words::cells(rows.len() * columns.len()),
                _ => words::selected(w.selected()),
            }];
        }
        let (page, pages) = w.page();
        let count = words::count(w.sheet.length());
        if pages > 1 { vec![format!("{count}　{}", words::page(page, pages)), count] } else { vec![count] }
    }

    /// The line for finding, at the top right of the sheet.
    fn finder(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = self.finding.clone()?;
        let w = self.writer.read(cx);
        let light = w.light;
        let empty = field.read(cx).text().is_empty();
        let told = match &w.found {
            Some(f) if !f.hits.is_empty() => words::of(f.now + 1, f.hits.len()),
            _ if empty => String::new(),
            _ => words::nothing().to_owned(),
        };
        let step = |icon, tip: &str, back| {
            button(icon, tip.to_owned(), false, light)
                .size(px(28.))
                .on_click(cx.listener(move |d, _, _, cx| d.writer.update(cx, |w, cx| w.next_found(back, cx))))
        };
        let card = div()
            .id("finder")
            .occlude()
            .absolute()
            .top(px(10.))
            .right(px(44.))
            .w(px(372.))
            .h(px(42.))
            .flex()
            .items_center()
            .gap(px(3.))
            .pl(px(12.))
            .pr(px(6.))
            .rounded(px(11.))
            .bg(light.raised)
            .border_1()
            .border_color(light.line)
            .shadow(vec![BoxShadow { blur_radius: px(24.), color: light.shadow, inset: false, offset: point(px(0.), px(6.)), spread_radius: px(0.) }])
            .child(field)
            .child(div().flex_none().px(px(6.)).text_size(px(12.5)).text_color(light.faint).child(told))
            .child(step("up", words::previous(), true))
            .child(step("down", words::next(), false))
            .child(
                button("close", words::close().to_owned(), false, light)
                    .size(px(28.))
                    .on_click(cx.listener(|d, _, window, cx| d.stop_finding(window, cx))),
            );
        Some(card.into_any_element())
    }

    /// What can be done with the document as a whole, and the others there are.
    fn documents(&self, light: Light, cx: &mut Context<Self>) -> gpui::Div {
        let line = || div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line);
        let one = |id: &'static str, icon: &'static str, name: &'static str, key: String| {
            pressable(id, false, light)
                .w_full()
                .h(px(33.))
                .px(px(9.))
                .gap(px(9.))
                .child(svg().path(icon).size(px(20.)).flex_none().text_color(light.ink.opacity(0.82)))
                .child(div().flex_1().child(name))
                .child(div().text_size(px(12.)).text_color(light.faint).child(key))
        };
        let others = shelf::lately(self.store.path());
        let mut list = div()
            .p(px(5.))
            .w(px(304.))
            .child(one("new", "plus", words::new_one(), keys("⌘N", "Ctrl+N")).on_click(cx.listener(|d, _, _, cx| {
                d.open = None;
                shelf::new(cx);
            })))
            .child(one("open", "folder", words::open_one(), keys("⌘O", "Ctrl+O")).on_click(cx.listener(|d, _, window, cx| {
                d.open = None;
                window.dispatch_action(Box::new(shelf::Open), cx);
            })));
        if self.store.path().is_some() {
            list = list.child(
                one("show", "out", words::show_file(), String::new()).on_click(cx.listener(|d, _, window, cx| d.show_file(&ShowFile, window, cx))),
            );
        }
        if !others.is_empty() {
            list = list
                .child(line())
                .child(div().px(px(10.)).pt(px(3.)).pb(px(4.)).text_size(px(12.)).text_color(light.faint).child(words::documents()));
        }
        for (i, (path, name, when)) in others.into_iter().enumerate() {
            list = list.child(
                pressable("kept", false, light)
                    .id(("kept", i))
                    .w_full()
                    .h(px(31.))
                    .px(px(10.))
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
                    .child(div().flex_none().text_size(px(12.)).text_color(light.faint).child(words::ago(when)))
                    .on_click(cx.listener(move |d, _, _, cx| {
                        d.open = None;
                        let path = path.clone();
                        cx.defer(move |cx| shelf::open(&path, cx));
                        cx.notify();
                    })),
            );
        }
        list
    }

    fn show_file(&mut self, _: &ShowFile, _: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(path) = self.store.path() {
            cx.reveal_path(path);
        }
        cx.notify();
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        window.remove_window();
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, at) = self.open?;
        let light = self.writer.read(cx).light;
        let row = |id: &'static str, on: bool| pressable(id, on, light).w_full().h(px(34.)).px(px(9.)).gap(px(9.));
        let inner = match open {
            Open::Document => self.documents(light, cx),
            Open::More => {
                self.tools(cx).into_iter().filter(|t| t.rank >= self.more_from).fold(div().p(px(5.)).flex().gap(px(1.)), |d, t| d.child(t.button))
            }
            Open::Edit => {
                let none = self.writer.read(cx).editor.selection().is_caret();
                [
                    ("cut", words::cut(), keys("⌘X", "Ctrl+X"), Do::Cut, none),
                    ("copy", words::copy(), keys("⌘C", "Ctrl+C"), Do::Copy, none),
                    ("paste", words::paste(), keys("⌘V", "Ctrl+V"), Do::Paste, false),
                    ("words", words::paste_words(), keys("⇧⌘V", "Ctrl+Shift+V"), Do::PasteWords, false),
                    ("all", words::select_all(), keys("⌘A", "Ctrl+A"), Do::SelectAll, false),
                ]
                .into_iter()
                .fold(div().p(px(5.)).w(px(236.)), |d, (id, name, key, what, off)| {
                    d.child(
                        row(id, false)
                            .h(px(31.))
                            .justify_between()
                            .when(off, |r| r.opacity(0.4))
                            .child(name)
                            .child(div().text_size(px(12.)).text_color(light.faint).child(key))
                            .on_click(cx.listener(move |d, _, window, cx| d.act(what, window, cx))),
                    )
                })
            }
            Open::Link => {
                let on = self.writer.read(cx).linked().is_some() || self.writer.read(cx).look().link.is_some();
                div()
                    .w(px(360.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .p(px(5.))
                    .pl(px(13.))
                    .children(self.linking.clone())
                    .child(
                        pressable("make", true, light)
                            .h(px(30.))
                            .px(px(12.))
                            .text_color(light.accent)
                            .child(words::link_make())
                            .on_click(cx.listener(|d, _, window, cx| d.make_link(window, cx))),
                    )
                    .when(on, |d| {
                        d.child(button("trash", words::link_remove().to_owned(), false, light).size(px(30.)).on_click(cx.listener(
                            |d, _, window, cx| {
                                d.close_menu(window, cx);
                                d.writer.update(cx, |w, cx| w.link_to(None, cx));
                            },
                        )))
                    })
            }
            Open::Insert => [
                ("table", words::table(), Do::PutTable),
                ("picture", words::picture(), Do::PutPicture),
                ("task", words::tasks(), Do::Be(Role::Task(false))),
                ("quote", words::quote(), Do::Be(Role::Quote)),
            ]
            .into_iter()
            .fold(div().p(px(5.)).w(px(168.)), |d, (icon, name, what)| {
                d.child(
                    row(icon, false)
                        .child(svg().path(icon).size(px(20.)).text_color(light.ink.opacity(0.82)))
                        .child(name)
                        .on_click(cx.listener(move |d, _, window, cx| d.act(what, window, cx))),
                )
            }),
            Open::Style => {
                let role = self.writer.read(cx).editor.role();
                let all = [
                    ("title", Role::Title, "0"),
                    ("h1", Role::Heading(1), "1"),
                    ("h2", Role::Heading(2), "2"),
                    ("h3", Role::Heading(3), "3"),
                    ("body", Role::Body, "4"),
                    ("quoted", Role::Quote, "5"),
                ];
                all.into_iter().fold(div().p(px(5.)).w(px(232.)), |d, (id, r, key)| {
                    let s = setting_of(r);
                    // Each is shown as it looks, only not as big.
                    let em = 13.5 + (s.size - 13.5) * 0.42;
                    d.child(
                        row(id, role == Some(r))
                            .h(px(em * 1.35 + 14.))
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(s.weight)
                                    .text_size(px(em))
                                    .when(r == Role::Quote, |d| {
                                        d.pl(px(9.)).border_l_2().border_color(light.accent.opacity(0.55)).text_color(light.soft)
                                    })
                                    .child(name_of(r)),
                            )
                            .child(div().text_size(px(12.)).text_color(light.faint).child(keys(&format!("⌥⌘{key}"), &format!("Ctrl+Alt+{key}"))))
                            .on_click(cx.listener(move |d, _, window, cx| {
                                // Chosen from here it is what it says, also when it was that already.
                                let same = d.writer.read(cx).editor.role() == Some(r);
                                d.open = None;
                                if same { cx.notify() } else { d.act(Do::Be(r), window, cx) }
                            })),
                    )
                })
            }
            Open::Marker => {
                let look = self.writer.read(cx).look().marker;
                [("yellow", Marker::Yellow), ("green", Marker::Green), ("blue", Marker::Blue), ("pink", Marker::Pink)]
                    .into_iter()
                    .fold(div().p(px(5.)).flex().items_center().gap(px(4.)), |d, (id, m)| {
                        d.child(
                            pressable(id, false, light)
                                .size(px(32.))
                                .justify_center()
                                .child(
                                    div()
                                        .size(px(22.))
                                        .rounded(px(11.))
                                        .bg(light.marker(m))
                                        .border_1()
                                        .border_color(light.ink.opacity(0.12))
                                        .when(look == Some(m), |d| d.border_2().border_color(light.accent)),
                                )
                                .on_click(cx.listener(move |d, _, window, cx| d.act(Do::Mark(Some(m)), window, cx))),
                        )
                    })
                    .child(
                        row("none", false)
                            .w_auto()
                            .h(px(32.))
                            .child(words::no_marker())
                            .on_click(cx.listener(|d, _, window, cx| d.act(Do::Mark(None), window, cx))),
                    )
            }
        };
        let card = inner
            .occlude()
            .rounded(px(11.))
            .bg(light.raised)
            .border_1()
            .border_color(light.line)
            .shadow(vec![BoxShadow { blur_radius: px(30.), color: light.shadow, inset: false, offset: point(px(0.), px(8.)), spread_radius: px(0.) }])
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                d.open = None;
                d.linking = None;
                cx.notify();
            }));
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(card)).with_priority(1).into_any_element())
    }
}

/// Under the bar, wherever on the button the mouse was.
fn below(p: Point<Pixels>) -> Point<Pixels> {
    point(p.x - px(22.), p.y.max(px(BAR)) + px(4.))
}

fn w_light(writer: &Entity<Writer>, cx: &gpui::App) -> Light {
    writer.read(cx).light
}

trait Dim {
    fn dim(self, on: bool) -> impl IntoElement;
}

impl Dim for AnyElement {
    fn dim(self, on: bool) -> impl IntoElement {
        div().when(on, |d| d.opacity(0.35)).child(self)
    }
}

fn is_night(window: &Window) -> bool {
    matches!(window.appearance(), gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
}

/// The three buttons of a window, where the computer leaves them to it.
fn controls(light: Light) -> impl IntoElement {
    let one = |id: &'static str, tip: &str, area: WindowControlArea| {
        pressable(id, false, light)
            .rounded(px(0.))
            .w(px(44.))
            .h(px(BAR))
            .justify_center()
            .tooltip(hint(tip.to_owned(), light))
            .window_control_area(area)
            .child(svg().path(SharedString::new_static(id)).size(px(20.)).text_color(light.ink.opacity(0.82)))
    };
    div()
        .flex()
        .ml(px(8.))
        .child(one("minimize", words::minimize(), WindowControlArea::Min).on_click(|_, window, _| window.minimize_window()))
        .child(one("maximize", words::maximize(), WindowControlArea::Max).on_click(|_, window, _| window.zoom_window()))
        .child(one("close", words::close(), WindowControlArea::Close).on_click(|_, window, cx| window.dispatch_action(Box::new(CloseWindow), cx)))
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = self.writer.read(cx).light;
        self.more_from = self.room(window);
        let bar = self.bar(window, cx);
        let menu = self.menu(cx);
        let edited = self.saving.is_some();
        window.set_window_edited(edited);
        let round =
            matches!(window.window_decorations(), Decorations::Client { tiling } if !(tiling.top || tiling.bottom || tiling.left || tiling.right));
        let inner = div()
            .size_full()
            .when(round && cfg!(target_os = "linux"), |d| d.rounded(px(10.)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(light.desk)
            .font(face(FontWeight::NORMAL, false, true))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(light.ink)
            .child(bar)
            .child(div().flex_1().min_h_0().w_full().relative().child(self.writer.clone()).children(self.finder(cx)))
            .on_action(cx.listener(Self::asked))
            .on_action(cx.listener(Self::show_file))
            .on_action(cx.listener(Self::close_window))
            .children(menu)
            .children(self.sorry.map(|s| {
                div()
                    .absolute()
                    .bottom(px(28.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(div().px(px(16.)).py(px(10.)).rounded(px(10.)).bg(light.ink).text_color(light.sheet).child(s))
            }));
        // Where the computer draws no frame around the window, the window brings its own.
        match window.window_decorations() {
            Decorations::Client { tiling } if cfg!(target_os = "linux") => {
                window.set_client_inset(px(EDGE));
                let free = !(tiling.top || tiling.bottom || tiling.left || tiling.right);
                div()
                    .size_full()
                    .when(!tiling.top, |d| d.pt(px(EDGE)))
                    .when(!tiling.bottom, |d| d.pb(px(EDGE)))
                    .when(!tiling.left, |d| d.pl(px(EDGE)))
                    .when(!tiling.right, |d| d.pr(px(EDGE)))
                    .on_mouse_down(MouseButton::Left, |e, window, _| {
                        if let Some(edge) = edge_at(e.position, window) {
                            window.start_window_resize(edge);
                        }
                    })
                    .on_mouse_move(|_, window, _| window.refresh())
                    .cursor(match edge_at(window.mouse_position(), window) {
                        Some(ResizeEdge::Top | ResizeEdge::Bottom) => CursorStyle::ResizeUpDown,
                        Some(ResizeEdge::Left | ResizeEdge::Right) => CursorStyle::ResizeLeftRight,
                        Some(ResizeEdge::TopLeft | ResizeEdge::BottomRight) => CursorStyle::ResizeUpLeftDownRight,
                        Some(_) => CursorStyle::ResizeUpRightDownLeft,
                        None => CursorStyle::Arrow,
                    })
                    .child(
                        div()
                            .size_full()
                            .overflow_hidden()
                            .on_mouse_move(|_, _, cx| cx.stop_propagation())
                            .when(free, |d| {
                                d.rounded(px(11.)).border_1().border_color(light.shadow).shadow(vec![BoxShadow {
                                    blur_radius: px(EDGE),
                                    color: light.shadow,
                                    inset: false,
                                    offset: point(px(0.), px(2.)),
                                    spread_radius: px(0.),
                                }])
                            })
                            .child(inner),
                    )
                    .into_any_element()
            }
            _ => inner.into_any_element(),
        }
    }
}

fn edge_at(p: Point<Pixels>, window: &Window) -> Option<ResizeEdge> {
    let s = window.viewport_size();
    let (l, r) = (p.x < px(EDGE), p.x > s.width - px(EDGE));
    let (t, b) = (p.y < px(EDGE), p.y > s.height - px(EDGE));
    Some(match (l, r, t, b) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (_, true, true, _) => ResizeEdge::TopRight,
        (true, _, _, true) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Left,
        (_, true, ..) => ResizeEdge::Right,
        (_, _, true, _) => ResizeEdge::Top,
        (.., true) => ResizeEdge::Bottom,
        _ => return None,
    })
}
