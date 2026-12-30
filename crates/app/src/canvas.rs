//! What the document is painted on: the window, or the pages of a PDF. Both are painted by the same hand, so a printed page is what was
//! on the screen.

use std::sync::Arc;

use gpui::{Bounds, Corners, FontId, GlyphId, Hsla, PaintQuad, PathBuilder, PathStyle, Pixels, Point, RenderImage, Window, px};
use iceoff_chart::Step;
use iceoff_slides::{Affine, How, Ink};

use crate::deck::pots::Pot;
use crate::deck::turned::Turned;

/// A sign of a typeface, and the letters it stands for: none if it is only a further part of the one before it.
pub struct Sign<'a> {
    pub emoji: bool,
    pub font: FontId,
    pub id: GlyphId,
    pub says: &'a str,
    /// How far it is to the next one.
    pub advance: Pixels,
    pub link: Option<&'a Arc<str>>,
    pub heavy: bool,
}

/// The slot of what stands before a list's words.
pub const LABEL: usize = usize::MAX;

pub enum Piece<'a> {
    Heading(&'a str),
    Words,
    Table { columns: usize, head: bool },
}

/// A picture as it is on the screen, and the file it was made from.
pub struct Picture<'a> {
    pub drawn: &'a Arc<RenderImage>,
    pub file: &'a Arc<Vec<u8>>,
}

/// Colours that go over into one another, in a shape of its own measure.
pub struct Blended<'a> {
    pub stops: &'a [(f32, Ink)],
    pub how: How,
    /// From the shape's own measure to places of the window, and how large it is in its own.
    pub to: Affine,
    pub size: (f32, f32),
}

pub fn hsla(i: Ink) -> Hsla {
    gpui::Rgba { a: i.a, b: i.b, g: i.g, r: i.r }.into()
}

pub trait Canvas {
    /// Where letters are measured.
    fn window(&self) -> &Window;
    fn quad(&mut self, quad: PaintQuad);
    fn sign(&mut self, foot: Point<Pixels>, em: Pixels, ink: Hsla, sign: &Sign);
    /// A bent line.
    fn stroke(&mut self, points: &[Point<Pixels>], wide: Pixels, ink: Hsla);
    /// Any shape, in places of the window: filled, or a line so wide.
    fn path(&mut self, steps: &[Step], wide: Option<Pixels>, ink: Hsla);
    fn picture(&mut self, bounds: Bounds<Pixels>, round: Pixels, picture: &Picture);
    /// What was made into points beforehand.
    fn points(&mut self, bounds: Bounds<Pixels>, pot: &Arc<Pot>);
    /// A shape filled with colours that go over into one another. Says no where it cannot do that by itself.
    fn blend(&mut self, steps: &[Step], blend: &Blended) -> bool;
    /// What is painted while this goes on is turned and stretched.
    fn turned(&mut self, by: Affine, paint: &mut dyn FnMut(&mut dyn Canvas));
    /// What is painted while this goes on is seen only within some bounds.
    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas));
    /// What comes next belongs to these words of the block: a table has some for each cell.
    fn slot(&mut self, _: usize) {}
    /// What comes next belongs to a picture that shows this, or no longer does.
    fn shows(&mut self, _: Option<&str>) {}
    /// What comes next is another piece of what is read out: a heading, words, or a table of so many columns.
    fn piece(&mut self, _: Piece) {}
    /// What comes next was there before, and is not read out again.
    fn apart(&mut self, _: bool) {}
}

fn built(steps: &[Step], wide: Option<Pixels>) -> Option<gpui::Path> {
    // Lines around a hole go the other way, and where two parts lie over each other there is none.
    let filled = || PathBuilder::fill().with_style(PathStyle::Fill(gpui::FillOptions { fill_rule: gpui::FillRule::NonZero }));
    let mut path = wide.map_or_else(filled, PathBuilder::stroke);
    let p = |x: f32, y: f32| gpui::point(px(x), px(y));
    for s in steps {
        match *s {
            Step::Go(x, y) => path.move_to(p(x, y)),
            Step::Line(x, y) => path.line_to(p(x, y)),
            Step::Curve([a, b, c, d, e, f]) => path.cubic_bezier_to(p(e, f), p(a, b), p(c, d)),
            Step::Close => path.close(),
        }
    }
    path.build().ok()
}

impl Canvas for Window {
    fn window(&self) -> &Window {
        self
    }

    fn quad(&mut self, quad: PaintQuad) {
        self.paint_quad(quad);
    }

    fn sign(&mut self, foot: Point<Pixels>, em: Pixels, ink: Hsla, sign: &Sign) {
        let _ = if sign.emoji { self.paint_emoji(foot, sign.font, sign.id, em) } else { self.paint_glyph(foot, sign.font, sign.id, em, ink) };
    }

    fn stroke(&mut self, points: &[Point<Pixels>], wide: Pixels, ink: Hsla) {
        let mut path = PathBuilder::stroke(wide);
        for (i, p) in points.iter().enumerate() {
            if i == 0 { path.move_to(*p) } else { path.line_to(*p) }
        }
        if let Ok(path) = path.build() {
            self.paint_path(path, ink);
        }
    }

    fn path(&mut self, steps: &[Step], wide: Option<Pixels>, ink: Hsla) {
        if let Some(path) = built(steps, wide) {
            self.paint_path(path, ink);
        }
    }

    fn points(&mut self, bounds: Bounds<Pixels>, pot: &Arc<Pot>) {
        let _ = self.paint_image(bounds, bounds, Corners::default(), pot.drawn.clone(), 0, false);
    }

    fn blend(&mut self, steps: &[Step], b: &Blended) -> bool {
        let ([from, to], How::Line(deg, false), true) = (b.stops, b.how, b.to.is_plain()) else { return false };
        // It is measured on what the shape covers, which has to be all of it.
        let (l, t) = b.to.at(0., 0.);
        let (r, u) = b.to.at(b.size.0, b.size.1);
        let covers = iceoff_slides::bounds(steps).is_some_and(|[a, c, d, e]| [(a, l), (c, t), (d, r), (e, u)].iter().all(|p| (p.0 - p.1).abs() < 1.));
        let Some(path) = built(steps, None).filter(|_| covers) else { return false };
        let stop = |s: &(f32, Ink)| gpui::linear_color_stop(hsla(s.1), s.0);
        self.paint_path(path, gpui::linear_gradient(deg + 90., stop(from), stop(to)));
        true
    }

    fn turned(&mut self, by: Affine, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        paint(&mut Turned { bend: None, by, to: self });
    }

    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        self.with_content_mask(Some(gpui::ContentMask { bounds }), |window| paint(window));
    }

    fn picture(&mut self, bounds: Bounds<Pixels>, round: Pixels, picture: &Picture) {
        let _ = self.paint_image(bounds, bounds, Corners::all(round), picture.drawn.clone(), 0, false);
    }
}
