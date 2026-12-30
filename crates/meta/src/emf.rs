//! The newer kind, with numbers of four bytes, and paths.

use crate::hand::{Arc, By, Font, Hand, Thing, dash, then};
use crate::{Bytes, Drawing, Op, dib};

/// The frame in points of the device it was made on, and how large it wants to be on a page.
pub fn frame(file: &[u8]) -> Option<([f32; 4], (f32, f32))> {
    let b = Bytes(file);
    let [l, t, r, u] = [24, 28, 32, 36].map(|i| b.i32(i) as f32);
    let (dots, mm) = ((b.i32(72) as f32, b.i32(76) as f32), (b.i32(80) as f32, b.i32(84) as f32));
    let (kx, ky) = (dots.0 / mm.0 / 100., dots.1 / mm.1 / 100.);
    if r > l && u > t && kx.is_finite() && ky.is_finite() && kx > 0. && ky > 0. {
        let to = 72. / 2540.;
        return Some(([l * kx, t * ky, (r - l) * kx, (u - t) * ky], ((r - l) * to, (u - t) * to)));
    }
    let [l, t, r, u] = [8, 12, 16, 20].map(|i| b.i32(i) as f32);
    (r > l && u > t).then_some(([l, t, r - l, u - t], ((r - l) * 0.75, (u - t) * 0.75)))
}

pub fn read(file: &[u8]) -> Option<Drawing> {
    let (frame, size) = frame(file)?;
    let mut h = Hand::new();
    (h.made.frame, h.made.size) = (frame, size);
    let mut at = Bytes(file).u32(4) as usize;
    while !h.is_full() {
        let Some(rest) = file.get(at..) else { break };
        let b = Bytes(rest);
        let (kind, long) = (b.u32(0), b.u32(4) as usize);
        if long < 8 || kind == 14 || rest.len() < 8 {
            break;
        }
        order(&mut h, kind, Bytes(b.part(0, long)));
        at += long;
    }
    Some(h.done())
}

/// How many points a device has on a millimetre does not matter for a drawing; what is one to one stays so.
fn mode(h: &mut Hand, m: u32) {
    h.s.mode = m;
    if m == 1 {
        h.s.window = [h.s.window[0], h.s.window[1], 1., 1.];
        h.s.view = [h.s.view[0], h.s.view[1], 1., 1.];
    }
}

#[expect(clippy::too_many_lines, reason = "one line for each order there is")]
fn order(h: &mut Hand, kind: u32, p: Bytes) {
    let n = |i: usize| p.i32(8 + i * 4) as f32;
    let area = || [n(0), n(1), n(2), n(3)];
    let small = |from: usize, count: usize| -> Vec<(f32, f32)> {
        (0..count.min(p.0.len() / 4)).map(|i| (f32::from(p.i16(from + i * 4)), f32::from(p.i16(from + i * 4 + 2)))).collect()
    };
    let large = |from: usize, count: usize| -> Vec<(f32, f32)> {
        (0..count.min(p.0.len() / 8)).map(|i| (p.i32(from + i * 8) as f32, p.i32(from + i * 8 + 4) as f32)).collect()
    };
    let by_at = |i: usize| -> By { [0, 4, 8, 12, 16, 20].map(|k| p.f32(i + k)) };
    let put = |h: &mut Hand, t: Thing| {
        let i = p.u32(8) as usize;
        if i < 65_536 {
            if h.things.len() <= i {
                h.things.resize(i + 1, None);
            }
            h.things[i] = Some(t);
        }
    };
    match kind {
        // Each comes in two sizes.
        2..=6 | 85..=89 => {
            let (kind, points) = if kind < 80 { (kind, large(28, p.u32(24) as usize)) } else { (kind - 83, small(28, p.u32(24) as usize)) };
            match kind {
                2 => {
                    let s = h.curve(&points);
                    h.shape(s, false, true);
                }
                3 | 4 => {
                    let s = h.line(&points, kind == 3);
                    h.shape(s, kind == 3, true);
                }
                _ => h.onward(&points, kind == 5),
            }
        }
        7 | 8 | 90 | 91 => {
            let count = (p.u32(24) as usize).min(p.0.len() / 4);
            let mut from = 32 + count * 4;
            let is_small = kind > 80;
            let closes = kind == 8 || kind == 91;
            let mut all = vec![];
            for i in 0..count {
                let long = p.u32(32 + i * 4) as usize;
                if from > p.0.len() {
                    break;
                }
                let points = if is_small { small(from, long) } else { large(from, long) };
                all.extend(h.line(&points, closes));
                from = from.saturating_add(long.saturating_mul(if is_small { 4 } else { 8 }));
            }
            h.shape(all, closes, true);
        }
        9 => (h.s.window[2], h.s.window[3]) = (n(0), n(1)),
        10 => (h.s.window[0], h.s.window[1]) = (n(0), n(1)),
        11 => (h.s.view[2], h.s.view[3]) = (n(0), n(1)),
        12 => (h.s.view[0], h.s.view[1]) = (n(0), n(1)),
        17 => mode(h, p.u32(8)),
        18 => h.s.is_filled = p.u32(8) == 2,
        19 => h.s.even = p.u32(8) != 2,
        22 => h.s.align = p.u32(8),
        24 => h.s.ink = p.rgb(8),
        25 => h.s.back = p.rgb(8),
        27 => h.go(n(0), n(1)),
        30 => {
            let s = h.rect(area());
            h.clip(Some(s));
        }
        31 | 32 => {
            let part = |a: f32, b: f32| if b == 0. { 1. } else { a / b };
            let (x, y) = (part(n(0), n(1)), part(n(2), n(3)));
            let of = if kind == 31 { &mut h.s.view } else { &mut h.s.window };
            (of[2], of[3]) = (of[2] * x, of[3] * y);
        }
        33 => h.save(),
        34 => h.restore(p.i32(8)),
        35 => h.s.world = by_at(8),
        36 => {
            let by = by_at(8);
            h.s.world = match p.u32(32) {
                1 => [1., 0., 0., 1., 0., 0.],
                2 => then(by, h.s.world),
                3 => then(h.s.world, by),
                _ => by,
            };
        }
        37 => {
            let i = p.u32(8);
            if i >= 0x8000_0000 {
                h.stock(i & 0xffff);
            } else if let Some(t) = h.things.get(i as usize).cloned().flatten() {
                h.select(t);
            }
        }
        40 => {
            if let Some(t) = h.things.get_mut(p.u32(8) as usize) {
                *t = None;
            }
        }
        38 => {
            let style = p.u32(12);
            let ink = (style & 15 != 5).then(|| p.rgb(24));
            put(h, Thing::Pen { dash: dash(style), ink, is_own: false, round: style & 0xf00 == 0, wide: p.i32(16).unsigned_abs() as f32 });
        }
        95 => {
            let style = p.u32(28);
            let ink = (style & 15 != 5 && p.u32(36) != 1).then(|| p.rgb(40));
            // A thin one is as wide as it is on the device, whatever the measure.
            let is_own = style & 0xf_0000 == 0;
            put(h, Thing::Pen { dash: dash(style), ink, is_own, round: style & 0xf00 == 0, wide: p.u32(32) as f32 });
        }
        39 => {
            let ink = p.rgb(16);
            let brush = match p.u32(12) {
                0 => Some(ink),
                2 => Some(ink.map(|c| c / 2 + 127)),
                _ => None,
            };
            put(h, Thing::Brush(brush));
        }
        93 | 94 => {
            let (head, bits) = (p.u32(16) as usize, p.u32(24) as usize);
            put(h, Hand::pattern(dib::read(p.part(head, p.u32(20) as usize), Some(p.part(bits, p.u32(28) as usize)))));
        }
        82 => {
            let name: Vec<u16> = (0..32).map(|i| p.u16(40 + i * 2)).take_while(|c| *c != 0).collect();
            let on = |i: usize| p.0.get(i).is_some_and(|b| *b != 0);
            put(
                h,
                Thing::Font(Font {
                    angle: p.i32(20) as f32 / 10.,
                    bold: p.i32(28) >= 600,
                    high: p.i32(12) as f32,
                    italic: on(32),
                    name: String::from_utf16_lossy(&name),
                    set: p.0.get(35).copied().unwrap_or(0),
                    strike: on(34),
                    under: on(33),
                }),
            );
        }
        42 => {
            let s = h.oval(area());
            h.shape(s, true, true);
        }
        43 => {
            let s = h.rect(area());
            h.shape(s, true, true);
        }
        44 => {
            let s = h.round_rect(area(), n(4), n(5));
            h.shape(s, true, true);
        }
        45..=47 | 55 => {
            let how = match kind {
                46 => Arc::Chord,
                47 => Arc::Slice,
                _ => Arc::Open,
            };
            let s = h.arc(area(), (n(4), n(5)), (n(6), n(7)), how, false);
            h.shape(s, how != Arc::Open, true);
        }
        54 => h.onward(&[(n(0), n(1))], false),
        59 => h.path = Some(vec![]),
        60 => h.last = h.path.take().unwrap_or_default(),
        61 => {
            if let Some(p) = &mut h.path {
                p.push(crate::Step::Close);
            }
        }
        62..=64 => {
            let s = std::mem::take(&mut h.last);
            h.shape(s, kind != 64, kind != 62);
        }
        67 => {
            let s = std::mem::take(&mut h.last);
            // Only the simplest two: this one alone, or as much of it as was seen before.
            if matches!(p.u32(8), 1 | 5) && !s.is_empty() {
                h.clip(Some(s));
            }
        }
        68 => (h.path, h.last) = (None, vec![]),
        75 => region(h, p),
        76 | 77 | 114 => {
            let rop = if kind == 114 { 0x00cc_0020 } else { p.u32(40) };
            let to = [24, 28, 32, 36].map(|i| p.i32(i) as f32);
            // Those that stretch say how large the part was too.
            let from = (p.i32(44) as f32, p.i32(48) as f32);
            let part = if kind == 76 { (to[2], to[3]) } else { (p.i32(100) as f32, p.i32(104) as f32) };
            let points = (p.u32(84) > 0)
                .then(|| dib::read(p.part(p.u32(84) as usize, p.u32(88) as usize), Some(p.part(p.u32(92) as usize, p.u32(96) as usize))));
            match points.flatten() {
                Some(points) => h.image(points, [from.0, from.1, part.0, part.1], to, rop),
                None => h.paint(to, rop),
            }
        }
        80 | 81 => {
            let of = |i: usize| p.i32(i) as f32;
            let head = p.part(p.u32(48) as usize, p.u32(52) as usize);
            let Some(points) = dib::read(head, Some(p.part(p.u32(56) as usize, p.u32(60) as usize))) else { return };
            // Here the part is measured from the foot of the picture.
            let (x, y, w, t) = (of(32), of(36), of(40), of(44));
            let high = Bytes(head).i32(8) as f32;
            let y = if high > 0. { high - y - t } else { y };
            let to = if kind == 81 { [of(24), of(28), of(72), of(76)] } else { [of(24), of(28), w, t] };
            h.image(points, [x, y, w, t], to, if kind == 81 { p.u32(68) } else { 0x00cc_0020 });
        }
        83 | 84 => {
            let (count, how) = (p.u32(44) as usize, p.u32(52));
            if how & 2 != 0 {
                let b = [56, 60, 64, 68].map(|i| p.i32(i) as f32);
                let steps = h.rect(b);
                let ink = h.s.back;
                h.push(Op::Fill { even: false, ink, steps });
            }
            let count = count.min(p.0.len());
            let (at, far) = (p.u32(48) as usize, p.u32(72) as usize);
            let steps: Vec<f32> = if far == 0 { vec![] } else { (0..count.min(p.0.len() / 4)).map(|i| p.i32(far + i * 4) as f32).collect() };
            let (x, y) = (p.i32(36) as f32, p.i32(40) as f32);
            // Signs by their number in the typeface say nothing to anybody else.
            if how & 0x10 != 0 {
                return;
            }
            if kind == 83 {
                h.bytes_as_words(x, y, p.part(at, count), &steps);
                return;
            }
            let wide: Vec<u16> = (0..count.min(p.0.len() / 2)).map(|i| p.u16(at + i * 2)).collect();
            let is_symbol = crate::letters::is_symbol(&h.s.font.name);
            let (mut text, mut own, mut i) = (String::new(), vec![], 0);
            for c in char::decode_utf16(wide.iter().copied()) {
                let c = c.unwrap_or(' ');
                let c = match c as u32 {
                    v @ (0x20..=0xff | 0xf020..=0xf0ff) if is_symbol => crate::letters::symbol(v as u8),
                    _ => c,
                };
                own.push(steps.iter().skip(i).take(c.len_utf16()).sum());
                i += c.len_utf16();
                text.push(c);
            }
            h.words(x, y, text, if steps.is_empty() { &[] } else { &own });
        }
        _ => {}
    }
}

/// Where something may be painted, as boxes in points of the device.
fn region(h: &mut Hand, p: Bytes) {
    let (long, how) = (p.u32(8), p.u32(12));
    if how == 5 && long == 0 {
        h.clip(None);
        return;
    }
    if !matches!(how, 1 | 5) {
        return;
    }
    let count = (p.u32(24) as usize).min(p.0.len() / 16).min(4000);
    let mut steps = vec![];
    for i in 0..count {
        let [l, t, r, b] = [0, 4, 8, 12].map(|k| p.i32(48 + i * 16 + k) as f32);
        steps.extend([crate::Step::Go(l, t), crate::Step::Line(r, t), crate::Step::Line(r, b), crate::Step::Line(l, b), crate::Step::Close]);
    }
    if !steps.is_empty() {
        h.clip(Some(steps));
    }
}
