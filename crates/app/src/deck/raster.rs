//! What a window cannot draw by itself, made into points: pictures that are cut or turned, colours that go over into one another, patterns,
//! and soft shadows. Nothing here knows of a window, so it can be done beside everything else.

use std::sync::Arc;

use iceoff_slides::{Affine, How, Ink, Step};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

pub type Laid = ((f32, f32), (f32, f32), (bool, bool));

#[derive(Clone)]
pub enum Work {
    Picture {
        file: Arc<Vec<u8>>,
        /// What is left away at each side, as parts of it.
        crop: [f32; 4],
        /// From a square of one by one to where the picture goes.
        to: Affine,
        /// Laid side by side: so large each, so far from the corner, and which are turned over.
        laid: Option<Laid>,
        cover: f32,
    },
    Blend {
        stops: Vec<(f32, Ink)>,
        how: How,
        /// From the shape's own measure to the points here, and how large it is in its own.
        to: Affine,
        size: (f32, f32),
    },
    Pattern {
        name: Arc<str>,
        ink: Ink,
        back: Ink,
        scale: f32,
    },
    Shadow {
        blur: f32,
        ink: Ink,
    },
}

/// Red, green, blue and cover, point by point.
pub struct Points {
    pub wide: u32,
    pub high: u32,
    pub all: Vec<u8>,
}

pub fn path(steps: &[Step]) -> Option<Path> {
    let mut p = PathBuilder::new();
    let mut open = false;
    for s in steps {
        match *s {
            Step::Go(x, y) => {
                p.move_to(x, y);
                open = true;
            }
            Step::Line(x, y) if open => p.line_to(x, y),
            Step::Curve([a, b, c, d, e, f]) if open => p.cubic_to(a, b, c, d, e, f),
            Step::Close if open => p.close(),
            _ => {}
        }
    }
    p.finish()
}

fn affine(a: Affine) -> Transform {
    let [a, b, c, d, e, f] = a.0;
    Transform::from_row(a, b, c, d, e, f)
}

fn colour(i: Ink) -> tiny_skia::Color {
    let one = |v: f32| v.clamp(0., 1.);
    tiny_skia::Color::from_rgba(one(i.r), one(i.g), one(i.b), one(i.a)).unwrap_or(tiny_skia::Color::TRANSPARENT)
}

/// The colour at a place between the first stop and the last.
pub fn at(stops: &[(f32, Ink)], t: f32) -> Ink {
    let after = stops.partition_point(|s| s.0 < t);
    match (after.checked_sub(1).map(|i| stops[i]), stops.get(after)) {
        (Some(a), Some(b)) => a.1.to(b.1, (t - a.0) / (b.0 - a.0).max(1e-6)),
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        (None, None) => Ink::BLACK,
    }
}

/// Where between its ends a blend is at some place of a shape.
pub fn part(how: How, (w, h): (f32, f32), x: f32, y: f32) -> f32 {
    match how {
        How::Line(deg, bent) => {
            let (mut s, mut c) = deg.to_radians().sin_cos();
            if bent && w > 0. && h > 0. {
                // Goes from corner to corner of the shape, whatever its form.
                (s, c) = (s * w, c * h);
                let n = s.hypot(c).max(1e-6);
                (s, c) = (s / n, c / n);
            }
            let long = (w * c).abs() + (h * s).abs();
            ((x - w / 2.) * c + (y - h / 2.) * s) / long.max(1e-6) + 0.5
        }
        How::Round([l, t, r, b]) => {
            let (cx, cy) = ((l + r) / 2. * w, (t + b) / 2. * h);
            // The last colour is at the corner that is furthest.
            let far = [(0., 0.), (w, 0.), (0., h), (w, h)].iter().map(|p| (p.0 - cx).hypot(p.1 - cy)).fold(0., f32::max);
            (x - cx).hypot(y - cy) / far.max(1e-6)
        }
        How::Square([l, t, r, b]) => {
            let side = |v: f32, long: f32, a: f32, b: f32| {
                let (a, b) = (a * long, b * long);
                if v < a {
                    (a - v) / a.max(1e-6)
                } else if v > b {
                    (v - b) / (long - b).max(1e-6)
                } else {
                    0.
                }
            };
            side(x, w, l, r).max(side(y, h, t, b))
        }
    }
    .clamp(0., 1.)
}

/// Eight rows of eight points, those of the pattern's lines.
fn pattern(name: &str) -> [u8; 8] {
    match name {
        "pct5" => [0x80, 0, 0, 0, 0x08, 0, 0, 0],
        "pct10" => [0x80, 0, 0x08, 0, 0x80, 0, 0x08, 0],
        "pct20" => [0x88, 0, 0x22, 0, 0x88, 0, 0x22, 0],
        "pct25" => [0x88, 0x22, 0x88, 0x22, 0x88, 0x22, 0x88, 0x22],
        "pct30" => [0xaa, 0x44, 0xaa, 0x11, 0xaa, 0x44, 0xaa, 0x11],
        "pct40" => [0xaa, 0x55, 0xaa, 0x51, 0xaa, 0x55, 0xaa, 0x15],
        "pct50" | "smCheck" => [0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55],
        "pct60" | "pct70" => [0xee, 0x55, 0xbb, 0x55, 0xee, 0x55, 0xbb, 0x55],
        "pct75" | "pct80" => [0x77, 0xdd, 0x77, 0xdd, 0x77, 0xdd, 0x77, 0xdd],
        "pct90" => [0x7f, 0xff, 0xf7, 0xff, 0x7f, 0xff, 0xf7, 0xff],
        "horz" | "narHorz" => [0xff, 0, 0xff, 0, 0xff, 0, 0xff, 0],
        "ltHorz" => [0xff, 0, 0, 0, 0xff, 0, 0, 0],
        "dkHorz" => [0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0],
        "vert" | "narVert" => [0xaa; 8],
        "ltVert" => [0x88; 8],
        "dkVert" => [0xcc; 8],
        "ltDnDiag" | "dnDiag" => [0x88, 0x44, 0x22, 0x11, 0x88, 0x44, 0x22, 0x11],
        "ltUpDiag" | "upDiag" => [0x11, 0x22, 0x44, 0x88, 0x11, 0x22, 0x44, 0x88],
        "dkDnDiag" => [0xcc, 0x66, 0x33, 0x99, 0xcc, 0x66, 0x33, 0x99],
        "dkUpDiag" => [0x33, 0x66, 0xcc, 0x99, 0x33, 0x66, 0xcc, 0x99],
        "wdDnDiag" => [0xc1, 0xe0, 0x70, 0x38, 0x1c, 0x0e, 0x07, 0x83],
        "wdUpDiag" => [0x83, 0x07, 0x0e, 0x1c, 0x38, 0x70, 0xe0, 0xc1],
        "smGrid" => [0xff, 0x88, 0x88, 0x88, 0xff, 0x88, 0x88, 0x88],
        "lgGrid" | "cross" => [0xff, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
        "lgCheck" => [0xf0, 0xf0, 0xf0, 0xf0, 0x0f, 0x0f, 0x0f, 0x0f],
        "diagCross" | "openDmnd" | "trellis" => [0x81, 0x42, 0x24, 0x18, 0x18, 0x24, 0x42, 0x81],
        "solidDmnd" => [0x10, 0x38, 0x7c, 0xfe, 0x7c, 0x38, 0x10, 0],
        "dashHorz" => [0xf0, 0, 0, 0, 0x0f, 0, 0, 0],
        "dashVert" => [0x80, 0x80, 0x80, 0x80, 0x08, 0x08, 0x08, 0x08],
        "wave" | "zigZag" => [0x81, 0x42, 0x24, 0x18, 0x81, 0x42, 0x24, 0x18],
        "horzBrick" => [0xff, 0x80, 0x80, 0x80, 0xff, 0x08, 0x08, 0x08],
        "dotGrid" => [0xaa, 0, 0x80, 0, 0x80, 0, 0x80, 0],
        _ => [0x88, 0x44, 0x22, 0x11, 0x88, 0x44, 0x22, 0x11],
    }
}

fn soft(cover: &mut [u8], wide: usize, high: usize, blur: f32) {
    // Three times the mean of some neighbours comes near to a real lens.
    let r = ((blur / 2.) * 0.94).round() as usize;
    if r == 0 || wide == 0 || high == 0 {
        return;
    }
    let mut line = vec![0u8; wide.max(high)];
    let n = (2 * r + 1) as u32;
    let mut one = |get: &dyn Fn(usize) -> usize, long: usize, cover: &mut [u8]| {
        let mut sum: u32 = (0..=r.min(long - 1)).map(|i| u32::from(cover[get(i)])).sum();
        for (i, to) in line.iter_mut().enumerate().take(long) {
            *to = (sum / n) as u8;
            if i + r + 1 < long {
                sum += u32::from(cover[get(i + r + 1)]);
            }
            if i >= r {
                sum -= u32::from(cover[get(i - r)]);
            }
        }
        for (i, v) in line.iter().enumerate().take(long) {
            cover[get(i)] = *v;
        }
    };
    for _ in 0..3 {
        for y in 0..high {
            one(&|i| y * wide + i, wide, cover);
        }
        for x in 0..wide {
            one(&|i| i * wide + x, high, cover);
        }
    }
}

fn mask(steps: Option<&[Step]>, wide: u32, high: u32) -> Option<Mask> {
    let p = path(steps?)?;
    let mut m = Mask::new(wide, high)?;
    m.fill_path(&p, FillRule::Winding, true, Transform::identity());
    Some(m)
}

/// Where nothing is seen there is still a colour, which shows at the edge as soon as somebody makes the points larger: that of its neighbour.
fn bleed(all: &mut [u8], wide: usize) {
    let n = all.len() / 4;
    for i in 0..n {
        if all[i * 4 + 3] != 0 {
            continue;
        }
        let near = [(i % wide > 0).then(|| i - 1), (i % wide + 1 < wide).then_some(i + 1), i.checked_sub(wide), Some(i + wide).filter(|k| *k < n)];
        if let Some(k) = near.into_iter().flatten().find(|k| all[k * 4 + 3] != 0) {
            all.copy_within(k * 4..k * 4 + 3, i * 4);
        }
    }
}

/// Makes the points: `steps` is the shape they are seen in, or none for all of it.
pub fn make((wide, high): (u32, u32), steps: Option<&[Step]>, work: &Work) -> Option<Points> {
    let mut map = Pixmap::new(wide.clamp(1, 8192), high.clamp(1, 8192))?;
    let (w, h) = (map.width(), map.height());
    let seen = mask(steps, w, h);
    if steps.is_some() && seen.is_none() {
        return None;
    }
    match work {
        Work::Picture { file, crop, to, laid, cover } => {
            let [l, t, r, b] = *crop;
            let whole = if iceoff_meta::is_drawing(file) && laid.is_none() {
                // Lines are drawn as large as they are seen.
                let [ax, ay, bx, by, ..] = to.0;
                let long = |seen: f32, part: f32| (seen / part.max(0.02)).ceil().clamp(1., 6000.) as u32;
                crate::vector::points(file, long(ax.hypot(ay), 1. - l - r), long(bx.hypot(by), 1. - t - b))?
            } else {
                crate::clip::points_of(file)?
            };
            let (pw, ph) = (whole.width() as f32, whole.height() as f32);
            let (cw, ch) = ((pw * (1. - l - r)).max(1.), (ph * (1. - t - b)).max(1.));
            // First as many points as will be seen, so that nothing glitters.
            let [ax, ay, bx, by, ..] = to.0;
            let part = laid.map_or(1., |l| l.0.0 / ax.hypot(ay).max(1.));
            let (dw, dh) = (ax.hypot(ay) * part, bx.hypot(by) * laid.map_or(1., |l| l.0.1 / bx.hypot(by).max(1.)));
            let less = (cw / dw.max(1.)).min(ch / dh.max(1.));
            let whole = if less > 1.6 {
                let (nw, nh) = ((pw / less * 1.25).round().max(1.) as u32, (ph / less * 1.25).round().max(1.) as u32);
                image::imageops::thumbnail(&whole, nw, nh)
            } else {
                whole
            };
            let (pw, ph) = (whole.width() as f32, whole.height() as f32);
            let (cw, ch) = ((pw * (1. - l - r)).max(1.), (ph * (1. - t - b)).max(1.));
            let mut from = Pixmap::new(whole.width(), whole.height())?;
            for (p, q) in from.pixels_mut().iter_mut().zip(whole.pixels()) {
                let [r, g, b, a] = q.0;
                *p = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
            }
            let how = PixmapPaint { opacity: *cover, quality: tiny_skia::FilterQuality::Bilinear, ..PixmapPaint::default() };
            if let Some(((lw, lh), (ox, oy), (fx, fy))) = laid {
                let (lw, lh) = (lw.max(2.), lh.max(2.));
                let (nx, ny) = ((w as f32 / lw).ceil() as i32 + 1, (h as f32 / lh).ceil() as i32 + 1);
                let first = (-(ox / lw).ceil() as i32 - 1, -(oy / lh).ceil() as i32 - 1);
                for j in first.1..(first.1 + ny + 2).min(first.1 + 400) {
                    for i in first.0..(first.0 + nx + 2).min(first.0 + 400) {
                        let (tx, ty) = (fx & (i.rem_euclid(2) == 1), fy & (j.rem_euclid(2) == 1));
                        let one = Transform::from_row(
                            lw / pw * if tx { -1. } else { 1. },
                            0.,
                            0.,
                            lh / ph * if ty { -1. } else { 1. },
                            ox + lw * (i + i32::from(tx)) as f32,
                            oy + lh * (j + i32::from(ty)) as f32,
                        );
                        map.draw_pixmap(0, 0, from.as_ref(), &how, one, seen.as_ref());
                    }
                }
            } else {
                // The part that is left, onto the square, and with it to its place.
                let all = Affine::moved(-l * pw, -t * ph).then(Affine::scaled(1. / cw, 1. / ch)).then(*to);
                let part = path(&[
                    Step::Go(to.at(0., 0.).0, to.at(0., 0.).1),
                    Step::Line(to.at(1., 0.).0, to.at(1., 0.).1),
                    Step::Line(to.at(1., 1.).0, to.at(1., 1.).1),
                    Step::Line(to.at(0., 1.).0, to.at(0., 1.).1),
                    Step::Close,
                ])?;
                let mut own = Mask::new(w, h)?;
                own.fill_path(&part, FillRule::Winding, !to.is_straight(), Transform::identity());
                if let Some(s) = &seen {
                    for (a, b) in own.data_mut().iter_mut().zip(s.data()) {
                        *a = ((u16::from(*a) * u16::from(*b) + 127) / 255) as u8;
                    }
                }
                map.draw_pixmap(0, 0, from.as_ref(), &how, affine(all), Some(&own));
            }
        }
        Work::Blend { stops, how, to, size } => {
            let back = to.back();
            // The same colour stands at many places.
            let table: Vec<PremultipliedColorU8> = (0..=1023).map(|i| colour(at(stops, i as f32 / 1023.)).premultiply().to_color_u8()).collect();
            for (i, p) in map.pixels_mut().iter_mut().enumerate() {
                let (x, y) = back.at((i as u32 % w) as f32 + 0.5, (i as u32 / w) as f32 + 0.5);
                *p = table[(part(*how, *size, x, y) * 1023.) as usize];
            }
            if let Some(s) = &seen {
                map.apply_mask(s);
            }
        }
        Work::Pattern { name, ink, back, scale } => {
            let rows = pattern(name);
            let (a, b) = (colour(*ink).premultiply().to_color_u8(), colour(*back).premultiply().to_color_u8());
            for (i, p) in map.pixels_mut().iter_mut().enumerate() {
                let (x, y) = (((i as u32 % w) as f32 / scale) as usize % 8, ((i as u32 / w) as f32 / scale) as usize % 8);
                *p = if rows[y] >> (7 - x) & 1 == 1 { a } else { b };
            }
            if let Some(s) = &seen {
                map.apply_mask(s);
            }
        }
        Work::Shadow { blur, ink } => {
            let mut cover = seen?.data().to_vec();
            soft(&mut cover, w as usize, h as usize, *blur);
            let c = colour(*ink);
            for (p, a) in map.pixels_mut().iter_mut().zip(&cover) {
                let mut one = c;
                one.apply_opacity(f32::from(*a) / 255.);
                *p = one.premultiply().to_color_u8();
            }
        }
    }
    let mut all: Vec<u8> = map
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    bleed(&mut all, w as usize);
    Some(Points { all, high: h, wide: w })
}
