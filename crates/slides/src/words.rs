//! Words in a shape: what is written, how it looks, and every way of changing it.

use std::ops::Range;
use std::sync::Arc;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::colour::Colour;
use crate::paint::Fill;

/// Goes on in the next line, without a new paragraph.
pub const TURN: char = '\u{b}';
/// Stands for something that is not letters.
pub const THING: char = '\u{fffc}';

/// How letters look. What is not said here is said by what is behind it: the shape, the layout, the master.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// In points.
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub under: Option<bool>,
    pub strike: Option<bool>,
    pub ink: Option<Fill>,
    /// What a marker left behind them.
    pub mark: Option<Colour>,
    pub latin: Option<Arc<str>>,
    /// For Chinese, Japanese and Korean.
    pub east: Option<Arc<str>>,
    /// More room between letters, in points.
    pub apart: Option<f32>,
    /// Raised by so much of their size, or lowered.
    pub lift: Option<f32>,
    pub caps: Option<Caps>,
    pub link: Option<Arc<Link>>,
    /// All a file says of them.
    pub raw: Option<Arc<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caps {
    None,
    Small,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Web(Arc<str>),
    /// A page of this presentation, by its number in the file.
    Page(u32),
    /// The next one, the one before, the first, the last, or the end.
    Next,
    Back,
    First,
    Last,
    End,
    /// Something else, kept as it is.
    Other(Arc<str>),
}

impl Look {
    /// This one, and where it says nothing, another.
    #[must_use]
    pub fn over(&self, o: &Self) -> Self {
        macro_rules! or {
            ($($f:ident),*) => { Self { $($f: self.$f.clone().or_else(|| o.$f.clone())),* } };
        }
        or!(size, bold, italic, under, strike, ink, mark, latin, east, apart, lift, caps, link, raw)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Middle,
    Right,
    Both,
}

/// Room above, below or between lines: so much of a line, or so many points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    Part(f32),
    Points(f32),
}

/// What stands before the words of a point.
#[derive(Clone, Debug, PartialEq)]
pub enum Dot {
    None,
    Sign(Arc<str>),
    /// How it is counted, and with what it begins.
    Count(Count, u32),
    Picture(Arc<Vec<u8>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Arabic(Marks),
    Letters(Marks),
    Capitals(Marks),
    Roman(Marks),
    RomanCapitals(Marks),
    /// 一、二、三
    Han(Marks),
    Circle,
}

/// What stands around a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marks {
    None,
    Stop,
    Close,
    Both,
}

fn roman(mut n: u32) -> String {
    let mut made = String::new();
    for (v, s) in [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ] {
        while n >= v {
            made += s;
            n -= v;
        }
    }
    made
}

fn letters(n: u32) -> String {
    let n = n.max(1) - 1;
    char::from(b'a' + (n % 26) as u8).to_string().repeat((n / 26 + 1) as usize)
}

fn han(n: u32) -> String {
    const ONES: [&str; 10] = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    match n {
        0 => "〇".into(),
        1..=9 => ONES[n as usize].into(),
        10..=19 => format!("十{}", ONES[(n - 10) as usize]),
        20..=99 => format!("{}十{}", ONES[(n / 10) as usize], ONES[(n % 10) as usize]),
        _ => n.to_string(),
    }
}

impl Count {
    pub fn write(self, n: u32) -> String {
        let (word, marks) = match self {
            Self::Arabic(m) => (n.to_string(), m),
            Self::Letters(m) => (letters(n), m),
            Self::Capitals(m) => (letters(n).to_uppercase(), m),
            Self::Roman(m) => (roman(n), m),
            Self::RomanCapitals(m) => (roman(n).to_uppercase(), m),
            Self::Han(m) => return if m == Marks::None { han(n) } else { format!("{}、", han(n)) },
            Self::Circle => {
                (if (1..=20).contains(&n) { char::from_u32(0x2460 + n - 1).unwrap_or('•').to_string() } else { n.to_string() }, Marks::None)
            }
        };
        match marks {
            Marks::None => word,
            Marks::Stop => word + ".",
            Marks::Close => word + ")",
            Marks::Both => format!("({word})"),
        }
    }
}

/// How a paragraph is set. What is not said here is said by what is behind it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    pub align: Option<Align>,
    /// From the edge to its lines, and how much further the first one begins: less, for a point.
    pub left: Option<f32>,
    pub first: Option<f32>,
    pub right: Option<f32>,
    pub line: Option<Gap>,
    pub before: Option<Gap>,
    pub after: Option<Gap>,
    pub dot: Option<Dot>,
    /// In the colour of the words where there is none.
    pub dot_ink: Option<Option<Colour>>,
    pub dot_size: Option<Gap>,
    pub dot_font: Option<Option<Arc<str>>>,
    /// Places a tab jumps to.
    pub tabs: Option<Arc<Vec<(f32, Align)>>>,
    pub step: Option<f32>,
    pub backward: Option<bool>,
    pub raw: Option<Arc<str>>,
}

impl Set {
    #[must_use]
    pub fn over(&self, o: &Self) -> Self {
        macro_rules! or {
            ($($f:ident),*) => { Self { $($f: self.$f.clone().or_else(|| o.$f.clone())),* } };
        }
        or!(align, left, first, right, line, before, after, dot, dot_ink, dot_size, dot_font, tabs, step, backward, raw)
    }
}

/// How a point of one step is set, and its letters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    pub set: Set,
    pub look: Look,
}

pub type Levels = [Level; 9];

/// What a stretch of a paragraph is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Plain,
    /// Something the file counts, like the number of the page: of which kind, and the whole of it as it stands there.
    Counted(Arc<str>, Arc<str>),
    /// Something that is only shown, as it stands in the file.
    Kept(Arc<str>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub len: usize,
    pub look: Arc<Look>,
    pub kind: Kind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Para {
    pub text: String,
    /// They cover the text exactly, and none is empty.
    pub runs: Vec<Run>,
    pub set: Set,
    pub level: u8,
    /// How letters look that are written into it while it is empty.
    pub end: Arc<Look>,
}

impl Para {
    pub fn plain(text: &str) -> Self {
        Self::with(text, Look::default())
    }

    pub fn with(text: &str, look: Look) -> Self {
        let look = Arc::new(look);
        let runs = if text.is_empty() { vec![] } else { vec![Run { kind: Kind::Plain, len: text.len(), look: look.clone() }] };
        Self { end: look, runs, text: text.to_owned(), ..Self::default() }
    }

    #[must_use]
    pub fn and(mut self, text: &str, look: Look) -> Self {
        self.push(text, Arc::new(look), Kind::Plain);
        self
    }

    pub fn push(&mut self, text: &str, look: Arc<Look>, kind: Kind) {
        if text.is_empty() {
            return;
        }
        self.text += text;
        match self.runs.last_mut() {
            Some(l) if l.kind == Kind::Plain && kind == Kind::Plain && l.look == look => l.len += text.len(),
            _ => self.runs.push(Run { kind, len: text.len(), look }),
        }
    }

    /// Each stretch that looks the same, and where it is.
    pub fn stretches(&self) -> impl Iterator<Item = (Range<usize>, &Run)> {
        let mut at = 0;
        self.runs.iter().map(move |r| {
            at += r.len;
            (at - r.len..at, r)
        })
    }

    /// How a letter written here would look: like the one before it.
    pub fn look_at(&self, at: usize) -> Arc<Look> {
        let found = self.stretches().find(|(r, _)| if at == 0 { true } else { r.start < at && at <= r.end });
        found.map_or_else(|| self.end.clone(), |(_, r)| r.look.clone())
    }

    fn cut(&self, range: Range<usize>) -> Self {
        let mut made = Self { end: self.end.clone(), level: self.level, set: self.set.clone(), ..Self::default() };
        for (r, run) in self.stretches() {
            let (a, b) = (r.start.max(range.start), r.end.min(range.end));
            if a < b {
                // Half of a number that is counted is only letters.
                let kind = if a == r.start && b == r.end { run.kind.clone() } else { Kind::Plain };
                made.push(&self.text[a..b], run.look.clone(), kind);
            }
        }
        if made.runs.is_empty() {
            made.end = self.look_at(range.start);
        }
        made
    }

    fn join(&mut self, o: &Self) {
        let mut at = 0;
        for r in &o.runs {
            self.push(&o.text[at..at + r.len], r.look.clone(), r.kind.clone());
            at += r.len;
        }
    }
}

/// A place between two letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Spot {
    pub para: usize,
    pub at: usize,
}

impl Spot {
    pub fn new(para: usize, at: usize) -> Self {
        Self { at, para }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// What happens to words that are too many.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fit {
    #[default]
    None,
    /// They get smaller: so large, and so much less between the lines, when they were last looked at.
    Shrink(f32, f32),
    /// The shape gets higher.
    Grow,
}

/// Which way lines run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Across,
    /// Turned to the right, and to the left.
    Right,
    Left,
    /// From above to below, from the right to the left, with Chinese upright.
    Down,
    /// Each letter under the one before it.
    Stacked,
}

/// Where in a shape words stand.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    /// From the edges: left, top, right, bottom.
    pub pad: [f32; 4],
    pub anchor: Anchor,
    /// All of them in the middle, as wide as the widest.
    pub centred: bool,
    pub wraps: bool,
    pub fit: Fit,
    pub columns: u8,
    pub between: f32,
    pub way: Way,
    pub turn: f32,
    /// Stays upright when the shape is turned.
    pub upright: bool,
    /// The words follow a curve, or are as large as their box.
    pub warp: Option<Warp>,
}

/// How words are bent: by a name everybody has given it, and how much.
#[derive(Clone, Debug, PartialEq)]
pub struct Warp {
    pub name: Arc<str>,
    pub by: Option<f32>,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            anchor: Anchor::Top,
            between: 0.,
            centred: false,
            columns: 1,
            fit: Fit::None,
            pad: [7.2, 3.6, 7.2, 3.6],
            turn: 0.,
            upright: false,
            warp: None,
            way: Way::Across,
            wraps: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    /// Never none.
    pub paras: Vec<Arc<Para>>,
    pub room: Room,
    /// What is behind each step.
    pub base: Arc<Levels>,
    /// What a file says of the room, and of the steps.
    pub raw: Option<Arc<(String, String)>>,
}

impl Body {
    pub fn new(paras: Vec<Para>, room: Room, base: Arc<Levels>) -> Self {
        let mut paras: Vec<_> = paras.into_iter().map(Arc::new).collect();
        if paras.is_empty() {
            paras.push(Arc::default());
        }
        Self { base, paras, raw: None, room }
    }

    pub fn is_empty(&self) -> bool {
        self.paras.iter().all(|p| p.text.is_empty())
    }

    pub fn text(&self) -> String {
        self.paras.iter().map(|p| p.text.replace(TURN, "\n")).collect::<Vec<_>>().join("\n")
    }

    pub fn end(&self) -> Spot {
        let para = self.paras.len().saturating_sub(1);
        Spot { at: self.paras.get(para).map_or(0, |p| p.text.len()), para }
    }

    pub fn is_in(&self, s: Spot) -> bool {
        self.paras.get(s.para).is_some_and(|p| s.at <= p.text.len() && p.text.is_char_boundary(s.at))
    }

    /// How a paragraph is set, with all that is behind it.
    pub fn set_of(&self, p: &Para) -> Set {
        p.set.over(&self.base[usize::from(p.level).min(8)].set)
    }

    pub fn look_of(&self, p: &Para, l: &Look) -> Look {
        l.over(&self.base[usize::from(p.level).min(8)].look)
    }

    /// What some of the words are.
    pub fn cut(&self, range: &Range<Spot>) -> Vec<Para> {
        let (a, b) = (range.start, range.end);
        (a.para..=b.para.min(self.paras.len() - 1))
            .map(|i| {
                let p = &self.paras[i];
                p.cut(if i == a.para { a.at } else { 0 }..if i == b.para { b.at } else { p.text.len() })
            })
            .collect()
    }

    /// Puts words where others are, and says where they end. The first goes on with the paragraph that is there, and what was behind goes on
    /// with the last.
    pub fn replace(&mut self, range: &Range<Spot>, new: &[Para]) -> Spot {
        let (a, b) = (range.start, range.end);
        let old = &self.paras[a.para];
        let mut first = old.cut(0..a.at);
        let last = self.paras[b.para].cut(b.at..self.paras[b.para].text.len());
        let Some((lead, more)) = new.split_first() else {
            first.join(&last);
            self.paras.splice(a.para..=b.para, [Arc::new(first)]);
            return a;
        };
        // What is put into nothing brings its own setting along.
        if a.at == 0 && !more.is_empty() {
            (first.set, first.level) = (lead.set.clone(), lead.level);
        }
        first.join(lead);
        let mut made = vec![first];
        made.extend(more.iter().cloned());
        let n = made.len() - 1;
        let end = Spot { at: made[n].text.len(), para: a.para + n };
        if n > 0 && made[n].text.is_empty() {
            (made[n].set, made[n].level) = (last.set.clone(), last.level);
        }
        made[n].join(&last);
        self.paras.splice(a.para..=b.para, made.into_iter().map(Arc::new));
        end
    }

    /// Writes letters that look like those they are put beside.
    pub fn write(&mut self, range: &Range<Spot>, text: &str, look: Option<&Arc<Look>>) -> Spot {
        let look = look.cloned().unwrap_or_else(|| {
            let p = &self.paras[range.start.para];
            // What is written over looks like what it takes the place of.
            if range.start < range.end { p.look_at(range.start.at + 1) } else { p.look_at(range.start.at) }
        });
        let like = self.paras[range.start.para].clone();
        let new: Vec<Para> = text
            .split('\n')
            .map(|l| {
                let mut p = Para { end: look.clone(), level: like.level, set: like.set.clone(), ..Para::default() };
                p.push(l.trim_end_matches('\r'), look.clone(), Kind::Plain);
                p
            })
            .collect();
        self.replace(range, &new)
    }

    /// Changes how some of the words look.
    pub fn dress(&mut self, range: &Range<Spot>, change: &dyn Fn(&mut Look)) {
        for i in range.start.para..=range.end.para.min(self.paras.len() - 1) {
            let p = &self.paras[i];
            let from = if i == range.start.para { range.start.at } else { 0 };
            let to = if i == range.end.para { range.end.at } else { p.text.len() };
            let changed = |l: &Arc<Look>| {
                let mut l = (**l).clone();
                change(&mut l);
                Arc::new(l)
            };
            let mut made = Para { end: p.end.clone(), level: p.level, set: p.set.clone(), ..Para::default() };
            for (r, run) in p.stretches() {
                let (a, b) = (from.clamp(r.start, r.end), to.clamp(r.start, r.end));
                for (part, on) in [(r.start..a, false), (a..b, true), (b..r.end, false)] {
                    let whole = part == r;
                    let look = if on { changed(&run.look) } else { run.look.clone() };
                    made.push(&p.text[part], look, if whole { run.kind.clone() } else { Kind::Plain });
                }
            }
            if p.text.is_empty() || to >= p.text.len() && from == 0 {
                made.end = changed(&p.end);
            }
            self.paras[i] = Arc::new(made);
        }
    }

    /// Changes how whole paragraphs are set.
    pub fn set(&mut self, range: Range<usize>, change: &dyn Fn(&mut Para)) {
        for i in range.start..range.end.min(self.paras.len()) {
            change(Arc::make_mut(&mut self.paras[i]));
        }
    }

    pub fn before(&self, s: Spot) -> Option<Spot> {
        let p = &self.paras[s.para];
        if s.at == 0 {
            let para = s.para.checked_sub(1)?;
            return Some(Spot { at: self.paras[para].text.len(), para });
        }
        let at = GraphemeCursor::new(s.at, p.text.len(), true).prev_boundary(&p.text, 0).ok()??;
        // What is counted goes as a whole.
        let at = p.stretches().find(|(r, run)| run.kind != Kind::Plain && r.start < s.at && at < r.end && s.at <= r.end).map_or(at, |(r, _)| r.start);
        Some(Spot { at, para: s.para })
    }

    pub fn after(&self, s: Spot) -> Option<Spot> {
        let p = &self.paras[s.para];
        if s.at >= p.text.len() {
            return (s.para + 1 < self.paras.len()).then_some(Spot { at: 0, para: s.para + 1 });
        }
        let at = GraphemeCursor::new(s.at, p.text.len(), true).next_boundary(&p.text, 0).ok()??;
        let at = p.stretches().find(|(r, run)| run.kind != Kind::Plain && r.start <= s.at && s.at < r.end).map_or(at, |(r, _)| r.end);
        Some(Spot { at, para: s.para })
    }

    /// The word around a place.
    pub fn word(&self, s: Spot) -> Range<Spot> {
        let text = &self.paras[s.para].text;
        let found = text.split_word_bound_indices().map(|(i, w)| i..i + w.len()).find(|r| r.contains(&s.at));
        let r = found.or_else(|| text.split_word_bound_indices().next_back().map(|(i, w)| i..i + w.len())).unwrap_or(0..0);
        Spot { at: r.start, para: s.para }..Spot { at: r.end, para: s.para }
    }

    pub fn word_before(&self, s: Spot) -> Option<Spot> {
        let mut at = self.before(s)?;
        if at.para != s.para {
            return Some(at);
        }
        let text = &self.paras[s.para].text;
        while at.at > 0 && text[at.at..].starts_with(char::is_whitespace) {
            at = self.before(at)?;
        }
        Some(self.word(at).start)
    }

    pub fn word_after(&self, s: Spot) -> Option<Spot> {
        let mut at = self.after(s)?;
        if at.para != s.para {
            return Some(at);
        }
        at = self.word(s).end;
        let text = &self.paras[s.para].text;
        while at.at < text.len() && text[at.at..].starts_with(char::is_whitespace) {
            at = self.after(at)?;
        }
        Some(at)
    }
}
