//! A window cannot turn letters. Here each becomes the shape it has in its typeface, and that can be turned like any other.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Bounds, FontId, FontStyle, Hsla, PaintQuad, Pixels, Point, Window, point, px, size};
use iceoff_chart::Step;
use iceoff_slides::{Affine, Pen};

use super::pots::Pot;
use crate::canvas::{Blended, Canvas, Picture, Piece, Sign};
use crate::look::{FAMILY, HAN, HANS, INTERS};

pub struct Turned<'a> {
    pub to: &'a mut dyn Canvas,
    pub by: Affine,
    /// Before that, every place goes somewhere else.
    pub bend: Option<&'a dyn Fn(f32, f32) -> (f32, f32)>,
}

struct Outline(Pen);

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.go(x, -y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line(x, -y);
    }

    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.bend([a, -b, x, -y]);
    }

    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.curve([a, -b, c, -d, x, -y]);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

/// A typeface's file, and which one in it.
type File = (Arc<Vec<u8>>, u32);

#[derive(Default)]
struct Shapes {
    files: HashMap<FontId, Option<File>>,
    signs: HashMap<(FontId, u32), Option<Rc<Vec<Step>>>>,
    all: Option<fontdb::Database>,
}

thread_local! {
    static SHAPES: RefCell<Shapes> = RefCell::default();
}

impl Shapes {
    fn file(&mut self, id: FontId, window: &Window) -> Option<File> {
        if let Some(f) = self.files.get(&id) {
            return f.clone();
        }
        let mut find = || {
            let font = window.text_system().get_font_for_id(id)?;
            let (heavy, slanted) = (font.weight.0 >= 550., font.style != FontStyle::Normal);
            match &*font.family {
                FAMILY => {
                    let k = if heavy { 3 + usize::from(slanted) } else { usize::from(slanted).max(if font.weight.0 >= 450. { 2 } else { 0 }) };
                    return Some((Arc::new(INTERS[k].to_vec()), 0));
                }
                HAN => return Some((Arc::new(HANS[usize::from(heavy)].to_vec()), 0)),
                _ => {}
            }
            let all = self.all.get_or_insert_with(|| {
                let mut all = fontdb::Database::new();
                all.load_system_fonts();
                all
            });
            let want = fontdb::Query {
                families: &[fontdb::Family::Name(&font.family)],
                stretch: fontdb::Stretch::Normal,
                style: if slanted { fontdb::Style::Italic } else { fontdb::Style::Normal },
                weight: fontdb::Weight(font.weight.0 as u16),
            };
            let id = all.query(&want)?;
            all.with_face_data(id, |f, i| (Arc::new(f.to_vec()), i))
        };
        let found = find();
        self.files.insert(id, found.clone());
        found
    }

    /// The shape of a sign, as large as one.
    fn sign(&mut self, s: &Sign, window: &Window) -> Option<Rc<Vec<Step>>> {
        let key = (s.font, s.id.0);
        if let Some(f) = self.signs.get(&key) {
            return f.clone();
        }
        let find = |me: &mut Self| {
            let (file, i) = me.file(s.font, window)?;
            let face = ttf_parser::Face::parse(&file, i).ok()?;
            let mut o = Outline(Pen::default());
            face.outline_glyph(ttf_parser::GlyphId(u16::try_from(s.id.0).ok()?), &mut o)?;
            let k = 1. / f32::from(face.units_per_em());
            Some(Rc::new(Affine::scaled(k, k).steps(&o.0.steps)))
        };
        let found = find(self);
        self.signs.insert(key, found.clone());
        found
    }
}

/// The shape of a sign in its typeface, as large as one.
pub fn outline(s: &Sign, window: &Window) -> Option<Rc<Vec<Step>>> {
    SHAPES.with_borrow_mut(|all| all.sign(s, window))
}

pub fn rect(b: Bounds<Pixels>, round: f32) -> Vec<Step> {
    let mut p = Pen::default();
    let (l, t, r, u) = (f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom()));
    let round = round.min((r - l) / 2.).min((u - t) / 2.);
    if round > 0.05 {
        p.round(l, t, r, u, round)
    } else {
        p.rect(l, t, r, u)
    };
    p.steps
}

impl Canvas for Turned<'_> {
    fn window(&self) -> &Window {
        self.to.window()
    }

    fn quad(&mut self, q: PaintQuad) {
        let round = f32::from(q.corner_radii.top_left);
        let steps = self.steps(&rect(q.bounds, round));
        if let Some(ink) = q.background.as_solid().filter(|c| c.a > 0.) {
            self.to.path(&steps, None, ink);
        }
        let wide = q.border_widths.top;
        if wide > px(0.) && q.border_color.a > 0. {
            self.to.path(&steps, Some(wide * self.by.size()), q.border_color);
        }
    }

    fn sign(&mut self, foot: Point<Pixels>, em: Pixels, ink: Hsla, sign: &Sign) {
        if self.by.is_plain() && self.bend.is_none() {
            let p = self.by.at(foot.x.into(), foot.y.into());
            self.to.sign(point(px(p.0), px(p.1)), em * self.by.size(), ink, sign);
            return;
        }
        let Some(shape) = outline(sign, self.to.window()) else { return };
        let k = f32::from(em);
        let by = Affine::scaled(k, k).then(Affine::moved(foot.x.into(), foot.y.into()));
        let steps = self.steps(&by.steps(&shape));
        self.to.path(&steps, None, ink);
    }

    fn stroke(&mut self, points: &[Point<Pixels>], wide: Pixels, ink: Hsla) {
        let steps: Vec<Step> = points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let p = self.by.at(p.x.into(), p.y.into());
                if i == 0 { Step::Go(p.0, p.1) } else { Step::Line(p.0, p.1) }
            })
            .collect();
        self.to.path(&steps, Some(wide * self.by.size()), ink);
    }

    fn path(&mut self, steps: &[Step], wide: Option<Pixels>, ink: Hsla) {
        let steps = self.steps(steps);
        self.to.path(&steps, wide.map(|w| w * self.by.size()), ink);
    }

    fn picture(&mut self, bounds: Bounds<Pixels>, round: Pixels, picture: &Picture) {
        self.to.picture(self.around(bounds), round, picture);
    }

    fn points(&mut self, bounds: Bounds<Pixels>, pot: &Arc<Pot>) {
        self.to.points(self.around(bounds), pot);
    }

    fn blend(&mut self, steps: &[Step], b: &Blended) -> bool {
        self.to.blend(&self.by.steps(steps), &Blended { to: b.to.then(self.by), ..*b })
    }

    fn turned(&mut self, by: Affine, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        paint(&mut Turned { bend: self.bend, by: by.then(self.by), to: self.to });
    }

    fn within(&mut self, bounds: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        let by = self.by;
        self.to.within(self.around(bounds), &mut |to| paint(&mut Turned { bend: None, by, to }));
    }

    fn slot(&mut self, slot: usize) {
        self.to.slot(slot);
    }

    fn shows(&mut self, what: Option<&str>) {
        self.to.shows(what);
    }

    fn piece(&mut self, what: Piece) {
        self.to.piece(what);
    }

    fn apart(&mut self, is: bool) {
        self.to.apart(is);
    }
}

impl Turned<'_> {
    fn steps(&self, steps: &[Step]) -> Vec<Step> {
        let Some(bend) = self.bend else { return self.by.steps(steps) };
        let mut made = vec![];
        for (line, closed) in iceoff_slides::flat(steps, 0.4) {
            let ends = line.windows(2).map(|w| (w[0], w[1])).chain(closed.then(|| Some((*line.last()?, *line.first()?))).flatten());
            for (i, (a, b)) in ends.enumerate() {
                let to = |x: f32, y: f32| {
                    let p = bend(x, y);
                    self.by.at(p.0, p.1)
                };
                if i == 0 {
                    let p = to(a.0, a.1);
                    made.push(Step::Go(p.0, p.1));
                }
                // What was straight may not stay so.
                let n = ((b.0 - a.0).hypot(b.1 - a.1) / 3.).ceil().clamp(1., 40.);
                for k in 1..=n as usize {
                    let t = k as f32 / n;
                    let p = to(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    made.push(Step::Line(p.0, p.1));
                }
            }
            if closed {
                made.push(Step::Close);
            }
        }
        made
    }

    fn around(&self, b: Bounds<Pixels>) -> Bounds<Pixels> {
        let [x, y, w, h] = self.by.around([b.left().into(), b.top().into(), b.size.width.into(), b.size.height.into()]);
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }
}
