//! The document on pages, made into a PDF. It is painted by the same hand as on the screen, only onto paper: `Leaves` is the canvas that
//! notes on which page each thing falls.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Bounds, FontId, FontStyle, FontWeight, Hsla, PaintQuad, Pixels, Point, Rgba, Window, point, px};
use iceoff_doc::{Block, Editor, Role};
use iceoff_pdf::{self as pdf, Ink, Kind, Mark, Part};

use iceoff_slides::{Affine, How};

use crate::canvas::{Blended, Canvas, LABEL, Picture, Piece, Sign};
use crate::deck::pots::Pot;
use crate::look::{COLUMN, FAMILY, HAN, HANS, INTERS, Leaf, Light};
use crate::paper::{paint_block, paint_head};
use crate::set::{At, small};
use crate::sheet::{Sheet, Turn};
use crate::words;

/// A typeface as the window knows it, and signs by which its file can be told from others.
struct Used {
    font: FontId,
    /// What it was asked for by, if the letters are in what was asked for.
    named: Option<gpui::Font>,
    ours: Option<&'static [u8]>,
    emoji: bool,
    heavy: bool,
    known_by: Vec<(char, u32)>,
}

/// Pages while they are painted.
#[derive(Default)]
pub struct Making {
    pub made: pdf::Pages,
    used: Vec<Used>,
    pictures: HashMap<usize, usize>,
    pots: HashMap<u64, usize>,
}

impl Making {
    pub fn done(self) -> Draft {
        Draft { made: self.made, used: self.used }
    }
}

pub struct Leaves<'a> {
    window: &'a Window,
    turns: &'a [Turn],
    /// From the paper's edge to the words.
    margins: (f32, f32),
    all: &'a mut Making,
    pub block: usize,
    /// The block that goes on after a picture.
    back: usize,
    slot: usize,
    /// For what belongs to no height of the sheet: which page it is on, and how far below the sheet's own top.
    pub fixed: Option<(usize, f32)>,
    /// What is painted belongs to nothing that is read out: it was there before, or is only to be looked at.
    apart: bool,
    /// What is painted says which page it is.
    pub is_number: bool,
}

impl<'a> Leaves<'a> {
    pub fn new(all: &'a mut Making, window: &'a Window) -> Self {
        Self { all, apart: false, back: 0, block: 0, fixed: None, is_number: false, margins: (0., 0.), slot: 0, turns: &[], window }
    }
}

fn ink(color: Hsla) -> Ink {
    let Rgba { a, b, g, r } = color.into();
    Ink { a, b, g, r }
}

impl Leaves<'_> {
    /// Which page a height of the sheet is on, and how far it is from there to the same place on that page.
    fn spot(&self, y: f32) -> (usize, f32) {
        if let Some(fixed) = self.fixed {
            return fixed;
        }
        let page = self.turns.partition_point(|t| t.from <= y + 0.01);
        let turn = page.checked_sub(1).map(|k| self.turns[k]);
        let (from, head) = turn.map_or((0., 0.), |t| (t.from, t.head.map_or(0., |h| h.1)));
        (page, self.margins.1 + head - from)
    }

    fn put(&mut self, page: usize, part: Option<Part>, mark: Mark) {
        let Some(page) = self.all.made.pages.get_mut(page) else { return };
        if self.is_number { page.number.push(mark) } else { page.marks.push((part, mark)) }
    }

    fn part(&self, link: Option<usize>) -> Option<Part> {
        if self.is_number || self.apart {
            return None;
        }
        let label = self.slot == LABEL;
        Some(Part { block: self.block, label, link, slot: if label { 0 } else { self.slot } })
    }

    fn face(&mut self, sign: &Sign) -> usize {
        let named = self.window.text_system().get_font_for_id(sign.font);
        let ours = named.as_ref().and_then(|f| {
            let (heavy, slanted) = (f.weight.0 >= 550., f.style != FontStyle::Normal);
            match &*f.family {
                FAMILY => {
                    Some(INTERS[if heavy { 3 + usize::from(slanted) } else { usize::from(slanted).max(if f.weight.0 >= 450. { 2 } else { 0 }) }])
                }
                HAN => Some(HANS[usize::from(heavy)]),
                _ => None,
            }
        });
        let same = |u: &Used| u.font == sign.font || (ours.is_some() && u.ours.map(<[u8]>::as_ptr) == ours.map(<[u8]>::as_ptr));
        let k = self.all.used.iter().position(same).unwrap_or_else(|| {
            self.all.used.push(Used { emoji: sign.emoji, font: sign.font, heavy: sign.heavy, known_by: vec![], named, ours });
            self.all.used.len() - 1
        });
        let mut letters = sign.says.chars();
        if let (Some(c), None, None) = (letters.next(), letters.next(), ours)
            && !c.is_whitespace()
            && !self.all.used[k].known_by.iter().any(|b| b.0 == c)
        {
            self.all.used[k].known_by.push((c, sign.id.0));
        }
        k
    }
}

fn step(s: &iceoff_chart::Step) -> pdf::Step {
    use iceoff_chart::Step;
    match *s {
        Step::Go(x, y) => pdf::Step::Go(x, y),
        Step::Line(x, y) => pdf::Step::Line(x, y),
        Step::Curve(c) => pdf::Step::Curve(c),
        Step::Close => pdf::Step::Close,
    }
}

impl Canvas for Leaves<'_> {
    fn window(&self) -> &Window {
        self.window
    }

    fn quad(&mut self, quad: PaintQuad) {
        let (b, wide) = (quad.bounds, f32::from(quad.border_widths.top));
        let inside = quad.background.as_solid().filter(|c| c.a > 0.).map(ink);
        let edge = Some((wide, ink(quad.border_color))).filter(|e| e.0 > 0. && e.1.a > 0.);
        if inside.is_none() && edge.is_none() {
            return;
        }
        let part = self.part(None).filter(|p| p.label);
        let (top, bottom) = (f32::from(b.top()), f32::from(b.bottom()));
        // What stands beside several lines goes on on the next page.
        let cuts: Vec<f32> = if self.fixed.is_some() || bottom - top < 40. {
            vec![]
        } else {
            self.turns.iter().map(|t| t.from).filter(|t| *t > top && *t < bottom).collect()
        };
        let mut from = top;
        for to in cuts.into_iter().chain([bottom]) {
            let (page, down) = self.spot(from.midpoint(to));
            let area = pdf::Area { h: to - from, w: f32::from(b.size.width), x: f32::from(b.left()), y: from + down };
            self.put(page, part, Mark::Area { area, edge, fill: inside, round: f32::from(quad.corner_radii.top_left) });
            from = to;
        }
    }

    fn sign(&mut self, foot: Point<Pixels>, em: Pixels, color: Hsla, sign: &Sign) {
        let face = self.face(sign);
        let link = sign.link.map(|to| {
            self.all.made.links.iter().position(|l| **l == **to).unwrap_or_else(|| {
                self.all.made.links.push(to.to_string());
                self.all.made.links.len() - 1
            })
        });
        let (x, y, size, ink) = (f32::from(foot.x), f32::from(foot.y), f32::from(em), ink(color));
        let (page, down) = self.spot(y);
        let (part, y, after) = (self.part(link), y + down, x + f32::from(sign.advance));
        // It goes on with the signs before it, where it is one of them.
        let last = self
            .all
            .made
            .pages
            .get_mut(page)
            .and_then(|p| if self.is_number { p.number.last_mut() } else { p.marks.last_mut().filter(|m| m.0 == part).map(|m| &mut m.1) });
        if let Some(Mark::Words { end, face: f, foot, ink: i, signs, size: s, text }) = last
            && (*f, *i) == (face, ink)
            && (*s - size).abs() < 0.01
            && (*foot - y).abs() < 0.01
            && let Some(before) = signs.last().map(|s| (s.x, s.says.clone()))
            && x >= before.0 - 0.01
            && x - *end < size
        {
            // A further part of a letter belongs to all of it.
            let says = if sign.says.is_empty() { before.1 } else { text.len()..text.len() + sign.says.len() };
            text.push_str(sign.says);
            signs.push(pdf::Sign { id: sign.id.0, says, x });
            *end = end.max(after);
            return;
        }
        let signs = vec![pdf::Sign { id: sign.id.0, says: 0..sign.says.len(), x }];
        self.put(page, part, Mark::Words { end: after, face, foot: y, ink, signs, size, text: sign.says.to_owned() });
    }

    fn stroke(&mut self, points: &[Point<Pixels>], wide: Pixels, color: Hsla) {
        let Some(first) = points.first() else { return };
        let (page, down) = self.spot(first.y.into());
        let points = points.iter().map(|p| (f32::from(p.x), f32::from(p.y) + down)).collect();
        let part = self.part(None).filter(|p| p.label);
        self.put(page, part, Mark::Line { ink: ink(color), points, wide: wide.into() });
    }

    fn path(&mut self, steps: &[iceoff_chart::Step], wide: Option<Pixels>, color: Hsla) {
        use iceoff_chart::Step;
        let y = steps.iter().find_map(|s| if let Step::Go(_, y) = s { Some(*y) } else { None });
        let (page, down) = self.spot(y.unwrap_or_default());
        let steps = steps.iter().map(|s| step(&Affine::moved(0., down).step(s)));
        let mark = Mark::Shape { ink: ink(color), steps: steps.collect(), wide: wide.map(f32::from) };
        self.put(page, self.part(None), mark);
    }

    fn points(&mut self, b: Bounds<Pixels>, pot: &Arc<Pot>) {
        let made = &mut self.all.made.pictures;
        let k = *self.all.pots.entry(pot.key).or_insert_with(|| {
            made.push(pdf::Picture::Points { high: pot.points.high, points: pot.points.all.clone(), wide: pot.points.wide });
            made.len() - 1
        });
        let (page, down) = self.spot(b.center().y.into());
        let area = pdf::Area { h: b.size.height.into(), w: b.size.width.into(), x: b.left().into(), y: f32::from(b.top()) + down };
        self.put(page, self.part(None), Mark::Picture { area, picture: k, round: 0. });
    }

    fn blend(&mut self, steps: &[iceoff_chart::Step], b: &Blended) -> bool {
        let at = |x: f32, y: f32| b.to.at(x, y);
        let (w, h) = b.size;
        let run = match b.how {
            // Bent to the corners, or stretched, it is not straight across any more.
            How::Line(deg, bent) if !bent || (w - h).abs() < 0.5 || deg % 90. == 0. => {
                let (s, c) = deg.to_radians().sin_cos();
                let half = ((w * c).abs() + (h * s).abs()) / 2.;
                pdf::Run::Line(at(w / 2. - c * half, h / 2. - s * half), at(w / 2. + c * half, h / 2. + s * half))
            }
            How::Round([l, t, r, u]) => {
                let (cx, cy) = ((l + r) / 2. * w, (t + u) / 2. * h);
                let far = [(0., 0.), (w, 0.), (0., h), (w, h)].iter().map(|p| (p.0 - cx).hypot(p.1 - cy)).fold(0., f32::max);
                pdf::Run::Round(at(cx, cy), far * b.to.size())
            }
            _ => return false,
        };
        let (page, _) = self.spot(0.);
        let steps = steps.iter().map(step).collect();
        let stops = b.stops.iter().map(|(p, i)| (*p, Ink { a: i.a, b: i.b, g: i.g, r: i.r })).collect();
        self.put(page, self.part(None), Mark::Blend { run, steps, stops });
        true
    }

    fn turned(&mut self, by: Affine, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        let (page, _) = self.spot(0.);
        self.put(page, None, Mark::Turned(Some(by.0)));
        paint(self);
        self.put(page, None, Mark::Turned(None));
    }

    fn within(&mut self, b: Bounds<Pixels>, paint: &mut dyn FnMut(&mut dyn Canvas)) {
        let (page, down) = self.spot(b.top().into());
        let area = pdf::Area { h: b.size.height.into(), w: b.size.width.into(), x: b.left().into(), y: f32::from(b.top()) + down };
        self.put(page, None, Mark::Within(Some(area)));
        paint(self);
        self.put(page, None, Mark::Within(None));
    }

    fn picture(&mut self, b: Bounds<Pixels>, round: Pixels, picture: &Picture) {
        let made = &mut self.all.made.pictures;
        let k = *self.all.pictures.entry(Arc::as_ptr(picture.file) as usize).or_insert_with(|| {
            made.push(as_it_came(picture.file));
            made.len() - 1
        });
        let (page, down) = self.spot(b.center().y.into());
        let area = pdf::Area { h: b.size.height.into(), w: b.size.width.into(), x: b.left().into(), y: f32::from(b.top()) + down };
        self.put(page, self.part(None), Mark::Picture { area, picture: k, round: round.into() });
    }

    fn slot(&mut self, slot: usize) {
        self.slot = slot;
    }

    fn shows(&mut self, what: Option<&str>) {
        match what {
            Some(says) => {
                self.back = self.block;
                (self.block, self.slot) = (self.all.made.blocks.len(), 0);
                self.all.made.blocks.push(Kind::Picture(Some(says.to_owned()).filter(|s| !s.is_empty())));
            }
            None => self.block = self.back,
        }
    }

    fn piece(&mut self, what: Piece) {
        (self.block, self.slot) = (self.all.made.blocks.len(), 0);
        self.all.made.blocks.push(match what {
            Piece::Heading(says) => Kind::Heading(1, says.to_owned()),
            Piece::Words => Kind::Text,
            Piece::Table { columns, head } => Kind::Table { columns, head },
        });
    }

    fn apart(&mut self, is: bool) {
        self.apart = is;
    }
}

/// A picture as its own file has it, which is the smallest it can be, unless a PDF would show it wrong.
fn as_it_came(file: &Arc<Vec<u8>>) -> pdf::Picture {
    let upright = crate::clip::is_upright(file);
    match image::guess_format(file) {
        Ok(image::ImageFormat::Jpeg) if upright => pdf::Picture::Jpeg(file.clone()),
        Ok(image::ImageFormat::Png) if upright => pdf::Picture::Png(file.clone()),
        _ => match crate::clip::points_of(file) {
            Some(p) => pdf::Picture::Points { high: p.height(), wide: p.width(), points: p.into_raw() },
            None => pdf::Picture::Points { high: 1, points: vec![0; 4], wide: 1 },
        },
    }
}

/// The language most of a document is in, as far as its letters tell.
pub fn language<'a>(words: impl Iterator<Item = &'a str>) -> String {
    let (mut kana, mut hangul, mut han, mut other) = (0, 0, 0, 0);
    for c in words.flat_map(str::chars).take(20_000) {
        match c {
            '\u{3040}'..='\u{30ff}' => kana += 1,
            '\u{ac00}'..='\u{d7af}' => hangul += 1,
            '\u{4e00}'..='\u{9fff}' => han += 1,
            _ if c.is_alphabetic() => other += 1,
            _ => {}
        }
    }
    let here = words::locale();
    let or = |is: &[&str], else_: &str| if is.iter().any(|p| here.starts_with(p)) { here.clone() } else { else_.to_owned() };
    match () {
        () if kana * 8 > han && kana > 0 => or(&["ja"], "ja"),
        () if hangul > han => or(&["ko"], "ko"),
        () if han * 3 > other => or(&["zh"], "zh-Hant"),
        () if here.is_empty() || ["zh", "ja", "ko"].iter().any(|p| here.starts_with(p)) => "en".into(),
        () => here,
    }
}

/// A document laid out on pages, with all that is needed to write the file.
pub struct Draft {
    made: pdf::Pages,
    used: Vec<Used>,
}

impl Draft {
    /// `id` tells the document from others.
    pub fn of(blocks: Vec<Block>, id: String, window: &Window) -> Self {
        let leaf = Leaf::here();
        let language = language(blocks.iter().flat_map(|b| (0..b.slots()).map(|s| b.words(s).text())));
        let title = crate::store::title(blocks.iter());
        let editor = Editor::new(blocks);
        let mut sheet = Sheet::default();
        sheet.sync(&editor, COLUMN, true);
        sheet.lay_more(window, || false);
        sheet.paginate();
        let count = sheet.pages.len() + 1;
        let margins = leaf.margins(sheet.fit);
        let step = leaf.step * sheet.fit.size;
        let light = Light::paper();
        let named = editor.blocks().iter().any(|b| b.as_para().is_some_and(|p| p.role == Role::Title));
        let kinds = editor.blocks().iter().map(|b| kind(b, named)).collect();
        let made = pdf::Pages {
            blocks: kinds,
            id,
            language,
            pages: vec![pdf::Page::default(); count],
            size: leaf.size,
            step,
            title,
            ..pdf::Pages::default()
        };
        let mut all = Making { made, ..Making::default() };
        let mut to = Leaves { margins, turns: &sheet.pages, ..Leaves::new(&mut all, window) };
        let origin = At::plain(point(px(margins.0), px(0.)));
        for (i, r) in sheet.rows.iter().enumerate() {
            let Some(shown) = &r.shown else { continue };
            (to.block, to.slot) = (i, 0);
            let at = origin.to(0., r.top);
            for (s, (x, y, words)) in shown.slots.iter().enumerate() {
                to.slot = s;
                words.paint_back(at.to(*x, *y), &light, &mut to);
            }
            to.slot = 0;
            paint_block((&sheet.rows, i), shown, COLUMN, at, &light, None, &mut to);
            if let (Some(Role::Heading(n)), false) = (r.block.as_para().map(|p| p.role), r.block.is_empty()) {
                let (page, down) = to.spot(r.top);
                to.all.made.chapters.push(pdf::Chapter {
                    depth: n - 1,
                    name: r.block.words(0).text().replace('\t', "  "),
                    page,
                    y: r.top + down - 12.,
                });
            }
        }
        to.apart = true;
        for (k, turn) in sheet.pages.iter().enumerate() {
            if let Some(shown) = turn.head.and_then(|(i, _)| sheet.rows[i].shown.as_ref()) {
                to.fixed = Some((k + 1, margins.1));
                paint_head(shown, COLUMN, origin, &light, &mut to);
            }
        }
        to.is_number = true;
        for page in 0..if count > 1 { count } else { 0 } {
            to.fixed = Some((page, 0.));
            let words = small(&format!("{} / {count}", page + 1), 12.5, FontWeight::NORMAL, window);
            let (x, y) = ((leaf.size.0 / step - words.end_of(0)) / 2., leaf.size.1 / step - margins.1 / 2. - 10.);
            words.paint(At::plain(point(px(x), px(y))), light.soft, &light, &mut to);
        }
        all.done()
    }

    pub fn pages(&self) -> usize {
        self.made.pages.len()
    }

    /// The file. It may take a moment, and wants no window.
    pub fn write(mut self) -> anyhow::Result<Vec<u8>> {
        let mut found = Files::default();
        for (k, u) in self.used.iter().enumerate() {
            let (face, other) = match u.ours {
                Some(file) => (pdf::Face { file: Arc::new(file), index: 0 }, None),
                None => found.of(u),
            };
            self.made.faces.push(face);
            // Another typeface has its signs in another order.
            let Some(other) = other else { continue };
            let marks = self.made.pages.iter_mut().flat_map(|p| p.marks.iter_mut().map(|m| &mut m.1).chain(&mut p.number));
            for mark in marks {
                if let Mark::Words { face, signs, .. } = mark
                    && *face == k
                {
                    signs.iter_mut().for_each(|s| s.id = other.get(&s.id).copied().unwrap_or(0));
                }
            }
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        pdf::write(&self.made, now)
    }
}

/// What a block is to a program that reads the file. Under a title, chapters are one step further down.
fn kind(block: &Block, named: bool) -> Kind {
    match block {
        Block::Para(p) => match p.role {
            Role::Title => Kind::Heading(1, p.words.text().to_owned()),
            Role::Heading(n) => Kind::Heading(n + u8::from(named), p.words.text().to_owned()),
            Role::Body => Kind::Text,
            Role::Quote => Kind::Quote,
            Role::Bullet | Role::Task(_) => Kind::Item { depth: p.depth, numbered: false },
            Role::Number => Kind::Item { depth: p.depth, numbered: true },
        },
        Block::Picture(p) => Kind::Picture(Some(p.caption.text().to_owned()).filter(|t| !t.is_empty())),
        Block::Table(t) => Kind::Table { columns: t.columns(), head: t.head },
    }
}

/// The typefaces of the computer, read only when one of them is needed.
#[derive(Default)]
struct Files(Option<fontdb::Database>);

type Ids = HashMap<u32, u32>;

impl Files {
    /// The file a typeface came from, or else one that has the same letters, with the signs it has for them.
    fn of(&mut self, u: &Used) -> (pdf::Face, Option<Ids>) {
        let same = |f: &ttf_parser::Face| {
            !u.known_by.is_empty() && u.known_by.iter().all(|(c, id)| f.glyph_index(*c).is_some_and(|g| u32::from(g.0) == *id))
        };
        let ours = HANS.iter().chain(&INTERS);
        let mut ours: Vec<&'static [u8]> = ours.copied().filter(|f| ttf_parser::Face::parse(f, 0).is_ok_and(|f| same(&f))).collect();
        if !ours.is_empty() && u.named.is_none() {
            let file = ours.swap_remove(if u.heavy { ours.len() - 1 } else { 0 });
            return (pdf::Face { file: Arc::new(file), index: 0 }, None);
        }
        let all = self.0.get_or_insert_with(|| {
            let mut all = fontdb::Database::new();
            all.load_system_fonts();
            all
        });
        // The one that was asked for, if it is on this computer.
        let named = u.named.as_ref().and_then(|font| {
            all.query(&fontdb::Query {
                families: &[fontdb::Family::Name(&font.family)],
                stretch: fontdb::Stretch::Normal,
                style: if font.style == FontStyle::Normal { fontdb::Style::Normal } else { fontdb::Style::Italic },
                weight: fontdb::Weight(font.weight.0 as u16),
            })
        });
        let is_same = |id: &fontdb::ID| {
            u.known_by.is_empty() || all.with_face_data(*id, |f, i| ttf_parser::Face::parse(f, i).is_ok_and(|f| same(&f))) == Some(true)
        };
        if let Some((file, index)) = named.filter(is_same).and_then(|id| all.with_face_data(id, |file, index| (Arc::new(file.to_vec()), index))) {
            return (pdf::Face { file, index }, None);
        }
        let want = if u.heavy { 700 } else { 400 };
        let mut faces: Vec<_> = all.faces().filter(|f| f.style == fontdb::Style::Normal).map(|f| (f.weight.0.abs_diff(want), f.id)).collect();
        faces.sort_by_key(|f| f.0);
        let of = |id: fontdb::ID, ids: Option<Ids>| {
            let file = all.with_face_data(id, |file, index| (Arc::new(file.to_vec()), index))?;
            Some((pdf::Face { file: file.0, index: file.1 }, ids))
        };
        let find = |is: &dyn Fn(&ttf_parser::Face) -> bool| {
            faces.iter().map(|f| f.1).find(|id| all.with_face_data(*id, |f, i| ttf_parser::Face::parse(f, i).is_ok_and(|f| is(&f))).unwrap_or(false))
        };
        let emoji = || all.faces().find(|f| u.emoji && f.families.iter().any(|n| n.0.ends_with("Emoji"))).map(|f| f.id);
        if let Some(found) = find(&same).or_else(emoji).and_then(|id| of(id, None)) {
            return found;
        }
        let has = |f: &ttf_parser::Face| u.known_by.iter().all(|b| f.glyph_index(b.0).is_some());
        let ids = |id: fontdb::ID| {
            let signs = |f: ttf_parser::Face| u.known_by.iter().filter_map(|(c, id)| Some((*id, u32::from(f.glyph_index(*c)?.0)))).collect();
            all.with_face_data(id, |f, i| ttf_parser::Face::parse(f, i).ok().map(signs)).flatten()
        };
        // Better an empty box than a wrong letter.
        let none = || (pdf::Face { file: Arc::new(INTERS[0]), index: 0 }, Some(Ids::new()));
        find(&has).and_then(|id| of(id, Some(ids(id)?))).unwrap_or_else(none)
    }
}
