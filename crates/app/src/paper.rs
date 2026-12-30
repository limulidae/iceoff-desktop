//! Paints the sheet and hears the mouse on it.

use std::time::Instant;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Corners, CursorStyle, Element, ElementId, ElementInputHandler, Entity, FontWeight, GlobalElementId,
    Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder,
    Pixels, Point, ScrollDelta, ScrollEvent, Style, Window, fill, point, prelude::*, px, relative, size,
};
use iceoff_doc::{Extent, Role};

use crate::look::{QUOTE, STEP};
use crate::rail;
use crate::set::{Area, small};
use crate::sheet::{Body, Row, Shown};
use crate::words;
use crate::writer::{DESK, Do, FOOT, HEAD, Hold, Told, Writer};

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
        for (mut element, at) in self.beside(cx) {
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
        let origin = w.origin();
        let here = w.editor.head();
        let row = &w.sheet.rows[here.block];
        let mut made = vec![];
        let shown = 1. - w.quiet.now;
        if shown > 0.02
            && w.editor.selection().is_caret()
            && w.frame.margin >= 90.
            && let (Some(p), Some(s)) = (row.block.as_para(), &row.shown)
        {
            let writer = self.writer.clone();
            let words = &s.slots[0].2;
            let y = row.top + words.base() - words.size() * 0.36 - 12.;
            let name = gpui::div()
                .id("style")
                .w(px(78.))
                .h(px(24.))
                .flex()
                .items_center()
                .justify_end()
                .child(
                    gpui::div()
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(6.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(light.faint.opacity(shown))
                        .hover(|s| s.bg(light.hover).text_color(light.soft))
                        .child(name_of(p.role)),
                )
                .cursor(CursorStyle::PointingHand)
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    writer.update(cx, |_, cx| cx.emit(Told::Style(e.position)));
                });
            made.push((name.into_any_element(), origin + point(px(-w.frame.margin + 6.), px(y))));
        }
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
                row.top - 42.,
            )),
            Some(Shown { body: Body::Picture(_, a), .. }) => {
                Some((vec![("trash", words::remove_picture(), Do::RemoveBlock, false)], a.right() - 8., row.top + 8.))
            }
            _ => None,
        };
        if let Some((tools, right, y)) = bar.filter(|_| shown > 0.02 && w.hold.is_none()) {
            let wide = 30. * tools.len() as f32 + 8.;
            let bar = gpui::div()
                .id("tools")
                .occlude()
                .flex()
                .p(px(3.))
                .rounded(px(9.))
                .bg(light.raised)
                .border_1()
                .border_color(light.line)
                .shadow(vec![gpui::BoxShadow {
                    blur_radius: px(14.),
                    color: light.shadow.opacity(0.5),
                    inset: false,
                    offset: point(px(0.), px(3.)),
                    spread_radius: px(0.),
                }])
                .opacity(shown)
                .children(tools.into_iter().map(|(icon, tip, what, on)| {
                    let writer = self.writer.clone();
                    crate::bar::button(icon, tip.to_owned(), on, light)
                        .size(px(30.))
                        .h(px(26.))
                        .on_click(move |_, window, cx| writer.update(cx, |w, cx| w.act(&what, window, cx)))
                }));
            made.push((bar.into_any_element(), origin + point(px(right - wide), px(y))));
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
            (Some(Hold::Rail { .. }), _) => CursorStyle::Arrow,
            (None, _) if rail::over(w, at).is_some() => CursorStyle::PointingHand,
            (None, _) if rail::is_over(w, at) => CursorStyle::Arrow,
            (None, Some(_)) => CursorStyle::ResizeLeftRight,
            (None, None) if x < -w.frame.margin || x > w.frame.width + w.frame.margin => CursorStyle::Arrow,
            (None, None) => CursorStyle::IBeam,
        };
        window.set_cursor_style(cursor, hitbox);

        let (writer, hit) = (self.writer.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || e.button != MouseButton::Left || !hit.is_hovered(window) {
                return;
            }
            writer.update(cx, |w, cx| {
                w.mouse = e.position;
                if let Some(block) = rail::over(w, e.position) {
                    let y = w.sheet.rows[block].top + HEAD + DESK - w.frame.high() * 0.14;
                    return w.scroll_to(y, true, cx);
                }
                if rail::is_over(w, e.position) {
                    let t = rail::thumb(w);
                    let y = f32::from(e.position.y - w.frame.view.top());
                    let grip = if y >= t.y && y < t.bottom() { y - t.y } else { t.h / 2. };
                    w.hold = Some(Hold::Rail { grip });
                    return w.drag(e.position, window, cx);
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
                    return if e.pressed_button == Some(MouseButton::Left) { w.drag(e.position, window, cx) } else { w.release(cx) };
                }
                let over = f32::from(u8::from(hit.is_hovered(window) && rail::is_over(w, e.position)));
                if moved && (over != w.rail.to || w.quiet.to != 0. || over > 0.) {
                    w.rail.to = over;
                    w.quiet.to = 0.;
                    cx.notify();
                }
            });
        });
        let writer = self.writer.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() && e.button == MouseButton::Left {
                writer.update(cx, |w, cx| {
                    if w.hold.is_some() {
                        w.release(cx);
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
            writer.update(cx, |w, cx| w.scroll_by(-by, smooth, cx));
        });
    }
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
    let origin = w.origin();
    let (f, high) = (w.frame, w.sheet.height());
    let sheet = Area { h: (high + HEAD + FOOT).max(f.high() - 2. * DESK), w: f.width + 2. * f.margin, x: -f.margin, y: -HEAD };
    let shadow = |blur: f32, y: f32, a: f32| gpui::BoxShadow {
        blur_radius: px(blur),
        color: light.shadow.opacity(a),
        inset: false,
        offset: point(px(0.), px(y)),
        spread_radius: px(0.),
    };
    let round = Corners::all(px(6.));
    window.paint_drop_shadows(sheet.at(origin), round, &[shadow(2., 1., 0.55), shadow(22., 6., 0.3)]);
    window.paint_quad(fill(sheet.at(origin), light.sheet).corner_radii(round));

    let (top, bottom) = (w.scroll - DESK - HEAD - 60., w.scroll - DESK - HEAD + f.high() + 60.);
    for (k, y) in w.sheet.pages.iter().enumerate().filter(|(_, y)| **y > top && **y < bottom) {
        let words = small(&(k + 2).to_string(), 11., FontWeight::NORMAL, window);
        let right = f.width + f.margin;
        let y = *y - 6.;
        window.paint_quad(fill(Area { h: 1., w: 22., x: right - 22., y }.at(origin), light.line));
        words.paint(origin + point(px(right - 29. - words.end_of(0)), px(y - words.line_height() / 2.)), light.faint, light, window);
    }

    let extent = w.editor.extent();
    let selected = !w.editor.selection().is_caret();
    let cells = matches!(extent, Extent::Cells { .. });
    let color = if focused { light.selection } else { light.selection.opacity(0.55) };
    let last = w.editor.selection().ends().1.block;
    let mut i = w.sheet.row_at(top);
    while let Some(r) = w.sheet.rows.get(i).filter(|r| r.top < bottom) {
        let Some(shown) = r.shown.as_deref() else { break };
        let at = origin + point(px(0.), px(r.top));
        for (x, y, words) in &shown.slots {
            words.paint_back(at + point(px(*x), px(*y)), light, window);
        }
        if selected {
            match &shown.body {
                Body::Table(g) if cells || shown.slots.len() > 1 && matches!(extent, Extent::Across { .. }) => {
                    for s in 0..shown.slots.len() {
                        if extent.within(w.editor.blocks(), i, s).is_some() {
                            window.paint_quad(fill(g.cell(s).at(at), color));
                        }
                    }
                }
                _ => {
                    for (s, (x, y, words)) in shown.slots.iter().enumerate() {
                        let Some(range) = extent.within(w.editor.blocks(), i, s) else { continue };
                        let areas = words.areas(&range, i < last);
                        paint_selection(&areas, at + point(px(*x), px(*y)), color, window);
                    }
                    if let Body::Picture(_, a) = &shown.body
                        && matches!(extent, Extent::Across { .. })
                        && extent.within(w.editor.blocks(), i, 0).is_some()
                    {
                        window.paint_quad(
                            gpui::outline(Area { h: a.h + 6., w: a.w + 6., x: a.x - 3., y: a.y - 3. }.at(at), light.accent, gpui::BorderStyle::Solid)
                                .border_widths(px(2.))
                                .corner_radii(px(9.)),
                        );
                    }
                }
            }
        }
        paint_row(w, i, r, shown, at, window);
        i += 1;
    }

    let head = w.editor.head();
    if let (Some(range), Some(shown)) = (w.editor.making(), w.sheet.rows[head.block].shown.as_deref()) {
        let (x, y, words) = &shown.slots[head.slot];
        words.paint_making(origin + point(px(*x), px(w.sheet.rows[head.block].top + y)), &range, light, window);
    }
    if focused && !selected {
        let now = Instant::now();
        let (glow, _) = w.caret.glow(now);
        let a = w.caret.area(now);
        window.paint_quad(fill(Area { w: 2., x: a.x - 1., ..a }.at(origin), light.accent.opacity(glow)).corner_radii(px(1.)));
    }
}

/// Lines selected one under the other, rounded where the whole of them has a corner.
fn paint_selection(areas: &[Area], at: Point<Pixels>, color: Hsla, window: &mut Window) {
    for (k, a) in areas.iter().enumerate() {
        let (above, below) = (k.checked_sub(1).map(|k| areas[k]), areas.get(k + 1));
        let covered = |n: Option<Area>, x: f32| n.is_some_and(|n| x >= n.x - 0.5 && x <= n.right() + 0.5);
        let r = |free: bool| px(if free { 4. } else { 0. });
        let corners = Corners {
            bottom_left: r(!covered(below.copied(), a.x)),
            bottom_right: r(!covered(below.copied(), a.right())),
            top_left: r(!covered(above, a.x)),
            top_right: r(!covered(above, a.right())),
        };
        window.paint_quad(fill(a.at(at), color).corner_radii(corners));
    }
}

fn paint_row(w: &Writer, i: usize, r: &Row, shown: &Shown, at: Point<Pixels>, window: &mut Window) {
    let light = &w.light;
    let here = w.editor.head();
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
                let first = i == 0 || w.sheet.rows[i - 1].role() != Role::Quote;
                let last = w.sheet.rows.get(i + 1).is_none_or(|n| n.role() != Role::Quote);
                let (from, to) = (if first { 4. } else { 0. }, if last { 4. } else { 0. });
                window.paint_quad(
                    fill(Area { h: words.height() - from - to, w: 3., x: x - QUOTE, y: from }.at(at), light.accent.opacity(0.55))
                        .corner_radii(px(1.5)),
                );
            }
            if role.is_list() {
                paint_sign(r, at + point(px(*x), px(*y)), words.base(), words.size(), light, window);
            }
            let empty = w.editor.blocks().len() == 1 || role.is_heading();
            if words.rich.is_empty() && here.block == i && empty {
                let ghost = if role == Role::Body { words::start() } else { name_of(role) };
                let ghost = crate::set::Words::new(
                    &ghost.into(),
                    crate::look::setting_of(role),
                    &crate::set::Way { balance: false, figures: false, hang: false, width: 9999. },
                    window,
                );
                ghost.paint(at + point(px(*x), px(*y)), light.faint.opacity(0.6), light, window);
            }
            words.paint(at + point(px(*x), px(*y)), color, light, window);
        }
        Body::Picture(picture, a) => {
            let bounds = a.at(at);
            match picture {
                Some(p) => {
                    let _ = window.paint_image(bounds, bounds, Corners::all(px(6.)), p.clone(), 0, false);
                }
                None => window.paint_quad(fill(bounds, light.hover).corner_radii(px(6.))),
            }
            let on = here.block == i;
            if on {
                window.paint_quad(
                    gpui::outline(Area { h: a.h + 6., w: a.w + 6., x: a.x - 3., y: a.y - 3. }.at(at), light.accent, gpui::BorderStyle::Solid)
                        .border_widths(px(2.))
                        .corner_radii(px(9.)),
                );
            }
            let (mx, my) = w.inside(w.mouse);
            if on || a.has(mx, my - r.top) {
                for x in [a.x + 7., a.right() - 12.] {
                    let grip = Area { h: 40., w: 5., x, y: a.y + a.h / 2. - 20. };
                    window.paint_quad(
                        fill(grip.at(at), gpui::white().opacity(0.92))
                            .corner_radii(px(2.5))
                            .border_widths(px(0.5))
                            .border_color(gpui::black().opacity(0.35)),
                    );
                }
            }
            let (x, y, words) = &shown.slots[0];
            if words.rich.is_empty() && on {
                let ghost = small(words::caption(), 13.5, FontWeight::NORMAL, window);
                ghost.paint(at + point(px(*x), px(*y + 1.)), light.faint, light, window);
            }
            words.paint(at + point(px(*x), px(*y)), light.soft, light, window);
        }
        Body::Table(g) => {
            let wide = w.frame.width;
            let (mx, my) = w.inside(w.mouse);
            let inside = here.block == i || Area { h: shown.height, w: wide, x: 0., y: r.top }.has(mx, my);
            for (k, (y, h)) in g.rows.iter().enumerate() {
                let head = g.head && k == 0 && g.rows.len() > 1;
                let line = Area { h: if head { 1.5 } else { 1. }, w: wide, x: 0., y: (y + h).round() - 1. };
                window.paint_quad(fill(line.at(at), if head { light.faint } else { light.line }));
            }
            if !g.head {
                window.paint_quad(fill(Area { h: 1., w: wide, x: 0., y: 0. }.at(at), light.line));
            }
            if inside {
                for (x, width) in &g.columns[..g.columns.len() - 1] {
                    window.paint_quad(fill(Area { h: shown.height, w: 1., x: (x + width).round(), y: 0. }.at(at), light.line.opacity(0.8)));
                }
            }
            for (s, (x, y, words)) in shown.slots.iter().enumerate() {
                if (here.block, here.slot) == (i, s) && w.editor.selection().anchor.same_words(here) {
                    let c = g.cell(s);
                    window.paint_quad(
                        gpui::outline(Area { h: c.h - 1., w: c.w + 1., ..c }.at(at), light.accent, gpui::BorderStyle::Solid)
                            .border_widths(px(1.5))
                            .corner_radii(px(4.)),
                    );
                }
                let color = if g.head && s < g.columns.len() { light.soft } else { light.ink };
                words.paint(at + point(px(*x), px(*y)), color, light, window);
            }
        }
    }
}

/// What stands before a point of a list.
fn paint_sign(r: &Row, at: Point<Pixels>, base: f32, em: f32, light: &crate::look::Light, window: &mut Window) {
    let middle = base - em * 0.36;
    let depth = r.block.as_para().map_or(0, |p| p.depth);
    match r.role() {
        Role::Bullet => match depth % 3 {
            0 => window.paint_quad(fill(Area { h: 5.5, w: 5.5, x: -STEP / 2. - 4., y: middle - 2.75 }.at(at), light.soft).corner_radii(px(2.75))),
            1 => window.paint_quad(
                gpui::outline(Area { h: 6., w: 6., x: -STEP / 2. - 4., y: middle - 3. }.at(at), light.soft, gpui::BorderStyle::Solid)
                    .border_widths(px(1.25))
                    .corner_radii(px(3.)),
            ),
            _ => window.paint_quad(fill(Area { h: 1.5, w: 8., x: -STEP / 2. - 5., y: middle - 0.75 }.at(at), light.soft)),
        },
        Role::Number => {
            let n = r.number;
            let text = match depth % 3 {
                0 => format!("{n}."),
                1 => format!("{}.", letters(n)),
                _ => format!("{n})"),
            };
            let words = small(&text, em * 0.94, FontWeight::NORMAL, window);
            words.paint(at + point(px(-7. - words.end_of(0)), px(base - words.base())), light.soft, light, window);
        }
        Role::Task(done) => {
            let a = Area { h: 17., w: 17., x: -STEP + 1., y: middle - 8.5 };
            if done {
                window.paint_quad(fill(a.at(at), light.accent).corner_radii(px(5.)));
                let mut tick = PathBuilder::stroke(px(1.9));
                let o = at + point(px(a.x), px(a.y));
                tick.move_to(o + point(px(4.6), px(8.9)));
                tick.line_to(o + point(px(7.4), px(11.7)));
                tick.line_to(o + point(px(12.5), px(5.8)));
                if let Ok(path) = tick.build() {
                    window.paint_path(path, light.sheet);
                }
            } else {
                window.paint_quad(gpui::outline(a.at(at), light.faint, gpui::BorderStyle::Solid).border_widths(px(1.5)).corner_radii(px(5.)));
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
