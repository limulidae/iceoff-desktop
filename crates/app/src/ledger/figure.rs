//! Charts and pictures over the cells.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Bounds, FontWeight, Hsla, Pixels, Point, RenderImage, Window, fill, point, px, rgb, size};
use iceoff_calc::{Area, At, Book, Drawing, Graph, Reach, Seen, Sketch, Spot, Value};
use iceoff_chart::{Colour, DAY, Kind, NIGHT, Pen, Shape, Side, Step, short};

use super::cells::Cells;
use super::paint::HEAD;
use super::plan::{POINT, Plan};
use crate::canvas::{Canvas, Picture};
use crate::look::Light;
use crate::set::{At as Place, Words, small};
use crate::words as say;

/// How large the letters in a chart are.
pub const EM: f32 = 12.5;
/// The least that somebody can make of one.
pub const LEAST: f64 = 48.;

/// A chart, ready to be painted.
pub struct Laid {
    key: (u64, u32, i32, i32, bool),
    pub drawing: iceoff_chart::Drawing,
    words: Vec<Option<Words>>,
    pub seen: Seen,
}

#[derive(Default)]
pub struct Figures {
    charts: HashMap<u32, std::rc::Rc<Laid>>,
    pictures: HashMap<usize, Option<Arc<RenderImage>>>,
}

fn ink(c: Colour, light: &Light) -> Hsla {
    let nth = |i: usize| -> Hsla {
        let [r, g, b] = if light.night { NIGHT } else { DAY }[i % 8];
        let c: Hsla = rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into();
        // Beyond eight they come again, paler each time.
        light.sheet.blend(c.opacity([1., 0.62, 0.38][(i / 8).min(2)]))
    };
    let own = |c| super::paint::seen(c, light);
    // Black or white, whichever is further from what it stands on.
    let on = |h: Hsla| -> Hsla {
        let c = gpui::Rgba::from(h);
        let one = |v: f32| if v <= 0.04 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let l = 0.2126 * one(c.r) + 0.7152 * one(c.g) + 0.0722 * one(c.b);
        if l > 0.36 { rgb(0x14_1a21).into() } else { rgb(0xff_ffff).into() }
    };
    match c {
        Colour::Nth(i) => nth(i),
        Colour::Own(c) => own(c),
        Colour::Ink => light.ink,
        Colour::Soft => light.soft,
        Colour::Faint => light.faint,
        Colour::Line => light.line.opacity(0.8),
        Colour::Back => light.sheet,
        Colour::On(i) => on(nth(i)),
        Colour::OnOwn(c) => on(own(c)),
    }
}

/// A value as it is written beside its bar, or in full where there is room.
fn write(seen: &Seen, v: f64, in_full: bool) -> String {
    let full = |v: f64| match &seen.format {
        Some(f) => f.show(&Value::Number(v), 11).text.trim().to_owned(),
        None if v.abs() >= 1000. => short((v * 100.).round() / 100., if v.fract() == 0. { 1. } else { 0.01 }, true),
        None => iceoff_calc::general(v, 7),
    };
    // All of them are shortened, or none.
    let most = || seen.chart.series.iter().filter(|s| !s.second).flat_map(|s| s.values.iter().flatten()).fold(v.abs(), |a, b| a.max(b.abs()));
    if in_full || full(most()).chars().count() <= 7 {
        return full(v);
    }
    let step = 10f64.powf(v.abs().max(1.).log10().floor() - 2.);
    short((v / step).round() * step, step, say::is_chinese())
}

pub fn lay(book: &Book, sheet: u32, g: &Graph, room: (f32, f32), window: &Window) -> Laid {
    laid(book.seen(sheet, g), room, EM, window)
}

fn laid(seen: Seen, (w, h): (f32, f32), em: f32, window: &Window) -> Laid {
    let weight = |bold| if bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
    let drawing = {
        let is_plain = seen.format.as_ref().is_none_or(|f| !f.is_percent() && !f.is_moment());
        let axis = |v: f64, step: f64| match &seen.format {
            Some(f) if f.is_percent() => {
                let places = (0..4).find(|p| ((step * 100. * 10f64.powi(*p)).fract()).abs() < 1e-6).unwrap_or(2) as usize;
                format!("{:.places$}%", v * 100.)
            }
            Some(f) if !is_plain => f.show(&Value::Number(v), 11).text,
            _ => short(v, step, say::is_chinese()),
        };
        let pen = Pen {
            axis: &axis,
            size: em,
            value: &|v| write(&seen, v, false),
            wide: &|t, em, bold| if t.is_empty() { 0. } else { small(t, em, weight(bold), window).end_of(0) },
        };
        seen.chart.draw(w, h, &pen)
    };
    let words = drawing.shapes.iter().map(|s| match s {
        Shape::Words { text, size, bold, .. } if !text.is_empty() => Some(small(text, *size, weight(*bold), window)),
        _ => None,
    });
    Laid { key: Default::default(), words: words.collect(), drawing, seen }
}

/// A line one point wide stands on the points of the screen.
fn straight(steps: &[Step], wide: f32) -> Option<((f32, f32), (f32, f32))> {
    match steps {
        [Step::Go(a, b), Step::Line(c, d)] if wide == 1. && (a == c || b == d) => Some(((*a, *b), (*c, *d))),
        _ => None,
    }
}

/// A chart that looks at no cells, with letters of some size.
pub fn lay_alone(g: &Graph, (w, h): (f32, f32), em: f32, window: &Window) -> Laid {
    let code = g.format.as_ref().filter(|f| &***f != "General");
    let seen = Seen { chart: g.chart.clone(), code: code.cloned(), format: code.map(|f| Arc::new(iceoff_calc::Format::read(f))) };
    laid(seen, (w, h), em, window)
}

pub fn paint(laid: &Laid, at: Place, light: &Light, canvas: &mut dyn Canvas) {
    paint_with(laid, at, &|c| ink(c, light), light, canvas);
}

/// The same in colours of somebody else.
pub fn paint_with(laid: &Laid, at: Place, ink: &dyn Fn(Colour) -> Hsla, light: &Light, canvas: &mut dyn Canvas) {
    for (shape, words) in laid.drawing.shapes.iter().zip(&laid.words) {
        match shape {
            Shape::Fill(steps, p) => canvas.path(&steps.iter().map(|s| at.step(s)).collect::<Vec<_>>(), None, ink(p.0).opacity(p.1)),
            Shape::Stroke { steps, wide, paint } => {
                let ink = ink(paint.0).opacity(paint.1);
                if let Some((a, b)) = straight(steps, *wide) {
                    let (a, b) = (at.point(a.0.min(b.0), a.1.min(b.1)), at.point(a.0.max(b.0), a.1.max(b.1)));
                    let (a, b) = (point(a.x.round(), a.y.round()), point(b.x.round(), b.y.round()));
                    canvas.quad(fill(Bounds::new(a, size((b.x - a.x).max(px(1.)), (b.y - a.y).max(px(1.)))), ink));
                } else {
                    canvas.path(&steps.iter().map(|s| at.step(s)).collect::<Vec<_>>(), Some(at.len(*wide)), ink);
                }
            }
            Shape::Words { at: (x, y), paint, side, .. } => {
                let Some(w) = words else { continue };
                let long = w.end_of(0);
                let x = x - match side {
                    Side::Left => 0.,
                    Side::Middle => long / 2.,
                    Side::Right => long,
                };
                w.paint(at.to(x, y - w.height() / 2.), ink(paint.0).opacity(paint.1), light, canvas);
            }
        }
    }
}

/// Left, top, width and height of something on a sheet, in the sheet's own steps.
pub fn rect(book: &Book, sheet: u32, plan: &Plan, d: &Drawing) -> [f64; 4] {
    let x = |s: &Spot| plan.left(s.at.column) + f64::from(s.by.0).min(plan.wide(s.at.column));
    let y = |s: &Spot| plan.top(s.at.row) + f64::from(s.by.1).min(plan.high(s.at.row));
    let (l, t) = (x(&d.from), y(&d.from));
    match &d.to {
        Reach::Size(w, h) => [l, t, f64::from(*w), f64::from(*h)],
        Reach::Spot(s) => {
            // Rows that a filter hides take nothing away from what lies over them.
            let more = book.sheet(sheet).map_or(0., |b| {
                let usual = b.row_height.unwrap_or(15.);
                let gone = b.rows.range(d.from.at.row..=s.at.row.max(d.from.at.row)).filter(|r| r.1.filtered && !r.1.hidden);
                gone.map(|r| f64::from((r.1.height.or(r.1.tall).unwrap_or(usual) * POINT).round())).sum::<f64>()
            });
            [l, t, (x(s) - l).max(0.), (y(s) + more - t).max(0.)]
        }
    }
}

pub fn spot_of(plan: &Plan, x: f64, y: f64) -> Spot {
    let at = plan.at(x, y);
    Spot { at, by: ((x.max(0.) - plan.left(at.column)) as f32, (y.max(0.) - plan.top(at.row)) as f32) }
}

impl Place {
    fn step(self, s: &Step) -> Step {
        let p = |x: f32, y: f32| {
            let q = self.point(x, y);
            (f32::from(q.x), f32::from(q.y))
        };
        match *s {
            Step::Go(x, y) => {
                let q = p(x, y);
                Step::Go(q.0, q.1)
            }
            Step::Line(x, y) => {
                let q = p(x, y);
                Step::Line(q.0, q.1)
            }
            Step::Curve([a, b, c, d, e, f]) => {
                let (q, r, s) = (p(a, b), p(c, d), p(e, f));
                Step::Curve([q.0, q.1, r.0, r.1, s.0, s.1])
            }
            Step::Close => Step::Close,
        }
    }
}

/// Which corner or side of something the mouse is on: -1, 0 or 1 across and down. Nothing of both is the thing itself.
pub type Grip = (i8, i8);

impl Cells {
    /// Where something is, or where the mouse has it now.
    pub fn rect(&self, d: &Drawing) -> [f64; 4] {
        match self.moving {
            Some((id, r)) if id == d.id => r,
            _ => rect(&self.book, self.sheet, &self.plan(), d),
        }
    }

    /// The same in the window. What begins in the part that stays does not scroll.
    pub fn figure_box(&self, d: &Drawing) -> Bounds<Pixels> {
        let [x, y, w, h] = self.rect(d);
        let (fw, fh) = self.frozen();
        let (sx, sy) = self.scroll();
        let z = f64::from(self.zoom);
        let origin = self.view.origin + point(px(self.side()), px(HEAD));
        let cap = |n: f64| px((n * z).clamp(-30_000., 40_000.) as f32);
        Bounds::new(origin + point(cap(x - if x >= fw { sx } else { 0. }), cap(y - if y >= fh { sy } else { 0. })), size(cap(w), cap(h)))
    }

    pub fn figure(&self) -> Option<&Drawing> {
        let id = self.figure?;
        self.s().drawings.iter().find(|d| d.id == id)
    }

    /// What lies under a point of the window, and by which corner or side it would be held.
    pub fn figure_at(&self, p: Point<Pixels>) -> Option<(u32, Grip)> {
        let near = 7. / f64::from(self.zoom);
        let (x, y) = self.inside(p);
        if let Some(d) = self.figure() {
            let [l, t, w, h] = self.rect(d);
            if x > l - near && x < l + w + near && y > t - near && y < t + h + near {
                let side = |v: f64, from: f64, long: f64| {
                    if v < from + near {
                        -1
                    } else if v > from + long - near {
                        1
                    } else {
                        0
                    }
                };
                return Some((d.id, (side(x, l, w), side(y, t, h))));
            }
        }
        let has = |d: &&Drawing| {
            let [l, t, w, h] = self.rect(d);
            !matches!(d.what, Sketch::Other(_)) && x >= l && x <= l + w && y >= t && y <= t + h
        };
        self.s().drawings.iter().rev().find(has).map(|d| (d.id, (0, 0)))
    }

    /// Where something is while the mouse pulls at it.
    pub fn pulled(&self, grip: Grip, [l, t, w, h]: [f64; 4], (dx, dy): (f64, f64), keeps: bool) -> [f64; 4] {
        if grip == (0, 0) {
            return [(l + dx).max(0.), (t + dy).max(0.), w, h];
        }
        let one = |g: i8, from: f64, long: f64, by: f64| match g {
            -1 => {
                let to = (from + by).clamp(0., from + long - LEAST);
                (to, from + long - to)
            }
            1 => (from, (long + by).max(LEAST)),
            _ => (from, long),
        };
        let ((mut x, mut w2), (mut y, mut h2)) = (one(grip.0, l, w, dx), one(grip.1, t, h, dy));
        // A picture stays as wide for its height as it is.
        if keeps && grip.0 != 0 && grip.1 != 0 && w > 0. && h > 0. {
            let by = (w2 / w).max(h2 / h);
            (w2, h2) = (w * by, h * by);
            if grip.0 < 0 {
                x = l + w - w2;
            }
            if grip.1 < 0 {
                y = t + h - h2;
            }
        }
        [x, y, w2, h2]
    }

    fn laid(&self, d: &Drawing, g: &Graph, (w, h): (f32, f32), window: &Window) -> std::rc::Rc<Laid> {
        let key = (self.book.version(), self.sheet, w as i32, h as i32, self.light.night);
        if let Some(l) = self.figures.borrow().charts.get(&d.id).filter(|l| l.key == key) {
            return l.clone();
        }
        let made = std::rc::Rc::new(Laid { key, ..lay(&self.book, self.sheet, g, (w, h), window) });
        self.figures.borrow_mut().charts.insert(d.id, made.clone());
        made
    }

    fn picture(&self, file: &Arc<Vec<u8>>) -> Option<Arc<RenderImage>> {
        let mut kept = self.figures.borrow_mut();
        kept.pictures.entry(Arc::as_ptr(file) as usize).or_insert_with(|| crate::sheet::drawn(file)).clone()
    }

    /// A chart or a picture in its place, as large as it is on the sheet before it is made larger or smaller.
    #[expect(clippy::too_many_arguments, reason = "each of them is another thing")]
    pub fn paint_figure(
        &self,
        d: &Drawing,
        b: Bounds<Pixels>,
        (w, h): (f32, f32),
        zoom: f32,
        light: &Light,
        clip: Bounds<Pixels>,
        canvas: &mut dyn Canvas,
    ) {
        match &d.what {
            Sketch::Chart(g) => {
                let laid = self.laid(d, g, (w, h), canvas.window());
                let edge = if light.night { light.line } else { light.line.opacity(0.9) };
                canvas.shows(Some(laid.seen.chart.title.as_deref().unwrap_or_default()));
                canvas.within(clip, &mut |canvas| {
                    canvas.quad(fill(b, light.sheet).corner_radii(px(6. * zoom)).border_widths(px(1.)).border_color(edge));
                });
                let out = b.intersect(&clip);
                canvas.within(out, &mut |canvas| paint(&laid, Place { origin: b.origin, zoom }, light, canvas));
                canvas.shows(None);
            }
            Sketch::Picture(file) => {
                if let Some(drawn) = self.picture(file) {
                    canvas.shows(Some(""));
                    canvas.within(clip, &mut |canvas| canvas.picture(b, px(0.), &Picture { drawn: &drawn, file }));
                    canvas.shows(None);
                }
            }
            Sketch::Other(_) => {}
        }
    }

    /// What lies over the cells of a part of the view that scrolls on its own.
    pub fn paint_figures(&self, area: Area, clip: Bounds<Pixels>, window: &mut Window) {
        let (rows, columns) = self.s().frozen;
        let (sx, sy) = self.scroll();
        let z = f64::from(self.zoom);
        let off = (if area.from.column >= columns { sx } else { 0. }, if area.from.row >= rows { sy } else { 0. });
        let origin = self.view.origin + point(px(self.side()), px(HEAD));
        for d in &self.s().drawings {
            let [x, y, w, h] = self.rect(d);
            let at = origin + point(px(((x - off.0) * z) as f32), px(((y - off.1) * z) as f32));
            let at = point(at.x.round(), at.y.round());
            let b = Bounds::new(at, size(px((w * z) as f32), px((h * z) as f32)));
            if !b.intersects(&clip) || w < 2. || h < 2. {
                continue;
            }
            self.paint_figure(d, b, (w as f32, h as f32), self.zoom, &self.light, clip, window);
        }
    }

    /// The frame of what is chosen, and what a chart has to say of the place under the mouse.
    pub fn paint_held(&self, window: &mut Window) {
        let light = &self.light;
        if let Some(d) = self.figure() {
            let b = self.figure_box(d);
            let out = Bounds::from_corners(b.origin - point(px(1.), px(1.)), b.bottom_right() + point(px(1.), px(1.)));
            window.paint_quad(gpui::outline(out, light.accent, gpui::BorderStyle::Solid).border_widths(px(1.5)).corner_radii(px(6.)));
            for (x, y) in [(0., 0.), (0.5, 0.), (1., 0.), (0., 0.5), (1., 0.5), (0., 1.), (0.5, 1.), (1., 1.)] {
                let at = b.origin + point(b.size.width * x, b.size.height * y);
                let dot = Bounds::new(at - point(px(4.5), px(4.5)), size(px(9.), px(9.)));
                window.paint_quad(fill(dot, light.sheet).corner_radii(px(4.5)).border_widths(px(1.5)).border_color(light.accent));
            }
        }
        if self.hold.is_none() && self.view.contains(&self.mouse) {
            self.paint_said(window);
        }
    }

    /// What is under the mouse in a chart: each name with its value.
    fn paint_said(&self, window: &mut Window) {
        let light = &self.light;
        let (x, y) = self.inside(self.mouse);
        let Some((id, _)) = self.figure_at(self.mouse) else { return };
        let Some(d) = self.s().drawings.iter().find(|d| d.id == id) else { return };
        let [l, t, ..] = self.rect(d);
        let kept = self.figures.borrow().charts.get(&id).cloned();
        let (Some(laid), Sketch::Chart(_)) = (kept, &d.what) else { return };
        let (x, y) = ((x - l) as f32, (y - t) as f32);
        let [pl, pt, pw, ph] = laid.drawing.plot;
        if x < pl - 6. || x > pl + pw + 6. || y < pt - 6. || y > pt + ph + 6. {
            return;
        }
        let c = &laid.seen.chart;
        let kind = c.series.first().map_or(Kind::Bars, |s| s.kind);
        let hits = &laid.drawing.hits;
        let far = |h: &iceoff_chart::Hit| ((h.at.0 - x).powi(2) + (h.at.1 - y).powi(2)).sqrt();
        let origin = self.figure_box(d).origin;
        let at = Place { origin, zoom: self.zoom };
        let (nth, one) = match kind {
            Kind::Pie => {
                let (cx, cy, r) = (pl + pw / 2., pt + ph / 2., pw / 2.);
                let far = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                if far > r || far < r * c.hole {
                    return;
                }
                let all: f64 = c.series[0].values.iter().flatten().filter(|v| **v > 0.).sum();
                let turn = f64::from(((x - cx).atan2(cy - y) / std::f32::consts::TAU).rem_euclid(1.)) * all;
                let mut upto = 0.;
                let nth = c.series[0].values.iter().position(|v| {
                    upto += v.filter(|v| *v > 0.).unwrap_or(0.);
                    upto >= turn && v.is_some_and(|v| v > 0.)
                });
                let Some(nth) = nth else { return };
                (nth, Some(0))
            }
            Kind::Dots | Kind::Web => {
                let Some(h) = hits.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|h| far(h) < 18.) else { return };
                (h.nth, (kind == Kind::Dots).then_some(h.series))
            }
            _ => {
                let along = |h: &iceoff_chart::Hit| if c.lies { (h.at.1 - y).abs() } else { (h.at.0 - x).abs() };
                let Some(h) = hits.iter().min_by(|a, b| along(a).total_cmp(&along(b))) else { return };
                (h.nth, None)
            }
        };
        // Where one is on the line
        if !c.lies
            && matches!(kind, Kind::Line | Kind::Area)
            && let Some(h) = hits.iter().find(|h| h.nth == nth)
        {
            let (a, b) = (at.point(h.at.0, pt), at.point(h.at.0, pt + ph));
            window.paint_quad(fill(Bounds::new(point(a.x.round(), a.y), size(px(1.), b.y - a.y)), light.faint.opacity(0.7)));
        }
        for h in hits.iter().filter(|h| h.nth == nth && one.is_none_or(|o| o == h.series)) {
            if matches!(c.series[h.series].kind, Kind::Line | Kind::Area | Kind::Dots | Kind::Web) {
                let q = at.point(h.at.0, h.at.1);
                let r = at.len(5.);
                let dot = Bounds::new(q - point(r, r), size(r * 2., r * 2.));
                let inside = ink(c.series[h.series].ink.unwrap_or(Colour::Nth(h.series)), light);
                window.paint_quad(fill(dot, inside).corner_radii(r).border_widths(px(2.)).border_color(light.sheet));
            }
        }
        // The words, on a little card beside the mouse
        let head = if kind == Kind::Dots { String::new() } else { c.labels.get(nth).cloned().unwrap_or_default() };
        let mut lines: Vec<(Option<Hsla>, String, String)> = vec![];
        for (i, s) in c.series.iter().enumerate().filter(|(i, _)| one.is_none_or(|o| o == *i)) {
            let Some(v) = s.values.get(nth).copied().flatten() else { continue };
            let colour = match (s.inks.iter().find(|k| k.0 == nth), s.ink, kind) {
                (Some((_, c)), ..) => *c,
                (_, _, Kind::Pie) => Colour::Nth(nth),
                (_, Some(c), _) => c,
                _ => Colour::Nth(i),
            };
            let value = if let (Kind::Dots, Some(x)) = (s.kind, s.along.get(nth).copied().flatten()) {
                format!("{}，{}", iceoff_calc::general((x * 1000.).round() / 1000., 11), write(&laid.seen, v, true))
            } else if s.second {
                iceoff_calc::general(v, 6)
            } else {
                write(&laid.seen, v, true)
            };
            let value = if kind == Kind::Pie {
                let all: f64 = s.values.iter().flatten().filter(|v| **v > 0.).sum();
                format!("{value}（{:.1}%）", v / all * 100.)
            } else {
                value
            };
            let name = if kind == Kind::Pie || c.series.len() == 1 { String::new() } else { s.name.clone() };
            lines.push((Some(ink(colour, light)), name, value));
        }
        if lines.len() > 12 {
            lines.truncate(12);
            lines.push((None, "…".into(), String::new()));
        }
        let shape = |t: &str, bold: bool, window: &Window| small(t, 12.5, if bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }, window);
        let title = (!head.is_empty()).then(|| shape(&head, false, window));
        let rows: Vec<(Option<Hsla>, Words, Words)> = lines.iter().map(|l| (l.0, shape(&l.1, false, window), shape(&l.2, true, window))).collect();
        let long = |w: &Words| if w.rich.is_empty() { 0. } else { w.end_of(0) };
        let names = rows.iter().map(|r| long(&r.1)).fold(0., f32::max);
        let values = rows.iter().map(|r| long(&r.2)).fold(0., f32::max);
        let wide = (16. + names + if names > 0. { 18. } else { 0. } + values).max(title.as_ref().map_or(0., long)) + 24.;
        let line = 20.;
        let high = line * (rows.len() as f32 + if title.is_some() { 1. } else { 0. }) + 14.;
        let m = self.mouse;
        let x = if m.x + px(wide + 18.) > self.view.right() { m.x - px(wide + 14.) } else { m.x + px(14.) };
        let y = (m.y + px(14.)).min(self.view.bottom() - px(high + 6.));
        let b = Bounds::new(point(x.round(), y.round()), size(px(wide), px(high)));
        window.paint_drop_shadows(
            b,
            gpui::Corners::all(px(7.)),
            &[gpui::BoxShadow { blur_radius: px(14.), color: light.shadow, inset: false, offset: point(px(0.), px(3.)), spread_radius: px(0.) }],
        );
        window.paint_quad(fill(b, light.raised).corner_radii(px(7.)).border_widths(px(1.)).border_color(light.line));
        let at = Place::plain(b.origin);
        let mut y = 7.;
        let mid = |w: &Words| (line - w.height()) / 2.;
        if let Some(t) = &title {
            t.paint(at.to(12., y + mid(t)), light.soft, light, window);
            y += line;
        }
        for (dot, name, value) in &rows {
            if let Some(ink) = dot {
                window.paint_quad(fill(Bounds::new(at.point(12., y + line / 2. - 4.), size(px(8.), px(8.))), *ink).corner_radii(px(4.)));
            }
            if !name.rich.is_empty() {
                name.paint(at.to(28., y + mid(name)), light.ink, light, window);
            }
            if !value.rich.is_empty() {
                value.paint(at.to(if names > 0. { wide - 12. - long(value) } else { 28. }, y + mid(value)), light.ink, light, window);
            }
            y += line;
        }
    }
}

/// Whether anything is on a sheet's cells here already.
pub fn is_free(book: &Book, sheet: u32, plan: &Plan, [x, y, w, h]: [f64; 4]) -> bool {
    let Some(s) = book.sheet(sheet) else { return true };
    let a = Area { from: plan.at(x, y), to: plan.at(x + w - 1., y + h - 1.) };
    let mut free = true;
    book.each_in(sheet, a, |_: At, _| free = false);
    free && !s.drawings.iter().any(|d| {
        let [l, t, w2, h2] = rect(book, sheet, plan, d);
        l < x + w && x < l + w2 && t < y + h && y < t + h2
    })
}
