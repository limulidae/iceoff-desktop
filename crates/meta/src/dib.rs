//! Pictures as Windows keeps them, upside down and with their colours in a table.

use crate::{Bytes, Points, Rgb};

/// No picture in a document is larger than this.
const MOST: u64 = 60_000_000;

/// Its head and its table, and its points, which some orders keep apart from them.
pub fn read(head: &[u8], bits: Option<&[u8]>) -> Option<Points> {
    let b = Bytes(head);
    let size = b.u32(0) as usize;
    let (wide, high, deep, kind, used) = if size == 12 {
        (i32::from(b.u16(4)), i32::from(b.i16(6)), b.u16(10), 0, 0)
    } else if size >= 40 {
        (b.i32(4), b.i32(8), b.u16(14), b.u32(16), b.u32(32))
    } else {
        return None;
    };
    let is_up = high > 0;
    let (w, h) = (wide.unsigned_abs(), high.unsigned_abs());
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MOST {
        return None;
    }
    let mut masks = [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0];
    if deep == 16 {
        masks = [0x7c00, 0x03e0, 0x001f, 0];
    }
    let mut at = size;
    if kind == 3 {
        masks = [b.u32(40), b.u32(44), b.u32(48), if size >= 56 { b.u32(52) } else { 0 }];
        if size == 40 {
            at += 12;
        }
    }
    let count = if deep <= 8 { if used == 0 || used > 256 { 1usize << deep.min(8) } else { used as usize } } else { used.min(256) as usize };
    let entry = if size == 12 { 3 } else { 4 };
    let table: Vec<Rgb> = (0..count)
        .map(|i| {
            let p = b.part(at + i * entry, 3);
            if p.len() == 3 { [p[2], p[1], p[0]] } else { [0; 3] }
        })
        .collect();
    let bits = bits.unwrap_or_else(|| b.from(at + count * entry));
    if kind == 4 || kind == 5 {
        return Some(Points::File(bits.to_vec()));
    }
    let row = ((w as usize * usize::from(deep)).div_ceil(32)) * 4;
    let packed;
    let bits = match kind {
        1 | 2 => {
            packed = unpack(bits, w as usize, h as usize, row, kind == 2);
            &packed
        }
        _ => bits,
    };
    let mut all = Vec::with_capacity(w as usize * h as usize * 4);
    let mut has_cover = false;
    let part = |v: u32, m: u32| if m == 0 { 0 } else { (u64::from(v & m) * 255 / u64::from(m)) as u8 };
    for y in 0..h as usize {
        let from = if is_up { h as usize - 1 - y } else { y } * row;
        let line = Bytes(bits.get(from..).unwrap_or_default());
        for x in 0..w as usize {
            let of_table = |i: u8| table.get(usize::from(i)).copied().unwrap_or([0; 3]);
            let byte = |i: usize| line.0.get(i).copied().unwrap_or(0);
            let (c, a) = match deep {
                1 => (of_table(byte(x / 8) >> (7 - x % 8) & 1), 255),
                4 => (of_table(byte(x / 2) >> (if x % 2 == 0 { 4 } else { 0 }) & 15), 255),
                8 => (of_table(byte(x)), 255),
                16 => {
                    let v = u32::from(line.u16(x * 2));
                    ([part(v, masks[0]), part(v, masks[1]), part(v, masks[2])], 255)
                }
                24 => ([byte(x * 3 + 2), byte(x * 3 + 1), byte(x * 3)], 255),
                32 => {
                    let v = line.u32(x * 4);
                    let a = if masks[3] != 0 { part(v, masks[3]) } else { byte(x * 4 + 3) };
                    has_cover |= a != 0;
                    ([part(v, masks[0]), part(v, masks[1]), part(v, masks[2])], a)
                }
                _ => return None,
            };
            all.extend([c[0], c[1], c[2], a]);
        }
    }
    // The fourth byte mostly says nothing.
    if deep == 32 && !has_cover {
        all.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    }
    Some(Points::Plain { all, high: h, wide: w })
}

/// Runs of the same point: so many, and which.
fn unpack(from: &[u8], w: usize, h: usize, row: usize, half: bool) -> Vec<u8> {
    let mut made = vec![0u8; row * h];
    let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);
    let mut put = |x: usize, y: usize, v: u8| {
        if x >= w || y >= h {
            return;
        }
        if half {
            let at = &mut made[y * row + x / 2];
            *at = if x % 2 == 0 { *at & 15 | v << 4 } else { *at & 0xf0 | v & 15 };
        } else {
            made[y * row + x] = v;
        }
    };
    while let (Some(&n), Some(&v)) = (from.get(i), from.get(i + 1)) {
        i += 2;
        match (n, v) {
            (0, 0) => (x, y) = (0, y + 1),
            (0, 1) => break,
            (0, 2) => {
                x += usize::from(from.get(i).copied().unwrap_or(0));
                y += usize::from(from.get(i + 1).copied().unwrap_or(0));
                i += 2;
            }
            (0, n) => {
                let n = usize::from(n);
                for k in 0..n {
                    let b = from.get(i + if half { k / 2 } else { k }).copied().unwrap_or(0);
                    put(
                        x + k,
                        y,
                        if !half {
                            b
                        } else if k % 2 == 0 {
                            b >> 4
                        } else {
                            b & 15
                        },
                    );
                }
                x += n;
                let long = if half { n.div_ceil(2) } else { n };
                i += long + long % 2;
            }
            (n, v) => {
                for k in 0..usize::from(n) {
                    put(
                        x + k,
                        y,
                        if !half {
                            v
                        } else if k % 2 == 0 {
                            v >> 4
                        } else {
                            v & 15
                        },
                    );
                }
                x += usize::from(n);
            }
        }
        if y >= h {
            break;
        }
    }
    made
}

/// What it looks like from far away.
pub fn mean(p: &Points) -> Rgb {
    let Points::Plain { all, .. } = p else { return [128; 3] };
    let n = (all.len() / 4).max(1) as u64;
    let mut sum = [0u64; 3];
    for c in all.as_chunks::<4>().0 {
        (0..3).for_each(|i| sum[i] += u64::from(c[i]));
    }
    sum.map(|s| (s / n) as u8)
}
