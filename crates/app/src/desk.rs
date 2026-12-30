//! The window: one slim bar with everything on it, and the sheet.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, BoxShadow, Context, Decorations, Entity, FocusHandle, Focusable, FontWeight, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, WindowBounds, WindowControlArea, anchored, deferred, div,
    point, prelude::*, px, svg,
};
use iceoff_doc::{Block, Extent, Marker, Place, Role, Trait};

use crate::bar::{button, framed, hint, is_night, pressable};
use crate::field::{Field, Said};
use crate::look::{BAR, Light, face, setting_of};
use crate::paper::name_of;
use crate::renew::{self, Stage};
use crate::shelf::{self, CloseWindow, Left, MakePdf, MakeWord, Print, ShowFile};
use crate::store::Store;
use crate::words::{self, keys};
use crate::writer::{Do, Told, Writer, address};

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Chapters,
    Document,
    Edit,
    Insert,
    Link,
    Marker,
    Print,
    Renew,
    Style,
}

/// What was chosen so far for a print, and the pages themselves.
struct Printing {
    draft: crate::leaves::Draft,
    title: String,
    /// None as long as they are looked for.
    printers: Option<Vec<iceoff_press::Printer>>,
    which: usize,
    copies: u16,
    both_sides: bool,
    /// Changes nobody has decided on. They are printed as if they were accepted.
    undecided: usize,
    focus: FocusHandle,
}

/// How many of the buttons above a selection change its letters. The others change what the paragraph is.
const LETTERS: usize = 6;

fn has_controls(window: &Window) -> bool {
    !cfg!(target_os = "macos") && (cfg!(target_os = "windows") || matches!(window.window_decorations(), Decorations::Client { .. }))
}

pub struct Desk {
    writer: Entity<Writer>,
    pub store: Store,
    open: Option<(Open, Point<Pixels>)>,
    /// The line for finding, while it is open, and the one for an address.
    finding: Option<Entity<Field>>,
    linking: Option<Entity<Field>>,
    sorry: Option<SharedString>,
    printing: Option<Printing>,
    /// A PDF that was just made, and how many changes in it nobody has decided on.
    made: Option<(PathBuf, usize)>,
    saving: Option<Task<()>>,
    /// The last time it was to be written it was not.
    unsaved: bool,
    /// The person was told so, and closes the window all the same.
    warned: bool,
    /// Where the window is.
    place: Option<WindowBounds>,
    /// Where a new iceoff was asked for.
    pressed: Option<Point<Pixels>>,
    /// Holds the keys while nothing may be written.
    rest: FocusHandle,
    leaving: Option<Task<()>>,
    /// The person chose this light over the computer's.
    chosen: bool,
    _heard: Vec<Subscription>,
}

impl Desk {
    pub fn new(
        store: Store,
        blocks: Vec<Block>,
        left: Option<Left>,
        sorry: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let light = if is_night(window) { Light::night() } else { Light::day() };
        let writer = cx.new(|cx| Writer::new(blocks, light, cx));
        if let Some(Left { row, caret: (block, slot, at), .. }) = left {
            writer.update(cx, |w, _| w.go_on_at((row.0, row.1, Place::new(block, slot, at))));
        }
        window.focus(&writer.read(cx).focus.clone(), cx);
        let heard = vec![
            cx.observe(&writer, |_, _, cx| cx.notify()),
            cx.observe_in(&renew::the(cx), window, |d, r, window, cx| {
                // While another iceoff takes over, nothing more is written here.
                // What went wrong is told where the person pressed.
                if let (Stage::Failed(_), Some(at)) = (&r.read(cx).stage, d.pressed) {
                    d.pressed = None;
                    d.open = Some((Open::Renew, at));
                }
                if r.read(cx).is_still() {
                    d.open = None;
                    window.focus(&d.rest, cx);
                } else if d.rest.is_focused(window) {
                    window.focus(&d.writer.focus_handle(cx), cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&writer, window, |d, _, told: &Told, window, cx| match told {
                Told::Changed => {
                    d.recount(cx);
                    d.save_soon(window, cx);
                }
                Told::Sorry(why) => d.say(*why, cx),
                Told::Did(what) => d.say(what.clone(), cx),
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
            made: None,
            open: None,
            place: None,
            pressed: None,
            printing: None,
            rest: cx.focus_handle(),
            saving: None,
            sorry: None,
            store,
            unsaved: false,
            warned: false,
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

    /// Numbers that Word counts by itself are other ones once a point comes or goes.
    fn recount(&mut self, cx: &mut Context<Self>) {
        let blocks = self.writer.read(cx).editor.blocks();
        let new = self.store.recount(blocks);
        if !new.is_empty() {
            self.writer.update(cx, |w, cx| {
                w.editor.recount(new);
                cx.notify();
            });
        }
    }

    fn save_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.open = None;
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(700)).await;
            let _ = this.update(cx, |d, cx| d.save(cx));
        }));
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving.take().is_none() && !self.unsaved {
            return;
        }
        let blocks = self.writer.read(cx).editor.blocks().to_vec();
        let was = self.store.path().map(Path::to_owned);
        let kept = self.store.before().is_some();
        let done = self.store.write(&blocks);
        self.unsaved = done.is_err();
        self.warned &= self.unsaved;
        match done {
            Ok(()) if self.store.is_word() && !kept && self.store.before().is_some() => self.say(words::word_kept(), cx),
            Ok(()) => {}
            Err(e) => {
                eprintln!("iceoff: not written: {e:#}");
                // Word lets nobody else write a file it has open. It is tried again until it is closed there.
                if self.store.is_word() {
                    self.say(words::word_is_open(), cx);
                    self.saving = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(4)).await;
                        let _ = this.update(cx, |d, cx| d.save(cx));
                    }));
                } else {
                    self.say(words::not_saved(), cx);
                }
            }
        }
        if self.store.path() != was.as_deref() {
            cx.defer(|cx| shelf::remember(cx));
        }
    }

    /// Whether everything is written, so that the window may go. If not, the person is told why it stays, or under what other name it is kept.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.save(cx);
        if !self.unsaved || self.warned {
            return true;
        }
        let blocks = self.writer.read(cx).editor.blocks().to_vec();
        if self.store.aside(&blocks).is_ok() {
            (self.saving, self.unsaved) = (None, false);
            self.say(words::kept_aside(&self.name()), cx);
            cx.defer(|cx| shelf::remember(cx));
        } else {
            self.warned = true;
            self.say(words::close_unsaved(), cx);
        }
        false
    }

    /// Writes everything. If something would be lost should iceoff leave now, that is told.
    pub fn settle(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.save(cx);
        if self.unsaved {
            return Err(words::cannot_leave(&self.name()));
        }
        let w = self.writer.read(cx);
        // A Word file has no room for what is not decided.
        if self.store.is_word() && w.wet_places().0 > 0 {
            return Err(words::first_decide(&self.name()));
        }
        if w.is_asking() { Err(words::still_writing(&self.name())) } else { Ok(()) }
    }

    /// How the document is left, for the next time.
    pub fn left(&self, cx: &gpui::App) -> Option<Left> {
        let b = self.place?.get_bounds();
        let (row, off, at) = self.writer.read(cx).left_at();
        Some(Left {
            caret: (at.block, at.slot, at.at),
            path: self.store.path()?.to_owned(),
            row: (row, off),
            window: [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from),
        })
    }

    fn name(&self) -> String {
        self.store.path().and_then(Path::file_stem).map_or_else(|| words::untitled().to_owned(), |s| s.to_string_lossy().into_owned())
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

    pub fn say(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.made = None;
        self.sorry = Some(what.into());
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
    fn tool(&self, icon: &'static str, (name, key): (&str, &str), what: Do, on: bool, light: Light, cx: &Context<Self>) -> impl IntoElement + use<> {
        let tip = if key.is_empty() { name.to_owned() } else { format!("{name}  {key}") };
        button(icon, tip, on, light).on_click(cx.listener(move |d, _, window, cx| d.act(what, window, cx)))
    }

    fn opens(&mut self, what: Open, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.open = if self.open.is_some_and(|o| o.0 == what) { None } else { Some((what, at)) };
        cx.notify();
    }

    /// The buttons that change how words look and what a paragraph is, in their order on the bar.
    fn tools(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let w = self.writer.read(cx);
        let (light, look, role) = (w.light, w.look(), w.editor.role());
        let be = |icon, name, of: Role| self.tool(icon, (name, ""), Do::Be(of), role == Some(of), light, cx).into_any_element();
        let turn = |icon, name, key: &str, t: Trait| self.tool(icon, (name, key), Do::Turn(t), look.has(t), light, cx).into_any_element();
        let is_open = |what| self.open.is_some_and(|o| o.0 == what);
        let tip = |open: bool, text: String| if open { String::new() } else { text };
        let marking = is_open(Open::Marker);
        let marker = button("marker", tip(marking, words::marker().to_owned()), look.marker.is_some() || marking, light)
            .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Marker, below(e.position()), cx)));
        let link = button("link", tip(self.linking.is_some(), format!("{}  {}", words::link(), keys("⌘K", "Ctrl+K"))), look.link.is_some(), light)
            .on_click(cx.listener(|d, e: &gpui::ClickEvent, window, cx| d.link(Some(below(e.position())), window, cx)));
        vec![
            turn("bold", words::bold(), &keys("⌘B", "Ctrl+B"), Trait::Bold),
            turn("italic", words::italic(), &keys("⌘I", "Ctrl+I"), Trait::Italic),
            turn("underline", words::underline(), &keys("⌘U", "Ctrl+U"), Trait::Underline),
            turn("strike", words::strike(), &keys("⇧⌘X", "Ctrl+Shift+X"), Trait::Strike),
            marker.into_any_element(),
            link.into_any_element(),
            be("bullet", words::bullets(), Role::Bullet),
            be("number", words::numbers(), Role::Number),
            be("task", words::tasks(), Role::Task(false)),
        ]
    }

    /// What lies on the top of the window: the document's name, and the little that is always wanted.
    fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let w = self.writer.read(cx);
        let light = w.light;
        // While the title itself is in sight it is not said twice.
        let past = w.sheet.rows.first().is_some_and(|r| w.at().point(0., r.bottom()).y < w.frame.view.top() + px(BAR));
        let (undo, redo) = (w.editor.can_undo(), w.editor.can_redo());
        let name = SharedString::from(w.name().unwrap_or_else(|| words::untitled().to_owned()));
        let here = |k: &str, o: &str| keys(k, o);
        let mac = cfg!(target_os = "macos") && !window.is_fullscreen();
        let room = w.frame.left * w.frame.zoom - if mac { 78. } else { 8. } - 70.;
        let named = room > 60. && past;
        let told = self.told(cx).pop().filter(|_| !named && room > 110.);
        let mine = has_controls(window);
        // Where the AI changed something in several places, all of it can be kept at once.
        let (wet, careful) = w.wet_places();
        let inserting = self.open.is_some_and(|o| o.0 == Open::Insert);
        div()
            .id("bar")
            .h(px(BAR))
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .text_color(light.ink)
            .pl(px(if mac { 78. } else { 8. }))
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
                pressable("document", self.open.is_some_and(|o| o.0 == Open::Document), light)
                    .h(px(32.))
                    .max_w(px(room.max(56.) + 50.))
                    .pl(px(6.))
                    .pr(px(4.))
                    .gap(px(4.))
                    .child(svg().path("page").size(px(20.)).flex_none().text_color(light.ink.opacity(0.85)))
                    .when(named, |d| {
                        let name = div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).child(name);
                        d.child(name)
                    })
                    .child(svg().path("down").size(px(16.)).flex_none().text_color(light.faint))
                    .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Document, below(e.position()), cx))),
            )
            .children(told.map(|t| div().flex_none().ml(px(8.)).text_size(px(12.5)).text_color(light.faint).child(t)))
            .children(self.crumb(cx))
            .child(div().flex_1())
            .when(wet > 1, |d| {
                d.child(
                    crate::note::small("keep-all", if careful == wet { words::see_each(wet) } else { words::keep_all(wet) }, light, false)
                        .flex_none()
                        .mr(px(8.))
                        .on_click(cx.listener(|d, _, _, cx| {
                            d.writer.update(cx, |w, cx| w.dry_all(cx));
                        })),
                )
            })
            .children(self.newer(light, cx))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(1.))
                    .child(
                        button("plus", if inserting { String::new() } else { words::insert().to_owned() }, inserting, light)
                            .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Insert, below(e.position()), cx))),
                    )
                    .child(
                        button("find", format!("{}  {}", words::find(), here("⌘F", "Ctrl+F")), self.finding.is_some(), light).on_click(
                            cx.listener(|d, _, window, cx| if d.finding.is_some() { d.stop_finding(window, cx) } else { d.find(window, cx) }),
                        ),
                    )
                    .child(self.tool("undo", (words::undo(), &here("⌘Z", "Ctrl+Z")), Do::Undo, false, light, cx).into_any_element().dim(!undo))
                    .child(self.tool("redo", (words::redo(), &here("⇧⌘Z", "Ctrl+Y")), Do::Redo, false, light, cx).into_any_element().dim(!redo))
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

    /// The buttons for what is selected, right above it. They are there while something is, and gone when it is not.
    fn tools_above(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = self.writer.read(cx);
        let busy = matches!(self.open, Some((Open::Marker | Open::Link, _)));
        if w.hold.is_some() || (w.editor.selection().is_caret() && !w.editor.is_chosen() && !busy) || !(w.focus.is_focused(window) || busy) {
            return None;
        }
        let light = w.light;
        let (top, foot) = w.selected_area();
        let style = w.editor.role().map_or("—", name_of);
        let gap = || div().w(px(1.)).h(px(18.)).mx(px(5.)).flex_none().bg(light.line);
        let mut row = div()
            .id("above")
            .occlude()
            .flex()
            .items_center()
            .gap(px(1.))
            .p(px(4.))
            .rounded(px(12.))
            .bg(light.raised)
            .border_1()
            .border_color(light.line)
            .shadow(vec![BoxShadow { blur_radius: px(24.), color: light.shadow, inset: false, offset: point(px(0.), px(6.)), spread_radius: px(0.) }])
            .child(
                pressable("styles", self.open.is_some_and(|o| o.0 == Open::Style), light)
                    .h(px(32.))
                    .pl(px(10.))
                    .pr(px(4.))
                    .gap(px(4.))
                    .child(style)
                    .child(svg().path("down").size(px(16.)).text_color(light.faint))
                    .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Style, e.position() + point(px(-20.), px(18.)), cx))),
            )
            .child(gap());
        for (i, t) in self.tools(cx).into_iter().enumerate() {
            row = row.when(i == LETTERS, |d| d.child(gap())).child(t);
        }
        let row = row.child(gap()).child(
            pressable("ask", false, light)
                .h(px(32.))
                .pl(px(6.))
                .pr(px(10.))
                .gap(px(4.))
                .text_color(light.wet)
                .tooltip(hint(keys("⌘J", "Ctrl+J"), light))
                .child(svg().path("drop").size(px(20.)).text_color(light.wet))
                .child(words::ask())
                .on_click(cx.listener(|d, _, window, cx| d.act(Do::Ask, window, cx))),
        );
        const WIDE: f32 = 530.;
        const HIGH: f32 = 42.;
        let size = window.viewport_size();
        // Under what is selected where there is no room above it.
        let y = if f32::from(top.y) > BAR + HIGH + 14. { top.y - px(HIGH + 8.) } else { foot + px(10.) };
        let x = top.x.max(px(12.)).min(size.width - px(WIDE + 12.));
        let row = row.with_animation("above", Animation::new(Duration::from_millis(120)), |d, t| d.opacity(t));
        Some(div().absolute().left(x).top(y).child(row).into_any_element())
    }

    /// Where the margin has no room for the chapters: the one being read, and behind it all of them.
    fn crumb(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = self.writer.read(cx);
        let light = w.light;
        let (all, now) = crate::outline::chapters(w).filter(|_| crate::outline::is_tight(w))?;
        let name = now.map_or_else(|| words::chapters().to_owned(), |n| crate::outline::name(w, all[n].0).to_owned());
        let open = self.open.is_some_and(|o| o.0 == Open::Chapters);
        Some(
            pressable("chapters", open, light)
                .h(px(32.))
                .min_w_0()
                .max_w(px(300.))
                .ml(px(6.))
                .pl(px(9.))
                .pr(px(4.))
                .gap(px(4.))
                .text_size(px(13.))
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(light.soft).child(name))
                .child(svg().path("down").size(px(16.)).flex_none().text_color(light.faint))
                .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Chapters, below(e.position()), cx)))
                .into_any_element(),
        )
    }

    /// All chapters, with the pages they are on.
    fn chapters(&self, light: Light, cx: &mut Context<Self>) -> gpui::Div {
        let w = self.writer.read(cx);
        let (all, now) = crate::outline::chapters(w).unwrap_or_default();
        let high = (f32::from(w.frame.view.size.height) - 90.).max(160.);
        let paged = !w.sheet.pages.is_empty();
        let rows: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(k, (block, level))| {
                let (block, here) = (*block, Some(k) == now);
                let page = w.page_of(w.sheet.rows[block].top);
                pressable("chapter", here, light)
                    .id(("chapter", k))
                    .w_full()
                    .flex_none()
                    .h(px(31.))
                    .pl(px(10. + 14. * f32::from((*level).min(3))))
                    .pr(px(10.))
                    .gap(px(10.))
                    .text_color(if *level == 0 { light.ink } else { light.soft })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(crate::outline::name(w, block).to_owned()),
                    )
                    .when(paged, |d| d.child(div().flex_none().text_size(px(12.)).text_color(light.faint).child(page.to_string())))
            })
            .collect();
        let list = all.iter().zip(rows).fold(div().flex().flex_col(), |d, ((block, _), row)| {
            let block = *block;
            d.child(row.on_click(cx.listener(move |d, _, _, cx| {
                d.open = None;
                d.writer.update(cx, |w, cx| w.visit(block, cx));
                cx.notify();
            })))
        });
        div().w(px(320.)).child(div().id("chapter-list").p(px(5.)).max_h(px(high)).overflow_y_scroll().child(list))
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
            .top(px(BAR + 10.))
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
        list = list
            .child(line())
            .child(one("pdf", "page", words::make_pdf(), String::new()).on_click(cx.listener(|d, _, window, cx| d.make_pdf(&MakePdf, window, cx))));
        if !self.store.is_word() {
            list = list.child(
                one("word", "page", words::make_word(), String::new()).on_click(cx.listener(|d, _, window, cx| d.make_word(&MakeWord, window, cx))),
            );
        }
        if let Some(before) = self.store.before().map(Path::to_owned) {
            list = list.child(one("before", "undo", words::see_before(), String::new()).on_click(cx.listener(move |d, _, _, cx| {
                d.open = None;
                let before = before.clone();
                cx.defer(move |cx| shelf::open(&before, cx));
            })));
        }
        list = list
            .child(one("print", "print", words::print(), keys("⌘P", "Ctrl+P")).on_click(cx.listener(|d, _, window, cx| d.print(&Print, window, cx))));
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

    /// Makes a PDF of the document as it is now, beside the document itself.
    fn make_pdf(&mut self, _: &MakePdf, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.save(cx);
        let w = self.writer.read(cx);
        let (blocks, undecided) = (crate::store::settled(w.editor.blocks()), w.editor.wet().len());
        if blocks.iter().all(|b| b.is_empty()) {
            return self.say(words::nothing_yet(), cx);
        }
        self.say(words::making_pdf(), cx);
        self.leaving = Some(cx.spawn_in(window, async move |this, cx| {
            // First it says so, and only then is it busy.
            cx.background_executor().timer(Duration::from_millis(60)).await;
            let Ok(Some((draft, name, document, id))) = this.update_in(cx, |d, window, _| {
                let document = d.store.path().map(Path::to_owned);
                let id = crate::store::id_of(document.as_deref());
                let name = crate::store::title(blocks.iter());
                Some((crate::leaves::Draft::of(blocks, id.clone(), window), name, document, id))
            }) else {
                return;
            };
            let made = cx.background_spawn(async move { crate::store::put_pdf(document.as_deref(), &name, &id, &draft.write()?) }).await;
            let _ = this.update(cx, |d, cx| match made {
                Ok(path) => d.tell(path, undecided, cx),
                Err(e) => {
                    eprintln!("iceoff: no PDF: {e}");
                    d.say(words::no_pdf(), cx);
                }
            });
        }));
    }

    /// Makes a Word file of the document, for those who have Word.
    fn make_word(&mut self, _: &MakeWord, _: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.save(cx);
        let w = self.writer.read(cx);
        let blocks = w.editor.blocks().to_vec();
        if blocks.iter().all(|b| b.is_empty()) {
            return self.say(words::nothing_yet(), cx);
        }
        let document = self.store.path().map(Path::to_owned);
        let id = crate::store::id_of(document.as_deref());
        let name = crate::store::title(crate::store::settled(&blocks).iter());
        match crate::store::put_word(document.as_deref(), &name, &id, &blocks) {
            Ok(path) => self.tell(path, 0, cx),
            Err(e) => {
                eprintln!("iceoff: no Word file: {e:#}");
                self.say(words::no_word(), cx);
            }
        }
    }

    /// Asks how it is to be printed.
    fn print(&mut self, _: &Print, window: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        let blocks = crate::store::settled(self.writer.read(cx).editor.blocks());
        if blocks.iter().all(|b| b.is_empty()) {
            return self.say(words::nothing_yet(), cx);
        }
        let id = crate::store::id_of(self.store.path());
        let title = crate::store::title(blocks.iter());
        let draft = crate::leaves::Draft::of(blocks, id, window);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let undecided = self.writer.read(cx).editor.wet().len();
        self.printing = Some(Printing { both_sides: false, copies: 1, draft, focus, printers: None, title, undecided, which: 0 });
        self.open = Some((Open::Print, point(px(14.), px(BAR + 4.))));
        let found = cx.background_spawn(async { iceoff_press::printers() });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |d, cx| {
                if let Some(p) = &mut d.printing {
                    p.printers = Some(found);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn send_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.printing.as_ref().is_none_or(|p| p.printers.as_ref().is_none_or(Vec::is_empty)) {
            return;
        }
        self.close_menu(window, cx);
        let Some(p) = self.printing.take() else { return };
        let Some(printer) = p.printers.as_ref().and_then(|all| all.get(p.which)).cloned() else { return };
        let job = iceoff_press::Job { both_sides: p.both_sides && printer.both_sides, copies: p.copies, printer: printer.id, title: p.title };
        let sent = cx.background_spawn(async move { iceoff_press::print(&p.draft.write()?, &job) });
        cx.spawn(async move |this, cx| {
            let sent = sent.await;
            let _ = this.update(cx, |d, cx| match sent {
                Ok(()) => d.say(words::sent(&printer.name), cx),
                Err(e) => {
                    eprintln!("iceoff: not printed: {e}");
                    d.say(words::not_printed(), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Which printer, how often, and on how many sides. Nothing else has to be decided before a page can come out.
    fn press(&self, light: Light, cx: &mut Context<Self>) -> gpui::Div {
        let Some(p) = &self.printing else { return div() };
        let row = || div().w_full().h(px(34.)).px(px(10.)).flex().items_center().gap(px(8.));
        let head = row()
            .h(px(30.))
            .justify_between()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(words::print_it()))
            .child(div().text_size(px(12.5)).text_color(light.faint).child(words::pages(p.draft.pages())));
        let keys = cx.listener(|d: &mut Self, e: &gpui::KeyDownEvent, window, cx| match &*e.keystroke.key {
            "enter" => d.send_out(window, cx),
            "escape" => d.close_menu(window, cx),
            _ => {}
        });
        let made = div().w(px(312.)).p(px(6.)).track_focus(&p.focus).on_key_down(keys).child(head).when(p.undecided > 0, |d| {
            let told = words::undecided(p.undecided);
            d.child(div().px(px(10.)).pb(px(6.)).text_size(px(12.5)).line_height(px(18.)).text_color(light.wet).child(told))
        });
        let pdf = pressable("instead", false, light)
            .h(px(32.))
            .px(px(12.))
            .text_color(light.soft)
            .child(words::make_pdf())
            .on_click(cx.listener(|d, _, window, cx| d.make_pdf(&MakePdf, window, cx)));
        let foot = || div().flex().items_center().justify_end().gap(px(4.)).pt(px(8.)).pb(px(4.)).px(px(6.));
        let Some(all) = &p.printers else { return made.child(row().text_color(light.soft).child(words::looking())) };
        let Some(now) = all.get(p.which) else {
            return made.child(div().px(px(10.)).py(px(4.)).text_color(light.soft).child(words::no_printer())).child(foot().child(pdf));
        };
        let set = |with: fn(&mut Printing)| {
            cx.listener(move |d: &mut Self, _: &gpui::ClickEvent, _, cx| {
                d.printing.iter_mut().for_each(with);
                cx.notify();
            })
        };
        let list = all.iter().enumerate().fold(div().id("printers").max_h(px(180.)).overflow_y_scroll(), |list, (i, one)| {
            let on = i == p.which;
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
                    .on_click(cx.listener(move |d, _, _, cx| {
                        d.printing.iter_mut().for_each(|p| p.which = i);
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
            .child(div().w(px(30.)).flex().justify_center().font_weight(FontWeight::MEDIUM).child(p.copies.to_string()))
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
                    .when(p.both_sides, |d| d.bg(light.accent).child(svg().path("check").size(px(16.)).text_color(light.sheet)))
                    .when(!p.both_sides, |d| d.border_1().border_color(light.faint)),
            )
            .on_click(set(|p| p.both_sides = !p.both_sides));
        let go = pressable("go", true, light)
            .h(px(32.))
            .px(px(20.))
            .rounded(px(9.))
            .bg(light.accent)
            .text_color(light.sheet)
            .font_weight(FontWeight::MEDIUM)
            .hover(move |s| s.bg(light.accent.opacity(0.88)))
            .child(words::print_it())
            .on_click(cx.listener(|d, _, window, cx| d.send_out(window, cx)));
        made.child(list)
            .child(div().h(px(1.)).mx(px(9.)).my(px(5.)).bg(light.line))
            .child(copies)
            .when(now.both_sides, |d| d.child(both))
            .child(foot().child(pdf).child(go))
    }

    fn tell(&mut self, path: PathBuf, undecided: usize, cx: &mut Context<Self>) {
        self.sorry = None;
        self.made = Some((path, undecided));
        self.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(15)).await;
            let _ = this.update(cx, |d, cx| {
                d.made = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// What was just made, and the way to it.
    fn made(&self, light: Light, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let (path, undecided) = self.made.as_ref()?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (a, b) = (path.clone(), path.clone());
        let one = |id: &'static str, name: &'static str| {
            pressable(id, false, light).h(px(28.)).px(px(10.)).rounded(px(8.)).font_weight(FontWeight::MEDIUM).text_color(light.accent).child(name)
        };
        let gone = |d: &mut Self, cx: &mut Context<Self>| {
            d.made = None;
            cx.notify();
        };
        Some(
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
                .shadow(vec![BoxShadow {
                    blur_radius: px(24.),
                    color: light.shadow,
                    inset: false,
                    offset: point(px(0.), px(6.)),
                    spread_radius: px(0.),
                }])
                .child(div().min_w_0().mr(px(8.)).child(words::pdf_made(&name, *undecided)))
                .child(one("open-made", words::open_it()).on_click(cx.listener(move |d, _, _, cx| {
                    cx.open_with_system(&a);
                    gone(d, cx);
                })))
                .child(one("show-made", words::see_folder()).on_click(cx.listener(move |d, _, _, cx| {
                    cx.reveal_path(&b);
                    gone(d, cx);
                }))),
        )
    }

    fn show_file(&mut self, _: &ShowFile, _: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(path) = self.store.path() {
            cx.reveal_path(path);
        }
        cx.notify();
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(cx) {
            self.place = Some(window.window_bounds());
            window.remove_window();
        }
    }

    /// On the bar, that there is a newer iceoff, and how far it is.
    fn newer(&self, light: Light, cx: &mut Context<Self>) -> Option<AnyElement> {
        let renew = renew::the(cx);
        let r = renew.read(cx);
        let (name, color) = match &r.stage {
            Stage::Quiet => return None,
            Stage::There => (words::there_is_new().to_owned(), light.accent),
            Stage::Coming(part) => (words::coming(*part), light.accent),
            Stage::Swapping => (words::coming(1.), light.accent),
            Stage::Failed(_) => (words::not_renewed().to_owned(), light.care),
        };
        let pill = pressable("renew", self.open.is_some_and(|o| o.0 == Open::Renew), light)
            .h(px(27.))
            .px(px(11.))
            .mr(px(8.))
            .rounded(px(14.))
            .border_1()
            .border_color(color.opacity(0.3))
            .text_size(px(13.))
            .text_color(color)
            .child(name)
            .on_click(cx.listener(|d, e: &gpui::ClickEvent, _, cx| d.opens(Open::Renew, below(e.position()), cx)));
        Some(pill.into_any_element())
    }

    /// What is new, and the one button that brings it here.
    fn renewal(&self, light: Light, cx: &mut Context<Self>) -> gpui::Div {
        let renew = renew::the(cx);
        let r = renew.read(cx);
        let title = |t: &'static str| div().text_size(px(15.5)).font_weight(FontWeight::SEMIBOLD).child(t);
        let small = |t: String| div().text_size(px(12.5)).line_height(px(19.)).text_color(light.soft).child(t);
        let go = |name: &'static str| {
            pressable("go", true, light)
                .h(px(36.))
                .justify_center()
                .rounded(px(18.))
                .bg(light.accent)
                .text_color(if light.night { light.sheet } else { gpui::white() })
                .font_weight(FontWeight::MEDIUM)
                .hover(move |s| s.bg(light.accent.opacity(0.88)))
                .child(name)
                .on_click(cx.listener(|d, _, _, cx| {
                    d.pressed = d.open.take().map(|o| o.1);
                    renew::the(cx).update(cx, |r, cx| r.go(cx));
                }))
        };
        let card = div().p(px(16.)).w(px(300.)).flex().flex_col().gap(px(10.));
        match &r.stage {
            Stage::Quiet => card,
            Stage::There => card
                .child(title(words::new_iceoff()))
                .children((!r.told().is_empty()).then(|| {
                    div().flex().flex_col().gap(px(5.)).children(r.told().iter().map(|t| {
                        div()
                            .flex()
                            .gap(px(8.))
                            .text_size(px(13.5))
                            .line_height(px(20.))
                            .child(div().flex_none().text_color(light.accent).child("•"))
                            .child(div().flex_1().min_w_0().child(SharedString::from(t.clone())))
                    }))
                }))
                .child(small(words::renew_says().to_owned()))
                .child(go(words::renew_it())),
            Stage::Coming(_) | Stage::Swapping => {
                let part = if let Stage::Coming(p) = r.stage { p } else { 1. };
                card.child(title(words::fetching()))
                    .child(
                        div()
                            .h(px(5.))
                            .rounded(px(3.))
                            .bg(light.line)
                            .child(div().h_full().rounded(px(3.)).bg(light.accent).w(gpui::relative(part.clamp(0.02, 1.)))),
                    )
                    .child(small(words::go_on_writing().to_owned()))
            }
            Stage::Failed(why) => card
                .child(title(words::not_renewed_title()))
                .child(small(words::still_the_old().to_owned()))
                .child(
                    div()
                        .id("reason")
                        .max_h(px(120.))
                        .overflow_y_scroll()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(light.hover)
                        .text_size(px(12.5))
                        .line_height(px(19.))
                        .child(SharedString::from(why.clone())),
                )
                .child(go(words::again()))
                .child(
                    pressable("log", false, light)
                        .h(px(28.))
                        .justify_center()
                        .text_size(px(13.))
                        .text_color(light.soft)
                        .child(words::see_log())
                        .on_click(|_, _, cx| cx.open_with_system(&iceoff_settle::log_file())),
                ),
        }
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, at) = self.open?;
        let light = self.writer.read(cx).light;
        let row = |id: &'static str, on: bool| pressable(id, on, light).w_full().h(px(34.)).px(px(9.)).gap(px(9.));
        let inner = match open {
            Open::Chapters => self.chapters(light, cx),
            Open::Document => self.documents(light, cx),
            Open::Print => self.press(light, cx),
            Open::Renew => self.renewal(light, cx),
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
        let bar = self.bar(window, cx);
        let above = self.tools_above(window, cx);
        let menu = self.menu(cx);
        let made = self.made(light, cx);
        let edited = self.saving.is_some() || self.unsaved;
        self.place = Some(window.window_bounds());
        let still = renew::the(cx).read(cx).is_still();
        window.set_window_edited(edited);
        let inner = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(light.desk)
            .font(face(FontWeight::NORMAL, false, true))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(light.ink)
            .child(div().flex_1().min_h_0().w_full().relative().child(self.writer.clone()).children(self.finder(cx)))
            .child(div().absolute().top_0().left_0().w_full().child(bar))
            .on_action(cx.listener(Self::asked))
            .on_action(cx.listener(Self::show_file))
            .on_action(cx.listener(Self::make_pdf))
            .on_action(cx.listener(Self::make_word))
            .on_action(cx.listener(Self::print))
            .on_action(cx.listener(Self::close_window))
            .children(above)
            .children(menu)
            .children(made.map(|m| div().absolute().bottom(px(26.)).left_0().right_0().flex().justify_center().child(m)))
            .children(self.sorry.clone().map(|s| {
                div()
                    .absolute()
                    .bottom(px(28.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(div().px(px(16.)).py(px(10.)).rounded(px(10.)).bg(light.ink).text_color(light.sheet).child(s))
            }))
            .children(still.then(|| {
                div()
                    .id("rest")
                    .track_focus(&self.rest)
                    .occlude()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(light.desk.opacity(0.72))
                    .child(
                        div()
                            .px(px(22.))
                            .py(px(14.))
                            .rounded(px(12.))
                            .bg(light.raised)
                            .border_1()
                            .border_color(light.line)
                            .text_size(px(15.))
                            .child(words::swapping()),
                    )
            }));
        framed(inner, true, light, window)
    }
}
