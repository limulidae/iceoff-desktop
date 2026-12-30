//! A document lies in layers, one for each chapter, like the ice of a lake: pale at the top, deeper further down. The layer being
//! written in is open; those below it rest at the foot of the window, a line each, so that all of the document is always in sight.
//! Scrolling opens them one after the other. The colour at the top of the window says how deep one is.

use gpui::{Hsla, PathBuilder, Pixels, Point, Window, fill, hsla, linear_color_stop, linear_gradient};
use iceoff_doc::Role;

use crate::look::{BAR, Light, Tone};
use crate::set::{Area, At, small};
use crate::sheet::Sheet;
use crate::writer::{HEAD, Hold, Writer};

/// The band a chapter's name stands on, above and below the name.
pub const OVER: f32 = 18.;
pub const UNDER: f32 = 16.;
/// Below the title.
pub const FOOT: f32 = 34.;
/// A layer at rest, with its name and without.
const REST: f32 = 30.;
const THIN: f32 = 5.;
/// So many chapters or fewer all have their names at the foot of the window; of more, so many.
const FEW: usize = 7;
const SEEN: usize = 4;

pub struct Layer {
    pub block: usize,
    /// Its band, on the sheet.
    pub top: f32,
    pub high: f32,
}

/// The chapters of a document. The first is what stands before any chapter, title included.
pub fn of(sheet: &Sheet) -> Vec<Layer> {
    let mut made = vec![];
    for (block, r) in sheet.rows.iter().enumerate() {
        let is = match r.role() {
            Role::Title => true,
            Role::Heading(1) => !r.block.words(0).is_empty(),
            _ => false,
        };
        if block == 0 {
            let title = r.role() == Role::Title;
            made.push(Layer { block, high: HEAD + if title { r.bottom() - r.top + FOOT } else { BAR - HEAD }, top: -HEAD });
        } else if is {
            made.push(Layer { block, high: r.bottom() - r.top + OVER + UNDER, top: r.top - OVER });
        }
    }
    made
}

/// How deep each layer lies, from 0 to 1. In a short document each has a depth of its own. In a long one the depth goes by how far below
/// the open one a layer is, or else neighbours would all look the same.
fn depths(w: &Writer, all: &[Layer]) -> Vec<f32> {
    let last = all.len().max(4) as f32 - 1.;
    if all.len() <= FEW {
        return (0..all.len()).map(|i| i as f32 / last).collect();
    }
    let foot = w.scroll + w.frame.high() - HEAD;
    let open = all.partition_point(|l| l.top < foot).max(1) - 1;
    let next = all.get(open + 1).map_or(w.sheet.height() + 1., |l| l.top);
    let here = open as f32 + ((foot - all[open].top) / (next - all[open].top).max(1.)).clamp(0., 1.);
    let one = |i: usize| {
        let own = i as f32 / last * 0.5;
        own + (1. - own) * ((i as f32 - here) / (SEEN + 1) as f32).clamp(0., 1.)
    };
    (0..all.len()).map(one).collect()
}

/// The colours of a layer, and of the letters on it.
pub fn color(light: &Light, tone: Tone, t: f32) -> (Hsla, Hsla) {
    let (s, l) = if light.night { (0.42 + 0.1 * t, 0.27 - 0.14 * t) } else { (0.56 + 0.14 * t, 0.86 - 0.62 * t) };
    let back = hsla((tone.hue + 14. * t) / 360., s * tone.strong, l, 1.);
    let front = if light.night {
        hsla(tone.hue / 360., 0.4 * tone.strong, 0.93, 1.)
    } else if l > 0.6 {
        hsla((tone.hue + 10.) / 360., 0.62 * tone.strong, 0.16, 1.)
    } else {
        gpui::white()
    };
    (back, front)
}

/// A layer where it is in the window: open on the sheet, at rest at the foot, or held at the top.
pub struct Shown {
    pub i: usize,
    pub block: usize,
    pub y: f32,
    pub h: f32,
    /// 1 where it stands on the sheet as large as it is, 0 where it is at rest.
    pub open: f32,
    /// 1 where it is held at the top.
    pub held: f32,
    /// How deep it lies.
    pub t: f32,
}

/// How high each layer lies at rest. So many have their names; all the others together take no more room than two of those.
fn heights(count: usize, open: usize, calm: f32) -> Vec<f32> {
    let named = if count <= FEW { FEW } else { SEEN };
    let others = count.saturating_sub(open + 1 + named);
    let thin = THIN.min(44. / others.max(1) as f32);
    let one = |i: usize| match i {
        0 => 0.,
        i if i <= open + named => THIN + (REST - THIN) * calm,
        _ => thin,
    };
    (0..count).map(one).collect()
}

/// All layers in the window's own measure, top to bottom. `calm` is 0 while the person is typing: then they lie low.
fn lie(w: &Writer, calm: f32) -> Vec<Shown> {
    let (z, tall) = (w.frame.zoom, f32::from(w.frame.view.size.height));
    let all = of(&w.sheet);
    let window = |y: f32| (HEAD + y - w.scroll) * z;
    let open = all.partition_point(|l| window(l.top) < tall - REST).max(1) - 1;
    let (heights, depths) = (heights(all.len(), open, calm), depths(w, &all));
    // From the foot up, each rests on the one below it.
    let mut foot = tall;
    let mut slots = vec![0.; all.len()];
    for i in (0..all.len()).rev() {
        foot -= heights[i];
        slots[i] = foot;
    }
    let one = |(i, l): (usize, &Layer)| {
        let (y, full, block, t) = (window(l.top), l.high * z, l.block, depths[i]);
        if i > 0 && y > slots[i] - full + heights[i] {
            // It is at rest, or coming up.
            let up = ((slots[i] - y) / (full - heights[i]).max(1.)).clamp(0., 1.);
            Shown { block, h: heights[i] + (full - heights[i]) * up, held: 0., i, open: up, t, y: y.min(slots[i]) }
        } else if i == 0 {
            let h = (full + y).max(BAR);
            Shown { block, h, held: ((full - h) / (full - BAR).max(1.)).clamp(0., 1.), i, open: 1., t, y: 0. }
        } else {
            let held = (1. - y / BAR).clamp(0., 1.);
            Shown { block, h: full + (BAR - full) * held, held, i, open: 1., t, y: y.max(0.) }
        }
    };
    all.iter().enumerate().map(one).collect()
}

pub fn shown(w: &Writer) -> Vec<Shown> {
    lie(w, 1. - w.quiet.now)
}

/// How much of the window's foot the layers at rest take when all can be read.
pub fn foot(w: &Writer) -> f32 {
    let tall = f32::from(w.frame.view.size.height);
    lie(w, 1.).iter().find(|s| s.open < 0.01).map_or(0., |s| tall - s.y)
}

/// The layer at rest under the mouse.
pub fn over(w: &Writer, p: Point<Pixels>) -> Option<usize> {
    let y = f32::from((p - w.frame.view.origin).y);
    let all = shown(w);
    all.iter().rev().find(|s| s.y <= y).filter(|s| s.open < 0.5 && w.frame.view.contains(&p)).map(|s| s.block)
}

/// A layer's upper edge is never quite straight, and moves a little when the document does.
fn edge(x: f32, i: usize, drift: f32) -> f32 {
    let i = i as f32;
    let (a, b) = (x / 210. + i * 1.9 + drift, x / 97. - i * 2.7 - drift * 0.6);
    a.sin() * 2.4 + b.sin() * 1.1
}

/// Where a layer is solid: at rest and at the top. Open, it has melted into the sheet.
fn solid(s: &Shown) -> f32 {
    if s.i == 0 { 1. } else { (1. - s.open).max(s.held) }
}

/// From one colour to another.
fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    a.blend(b.opacity(t.clamp(0., 1.)))
}

/// The colour of a chapter's name on the sheet itself.
pub fn ink(light: &Light, tone: Tone, t: f32) -> Hsla {
    let (back, _) = color(light, tone, t);
    if light.night { Hsla { l: 0.74, s: 0.62 * tone.strong, ..back } } else { Hsla { l: back.l.min(0.33), s: 0.72 * tone.strong, ..back } }
}

fn paint_band(w: &Writer, s: &Shown, wide: f32, color: impl Into<gpui::Background>, h: f32, window: &mut Window) {
    let at = At::plain(w.frame.view.origin);
    if s.held >= 1. {
        return window.paint_quad(fill(at.area(Area { h, w: wide, x: 0., y: s.y }), color));
    }
    let drift = w.scroll / 260.;
    let flat = 1. - s.held;
    // The title lies on top: its foot is the uneven side.
    let (even, uneven) = if s.i == 0 { (s.y, s.y + h) } else { (s.y + h, s.y) };
    let mut path = PathBuilder::fill();
    path.move_to(at.point(0., even));
    let steps = (wide / 14.).ceil() as usize;
    for k in 0..=steps {
        let x = wide * k as f32 / steps as f32;
        path.line_to(at.point(x, uneven + edge(x, s.i, drift) * flat));
    }
    path.line_to(at.point(wide, even));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The bands that lie under the words standing on them.
pub fn paint_under(w: &Writer, all: &[Shown], window: &mut Window) {
    let wide = f32::from(w.frame.view.size.width);
    for s in all.iter().filter(|s| s.open >= 1. && s.held <= 0.) {
        let back = color(&w.light, w.tone, s.t).0;
        if s.i == 0 {
            paint_band(w, s, wide, back, s.h, window);
        } else {
            let tint = if w.light.night { back.opacity(0.6) } else { Hsla { l: 0.62, s: 0.78 * w.tone.strong, ..back }.opacity(0.3) };
            let from = linear_color_stop(tint, 0.);
            paint_band(w, s, wide, linear_gradient(180., from, linear_color_stop(tint.opacity(0.), 1.)), s.h * 1.9, window);
        }
    }
}

/// Those that lie over the sheet, with their names.
pub fn paint_over(w: &Writer, all: &[Shown], window: &mut Window) {
    let at = At::plain(w.frame.view.origin);
    let (wide, tall, z) = (f32::from(w.frame.view.size.width), f32::from(w.frame.view.size.height), w.frame.zoom);
    let over = over(w, w.mouse).filter(|_| w.hold.is_none());
    for s in all.iter().filter(|s| s.open < 1. || s.held > 0.) {
        let (mut back, front) = color(&w.light, w.tone, s.t);
        if over == Some(s.block) {
            back = back.blend(front.opacity(0.14));
        }
        if matches!(w.hold, Some(Hold::Layer { block, to: Some(_), .. }) if block == s.block) {
            back = back.blend(w.light.sheet.opacity(0.4));
        }
        // What is below shows where its own edge dips, so each goes on a little under the next.
        let under = if s.held > 0. { 0. } else { 6. };
        paint_band(w, s, wide, mix(w.light.sheet, back, 0.34 + 0.66 * solid(s)), (s.h + under).min(tall - s.y), window);
        let Some(shown) = w.sheet.rows[s.block].shown.as_deref() else { continue };
        let Some((x, _, words)) = shown.slots.first().filter(|_| w.sheet.rows[s.block].role().is_heading()) else { continue };
        // The same words, larger or smaller with their band.
        let part = if s.held > 0. { 1. - s.held } else { s.open };
        // One that takes several lines on the paper has only one here.
        let several = words.height() > words.line_height() * 1.5;
        let short;
        let words = if several && part < 0.5 {
            let room = if s.held > 0. { wide - w.frame.left * z - BUTTONS } else { w.frame.width * z - 90. };
            short = one_line(&w.sheet.rows[s.block], room, window);
            &short
        } else {
            words
        };
        let seen = if several { ((part - 0.5).abs() * 4.).min(1.) } else { 1. };
        let least = 14. / words.size();
        let size = if several && part < 0.5 { least } else { (least + (z - least) * part).min(z) };
        let one = At { origin: at.point((w.frame.left + x) * z, s.y), zoom: size };
        let line = words.line_height() * size;
        let middle = (s.h - line) / 2.;
        // The title comes down to its place at the top while its band closes; the others stand in the middle of theirs.
        let y = if s.i == 0 { ((HEAD - w.scroll) * z).max((BAR - line) / 2.) * part + (BAR - line) / 2. * (1. - part) } else { middle + 1. };
        if s.h > 16. {
            let shown = ((s.h - 16.) / 10.).min(1.) * seen;
            let front = mix(if s.i == 0 { front } else { ink(&w.light, w.tone, s.t) }, front, solid(s) * 2.2);
            words.paint(one.to(0., y / size), front.opacity(shown), &w.light, window);
            if s.open < 0.5 {
                let next = all.get(s.i + 1).map_or(w.sheet.rows.len(), |n| n.block);
                let long: usize = w.sheet.rows[s.block..next].iter().map(|r| r.length).sum();
                let told = small(&crate::words::count(long), 12., gpui::FontWeight::NORMAL, window);
                let x = (w.frame.left + w.frame.width) * z - told.end_of(0);
                told.paint(at.to(x, s.y + (s.h - told.line_height()) / 2. + 1.), front.opacity(0.62 * shown * (1. - 2. * s.open)), &w.light, window);
            }
        }
    }
}

/// How much of the top the buttons at its right take.
const BUTTONS: f32 = 340.;

/// A name in one line, as much of it as there is room for.
fn one_line(row: &crate::sheet::Row, room: f32, window: &Window) -> crate::set::Words {
    let mut name: Vec<char> = row.block.words(0).text().chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    let whole = small(&name.iter().collect::<String>(), 14., gpui::FontWeight::BOLD, window);
    if whole.end_of(0) <= room {
        return whole;
    }
    let fits = (name.len() as f32 * (room - 16.).max(0.) / whole.end_of(0)) as usize;
    name.truncate(fits);
    small(&(name.iter().collect::<String>() + "…"), 14., gpui::FontWeight::BOLD, window)
}

/// Those that lie too close for a name are counted.
pub fn paint_others(w: &Writer, all: &[Shown], window: &mut Window) {
    let others = all.iter().filter(|s| s.open < 0.01 && s.h < THIN).count();
    let (tall, calm) = (f32::from(w.frame.view.size.height), 1. - w.quiet.now);
    if others < 2 {
        return;
    }
    let told = small(&crate::words::more_chapters(others), 12., gpui::FontWeight::NORMAL, window);
    let at = At::plain(w.frame.view.origin).to((w.frame.left) * w.frame.zoom, tall - 22. - told.line_height() / 2.);
    told.paint(at, color(&w.light, w.tone, 1.).1.opacity(0.7 * calm), &w.light, window);
}

/// While a layer is carried: a line where it would come to lie.
pub fn paint_carried(w: &Writer, all: &[Shown], window: &mut Window) {
    let Some(Hold::Layer { block, to: Some(to), .. }) = &w.hold else { return };
    let at = At::plain(w.frame.view.origin);
    let wide = f32::from(w.frame.view.size.width);
    let own = w.editor.section(*block);
    if own.contains(to) || own.end == *to {
        return;
    }
    let y = all.iter().find(|s| s.block == *to).map_or_else(|| all.last().map_or(0., |s| s.y + s.h - 5.), |s| s.y);
    window.paint_quad(fill(at.area(Area { h: 4., w: wide, x: 0., y: y - 2. }), gpui::white()));
    window.paint_quad(fill(at.area(Area { h: 2., w: wide, x: 0., y: y - 1. }), w.light.accent));
}

/// The light for the buttons at the top, by the layer that is under them.
pub fn bar(w: &Writer) -> (Light, usize) {
    let all = shown(w);
    let (i, t) = all.iter().rev().find(|s| s.y < BAR / 2.).map_or((0, 0.), |s| (s.i, s.t));
    let (_, front) = color(&w.light, w.tone, t);
    (
        Light {
            accent: front,
            faint: front.opacity(0.6),
            hover: front.opacity(0.1),
            ink: front,
            line: front.opacity(0.2),
            on: front.opacity(0.16),
            soft: front.opacity(0.8),
            ..w.light
        },
        i,
    )
}
