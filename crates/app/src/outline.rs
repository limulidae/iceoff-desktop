//! The chapters in the margin, where there is room for them: which there are and which one is being read. A press goes to one, and one that is
//! dragged takes its chapter along. A document that has none, or is all in sight, shows nothing.

use gpui::{FontWeight, Pixels, Point, Window, fill, px};
use iceoff_doc::Role;

use crate::rail::fitted;
use crate::set::{Area, At};
use crate::writer::{HEAD, Hold, Writer};

const LEFT: f32 = 26.;
const STEP: f32 = 27.;
/// Kept free between it and the words, for what the margin says of a paragraph.
const APART: f32 = 96.;

struct Entry {
    block: usize,
    level: u8,
    current: bool,
    y: f32,
}

fn wide(w: &Writer) -> f32 {
    (w.frame.left * w.frame.zoom - APART - LEFT).min(210.)
}

/// Blocks that are headings with their levels, and which of them is being read.
type Chapters = (Vec<(usize, u8)>, Option<usize>);

/// The chapters of a document that is long enough to get lost in: their blocks and levels, and which one is being read.
pub fn chapters(w: &Writer) -> Option<Chapters> {
    if w.sheet.height() * w.frame.zoom < f32::from(w.frame.view.size.height) * 1.15 {
        return None;
    }
    let of = |(i, r): (usize, &crate::sheet::Row)| match r.role() {
        Role::Heading(n) if !r.block.words(0).is_empty() && !r.block.is_gone() => Some((i, n)),
        _ => None,
    };
    let mut all: Vec<(usize, u8)> = w.sheet.rows.iter().enumerate().filter_map(of).collect();
    let top = all.iter().map(|e| e.1).min()?;
    if all.iter().filter(|e| e.1 == top).count() < 3 {
        return None;
    }
    all.iter_mut().for_each(|e| e.1 -= top);
    let line = w.scroll - HEAD + w.frame.high() * 0.3;
    let now = all.partition_point(|e| w.sheet.rows[e.0].top <= line).checked_sub(1);
    Some((all, now))
}

/// Whether the margin is too narrow for them. Then they are in the bar.
pub fn is_tight(w: &Writer) -> bool {
    wide(w) < 96.
}

/// A chapter's name on one line. A date at the end of it is not part of it.
pub fn name(w: &Writer, block: usize) -> &str {
    let name = w.sheet.rows[block].block.words(0).text();
    name.split('\t').next().unwrap_or(name)
}

fn entries(w: &Writer) -> Vec<Entry> {
    let tall = f32::from(w.frame.view.size.height);
    let Some((all, now)) = chapters(w).filter(|_| !is_tight(w)) else { return vec![] };
    let top = 0;
    // The one being read opens to show what is in it.
    let open = now.and_then(|n| all[..=n].iter().rposition(|e| e.1 == top));
    let end = open.map_or(0, |o| all[o + 1..].iter().position(|e| e.1 == top).map_or(all.len(), |k| o + 1 + k));
    let mut made: Vec<Entry> = all
        .iter()
        .enumerate()
        .filter(|(k, e)| e.1 == top || (e.1 == top + 1 && open.is_some_and(|o| *k > o && *k < end)))
        .map(|(k, e)| Entry { block: e.0, current: Some(k) == now || Some(k) == open, level: e.1, y: 0. })
        .collect();
    let from = HEAD.max(tall * 0.12);
    // Of more than there is room for, those around the one being read.
    let room = (((tall - from - 40.) / STEP) as usize).max(3);
    if made.len() > room {
        let here = made.iter().rposition(|e| e.current).unwrap_or(0);
        let first = here.saturating_sub(room / 2).min(made.len() - room);
        made = made.into_iter().skip(first).take(room).collect();
    }
    for (k, e) in made.iter_mut().enumerate() {
        e.y = from + k as f32 * STEP;
    }
    made
}

/// The chapter whose name is under the mouse.
pub fn over(w: &Writer, p: Point<Pixels>) -> Option<usize> {
    let p = p - w.frame.view.origin;
    let (x, y) = (f32::from(p.x), f32::from(p.y));
    if x < LEFT - 10. || x > LEFT + wide(w) {
        return None;
    }
    entries(w).iter().find(|e| y >= e.y && y < e.y + STEP).map(|e| e.block)
}

/// The block that a chapter let go at a height would come to stand before.
pub fn target(w: &Writer, y: f32) -> Option<usize> {
    let all = entries(w);
    let end = all.last().map(|e| (w.sheet.rows.len(), e.y + STEP));
    all.iter().filter(|e| e.level == 0).map(|e| (e.block, e.y)).chain(end).min_by(|a, b| (a.1 - y).abs().total_cmp(&(b.1 - y).abs())).map(|n| n.0)
}

pub fn paint(w: &Writer, window: &mut Window) {
    let all = entries(w);
    let at = At::plain(w.frame.view.origin);
    let (light, wide) = (&w.light, wide(w));
    let calm = 1. - 0.7 * w.quiet.now;
    let over = over(w, w.mouse);
    let held = match &w.hold {
        Some(Hold::Chapter { block, to: Some(to), .. }) => Some((*block, *to)),
        _ => None,
    };
    for e in &all {
        let left = LEFT + 14. * f32::from(e.level);
        let weight = if e.current && e.level == 0 { FontWeight::MEDIUM } else { FontWeight::NORMAL };
        let words = fitted(name(w, e.block), 13., weight, wide - 14. * f32::from(e.level), window);
        let color = if e.current || (over == Some(e.block) && w.hold.is_none()) { light.ink } else { light.soft.opacity(0.8) };
        let calm = if held.is_some_and(|h| h.0 == e.block) { 0.3 } else { calm };
        words.paint(at.to(left, e.y + (STEP - words.line_height()) / 2.), color.opacity(calm), light, window);
    }
    if let Some((block, to)) = held {
        let own = w.editor.section(block);
        if !own.contains(&to) && own.end != to {
            let y = all.iter().find(|e| e.block == to).map_or_else(|| all.last().map_or(0., |e| e.y + STEP), |e| e.y);
            window.paint_quad(fill(at.area(Area { h: 2., w: wide, x: LEFT, y: y - 1. }), light.accent).corner_radii(px(1.)));
        }
    }
}
