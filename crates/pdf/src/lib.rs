//! Pages made into a PDF. It is told what lies where on each page, and what each thing is part of, so that the file is a document and not
//! only a picture of one: its chapters are listed, its links work, its words can be searched, copied and read out.

mod tree;

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{Path, PathBuilder, Point, Quadrilateral, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::{DateTime, Metadata};
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, LineCap, LineJoin, LinearGradient, RadialGradient, SpreadMethod, Stop, Stroke};
use krilla::surface::Surface;
use krilla::tagging::{Artifact, ArtifactType, ContentTag, SpanTag};
use krilla::text::{Font, GlyphId, KrillaGlyph};

pub use tree::Kind;

/// Red, green, blue, and how much of what is behind it a colour covers, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A sign of a typeface where it stands, and which of the words' letters it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub id: u32,
    pub x: f32,
    pub says: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Go(f32, f32),
    Line(f32, f32),
    /// Both places it leans to, and where it ends.
    Curve([f32; 6]),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Area {
        area: Area,
        round: f32,
        fill: Option<Ink>,
        /// A line along the inside of its edge, so wide.
        edge: Option<(f32, Ink)>,
    },
    Line {
        points: Vec<(f32, f32)>,
        wide: f32,
        ink: Ink,
    },
    /// Any shape: filled, or a line so wide.
    Shape {
        steps: Vec<Step>,
        wide: Option<f32>,
        ink: Ink,
    },
    /// Signs of one typeface that stand on one line, up to `end`.
    Words {
        face: usize,
        size: f32,
        ink: Ink,
        foot: f32,
        end: f32,
        text: String,
        signs: Vec<Sign>,
    },
    Picture {
        area: Area,
        round: f32,
        picture: usize,
    },
    /// What comes next is seen only within some bounds, until that is over.
    Within(Option<Area>),
    /// What comes next is moved, turned and stretched, until that is over.
    Turned(Option<[f32; 6]>),
    /// A shape filled with colours that go over into one another.
    Blend {
        steps: Vec<Step>,
        /// Where each is, from 0 to 1.
        stops: Vec<(f32, Ink)>,
        run: Run,
    },
}

/// Which way colours go over into one another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Run {
    /// From one place to another.
    Line((f32, f32), (f32, f32)),
    /// Around a place, so far.
    Round((f32, f32), f32),
}

/// What a mark belongs to. What belongs to nothing is there only to be looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Part {
    pub block: usize,
    /// Which words of the block: a table has some for each cell.
    pub slot: usize,
    /// The number or point before a list's words.
    pub label: bool,
    /// Which of the links it is.
    pub link: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub marks: Vec<(Option<Part>, Mark)>,
    /// Those that say which page it is.
    pub number: Vec<Mark>,
    /// It lies on its long side.
    pub lies: bool,
}

/// A typeface's file, and which one in it.
#[derive(Clone)]
pub struct Face {
    pub file: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub index: u32,
}

#[derive(Clone)]
pub enum Picture {
    Jpeg(Arc<Vec<u8>>),
    Png(Arc<Vec<u8>>),
    /// Red, green, blue and cover, point by point.
    Points {
        wide: u32,
        high: u32,
        points: Vec<u8>,
    },
}

/// A chapter's name, how deep it is, and where it begins.
#[derive(Clone)]
pub struct Chapter {
    pub depth: u8,
    pub name: String,
    pub page: usize,
    pub y: f32,
}

#[derive(Clone, Default)]
pub struct Pages {
    pub title: String,
    pub language: String,
    /// What tells this document from others, kept in the file.
    pub id: String,
    /// Of a page, in points.
    pub size: (f32, f32),
    /// How many points one of the marks' own steps is.
    pub step: f32,
    /// What each block is.
    pub blocks: Vec<Kind>,
    pub chapters: Vec<Chapter>,
    pub faces: Vec<Face>,
    pub links: Vec<String>,
    pub pages: Vec<Page>,
    pub pictures: Vec<Picture>,
}

fn paint(ink: Ink) -> (rgb::Color, NormalizedF32) {
    let one = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    (rgb::Color::new(one(ink.r), one(ink.g), one(ink.b)), NormalizedF32::new(ink.a.clamp(0., 1.)).unwrap_or(NormalizedF32::ONE))
}

fn fill(ink: Ink) -> Fill {
    let (color, opacity) = paint(ink);
    Fill { opacity, paint: color.into(), ..Fill::default() }
}

fn stroke(ink: Ink, width: f32) -> Stroke {
    let (color, opacity) = paint(ink);
    Stroke { line_cap: LineCap::Round, line_join: LineJoin::Round, opacity, paint: color.into(), width, ..Stroke::default() }
}

/// A box with round corners.
fn outline(a: Area, round: f32) -> Option<Path> {
    let r = round.min(a.w / 2.).min(a.h / 2.).max(0.);
    let mut p = PathBuilder::new();
    if r < 0.05 {
        p.push_rect(Rect::from_xywh(a.x, a.y, a.w, a.h)?);
        return p.finish();
    }
    // So far along its tangent, a curve comes nearest to a quarter of a circle.
    let k = r * 0.4477;
    let (l, t, right, b) = (a.x, a.y, a.x + a.w, a.y + a.h);
    p.move_to(l + r, t);
    p.line_to(right - r, t);
    p.cubic_to(right - k, t, right, t + k, right, t + r);
    p.line_to(right, b - r);
    p.cubic_to(right, b - k, right - k, b, right - r, b);
    p.line_to(l + r, b);
    p.cubic_to(l + k, b, l, b - k, l, b - r);
    p.line_to(l, t + r);
    p.cubic_to(l, t + k, l + k, t, l + r, t);
    p.close();
    p.finish()
}

fn paint_with(s: &mut Surface, wide: Option<f32>, ink: Ink) {
    s.set_fill(wide.is_none().then(|| fill(ink)));
    s.set_stroke(wide.map(|w| stroke(ink, w)));
}

fn path(steps: &[Step]) -> Option<Path> {
    let mut p = PathBuilder::new();
    for s in steps {
        match *s {
            Step::Go(x, y) => p.move_to(x, y),
            Step::Line(x, y) => p.line_to(x, y),
            Step::Curve([a, b, c, d, e, f]) => p.cubic_to(a, b, c, d, e, f),
            Step::Close => p.close(),
        }
    }
    p.finish()
}

fn draw(mark: &Mark, faces: &[Font], pictures: &[Option<Image>], s: &mut Surface) {
    match mark {
        Mark::Area { area, round, fill: inside, edge } => {
            if let (Some(ink), Some(path)) = (inside, outline(*area, *round)) {
                s.set_stroke(None);
                s.set_fill(Some(fill(*ink)));
                s.draw_path(&path);
            }
            if let Some((wide, ink)) = edge {
                let half = wide / 2.;
                let inner = Area { h: area.h - wide, w: area.w - wide, x: area.x + half, y: area.y + half };
                if let Some(path) = outline(inner, round - half) {
                    s.set_fill(None);
                    s.set_stroke(Some(stroke(*ink, *wide)));
                    s.draw_path(&path);
                }
            }
        }
        Mark::Line { points, wide, ink } => {
            let mut p = PathBuilder::new();
            for (i, (x, y)) in points.iter().enumerate() {
                if i == 0 { p.move_to(*x, *y) } else { p.line_to(*x, *y) }
            }
            if let Some(path) = p.finish() {
                s.set_fill(None);
                s.set_stroke(Some(stroke(*ink, *wide)));
                s.draw_path(&path);
            }
        }
        Mark::Within(Some(area)) => {
            // Something has to be taken away again afterwards.
            let clip = outline(*area, 0.).or_else(|| outline(Area { h: 0.01, w: 0.01, ..*area }, 0.));
            if let Some(clip) = clip {
                s.push_clip_path(&clip, &krilla::paint::FillRule::NonZero);
            }
        }
        Mark::Turned(Some([a, b, c, d, e, f])) => s.push_transform(&Transform::from_row(*a, *b, *c, *d, *e, *f)),
        Mark::Within(None) | Mark::Turned(None) => s.pop(),
        Mark::Blend { steps, stops, run } => {
            let Some(path) = path(steps) else { return };
            let stops = stops.iter().map(|(at, ink)| {
                let (color, opacity) = paint(*ink);
                Stop { color: color.into(), offset: NormalizedF32::new(at.clamp(0., 1.)).unwrap_or(NormalizedF32::ZERO), opacity }
            });
            let stops = stops.collect();
            let (transform, spread_method, anti_alias) = (Transform::identity(), SpreadMethod::Pad, false);
            let paint = match *run {
                Run::Line((x1, y1), (x2, y2)) => LinearGradient { anti_alias, spread_method, stops, transform, x1, x2, y1, y2 }.into(),
                Run::Round((cx, cy), cr) => RadialGradient { anti_alias, cr, cx, cy, fr: 0., fx: cx, fy: cy, spread_method, stops, transform }.into(),
            };
            s.set_stroke(None);
            s.set_fill(Some(Fill { paint, ..Fill::default() }));
            s.draw_path(&path);
        }
        Mark::Shape { steps, wide, ink } => {
            if let Some(path) = path(steps) {
                paint_with(s, *wide, *ink);
                s.draw_path(&path);
            }
        }
        Mark::Words { face, size, ink, foot, end, text, signs } => {
            let (Some(font), Some(first)) = (faces.get(*face), signs.first()) else { return };
            let glyphs: Vec<KrillaGlyph> = signs
                .iter()
                .enumerate()
                .map(|(i, g)| {
                    let next = signs.get(i + 1).map_or(*end, |n| n.x);
                    KrillaGlyph::new(GlyphId::new(g.id), (next - g.x) / size, 0., 0., 0., g.says.clone(), None)
                })
                .collect();
            s.set_stroke(None);
            s.set_fill(Some(fill(*ink)));
            s.draw_glyphs(Point::from_xy(first.x, *foot), &glyphs, font.clone(), text, *size, false);
        }
        Mark::Picture { area, round, picture } => {
            let (Some(Some(image)), Some(size)) = (pictures.get(*picture), Size::from_wh(area.w, area.h)) else { return };
            let clip = outline(*area, *round);
            if let Some(c) = &clip {
                s.push_clip_path(c, &krilla::paint::FillRule::NonZero);
            }
            s.push_transform(&Transform::from_translate(area.x, area.y));
            s.draw_image(image.clone(), size);
            s.pop();
            if clip.is_some() {
                s.pop();
            }
        }
    }
}

/// Year, month, day, hour, minute and second of a moment, in Greenwich.
fn date(seconds: u64) -> (u16, u8, u8, u8, u8, u8) {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Counted in years that begin in March, so that the odd day is the last.
    let z = days + 719_468;
    let era = z / 146_097;
    let day = z % 146_097;
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let (month, d) = (if m < 10 { m + 3 } else { m - 9 }, of_year - (153 * m + 2) / 5 + 1);
    let year = year + era * 400 + u64::from(month <= 2);
    (year as u16, month as u8, d as u8, (rest / 3600) as u8, (rest / 60 % 60) as u8, (rest % 60) as u8)
}

fn chapters(all: &[Chapter], step: f32) -> Outline {
    // Those that are open, each inside the one before it.
    let mut open: Vec<(u8, OutlineNode)> = vec![];
    let mut made = Outline::new();
    let close = |open: &mut Vec<(u8, OutlineNode)>, made: &mut Outline, to: u8| {
        while open.last().is_some_and(|o| o.0 >= to) {
            let Some((_, one)) = open.pop() else { break };
            match open.last_mut() {
                Some((_, above)) => above.push_child(one),
                None => made.push_child(one),
            }
        }
    };
    for c in all {
        close(&mut open, &mut made, c.depth);
        open.push((c.depth, OutlineNode::new(c.name.clone(), XyzDestination::new(c.page, Point::from_xy(0., c.y * step)))));
    }
    close(&mut open, &mut made, 0);
    made
}

/// The whole file.
pub fn write(all: &Pages, seconds: u64) -> anyhow::Result<Vec<u8>> {
    let mut file = krilla::Document::new();
    let faces: Vec<Font> = all
        .faces
        .iter()
        .map(|f| Font::new(f.file.clone().into(), f.index).ok_or_else(|| anyhow::anyhow!("a typeface could not be read")))
        .collect::<Result<_, _>>()?;
    let pictures: Vec<Option<Image>> = all
        .pictures
        .iter()
        .map(|p| match p {
            Picture::Jpeg(f) => Image::from_jpeg(f.clone().into(), true).ok(),
            Picture::Png(f) => Image::from_png(f.clone().into(), true).ok(),
            Picture::Points { wide, high, points } => Some(Image::from_rgba8(points.clone(), *wide, *high)),
        })
        .collect();
    let mut leaves = tree::Leaves::new();
    for page in &all.pages {
        let (wide, high) = if page.lies { (all.size.1, all.size.0) } else { all.size };
        let settings = PageSettings::from_wh(wide, high).ok_or_else(|| anyhow::anyhow!("a page has no size"))?;
        let mut paper = file.start_page_with(settings);
        // What each link covers here.
        let mut links: BTreeMap<(usize, usize, usize), Vec<Quadrilateral>> = BTreeMap::new();
        let mut surface = paper.surface();
        surface.push_transform(&Transform::from_scale(all.step, all.step));
        let is_edge = |m: &(Option<Part>, Mark)| matches!(m.1, Mark::Within(_) | Mark::Turned(_));
        for same in page.marks.chunk_by(|a, b| a.0 == b.0 && !is_edge(a) && !is_edge(b)) {
            // Those stand around what has a meaning, and have none.
            if is_edge(&same[0]) {
                draw(&same[0].1, &faces, &pictures, &mut surface);
                continue;
            }
            let part = same[0].0;
            let tag = match part {
                Some(_) if same.iter().any(|m| matches!(m.1, Mark::Picture { .. })) => ContentTag::Other,
                Some(_) => ContentTag::Span(SpanTag::empty()),
                None => ContentTag::Artifact(Artifact::with_kind(ArtifactType::Other)),
            };
            let id = surface.start_tagged(tag);
            for (_, mark) in same {
                draw(mark, &faces, &pictures, &mut surface);
                if let (Some(Part { block, slot, link: Some(link), .. }), Mark::Words { size, foot, end, signs, .. }) = (part, mark) {
                    let k = all.step;
                    let (l, r, t, b) = (signs.first().map_or(*end, |s| s.x) * k, end * k, (foot - size) * k, (foot + size * 0.3) * k);
                    let corners = [(l, b), (r, b), (r, t), (l, t)].map(|(x, y)| Point::from_xy(x, y));
                    links.entry((block, slot, link)).or_default().push(Quadrilateral(corners));
                }
            }
            surface.end_tagged();
            if let Some(part) = part {
                leaves.add(part, id);
            }
        }
        if !page.number.is_empty() {
            surface.start_tagged(ContentTag::Artifact(Artifact::with_kind(ArtifactType::PageNumber)));
            for mark in &page.number {
                draw(mark, &faces, &pictures, &mut surface);
            }
            surface.end_tagged();
        }
        surface.pop();
        surface.finish();
        for ((block, slot, link), covers) in links {
            let Some(to) = all.links.get(link) else { continue };
            let target = Target::Action(Action::Link(LinkAction::new(to.clone())));
            let id = paper.add_tagged_annotation(Annotation::new_link(LinkAnnotation::new_with_quad_points(covers, target), Some(to.clone())));
            leaves.add(Part { block, label: false, link: Some(link), slot }, id);
        }
        paper.finish();
    }
    file.set_outline(chapters(&all.chapters, all.step));
    file.set_tag_tree(leaves.tree(&all.blocks, &all.language));
    let (year, month, day, hour, minute, second) = date(seconds);
    let now = DateTime::new(year).month(month).day(day).hour(hour).minute(minute).second(second).utc_offset_hour(0);
    let mut about = Metadata::new().language(all.language.clone()).creator("iceoff".to_owned()).document_id(all.id.clone()).creation_date(now);
    if !all.title.is_empty() {
        about = about.title(all.title.clone());
    }
    file.set_metadata(about);
    file.finish().map_err(|e| anyhow::anyhow!("the PDF could not be made: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTER: &[u8] = include_bytes!("../../../assets/fonts/IceoffText-Regular.ttf");

    fn words(text: &str, y: f32) -> Mark {
        let signs = text.char_indices().map(|(i, c)| Sign { id: 40 + i as u32, says: i..i + c.len_utf8(), x: 100. + 10. * i as f32 }).collect();
        let ink = Ink { a: 1., b: 0., g: 0., r: 0. };
        Mark::Words { end: 100. + 10. * text.len() as f32, face: 0, foot: y, ink, signs, size: 17., text: text.into() }
    }

    #[test]
    fn a_page_becomes_a_file() {
        let part = |block, slot, label, link| Some(Part { block, label, link, slot });
        let page = Page {
            marks: vec![
                (part(0, 0, false, None), words("Title", 100.)),
                (part(1, 0, false, None), words("See ", 140.)),
                (part(1, 0, false, Some(0)), words("here", 160.)),
                (part(2, 0, true, None), words("1.", 200.)),
                (part(2, 0, false, None), words("One", 220.)),
                (part(3, 0, true, None), words("a.", 240.)),
                (part(3, 0, false, None), words("Under", 260.)),
                (part(4, 0, false, None), words("Head", 280.)),
                (part(4, 1, false, None), words("Cell", 300.)),
            ],
            number: vec![words("1", 1100.)],
            ..Page::default()
        };
        let all = Pages {
            blocks: vec![
                Kind::Heading(1, "Title".into()),
                Kind::Text,
                Kind::Item { depth: 0, numbered: true },
                Kind::Item { depth: 1, numbered: true },
                Kind::Table { columns: 1, head: true },
            ],
            chapters: vec![Chapter { depth: 0, name: "Title".into(), page: 0, y: 80. }, Chapter { depth: 2, name: "Deep".into(), page: 0, y: 90. }],
            faces: vec![Face { file: Arc::new(INTER), index: 0 }],
            id: "abc".into(),
            language: "en".into(),
            links: vec!["https://iceoff.ai/".into()],
            pages: vec![page.clone(), page],
            size: (595.28, 841.89),
            step: 0.7,
            title: "Title".into(),
            ..Pages::default()
        };
        let file = write(&all, 1_798_600_000).unwrap();
        assert!(file.starts_with(b"%PDF-"));
        let found = |what: &str| file.windows(what.len()).any(|w| w == what.as_bytes());
        assert!(found("https://iceoff.ai/") && found("/Outlines") && found("/StructTreeRoot") && found("/Lang"));
    }

    #[test]
    fn dates_come_out_right() {
        assert_eq!(date(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(date(951_782_400), (2000, 2, 29, 0, 0, 0));
        assert_eq!(date(1_798_588_799), (2026, 12, 29, 23, 59, 59));
    }
}
