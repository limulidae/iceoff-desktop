//! Where everything on a page is in the window, what the mouse is over, and what lines up with what.

use std::rc::Rc;
use std::sync::Arc;

use gpui::Window;
use iceoff_slides::{Affine, Body, Fill, Page, Place, Shade, Step, Thing, What, far, inside};

use super::paint::{Brush, span};
use super::text::Text;

/// Words on a page: in which thing, by the numbers of the groups it is in and its own, and in which cell of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub path: Vec<u32>,
    pub cell: Option<(usize, usize)>,
}

/// Something with where it is: in what it lies in, and from there to the window.
pub struct Seen<'a> {
    pub thing: &'a Thing,
    pub at: Place,
    pub to: Affine,
}

impl Seen<'_> {
    /// From its own corner to the window.
    pub fn own(&self) -> Affine {
        self.at.affine().then(self.to)
    }
}

pub fn find<'a>(page: &'a Page, path: &[u32], to: Affine) -> Option<Seen<'a>> {
    let (first, rest) = path.split_first()?;
    let thing = &**page.thing(*first)?;
    let mut seen = Seen { at: thing.at, thing, to };
    for id in rest {
        let What::Group(all, inner) = &seen.thing.what else { return None };
        let thing = all.iter().find(|t| t.id == *id)?;
        seen = Seen { at: seen.at.in_group(*inner, thing.at), thing, to: seen.own() };
    }
    Some(seen)
}

/// Words that are set, and the way from their own places to the window.
pub struct Wording<'a> {
    pub body: &'a Body,
    pub text: Rc<Text>,
    pub by: Affine,
}

/// The room a shape leaves for words: left, top, width, height.
pub fn room(t: &Thing, at: Place) -> [f32; 4] {
    match &t.what {
        What::Shape(s) => {
            let [l, u, r, d] = s.form.draw(at.w, at.h).words;
            [l, u, r - l, d - u]
        }
        _ => [0., 0., at.w, at.h],
    }
}

pub fn wording<'a>(brush: &Brush, page: &'a Page, target: &Target, to: Affine, window: &Window) -> Option<Wording<'a>> {
    let seen = find(page, &target.path, to)?;
    match (&seen.thing.what, target.cell) {
        (What::Shape(s), None) => {
            let body = s.body.as_ref()?;
            let text = brush.set(body, room(seen.thing, seen.at), None, window);
            let by = brush.to_words(&text, body, seen.at, seen.to);
            Some(Wording { body, by, text })
        }
        (What::Table(t), Some((i, k))) => {
            let body = &t.rows.get(i)?.cells.get(k)?.body;
            let (x, y) = brush.grid(t, window);
            let [l, u, w, h] = span(t, &x, &y, (i, k));
            let text = brush.cell(t, i, k, w, Some(h), window);
            let by = brush.to_words(&text, body, Place::new(l, u, w, h), seen.own());
            Some(Wording { body, by, text })
        }
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub target: Target,
    /// On an empty part of a box for words, through which one sees what is behind it.
    pub empty: bool,
    /// On words, or where some may be written.
    pub words: bool,
}

/// What is on top where the mouse is. `slack` is how near is near enough.
pub fn hit(brush: &Brush, page: &Page, to: Affine, (x, y): (f32, f32), window: &Window) -> Option<Hit> {
    let mut faint = None;
    // What is drawn on a first page is its ground: another one is chosen below it.
    let is_cover = page.source.as_ref().is_some_and(|s| iceoff_sketch::Cover::of(&s.how).is_some());
    let all = page.things.iter().rev().filter(|t| !is_cover || !iceoff_sketch::is_drawn(t)).map(|t| Seen { at: t.at, thing: t, to });
    for s in all {
        match over(brush, &s, (x, y), window) {
            Some((h, true)) => return Some(h),
            Some((h, false)) => faint = faint.or(Some(h)),
            None => {}
        }
    }
    faint
}

const SLACK: f32 = 5.;

/// With it, whether it is there for all to see: an empty part of a box without a ground gives way to what is behind it.
fn over(brush: &Brush, s: &Seen, (x, y): (f32, f32), window: &Window) -> Option<(Hit, bool)> {
    let t = s.thing;
    if t.hidden {
        return None;
    }
    let own = s.own();
    let k = own.size().max(1e-4);
    let (px, py) = own.back().at(x, y);
    let slack = SLACK / k;
    let (w, h) = (s.at.w, s.at.h);
    let is_near = px > -slack && py > -slack && px < w + slack && py < h + slack;
    let is_deep = px > slack && py > slack && px < w - slack && py < h - slack;
    let me = |words: bool, cell: Option<(usize, usize)>| Hit { empty: false, target: Target { cell, path: vec![t.id] }, words };
    match &t.what {
        What::Shape(shape) => {
            let drawn = shape.form.draw(w, h);
            let steps = |bare: bool| drawn.parts.iter().filter(move |p| if bare { !p.bare } else { p.shade != Shade::None });
            let is_filled = shape.fill != Fill::None && !shape.form.is_line();
            let on_line = shape.line.is_seen() && steps(true).any(|p| far(&p.steps, px, py) < slack + shape.line.wide / 2.);
            let on_words = || {
                let Some(b) = shape.body.as_ref().filter(|b| !b.is_empty()) else { return false };
                let text = brush.set(b, room(t, s.at), None, window);
                let (x, y) = brush.to_words(&text, b, s.at, s.to).back().at(x, y);
                text.rows.iter().any(|r| x > r.left - slack && x < r.left + r.width + slack && y > r.top && y < r.top + r.high)
            };
            let is_place = shape.is_text || t.holder.is_some() || shape.body.as_ref().is_some_and(|b| !b.is_empty());
            if is_near && on_words() {
                return Some((me(true, None), true));
            }
            if is_filled && steps(false).any(|p| inside(&p.steps, px, py)) || on_line {
                return Some((me(false, None), true));
            }
            // Where words belong, but none are.
            (!is_filled && is_place && is_near).then(|| (Hit { empty: is_deep, ..me(is_deep, None) }, t.is_waiting()))
        }
        What::Group(all, inner) => {
            let mut faint = None;
            for c in all.iter().rev() {
                let c = Seen { at: s.at.in_group(*inner, c.at), thing: c, to: own };
                let Some((mut h, sure)) = over(brush, &c, (x, y), window) else { continue };
                h.target.path.insert(0, t.id);
                if sure {
                    return Some((h, true));
                }
                faint = faint.or(Some(h));
            }
            faint.map(|h| (h, false))
        }
        What::Table(table) => {
            let (xs, ys) = brush.grid(table, window);
            let (w, h) = (*xs.last()?, *ys.last()?);
            if px < -slack || py < -slack || px > w + slack || py > h + slack {
                return None;
            }
            if px < slack || py < slack || px > w - slack || py > h - slack {
                return Some((me(false, None), true));
            }
            let nth = |all: &[f32], v: f32| all.iter().rposition(|a| *a <= v).unwrap_or(0).min(all.len().saturating_sub(2));
            Some((me(true, Some(table.seen(nth(&ys, py), nth(&xs, px)))), true))
        }
        _ => is_near.then(|| (me(false, None), true)),
    }
}

/// What something covers of its page: of a box in which there are only words, about as much as they do.
pub fn covered(t: &Thing) -> [f32; 4] {
    let all = t.at.around();
    let What::Shape(s) = &t.what else { return all };
    let Some(b) = s.body.as_ref().filter(|b| s.fill == Fill::None && !s.line.is_seen() && !b.is_empty() && t.at.turn == 0.) else { return all };
    let [x, y, w, h] = room(t, t.at);
    let (mut wide, mut high, mut align) = (0_f32, 0., iceoff_slides::Align::Left);
    for p in &b.paras {
        let size = b.look_of(p, &p.look_at(0)).size.unwrap_or(18.);
        let own: f32 = p.text.chars().map(|c| if crate::look::is_wide(c) { size } else { size * 0.54 }).sum::<f32>() + size;
        wide = wide.max(own.min(w));
        high += (own / w.max(size)).ceil() * size * 1.3 + size * 0.3;
        align = b.set_of(p).align.unwrap_or_default();
    }
    let part = |free: f32, k: f32| free.max(0.) * k;
    let left = part(
        w - wide,
        match align {
            iceoff_slides::Align::Middle => 0.5,
            iceoff_slides::Align::Right => 1.,
            _ => 0.,
        },
    );
    let top = part(
        h - high,
        match b.room.anchor {
            iceoff_slides::Anchor::Top => 0.,
            iceoff_slides::Anchor::Middle => 0.5,
            iceoff_slides::Anchor::Bottom => 1.,
        },
    );
    [t.at.x + x + left, t.at.y + y + top, wide, high]
}

/// Where a box of a size covers least of what is there, and how much of it. 0 is nothing.
pub fn free((pw, ph): (f32, f32), (w, h): (f32, f32), taken: &[[f32; 4]]) -> (f32, f32, f32) {
    let gap = pw / 60.;
    let edge = pw / 24.;
    // In the middle, in line with something, beside something, or anywhere.
    let along = |full: f32, own: f32, n: f32, of: &dyn Fn(&[f32; 4]) -> (f32, f32)| {
        let most = full - own - edge;
        let lined = taken.iter().flat_map(|t| {
            let (a, l) = of(t);
            [a, a + l - own, a + (l - own) / 2., a + l + gap, a - own - gap]
        });
        let near = [((full - own) / 2., 0.)].into_iter().chain(lined.map(|v| (v, 0.4)));
        let all: Vec<(f32, f32)> =
            near.chain((0..=n as usize).map(|i| (full * i as f32 / n, 1.))).filter(|(v, _)| *v >= edge && *v <= most).collect();
        if all.is_empty() { vec![((full - own) / 2., 0.)] } else { all }
    };
    let (xs, ys) = (along(pw, w, 40., &|t| (t[0], t[2])), along(ph, h, 24., &|t| (t[1], t[3])));
    let mut best = (0., 0., f32::MAX, f32::MAX);
    for (x, dx) in &xs {
        for (y, dy) in &ys {
            let over = |t: &[f32; 4]| {
                let l = (x + w + gap * 0.9).min(t[0] + t[2]) - (x - gap * 0.9).max(t[0]);
                let u = (y + h + gap * 0.9).min(t[1] + t[3]) - (y - gap * 0.9).max(t[1]);
                l.max(0.) * u.max(0.)
            };
            let cost: f32 = taken.iter().map(over).sum();
            let far = ((x + w / 2. - pw / 2.) / pw).hypot((y + h / 2. - ph / 2.) / ph) + (dx + dy) * 0.015;
            if cost < best.2 - 0.5 || cost < best.2 + 0.5 && far < best.3 {
                best = (*x, *y, cost, far);
            }
        }
    }
    (best.0, best.1, best.2)
}

/// A line that shows what stands in one line with what is moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub upright: bool,
    pub at: f32,
    pub from: f32,
    pub to: f32,
}

/// Where something could stand in a line with others: from side to side, or from top to bottom.
fn lines([l, t, w, h]: [f32; 4], upright: bool) -> ([f32; 3], (f32, f32)) {
    if upright { ([l, l + w / 2., l + w], (t, t + h)) } else { ([t, t + h / 2., t + h], (l, l + w)) }
}

/// How far to go to be in one line with others, and the lines that show it. `which` says which sides of it may look for a line: the first,
/// the middle and the last, for each direction.
pub fn snap(me: [f32; 4], others: &[[f32; 4]], which: [[bool; 3]; 2], slack: f32) -> ((f32, f32), Vec<Guide>) {
    let mut guides = vec![];
    let mut by = [0.; 2];
    for (d, upright) in [true, false].into_iter().enumerate() {
        let (mine, _) = lines(me, upright);
        let mut best: Option<f32> = None;
        for o in others {
            for a in lines(*o, upright).0 {
                for (m, _) in mine.iter().zip(which[d]).filter(|m| m.1) {
                    let far = a - m;
                    if far.abs() <= slack && best.is_none_or(|b| far.abs() < b.abs()) {
                        best = Some(far);
                    }
                }
            }
        }
        by[d] = best.unwrap_or(0.);
    }
    let me = [me[0] + by[0], me[1] + by[1], me[2], me[3]];
    for (d, upright) in [true, false].into_iter().enumerate() {
        let (mine, own) = lines(me, upright);
        for (m, _) in mine.iter().zip(which[d]).filter(|m| m.1) {
            let same = others.iter().filter(|o| lines(**o, upright).0.iter().any(|a| (a - m).abs() < 0.05));
            let reach = same.map(|o| lines(*o, upright).1).fold(None, |r: Option<(f32, f32)>, o| {
                let r = r.unwrap_or(own);
                Some((r.0.min(o.0), r.1.max(o.1)))
            });
            if let Some((from, to)) = reach {
                guides.push(Guide { at: *m, from, to, upright });
            }
        }
    }
    ((by[0], by[1]), guides)
}

/// The box around several things on the page.
pub fn around<'a>(all: impl Iterator<Item = &'a Arc<Thing>>) -> Option<[f32; 4]> {
    let edges = all.map(|t| t.at.around()).map(|[x, y, w, h]| [x, y, x + w, y + h]);
    let all = edges.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    Some([all[0], all[1], all[2] - all[0], all[3] - all[1]])
}

pub fn frame(w: f32, h: f32) -> Vec<Step> {
    let mut p = iceoff_slides::Pen::default();
    p.rect(0., 0., w, h);
    p.steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_moved_finds_its_line() {
        let page = [0., 0., 960., 540.];
        let ((x, y), guides) = snap([398., 100., 160., 50.], &[page], [[true; 3]; 2], 4.);
        assert_eq!((x, y), (2., 0.), "its middle goes to the middle of the page");
        assert_eq!(guides, [Guide { at: 480., from: 0., to: 540., upright: true }]);
        let ((x, _), guides) = snap([103., 300., 50., 50.], &[page, [100., 40., 200., 100.]], [[true; 3]; 2], 4.);
        assert_eq!((x, guides[0]), (-3., Guide { at: 100., from: 40., to: 350., upright: true }));
        assert_eq!(snap([20., 20., 10., 10.], &[page], [[true; 3]; 2], 4.), ((0., 0.), vec![]));
    }

    #[test]
    fn words_cover_the_place_where_they_stand() {
        let body = Body::new(
            vec![iceoff_slides::Para::with("四個字吧", iceoff_slides::Look { size: Some(20.), ..Default::default() })],
            Default::default(),
            Default::default(),
        );
        let t = Thing::new(1, Place::new(80., 150., 800., 130.), What::Shape(iceoff_slides::Shape { body: Some(body), ..Default::default() }));
        let [x, y, w, h] = covered(&t);
        assert!((80. ..100.).contains(&x) && (150. ..200.).contains(&y) && w < 200. && h < 60., "{x} {y} {w} {h}");
    }

    #[test]
    fn new_things_go_where_nothing_is() {
        let page = (960., 540.);
        // An empty page: the middle.
        assert_eq!(free(page, (200., 100.), &[]), (380., 220., 0.));
        let there = [[380., 220., 200., 100.]];
        let (x, y, over) = free(page, (200., 100.), &there);
        assert_eq!(over, 0.);
        // Beside it or over it, and in line with it.
        assert!(x == 380. && (y - 220.).abs() >= 100. || y == 220. && (x - 380.).abs() >= 200., "{x} {y}");
        // No room at all: as little is covered as can be.
        assert!(free(page, (900., 500.), &there).2 > 0.);
    }
}
