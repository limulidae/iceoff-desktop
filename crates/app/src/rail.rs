//! What stands where a scroll bar would: a line for every heading, at its place in the document. With the mouse over it the
//! lines open into the headings themselves.

use gpui::{FontWeight, Pixels, Point, Window, fill, point, px};
use iceoff_doc::Role;

use crate::set::{Area, small};
use crate::writer::{DESK, HEAD, Writer};

const TOP: f32 = 18.;
const WIDE: f32 = 264.;
const STEP: f32 = 27.;

/// The part of the view the rail runs along.
fn track(w: &Writer) -> (f32, f32) {
    (TOP, (w.frame.high() - 2. * TOP).max(1.))
}

fn whole(w: &Writer) -> f32 {
    w.most() + w.frame.high()
}

/// The piece that stands for what is on the screen.
pub fn thumb(w: &Writer) -> Area {
    let (top, high) = track(w);
    let h = (high * w.frame.high() / whole(w)).max(34.).min(high);
    let y = if w.most() > 0. { top + (high - h) * (w.scroll / w.most()).clamp(0., 1.) } else { top };
    Area { h, w: 26., x: f32::from(w.frame.view.size.width) - 30., y }
}

/// How far down the document is when the piece's top is at a height.
pub fn scroll_at(w: &Writer, y: f32) -> f32 {
    let (top, high) = track(w);
    let h = thumb(w).h;
    if high - h <= 0. { 0. } else { (y - top) / (high - h) * w.most() }
}

pub struct Entry {
    pub block: usize,
    level: usize,
    /// Where its line is, closed; and where its words are, open.
    y: f32,
    open: f32,
}

/// The headings, each with its place on the rail.
pub fn entries(w: &Writer) -> Vec<Entry> {
    let (top, high) = track(w);
    let all = || {
        w.sheet.rows.iter().enumerate().filter_map(|(i, r)| match r.role() {
            Role::Title if i > 0 && !r.block.words(0).is_empty() => Some((i, 1, r.top)),
            Role::Heading(n) if !r.block.words(0).is_empty() => Some((i, usize::from(n), r.top)),
            _ => None,
        })
    };
    // As deep as there is room for.
    let room = (high / STEP) as usize;
    let level = (1..=3).rev().find(|l| all().filter(|e| e.1 <= *l).count() <= room).unwrap_or(1);
    let mut made: Vec<Entry> = all()
        .filter(|e| e.1 <= level)
        .map(|(block, level, y)| {
            let y = top + high * ((y + DESK + HEAD) / whole(w)).clamp(0., 1.);
            Entry { block, level, open: 0., y }
        })
        .collect();
    // Open, they stand one under the other, as near to their lines as they can.
    let step = STEP.min(high / made.len().max(1) as f32);
    let long = step * made.len() as f32;
    let middle = made.iter().map(|e| e.y).sum::<f32>() / made.len().max(1) as f32;
    let first = (middle - long / 2.).clamp(top, (top + high - long).max(top));
    for (i, e) in made.iter_mut().enumerate() {
        e.open = first + i as f32 * step;
    }
    made
}

/// Whether the mouse is where the rail is, open or closed.
pub fn is_over(w: &Writer, p: Point<Pixels>) -> bool {
    let p = p - w.frame.view.origin;
    let (x, y) = (f32::from(p.x), f32::from(p.y));
    let from = f32::from(w.frame.view.size.width) - if w.rail.to > 0.5 { WIDE + 14. } else { 34. };
    x >= from && x <= f32::from(w.frame.view.size.width) && y >= 0. && y <= w.frame.high()
}

/// The heading under the mouse, where they are open.
pub fn over(w: &Writer, p: Point<Pixels>) -> Option<usize> {
    let p = p - w.frame.view.origin;
    let right = f32::from(w.frame.view.size.width) - 34.;
    let y = f32::from(p.y);
    if w.rail.to < 0.5 || f32::from(p.x) > right || f32::from(p.x) < right - WIDE + 20. {
        return None;
    }
    entries(w).into_iter().find(|e| y >= e.open && y < e.open + STEP).map(|e| e.block)
}

pub fn paint(w: &Writer, window: &mut Window) {
    let entries = entries(w);
    let origin = w.frame.view.origin;
    let right = f32::from(w.frame.view.size.width);
    let light = &w.light;
    let shown = 1. - 0.75 * w.quiet.now * (1. - w.rail.now);
    let open = w.rail.now;
    // The heading whose words are being read.
    let line = w.scroll - DESK - HEAD + w.frame.high() * 0.3;
    let current = entries.iter().rposition(|e| w.sheet.rows[e.block].top <= line);
    if open > 0.01 && !entries.is_empty() {
        let (top, bottom) = (entries[0].open - 12., entries[entries.len() - 1].open + STEP + 12.);
        let card = Area { h: bottom - top, w: WIDE - 22., x: right - 34. - (WIDE - 22.) + 10. * (1. - open), y: top };
        let shadow = gpui::BoxShadow {
            blur_radius: px(28.),
            color: light.shadow.opacity(open),
            inset: false,
            offset: point(px(0.), px(6.)),
            spread_radius: px(0.),
        };
        window.paint_drop_shadows(card.at(origin), gpui::Corners::all(px(12.)), &[shadow]);
        window.paint_quad(fill(card.at(origin), light.raised.opacity(open)).corner_radii(px(12.)));
        let over = over(w, w.mouse);
        for (i, e) in entries.iter().enumerate() {
            let on = current == Some(i);
            let row = Area { h: STEP, w: card.w - 12., x: card.x + 6., y: e.open };
            if over == Some(e.block) {
                window.paint_quad(fill(row.at(origin), light.hover.opacity(open)).corner_radii(px(7.)));
            }
            let words = w.sheet.rows[e.block].block.words(0).text();
            let weight = if e.level == 1 { FontWeight::MEDIUM } else { FontWeight::NORMAL };
            let left = 12. + 14. * (e.level - 1) as f32;
            let words = fitted(words, 13., weight, row.w - left - 10., window);
            let color = if on {
                light.accent
            } else if e.level == 1 {
                light.ink
            } else {
                light.soft
            };
            words.paint(origin + point(px(row.x + left), px(row.y + (STEP - words.line_height()) / 2.)), color.opacity(open), light, window);
        }
    }
    if w.most() > 0. {
        let mut t = thumb(w);
        // Beside the open headings it is narrow; it widens where it is held.
        t.x += 8.;
        t.w = 18.;
        window.paint_quad(fill(t.at(origin), light.hover.opacity(shown)).corner_radii(px(6.)));
    }
    for (i, e) in entries.iter().enumerate() {
        let on = current == Some(i);
        let long = [12., 8., 5.][e.level.min(3) - 1];
        let a = Area { h: 2., w: long, x: right - 7. - long, y: (e.y - 1.).round() };
        let color = if on { light.accent } else { light.faint };
        window.paint_quad(fill(a.at(origin), color.opacity(shown)).corner_radii(px(1.)));
    }
}

/// A line of words no longer than there is room for.
pub fn fitted(text: &str, em: f32, weight: FontWeight, room: f32, window: &Window) -> crate::set::Words {
    let words = small(text, em, weight, window);
    if words.end_of(0) <= room {
        return words;
    }
    let (at, _) = words.place_on(room - em, 0);
    small(&format!("{}…", text[..at.min(text.len())].trim_end()), em, weight, window)
}
