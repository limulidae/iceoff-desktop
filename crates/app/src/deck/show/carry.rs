//! What is painted is carried elsewhere, and made larger or smaller, without being set or made into points again.

use std::sync::Arc;

use gpui::{Bounds, Hsla, PaintQuad, Pixels, Point, Window, point, px, size};
use iceoff_chart::Step;
use iceoff_slides::Affine;

use crate::canvas::{Blended, Canvas, Picture, Sign};
use crate::deck::pots::Pot;

/// `by` only moves and stretches.
pub struct Carried<'a> {
    pub by: Affine,
    pub to: &'a mut dyn Canvas,
}

impl Carried<'_> {
    fn point(&self, p: Point<Pixels>) -> Point<Pixels> {
        let (x, y) = self.by.at(p.x.into(), p.y.into());
        point(px(x), px(y))
    }

    fn area(&self, b: Bounds<Pixels>) -> Bounds<Pixels> {
        let (a, z) = (self.point(b.origin), self.point(b.bottom_right()));
        Bounds::new(a, size(z.x - a.x, z.y - a.y))
    }
}

impl Canvas for Carried<'_> {
    fn window(&self) -> &Window {
        self.to.window()
    }

    fn quad(&mut self, quad: PaintQuad) {
        let bounds = self.area(quad.bounds);
        self.to.quad(PaintQuad { bounds, ..quad });
    }

    fn sign(&mut self, foot: Point<Pixels>, em: Pixels, ink: Hsla, sign: &Sign) {
        if self.by.is_plain() {
            let k = self.by.size();
            let sign = Sign {
                advance: sign.advance * k,
                emoji: sign.emoji,
                font: sign.font,
                heavy: sign.heavy,
                id: sign.id,
                link: sign.link,
                says: sign.says,
            };
            let foot = self.point(foot);
            self.to.sign(foot, em * k, ink, &sign);
        } else {
            self.to.turned(self.by, &mut |c| c.sign(foot, em, ink, sign));
        }
    }

    fn stroke(&mut self, points: &[Point<Pixels>], wide: Pixels, ink: Hsla) {
        let points: Vec<_> = points.iter().map(|p| self.point(*p)).collect();
        self.to.stroke(&points, wide * self.by.size(), ink);
    }

    fn path(&mut self, steps: &[Step], wide: Option<Pixels>, ink: Hsla) {
        self.to.path(&self.by.steps(steps), wide.map(|w| w * self.by.size()), ink);
    }

    fn picture(&mut self, bounds: Bounds<Pixels>, round: Pixels, picture: &Picture) {
        let bounds = self.area(bounds);
        self.to.picture(bounds, round * self.by.size(), picture);
    }

    fn points(&mut self, bounds: Bounds<Pixels>, pot: &Arc<Pot>) {
        let bounds = self.area(bounds);
        self.to.points(bounds, pot);
    }

    fn blend(&mut self, steps: &[Step], b: &Blended) -> bool {
        self.to.blend(&self.by.steps(steps), &Blended { how: b.how, size: b.size, stops: b.stops, to: b.to.then(self.by) })
    }

    fn turned(&mut self, by: Affine, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        self.to.turned(by.then(self.by), paint);
    }

    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        let (bounds, by) = (self.area(bounds), self.by);
        self.to.within(bounds, &mut |c| paint(&mut Carried { by, to: c }));
    }
}

/// Nothing is painted. What would have to be made into points for it is known then.
pub struct Dry<'a>(pub &'a Window);

impl Canvas for Dry<'_> {
    fn window(&self) -> &Window {
        self.0
    }

    fn quad(&mut self, _: PaintQuad) {}
    fn sign(&mut self, _: Point<Pixels>, _: Pixels, _: Hsla, _: &Sign) {}
    fn stroke(&mut self, _: &[Point<Pixels>], _: Pixels, _: Hsla) {}
    fn path(&mut self, _: &[Step], _: Option<Pixels>, _: Hsla) {}
    fn picture(&mut self, _: Bounds<Pixels>, _: Pixels, _: &Picture) {}
    fn points(&mut self, _: Bounds<Pixels>, _: &Arc<Pot>) {}

    fn blend(&mut self, _: &[Step], b: &Blended) -> bool {
        b.stops.len() == 2 && matches!(b.how, iceoff_slides::How::Line(_, false)) && b.to.is_plain()
    }

    fn turned(&mut self, _: Affine, _: &mut dyn FnMut(&mut dyn Canvas)) {}

    fn within(&mut self, _: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        paint(self);
    }
}
