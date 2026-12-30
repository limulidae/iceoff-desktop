//! The scroll bar, cut at the headings: each piece is a chapter, as long as the chapter is. With the mouse over it the headings
//! open beside it. Words that were found are marked along it too.

use gpui::{FontWeight, Pixels, Point, Window, fill, point, px};
use iceoff_doc::Role;

use crate::set::{Area, At, Words, small};
use crate::writer::{DESK, HEAD, Writer};

const TOP: f32 = 18.;
const WIDE: f32 = 264.;
const STEP: f32 = 27.;
/// The shortest piece.
const APART: f32 = 9.;

fn tall(w: &Writer) -> f32 {
    f32::from(w.frame.view.size.height)
}

/// The part of the view the rail runs along.
fn track(w: &Writer) -> (f32, f32) {
    (TOP, (tall(w) - 2. * TOP).max(1.))
}

fn whole(w: &Writer) -> f32 {
    w.most() + w.frame.high()
}

/// Where a height of the document is on the rail.
fn spot(w: &Writer, y: f32) -> f32 {
    let (top, high) = track(w);
    top + high * ((y + DESK + HEAD) / whole(w)).clamp(0., 1.)
}

/// The piece that stands for what is on the screen.
pub fn thumb(w: &Writer) -> Area {
    let (top, high) = track(w);
    let h = (high * w.frame.high() / whole(w)).max(34.).min(high);
    let y = if w.most() > 0. { top + (high - h) * (w.scroll / w.most()).clamp(0., 1.) } else { top };
    Area { h, w: 26., x: f32::from(w.frame.view.size.width) - 26., y }
}

/// How far down the document is when the piece's top is at a height.
pub fn scroll_at(w: &Writer, y: f32) -> f32 {
    let (top, high) = track(w);
    let h = thumb(w).h;
    if high - h <= 0. { 0. } else { (y - top) / (high - h) * w.most() }
}

/// A heading on the rail.
struct Entry {
    block: usize,
    level: usize,
    y: f32,
}

fn entries(w: &Writer) -> Vec<Entry> {
    let of = |(block, r): (usize, &crate::sheet::Row)| {
        let level = match r.role() {
            Role::Title if block > 0 => 1,
            Role::Heading(n) => usize::from(n),
            _ => return None,
        };
        (!r.block.words(0).is_empty()).then(|| Entry { block, level, y: spot(w, r.top) })
    };
    w.sheet.rows.iter().enumerate().filter_map(of).collect()
}

/// The heading whose words are being read.
fn current(w: &Writer, entries: &[Entry]) -> Option<usize> {
    let line = w.scroll - DESK - HEAD + w.frame.high() * 0.3;
    entries.partition_point(|e| w.sheet.rows[e.block].top <= line).checked_sub(1)
}

/// The headings that are open, and where the first of them stands. Of more than there is room for, those by the mouse.
fn open(w: &Writer, all: &[Entry]) -> (std::ops::Range<usize>, f32) {
    let (top, high) = track(w);
    let room = ((high / STEP) as usize).clamp(1, 22);
    let near = all.partition_point(|e| e.y < w.rail_at);
    let from = near.saturating_sub(room / 2).min(all.len().saturating_sub(room));
    let shown = from..(from + room).min(all.len());
    let long = STEP * shown.len() as f32;
    let middle = if all.len() > room { w.rail_at } else { all.iter().map(|e| e.y).sum::<f32>() / all.len().max(1) as f32 };
    (shown, (middle - long / 2.).clamp(top, (top + high - long).max(top)))
}

/// Whether the mouse is on the rail itself, and whether it is anywhere that keeps the headings open.
pub fn is_over(w: &Writer, p: Point<Pixels>) -> (bool, bool) {
    let p = p - w.frame.view.origin;
    let (x, y, right) = (f32::from(p.x), f32::from(p.y), f32::from(w.frame.view.size.width));
    let within = y >= 0. && y <= tall(w) && x <= right;
    let on = within && x >= right - 32.;
    let all = entries(w);
    if on || !within || w.rail.to < 0.5 || x < right - WIDE - 20. || all.is_empty() {
        return (on, on);
    }
    let (shown, first) = open(w, &all);
    (false, y >= first - 24. && y <= first + STEP * shown.len() as f32 + 24.)
}

/// The heading under the mouse, where they are open.
pub fn over(w: &Writer, p: Point<Pixels>) -> Option<usize> {
    let p = p - w.frame.view.origin;
    let (y, right) = (f32::from(p.y), f32::from(w.frame.view.size.width) - 34.);
    if w.rail.to < 0.5 || f32::from(p.x) > right || f32::from(p.x) < right - WIDE + 20. {
        return None;
    }
    let all = entries(w);
    let (shown, first) = open(w, &all);
    let i = ((y - first) / STEP).floor();
    (i >= 0. && (i as usize) < shown.len()).then(|| all[shown.start + i as usize].block)
}

pub fn paint(w: &Writer, window: &mut Window) {
    let all = entries(w);
    let at = At::plain(w.frame.view.origin);
    let right = f32::from(w.frame.view.size.width);
    let light = &w.light;
    let faded = 1. - 0.75 * w.quiet.now * (1. - w.rail.now);
    let current = current(w, &all);
    if w.rail.now > 0.01 && !all.is_empty() {
        paint_open(w, &all, current, window);
    }
    let (top, high) = track(w);
    // The higher headings cut first; a lower one that would leave too short a piece does not.
    let mut cuts = vec![(top, 0.), (top + high, 0.)];
    for level in 1..=2 {
        for e in all.iter().filter(|e| e.level == level) {
            let k = cuts.partition_point(|c| c.0 < e.y);
            if (cuts[k.max(1) - 1].0 - e.y).abs() >= APART && cuts.get(k).is_none_or(|c| (c.0 - e.y).abs() >= APART) {
                cuts.insert(k, (e.y, if level == 1 { 4. } else { 2. }));
            }
        }
    }
    let seen = thumb(w);
    let pointed = over(w, w.mouse).and_then(|block| all.iter().position(|e| e.block == block)).map(|i| {
        let end = all[i + 1..].iter().find(|e| e.level <= all[i].level).map_or(top + high, |e| e.y);
        (all[i].y, end)
    });
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0].0 + pair[0].1 / 2., pair[1].0 - pair[1].1 / 2.);
        let mut piece = |from: f32, to: f32, wide: f32, color: gpui::Hsla| {
            if to - from > 0.5 {
                let a = Area { h: to - from, w: wide, x: right - 11. - wide / 2., y: from };
                window.paint_quad(fill(at.area(a), color.opacity(faded)).corner_radii(px(wide / 2.)));
            }
        };
        piece(from, to, 3., light.faint.opacity(0.42));
        if w.most() > 0. {
            piece(from.max(seen.y), to.min(seen.bottom()), 5., light.soft.opacity(0.85));
        }
        if let Some((a, b)) = pointed {
            piece(from.max(a), to.min(b), 5., light.accent);
        }
    }
    let mut last = -9.;
    for h in w.found.iter().flat_map(|f| &f.hits) {
        let y = spot(w, w.sheet.rows[h.block].top);
        if y - last >= 3. {
            last = y;
            window.paint_quad(fill(at.area(Area { h: 3., w: 6., x: right - 23., y: y - 1.5 }), light.found).corner_radii(px(1.5)));
        }
    }
}

fn paint_open(w: &Writer, all: &[Entry], current: Option<usize>, window: &mut Window) {
    let at = At::plain(w.frame.view.origin);
    let (light, open_) = (&w.light, w.rail.now);
    let (shown, first) = open(w, all);
    let right = f32::from(w.frame.view.size.width);
    let wide = WIDE - 22.;
    let card = Area { h: STEP * shown.len() as f32 + 16., w: wide, x: right - 34. - wide + 10. * (1. - open_), y: first - 8. };
    let shadow = gpui::BoxShadow {
        blur_radius: px(28.),
        color: light.shadow.opacity(open_),
        inset: false,
        offset: point(px(0.), px(6.)),
        spread_radius: px(0.),
    };
    window.paint_drop_shadows(at.area(card), gpui::Corners::all(px(12.)), &[shadow]);
    let edge = fill(at.area(card), light.raised.opacity(open_)).corner_radii(px(12.)).border_widths(px(1.)).border_color(light.line.opacity(open_));
    window.paint_quad(edge);
    let over = over(w, w.mouse);
    for (k, i) in shown.enumerate() {
        let e = &all[i];
        let row = Area { h: STEP, w: card.w - 12., x: card.x + 6., y: first + k as f32 * STEP };
        if over == Some(e.block) {
            window.paint_quad(fill(at.area(row), light.hover.opacity(open_)).corner_radii(px(7.)));
        }
        let weight = if e.level == 1 { FontWeight::MEDIUM } else { FontWeight::NORMAL };
        let left = 12. + 14. * (e.level - 1) as f32;
        let words = fitted(w.sheet.rows[e.block].block.words(0).text(), 13., weight, row.w - left - 10., window);
        let color = if current == Some(i) {
            light.accent
        } else if e.level == 1 {
            light.ink
        } else {
            light.soft
        };
        words.paint(at.to(row.x + left, row.y + (STEP - words.line_height()) / 2.), color.opacity(open_), light, window);
    }
}

/// A line of words no longer than there is room for.
pub fn fitted(text: &str, em: f32, weight: FontWeight, room: f32, window: &Window) -> Words {
    let words = small(text, em, weight, window);
    if words.end_of(0) <= room {
        return words;
    }
    let (at, _) = words.place_on(room - em, 0);
    small(&format!("{}…", text[..at.min(text.len())].trim_end()), em, weight, window)
}
