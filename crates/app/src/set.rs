//! Words made visible: measured by their fonts, set in lines, and painted.

use std::ops::Range;

use gpui::{Bounds, FontId, FontWeight, GlyphId, Hsla, Pixels, Point, TextRun, Window, fill, point, px, size};
use iceoff_doc::Rich;
use iceoff_typeset::{Kind, Letter, Lines, Rules};

use crate::canvas::{Canvas, Sign};
use crate::look::{Light, Setting, face, is_wide, wide_face};

/// A rectangle in the sheet's own measure.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn moved(self, x: f32, y: f32) -> Self {
        Self { x: self.x + x, y: self.y + y, ..self }
    }

    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// Where the sheet's own measure begins in the window, and how large it is shown.
#[derive(Clone, Copy)]
pub struct At {
    pub origin: Point<Pixels>,
    pub zoom: f32,
}

impl At {
    /// For what is not part of the sheet: always its own size.
    pub fn plain(origin: Point<Pixels>) -> Self {
        Self { origin, zoom: 1. }
    }

    pub fn len(self, long: f32) -> Pixels {
        px(long * self.zoom)
    }

    pub fn point(self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(self.len(x), self.len(y))
    }

    pub fn to(self, x: f32, y: f32) -> Self {
        Self { origin: self.point(x, y), ..self }
    }

    pub fn area(self, a: Area) -> Bounds<Pixels> {
        Bounds::new(self.point(a.x, a.y), size(self.len(a.w), self.len(a.h)))
    }
}

/// A drawn sign, and the letter it belongs to.
struct Glyph {
    letter: usize,
    /// Its size beside the others'.
    size: f32,
    font: FontId,
    id: GlyphId,
    off: Point<Pixels>,
    emoji: bool,
}

pub struct Words {
    pub rich: Rich,
    pub lines: Lines,
    letters: Vec<Letter>,
    glyphs: Vec<Glyph>,
    setting: Setting,
    /// From a line's top to the foot of its letters.
    base: f32,
    width: f32,
    pub right: bool,
    cell: bool,
    /// Up to where the text is a number that stands in the margin.
    hung: usize,
    /// From where on it stands at the end of a heading's line.
    side: usize,
}

pub struct Way {
    pub width: f32,
    pub balance: bool,
    pub hang: bool,
    pub figures: bool,
    /// See [`Rules::fine`].
    pub fine: bool,
    /// How much of the margin a heading's number may stand in.
    pub margin: f32,
}

impl Words {
    pub fn new(rich: &Rich, setting: Setting, way: &Way, window: &Window) -> Self {
        let text = window.text_system();
        let em = px(setting.size);
        let plain = text.resolve_font(&face(setting.weight, false, way.figures));
        let (up, down) = (f32::from(text.ascent(plain, em)), f32::from(text.descent(plain, em)).abs());
        let base = (setting.line - up - down) / 2. + up;
        let (mut letters, mut glyphs) = (vec![], vec![]);
        // The number of a point that Word counts is as large as its words; that of a heading is smaller.
        let counted = rich.lead() > 0;
        let (number, apart) = if counted { (1., 8.) } else { (NUMBER, APART) };
        let mut hung = match () {
            () if way.margin <= 0. => 0,
            () if counted => rich.lead(),
            () => iceoff_doc::numbered(rich.text()),
        };
        // What stands at the far end of a heading's line, a date for one, is less than the heading.
        let side = if way.balance { rich.text().find('\t').unwrap_or(usize::MAX) } else { usize::MAX };
        if !rich.is_empty() {
            // Letters of the same look are shaped together; what only colours them is painted later.
            let mut runs: Vec<TextRun> = vec![];
            for (range, look) in rich.runs_in(0..rich.len()).flat_map(|(r, l)| {
                let cut = side.clamp(r.start, r.end);
                [(r.start..cut, l), (cut..r.end, l)].into_iter().filter(|p| !p.0.is_empty())
            }) {
                let beside = range.start >= side;
                for piece in by_width(&rich.text()[range]) {
                    let weight = if beside {
                        gpui::FontWeight::NORMAL
                    } else if look.bold {
                        setting.bold
                    } else {
                        setting.weight
                    };
                    let font = (if piece.starts_with(is_wide) { wide_face } else { face })(weight, look.italic, way.figures);
                    let len = piece.len();
                    match runs.last_mut() {
                        Some(last) if last.font == font => last.len += len,
                        _ => runs.push(TextRun { background_color: None, color: gpui::black(), font, len, strikethrough: None, underline: None }),
                    }
                }
            }
            let line = text.layout_line(rich.text(), em, &runs, None);
            let mut found: Vec<(usize, FontId, GlyphId, Point<Pixels>, bool)> =
                line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.index, r.font_id, g.id, g.position, g.is_emoji))).collect();
            found.sort_by_key(|g| g.0);
            // The number is smaller than the name, and only stands in the margin where the margin holds it.
            let end = rich.text()[..hung].trim_end().len();
            let long =
                found.iter().find(|g| g.0 >= end).map_or(f32::from(line.width), |g| f32::from(g.3.x)) * number + if counted { 0. } else { APART };
            if long > way.margin {
                hung = 0;
            }
            let mut i = 0;
            while i < found.len() {
                let (at, font, ..) = found[i];
                let c = rich.text()[at..].chars().next().unwrap_or(' ');
                let back = |g: &(usize, FontId, GlyphId, Point<Pixels>, bool)| rich.text()[g.0..].starts_with(is_backward);
                // A word that is written from the right is one piece: its first letter is not its leftmost.
                let more = if is_backward(c) {
                    found[i..].iter().take_while(|g| back(g)).count()
                } else {
                    found[i..].iter().take_while(|g| g.0 == at).count()
                };
                let (x, end) = if is_backward(c) {
                    let word = &found[i..i + more];
                    let (from, to) = word.iter().fold((line.width, px(0.)), |(a, b), g| (a.min(g.3.x), b.max(g.3.x)));
                    (from, found.iter().map(|g| g.3.x).filter(|x| *x > to).fold(line.width, |a, b| a.min(b)))
                } else {
                    // The next one to the right: where a word written from the right follows, that is not the one that comes next.
                    let x = found[i].3.x;
                    let next = found.get(i + more).filter(|g| !back(g) && g.3.x >= x).map(|g| g.3.x);
                    (x, next.unwrap_or_else(|| found.iter().map(|g| g.3.x).filter(|n| *n > x).fold(line.width, |a, b| a.min(b))))
                };
                let kind = Kind::of(c);
                let size = if at < hung {
                    number
                } else if at >= side {
                    0.88
                } else {
                    1.
                };
                let advance = if c == '\t' { setting.size } else { f32::from(end - x).max(0.) * size };
                let advance = if hung > 0 && kind == Kind::Space && at < hung { apart } else { advance };
                let blank = if matches!(kind, Kind::Open | Kind::Close | Kind::Stop) {
                    text.typographic_bounds(font, em, c)
                        .map_or((0., 0.), |b| (f32::from(b.origin.x).max(0.), (advance - f32::from(b.origin.x + b.size.width)).max(0.)))
                } else {
                    (0., 0.)
                };
                for g in found[i..i + more].iter().filter(|_| c != '\t') {
                    glyphs.push(Glyph { emoji: g.4, font: g.1, id: g.2, letter: letters.len(), off: point((g.3.x - x) * size, g.3.y), size });
                }
                letters.push(Letter { advance, at, blank, em: setting.size, kind });
                i += more;
            }
        }
        let lines = iceoff_typeset::set(
            rich.text(),
            &letters,
            Rules { air: true, balance: way.balance, fine: way.fine, hang: way.hang, hung, width: way.width },
        );
        Self { base, cell: way.figures, glyphs, hung, side, letters, lines, rich: rich.clone(), right: false, setting, width: way.width }
    }

    pub fn height(&self) -> f32 {
        self.lines.lines.len() as f32 * self.setting.line
    }

    pub fn line_height(&self) -> f32 {
        self.setting.line
    }

    /// Where the first line's letters stand.
    pub fn base(&self) -> f32 {
        self.base
    }

    pub fn size(&self) -> f32 {
        self.setting.size
    }

    fn left(&self, line: usize) -> f32 {
        if self.right { (self.width - self.lines.lines[line].width).max(0.) } else { 0. }
    }

    /// The end of what is written on a line.
    pub fn end_of(&self, line: usize) -> f32 {
        self.left(line) + self.lines.lines[line].width
    }

    pub fn caret(&self, at: usize, late: bool) -> Area {
        let line = self.lines.line_of(at, late);
        let x = self.left(line) + self.lines.x_of(&self.letters, at, line);
        let h = self.setting.size * 1.28;
        // The middle of the caret is the middle of the Chinese next to it.
        let middle = self.base - self.setting.size * 0.36;
        Area { h, w: 0., x: x.min(self.width + self.setting.size), y: line as f32 * self.setting.line + middle - h / 2. }
    }

    pub fn place(&self, x: f32, y: f32) -> (usize, bool) {
        let line = ((y / self.setting.line).max(0.) as usize).min(self.lines.lines.len() - 1);
        self.place_on(x, line)
    }

    pub fn place_on(&self, x: f32, line: usize) -> (usize, bool) {
        let (at, late) = self.lines.at_x(&self.letters, x - self.left(line), line);
        // Never between the halves of a letter made of several signs.
        let after = self.rich.before(at).and_then(|b| self.rich.after(b)).is_none_or(|a| a == at);
        if after { (at, late) } else { (self.rich.before(at).unwrap_or(0), false) }
    }

    /// What a stretch of the text covers, a rectangle for each line. `on` says that the selection goes on past the end.
    pub fn areas(&self, range: &Range<usize>, on: bool) -> Vec<Area> {
        let mut made = vec![];
        for (k, line) in self.lines.lines.iter().enumerate() {
            let last = k + 1 == self.lines.lines.len();
            let (a, b) = (range.start.max(line.range.start), range.end.min(line.range.end));
            let past = range.end > line.range.end || (last && on && range.end >= line.range.end);
            // An empty line that is selected shows a little of itself; a stretch that only begins where this line ends does not.
            if a > b || (a == b && !(last && on && past)) {
                continue;
            }
            let from = self.lines.x_of(&self.letters, a, k);
            let mut to = if b >= line.range.end { line.width } else { self.lines.x_of(&self.letters, b, k) };
            if last && on && past {
                to += self.setting.size * 0.4;
            }
            made.push(Area { h: self.setting.line, w: (to - from).max(0.), x: self.left(k) + from, y: k as f32 * self.setting.line });
        }
        made
    }

    /// What lies behind the letters: the marker's colours.
    pub fn paint_back(&self, at: At, light: &Light, canvas: &mut dyn Canvas) {
        for (range, look) in self.rich.runs_in(0..self.rich.len()) {
            // Not by colour alone: new words lie on a tint of their own, a link has a line under it.
            let color = match look.marker {
                Some(m) => light.marker(m),
                None if look.wet.is_some() && !look.gone && !self.is_new() => light.damp,
                None => continue,
            };
            for a in self.areas(&range, false) {
                let (h, middle) = (self.setting.size * 1.36, self.base - self.setting.size * 0.36);
                let a = Area { h, w: a.w + 3., x: a.x - 1.5, y: a.y + middle - h / 2. };
                canvas.quad(fill(at.area(a), color).corner_radii(at.len(3.)));
            }
        }
    }

    pub fn paint(&self, at: At, color: Hsla, light: &Light, canvas: &mut dyn Canvas) {
        self.paint_new(at, color, light, None, canvas);
    }

    /// The same, with letters that were just written still coming: those from the first number on, for so many seconds.
    pub fn paint_new(&self, at: At, color: Hsla, light: &Light, new: Option<(usize, f32)>, canvas: &mut dyn Canvas) {
        let em = at.len(self.setting.size);
        let mut line = 0;
        let mut before = None;
        let mut runs = self.rich.runs_in(0..self.rich.len());
        let mut run = runs.next();
        for g in &self.glyphs {
            while !self.lines.lines[line].letters.contains(&g.letter) {
                line += 1;
            }
            let l = self.letters[g.letter];
            while run.as_ref().is_some_and(|r| r.0.end <= l.at) {
                run = runs.next();
            }
            let ink = match &run {
                Some((_, l)) if l.gone => light.gone,
                Some((_, l)) if l.wet.is_some() => light.wet,
                Some((_, l)) if l.link.is_some() => light.accent,
                _ if l.at < self.hung || l.at >= self.side => light.soft,
                _ => color,
            };
            // They come one after the other, as fast as the eye goes over them.
            let come =
                new.map_or(1., |(from, passed)| (if g.letter < from { 1. } else { (passed * 260. - (g.letter - from) as f32) / 14. }).clamp(0., 1.));
            let ink = if come < 1. && run.as_ref().is_some_and(|r| r.1.wet.is_some() && !r.1.gone) { ink.opacity(come) } else { ink };
            let x = self.left(line) + self.lines.spots[g.letter].draw;
            let foot = at.point(x, line as f32 * self.setting.line + self.base) + g.off * at.zoom;
            let end = self.letters.get(g.letter + 1).map_or(self.rich.len(), |n| n.at);
            let says = if before == Some(g.letter) { "" } else { &self.rich.text()[l.at..end] };
            before = Some(g.letter);
            let advance = at.len(self.lines.spots[g.letter].advance) - g.off.x * at.zoom;
            let link = run.as_ref().filter(|r| r.0.start <= l.at).and_then(|r| r.1.link.as_ref());
            let heavy = self.setting.weight.0 >= 550. || run.as_ref().is_some_and(|r| r.1.bold);
            canvas.sign(foot, em * g.size, ink, &Sign { advance, heavy, emoji: g.emoji, font: g.font, id: g.id, link, says });
        }
        self.paint_lines(at, color, light, canvas);
    }

    /// How far the words reach into the margin.
    pub fn reach(&self) -> f32 {
        self.lines.spots.first().map_or(0., |s| (-s.x).max(0.))
    }

    /// Whether all of it is ink that has not dried. Never said of a table's cells.
    pub fn is_new(&self) -> bool {
        !self.cell && !self.rich.is_empty() && self.rich.runs_in(0..self.rich.len()).all(|(_, l)| l.wet.is_some() && !l.gone)
    }

    /// Lines under and through the letters, and the dots that stress Chinese.
    fn paint_lines(&self, at: At, color: Hsla, light: &Light, canvas: &mut dyn Canvas) {
        let em = self.setting.size;
        let thick = (em / 15.).max(1.).round();
        for (range, look) in self.rich.runs_in(0..self.rich.len()) {
            let strike = look.strike || look.gone;
            if look.underline || strike || look.link.is_some() {
                let ink = if look.gone {
                    light.gone
                } else if look.wet.is_some() {
                    light.wet
                } else if look.link.is_some() {
                    light.accent
                } else {
                    color
                };
                for a in self.areas(&range, false) {
                    if look.underline || look.link.is_some() {
                        let y = a.y + self.base + em * 0.17;
                        canvas.quad(fill(at.area(Area { h: thick, y, ..a }), if look.underline { ink } else { ink.opacity(0.4) }));
                    }
                    if strike {
                        canvas.quad(fill(at.area(Area { h: thick, y: a.y + self.base - em * 0.33, ..a }), ink));
                    }
                }
            }
            if look.italic {
                // Chinese has no slanted letters. A dot under each is how it stresses them.
                let from = self.letters.partition_point(|l| l.at < range.start);
                let dot = (em * 0.17).max(2.);
                for (i, l) in self.letters.iter().enumerate().skip(from).take_while(|(_, l)| l.at < range.end) {
                    if l.kind != Kind::Han {
                        continue;
                    }
                    let line = self.lines.lines.partition_point(|k| k.letters.end <= i);
                    let s = self.lines.spots[i];
                    let y = line as f32 * self.setting.line + self.base + em * 0.24;
                    canvas.quad(
                        fill(at.area(Area { h: dot, w: dot, x: self.left(line) + s.x + (s.advance - dot) / 2., y }), color)
                            .corner_radii(px(dot / 2.)),
                    );
                }
            }
        }
    }

    /// The line an input method draws under what it is making.
    pub fn paint_making(&self, at: At, range: &Range<usize>, light: &Light, canvas: &mut dyn Canvas) {
        for a in self.areas(range, false) {
            let y = a.y + self.base + self.setting.size * 0.2;
            canvas.quad(fill(at.area(Area { h: 1.5, y, ..a }), light.accent));
        }
    }
}

/// Hebrew, Arabic and their like.
fn is_backward(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// A number in the margin, beside the size of the name it belongs to, and the room between them.
const NUMBER: f32 = 0.74;
const APART: f32 = 14.;

/// Words cut where Chinese and other letters meet.
fn by_width(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let wide = is_wide(text.chars().next()?);
        let (piece, rest) = text.split_at(text.find(|c| is_wide(c) != wide).unwrap_or(text.len()));
        text = rest;
        Some(piece)
    })
}

/// One line of small words that is not part of the document: a number, a name in the margin.
pub fn small(text: &str, em: f32, weight: FontWeight, window: &Window) -> Words {
    Words::new(
        &Rich::plain(text),
        Setting { bold: weight, line: em * 1.5, size: em, weight },
        &Way { balance: false, figures: true, fine: false, hang: false, margin: 0., width: 9999. },
        window,
    )
}
