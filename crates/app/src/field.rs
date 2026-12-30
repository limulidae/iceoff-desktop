//! One line to type in: for finding words, and for a link's address.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, CursorStyle, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    MouseDownEvent, Pixels, Point, Render, UTF16Selection, Window, canvas, div, fill, prelude::*, px,
};
use iceoff_doc::{Block, Editor, Place, Reach, Role};

use crate::look::{Light, Setting, setting_of};
use crate::set::{At, Way as Setting_, Words};
use crate::writer::{Do, Go, Way, bytes_of};

const EM: f32 = 14.;

pub enum Said {
    Changed,
    /// Enter, and whether with Shift.
    Enter(bool),
    Leave,
}

pub struct Field {
    editor: Editor,
    focus: FocusHandle,
    pub light: Light,
    ghost: &'static str,
    bounds: Bounds<Pixels>,
    /// How far a text longer than the field is moved along.
    along: f32,
    /// How wide its lines are, where it has more than one.
    wide: Option<f32>,
}

impl EventEmitter<Said> for Field {}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(text: &str, ghost: &'static str, light: Light, cx: &mut Context<Self>) -> Self {
        let mut editor = Editor::new(vec![Block::para(Role::Body, text)]);
        editor.select_all();
        Self { along: 0., bounds: Bounds::default(), editor, focus: cx.focus_handle(), ghost, light, wide: None }
    }

    /// Lets it grow downwards when a line is full.
    pub fn wrapped(mut self, wide: f32) -> Self {
        self.wide = Some(wide);
        self
    }

    pub fn text(&self) -> &str {
        self.editor.words().text()
    }

    pub fn empty(&mut self, cx: &mut Context<Self>) {
        self.editor = Editor::new(vec![Block::para(Role::Body, "")]);
        self.along = 0.;
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.editor.select_all();
        cx.notify();
    }

    fn words(&self, window: &Window) -> Words {
        let setting = Setting { line: 22., size: EM, ..setting_of(Role::Body) };
        Words::new(
            self.editor.words(),
            setting,
            &Setting_ { balance: false, figures: false, fine: false, hang: false, margin: 0., width: self.wide.unwrap_or(99_999.) },
            window,
        )
    }

    fn place(&self, at: Point<Pixels>, window: &Window) -> Place {
        let x = f32::from(at.x - self.bounds.left()) + self.along;
        Place { at: self.words(window).place(x, f32::from(at.y - self.bounds.top())).0, ..Place::default() }
    }

    fn go(&mut self, &Go { keep, way }: &Go, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        let (selection, head) = (self.editor.selection(), self.editor.head());
        let to = match way {
            Way::Left if !keep && !selection.is_caret() => selection.ends().0,
            Way::Right if !keep && !selection.is_caret() => selection.ends().1,
            Way::Left => self.editor.back(head, Reach::Letter),
            Way::Right => self.editor.forth(head, Reach::Letter),
            Way::WordLeft => self.editor.back(head, Reach::Word),
            Way::WordRight => self.editor.forth(head, Reach::Word),
            Way::Down | Way::PageDown | Way::End | Way::LineEnd | Way::ParaEnd => self.editor.end(),
            _ => Place::default(),
        };
        self.editor.go(to, keep);
        cx.notify();
    }

    fn act(&mut self, what: &Do, _: &mut Window, cx: &mut Context<Self>) {
        match *what {
            Do::Enter => return cx.emit(Said::Enter(false)),
            Do::EnterBack => return cx.emit(Said::Enter(true)),
            Do::Leave => return cx.emit(Said::Leave),
            Do::Erase { forward, word } => self.editor.erase(forward, if word { Reach::Word } else { Reach::Letter }),
            Do::EraseLine => {
                self.editor.go(Place::default(), true);
                self.editor.erase(false, Reach::Letter);
            }
            Do::Undo => self.editor.undo(),
            Do::Redo => self.editor.redo(),
            Do::SelectAll => return self.select_all(cx),
            Do::Copy | Do::Cut => {
                let text: String = self.editor.copy().iter().map(|b| b.words(0).text()).collect();
                if !text.is_empty() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    if *what == Do::Cut {
                        self.editor.erase(false, Reach::Letter);
                    }
                }
            }
            Do::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.editor.insert(&text.lines().map(str::trim).collect::<Vec<_>>().join(" "));
                }
            }
            // What is not for a line this short is for the window.
            _ => return cx.propagate(),
        }
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(Said::Changed);
        cx.notify();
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
            let r = self.bytes(&r);
            self.editor.select(Place { at: r.start, ..Place::default() }, Place { at: r.end, ..Place::default() });
        }
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let bytes = self.bytes(&range);
        adjusted.replace(self.units(&bytes));
        Some(self.text()[bytes].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let s = self.editor.selection();
        Some(UTF16Selection { range: self.units(&(s.ends().0.at..s.ends().1.at)), reversed: s.head < s.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor.making().map(|r| self.units(&r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.settle();
        self.changed(cx);
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        if self.editor.making().is_some() {
            self.editor.unmake();
        } else {
            self.take(range);
        }
        self.editor.insert(&text.replace(['\n', '\r'], " "));
        self.changed(cx);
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
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.bytes(&range);
        let a = self.words(window).caret(r.start, false);
        Some(At::plain(bounds.origin).to(-self.along, 0.).area(crate::set::Area { h: a.h + 5., w: 1., ..a }))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let at = self.place(at, window).at;
        Some(self.units(&(at..at)).start)
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let here = cx.entity();
        let words = self.words(window);
        let wraps = self.wide.is_some();
        div()
            .key_context("Field")
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .when(wraps, |d| d.w_full())
            .when(!wraps, |d| d.flex_1())
            .min_w_0()
            .h(px(words.height().max(22.)))
            .overflow_hidden()
            .on_action(cx.listener(Self::go))
            .on_action(cx.listener(Self::act))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|f, e: &MouseDownEvent, window, cx| {
                    window.focus(&f.focus, cx);
                    let at = f.place(e.position, window);
                    if e.click_count > 1 {
                        f.editor.select_all()
                    } else {
                        f.editor.go(at, e.modifiers.shift)
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|f, e: &gpui::MouseMoveEvent, window, cx| {
                if e.dragging() && f.focus.is_focused(window) {
                    let at = f.place(e.position, window);
                    f.editor.go(at, true);
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let focus = here.read(cx).focus.clone();
                        window.handle_input(&focus, ElementInputHandler::new(bounds, here.clone()), cx);
                        let caret = here.update(cx, |f, _| {
                            f.bounds = bounds;
                            let a = words.caret(f.editor.head().at, false);
                            let wide = f32::from(bounds.size.width);
                            if f.wide.is_none() {
                                f.along = f.along.clamp((a.x + 3. - wide).max(0.), a.x.max(0.)).min((words.end_of(0) + 3. - wide).max(0.));
                            }
                            a
                        });
                        let f = here.read(cx);
                        let at = At::plain(bounds.origin).to(-f.along, 0.);
                        let s = f.editor.selection();
                        if words.rich.is_empty() {
                            let ghost = crate::set::small(f.ghost, EM, gpui::FontWeight::NORMAL, window);
                            ghost.paint(at.to(0., 0.5), f.light.faint, &f.light, window);
                        }
                        for a in words.areas(&(s.ends().0.at..s.ends().1.at), false) {
                            window.paint_quad(fill(at.area(a), f.light.selection).corner_radii(px(3.)));
                        }
                        words.paint(at, f.light.ink, &f.light, window);
                        if let Some(r) = f.editor.making() {
                            words.paint_making(at, &r, &f.light, window);
                        }
                        if s.is_caret() && focus.is_focused(window) {
                            window.paint_quad(fill(at.area(crate::set::Area { w: 1.5, ..caret }), f.light.accent));
                        }
                    },
                )
                .size_full(),
            )
    }
}
