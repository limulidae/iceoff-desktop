//! Drawings of Windows programs, made into points as large as they are wanted.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use iceoff_meta::{Op, Points, Rgb, Step, Words};
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, StrokeDash, Transform};

use crate::deck::raster::path;
use crate::look::{HANS, INTERS};

type File = (Arc<Vec<u8>>, u32);

/// The typefaces of this computer, read once.
fn all() -> &'static fontdb::Database {
    static ALL: OnceLock<fontdb::Database> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = fontdb::Database::new();
        all.load_system_fonts();
        all
    })
}

fn file(name: &str, bold: bool, italic: bool) -> Option<File> {
    let find = |name: &str| {
        let want = fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            stretch: fontdb::Stretch::Normal,
            style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
            weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
        };
        let id = all().query(&want)?;
        all().with_face_data(id, |f, i| (Arc::new(f.to_vec()), i))
    };
    // `Arial CE` and `Arial Bold` are Arial.
    let plain = name.trim_start_matches('@').trim_end_matches(" CE").trim_end_matches(" Cyr").trim_end_matches(" Bold");
    find(plain).or_else(|| crate::deck::fonts::twin(plain).iter().find_map(|t| find(t)))
}

struct Outline<'a>(&'a mut PathBuilder);

impl ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }

    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, -b, x, -y);
    }

    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, -b, c, -d, x, -y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

fn ink(c: Rgb) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    p.set_color_rgba8(c[0], c[1], c[2], 255);
    p
}

struct Page {
    map: Pixmap,
    clip: Option<Mask>,
    files: HashMap<(String, bool, bool), Vec<File>>,
}

impl Page {
    fn words(&mut self, w: &Words, to: Transform) {
        let files = self.files.entry((w.font.clone(), w.bold, w.italic)).or_insert_with(|| {
            let ours = INTERS[match (w.bold, w.italic) {
                (true, i) => 3 + usize::from(i),
                (false, i) => usize::from(i),
            }];
            let han = HANS[usize::from(w.bold)];
            file(&w.font, w.bold, w.italic).into_iter().chain([(Arc::new(ours.to_vec()), 0), (Arc::new(han.to_vec()), 0)]).collect()
        });
        let faces: Vec<ttf_parser::Face> = files.iter().filter_map(|f| ttf_parser::Face::parse(&f.0, f.1).ok()).collect();
        let Some(first) = faces.first() else { return };
        let find = |c: char| faces.iter().find_map(|f| Some((f, f.glyph_index(c)?))).unwrap_or((first, ttf_parser::GlyphId(0)));
        let mut x = 0.;
        let mut placed = vec![];
        for (i, c) in w.text.chars().enumerate() {
            let (face, id) = find(c);
            let k = w.size / f32::from(face.units_per_em());
            placed.push((face, id, x, k, c));
            x += w.steps.get(i).copied().filter(|s| *s > 0.).unwrap_or_else(|| f32::from(face.glyph_hor_advance(id).unwrap_or(0)) * k);
        }
        let place = Transform::from_translate(-x * w.side, w.above * w.size)
            .post_concat(Transform::from_rotate(w.angle))
            .post_concat(Transform::from_translate(w.at.0, w.at.1))
            .post_concat(to);
        let paint = ink(w.ink);
        for (face, id, x, k, c) in placed {
            if c.is_whitespace() || c.is_control() {
                continue;
            }
            let mut b = PathBuilder::new();
            if face.outline_glyph(id, &mut Outline(&mut b)).is_none() {
                continue;
            }
            let Some(p) = b.finish() else { continue };
            let by = Transform::from_scale(k, k).post_concat(Transform::from_translate(x, 0.)).post_concat(place);
            self.map.fill_path(&p, &paint, FillRule::Winding, by, self.clip.as_ref());
        }
        let thick = (w.size * 0.06).max(0.01);
        for y in w.under.then_some(0.12).into_iter().chain(w.strike.then_some(-0.28)) {
            if let Some(r) = tiny_skia::Rect::from_xywh(0., w.size * y, x.max(0.01), thick) {
                self.map.fill_rect(r, &paint, place, self.clip.as_ref());
            }
        }
    }

    fn image(&mut self, points: &Points, to: [f32; 6], by: Transform) {
        let made = match points {
            Points::Plain { wide, high, all } => image::RgbaImage::from_raw(*wide, *high, all.clone()),
            Points::File(f) => image::load_from_memory(f).ok().map(image::DynamicImage::into_rgba8),
        };
        let Some(mut made) = made else { return };
        let place = Transform::from_row(to[0], to[1], to[2], to[3], to[4], to[5]).post_concat(by);
        let (w, h) = (place.sx.hypot(place.ky), place.kx.hypot(place.sy));
        // First as many points as will be seen.
        if made.width() as f32 > w * 1.6 || made.height() as f32 > h * 1.6 {
            let less = |have: u32, seen: f32| have.min((seen * 1.25).ceil().max(1.) as u32);
            made = image::imageops::thumbnail(&made, less(made.width(), w), less(made.height(), h));
        }
        let Some(mut map) = Pixmap::new(made.width(), made.height()) else { return };
        for (p, q) in map.pixels_mut().iter_mut().zip(made.pixels()) {
            let [r, g, b, a] = q.0;
            *p = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
        }
        let how = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..PixmapPaint::default() };
        let one = Transform::from_scale(1. / made.width() as f32, 1. / made.height() as f32).post_concat(place);
        self.map.draw_pixmap(0, 0, map.as_ref(), &how, one, self.clip.as_ref());
    }
}

/// It stands on nothing: what the drawing leaves open stays open.
pub fn points(file: &[u8], wide: u32, high: u32) -> Option<image::RgbaImage> {
    let d = iceoff_meta::read(file)?;
    let mut page = Page { clip: None, files: HashMap::new(), map: Pixmap::new(wide.clamp(1, 6000), high.clamp(1, 6000))? };
    let (w, h) = (page.map.width() as f32, page.map.height() as f32);
    let to = Transform::from_translate(-d.frame[0], -d.frame[1]).post_concat(Transform::from_scale(w / d.frame[2], h / d.frame[3]));
    // Lines are measured by what is seen of them.
    let size = (to.sx * to.sy).abs().sqrt().max(1e-6);
    for op in &d.ops {
        match op {
            Op::Fill { steps, ink: c, even } => {
                if let Some(p) = path(steps) {
                    let rule = if *even { FillRule::EvenOdd } else { FillRule::Winding };
                    // Parts that touch leave no light between them.
                    page.map.fill_path(&p, &ink(*c), rule, to, page.clip.as_ref());
                }
            }
            Op::Line { steps, ink: c, wide, dash, round } => {
                let Some(p) = path(steps) else { continue };
                let wide = wide.max(1. / size);
                let stroke = Stroke {
                    dash: StrokeDash::new(dash.iter().map(|d| d * wide).collect(), 0.),
                    line_cap: if *round && dash.is_empty() { LineCap::Round } else { LineCap::Butt },
                    line_join: if *round { LineJoin::Round } else { LineJoin::Miter },
                    width: wide,
                    ..Stroke::default()
                };
                page.map.stroke_path(&p, &ink(*c), &stroke, to, page.clip.as_ref());
            }
            Op::Words(w) => page.words(w, to),
            Op::Image { points, to: at } => page.image(points, *at, to),
            Op::Clip(None) => page.clip = None,
            Op::Clip(Some(steps)) => page.clip = clip(steps, to, (page.map.width(), page.map.height())),
        }
    }
    let all = page.map.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    image::RgbaImage::from_raw(page.map.width(), page.map.height(), all.collect())
}

fn clip(steps: &[Step], to: Transform, (w, h): (u32, u32)) -> Option<Mask> {
    let mut m = Mask::new(w, h)?;
    if let Some(p) = path(steps) {
        m.fill_path(&p, FillRule::Winding, true, to);
    }
    Some(m)
}
