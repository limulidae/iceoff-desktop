//! Below the page: what somebody wants to say to it. Only they see it while the page is shown.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, IntoElement, MouseButton,
    MouseDownEvent, Pixels, Point, Render, ScrollEvent, UTF16Selection, Window, canvas, div, fill, prelude::*, px,
};
use iceoff_doc::{Block, Editor, Place, Reach, Role};

use super::stage::Stage;
use crate::look::{Setting, setting_of};
use crate::set::{Area, At, Way as Set, Words};
use crate::words;
use crate::writer::{Do, Go, Way, bytes_of};

/// How high it is while nobody writes in it, and while somebody does.
const LOW: f32 = 40.;
const HIGH: f32 = 168.;
const EM: f32 = 15.;

pub struct Notes {
    stage: Entity<Stage>,
    editor: Editor,
    /// Of which page these are, and as they stand there.
    of: Option<u32>,
    kept: Vec<Arc<str>>,
    focus: FocusHandle,
    bounds: Bounds<Pixels>,
    down: f32,
    /// How far to the right the caret wants to be, while it goes up and down.
    goal: Option<f32>,
}

impl Focusable for Notes {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// All lines below each other: the words of each paragraph, and where they begin.
struct Set_(Vec<(Words, f32)>);

impl Set_ {
    fn high(&self) -> f32 {
        self.0.last().map_or(0., |(w, y)| y + w.height())
    }

    fn caret(&self, p: Place) -> Area {
        let Some((w, y)) = self.0.get(p.block) else { return Area { h: 20., w: 0., x: 0., y: 0. } };
        let a = w.caret(p.at, false);
        Area { y: a.y + y, ..a }
    }

    fn place(&self, x: f32, y: f32) -> Place {
        let i = self.0.iter().rposition(|(_, top)| *top <= y.max(0.)).unwrap_or(0);
        let Some((w, top)) = self.0.get(i) else { return Place::default() };
        Place::new(i, 0, w.place(x.max(0.), y - top).0)
    }
}

impl Notes {
    pub fn new(stage: Entity<Stage>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        cx.observe(&stage, |_, _, cx| cx.notify()).detach();
        cx.on_blur(&focus, window, |n, _, cx| {
            n.editor.settle();
            n.down = 0.;
            cx.notify();
        })
        .detach();
        Self {
            bounds: Bounds::default(),
            down: 0.,
            editor: Editor::new(vec![Block::para(Role::Body, "")]),
            focus,
            goal: None,
            kept: vec![],
            of: None,
            stage,
        }
    }

    /// Takes over what the page says, if that is not what stands here.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let s = self.stage.read(cx);
        let Some(page) = s.now() else { return };
        if self.of == Some(page.id) && self.kept == page.notes {
            return;
        }
        let same = self.of == Some(page.id);
        (self.of, self.kept) = (Some(page.id), page.notes.clone());
        let mut all: Vec<Block> = page.notes.iter().flat_map(|n| n.split('\n')).map(|n| Block::para(Role::Body, n)).collect();
        if all.is_empty() {
            all.push(Block::para(Role::Body, ""));
        }
        let head = self.editor.head();
        self.editor = Editor::new(all);
        // Something was taken back: the caret stays about where it was.
        let block = head.block.min(self.editor.blocks().len() - 1);
        let at = if same { self.editor.blocks()[block].words(0).text().floor_char_boundary(head.at) } else { 0 };
        self.editor.go(Place::new(block, 0, at), false);
        self.down = 0.;
    }

    fn set(&self, window: &Window) -> Set_ {
        let setting = Setting { line: 25., size: EM, ..setting_of(Role::Body) };
        let wide = f32::from(self.bounds.size.width).max(80.);
        let way = Set { balance: false, figures: false, fine: false, hang: false, margin: 0., width: wide };
        let mut y = 0.;
        let all = self.editor.blocks().iter().map(|b| {
            let w = Words::new(b.words(0), setting, &way, window);
            let top = y;
            y += w.height();
            (w, top)
        });
        Set_(all.collect())
    }

    fn wrote(&mut self, cx: &mut Context<Self>) {
        self.goal = None;
        let mut all: Vec<Arc<str>> = self.editor.blocks().iter().map(|b| b.words(0).text().into()).collect();
        if all.iter().all(|n| n.trim().is_empty()) {
            all.clear();
        }
        if all != self.kept {
            self.kept.clone_from(&all);
            let waits = self.editor.making().is_some();
            self.stage.update(cx, |s, cx| s.say_with(all, waits, cx));
        }
        cx.notify();
    }

    fn go(&mut self, &Go { keep, way }: &Go, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        let (selection, head) = (self.editor.selection(), self.editor.head());
        let goal = self.goal.take();
        let to = match way {
            Way::Left if !keep && !selection.is_caret() => selection.ends().0,
            Way::Right if !keep && !selection.is_caret() => selection.ends().1,
            Way::Left => self.editor.back(head, Reach::Letter),
            Way::Right => self.editor.forth(head, Reach::Letter),
            Way::WordLeft => self.editor.back(head, Reach::Word),
            Way::WordRight => self.editor.forth(head, Reach::Word),
            Way::LineStart | Way::LineEnd => {
                let set = self.set(window);
                let y = set.caret(head).y + 10.;
                set.place(if way == Way::LineEnd { 99_999. } else { 0. }, y)
            }
            Way::ParaStart => Place { at: 0, ..head },
            Way::ParaEnd => Place { at: self.editor.words().text().len(), ..head },
            Way::Start => Place::default(),
            Way::End => self.editor.end(),
            Way::Up | Way::Down | Way::PageUp | Way::PageDown => {
                let set = self.set(window);
                let a = set.caret(head);
                let x = goal.unwrap_or(a.x);
                self.goal = Some(x);
                let by = if matches!(way, Way::Up | Way::Down) { 25. } else { 100. };
                let y = a.y + a.h / 2. + if matches!(way, Way::Up | Way::PageUp) { -by } else { by };
                if y < 0. {
                    Place::default()
                } else if y > set.high() {
                    self.editor.end()
                } else {
                    set.place(x, y)
                }
            }
        };
        self.editor.go(to, keep);
        cx.notify();
    }

    fn act(&mut self, what: &Do, window: &mut Window, cx: &mut Context<Self>) {
        match *what {
            Do::Enter | Do::EnterBack => self.editor.enter(),
            Do::Leave => return window.focus(&self.stage.focus_handle(cx), cx),
            Do::Erase { forward, word } => self.editor.erase(forward, if word { Reach::Word } else { Reach::Letter }),
            Do::EraseLine => {
                self.editor.go(Place { at: 0, ..self.editor.head() }, true);
                self.editor.erase(false, Reach::Letter);
            }
            Do::SelectAll => {
                self.editor.select_all();
                return cx.notify();
            }
            Do::Copy | Do::Cut => {
                let text = self.editor.copy().iter().map(|b| b.words(0).text().to_owned()).collect::<Vec<_>>().join("\n");
                if text.is_empty() {
                    return;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if *what == Do::Copy {
                    return;
                }
                self.editor.erase(false, Reach::Letter);
            }
            Do::Paste | Do::PasteWords => {
                let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else { return };
                let lines: Vec<&str> = text.trim_end_matches(['\n', '\r']).lines().map(str::trim_end).collect();
                match lines.as_slice() {
                    [one] => self.editor.insert(one),
                    all => self.editor.paste(all.iter().map(|l| Block::para(Role::Body, *l)).collect()),
                }
            }
            Do::Undo | Do::Redo => return self.stage.update(cx, |s, cx| s.act(what, window, cx)),
            // What is not for a few plain words is for the window.
            _ => return cx.propagate(),
        }
        self.wrote(cx);
    }

    fn text(&self) -> &str {
        self.editor.words().text()
    }

    fn units(&self, r: &Range<usize>) -> Range<usize> {
        let start = self.text()[..r.start].encode_utf16().count();
        start..start + self.text()[r.clone()].encode_utf16().count()
    }

    fn bytes(&self, r: &Range<usize>) -> Range<usize> {
        bytes_of(self.text(), r.start)..bytes_of(self.text(), r.end.max(r.start))
    }

    fn take(&mut self, range: Option<Range<usize>>) {
        if let Some(r) = range {
            let (r, block) = (self.bytes(&r), self.editor.head().block);
            self.editor.select(Place::new(block, 0, r.start), Place::new(block, 0, r.end));
        }
    }

    fn at(&self, p: Point<Pixels>, window: &Window) -> Place {
        let (x, y) = (f32::from(p.x - self.bounds.left()), f32::from(p.y - self.bounds.top()) + self.down);
        self.set(window).place(x, y)
    }
}

impl EntityInputHandler for Notes {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let bytes = self.bytes(&range);
        adjusted.replace(self.units(&bytes));
        Some(self.text()[bytes].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let s = self.editor.selection();
        let (a, b) = s.ends();
        let from = if a.block == b.block { a.at } else { 0 };
        let to = self.editor.head().at;
        let range = if a.block == b.block { from..b.at } else { to..to };
        Some(UTF16Selection { range: self.units(&range), reversed: s.head < s.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor.making().map(|r| self.units(&r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        self.wrote(cx);
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        if self.editor.making().is_some() {
            self.editor.unmake();
        } else {
            self.take(range);
        }
        self.editor.insert(&text.replace(['\n', '\r'], " "));
        self.wrote(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.making().is_none() {
            self.take(range);
        }
        self.editor.make(text, selected.map_or(text.len(), |s| bytes_of(text, s.end)));
        self.wrote(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.bytes(&range);
        let a = self.set(window).caret(Place { at: r.start, ..self.editor.head() });
        Some(At::plain(bounds.origin).to(0., -self.down).area(Area { h: a.h + 5., w: 1., ..a }))
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let at = self.at(p, window).at.min(self.text().len());
        Some(self.units(&(at..at)).start)
    }
}

impl Render for Notes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(cx);
        let light = self.stage.read(cx).light;
        let on = self.focus.is_focused(window);
        let here = cx.entity();
        let drawing = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                here.update(cx, |n, _| n.bounds = bounds);
                let n = here.read(cx);
                let set = n.set(window);
                let head = set.caret(n.editor.head());
                let room = f32::from(bounds.size.height);
                let mut down = n.down;
                if on {
                    // The caret is always in sight, and a little more than it.
                    down = down.clamp((head.y + head.h + 4. - room).max(0.), head.y.max(0.)).min((set.high() - room).max(0.));
                }
                here.update(cx, |n, _| n.down = down);
                if on {
                    let focus = here.read(cx).focus.clone();
                    window.handle_input(&focus, ElementInputHandler::new(bounds, here.clone()), cx);
                }
                let n = here.read(cx);
                let at = At::plain(bounds.origin).to(0., -down);
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    if n.kept.is_empty() && n.editor.making().is_none() {
                        let ghost = crate::set::small(words::notes_ghost(), 14., gpui::FontWeight::NORMAL, window);
                        ghost.paint(at.to(0., 1.), light.faint, &light, window);
                    }
                    let (a, b) = n.editor.selection().ends();
                    for (i, (w, y)) in set.0.iter().enumerate() {
                        let at = at.to(0., *y);
                        if on && a != b && i >= a.block && i <= b.block {
                            let from = if i == a.block { a.at } else { 0 };
                            let to = if i == b.block { b.at } else { w.rich.text().len() };
                            for r in w.areas(&(from..to), i < b.block) {
                                window.paint_quad(fill(at.area(r), light.selection).corner_radii(px(3.)));
                            }
                        }
                        w.paint(at, if on { light.ink } else { light.soft }, &light, window);
                        if let Some(r) = n.editor.making().filter(|_| i == n.editor.head().block) {
                            w.paint_making(at, &r, &light, window);
                        }
                    }
                    if on && a == b {
                        window.paint_quad(fill(at.area(Area { w: 1.5, ..head }), light.accent));
                    }
                });
            },
        );
        div()
            .id("notes")
            .key_context("Field")
            .track_focus(&self.focus)
            .flex_none()
            .w_full()
            .h(px(if on { HIGH } else { LOW }))
            .px(px(24.))
            .py(px(if on { 12. } else { 8. }))
            .border_t_1()
            .border_color(light.line)
            .bg(light.note)
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_action(cx.listener(Self::go))
            .on_action(cx.listener(Self::act))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|n, e: &MouseDownEvent, window, cx| {
                    n.stage.update(cx, |s, cx| s.quit_words(cx));
                    window.focus(&n.focus, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    n.goal = None;
                    let at = n.at(e.position, window);
                    match e.click_count {
                        1 => n.editor.go(at, e.modifiers.shift),
                        2 => {
                            let from = n.editor.back(n.editor.forth(at, Reach::Letter), Reach::Word);
                            n.editor.select(from, n.editor.forth(from, Reach::Word));
                        }
                        _ => {
                            let long = n.editor.words_at(at).text().len();
                            n.editor.select(Place { at: 0, ..at }, Place { at: long, ..at });
                        }
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|n, e: &gpui::MouseMoveEvent, window, cx| {
                if e.dragging() && n.focus.is_focused(window) {
                    let at = n.at(e.position, window);
                    n.editor.go(at, true);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|n, e: &ScrollEvent, window, cx| {
                let most = (n.set(window).high() - f32::from(n.bounds.size.height)).max(0.);
                n.down = (n.down - f32::from(e.delta.pixel_delta(px(25.)).y)).clamp(0., most);
                cx.notify();
            }))
            .child(drawing.size_full())
    }
}
