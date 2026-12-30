//! The older kind, with numbers of two bytes.

use iceoff_chart::Step;

use crate::hand::{Arc, Font, Hand, Thing, dash};
use crate::{Bytes, Drawing, dib};

/// Before the drawing itself: its box, and how many of its steps are an inch.
fn placed(b: Bytes) -> Option<([f32; 4], f32)> {
    if b.u32(0) != 0x9ac6_cdd7 {
        return None;
    }
    let [l, t, r, u] = [6, 8, 10, 12].map(|i| f32::from(b.i16(i)));
    let inch = f32::from(b.u16(14)).max(1.);
    ((r - l).abs() > 0. && (u - t).abs() > 0.).then_some(([l.min(r), t.min(u), (r - l).abs(), (u - t).abs()], inch))
}

fn records(file: &[u8]) -> impl Iterator<Item = (u16, Bytes<'_>)> {
    let mut at = if Bytes(file).u32(0) == 0x9ac6_cdd7 { 40 } else { 18 };
    std::iter::from_fn(move || {
        let b = Bytes(file.get(at..)?);
        let long = b.u32(0) as usize;
        if long < 3 || b.0.len() < 6 {
            return None;
        }
        at = at.checked_add(long.checked_mul(2)?)?;
        let kind = b.u16(4);
        (kind != 0).then(|| (kind, Bytes(b.part(6, long * 2 - 6))))
    })
}

/// The window the drawing is made for.
fn window(file: &[u8]) -> Option<[f32; 4]> {
    let mut made = [0f32; 4];
    for (kind, p) in records(file).take(60) {
        match kind {
            0x20b => (made[0], made[1]) = (f32::from(p.i16(2)), f32::from(p.i16(0))),
            0x20c if made[2] == 0. => (made[2], made[3]) = (f32::from(p.i16(2)), f32::from(p.i16(0))),
            _ => {}
        }
    }
    (made[2] != 0. && made[3] != 0.).then_some(made)
}

pub fn size(file: &[u8]) -> Option<(f32, f32)> {
    match placed(Bytes(file)) {
        Some((b, inch)) => Some((b[2] / inch * 72., b[3] / inch * 72.)),
        None => window(file).map(|w| (w[2].abs() / 20., w[3].abs() / 20.)),
    }
}

pub fn read(file: &[u8]) -> Option<Drawing> {
    let mut h = Hand::new();
    h.s.mode = 8;
    let placed = placed(Bytes(file));
    let window = window(file).or(placed.map(|p| p.0));
    if let Some(w) = window {
        h.s.window = w;
        h.s.view = [0., 0., w[2].abs(), w[3].abs()];
        h.made.frame = h.s.view;
    }
    h.made.size = size(file).unwrap_or((h.made.frame[2] / 20., h.made.frame[3] / 20.));
    let view = h.s.view;
    for (kind, p) in records(file) {
        if h.is_full() {
            break;
        }
        order(&mut h, kind, p, view);
    }
    let mut made = h.done();
    if window.is_none() {
        // Nothing says how large it is but what is in it.
        let b = reach(&made)?;
        made.frame = b;
        made.size = (b[2] / 20., b[3] / 20.);
    }
    (made.frame[2] > 0. && made.frame[3] > 0.).then_some(made)
}

fn reach(d: &Drawing) -> Option<[f32; 4]> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut add = |x: f32, y: f32| b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    for o in &d.ops {
        if let crate::Op::Fill { steps, .. } | crate::Op::Line { steps, .. } = o {
            for s in steps {
                match *s {
                    Step::Go(x, y) | Step::Line(x, y) | Step::Curve([.., x, y]) => add(x, y),
                    Step::Close => {}
                }
            }
        }
    }
    (b[2] > b[0] && b[3] > b[1]).then(|| [b[0], b[1], b[2] - b[0], b[3] - b[1]])
}

/// Numbers in the file stand the last one first: this gives them as boxes and places want them.
fn order(h: &mut Hand, kind: u16, p: Bytes, view: [f32; 4]) {
    let n = |i: usize| f32::from(p.i16(i * 2));
    let points = |from: usize, count: usize| -> Vec<(f32, f32)> {
        (0..count.min(p.0.len() / 4)).map(|i| (f32::from(p.i16(from + i * 4)), f32::from(p.i16(from + i * 4 + 2)))).collect()
    };
    // Bottom, right, top, left
    let area = |i: usize| [n(i + 3), n(i + 2), n(i + 1), n(i)];
    let add = |h: &mut Hand, t: Thing| match h.things.iter().position(Option::is_none) {
        Some(free) => h.things[free] = Some(t),
        None if h.things.len() < 65_536 => h.things.push(Some(t)),
        None => {}
    };
    match kind {
        0x001e => h.save(),
        0x0127 => h.restore(i32::from(p.i16(0))),
        0x0102 => h.s.is_filled = p.u16(0) == 2,
        0x0106 => h.s.even = p.u16(0) != 2,
        0x012e => h.s.align = u32::from(p.u16(0)),
        0x0201 => h.s.back = p.rgb(0),
        0x0209 => h.s.ink = p.rgb(0),
        0x020b => (h.s.window[0], h.s.window[1]) = (n(1), n(0)),
        0x020c => {
            (h.s.window[2], h.s.window[3]) = (n(1), n(0));
            h.s.view = view;
        }
        0x020f => (h.s.window[0], h.s.window[1]) = (h.s.window[0] + n(1), h.s.window[1] + n(0)),
        0x0410 => {
            let part = |a: f32, b: f32| if b == 0. { 1. } else { a / b };
            h.s.window[3] *= part(n(1), n(0));
            h.s.window[2] *= part(n(3), n(2));
        }
        0x0213 => h.onward(&[(n(1), n(0))], false),
        0x0214 => h.go(n(1), n(0)),
        0x012d => {
            if let Some(t) = h.things.get(usize::from(p.u16(0))).cloned().flatten() {
                h.select(t);
            }
        }
        0x01f0 => {
            if let Some(t) = h.things.get_mut(usize::from(p.u16(0))) {
                *t = None;
            }
        }
        0x02fa => {
            let style = u32::from(p.u16(0));
            let ink = (style & 15 != 5).then(|| p.rgb(6));
            add(h, Thing::Pen { dash: dash(style), ink, is_own: false, round: style & 0xf00 == 0, wide: n(1).abs() });
        }
        0x02fc => {
            // A hatched one is seen as something between its lines and what is behind them.
            let (style, ink) = (p.u16(0), p.rgb(2));
            let brush = match style {
                0 => Some(ink),
                2 => Some(ink.map(|c| c / 2 + 127)),
                _ => None,
            };
            add(h, Thing::Brush(brush));
        }
        0x02fb => {
            let name = p.from(18);
            let end = name.iter().position(|b| *b == 0).unwrap_or(name.len()).min(32);
            let set = p.0.get(13).copied().unwrap_or(0);
            let on = |i: usize| p.0.get(i).is_some_and(|b| *b != 0);
            add(
                h,
                Thing::Font(Font {
                    angle: n(2) / 10.,
                    bold: p.u16(8) >= 600,
                    high: n(0),
                    italic: on(10),
                    name: crate::letters::read(&name[..end], if set == 2 { 0 } else { set }, ""),
                    set,
                    strike: on(12),
                    under: on(11),
                }),
            );
        }
        0x0142 => {
            let brush = Hand::pattern(dib::read(p.from(4), None));
            add(h, brush);
        }
        0x00f7 | 0x01f9 | 0x06ff => add(h, Thing::Other),
        0x0324 | 0x0325 => {
            let closes = kind == 0x324;
            let s = h.line(&points(2, usize::from(p.u16(0))), closes);
            h.shape(s, closes, true);
        }
        0x0538 => {
            let count = usize::from(p.u16(0)).min(p.0.len() / 2);
            let mut from = 2 + count * 2;
            let mut all = vec![];
            for i in 0..count {
                let long = usize::from(p.u16(2 + i * 2));
                if from > p.0.len() {
                    break;
                }
                all.extend(h.line(&points(from, long), true));
                from += long * 4;
            }
            h.shape(all, true, true);
        }
        0x0418 => {
            let s = h.oval(area(0));
            h.shape(s, true, true);
        }
        0x041b => {
            let s = h.rect(area(0));
            h.shape(s, true, true);
        }
        0x061c => {
            let s = h.round_rect(area(2), n(1), n(0));
            h.shape(s, true, true);
        }
        0x0817 | 0x081a | 0x0830 => {
            let how = match kind {
                0x0817 => Arc::Open,
                0x081a => Arc::Slice,
                _ => Arc::Chord,
            };
            let s = h.arc(area(4), (n(3), n(2)), (n(1), n(0)), how, false);
            h.shape(s, how != Arc::Open, true);
        }
        0x0416 => {
            let s = h.rect(area(0));
            h.clip(Some(s));
        }
        0x012c => h.clip(None),
        0x061d => h.paint([n(5), n(4), n(3), n(2)], p.u32(0)),
        0x0521 => {
            let long = usize::from(p.u16(0));
            let after = 2 + long + long % 2;
            let (y, x) = (f32::from(p.i16(after)), f32::from(p.i16(after + 2)));
            h.bytes_as_words(x, y, p.part(2, long), &[]);
        }
        0x0a32 => {
            let (y, x, long, how) = (n(0), n(1), usize::from(p.u16(4)), p.u16(6));
            let mut from = 8;
            if how & 6 != 0 {
                let b = [4, 5, 6, 7].map(n);
                if how & 2 != 0 {
                    let steps = h.rect(b);
                    let ink = h.s.back;
                    h.push(crate::Op::Fill { even: false, ink, steps });
                }
                from += 8;
            }
            let after = from + long + long % 2;
            let steps: Vec<f32> = if p.0.len() >= after + long * 2 { (0..long).map(|i| f32::from(p.i16(after + i * 2))).collect() } else { vec![] };
            h.bytes_as_words(x, y, p.part(from, long), &steps);
        }
        0x0940 | 0x0b41 | 0x0f43 => {
            let rop = p.u32(0);
            // Those without a picture are shorter by it, and longer by nothing.
            let at = match kind {
                0x0940 => 16,
                0x0b41 => 20,
                _ => 22,
            };
            let Some(points) = dib::read(p.from(at), None) else {
                if kind == 0x0940 {
                    h.paint([n(8), n(7), n(6), n(5)], rop);
                } else {
                    h.paint([n(9), n(8), n(7), n(6)], rop);
                }
                return;
            };
            let (from, to) = match kind {
                0x0940 => ([n(3), n(2), n(5), n(4)], [n(7), n(6), n(5), n(4)]),
                0x0b41 => ([n(5), n(4), n(3), n(2)], [n(9), n(8), n(7), n(6)]),
                _ => ([n(6), n(5), n(4), n(3)], [n(10), n(9), n(8), n(7)]),
            };
            h.image(points, from, to, rop);
        }
        _ => {}
    }
}
