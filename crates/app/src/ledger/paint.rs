//! The sheet as it is seen, and what the mouse finds on it.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, CursorStyle, Element, ElementId, ElementInputHandler, Entity, FontWeight, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Window, fill, hsla, point,
    px, relative, rgb, size,
};
use iceoff_calc::{Across, Area, At, COLUMNS, Color, Down, Dressed, Edge, Format, Ink, ROWS, Signs, Stroke, Style, Value, What, letters};
use iceoff_chart::Step;
use iceoff_doc::Rich;

use super::cells::{Cells, Hold, Told};
use super::typing::{EM, words};
use crate::canvas::Canvas;
use crate::look::{Light, Setting};
use crate::set::{At as Spot, Way, Words};

/// How high the letters over the columns are.
pub const HEAD: f32 = 26.;
/// The air beside the words of a cell.
pub const PAD: f32 = 6.;
/// The room for a little picture before a number.
const SIGN: f32 = 14.;
/// What a formula looks at, each in a colour of its own.
const COLOURS: [u32; 6] = [0x0b_6bcb, 0xc2_410c, 0x15_803d, 0x93_33ea, 0xbe_185d, 0x0e_7490];

/// The words of a cell, laid out, and for what they were.
pub struct Drawn {
    value: Value,
    style: u32,
    wide: i32,
    pub words: Words,
    /// How much smaller they are than they were to be, so that a number is whole.
    small: f32,
    ink: Option<Color>,
    /// What rules had made of it.
    by: Option<Arc<Dressed>>,
    pub long: f32,
}

pub struct Grid {
    pub cells: Entity<Cells>,
}

fn colour(i: usize) -> Hsla {
    rgb(COLOURS[i % COLOURS.len()]).into()
}

/// A colour of the workbook's, as it is seen by day, or by night with light and dark the other way round.
pub fn seen(c: Ink, light: &Light) -> Hsla {
    let h: Hsla = rgb(u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2])).into();
    if light.night { hsla(h.h, h.s * 0.8, 0.94 - h.l * 0.82, h.a) } else { h }
}

fn named(c: Color, light: &Light) -> Hsla {
    let ink = match c {
        Color::Red => [0xc8, 0x1e, 0x1e],
        Color::Blue => [0x1d, 0x4e, 0xd8],
        Color::Green => [0x15, 0x80, 0x3d],
        Color::Yellow => [0xa1, 0x6f, 0x07],
        Color::Magenta => [0xa2, 0x1c, 0xaf],
        Color::Cyan => [0x0e, 0x74, 0x90],
        Color::White => [0xff, 0xff, 0xff],
        _ => return light.ink,
    };
    seen(ink, light)
}

impl Cells {
    /// The words of a cell as they fit into it.
    pub fn lay(&self, at: At, window: &Window) -> Option<Rc<Drawn>> {
        let cell = self.s().cell(at)?;
        if cell.value.is_empty() {
            return None;
        }
        let merged = self.s().merge_at(at);
        let (_, _, w, _) = self.plan().area(merged.unwrap_or(at.into()));
        let wide = w as i32;
        let by = self.dressed(at);
        if let Some(d) = self.drawn.borrow().get(&at)
            && d.style == cell.style
            && d.wide == wide
            && d.value == cell.value
            && d.by == by
        {
            return Some(d.clone());
        }
        let own = self.book.style_of(cell.style);
        let ruled = by.as_ref().map(|d| Style {
            bold: own.bold || d.look.bold,
            format: d.look.format.clone().or_else(|| own.format.clone()),
            italic: own.italic || d.look.italic,
            strike: own.strike || d.look.strike,
            underline: own.underline || d.look.underline,
            ..own.clone()
        });
        let look = ruled.as_ref().unwrap_or(own);
        // A little picture stands before the number.
        let sign = if by.as_ref().is_some_and(|d| d.sign.is_some()) { SIGN } else { 0. };
        let room = (w as f32 - 2. * PAD - sign - f32::from(look.indent) * 9.).max(4.);
        let em = self.em(look);
        let format = look.format.as_ref().map(|f| self.format(f)).unwrap_or_default();
        let is_number = matches!(cell.value, Value::Number(_));
        let set = |text: &str, em: f32, width: f32| {
            let mut rich = Rich::plain(text);
            rich.change(0..rich.len(), |l| (l.italic, l.underline, l.strike) = (look.italic, look.underline, look.strike));
            let weight = if look.bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
            let setting = Setting { bold: FontWeight::SEMIBOLD, line: (em * 1.38).round(), size: em, weight };
            Words::new(&rich, setting, &Way { balance: false, figures: true, fine: false, hang: false, margin: 0., width }, window)
        };
        let long = |w: &Words| (0..w.lines.lines.len()).map(|l| w.end_of(l)).fold(0., f32::max);
        let wraps = look.wraps && !is_number;
        let shown = format.show(&cell.value, 11);
        let mut text = shown.text;
        if let Some((i, c)) = shown.fill {
            // One letter fills what is left. Only a gap is common, and that is what the sides do by themselves.
            if c != ' ' {
                text.insert(i.min(text.len()), c);
            }
        }
        let mut made = set(&text, em, if wraps { room } else { 9999. });
        let mut small = 1.;
        // The air beside it is given up first.
        let room = if is_number { room + 2. * PAD - 4. } else { room };
        if is_number && long(&made) > room + 1. {
            // Fewer digits behind the point where there is no pattern, and then smaller ones. A number that is cut would be another number.
            if format.is_general() {
                let whole = text.trim_start_matches('-').split('.').next().map_or(1, str::len);
                for most in (whole.max(1)..11).rev() {
                    let t = Format::default().show(&cell.value, most).text;
                    made = set(&t, em, 9999.);
                    if long(&made) <= room {
                        break;
                    }
                    text = t;
                }
            }
            if long(&made) > room {
                small = (room / long(&made)).max(0.62);
                made = set(&text, em * small, 9999.);
                if long(&made) > room + 1. {
                    made = set("⋯", em, 9999.);
                }
            }
        } else if look.shrinks && !wraps && long(&made) > room {
            small = (room / long(&made)).max(0.4);
            made = set(&text, em * small, 9999.);
        }
        let d = Rc::new(Drawn { by, ink: shown.color, long: long(&made), small, style: cell.style, value: cell.value.clone(), wide, words: made });
        let mut kept = self.drawn.borrow_mut();
        if kept.len() > 20_000 {
            kept.clear();
        }
        kept.insert(at, d.clone());
        Some(d)
    }

    /// The columns and rows in sight that scroll.
    fn in_sight(&self) -> Area {
        let p = self.plan();
        let ((sx, sy), (fw, fh), (rw, rh)) = (self.scroll(), self.frozen(), self.room());
        let (rows, columns) = self.s().frozen;
        let from = At::new(p.row_at(sy + fh).max(rows), p.column_at(sx + fw).max(columns));
        Area { from, to: At::new(p.row_at(sy + rh).max(from.row), p.column_at(sx + rw).max(from.column)) }
    }
}

/// The parts of the view that scroll on their own, with the cells in each.
fn panes(c: &Cells) -> Vec<(Area, Bounds<Pixels>)> {
    let (rows, columns) = c.s().frozen;
    let body = c.in_sight();
    let (fw, fh) = c.frozen();
    let origin = c.view.origin + point(px(c.side()), px(HEAD));
    let edge = origin + point(px(fw as f32 * c.zoom), px(fh as f32 * c.zoom));
    let end = c.view.bottom_right();
    let mut made = vec![(body, Bounds::from_corners(edge, end))];
    if rows > 0 {
        made.push((
            Area { from: At::new(0, body.from.column), to: At::new(rows - 1, body.to.column) },
            Bounds::from_corners(point(edge.x, origin.y), point(end.x, edge.y)),
        ));
    }
    if columns > 0 {
        made.push((
            Area { from: At::new(body.from.row, 0), to: At::new(body.to.row, columns - 1) },
            Bounds::from_corners(point(origin.x, edge.y), point(edge.x, end.y)),
        ));
    }
    if rows > 0 && columns > 0 {
        made.push((Area { from: At::default(), to: At::new(rows - 1, columns - 1) }, Bounds::from_corners(origin, edge)));
    }
    made
}

fn clipped(b: Bounds<Pixels>, window: &mut Window, what: impl FnOnce(&mut Window)) {
    window.with_content_mask(Some(gpui::ContentMask { bounds: b }), what);
}

/// A line one point wide, on the points of the screen.
fn line(x: Pixels, y: Pixels, w: Pixels, h: Pixels, c: Hsla, window: &mut dyn Canvas) {
    window.quad(fill(Bounds::new(point(x.round(), y.round()), size(w, h)), c));
}

fn lines(points: &[Point<Pixels>], closed: bool) -> Vec<Step> {
    let mut made: Vec<Step> =
        points.iter().enumerate().map(|(i, p)| if i == 0 { Step::Go(p.x.into(), p.y.into()) } else { Step::Line(p.x.into(), p.y.into()) }).collect();
    if closed {
        made.push(Step::Close);
    }
    made
}

fn frame(b: Bounds<Pixels>, wide: f32, c: Hsla, window: &mut Window) {
    window.paint_quad(gpui::outline(b, c, gpui::BorderStyle::Solid).border_widths(px(wide)).corner_radii(px(2.)));
}

/// Red, amber and green, for how good something is.
fn mood(which: u8, most: u8) -> Hsla {
    let all = [rgb(0xdc4c4c), rgb(0xe8893a), rgb(0xe6b13a), rgb(0x9cb94a), rgb(0x3fa565)];
    let i = (f32::from(which) / f32::from(most.max(1)) * 4.).round() as usize;
    if most == 2 { [all[0], all[2], all[4]][usize::from(which.min(2))].into() } else { all[i.min(4)].into() }
}

/// A little picture that says how a number stands among the others.
fn sign(kind: Signs, which: u8, most: u8, b: Bounds<Pixels>, light: &Light, window: &mut dyn Canvas) {
    let (o, w) = (b.origin, f32::from(b.size.width));
    let p = |x: f32, y: f32| o + point(px(x * w), px(y * w));
    let part = f32::from(which) / f32::from(most.max(1));
    let ink = mood(which, most);
    let shape = |points: &[(f32, f32)], ink: Hsla, window: &mut dyn Canvas| {
        window.path(&lines(&points.iter().map(|q| p(q.0, q.1)).collect::<Vec<_>>(), true), None, ink);
    };
    let stroke = |points: &[(f32, f32)], ink: Hsla, window: &mut dyn Canvas| {
        window.path(&lines(&points.iter().map(|q| p(q.0, q.1)).collect::<Vec<_>>(), false), Some(px(w * 0.15)), ink);
    };
    let dot = |ink: Hsla, window: &mut dyn Canvas| {
        window.quad(fill(Bounds::new(p(0.04, 0.04), size(px(w * 0.92), px(w * 0.92))), ink).corner_radii(px(w * 0.46)))
    };
    match kind {
        Signs::Arrows | Signs::GreyArrows => {
            let ink = if kind == Signs::GreyArrows { light.soft } else { ink };
            // From straight down over sideways to straight up.
            let turn = std::f32::consts::PI * (0.5 - part);
            let (sin, cos) = turn.sin_cos();
            let at = |x: f32, y: f32| (0.5 + x * cos - y * sin, 0.5 + x * sin + y * cos);
            shape(&[at(0.5, 0.), at(0.04, -0.42), at(0.04, -0.15), at(-0.46, -0.15), at(-0.46, 0.15), at(0.04, 0.15), at(0.04, 0.42)], ink, window);
        }
        Signs::Dots => dot(ink, window),
        Signs::RedToBlack => dot([rgb(0xdc4c4c).into(), rgb(0xe9a3a3).into(), light.faint, light.ink][(part * 3.).round() as usize], window),
        Signs::Ticks => match which * 2 / most.max(1) {
            0 => {
                stroke(&[(0.15, 0.15), (0.85, 0.85)], ink, window);
                stroke(&[(0.85, 0.15), (0.15, 0.85)], ink, window);
            }
            1 => {
                shape(&[(0.4, 0.08), (0.6, 0.08), (0.57, 0.62), (0.43, 0.62)], ink, window);
                shape(&[(0.4, 0.74), (0.6, 0.74), (0.6, 0.94), (0.4, 0.94)], ink, window);
            }
            _ => stroke(&[(0.08, 0.55), (0.38, 0.84), (0.92, 0.2)], ink, window),
        },
        Signs::Flags => {
            shape(&[(0.12, 0.02), (0.24, 0.02), (0.24, 0.98), (0.12, 0.98)], light.soft, window);
            shape(&[(0.24, 0.06), (0.95, 0.32), (0.24, 0.6)], ink, window);
        }
        Signs::Stars => {
            let star = |full: f32| -> Vec<(f32, f32)> {
                (0..10)
                    .map(|i| {
                        let (r, a) = (if i % 2 == 0 { 0.52 } else { 0.22 }, std::f32::consts::PI * (i as f32 / 5. - 0.5));
                        ((0.5 + r * a.cos()).min(full), 0.53 + r * a.sin())
                    })
                    .collect()
            };
            shape(&star(1.1), light.line, window);
            if which > 0 {
                shape(&star(if which == most { 1.1 } else { 0.5 }), rgb(0xe6b13a).into(), window);
            }
        }
        Signs::Levels => {
            let n = most.max(1);
            for i in 0..n {
                let (x, high) = (f32::from(i) / f32::from(n), 0.3 + 0.7 * f32::from(i + 1) / f32::from(n));
                let ink = if i < which { light.accent } else { light.line };
                window.quad(fill(Bounds::from_corners(p(x + 0.02, 1. - high), p(x + 1. / f32::from(n) - 0.05, 1.)), ink));
            }
        }
        Signs::Quarters => {
            dot(light.line, window);
            if which == most {
                dot(light.soft, window);
            } else if which > 0 {
                let mut cake = vec![(0.5, 0.5)];
                let steps = (part * 24.) as usize;
                cake.extend((0..=steps).map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 12. - 0.5);
                    (0.5 + 0.46 * a.cos(), 0.5 + 0.46 * a.sin())
                }));
                shape(&cake, light.soft, window);
            }
        }
    }
}

/// Where cells are painted: how large, in which light, and where each of them is.
pub struct Site<'a> {
    pub light: Light,
    pub zoom: f32,
    pub spot: &'a dyn Fn(Area) -> Bounds<Pixels>,
    /// On paper, only tables have lines, and nothing is being worked on.
    pub lined: Option<&'a [Area]>,
    /// Which words of the sheet those of a cell are.
    pub slot: &'a dyn Fn(At) -> usize,
}

pub fn paint_pane(c: &Cells, area: Area, clip: Bounds<Pixels>, site: &Site, window: &mut dyn Canvas) {
    let (p, s, light, z) = (c.plan(), c.s(), site.light, site.zoom);
    let (spot, paper) = (site.spot, site.lined.is_some());
    if !paper {
        window.quad(fill(clip, light.sheet));
    }
    let rows: Vec<u32> = (area.from.row..=area.to.row).filter(|r| p.high(*r) > 0.).collect();
    let columns: Vec<u32> = (area.from.column..=area.to.column).filter(|c| p.wide(*c) > 0.).collect();
    let fine = light.line.opacity(if light.night { 0.75 } else { 0.85 });
    for t in site.lined.unwrap_or_default() {
        let Some(t) = t.within(&area) else { continue };
        let b = spot(t);
        for r in rows.iter().filter(|r| **r >= t.from.row && **r <= t.to.row) {
            let y = spot(At::new(*r, t.from.column).into()).bottom();
            line(b.left(), y - px(1.), b.size.width, px(1.), fine, window);
        }
    }
    if !s.no_lines && !paper {
        for r in &rows {
            let b = spot(At::new(*r, area.from.column).into());
            line(clip.left(), b.bottom() - px(1.), clip.size.width, px(1.), fine, window);
        }
        for k in &columns {
            let b = spot(At::new(area.from.row, *k).into());
            line(b.right() - px(1.), clip.top(), px(1.), clip.size.height, fine, window);
        }
    }
    let merged: Vec<Area> = s.merged.iter().filter(|m| m.meets(&area)).copied().collect();
    let inside = |at: At| merged.iter().find(|m| m.has(at)).copied();
    // What is behind the words
    let look = |at: At| c.book.style_of(s.style_at(at));
    let one = px(1.);
    let back = |b: Bounds<Pixels>, ink: Hsla, window: &mut dyn Canvas| {
        let b = Bounds::from_corners(point((b.left() - one).round(), (b.top() - one).round()), point(b.right().round(), b.bottom().round()));
        window.quad(fill(b, ink));
    };
    // Whole columns first, where they have something of their own, then what the rows and cells say.
    for k in &columns {
        let ink = s.column(*k).and_then(|x| c.book.style_of(x.style).fill);
        if let Some(ink) = ink {
            let b = spot(Area { from: At::new(area.from.row, *k), to: At::new(area.to.row, *k) });
            back(b, seen(ink, &light), window);
        }
    }
    for r in &rows {
        let Some(row) = s.rows.get(r) else { continue };
        let of_row = c.book.style_of(row.style).fill;
        if let Some(ink) = of_row {
            back(spot(Area { from: At::new(*r, area.from.column), to: At::new(*r, area.to.column) }), seen(ink, &light), window);
        }
        let from = row.cells.partition_point(|x| x.0 < area.from.column);
        for (k, cell) in row.cells[from..].iter().take_while(|x| x.0 <= area.to.column) {
            let own = c.book.style_of(cell.style).fill;
            if p.wide(*k) == 0.
                || inside(At::new(*r, *k)).is_some()
                || own.is_none() && of_row.is_none() && s.column(*k).is_none_or(|x| c.book.style_of(x.style).fill.is_none())
            {
                continue;
            }
            back(spot(At::new(*r, *k).into()), own.map_or(light.sheet, |i| seen(i, &light)), window);
        }
    }
    for m in &merged {
        let b = spot(*m);
        back(b, look(m.from).fill.map_or(light.sheet, |i| seen(i, &light)), window);
        if !s.no_lines && !paper && look(m.from).fill.is_none() {
            line(b.right() - one, b.top(), one, b.size.height, fine, window);
            line(b.left(), b.bottom() - one, b.size.width, one, fine, window);
        }
    }
    // What the AI has changed, until somebody has said that it is good
    if !paper && c.fresh.is_some() {
        for at in rows.iter().flat_map(|r| columns.iter().map(move |k| At::new(*r, *k))) {
            let m = inside(at);
            if m.is_none_or(|m| m.from == at) && c.is_fresh(at) {
                let b = spot(m.unwrap_or(at.into()));
                window.quad(fill(Bounds::new(b.origin, size(b.size.width - one, b.size.height - one)), light.wet.opacity(0.13)));
            }
        }
    }
    // What the rules of the sheet say
    if !s.rules.is_empty() {
        for at in rows.iter().flat_map(|r| columns.iter().map(move |k| At::new(*r, *k))) {
            let m = inside(at);
            let Some(d) = c.dressed(at).filter(|_| m.is_none_or(|m| m.from == at)) else { continue };
            let b = spot(m.unwrap_or(at.into()));
            if let Some(ink) = d.look.fill {
                back(b, seen(ink, &light), window);
            }
            if let Some((from, to, ink)) = d.bar {
                let room = f32::from(b.size.width) - 5.;
                let long = (room * (to - from)).max(1.);
                let at = b.origin + point(px(2. + room * from), px(2.));
                window.quad(
                    fill(Bounds::new(at, size(px(long), b.size.height - px(5.))), seen(ink, &light).opacity(if light.night { 0.5 } else { 0.42 }))
                        .corner_radii(px(2.)),
                );
            }
            if let Some((kind, which, most)) = d.sign {
                let wide = px(13. * z);
                let left = if d.bare { b.center().x - wide / 2. } else { b.left() + px(5. * z) };
                sign(kind, which, most, Bounds::new(point(left, b.center().y - wide / 2. - px(0.5)), size(wide, wide)), &light, window);
            }
        }
    }
    // Lines a person has drawn
    let mut edge = |b: Bounds<Pixels>, e: Edge, side: usize| {
        let ink = e.ink.map_or(light.ink.opacity(0.75), |i| seen(i, &light));
        let wide = match e.stroke {
            Stroke::None => return,
            Stroke::Hair => (1., 0.45),
            Stroke::Thin | Stroke::Dashed | Stroke::Dotted => (1., 1.),
            Stroke::Medium => (2., 1.),
            Stroke::Thick => (3., 1.),
            Stroke::Double => (1., 1.),
        };
        let (w, ink) = (px(wide.0), ink.opacity(wide.1));
        let (l, t, r, o) = (b.left() - one, b.top() - one, b.right(), b.bottom());
        let over = w - one;
        let at = |shift: Pixels| match side {
            0 => (point(l - over / 2. + shift, t), size(w, o - t)),
            1 => (point(r - one - over / 2. + shift, t), size(w, o - t)),
            2 => (point(l, t - over / 2. + shift), size(r - l, w)),
            _ => (point(l, o - one - over / 2. + shift), size(r - l, w)),
        };
        let paint = |(from, long): (Point<Pixels>, gpui::Size<Pixels>), window: &mut dyn Canvas| {
            let step = match e.stroke {
                Stroke::Dashed => 5.,
                Stroke::Dotted => 2.,
                _ => return line(from.x, from.y, long.width, long.height, ink, window),
            };
            let along = if side < 2 { long.height } else { long.width };
            let mut x = px(0.);
            while x < along {
                let bit = px(step * 0.6).min(along - x);
                if side < 2 {
                    line(from.x, from.y + x, long.width, bit, ink, window)
                } else {
                    line(from.x + x, from.y, bit, long.height, ink, window)
                }
                x += px(step);
            }
        };
        if e.stroke == Stroke::Double {
            paint(at(px(-1.)), window);
            paint(at(px(1.)), window);
        } else {
            paint(at(px(0.)), window);
        }
    };
    for r in &rows {
        let Some(row) = s.rows.get(r) else { continue };
        let from = row.cells.partition_point(|x| x.0 < area.from.column);
        for (k, cell) in row.cells[from..].iter().take_while(|x| x.0 <= area.to.column) {
            let edges = c.book.style_of(cell.style).edges;
            if edges.iter().all(|e| e.stroke == Stroke::None) || p.wide(*k) == 0. {
                continue;
            }
            let at = At::new(*r, *k);
            let b = spot(at.into());
            for (side, e) in edges.iter().enumerate() {
                let within = inside(at).is_some_and(|m| match side {
                    0 => at.column > m.from.column,
                    1 => at.column < m.to.column,
                    2 => at.row > m.from.row,
                    _ => at.row < m.to.row,
                });
                if !within {
                    edge(b, *e, side);
                }
            }
        }
    }
    // The words
    let typing = c.typing.as_ref().filter(|t| t.id.0 == c.sheet && !paper).map(|t| t.id.1);
    for r in &rows {
        let Some(row) = s.rows.get(r) else { continue };
        let full: Vec<u32> = row.cells.iter().filter(|x| !x.1.value.is_empty()).map(|x| x.0).collect();
        let from = full.partition_point(|k| *k < area.from.column);
        let to = full.partition_point(|k| *k <= area.to.column);
        // Words of a cell just outside may reach in here.
        for column in full[from.saturating_sub(1)..(to + 1).min(full.len())].iter().copied() {
            let at = At::new(*r, column);
            let m = inside(at).or_else(|| s.merge_at(at));
            if typing == Some(at) || m.is_some_and(|m| m.from != at) || p.wide(at.column) == 0. && m.is_none() {
                continue;
            }
            let Some(d) = c.lay(at, window.window()).filter(|d| !d.by.as_ref().is_some_and(|b| b.bare)) else { continue };
            let b = spot(m.unwrap_or(at.into()));
            let look = c.book.style_of(row.cells.iter().find(|x| x.0 == column).map_or(0, |x| x.1.style));
            let is_text = matches!(d.value, Value::Text(_));
            let across = match look.across {
                Across::ByKind => match d.value {
                    Value::Number(_) => Across::Right,
                    Value::Text(_) => Across::Left,
                    _ => Across::Middle,
                },
                a => a,
            };
            let pad = PAD + if matches!(across, Across::Left | Across::Right) { f32::from(look.indent) * 9. } else { 0. };
            let (w, h) = (f32::from(b.size.width) / z, f32::from(b.size.height) / z);
            let over = is_text && !look.wraps && m.is_none() && d.long > w - 2. * pad + 1.;
            let free = |k: u32| {
                s.cell(At::new(*r, k)).is_none_or(|x| x.value.is_empty()) && typing != Some(At::new(*r, k)) && s.merge_at(At::new(*r, k)).is_none()
            };
            let (mut left, mut right) = (b.left(), b.right() - one);
            if over || across == Across::Over {
                let mut k = at.column;
                while k + 1 < COLUMNS && k <= area.to.column && free(k + 1) && !matches!(across, Across::Right) {
                    k += 1;
                }
                right = spot(At::new(*r, k).into()).right() - one;
                let mut k = at.column;
                while k > 0 && k + 40 > at.column && free(k - 1) && matches!(across, Across::Right | Across::Middle) {
                    k -= 1;
                }
                left = spot(At::new(*r, k).into()).left();
            }
            let x = match across {
                // A number as wide as its cell takes some of the air beside it.
                Across::Right if !is_text && d.long > w - 2. * pad => (w - d.long) / 2.,
                Across::Right => w - pad - d.long,
                Across::Middle => (w - d.long) / 2.,
                Across::Over => (f32::from(right - b.left()) / z - d.long) / 2.,
                _ => pad,
            };
            // Something about it wants a look. A result that is none says so by itself.
            if !paper && !matches!(d.value, Value::Fault(_)) && c.worry((c.sheet, at)).is_some() {
                let dot = Bounds::new(b.origin + point(px(2.), px(2.)), size(px(5.), px(5.)));
                window.within(clip, &mut |window| window.quad(fill(dot, light.care).corner_radii(px(2.5))));
            }
            // A single line stands in the middle of a cell as high as one line, and otherwise where the cell says.
            let high = d.words.height();
            let y = match look.down {
                Down::Top => 1.5,
                Down::Middle => ((h - high) / 2.).max(0.),
                Down::Bottom => {
                    let gap = h - high;
                    if gap < 10. { gap / 2. } else { gap - 3. }
                }
            };
            let ink = match &d.value {
                Value::Fault(_) => light.care,
                _ => d
                    .ink
                    .map(|c| named(c, &light))
                    .or_else(|| d.by.as_ref().and_then(|b| b.look.ink).or(look.ink).map(|i| seen(i, &light)))
                    .unwrap_or(light.ink),
            };
            let _ = d.small;
            let within = Bounds::from_corners(point(left, b.top()), point(right, b.bottom())).intersect(&clip);
            if within.size.width <= px(0.) || within.size.height <= px(0.) {
                continue;
            }
            let at_ = Spot { origin: b.origin, zoom: z }.to(x, y);
            // A line between two cells does not go through words that lie over both.
            if over && !paper && !s.no_lines {
                let end = b.left() + px((x + d.long) * z);
                let mut k = p.column_at(p.left(at.column) + f64::from(x.min(0.)));
                let plain = |k: u32| c.book.style_of(s.style_at(At::new(*r, k))).fill.is_none();
                while k < area.to.column && spot(At::new(*r, k).into()).right() < end.min(right) {
                    let c_ = spot(At::new(*r, k).into());
                    if c_.right() > left && plain(k) && plain(k + 1) {
                        window.within(clip, &mut |window| line(c_.right() - one, c_.top(), one, c_.size.height - one, light.sheet, window));
                    }
                    k += 1;
                }
            }
            window.slot((site.slot)(at));
            // Most words need no edge.
            let long = px((x + d.long) * z);
            let fits = b.left() + px(x * z) >= within.left() && b.left() + long <= within.right();
            let fits = fits && b.top() + px(y * z) >= within.top() && b.top() + px((y + high) * z) <= within.bottom();
            let mut write = |window: &mut dyn Canvas| {
                if d.words.lines.lines.len() > 1 && !matches!(across, Across::Left) {
                    // Each line on its own side.
                    for l in 0..d.words.lines.lines.len() {
                        let own = d.words.end_of(l);
                        let dx = if across == Across::Right { d.long - own } else { (d.long - own) / 2. };
                        let lh = d.words.line_height();
                        let strip = Bounds::new(point(within.left(), at_.point(0., l as f32 * lh).y), size(within.size.width, at_.len(lh)));
                        window.within(strip.intersect(&within), &mut |window| d.words.paint(at_.to(dx, 0.), ink, &light, window));
                    }
                } else {
                    d.words.paint(at_, ink, &light, window);
                }
            };
            if fits { write(window) } else { window.within(within, &mut write) }
        }
    }
}

/// The cells a formula looks at: that which is being typed, or that of the cell that is chosen.
fn looked_at(c: &Cells) -> (Vec<(u32, Area, std::ops::Range<usize>)>, bool) {
    let (text, own, off) = match &c.typing {
        Some(t) if t.is_formula() => {
            (t.text()[t.text().chars().next().map_or(1, char::len_utf8)..].to_owned(), t.id.0, t.text().chars().next().map_or(1, char::len_utf8))
        }
        Some(_) => return (vec![], true),
        None => match c.book.formula(c.here()) {
            Some(f) => (f.text.to_string(), c.sheet, 1),
            None => return (vec![], false),
        },
    };
    // Half a formula has places too.
    let read = (0..text.len()).rev().filter(|i| text.is_char_boundary(i + 1)).map(|i| &text[..=i]).take(60).find_map(|t| {
        let t = t.trim_end_matches(|x: char| "+-*/^&=<>,(".contains(x));
        iceoff_calc::read(t)
            .or_else(|_| iceoff_calc::read(&format!("{t}{}", ")".repeat(t.matches('(').count().saturating_sub(t.matches(')').count())))))
            .ok()
    });
    let Some(f) = read else { return (vec![], c.typing.is_some()) };
    let all = f.places.iter().filter_map(|(r, n)| {
        let sheet = n.sheet.as_ref().map_or(Some(own), |s| c.book.sheet_by_name(s))?;
        Some((sheet, n.area, r.start + off..r.end + off))
    });
    (all.collect(), c.typing.is_some())
}

/// Where the cell that is typed into is, as wide as its words need.
fn editor_box(c: &Cells, w: &Words) -> Option<Bounds<Pixels>> {
    let t = c.typing.as_ref().filter(|t| t.id.0 == c.sheet)?;
    let b = c.spot(c.s().merge_at(t.id.1).unwrap_or(t.id.1.into()));
    let z = c.zoom;
    let long = (0..w.lines.lines.len()).map(|l| w.end_of(l)).fold(0., f32::max);
    let most = c.view.right() - px(18.) - b.left();
    let wide = b.size.width.max(px((long + 2. * PAD + 10.) * z)).min(most.max(b.size.width));
    let high = b.size.height.max(px((w.height() + 5.) * z));
    // At the foot of the window it grows upwards.
    let y = b.top().min(c.view.bottom() - high - px(4.)).max(c.view.top() + px(HEAD));
    Some(Bounds::new(point(b.left(), y), size(wide, high)))
}

/// Where the cell is that is typed into.
pub fn typed_box(c: &Cells, window: &Window) -> Option<Bounds<Pixels>> {
    editor_box(c, &editor_words(c, window)?.0)
}

fn editor_words(c: &Cells, window: &Window) -> Option<(Words, f32)> {
    let t = c.typing.as_ref()?;
    let em = c.em(c.book.style_at(t.id));
    let b = c.spot(t.id.1.into());
    let most = f32::from(c.view.right() - b.left()) / c.zoom - 2. * PAD - 30.;
    Some((words(t.rich(), em, most.max(120.), window), em))
}

fn editor_at(c: &Cells, w: &Words, b: Bounds<Pixels>) -> Spot {
    let h = f32::from(b.size.height) / c.zoom;
    let gap = h - w.height();
    Spot { origin: b.origin, zoom: c.zoom }.to(PAD, if gap < 10. { gap / 2. } else { 2. })
}

pub fn is_in_editor(c: &Cells, p: Point<Pixels>) -> bool {
    // As wide as it was last painted would need the window; its cell and a little more are enough to know.
    c.typing.as_ref().filter(|t| t.id.0 == c.sheet).is_some_and(|t| {
        let b = c.spot(t.id.1.into());
        let chars: f32 = t.text().chars().map(|x| if crate::look::is_wide(x) { 1. } else { 0.55 }).sum();
        let wide = px((chars * c.em(c.book.style_at(t.id)) + 2. * PAD) * c.zoom).max(b.size.width).min(c.view.right() - b.left());
        Bounds::new(b.origin, size(wide, b.size.height)).contains(&p)
    })
}

pub fn letter_at(c: &Cells, p: Point<Pixels>, window: &Window) -> usize {
    if c.typing.as_ref().is_some_and(|t| t.in_line) {
        let Some(t) = &c.typing else { return 0 };
        let w = words(t.rich(), EM, 9999., window);
        return w.place(f32::from(p.x - c.line.left()), f32::from(p.y - c.line.top()) - line_top(&w, c)).0;
    }
    let Some((w, _)) = editor_words(c, window) else { return 0 };
    let Some(b) = editor_box(c, &w) else { return 0 };
    let at = editor_at(c, &w, b);
    w.place(f32::from(p.x - at.origin.x) / c.zoom, f32::from(p.y - at.origin.y) / c.zoom).0
}

fn line_top(w: &Words, c: &Cells) -> f32 {
    ((f32::from(c.line.size.height) - w.height()) / 2.).max(3.)
}

pub fn caret(c: &Cells, at: usize, window: &Window) -> Bounds<Pixels> {
    let Some(t) = &c.typing else { return c.spot(c.anchor.into()) };
    if t.in_line {
        let w = words(t.rich(), EM, 9999., window);
        let a = w.caret(at, false);
        return Spot::plain(c.line.origin).to(0., line_top(&w, c)).area(crate::set::Area { h: a.h + 5., w: 1., ..a });
    }
    let Some((w, _)) = editor_words(c, window) else { return c.spot(c.anchor.into()) };
    let Some(b) = editor_box(c, &w) else { return c.spot(c.anchor.into()) };
    let a = w.caret(at, false);
    editor_at(c, &w, b).area(crate::set::Area { h: a.h + 5., w: 1., ..a })
}

/// What is typed, with what is selected of it and the caret.
fn paint_words(c: &Cells, w: &Words, at: Spot, has_caret: bool, window: &mut Window) {
    let Some(t) = &c.typing else { return };
    let light = &c.light;
    for (i, (_, _, r)) in looked_at(c).0.iter().enumerate() {
        for a in w.areas(r, false) {
            let m = crate::set::Area { x: a.x - 1.5, w: a.w + 3., y: a.y + 1., h: a.h - 2. };
            window.paint_quad(fill(at.area(m), colour(i).opacity(if light.night { 0.42 } else { 0.16 })).corner_radii(at.len(3.)));
        }
    }
    let r = t.range();
    for a in w.areas(&r, false) {
        window.paint_quad(fill(at.area(a), light.selection).corner_radii(px(3.)));
    }
    w.paint(at, light.ink, light, window);
    if let Some(r) = t.editor.making() {
        w.paint_making(at, &r, light, window);
    }
    if has_caret && t.editor.selection().is_caret() {
        let a = w.caret(r.start, false);
        window.paint_quad(fill(at.area(crate::set::Area { w: 1.5, ..a }), light.accent));
    }
}

/// The line over the sheet: what is really in the cell.
pub fn paint_line(c: &Cells, focused: bool, window: &mut Window) {
    let b = c.line;
    clipped(b, window, |window| {
        if c.typing.is_some() {
            let Some(t) = &c.typing else { return };
            let w = words(t.rich(), EM, 9999., window);
            // One that is too long is moved along with the caret.
            let a = w.caret(t.editor.head().at, false);
            let along = if t.in_line { 0. } else { (a.x + 12. - f32::from(b.size.width)).max(0.) };
            let at = Spot::plain(b.origin).to(-along, line_top(&w, c));
            paint_words(c, &w, at, focused && t.in_line, window);
            return;
        }
        let text = c.source(c.here());
        let text: String = text.lines().next().unwrap_or_default().chars().take(600).collect();
        if text.is_empty() {
            return;
        }
        let w = words(&Rich::plain(&text), EM, 9999., window);
        let at = Spot::plain(b.origin).to(0., line_top(&w, c));
        for (i, (_, _, r)) in looked_at(c).0.iter().enumerate().filter(|(_, l)| l.2.end <= text.len()) {
            for a in w.areas(r, false) {
                let m = crate::set::Area { x: a.x - 1.5, w: a.w + 3., y: a.y + 1., h: a.h - 2. };
                window.paint_quad(fill(at.area(m), colour(i).opacity(if c.light.night { 0.36 } else { 0.12 })).corner_radii(px(3.)));
            }
        }
        w.paint(at, c.light.ink, &c.light, window);
        // What it means, for whoever does not read letters and numbers.
        if let Some(said) = c.said() {
            let x = w.end_of(0) + 22.;
            let v = words(&Rich::plain(&said), 13., 9999., window);
            v.paint(Spot::plain(b.origin).to(x, line_top(&v, c)), c.light.faint, &c.light, window);
        }
    });
}

/// Paints one letter or number: where, what, and whether it or all of it is chosen.
type Head<'a> = dyn FnMut(Bounds<Pixels>, &str, bool, bool, &mut Window) + 'a;

fn paint_heads(c: &Cells, window: &mut Window) {
    let (p, s, light) = (c.plan(), c.s(), c.light);
    let side = px(c.side());
    let body = c.in_sight();
    let areas = c.all_chosen();
    let v = c.view;
    let top = Bounds::new(v.origin, size(v.size.width, px(HEAD)));
    let beside = Bounds::new(v.origin, size(side, v.size.height));
    let (frozen_rows, frozen_columns) = s.frozen;
    let z = c.zoom.clamp(0.85, 1.15);
    // Rows that are not all there have other numbers.
    let asked: Vec<Area> = s.filters.iter().filter(|f| f.is_on()).map(|f| f.area).collect();
    let mut one = |b: Bounds<Pixels>, text: &str, chosen: bool, whole: bool, window: &mut Window| {
        if chosen {
            window.paint_quad(fill(b, if whole { light.accent.opacity(0.24) } else { light.on }));
        }
        let part = text.parse::<u32>().is_ok_and(|r| asked.iter().any(|a| r > a.from.row + 1 && r <= a.to.row + 1));
        let w = crate::set::small(text, 12., if chosen { FontWeight::MEDIUM } else { FontWeight::NORMAL }, window);
        let x = (f32::from(b.size.width) / z - w.end_of(0)) / 2.;
        let y = (f32::from(b.size.height) / z - w.height()) / 2.;
        if x > -3. {
            w.paint(Spot { origin: b.origin, zoom: z }.to(x, y), if chosen || part { light.accent } else { light.soft }, &light, window);
        }
    };
    window.paint_quad(fill(top, light.desk));
    window.paint_quad(fill(beside, light.desk));
    let columns = |from: u32, to: u32, clip: Bounds<Pixels>, one: &mut Head, window: &mut Window| {
        clipped(clip, window, |window| {
            for k in (from..=to).filter(|k| p.wide(*k) > 0.) {
                let b = c.spot(At::new(0, k).into());
                let b = Bounds::from_corners(point(b.left(), v.top()), point(b.right(), v.top() + px(HEAD - 1.)));
                let chosen = areas.iter().any(|a| (a.from.column..=a.to.column).contains(&k));
                let whole = areas.iter().any(|a| (a.from.column..=a.to.column).contains(&k) && a.rows() == ROWS);
                one(b, &letters(k), chosen, whole, window);
                line(b.right() - px(1.), b.top() + px(6.), px(1.), b.size.height - px(12.), light.line, window);
                // Something is hidden before it.
                if k > 0 && p.wide(k - 1) == 0. {
                    line(b.left(), b.top() + px(4.), px(3.), b.size.height - px(8.), light.faint, window);
                }
            }
        });
    };
    let edge = c.view.origin + point(side + px(c.frozen().0 as f32 * c.zoom), px(HEAD) + px(c.frozen().1 as f32 * c.zoom));
    columns(body.from.column, body.to.column, Bounds::from_corners(point(edge.x, v.top()), point(v.right(), v.top() + px(HEAD))), &mut one, window);
    if frozen_columns > 0 {
        columns(0, frozen_columns - 1, Bounds::from_corners(point(v.left() + side, v.top()), point(edge.x, v.top() + px(HEAD))), &mut one, window);
    }
    let rows = |from: u32, to: u32, clip: Bounds<Pixels>, one: &mut Head, window: &mut Window| {
        clipped(clip, window, |window| {
            for r in (from..=to).filter(|r| p.high(*r) > 0.) {
                let b = c.spot(At::new(r, 0).into());
                let b = Bounds::from_corners(point(v.left(), b.top()), point(v.left() + side - px(1.), b.bottom()));
                let chosen = areas.iter().any(|a| (a.from.row..=a.to.row).contains(&r));
                let whole = areas.iter().any(|a| (a.from.row..=a.to.row).contains(&r) && a.columns() == COLUMNS);
                one(b, &(r + 1).to_string(), chosen, whole, window);
                if r > 0 && p.high(r - 1) == 0. && !s.rows.get(&(r - 1)).is_some_and(|x| x.filtered) {
                    line(b.left() + px(4.), b.top(), b.size.width - px(8.), px(3.), light.faint, window);
                }
            }
        });
    };
    rows(body.from.row, body.to.row, Bounds::from_corners(point(v.left(), edge.y), point(v.left() + side, v.bottom())), &mut one, window);
    if frozen_rows > 0 {
        rows(0, frozen_rows - 1, Bounds::from_corners(point(v.left(), v.top() + px(HEAD)), point(v.left() + side, edge.y)), &mut one, window);
    }
    window.paint_quad(fill(Bounds::new(v.origin, size(side, px(HEAD))), light.desk));
    line(v.left(), v.top() + px(HEAD - 1.), v.size.width, px(1.), light.line, window);
    line(v.left() + side - px(1.), v.top(), px(1.), v.size.height, light.line, window);
}

fn corner(c: &Cells) -> Point<Pixels> {
    let b = c.spot(c.chosen());
    // Of whole columns it is where they can be seen.
    point(b.right().min(c.view.right() - px(6.)), b.bottom().min(c.view.bottom() - px(6.)))
}

pub fn is_on_corner(c: &Cells, p: Point<Pixels>) -> bool {
    let d = p - corner(c);
    c.typing.is_none() && c.others.is_empty() && f32::from(d.x).abs() < 7. && f32::from(d.y).abs() < 7.
}

pub fn is_on_edge(c: &Cells, p: Point<Pixels>) -> bool {
    if c.typing.is_some() || !c.others.is_empty() {
        return false;
    }
    let b = c.spot(c.chosen());
    let near = |a: Pixels, b: Pixels| f32::from(a - b).abs() < 3.5;
    let (x, y) = (p.x > b.left() - px(3.) && p.x < b.right() + px(3.), p.y > b.top() - px(3.) && p.y < b.bottom() + px(3.));
    x && y && (near(p.x, b.left()) || near(p.x, b.right()) || near(p.y, b.top()) || near(p.y, b.bottom()))
}

/// The border between two rows or columns, among their numbers and letters.
pub fn border_at(c: &Cells, x: f32, y: f32) -> Option<(bool, u32)> {
    let side = c.side();
    let (rows, columns) = (x < side && y > HEAD, y < HEAD && x > side);
    if !rows && !columns {
        return None;
    }
    let p = c.view.origin + point(px(x), px(y));
    let at = c.at(p);
    let b = c.spot(at.into());
    let plan = c.plan();
    let (n, near_start, near_end) = if rows {
        (at.row, p.y - b.top() < px(4.), b.bottom() - p.y < px(4.))
    } else {
        (at.column, p.x - b.left() < px(5.), b.right() - p.x < px(5.))
    };
    if near_end {
        return Some((rows, n));
    }
    let before = n.checked_sub(1).filter(|_| near_start)?;
    Some((rows, plan.seen(before, rows, true)))
}

/// Where the piece of a scroll bar is: its beginning, its length, and the length of the whole way.
fn bar(c: &Cells, rows: bool) -> Option<(f32, f32, f32)> {
    let (long, head) = if rows { (f32::from(c.view.size.height), HEAD) } else { (f32::from(c.view.size.width), c.side()) };
    let way = long - head - 14.;
    let (most, now, room) = if rows { (c.most().1, c.scroll().1, c.room().1) } else { (c.most().0, c.scroll().0, c.room().0) };
    if most <= 0. || way < 60. {
        return None;
    }
    let piece = (way * (room / (room + most)) as f32).max(36.);
    Some((head + 4. + (way - piece) * (now / most) as f32, piece, way))
}

pub fn bar_at(c: &Cells, x: f32, y: f32) -> Option<Hold> {
    let (w, h) = (f32::from(c.view.size.width), f32::from(c.view.size.height));
    let on = |rows: bool, along: f32| bar(c, rows).filter(|b| along >= b.0 && along <= b.0 + b.1).map(|b| Hold::Bar { off: along - b.0, rows });
    if x > w - 13. && y > HEAD {
        on(true, y)
    } else if y > h - 13. && x > c.side() {
        on(false, x)
    } else {
        None
    }
}

/// How far the sheet is scrolled when the piece begins at a place.
pub fn scroll_of(c: &Cells, rows: bool, at: f32) -> f64 {
    let Some((_, piece, way)) = bar(c, rows) else { return 0. };
    let head = if rows { HEAD } else { c.side() };
    let most = if rows { c.most().1 } else { c.most().0 };
    f64::from(((at - head - 4.) / (way - piece)).clamp(0., 1.)) * most
}

fn paint_over(c: &Cells, focused: bool, window: &mut Window) {
    let light = c.light;
    let v = c.view;
    let inner = Bounds::from_corners(v.origin + point(px(c.side()), px(HEAD)), v.bottom_right());
    clipped(inner, window, |window| {
        let whole = c.chosen();
        let own = c.s().merge_at(c.anchor).unwrap_or(c.anchor.into());
        let tint = light.selection.opacity(if light.night { 0.26 } else { 0.18 });
        // The one that is typed into stays as it is, so the others are tinted around it.
        for a in c.all_chosen() {
            let b = c.spot(a);
            if !a.has(c.anchor) {
                window.paint_quad(fill(b, tint));
                continue;
            }
            let o = c.spot(own);
            for piece in [
                Bounds::from_corners(b.origin, point(b.right(), o.top())),
                Bounds::from_corners(point(b.left(), o.bottom()), b.bottom_right()),
                Bounds::from_corners(point(b.left(), o.top()), point(o.left(), o.bottom())),
                Bounds::from_corners(point(o.right(), o.top()), point(b.right(), o.bottom())),
            ] {
                if piece.size.width > px(0.) && piece.size.height > px(0.) {
                    window.paint_quad(fill(piece, tint));
                }
            }
        }
        for a in &c.others {
            frame(c.spot(*a), 1., light.accent.opacity(0.7), window);
        }
        let grown =
            |b: Bounds<Pixels>, by: f32| Bounds::from_corners(b.origin - point(px(by), px(by)), b.bottom_right() + point(px(by - 1.), px(by - 1.)));
        let (looks, typing) = looked_at(c);
        for (i, (_, a, _)) in looks.iter().enumerate().filter(|(_, l)| l.0 == c.sheet) {
            let b = grown(c.spot(*a), 1.);
            window.paint_quad(fill(b, colour(i).opacity(if typing { 0.1 } else { 0.06 })).corner_radii(px(2.)));
            frame(b, if typing { 2. } else { 1. }, colour(i).opacity(if typing { 0.9 } else { 0.55 }), window);
        }
        // What a formula fills
        if let Some(a) = c.book.cell(c.here()).and_then(|x| match &x.what {
            What::Filled(from) => c.book.filled((c.sheet, *from)),
            What::Formula(w) if w.fills != (1, 1) => c.book.filled(c.here()),
            _ => None,
        }) {
            frame(grown(c.spot(a), 1.), 1., light.accent.opacity(0.6), window);
        }
        if let Some((clip, _)) = c.clip.as_ref().filter(|(k, _)| k.sheet == c.sheet) {
            dashes(grown(c.spot(clip.area), 1.), light.accent, window);
        }
        if c.typing.is_none() && c.figure().is_none() {
            let b = grown(c.spot(whole), 1.);
            frame(b, 2., if focused { light.accent } else { light.faint }, window);
            if c.others.is_empty() {
                let k = corner(c);
                let dot = Bounds::new(k - point(px(4.5), px(4.5)), size(px(8.), px(8.)));
                window.paint_quad(fill(dot, light.accent).corner_radii(px(2.5)).border_widths(px(1.5)).border_color(light.sheet));
            }
        }
        if let Some(to) = c.goes_to {
            let b = grown(c.spot(to), 1.);
            window.paint_quad(fill(b, light.accent.opacity(0.07)));
            dashes(b, light.accent, window);
        }
        if let Some((w, _)) = editor_words(c, window)
            && let Some(b) = editor_box(c, &w)
        {
            let out = grown(b, 1.);
            window.paint_drop_shadows(
                out,
                gpui::Corners::all(px(3.)),
                &[gpui::BoxShadow { blur_radius: px(14.), color: light.shadow, inset: false, offset: point(px(0.), px(3.)), spread_radius: px(0.) }],
            );
            window.paint_quad(fill(out, light.raised).corner_radii(px(3.)).border_widths(px(2.)).border_color(light.accent));
            let at = editor_at(c, &w, b);
            clipped(out, window, |window| paint_words(c, &w, at, focused && c.typing.as_ref().is_some_and(|t| !t.in_line), window));
        }
    });
    clipped(inner, window, |window| c.paint_held(window));
    // Where the frozen part ends
    let (rows, columns) = c.s().frozen;
    let (fw, fh) = c.frozen();
    let e = v.origin + point(px(c.side() + fw as f32 * c.zoom), px(HEAD + fh as f32 * c.zoom));
    let ink = light.faint.opacity(0.75);
    if rows > 0 {
        line(v.left(), e.y - px(1.), v.size.width, px(1.), ink, window);
    }
    if columns > 0 {
        line(e.x - px(1.), v.top(), px(1.), v.size.height, ink, window);
    }
    let over = |rows: bool| {
        let q = c.mouse - v.origin;
        v.contains(&c.mouse) && if rows { q.x > v.size.width - px(16.) } else { q.y > v.size.height - px(16.) }
            || matches!(c.hold, Some(Hold::Bar { rows: r, .. }) if r == rows)
    };
    for rows in [true, false] {
        let Some((from, long, _)) = bar(c, rows) else { continue };
        let on = over(rows);
        let w = px(if on { 8. } else { 5. });
        let b = if rows {
            Bounds::new(point(v.right() - w - px(3.), v.top() + px(from)), size(w, px(long)))
        } else {
            Bounds::new(point(v.left() + px(from), v.bottom() - w - px(3.)), size(px(long), w))
        };
        window.paint_quad(fill(b, light.faint.opacity(if on { 0.8 } else { 0.5 })).corner_radii(w / 2.));
    }
}

fn dashes(b: Bounds<Pixels>, ink: Hsla, window: &mut Window) {
    window.paint_quad(gpui::outline(b, ink, gpui::BorderStyle::Dashed).border_widths(px(1.5)).corner_radii(px(2.)));
}

impl Element for Grid {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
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
    ) -> Hitbox {
        self.cells.update(cx, |c, _| {
            c.view = bounds;
            let (x, y) = c.scroll();
            c.scroll_to(x, y);
        });
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.cells.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.cells.clone()), cx);
        let focused = focus.is_focused(window);
        clipped(bounds, window, |window| {
            let c = self.cells.read(cx);
            let site = Site { light: c.light, lined: None, slot: &|_| 0, spot: &|a| c.spot(a), zoom: c.zoom };
            for (area, clip) in panes(c) {
                if clip.size.width > px(0.) && clip.size.height > px(0.) {
                    clipped(clip, window, |window| {
                        paint_pane(c, area, clip, &site, window);
                        c.paint_figures(area, clip, window);
                    });
                }
            }
            paint_over(c, focused, window);
            paint_heads(c, window);
        });
        self.hear(hitbox, window, cx);
    }
}

fn gripped(grip: super::figure::Grip) -> CursorStyle {
    match grip {
        (0, 0) => CursorStyle::Arrow,
        (_, 0) => CursorStyle::ResizeLeftRight,
        (0, _) => CursorStyle::ResizeUpDown,
        (a, b) if a == b => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Grid {
    fn hear(&self, hitbox: &Hitbox, window: &mut Window, cx: &App) {
        let c = self.cells.read(cx);
        let p = window.mouse_position();
        let q = p - c.view.origin;
        let (x, y) = (f32::from(q.x), f32::from(q.y));
        let cursor = match c.hold {
            Some(Hold::Size { rows, .. }) => {
                if rows {
                    CursorStyle::ResizeUpDown
                } else {
                    CursorStyle::ResizeLeftRight
                }
            }
            Some(Hold::Corner) => CursorStyle::Crosshair,
            Some(Hold::Edge(..)) => CursorStyle::ClosedHand,
            Some(Hold::Letters) => CursorStyle::IBeam,
            Some(Hold::Figure { grip, .. }) => gripped(grip),
            Some(_) => CursorStyle::Arrow,
            None => match border_at(c, x, y) {
                _ if bar_at(c, x, y).is_some() => CursorStyle::Arrow,
                Some((true, _)) => CursorStyle::ResizeUpDown,
                Some((false, _)) => CursorStyle::ResizeLeftRight,
                None if is_in_editor(c, p) => CursorStyle::IBeam,
                None if x > c.side() && y > HEAD && c.figure_at(p).is_some() => gripped(c.figure_at(p).map_or((0, 0), |f| f.1)),
                None if is_on_corner(c, p) => CursorStyle::Crosshair,
                None if x > c.side() && y > HEAD && is_on_edge(c, p) => CursorStyle::OpenHand,
                None => CursorStyle::Arrow,
            },
        };
        window.set_cursor_style(cursor, hitbox);
        let (cells, own) = (self.cells.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || !own.is_hovered(window) {
                return;
            }
            cells.update(cx, |c, cx| match e.button {
                MouseButton::Left => {
                    window.prevent_default();
                    c.press(e.position, e.click_count, e.modifiers.shift, e.modifiers.secondary(cx), window, cx);
                }
                MouseButton::Right => {
                    window.focus(&c.focus, cx);
                    if let Some((id, _)) = c.figure_at(e.position) {
                        c.figure = Some(id);
                        return cx.notify();
                    }
                    let q = e.position - c.view.origin;
                    let at = c.at(e.position);
                    let (rows, columns) = (f32::from(q.x) < c.side(), f32::from(q.y) < HEAD);
                    let a = match (rows, columns) {
                        (true, _) => Area { from: At::new(at.row, 0), to: At::new(at.row, COLUMNS - 1) },
                        (_, true) => Area { from: At::new(0, at.column), to: At::new(ROWS - 1, at.column) },
                        _ => at.into(),
                    };
                    if !c.all_chosen().iter().any(|x| x.has(a.from) && x.has(a.to)) {
                        if c.typing.is_some() && !c.enter(cx) {
                            return;
                        }
                        if a.is_one() { c.choose(at, false, cx) } else { c.choose_area(a, cx) }
                    }
                    cx.emit(Told::Menu(e.position));
                }
                _ => {}
            });
            cx.stop_propagation();
        });
        let (cells, own) = (self.cells.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            cells.update(cx, |c, cx| {
                if c.hold.is_some() && e.dragging() {
                    c.drag(e.position, window, cx);
                } else if own.is_hovered(window) || c.view.contains(&c.mouse) {
                    c.mouse = e.position;
                    // The scroll bars and the pointer show where it is.
                    cx.notify();
                }
            });
        });
        let cells = self.cells.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() && e.button == MouseButton::Left && cells.read(cx).hold.is_some() {
                let copies = e.modifiers.secondary(cx);
                cells.update(cx, |c, cx| c.let_go(copies, cx));
            }
        });
        let (cells, own) = (self.cells.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
            if !phase.bubble() || !own.is_hovered(window) {
                return;
            }
            cells.update(cx, |c, cx| {
                let d = e.delta.pixel_delta(px(48.));
                if e.modifiers.secondary(cx) {
                    let by = f32::from(d.y);
                    if by.abs() > 1. {
                        let to = c.zoom * if by > 0. { 1.08 } else { 1. / 1.08 };
                        c.set_zoom(to, cx);
                    }
                    return;
                }
                // With Shift, a wheel that only turns one way goes sideways.
                let (dx, dy) = if e.modifiers.shift && d.x == px(0.) { (d.y, px(0.)) } else { (d.x, d.y) };
                let (x, y) = c.scroll();
                c.scroll_to(x - f64::from(dx) / f64::from(c.zoom), y - f64::from(dy) / f64::from(c.zoom));
                cx.notify();
            });
            cx.stop_propagation();
        });
    }
}
