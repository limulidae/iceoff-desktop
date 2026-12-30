//! Paints the sheet and hears the mouse on it.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Corners, CursorStyle, Element, ElementId, ElementInputHandler, Entity, FontWeight, GlobalElementId,
    Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, ScrollDelta, ScrollEvent, Style, Window, fill, point, prelude::*, px, relative, size,
};
use iceoff_doc::{Block, Extent, Role};

use crate::canvas::{Canvas, LABEL, Picture};
use crate::look::{BAR, Light, QUOTE, STEP};
use crate::note;
use crate::outline;
use crate::rail;
use crate::set::{Area, At, small};
use crate::sheet::{Body, Row, Shown};
use crate::words;
use crate::writer::{DESK, Do, HEAD, Hold, Writer};

pub struct Paper {
    pub writer: Entity<Writer>,
}

pub struct Prepared {
    hitbox: Hitbox,
    over: Vec<AnyElement>,
}

impl Element for Paper {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        self.writer.update(cx, |w, cx| w.prepare(bounds, window, cx));
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let mut over = vec![];
        let focused = self.writer.read(cx).focus.is_focused(window);
        let mut beside = if focused { self.beside(cx) } else { vec![] };
        beside.extend(note::all(&self.writer, cx));
        for (mut element, at) in beside {
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                element.prepaint_as_root(at, size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx);
            });
            over.push(element);
        }
        Prepared { hitbox, over }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.writer.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.writer.clone()), cx);
        let focused = focus.is_focused(window);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let w = self.writer.read(cx);
            paint_sheet(w, focused, window);
            rail::paint(w, window);
            for e in &mut prepared.over {
                e.paint(window, cx);
            }
        });
        self.hear(&prepared.hitbox, window, cx);
    }
}

/// A picture for a button, what it does in words and in deed, and whether that is on.
type Tool = (&'static str, &'static str, Do, bool);

impl Paper {
    /// What stands on the sheet and can be pressed: the name of the paragraph in the margin, and what can be done to a table.
    fn beside(&self, cx: &App) -> Vec<(AnyElement, Point<Pixels>)> {
        let w = self.writer.read(cx);
        let light = w.light;
        let at = w.at();
        let here = w.editor.head();
        let row = &w.sheet.rows[here.block];
        let mut made = vec![];
        let shown = 1. - w.quiet.now;
        let named = w.named();
        if shown > 0.02
            && w.hold.is_none()
            && w.is_beside()
            && w.frame.margin * at.zoom >= 90.
            && let Some(r) = w.sheet.rows.get(named)
            && at.point(0., r.top).y > w.frame.view.top() + px(BAR - 10.)
            && at.point(0., r.top + 20.).y < w.frame.view.bottom()
            && let Some(s) = &r.shown
        {
            let writer = self.writer.clone();
            let (name, middle) = match &*r.block {
                Block::Para(p) => (name_of(p.role), s.slots[0].2.base() - s.slots[0].2.size() * 0.36),
                Block::Picture(_) => (words::a_picture(), 14.),
                Block::Table(_) => (words::table(), 20.),
            };
            let name = gpui::div().id("name").w(px(78.)).h(px(24.)).flex().items_center().justify_end().child(
                gpui::div()
                    .id("name-itself")
                    .block_mouse_except_scroll()
                    .px(px(7.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(light.faint.opacity(shown))
                    .hover(|s| s.bg(light.hover).text_color(light.soft))
                    .cursor(CursorStyle::PointingHand)
                    .tooltip(crate::bar::hint(words::name_tip().to_owned(), light))
                    .child(name)
                    .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        writer.update(cx, |w, cx| w.hold_block(named, e.position, cx));
                    }),
            );
            made.push((name.into_any_element(), at.point(0., r.top + middle) - point(at.len(w.frame.margin) - px(6.), px(15.))));
        }
        if shown > 0.02 && w.editor.selection().is_caret() {
            made.extend(note::beside(&self.writer, w, named, shown));
        }
        // The note beside a table stands where its buttons would.
        let asked = w.asks.iter().any(|a| a.place(w.editor.blocks()).is_some_and(|p| p.contains(&here.block)));
        let wet = w.editor.wet().iter().any(|p| p.start == here.block);
        let bar: Option<(Vec<Tool>, f32, f32)> = match row.shown.as_deref() {
            Some(Shown { body: Body::Table(g), .. }) => Some((
                vec![
                    ("row-add", words::add_row(), Do::AddRow, false),
                    ("column-add", words::add_column(), Do::AddColumn, false),
                    ("row-remove", words::remove_row(), Do::RemoveRow, false),
                    ("column-remove", words::remove_column(), Do::RemoveColumn, false),
                    ("head", words::head_row(), Do::Head, g.head),
                    ("trash", words::remove_table(), Do::RemoveBlock, false),
                ],
                w.frame.width,
                row.top,
            )),
            Some(Shown { body: Body::Picture(_, a), .. }) => {
                Some((vec![("trash", words::remove_picture(), Do::RemoveBlock, false)], a.right() - 8., row.top + 8.))
            }
            _ => None,
        };
        if let Some((tools, right, y)) = bar.filter(|_| shown > 0.02 && w.hold.is_none() && !asked) {
            // Beside the table, where it covers nothing; above it only where there is no room beside it.
            let beside = tools.len() > 1 && w.frame.margin * at.zoom >= 60.;
            let wide = 30. * tools.len() as f32 + 8.;
            // Under what there is to say to the wet ink.
            let corner = at.point(right, y) + point(px(0.), px(if beside && wet { 34. } else { 0. }));
            let place = if beside {
                corner + point(px(14.), px(0.))
            } else if tools.len() > 1 {
                corner - point(px(wide), px(42.))
            } else {
                corner - point(px(wide), px(0.))
            };
            let bar = raised(light, shown).id("tools").block_mouse_except_scroll().flex().when(beside, |d| d.flex_col()).p(px(3.)).children(
                tools.into_iter().map(|(icon, tip, what, on)| {
                    let writer = self.writer.clone();
                    crate::bar::button(icon, tip.to_owned(), on, light)
                        .w(px(30.))
                        .h(px(27.))
                        .on_click(move |_, window, cx| writer.update(cx, |w, cx| w.act(&what, window, cx)))
                }),
            );
            made.push((bar.into_any_element(), place));
        }
        // Where the link the caret is in leads.
        if let (true, Some((to, r)), Some(s)) = (w.editor.selection().is_caret(), w.linked(), &row.shown) {
            let (x, y, words) = &s.slots[here.slot];
            let c = words.caret(r.start, false);
            let shown_as = to.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("mailto:");
            let shown_as: String =
                if shown_as.chars().count() > 46 { shown_as.chars().take(45).chain(['…']).collect() } else { shown_as.to_owned() };
            let card = raised(light, 1.)
                .id("link")
                .block_mouse_except_scroll()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(4.))
                .text_size(px(13.))
                .line_height(px(20.))
                .whitespace_nowrap()
                .text_color(light.accent)
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(light.raised.blend(light.hover)))
                .child(shown_as)
                .child(gpui::svg().path("out").size(px(16.)).text_color(light.accent))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, _, cx| cx.open_url(&to));
            let y = row.top + y + words.line_height() * ((c.y / words.line_height()).floor() + 1.) + 3.;
            made.push((card.into_any_element(), at.point(x + c.x, y)));
        }
        // What the figures selected come to, right under them.
        if let (Extent::Cells { block, columns, rows }, Some(f)) = (w.editor.extent(), w.figures())
            && let Some(Shown { body: Body::Table(g), .. }) = w.sheet.rows[block].shown.as_deref()
        {
            let sum: f64 = f.iter().sum();
            let words = words::sum(sum, sum / f.len() as f64);
            let (x, y) = (g.columns[columns.start].0, w.sheet.rows[block].top + g.rows[rows.end - 1].0 + g.rows[rows.end - 1].1 + 8.);
            let card = raised(light, 1.).px(px(11.)).py(px(5.)).text_size(px(13.)).line_height(px(20.)).whitespace_nowrap().child(words);
            made.push((card.into_any_element(), at.point(x, y)));
        }
        made
    }

    fn hear(&self, hitbox: &Hitbox, window: &mut Window, cx: &App) {
        let w = self.writer.read(cx);
        let at = window.mouse_position();
        let (x, y) = w.inside(at);
        let cursor = match (&w.hold, w.grip(x, y)) {
            (Some(Hold::Column { .. } | Hold::Side { .. }), _) => CursorStyle::ResizeLeftRight,
            (Some(Hold::Words { .. }), _) => CursorStyle::IBeam,
            (Some(Hold::Blocks { .. } | Hold::Chapter { to: Some(_), .. }), _) => CursorStyle::ClosedHand,
            (Some(Hold::Chapter { .. }), _) => CursorStyle::PointingHand,
            (Some(Hold::Rail { .. } | Hold::Text { .. }), _) => CursorStyle::Arrow,
            (None, _) if rail::over(w, at).is_some() => CursorStyle::PointingHand,
            (None, _) if rail::is_over(w, at).0 => CursorStyle::Arrow,
            (None, _) if outline::over(w, at).is_some() => CursorStyle::PointingHand,
            (None, Some(_)) => CursorStyle::ResizeLeftRight,
            (None, None) if x < -w.frame.margin || x > w.frame.width + w.frame.margin => CursorStyle::Arrow,
            (None, None) => CursorStyle::IBeam,
        };
        window.set_cursor_style(cursor, hitbox);

        let (writer, hit) = (self.writer.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || !hit.is_hovered(window) {
                return;
            }
            if e.button == MouseButton::Right {
                return writer.update(cx, |w, cx| w.press_other(e.position, window, cx));
            }
            if e.button != MouseButton::Left {
                return;
            }
            writer.update(cx, |w, cx| {
                w.mouse = e.position;
                if let Some(block) = rail::over(w, e.position) {
                    return w.visit(block, cx);
                }
                if rail::is_over(w, e.position).0 {
                    let t = rail::thumb(w);
                    let y = f32::from(e.position.y - w.frame.view.top());
                    let grip = if y >= t.y && y < t.bottom() { y - t.y } else { t.h / 2. };
                    w.hold = Some(Hold::Rail { grip });
                    return w.drag(e.position, window, cx);
                }
                if let Some(block) = outline::over(w, e.position) {
                    w.hold = Some(Hold::Chapter { block, from: e.position, to: None });
                    return cx.notify();
                }
                w.press(e.position, e.click_count, e.modifiers.shift, window, cx);
            });
        });
        let (writer, hit) = (self.writer.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            writer.update(cx, |w, cx| {
                let moved = w.mouse != e.position;
                w.mouse = e.position;
                if w.hold.is_some() {
                    return if e.pressed_button == Some(MouseButton::Left) { w.drag(e.position, window, cx) } else { w.release(window, cx) };
                }
                let (on, near) = rail::is_over(w, e.position);
                if on && hit.is_hovered(window) {
                    w.rail_at = f32::from(e.position.y - w.frame.view.top());
                }
                let over = f32::from(u8::from(hit.is_hovered(window) && near));
                let named = w.named();
                let chapter = outline::over(w, e.position);
                let inked = moved && w.point(e.position, window);
                if moved
                    && (inked
                        || std::mem::replace(&mut w.was_over, chapter) != chapter
                        || over != w.rail.to
                        || w.quiet.to != 0.
                        || over > 0.
                        || named != w.was_named)
                {
                    w.was_named = named;
                    w.rail.to = over;
                    w.quiet.to = 0.;
                    cx.notify();
                }
            });
        });
        let writer = self.writer.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase.bubble() && e.button == MouseButton::Left {
                writer.update(cx, |w, cx| {
                    if w.hold.is_some() {
                        w.release(window, cx);
                    }
                });
            }
        });
        let (writer, hit) = (self.writer.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
            if !phase.bubble() || !hit.should_handle_scroll(window) {
                return;
            }
            // A finger on a trackpad moves the sheet itself; a wheel's click sends it on its way.
            let (by, smooth) = match e.delta {
                ScrollDelta::Pixels(p) => (f32::from(p.y), false),
                ScrollDelta::Lines(l) => (l.y * 34., true),
            };
            writer.update(cx, |w, cx| {
                if e.modifiers.secondary(cx) {
                    // A wheel with the command key held is how sheets are brought nearer everywhere.
                    let to = w.zoom * (by / 400.).exp();
                    return w.zoom(if smooth { w.zoom + 0.1 * by.signum() } else { to }, cx);
                }
                w.scroll_by(-by / w.zoom, smooth, cx);
            });
        });
    }
}

/// A small card that lies above the sheet.
fn raised(light: Light, shown: f32) -> gpui::Div {
    let shadow = gpui::BoxShadow {
        blur_radius: px(14.),
        color: light.shadow.opacity(0.5),
        inset: false,
        offset: point(px(0.), px(3.)),
        spread_radius: px(0.),
    };
    gpui::div().rounded(px(9.)).bg(light.raised).border_1().border_color(light.line).shadow(vec![shadow]).opacity(shown)
}

pub fn name_of(role: Role) -> &'static str {
    match role {
        Role::Title => words::title(),
        Role::Heading(1) => words::heading1(),
        Role::Heading(2) => words::heading2(),
        Role::Heading(_) => words::heading3(),
        Role::Body => words::body(),
        Role::Quote => words::quote(),
        Role::Bullet => words::bullets(),
        Role::Number => words::numbers(),
        Role::Task(_) => words::tasks(),
    }
}

fn paint_sheet(w: &Writer, focused: bool, window: &mut Window) {
    let light = &w.light;
    let origin = w.at();
    let f = w.frame;
    window.paint_quad(fill(f.view, light.sheet));

    let (top, bottom) = (w.scroll - DESK - HEAD - 60., w.scroll - DESK - HEAD + f.high() + 60.);
    for (k, y) in w.sheet.pages.iter().enumerate().map(|(k, p)| (k, p.from)).filter(|(_, y)| *y > top && *y < bottom) {
        let words = small(&(k + 2).to_string(), 11., FontWeight::NORMAL, window);
        let right = f32::from(f.view.size.width) / f.zoom - f.left - 40.;
        let y = y - 6.;
        window.paint_quad(fill(origin.area(Area { h: 1., w: 22., x: right - 22., y }), light.line));
        words.paint(origin.to(right - 29. - words.end_of(0), y - words.line_height() / 2.), light.faint, light, window);
    }

    paint_asked(w, origin, window);
    let (blocks, slide) = (&w.marked.0, w.marked.1.now.min(1.));
    if slide > 0.01
        && let Some(rows) = w.sheet.rows.get(blocks.clone()).filter(|r| !r.is_empty())
    {
        let (a, b) = (rows[0].top - 6., rows[rows.len() - 1].bottom() + 6.);
        window.paint_quad(
            fill(origin.area(Area { h: b - a, w: f.width + 24., x: -12., y: a }), light.accent.opacity(0.11 * slide)).corner_radii(origin.len(8.)),
        );
    }

    let extent = w.editor.extent();
    let selected = !w.editor.selection().is_caret();
    let cells = matches!(extent, Extent::Cells { .. });
    let color = if focused { light.selection } else { light.selection.opacity(0.55) };
    let last = w.editor.selection().ends().1.block;
    // Which figure it is that still tells an old total.
    let echoes: Vec<_> = w.echoes.iter().flat_map(|e| e.places(w.editor.blocks())).collect();
    let mut i = w.sheet.row_at(top);
    while let Some(r) = w.sheet.rows.get(i).filter(|r| r.top < bottom) {
        let Some(shown) = r.shown.as_deref() else { break };
        let at = origin.to(0., r.top);
        for (_, range) in echoes.iter().filter(|e| e.0 == i) {
            let (x, y, words) = &shown.slots[0];
            for a in words.areas(range, false) {
                let a = Area { h: a.h - 4., w: a.w + 4., x: a.x - 2., y: a.y + 2. };
                window.paint_quad(fill(at.to(*x, *y).area(a), light.wet.opacity(0.14)).corner_radii(at.len(4.)));
            }
        }
        for (x, y, words) in &shown.slots {
            words.paint_back(at.to(*x, *y), light, window);
        }
        for (k, h) in w.found.iter().flat_map(|f| f.hits.iter().enumerate()).filter(|(_, h)| h.block == i) {
            let (x, y, words) = &shown.slots[h.slot];
            let now = w.found.as_ref().is_some_and(|f| f.now == k);
            for a in words.areas(&h.range, false) {
                let a = Area { h: a.h - 6., y: a.y + 3., ..a };
                window.paint_quad(fill(at.to(*x, *y).area(a), light.found.opacity(if now { 0.6 } else { 0.28 })).corner_radii(at.len(3.)));
            }
        }
        if selected && w.found.as_ref().is_none_or(|f| f.hits.get(f.now).is_none_or(|h| h.ends() != w.editor.selection().ends())) {
            match &shown.body {
                Body::Table(g) if cells || shown.slots.len() > 1 && matches!(extent, Extent::Across { .. }) => {
                    for s in 0..shown.slots.len() {
                        if extent.within(w.editor.blocks(), i, s).is_some() {
                            window.paint_quad(fill(at.area(g.cell(s)), color));
                        }
                    }
                }
                _ => {
                    for (s, (x, y, words)) in shown.slots.iter().enumerate() {
                        let Some(range) = extent.within(w.editor.blocks(), i, s) else { continue };
                        let areas = words.areas(&range, i < last);
                        paint_selection(&areas, at.to(*x, *y), color, window);
                    }
                    if let Body::Picture(_, a) = &shown.body
                        && matches!(extent, Extent::Across { .. })
                        && extent.within(w.editor.blocks(), i, 0).is_some()
                    {
                        window.paint_quad(
                            gpui::outline(
                                at.area(Area { h: a.h + 6., w: a.w + 6., x: a.x - 3., y: a.y - 3. }),
                                light.accent,
                                gpui::BorderStyle::Solid,
                            )
                            .border_widths(at.len(2.))
                            .corner_radii(at.len(9.)),
                        );
                    }
                }
            }
        }
        paint_row(w, (i, r, shown), focused, at, window);
        i += 1;
    }

    match &w.hold {
        // What is dragged pales where it was, and a line shows where it would come to stand.
        Some(Hold::Blocks { blocks, to: Some(to), .. }) => {
            let rows = &w.sheet.rows;
            let (a, b) = (rows[blocks.start].top - 4., rows[blocks.end - 1].bottom() + 4.);
            window.paint_quad(fill(origin.area(Area { h: b - a, w: f.width + 40., x: -30., y: a }), light.sheet.opacity(0.62)));
            if *to < blocks.start || *to > blocks.end {
                let y = match (to.checked_sub(1).map(|k| rows[k].bottom()), rows.get(*to)) {
                    (Some(above), Some(below)) => (above + below.top) / 2.,
                    (Some(above), None) => above + 8.,
                    _ => -8.,
                };
                window.paint_quad(fill(origin.area(Area { h: 3., w: f.width, x: 0., y: y - 1.5 }), light.accent).corner_radii(origin.len(1.5)));
            }
        }
        Some(Hold::Text { to: Some((to, late)), .. }) => {
            if let Some(a) = w.sheet.caret(*to, *late) {
                window.paint_quad(fill(origin.area(Area { w: 2.5, x: a.x - 1.2, ..a }), light.accent).corner_radii(origin.len(1.2)));
            }
        }
        _ => {}
    }

    let head = w.editor.head();
    if let (Some(range), Some(shown)) = (w.editor.making(), w.sheet.rows[head.block].shown.as_deref()) {
        let (x, y, words) = &shown.slots[head.slot];
        words.paint_making(origin.to(*x, w.sheet.rows[head.block].top + y), &range, light, window);
    }
    if focused && !selected {
        let now = Instant::now();
        let (glow, _) = w.caret.glow(now);
        let a = w.caret.area(now);
        window.paint_quad(fill(origin.area(Area { w: 2., x: a.x - 1.4, ..a }), light.accent.opacity(glow)).corner_radii(origin.len(1.)));
    }
    // The words go under the top of the window.
    if w.scroll > 0.5 {
        let view = At::plain(f.view.origin);
        let wide = f32::from(f.view.size.width);
        window.paint_quad(fill(view.area(Area { h: BAR, w: wide, x: 0., y: 0. }), light.sheet));
        window.paint_quad(fill(view.area(Area { h: 1., w: wide, x: 0., y: BAR - 1. }), light.line.opacity((w.scroll / 40.).min(1.) * 0.9)));
    }
    outline::paint(w, window);
}

/// What the AI is asked about, and a light that goes over it while it is at it.
fn paint_asked(w: &Writer, at: At, window: &mut Window) {
    let light = &w.light;
    for a in &w.asks {
        let Some(range) = a.place(w.editor.blocks()) else { continue };
        let (top, bottom) = (w.sheet.rows[range.start].top - 7., w.sheet.rows[range.end - 1].bottom() + 7.);
        let slots = w.sheet.rows[range].iter().filter_map(|r| r.shown.as_ref()?.slots.first().map(|s| s.2.reach()));
        let left = 16. + slots.fold(0., f32::max);
        let area = Area { h: bottom - top, w: w.frame.width + 16. + left, x: -left, y: top };
        let round = at.len(10.);
        // Where it is about a few words, those are what stands out.
        if a.few.is_none() || a.scope != crate::ask::Scope::Here || a.is_working() {
            window.paint_quad(fill(at.area(area), light.wet.opacity(if light.night { 0.12 } else { 0.06 })).corner_radii(round));
        }
        window.paint_quad(fill(at.area(Area { w: 3., ..area }), light.wet.opacity(0.75)).corner_radii(at.len(1.5)));
        if a.is_working() {
            let t = (a.since.elapsed().as_secs_f32() / 1.9).fract();
            let wide = 220.;
            let x = area.x - wide + (area.w + 2. * wide) * t;
            let (from, to) = (x.max(area.x + 3.), (x + wide).min(area.right()));
            if to > from {
                let glow = |x: f32| light.wet.opacity(0.1 * (1. - ((x - from.midpoint(to)).abs() / (wide / 2.)).min(1.)));
                let middle = from.midpoint(to);
                for (a, b) in [(from, middle), (middle, to)] {
                    let back = gpui::linear_gradient(90., gpui::linear_color_stop(glow(a), 0.), gpui::linear_color_stop(glow(b), 1.));
                    window.paint_quad(fill(at.area(Area { w: b - a, x: a, ..area }), back));
                }
            }
        }
    }
}

/// Lines selected one under the other, rounded where the whole of them has a corner.
fn paint_selection(areas: &[Area], at: At, color: Hsla, window: &mut Window) {
    for (k, a) in areas.iter().enumerate() {
        let (above, below) = (k.checked_sub(1).map(|k| areas[k]), areas.get(k + 1));
        let covered = |n: Option<Area>, x: f32| n.is_some_and(|n| x >= n.x - 0.5 && x <= n.right() + 0.5);
        let r = |free: bool| at.len(if free { 4. } else { 0. });
        let corners = Corners {
            bottom_left: r(!covered(below.copied(), a.x)),
            bottom_right: r(!covered(below.copied(), a.right())),
            top_left: r(!covered(above, a.x)),
            top_right: r(!covered(above, a.right())),
        };
        window.paint_quad(fill(at.area(*a), color).corner_radii(corners));
    }
}

/// What of a block is only there while it is written: hints in what is empty, the frame around what the caret is in.
fn paint_row(w: &Writer, (i, r, shown): (usize, &Row, &Shown), focused: bool, at: At, window: &mut Window) {
    let mut light = w.light;
    let dried = w.dried(&r.block);
    light.wet = light.wet.blend(light.ink.opacity(dried));
    light.damp = light.damp.opacity(1. - dried);
    light.gone = light.gone.opacity(1. - dried);
    let new = w.fresh.iter().rev().find(|f| Arc::ptr_eq(&f.block, &r.block)).map(|f| (f.from, f.since.elapsed().as_secs_f32()));
    let light = &light;
    let here = w.editor.head();
    match &shown.body {
        Body::Para => {
            let (x, y, words) = &shown.slots[0];
            let role = r.role();
            let empty = w.editor.blocks().len() == 1 || role.is_heading();
            if words.rich.is_empty() && here.block == i && empty {
                let ghost = if role == Role::Body { words::start() } else { name_of(role) };
                let ghost = crate::set::Words::new(
                    &ghost.into(),
                    crate::look::setting_of(role),
                    &crate::set::Way { balance: false, figures: false, fine: false, hang: false, margin: 0., width: 9999. },
                    window,
                );
                ghost.paint(at.to(*x, *y), light.faint.opacity(0.6), light, window);
            }
            if words.is_new() && light.damp.a > 0. {
                // A line that is new as a whole has a bar beside it, in one with that of the next.
                let next = w.sheet.rows.get(i + 1).filter(|n| {
                    n.shown.as_ref().is_some_and(|s| matches!(s.body, Body::Para) && s.slots[0].2.is_new()) && !w.dried(&n.block).is_normal()
                });
                let high = next.map_or(words.height() - 4., |n| n.top - r.top);
                window
                    .paint_quad(fill(at.area(Area { h: high, w: 2., x: -15., y: y + 2. }), light.wet.opacity(0.55 * light.damp.a / w.light.damp.a)));
            }
            paint_block((&w.sheet.rows, i), shown, w.frame.width, at, light, new, window);
        }
        Body::Picture(_, a) => {
            paint_block((&w.sheet.rows, i), shown, w.frame.width, at, light, new, window);
            let on = here.block == i && focused;
            if on {
                window.paint_quad(
                    gpui::outline(at.area(Area { h: a.h + 6., w: a.w + 6., x: a.x - 3., y: a.y - 3. }), light.accent, gpui::BorderStyle::Solid)
                        .border_widths(at.len(2.))
                        .corner_radii(at.len(9.)),
                );
            }
            let (mx, my) = w.inside(w.mouse);
            if on || a.has(mx, my - r.top) {
                for x in [a.x + 7., a.right() - 12.] {
                    let grip = Area { h: 40., w: 5., x, y: a.y + a.h / 2. - 20. };
                    window.paint_quad(
                        fill(at.area(grip), gpui::white().opacity(0.92))
                            .corner_radii(at.len(2.5))
                            .border_widths(at.len(0.5))
                            .border_color(gpui::black().opacity(0.35)),
                    );
                }
            }
            let (x, y, words) = &shown.slots[0];
            if words.rich.is_empty() && on {
                let ghost = small(words::caption(), 13.5, FontWeight::NORMAL, window);
                ghost.paint(at.to(*x, *y + 1.), light.faint, light, window);
            }
        }
        Body::Table(g) => {
            let (mx, my) = w.inside(w.mouse);
            if here.block == i || (Area { h: shown.height, w: w.frame.width, x: 0., y: r.top }).has(mx, my) {
                for (x, width) in &g.columns[..g.columns.len() - 1] {
                    window.paint_quad(fill(at.area(Area { h: shown.height, w: 1., x: (x + width).round(), y: 0. }), light.line.opacity(0.8)));
                }
            }
            if focused && here.block == i && w.editor.selection().anchor.same_words(here) {
                let c = g.cell(here.slot);
                window.paint_quad(
                    gpui::outline(at.area(Area { h: c.h - 1., w: c.w + 1., ..c }), light.accent, gpui::BorderStyle::Solid)
                        .border_widths(at.len(1.5))
                        .corner_radii(at.len(4.)),
                );
            }
            paint_block((&w.sheet.rows, i), shown, w.frame.width, at, light, new, window);
        }
    }
}

/// Letters that are just being written: from which on, and for how many seconds.
type New = Option<(usize, f32)>;

/// A block as it is in the document, on the screen or on a printed page.
pub fn paint_block((rows, i): (&[Row], usize), shown: &Shown, wide: f32, at: At, light: &Light, new: New, canvas: &mut dyn Canvas) {
    let r = &rows[i];
    match &shown.body {
        Body::Para => {
            let (x, y, words) = &shown.slots[0];
            let role = r.role();
            let color = match role {
                Role::Quote => light.soft,
                Role::Task(true) => light.faint,
                _ => light.ink,
            };
            if role == Role::Quote {
                // One bar beside quotes that follow each other.
                let first = i == 0 || rows[i - 1].role() != Role::Quote;
                let last = rows.get(i + 1).is_none_or(|n| n.role() != Role::Quote);
                let (from, to) = (if first { 4. } else { 0. }, if last { 4. } else { 0. });
                canvas.quad(
                    fill(at.area(Area { h: words.height() - from - to, w: 3., x: x - QUOTE, y: from }), light.accent.opacity(0.55))
                        .corner_radii(at.len(1.5)),
                );
            }
            if role.is_list() {
                canvas.slot(LABEL);
                paint_sign(r, at.to(*x, *y), words.base(), words.size(), light, canvas);
                canvas.slot(0);
            }
            words.paint_new(at.to(*x, *y), color, light, new, canvas);
        }
        Body::Picture(picture, a) => {
            let bounds = at.area(*a);
            match (picture, &*r.block) {
                (Some(drawn), Block::Picture(p)) => canvas.picture(bounds, at.len(6.), &Picture { drawn, file: &p.file }),
                _ => canvas.quad(fill(bounds, light.hover).corner_radii(at.len(6.))),
            }
            let (x, y, words) = &shown.slots[0];
            canvas.slot(1);
            words.paint_new(at.to(*x, *y), light.soft, light, new, canvas);
        }
        Body::Table(g) => {
            for (k, (y, h)) in g.rows.iter().enumerate() {
                let head = g.head && k == 0 && g.rows.len() > 1;
                // The lines that matter are dark: under the names of the columns, and over what they add up to.
                let strong = head || g.sums.get(k + 1) == Some(&true);
                let line = Area { h: 1., w: wide, x: 0., y: (y + h).round() - 1. };
                canvas.quad(fill(at.area(line), if strong { light.soft } else { light.line }));
            }
            if !g.head {
                canvas.quad(fill(at.area(Area { h: 1., w: wide, x: 0., y: 0. }), light.line));
            }
            for (s, (x, y, words)) in shown.slots.iter().enumerate() {
                canvas.slot(s);
                words.paint_new(at.to(*x, *y), if g.head && s < g.columns.len() { light.soft } else { light.ink }, light, new, canvas);
            }
        }
    }
}

/// The names of a table's columns alone, as they stand again above what goes on on the next page.
pub fn paint_head(shown: &Shown, wide: f32, at: At, light: &Light, canvas: &mut dyn Canvas) {
    let Body::Table(g) = &shown.body else { return };
    canvas.quad(fill(at.area(Area { h: 1., w: wide, x: 0., y: g.rows[0].1.round() - 1. }), light.soft));
    for (x, y, words) in &shown.slots[..g.columns.len()] {
        words.paint(at.to(*x, *y), light.soft, light, canvas);
    }
}

/// What stands before a point of a list.
fn paint_sign(r: &Row, at: At, base: f32, em: f32, light: &Light, canvas: &mut dyn Canvas) {
    let middle = base - em * 0.36;
    let depth = r.block.as_para().map_or(0, |p| p.depth);
    match r.role() {
        Role::Bullet => match depth % 3 {
            0 => canvas.quad(fill(at.area(Area { h: 5.5, w: 5.5, x: -STEP / 2. - 4., y: middle - 2.75 }), light.soft).corner_radii(at.len(2.75))),
            1 => canvas.quad(
                gpui::outline(at.area(Area { h: 6., w: 6., x: -STEP / 2. - 4., y: middle - 3. }), light.soft, gpui::BorderStyle::Solid)
                    .border_widths(at.len(1.25))
                    .corner_radii(at.len(3.)),
            ),
            _ => canvas.quad(fill(at.area(Area { h: 1.5, w: 8., x: -STEP / 2. - 5., y: middle - 0.75 }), light.soft)),
        },
        // One that was taken out has no number any more.
        Role::Number if r.number == 0 => {}
        Role::Number => {
            let n = r.number;
            let text = match depth % 3 {
                0 => format!("{n}."),
                1 => format!("{}.", letters(n)),
                _ => format!("{n})"),
            };
            let words = small(&text, em * 0.94, FontWeight::NORMAL, canvas.window());
            words.paint(at.to(-7. - words.end_of(0), base - words.base()), light.soft, light, canvas);
        }
        Role::Task(done) => {
            let a = Area { h: 17., w: 17., x: -STEP + 1., y: middle - 8.5 };
            if done {
                canvas.quad(fill(at.area(a), light.accent).corner_radii(at.len(5.)));
                let o = at.to(a.x, a.y);
                canvas.stroke(&[o.point(4.6, 8.9), o.point(7.4, 11.7), o.point(12.5, 5.8)], at.len(1.9), light.sheet);
            } else {
                canvas.quad(gpui::outline(at.area(a), light.faint, gpui::BorderStyle::Solid).border_widths(at.len(1.5)).corner_radii(at.len(5.)));
            }
        }
        _ => {}
    }
}

/// a, b … z, aa, ab.
fn letters(mut n: usize) -> String {
    let mut made = vec![];
    while n > 0 {
        made.push(b'a' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    made.reverse();
    String::from_utf8(made).unwrap_or_default()
}
