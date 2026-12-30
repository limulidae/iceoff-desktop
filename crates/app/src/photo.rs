//! Something that is painted here, made into a picture for other programs.

use gpui::{Bounds, Hsla, PaintQuad, Pixels, Point, Window, px};
use iceoff_chart::Step;
use iceoff_slides::Affine;
use std::sync::Arc;
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Paint, Pixmap, Stroke, Transform};

use crate::canvas::{Blended, Canvas, Picture, Sign};
use crate::deck::pots::Pot;
use crate::deck::raster::path;
use crate::deck::turned::{Turned, outline, rect};

struct Photo<'a> {
    window: &'a Window,
    to: Pixmap,
    /// What is seen, if not all of it.
    seen: Option<Mask>,
    zoom: f32,
}

fn paint(ink: Hsla) -> Paint<'static> {
    let c = gpui::Rgba::from(ink);
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    if let Some(c) = tiny_skia::Color::from_rgba(c.r.clamp(0., 1.), c.g.clamp(0., 1.), c.b.clamp(0., 1.), c.a.clamp(0., 1.)) {
        p.set_color(c);
    }
    p
}

impl Canvas for Photo<'_> {
    fn window(&self) -> &Window {
        self.window
    }

    fn quad(&mut self, q: PaintQuad) {
        let steps = rect(q.bounds, q.corner_radii.top_left.into());
        if let Some(ink) = q.background.as_solid().filter(|c| c.a > 0.) {
            self.path(&steps, None, ink);
        }
        if q.border_widths.top > px(0.) && q.border_color.a > 0. {
            self.path(&steps, Some(q.border_widths.top), q.border_color);
        }
    }

    fn sign(&mut self, foot: Point<Pixels>, em: Pixels, ink: Hsla, sign: &Sign) {
        let Some(shape) = outline(sign, self.window) else { return };
        let k = f32::from(em);
        self.path(&Affine::scaled(k, k).then(Affine::moved(foot.x.into(), foot.y.into())).steps(&shape), None, ink);
    }

    fn stroke(&mut self, points: &[Point<Pixels>], wide: Pixels, ink: Hsla) {
        let step = |(i, p): (usize, &Point<Pixels>)| if i == 0 { Step::Go(p.x.into(), p.y.into()) } else { Step::Line(p.x.into(), p.y.into()) };
        self.path(&points.iter().enumerate().map(step).collect::<Vec<_>>(), Some(wide), ink);
    }

    fn path(&mut self, steps: &[Step], wide: Option<Pixels>, ink: Hsla) {
        let Some(path) = path(steps) else { return };
        let by = Transform::from_scale(self.zoom, self.zoom);
        match wide {
            None => self.to.fill_path(&path, &paint(ink), FillRule::Winding, by, self.seen.as_ref()),
            Some(w) => {
                let line = Stroke { line_cap: LineCap::Butt, line_join: LineJoin::Round, width: w.into(), ..Stroke::default() };
                self.to.stroke_path(&path, &paint(ink), &line, by, self.seen.as_ref());
            }
        }
    }

    // None of these is in a chart.
    fn picture(&mut self, _: Bounds<Pixels>, _: Pixels, _: &Picture) {}

    fn points(&mut self, _: Bounds<Pixels>, _: &Arc<Pot>) {}

    fn blend(&mut self, _: &[Step], _: &Blended) -> bool {
        false
    }

    fn turned(&mut self, by: Affine, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        paint(&mut Turned { bend: None, by, to: self });
    }

    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        let mut mask = Mask::new(self.to.width(), self.to.height());
        if let (Some(m), Some(p)) = (&mut mask, path(&rect(bounds, 0.))) {
            m.fill_path(&p, FillRule::Winding, true, Transform::from_scale(self.zoom, self.zoom));
        }
        let was = std::mem::replace(&mut self.seen, mask);
        paint(self);
        self.seen = was;
    }
}

/// A picture file of what is painted, so large and with so many points for each one of its own.
pub fn png((w, h): (f32, f32), zoom: f32, ground: Hsla, window: &Window, paint: impl FnOnce(&mut dyn Canvas)) -> Option<Vec<u8>> {
    let mut to = Pixmap::new((w * zoom).ceil() as u32, (h * zoom).ceil() as u32)?;
    let c = gpui::Rgba::from(ground);
    to.fill(tiny_skia::Color::from_rgba(c.r, c.g, c.b, c.a)?);
    let mut photo = Photo { seen: None, to, window, zoom };
    paint(&mut photo);
    let (wide, high) = (photo.to.width(), photo.to.height());
    let points = photo.to.pixels().iter().flat_map(|p| {
        let p = p.demultiply();
        [p.red(), p.green(), p.blue(), p.alpha()]
    });
    let picture = image::RgbaImage::from_raw(wide, high, points.collect())?;
    let mut file = std::io::Cursor::new(vec![]);
    picture.write_to(&mut file, image::ImageFormat::Png).ok()?;
    Some(file.into_inner())
}
