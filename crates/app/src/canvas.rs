//! What the document is painted on: the window, or the pages of a PDF. Both are painted by the same hand, so a printed page is what was
//! on the screen.

use std::sync::Arc;

use gpui::{Bounds, Corners, FontId, GlyphId, Hsla, PaintQuad, PathBuilder, Pixels, Point, RenderImage, Window};
use iceoff_chart::Step;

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

/// A picture as it is on the screen, and the file it was made from.
pub struct Picture<'a> {
    pub drawn: &'a Arc<RenderImage>,
    pub file: &'a Arc<Vec<u8>>,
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
    /// What is painted while this goes on is seen only within some bounds.
    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas));
    /// What comes next belongs to these words of the block: a table has some for each cell.
    fn slot(&mut self, _: usize) {}
    /// What comes next belongs to a picture that shows this, or no longer does.
    fn shows(&mut self, _: Option<&str>) {}
    /// What comes next was there before, and is not read out again.
    fn apart(&mut self, _: bool) {}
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
        let mut path = wide.map_or_else(PathBuilder::fill, PathBuilder::stroke);
        let p = |x: f32, y: f32| gpui::point(gpui::px(x), gpui::px(y));
        for s in steps {
            match *s {
                Step::Go(x, y) => path.move_to(p(x, y)),
                Step::Line(x, y) => path.line_to(p(x, y)),
                Step::Curve([a, b, c, d, e, f]) => path.cubic_bezier_to(p(e, f), p(a, b), p(c, d)),
                Step::Close => path.close(),
            }
        }
        if let Ok(path) = path.build() {
            self.paint_path(path, ink);
        }
    }

    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        self.with_content_mask(Some(gpui::ContentMask { bounds }), |window| paint(window));
    }

    fn picture(&mut self, bounds: Bounds<Pixels>, round: Pixels, picture: &Picture) {
        let _ = self.paint_image(bounds, bounds, Corners::all(round), picture.drawn.clone(), 0, false);
    }
}
