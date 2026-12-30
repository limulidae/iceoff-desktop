//! Words in a shape made visible: measured by their typefaces, broken into lines, and put where the shape wants them.

use std::ops::Range;
use std::sync::Arc;

use gpui::{FontId, GlyphId, Hsla, TextRun, Window, fill, px};
use iceoff_slides::{Align, Anchor, Body, Caps, Dot, Fill, Fit, Gap, Ink, Look, Palette, Para, Room, Set, Slot, Spot, TURN, Theme, Way};
use iceoff_typeset::{Kind, Letter, Rules};

use super::fonts;
use crate::canvas::{Canvas, Sign, hsla};
use crate::set::At;

/// What a page gives to the words on it.
#[derive(Clone)]
pub struct Page {
    pub theme: Arc<Theme>,
    pub palette: Palette,
    /// Which one it is, and what the day is called.
    pub number: String,
    /// Between Chinese and Latin there is some air, and headings have lines of about the same length: where iceoff sets it itself.
    pub fine: bool,
}

/// From here on a sign belongs to what stands before a point.
const MARK: usize = usize::MAX / 2;

struct Glyph {
    font: FontId,
    id: GlyphId,
    x: f32,
    y: f32,
    em: f32,
    ink: Hsla,
    emoji: bool,
    heavy: bool,
    /// What it says, in the letters that are seen, and to which paragraph it belongs.
    para: usize,
    says: Range<usize>,
    advance: f32,
}

/// A line, with where it is in its box.
#[derive(Clone, Debug)]
pub struct Row {
    pub para: usize,
    /// The letters of the paragraph's own text on it.
    pub range: Range<usize>,
    pub top: f32,
    pub high: f32,
    pub base: f32,
    pub left: f32,
    pub width: f32,
    /// Which places there are for the caret: where in the text, and how far to the right.
    stops: Vec<(usize, f32)>,
    /// How large its letters are.
    em: f32,
}

/// A stretch under which, through which or behind which something is painted.
struct Band {
    left: f32,
    width: f32,
    base: f32,
    em: f32,
    ink: Hsla,
    para: usize,
    what: What,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Under,
    Through,
    Behind,
}

/// Where a mark that is a picture stands, its file, and before which paragraph.
pub type PictureMark = ([f32; 4], Arc<Vec<u8>>, usize);

pub struct Text {
    glyphs: Vec<Glyph>,
    pub rows: Vec<Row>,
    bands: Vec<Band>,
    /// What the paragraphs show, which is not always what is written in them.
    shown: Vec<String>,
    /// What stands before points.
    marks: Vec<(usize, String)>,
    /// The box the words stand in, inside its shape, before any turning: left, top, width, height.
    pub frame: [f32; 4],
    /// From the first line's top to the last one's foot, and as wide as the widest line.
    pub high: f32,
    pub wide: f32,
    /// How much smaller all of it was made.
    pub scale: f32,
    /// How much less there is between its lines.
    pub less: f32,
    pictures: Vec<PictureMark>,
    pub way: Way,
}

/// How a paragraph's letters are measured.
struct Measured {
    letters: Vec<Letter>,
    /// Up and down from the foot of each letter, and how large it is.
    size: Vec<(f32, f32, f32)>,
    /// Signs of each letter: which one, and how far from the letter's place.
    signs: Vec<(usize, Glyph)>,
    looks: Vec<(Range<usize>, Arc<Look>)>,
}

fn ink_of(l: &Look, p: &Page) -> Hsla {
    let link = l.link.is_some();
    hsla(match &l.ink {
        _ if link => p.palette.get(Slot::Link),
        Some(Fill::Solid(c)) => c.ink(&p.palette),
        Some(Fill::Blend(b)) => {
            let stops: Vec<(f32, Ink)> = b.stops.iter().map(|(at, c)| (*at, c.ink(&p.palette))).collect();
            super::raster::at(&stops, 0.4)
        }
        Some(Fill::Pattern(_, c, _)) => c.ink(&p.palette),
        Some(Fill::None) => Ink { a: 0., ..Ink::BLACK },
        _ => p.palette.get(Slot::Text),
    })
}

/// How far a typeface reaches up and down for one line.
fn reach(font: FontId, em: f32, window: &Window) -> (f32, f32) {
    let sys = window.text_system();
    let (up, down) = (f32::from(sys.ascent(font, px(em))), f32::from(sys.descent(font, px(em))).abs());
    let all = up + down;
    if all > 1.36 * em {
        // Typefaces for Chinese often leave far more room than anybody sets lines with.
        return (1.03 * em, 0.27 * em);
    }
    // What they want between lines is not told; those that say little want more.
    let gap = if all < 1.08 * em { 1.2 * em - all } else { (1.15 * em - all).max(0.) };
    (up + gap, down)
}

impl Measured {
    /// `lead` is what stands before the first letter.
    fn new(text: &str, range: Range<usize>, runs: &[(Range<usize>, Arc<Look>)], lead: f32, scale: f32, page: &Page, window: &Window) -> Self {
        let sys = window.text_system();
        let mut made = Self { letters: vec![], looks: vec![], signs: vec![], size: vec![] };
        // Something as wide as the first line begins further in than the others.
        made.letters.push(Letter { advance: lead, at: range.start, blank: (0., 0.), em: 1., kind: Kind::Other });
        made.size.push((0., 0., 0.));
        for (r, look) in runs {
            let r = r.start.max(range.start)..r.end.min(range.end);
            if r.is_empty() {
                continue;
            }
            made.looks.push((r.clone(), look.clone()));
            let small = look.lift.is_some_and(|l| l != 0.);
            let em = (look.size.unwrap_or(18.) * scale * if small { 0.66 } else { 1. }).max(0.5);
            let lift = look.lift.unwrap_or(0.) * look.size.unwrap_or(18.) * scale;
            // Capitals take as many bytes as what they are made of, or stay what they are.
            let raised = |c: char| {
                let mut up = c.to_uppercase();
                match (up.next(), up.next()) {
                    (Some(u), None) if u.len_utf8() == c.len_utf8() => u,
                    _ => c,
                }
            };
            let caps = look.caps.unwrap_or(Caps::None);
            let own: String = text[r.clone()].chars().map(|c| if caps == Caps::None { c } else { raised(c) }).collect();
            let mut runs: Vec<TextRun> = vec![];
            for (i, c) in own.char_indices() {
                let font = fonts::font(look, fonts::wide_at(text, r.start + i, c), &page.theme, window);
                let len = c.len_utf8();
                match runs.last_mut() {
                    Some(l) if l.font == font => l.len += len,
                    _ => runs.push(TextRun { background_color: None, color: gpui::black(), font, len, strikethrough: None, underline: None }),
                }
            }
            let line = sys.layout_line(own.clone(), px(em), &runs, None);
            let mut found: Vec<(usize, FontId, &gpui::ShapedGlyph)> =
                line.runs.iter().flat_map(|r| r.glyphs.iter().map(move |g| (g.index, r.font_id, g))).collect();
            found.sort_by_key(|g| g.0);
            let ink = ink_of(look, page);
            let apart = look.apart.unwrap_or(0.) * scale;
            let mut i = 0;
            while i < found.len() {
                let (at, font, first) = found[i];
                let n = found[i..].iter().take_while(|g| g.0 == at).count();
                let x = f32::from(first.position.x);
                let next = found.get(i + n).map_or(f32::from(line.width), |g| f32::from(g.2.position.x));
                let end = found.get(i + n).map_or(own.len(), |g| g.0);
                let c = own[at..].chars().next().unwrap_or(' ');
                let (up, down) = reach(font, em, window);
                for g in &found[i..i + n] {
                    made.signs.push((
                        made.letters.len(),
                        Glyph {
                            advance: 0.,
                            em,
                            emoji: g.2.is_emoji,
                            font: g.1,
                            heavy: look.bold.unwrap_or(false),
                            id: g.2.id,
                            ink,
                            para: 0,
                            says: r.start + at..r.start + end,
                            x: f32::from(g.2.position.x) - x,
                            y: f32::from(g.2.position.y) - lift,
                        },
                    ));
                }
                let kind = if c == '\t' { Kind::Other } else { Kind::of(c) };
                let blank = if page.fine && matches!(kind, Kind::Open | Kind::Close | Kind::Stop) {
                    let advance = next - x;
                    sys.typographic_bounds(font, px(em), c)
                        .map_or((0., 0.), |b| (f32::from(b.origin.x).max(0.), (advance - f32::from(b.origin.x + b.size.width)).max(0.)))
                } else {
                    (0., 0.)
                };
                made.letters.push(Letter { advance: (next - x).abs() + apart, at: r.start + at, blank, em, kind });
                made.size.push((up + lift.max(0.), down + (-lift).max(0.), em));
                i += n;
            }
        }
        made
    }
}

/// How large a paragraph's own letters are where it has none.
fn size_of(body: &Body, p: &Para) -> f32 {
    body.look_of(p, &p.end).size.unwrap_or(18.)
}

fn gap(g: Option<Gap>, em: f32, scale: f32) -> f32 {
    match g {
        Some(Gap::Part(p)) => p * em * 1.2,
        Some(Gap::Points(p)) => p * scale,
        None => 0.,
    }
}

impl Text {
    /// Sets words into a shape that leaves them so much room: left, top, width, height.
    pub fn new(body: &Body, room: [f32; 4], page: &Page, window: &Window) -> Self {
        let r = &body.room;
        let turned = matches!(r.way, Way::Right | Way::Left | Way::Down);
        let [l, t, rr, b] = r.pad;
        let frame = [room[0] + l, room[1] + t, (room[2] - l - rr).max(1.), (room[3] - t - b).max(0.)];
        let (w, h) = if turned { (frame[3], frame[2]) } else { (frame[2], frame[3]) };
        let w = if r.way == Way::Stacked { size_of(body, &body.paras[0]) * 1.05 } else { w };
        let (scale, less) = match r.fit {
            Fit::Shrink(s, l) => (s, l),
            _ => (1., 0.),
        };
        let mut made = Self::set(body, (w, h), scale, less, page, window);
        // Another typeface may need more room than the one it was made with.
        if matches!(r.fit, Fit::Shrink(..)) {
            let mut k = scale;
            while made.high > h + 1. && k > 0.26 {
                k -= 0.05;
                made = Self::set(body, (w, h), k, less.max(if k < 0.95 { 0.1 } else { 0. }), page, window);
            }
        }
        made.frame = frame;
        made.way = r.way;
        made.stand(r, w, h);
        made
    }

    /// Up, in the middle or down.
    fn stand(&mut self, r: &Room, w: f32, h: f32) {
        let down = match r.anchor {
            Anchor::Top => 0.,
            Anchor::Middle => (h - self.high) / 2.,
            Anchor::Bottom => h - self.high,
        };
        // Without a width of their own, lines stand around the middle of the box they were set for.
        let right = if r.centred && self.wide < w && r.wraps {
            let left = self.rows.iter().map(|r| r.left).fold(f32::MAX, f32::min);
            (w - self.wide) / 2. - left.min(w)
        } else {
            0.
        };
        self.shift(right, down);
    }

    fn shift(&mut self, x: f32, y: f32) {
        for g in &mut self.glyphs {
            g.x += x;
            g.y += y;
        }
        for r in &mut self.rows {
            r.left += x;
            r.top += y;
            r.base += y;
            r.stops.iter_mut().for_each(|s| s.1 += x);
        }
        for b in &mut self.bands {
            b.left += x;
            b.base += y;
        }
        for p in &mut self.pictures {
            p.0[0] += x;
            p.0[1] += y;
        }
    }

    #[expect(clippy::too_many_lines, reason = "one paragraph after the other")]
    fn set(body: &Body, (w, h): (f32, f32), scale: f32, less: f32, page: &Page, window: &Window) -> Self {
        let columns = f32::from(body.room.columns.max(1));
        let width = ((w - body.room.between * (columns - 1.)) / columns).max(1.);
        let wraps = body.room.wraps;
        let mut made = Self {
            bands: vec![],
            frame: [0.; 4],
            glyphs: vec![],
            marks: vec![],
            high: 0.,
            pictures: vec![],
            rows: vec![],
            scale,
            less,
            shown: vec![],
            way: Way::Across,
            wide: 0.,
        };
        let mut y = 0.;
        // How far each step has counted.
        let mut counts: [Option<u32>; 9] = [None; 9];
        for (i, p) in body.paras.iter().enumerate() {
            let set = body.set_of(p);
            let level = usize::from(p.level).min(8);
            let (text, runs, pieces) = shown(body, p, page);
            let em = runs.first().map_or_else(|| size_of(body, p), |r| r.1.size.unwrap_or(18.)) * scale;
            if i > 0 {
                y += gap(set.before, em, scale);
            }
            let dot = dot(&set, &text, level, &mut counts);
            let (left, first) = (set.left.unwrap_or(0.) * scale, set.first.unwrap_or(0.) * scale);
            let first_look = Arc::new(runs.first().map_or_else(|| body.look_of(p, &p.end), |r| (*r.1).clone()));
            let mark = match &dot {
                Some(Mark::Text(t)) => {
                    let size = match set.dot_size {
                        Some(Gap::Part(k)) => first_look.size.unwrap_or(18.) * k.clamp(0.2, 4.),
                        Some(Gap::Points(p)) => p,
                        None => first_look.size.unwrap_or(18.),
                    };
                    let ink = set.dot_ink.clone().flatten().map(Fill::Solid).or_else(|| first_look.ink.clone());
                    let look = Look { ink, lift: None, link: None, mark: None, size: Some(size), strike: None, under: None, ..(*first_look).clone() };
                    let look = match set.dot_font.as_ref().and_then(|f| f.as_ref()) {
                        Some(f) if !matches!(&**f, "Wingdings" | "Symbol" | "Webdings" | "Wingdings 2" | "Wingdings 3") => {
                            Look { bold: None, east: Some(f.clone()), italic: None, latin: Some(f.clone()), ..look }
                        }
                        Some(_) => Look { bold: None, italic: None, latin: Some(crate::look::FAMILY.into()), ..look },
                        None => look,
                    };
                    let n = t.len();
                    Some(Measured::new(t, 0..n, &[(0..n, Arc::new(look))], 0., scale, page, window))
                }
                _ => None,
            };
            let mark_wide = match (&mark, &dot) {
                (Some(m), _) => m.letters.iter().map(|l| l.advance).sum::<f32>(),
                (_, Some(Mark::Picture(_))) => em,
                _ => 0.,
            };
            // The words of a point begin where the other lines do, unless its mark needs more room.
            let lead = if dot.is_some() { if first < 0. && mark_wide <= -first + 0.5 { 0. } else { first + mark_wide + em * 0.25 } } else { first };
            let right = set.right.unwrap_or(0.) * scale;
            let room = if wraps { (width - left - right).max(em) } else { 1.0e6 };
            let mut from = 0;
            for piece in text.split_inclusive(TURN) {
                let range = from..from + piece.trim_end_matches(TURN).len();
                let is_first = from == 0;
                from += piece.len();
                made.lines(
                    (&text, range, &runs, &pieces),
                    i,
                    (left, if is_first { lead } else { 0. }, room, width),
                    (&set, em, scale, less),
                    &mut y,
                    page,
                    window,
                );
            }
            if text.is_empty() || text.ends_with(TURN) {
                let n = text.len();
                let lead = if text.is_empty() { lead } else { 0. };
                made.lines((&text, n..n, &runs, &pieces), i, (left, lead, room, width), (&set, em, scale, less), &mut y, page, window);
            }
            // The mark stands on the first line.
            if let Some(row) = made.rows.iter().find(|r| r.para == i) {
                let (base, begin) = (row.base, row.left - lead + first);
                if let Some(m) = mark {
                    let mut x = begin;
                    let mut before = 0;
                    for (k, mut g) in m.signs {
                        x += m.letters[before..k].iter().map(|l| l.advance).sum::<f32>();
                        before = k;
                        (g.x, g.y) = (g.x + x, g.y + base);
                        g.para = MARK + made.marks.len();
                        made.glyphs.push(g);
                    }
                    if let Some(Mark::Text(t)) = dot {
                        made.marks.push((i, t));
                    }
                } else if let Some(Mark::Picture(file)) = &dot {
                    made.pictures.push(([begin, base - em * 0.78, em * 0.8, em * 0.8], file.clone(), i));
                }
            }
            if i + 1 < body.paras.len() {
                y += gap(set.after, em, scale);
            }
            made.shown.push(text);
        }
        made.high = y;
        if columns > 1. && y > h {
            made.flow(columns as usize, width + body.room.between, h.max(y / columns));
        }
        let (a, b) = made.rows.iter().fold((f32::MAX, 0f32), |a, r| (a.0.min(r.left), a.1.max(r.left + r.width)));
        made.wide = if a > b { 0. } else { b - a };
        made
    }

    /// Lines that find no more room in a column go on in the next.
    fn flow(&mut self, columns: usize, step: f32, high: f32) {
        let mut from = 0.;
        let mut column = 0;
        let mut cuts: Vec<(f32, usize, f32)> = vec![(0., 0, 0.)];
        for r in &self.rows {
            if r.top + r.high - from > high + 0.5 && column + 1 < columns {
                column += 1;
                from = r.top;
                cuts.push((r.top, column, from));
            }
        }
        let of = |y: f32| *cuts.iter().rev().find(|c| y >= c.0 - 0.01).unwrap_or(&cuts[0]);
        for g in &mut self.glyphs {
            // A sign is where its foot is, which is below its line's top.
            let c = of(g.y - 0.5);
            (g.x, g.y) = (g.x + step * c.1 as f32, g.y - c.2);
        }
        for b in &mut self.bands {
            let c = of(b.base - 0.5);
            (b.left, b.base) = (b.left + step * c.1 as f32, b.base - c.2);
        }
        for r in &mut self.rows {
            let c = of(r.top);
            (r.left, r.top, r.base) = (r.left + step * c.1 as f32, r.top - c.2, r.base - c.2);
            r.stops.iter_mut().for_each(|s| s.1 += step * c.1 as f32);
        }
        self.high = self.rows.iter().map(|r| r.top + r.high).fold(0., f32::max);
    }

    #[expect(clippy::type_complexity, clippy::too_many_arguments, reason = "they belong together")]
    fn lines(
        &mut self,
        (text, range, runs, pieces): (&str, Range<usize>, &[(Range<usize>, Arc<Look>)], &[(Range<usize>, Range<usize>, bool)]),
        para: usize,
        (left, lead, room, width): (f32, f32, f32, f32),
        (set, em, scale, less): (&Set, f32, f32, f32),
        y: &mut f32,
        page: &Page,
        window: &Window,
    ) {
        let mut m = Measured::new(text, range.clone(), runs, lead, scale, page, window);
        tabs(&mut m, text, set, left, scale);
        let align = set.align.unwrap_or_default();
        let balance = page.fine && align != Align::Both;
        let part = &text[range.clone()];
        // Places are told from the beginning of this part.
        let mut own = m.letters.clone();
        own.iter_mut().for_each(|l| l.at -= range.start);
        let rules = Rules { air: page.fine, balance, fine: page.fine, hang: false, hung: 0, width: room };
        let lines = iceoff_typeset::set(part, &own, rules);
        // What is written, for what is seen.
        let real = |at: usize| {
            let p = pieces.iter().find(|p| p.0.contains(&at)).or(pieces.last());
            p.map_or(at, |(s, r, whole)| if *whole { if at >= s.end { r.end } else { r.start } } else { r.start + (at - s.start).min(r.len()) })
        };
        let mut signs = m.signs.into_iter().peekable();
        let count = lines.lines.len();
        for (k, line) in lines.lines.iter().enumerate() {
            let (mut up, mut down, mut big) = (0f32, 0f32, 0f32);
            for i in line.letters.clone() {
                let s = m.size[i];
                (up, down, big) = (up.max(s.0), down.max(s.1), big.max(s.2));
            }
            if big == 0. {
                // Nothing on it yet: as high as what would be written there.
                let look = runs.last().map(|r| r.1.clone()).unwrap_or_default();
                let font = window.text_system().resolve_font(&fonts::font(&look, false, &page.theme, window));
                (up, down) = reach(font, em, window);
                big = em;
            }
            let (high, base) = match set.line {
                Some(Gap::Points(p)) => (p * scale, p * scale * 0.8),
                g => {
                    let k = if let Some(Gap::Part(k)) = g { (k - less).max(0.1) } else { 1. - less };
                    let all = (up + down) * k;
                    // What is taken away or added is taken from above the letters.
                    (all, all - down * if k < 1. { k.max(0.8) } else { 1. })
                }
            };
            let slack = if room > 1.0e5 { 0. } else { (room - line.width).max(0.) };
            // Words without a width of their own stand around the middle of their box.
            let free = if room > 1.0e5 { width - line.width - left } else { slack };
            let spread = align == Align::Both && k + 1 < count && slack > 0. && slack < room * 0.35;
            let x = left
                + match align {
                    Align::Left | Align::Both => 0.,
                    Align::Middle => free / 2.,
                    Align::Right => free,
                };
            let gaps: Vec<usize> = if spread {
                line.letters.clone().skip(1).filter(|i| matches!(m.letters[i - 1].kind, Kind::Space | Kind::Han | Kind::Stop)).collect()
            } else {
                vec![]
            };
            let each = if gaps.is_empty() { 0. } else { slack / gaps.len() as f32 };
            let more = |i: usize| each * gaps.partition_point(|g| *g <= i) as f32;
            let end = range.start + line.range.end;
            let mut stops: Vec<(usize, f32)> = vec![];
            let skip = usize::from(line.letters.start == 0 && !line.letters.is_empty());
            for i in line.letters.clone().skip(skip) {
                stops.push((real(m.letters[i].at), x + lines.spots[i].x + more(i)));
            }
            let last = if line.letters.len() > skip {
                let i = line.letters.end - 1;
                x + lines.spots[i].x + lines.spots[i].advance + more(i)
            } else {
                x + if skip == 1 { lines.spots.first().map_or(0., |s| s.advance) } else { 0. }
            };
            stops.push((real(end), last));
            stops.dedup_by_key(|s| s.0);
            let first = stops[0].1;
            while signs.peek().is_some_and(|s| line.letters.contains(&s.0)) {
                let Some((i, mut g)) = signs.next() else { break };
                g.x += x + lines.spots[i].draw + more(i);
                g.y += *y + base;
                g.advance = lines.spots[i].advance;
                g.para = para;
                self.glyphs.push(g);
            }
            for (r, look) in &m.looks {
                let inside: Vec<usize> = line.letters.clone().skip(skip).filter(|i| r.contains(&m.letters[*i].at)).collect();
                let (Some(a), Some(b)) = (inside.first(), inside.last()) else { continue };
                let (from, to) = (x + lines.spots[*a].x + more(*a), x + lines.spots[*b].x + lines.spots[*b].advance + more(*b));
                let size = look.size.unwrap_or(18.) * scale;
                let mut band = |what, ink| self.bands.push(Band { base: *y + base, em: size, ink, left: from, para, what, width: to - from });
                if let Some(c) = &look.mark {
                    band(What::Behind, hsla(c.ink(&page.palette)));
                }
                if look.under == Some(true) || look.link.is_some() && look.under != Some(false) {
                    band(What::Under, ink_of(look, page));
                }
                if look.strike == Some(true) {
                    band(What::Through, ink_of(look, page));
                }
            }
            self.rows.push(Row {
                base: *y + base,
                em: big,
                high,
                left: first,
                para,
                range: real(range.start + line.range.start)..real(end),
                stops,
                top: *y,
                width: (last - first).max(0.),
            });
            *y += high;
        }
    }

    /// The line a place is on. A place between two lines is on the second.
    fn row_of(&self, s: Spot) -> usize {
        let own = |r: &&Row| r.para == s.para;
        let from = self.rows.iter().position(|r| own(&r)).unwrap_or(0);
        let n = self.rows.iter().filter(own).count();
        let k = self.rows[from..from + n].iter().rposition(|r| r.range.start <= s.at).unwrap_or(0);
        from + k
    }

    /// Where the caret stands: left, top, and how high it is.
    pub fn caret(&self, s: Spot) -> (f32, f32, f32) {
        let Some(r) = self.rows.get(self.row_of(s)) else { return (0., 0., 12.) };
        let x = r.stops.iter().rev().find(|p| p.0 <= s.at).map_or(r.left, |p| p.1);
        let h = r.em * 1.24;
        (x, r.base - r.em * 0.96, h)
    }

    fn on(&self, k: usize, x: f32) -> Spot {
        let r = &self.rows[k];
        let last = self.rows.get(k + 1).is_none_or(|n| n.para != r.para);
        // Before the letters that end a line that goes on.
        let usable = if last || r.stops.len() < 2 { &r.stops[..] } else { &r.stops[..r.stops.len() - 1] };
        let near = usable.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()));
        Spot { at: near.map_or(r.range.start, |s| s.0), para: r.para }
    }

    pub fn place(&self, x: f32, y: f32) -> Spot {
        if self.rows.is_empty() {
            return Spot::default();
        }
        let has = |r: &Row| y < r.top + r.high && (x >= r.left - 60. || self.rows[0].left > x);
        let k = self.rows.iter().position(has).unwrap_or(self.rows.len() - 1);
        self.on(k, x)
    }

    /// One line up or down, at some distance from the left.
    pub fn step(&self, s: Spot, by: isize, x: f32) -> Option<Spot> {
        let k = self.row_of(s).checked_add_signed(by).filter(|k| *k < self.rows.len())?;
        Some(self.on(k, x))
    }

    /// The beginning or the end of the line.
    pub fn end(&self, s: Spot, last: bool) -> Spot {
        let k = self.row_of(s);
        let r = &self.rows[k];
        if last { self.on(k, 1e6) } else { Spot { at: r.range.start, para: r.para } }
    }

    /// What a stretch covers, a box for each line.
    pub fn areas(&self, range: &Range<Spot>) -> Vec<[f32; 4]> {
        let mut made = vec![];
        for r in &self.rows {
            let (a, b) = (Spot { at: r.range.start, para: r.para }, Spot { at: r.range.end, para: r.para });
            if range.end <= a && !(range.end == a && a == b) || range.start > b || range.start == range.end {
                continue;
            }
            let x = |s: Spot| {
                if s <= a {
                    r.stops[0].1
                } else if s >= b {
                    r.stops[r.stops.len() - 1].1
                } else {
                    r.stops.iter().rev().find(|p| p.0 <= s.at).map_or(r.left, |p| p.1)
                }
            };
            let (from, mut to) = (x(range.start), x(range.end));
            // A line that ends within it shows a little more.
            if range.end > b && range.end.para > r.para && self.rows.iter().rfind(|o| o.para == r.para).is_some_and(|o| o.top == r.top) {
                to += r.em * 0.3;
            }
            if to > from {
                made.push([from, r.top, to - from, r.high]);
            }
        }
        made
    }

    fn says(&self, g: &Glyph) -> &str {
        let of = if g.para >= MARK { self.marks.get(g.para - MARK).map(|m| &m.1) } else { self.shown.get(g.para) };
        of.and_then(|t| t.get(g.says.clone())).unwrap_or_default()
    }

    pub fn paint(&self, at: At, canvas: &mut dyn Canvas) {
        self.paint_some(at, None, canvas);
    }

    /// `only` says which paragraphs are painted, where it is not all of them.
    pub fn paint_some(&self, at: At, only: Option<&[usize]>, canvas: &mut dyn Canvas) {
        let is_in = |para: usize| only.is_none_or(|o| o.contains(&para));
        for b in self.bands.iter().filter(|b| b.what == What::Behind && is_in(b.para)) {
            canvas.quad(fill(at.area(crate::set::Area { h: b.em * 1.2, w: b.width, x: b.left, y: b.base - b.em * 0.94 }), b.ink));
        }
        let mut before: Option<(usize, usize)> = None;
        let of = |g: &Glyph| if g.para >= MARK { self.marks.get(g.para - MARK).map_or(0, |m| m.0) } else { g.para };
        for g in self.glyphs.iter().filter(|g| only.is_none() || is_in(of(g))) {
            let key = (g.para, g.says.start);
            let says = if before == Some(key) { "" } else { self.says(g) };
            before = Some(key);
            if says == "\t" || g.ink.a == 0. {
                continue;
            }
            let sign = Sign { advance: at.len(g.advance), emoji: g.emoji, font: g.font, heavy: g.heavy, id: g.id, link: None, says };
            if self.way == Way::Down && g.em > 0. && is_upright(self.says(g)) {
                // It stands upright in a line that runs down.
                let p = at.point(g.x + g.advance.min(g.em) / 2., g.y - g.em * 0.38);
                let (x, y) = (f32::from(p.x), f32::from(p.y));
                let by = iceoff_slides::Affine::moved(-x, -y).then(iceoff_slides::Affine::turned(-90.)).then(iceoff_slides::Affine::moved(x, y));
                canvas.turned(by, &mut |c| c.sign(at.point(g.x, g.y), at.len(g.em), g.ink, &sign));
                continue;
            }
            canvas.sign(at.point(g.x, g.y), at.len(g.em), g.ink, &sign);
        }
        for b in self.bands.iter().filter(|b| b.what != What::Behind && is_in(b.para)) {
            let thick = (b.em / 16.).max(0.6);
            let y = b.base + if b.what == What::Under { b.em * 0.1 } else { -b.em * 0.3 };
            canvas.quad(fill(at.area(crate::set::Area { h: thick, w: b.width, x: b.left, y }), b.ink));
        }
    }

    /// Marks of points that are pictures: where, and their files.
    pub fn pictures(&self) -> &[PictureMark] {
        &self.pictures
    }
}

fn is_upright(says: &str) -> bool {
    says.chars()
        .next()
        .is_some_and(|c| crate::look::is_wide(c) && !matches!(c, '（' | '）' | '「' | '」' | '《' | '》' | 'ー' | '～' | '〈' | '〉' | '【' | '】'))
}

enum Mark {
    Text(String),
    Picture(Arc<Vec<u8>>),
}

fn dot(set: &Set, text: &str, level: usize, counts: &mut [Option<u32>; 9]) -> Option<Mark> {
    counts[level + 1..].fill(None);
    // Nothing is counted that has no words.
    if text.trim_matches(TURN).is_empty() {
        return None;
    }
    match set.dot.as_ref() {
        Some(Dot::Count(how, from)) => {
            let n = counts[level].map_or(*from, |n| n + 1);
            counts[level] = Some(n);
            Some(Mark::Text(how.write(n)))
        }
        Some(Dot::Sign(s)) => {
            counts[level] = None;
            let font = set.dot_font.as_ref().and_then(|f| f.as_deref());
            Some(Mark::Text(s.chars().map(|c| fonts::sign(font, c)).collect()))
        }
        Some(Dot::Picture(p)) => {
            counts[level] = None;
            Some(Mark::Picture(p.clone()))
        }
        _ => {
            counts[level] = None;
            None
        }
    }
}

/// What a paragraph shows: numbers that are counted say what they are here. With it, how it looks, and which part of it is which of the
/// words that are written.
#[expect(clippy::type_complexity, reason = "they belong together")]
fn shown(body: &Body, p: &Para, page: &Page) -> (String, Vec<(Range<usize>, Arc<Look>)>, Vec<(Range<usize>, Range<usize>, bool)>) {
    let mut text = String::new();
    let (mut looks, mut pieces) = (vec![], vec![]);
    for (r, run) in p.stretches() {
        let from = text.len();
        let counted = match &run.kind {
            iceoff_slides::Kind::Counted(kind, _) if &**kind == "slidenum" => Some(page.number.as_str()),
            iceoff_slides::Kind::Counted(..) => Some(&p.text[r.clone()]),
            _ => None,
        };
        text += counted.unwrap_or(&p.text[r.clone()]);
        looks.push((from..text.len(), Arc::new(body.look_of(p, &run.look))));
        pieces.push((from..text.len(), r, counted.is_some()));
    }
    (text, looks, pieces)
}

/// How wide each tab is, told from where the line would be if it were alone.
fn tabs(m: &mut Measured, text: &str, set: &Set, left: f32, scale: f32) {
    let step = (set.step.unwrap_or(72.) * scale).max(4.);
    let empty = vec![];
    let own: &[(f32, Align)] = set.tabs.as_deref().unwrap_or(&empty);
    let mut x = left;
    for i in 0..m.letters.len() {
        let l = m.letters[i];
        if i > 0 && text[l.at..].starts_with('\t') {
            let rest: f32 = m.letters[i + 1..].iter().take_while(|l| !text[l.at..].starts_with('\t')).map(|l| l.advance).sum();
            let stop = own.iter().find(|t| t.0 * scale > x + 0.5);
            let to = match stop {
                Some((at, Align::Right)) => (at * scale - rest).max(x + 1.),
                Some((at, Align::Middle)) => (at * scale - rest / 2.).max(x + 1.),
                Some((at, _)) => at * scale,
                None => ((x + 0.5) / step).floor() * step + step,
            };
            m.letters[i].advance = to - x;
        }
        x += m.letters[i].advance;
    }
}
