//! First pages, and those between chapters: a title, and beside it what the presentation is about.
//!
//! Nothing on them is a stock picture. The tiles show the icons that the other pages have been given, so two presentations hardly ever begin alike,
//! and every colour is the theme's.

use std::sync::Arc;

use iceoff_slides::{Base, Blend, Body, Colour, Fill, Holder, How, Mod, Page, Place, Slot, Source, Step, Thing};

use crate::hand::{Hand, Paper};
use crate::icons::Icon;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Cover {
    /// Tiles on the right, one of them large.
    Tiles,
    /// The leading colour all over.
    Field,
    /// A band below, with what is to come in it.
    Band,
    /// Nothing but the words.
    Plain,
}

pub const ALL: [Cover; 4] = [Cover::Tiles, Cover::Field, Cover::Band, Cover::Plain];

impl Cover {
    pub fn code(self) -> &'static str {
        match self {
            Self::Tiles => "cover-tiles",
            Self::Field => "cover-field",
            Self::Band => "cover-band",
            Self::Plain => "cover-plain",
        }
    }

    pub fn of(code: &str) -> Option<Self> {
        ALL.into_iter().find(|c| c.code() == code)
    }

    /// Where the title goes and what is said under it, on a page of 960 by 540. A plain one leaves that to its layout.
    fn seats(self) -> Option<[[f32; 4]; 2]> {
        Some(match self {
            Self::Tiles => [[60., 84., 470., 212.], [60., 314., 450., 90.]],
            Self::Field => [[72., 100., 478., 200.], [72., 322., 470., 80.]],
            Self::Band => [[60., 52., 840., 150.], [60., 216., 760., 60.]],
            Self::Plain => return None,
        })
    }
}

/// The corners of a tile, from the left one above clockwise.
fn tile(s: &mut Vec<Step>, [x, y, w, h]: [f32; 4], r: [f32; 4]) {
    let k = 0.4477;
    let (e, d) = (x + w, y + h);
    s.push(Step::Go(x + r[0], y));
    s.push(Step::Line(e - r[1], y));
    s.push(Step::Curve([e - r[1] * k, y, e, y + r[1] * k, e, y + r[1]]));
    s.push(Step::Line(e, d - r[2]));
    s.push(Step::Curve([e, d - r[2] * k, e - r[2] * k, d, e - r[2], d]));
    s.push(Step::Line(x + r[3], d));
    s.push(Step::Curve([x + r[3] * k, d, x, d - r[3] * k, x, d - r[3]]));
    s.push(Step::Line(x, y + r[0]));
    s.push(Step::Curve([x, y + r[0] * k, x + r[0] * k, y, x + r[0], y]));
    s.push(Step::Close);
}

fn tiles(h: &mut Hand, hints: &[&'static Icon], seed: usize) {
    let (w, high) = h.paper.size;
    let u = h.u;
    let (edge, gap) = (28. * u, 10. * u);
    let side = (high - edge * 2. - gap * 3.) / 4.;
    let left = w - edge - side * 3. - gap * 2.;
    let at = |c: usize, r: usize| (left + c as f32 * (side + gap), edge + r as f32 * (side + gap));
    let big = [(1, 0), (0, 1), (1, 1)][seed % 3];
    let (r, full, half) = (16. * u, side - 16. * u, side / 2.);
    // The large one: what it is all about.
    let (x, y) = at(big.0, big.1);
    let two = side * 2. + gap;
    let mut s = vec![];
    let corner = [[r, full, r, r], [full, r, r, r], [r, r, r, full]][seed % 3];
    tile(&mut s, [x, y, two, two], corner);
    h.drawn("m", h.lit(0), &s);
    if let Some(icon) = hints.first() {
        let on = h.over(&h.accent(0));
        let i = two * 0.56;
        h.icon("m", icon, &on, &on.clone().with(Mod::Alpha, 0.26), [x + (two - i) / 2., y + (two - i) / 2., i, i]);
    }
    let deep = h.accent(0).with(Mod::LumMod, 0.62);
    let word = h.word(0);
    // Form, colour, and whether an icon goes on it.
    let forms: [([f32; 4], Fill, bool); 8] = [
        ([r; 4], Fill::Solid(h.tint(0)), true),
        ([r, r, full, r], Fill::Solid(h.accent(1)), false),
        ([half; 4], Fill::Solid(h.faded(0, 0.28)), false),
        ([full, r, full, r], Fill::Solid(deep), false),
        ([r; 4], Fill::Solid(h.tint(0)), true),
        ([half, half, r, r], Fill::Solid(h.faded(0, 0.4)), false),
        ([half; 4], Fill::Solid(h.accent(2)), false),
        ([r; 4], Fill::Solid(h.tint(0)), true),
    ];
    let mut next = 1;
    let cells = (0..4).flat_map(|r| (0..3).map(move |c| (c, r))).filter(|(c, r)| !((big.0..big.0 + 2).contains(c) && (big.1..big.1 + 2).contains(r)));
    for (i, (column, row)) in cells.enumerate() {
        let (corners, fill, wants) = &forms[(i + seed) % forms.len()];
        let (x, y) = at(column, row);
        let mut s = vec![];
        // As long as there is nothing to be shown on it, it is one of the others.
        let is_bare = *wants && hints.len() <= next;
        tile(&mut s, [x, y, side, side], if is_bare { [[half; 4], [r, full, r, full], [r, r, half, half]][i % 3] } else { *corners });
        h.drawn(&format!("t{i}"), if is_bare { Fill::Solid(h.faded(0, 0.14)) } else { fill.clone() }, &s);
        if *wants && let Some(icon) = hints.get(next) {
            next += 1;
            let k = side * 0.54;
            h.icon(&format!("t{i}"), icon, &word, &h.faded(0, 0.24), [x + (side - k) / 2., y + (side - k) / 2., k, k]);
        }
    }
}

/// The leading colour for a large ground, and what is read on it. On dark pages it is a deep one, so that it does not dazzle.
fn ground(h: &Hand) -> (Fill, Colour) {
    if !h.is_dark() {
        return (h.lit(0), h.over(&h.accent(0)));
    }
    let deep = |k: f32| h.accent(0).with(Mod::LumMod, k);
    let stops = vec![(0., deep(0.62)), (1., deep(0.4))];
    (Fill::Blend(Arc::new(Blend { how: How::Line(50., false), stops, turns: true })), h.over(&deep(0.5)))
}

fn field(h: &mut Hand, hints: &[&'static Icon], seed: usize) {
    let (w, high) = h.paper.size;
    let u = h.u;
    let (fill, on) = ground(h);
    h.put("g", iceoff_slides::Shape { fill, ..Default::default() }, [0., 0., w, high]);
    let pale = |a: f32| on.clone().with(Mod::Alpha, a);
    // Two large leaves that reach over the edge would be cut there; these stay within it.
    let side = high * 0.5;
    let r = side - 2. * u;
    let forms = [[r, 0., r, 0.], [0., r, 0., r]];
    for (i, (c, k)) in [((0, 0), 0.05), ((1, 0), 0.1), ((0, 1), 0.1), ((1, 1), 0.05)].into_iter().enumerate() {
        let mut s = vec![];
        let at = [w - side * (2 - c.0) as f32, side * c.1 as f32, side, side];
        tile(&mut s, at, forms[(i + usize::from(i > 1) + seed) % 2]);
        h.drawn(&format!("l{i}"), Fill::Solid(pale(k)), &s);
    }
    if let Some(icon) = hints.first() {
        let i = high * 0.4;
        h.icon("m", icon, &pale(0.92), &pale(0.2), [w - side - i / 2., (high - i) / 2., i, i]);
    }
    h.panel("r", Fill::Solid(pale(0.9)), 2. * u, [72. * u, 306. * u, 44. * u, 4. * u]);
}

fn band(h: &mut Hand, hints: &[&'static Icon]) {
    let (w, high) = h.paper.size;
    let u = h.u;
    let top = high * 0.6;
    let (fill, on) = ground(h);
    h.put("g", iceoff_slides::Shape { fill, ..Default::default() }, [0., top, w, high - top]);
    let n = hints.len().min(5);
    let side = 92. * u;
    let y = top + (high - top - side) / 2.;
    for (i, icon) in hints.iter().take(5).enumerate() {
        let x = 60. * u + i as f32 * ((w - 120. * u - side) / 4.);
        h.panel(&format!("p{i}"), Fill::Solid(on.clone().with(Mod::Alpha, 0.13)), 18. * u, [x, y, side, side]);
        let k = side * 0.56;
        h.icon(&format!("p{i}"), icon, &on, &on.clone().with(Mod::Alpha, 0.26), [x + (side - k) / 2., y + (side - k) / 2., k, k]);
    }
    if n < 5 {
        // What has no icon yet is only a line.
        let from = 60. * u + n as f32 * ((w - 120. * u - side) / 4.);
        h.panel("q", Fill::Solid(on.with(Mod::Alpha, 0.3)), 1.5 * u, [from, y + side / 2. - 1.5 * u, w - 60. * u - from, 3. * u]);
    }
}

const SIZES: [f32; 9] = [60., 54., 50., 46., 42., 38., 34., 30., 26.];

/// The size a title was given with the drawing, which is said by the name of its first piece.
fn given(page: &Page) -> Option<f32> {
    page.things
        .iter()
        .filter(|t| crate::is_drawn(t))
        .find_map(|t| t.name.split(':').nth(2)?.strip_prefix('z')?.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok())
}

/// Draws a page that has a title and little else. `places` are those of its layout.
///
/// The words stay in their places, and only the places go elsewhere, unless somebody has moved them or given them another size or colour.
pub fn cover(page: &mut Page, way: Cover, chosen: bool, paper: &Paper, hints: &[&'static Icon], places: &[Thing]) {
    let was = page.things.iter().find_map(|t| Cover::of(crate::how(t)?)).unwrap_or(Cover::Plain);
    let old = given(page);
    let (kx, ky) = (paper.size.0 / 960., paper.size.1 / 540.);
    let seat = |way: Cover, i: usize| way.seats().map(|s| Place::new(s[i][0] * kx, s[i][1] * ky, s[i][2] * kx, s[i][3] * ky));
    let first = |p: &Page| p.title().and_then(|t| t.chars().next()).map_or(0, |c| c as usize);
    let source = Body::default();
    let mut h = Hand::new(paper, &source);
    let seed = first(page);
    match way {
        Cover::Tiles => tiles(&mut h, hints, seed),
        Cover::Field => field(&mut h, hints, seed),
        Cover::Band => band(&mut h, hints),
        Cover::Plain => {}
    }
    let on = ground(&h).1;
    let mut made = std::mem::take(&mut h.made);
    let mut size = None;
    for t in &mut page.things {
        let Some(role) = t.holder.map(|h: Holder| h.role) else { continue };
        let i = if role.is_title() {
            0
        } else if role == iceoff_slides::Role::Subtitle {
            1
        } else {
            continue;
        };
        let own = places.iter().find(|p| p.holder.is_some_and(|h| h.role == role)).map(|p| p.at);
        let is_put = t.follows || Some(t.at) == seat(was, i) || Some(t.at) == own;
        let t = Arc::make_mut(t);
        if is_put {
            match seat(way, i) {
                Some(at) => (t.at, t.follows) = (at, false),
                None => (t.at, t.follows) = (own.unwrap_or(t.at), own.is_some()),
            }
        }
        let at = t.at;
        let Some(b) = t.body_mut() else { continue };
        let light = |ink: &Option<Fill>| matches!(ink, Some(Fill::Solid(c)) if matches!(c.base, Base::Slot(Slot::Ground | Slot::Text)));
        let dress = |s: Option<f32>, b: &mut Body| {
            for p in &mut b.paras {
                let p = Arc::make_mut(p);
                let one = |l: &mut Arc<iceoff_slides::Look>| {
                    let mut n = (**l).clone();
                    if i == 0 && (n.size.is_none() || n.size == old) {
                        n.size = s;
                    }
                    if n.ink.is_none() || was == Cover::Field && light(&n.ink) {
                        n.ink = (way == Cover::Field).then(|| Fill::Solid(if i == 0 { on.clone() } else { on.clone().with(Mod::Alpha, 0.82) }));
                    }
                    if n != **l {
                        *l = Arc::new(n);
                    }
                };
                p.runs.iter_mut().for_each(|r| one(&mut r.look));
                one(&mut p.end);
            }
        };
        if i == 0 && way != Cover::Plain {
            let fits = |s: f32| {
                let mut b = b.clone();
                let one = |b: &mut Body| dress(Some(s * h.u), b);
                one(&mut b);
                let words: Vec<String> = b.text().split_whitespace().filter(|w| w.is_ascii()).map(str::to_owned).collect();
                let whole = words.iter().all(|w| w.chars().count() as f32 * s * h.u * 0.62 < at.w);
                whole && paper.ruler.measure(&b, at.w).1 <= at.h && (way != Cover::Tiles || s <= 54.)
            };
            let found = SIZES.into_iter().find(|s| fits(*s));
            size = Some((found.unwrap_or(24.) * h.u).round());
        }
        dress(size, b);
    }
    if let Some(t) = made.first_mut() {
        // It is the lowest, and says how large the title is.
        t.name = format!("z{}{}", size.unwrap_or(0.), t.name.trim_end_matches(|c: char| c.is_ascii_digit())).into();
    }
    crate::lay(page, made, way.code(), chosen, true);
    page.source = Some(Arc::new(Source { body: Body::default(), chosen, how: way.code().into() }));
}
