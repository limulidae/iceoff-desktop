//! Words and how they look.

use std::ops::Range;
use std::sync::Arc;

use icu_segmenter::{WordSegmenter, options::WordBreakInvariantOptions};
use serde::{Deserialize, Serialize};
use unicode_segmentation::GraphemeCursor;

/// A text cut into words. Chinese has no spaces between them, so they are looked up in a dictionary: 冬天 is one word.
pub(crate) fn words_of(text: &str) -> Vec<Range<usize>> {
    let cuts: Vec<usize> = WordSegmenter::new_dictionary(WordBreakInvariantOptions::default()).segment_str(text).collect();
    cuts.windows(2).map(|c| c[0]..c[1]).collect()
}

/// The colours a marker comes in. The window decides what each looks like on white and on black.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Marker {
    Yellow,
    Green,
    Blue,
    Pink,
}

/// How a few letters look, beyond what their paragraph gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<Marker>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<Arc<str>>,
    /// What stood here before, while the ink is wet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wet: Option<Arc<Rich>>,
    /// Words that someone else took out. They stand here, struck through, until the person is content with that.
    #[serde(skip_serializing_if = "is_false")]
    pub gone: bool,
    /// Something of a Word file that iceoff only shows, like the number of a footnote or a formula: it as it stands in that file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<Arc<str>>,
}

/// What a piece says of itself in `kept` if it is a number that the document's own format counts.
pub const COUNTED: &str = "counted";

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
}

/// One thing a person can turn on and off for letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Look {
    /// Whether these letters are a number that is counted, and not written.
    pub fn is_counted(&self) -> bool {
        self.kept.as_deref() == Some(COUNTED)
    }

    pub fn has(&self, t: Trait) -> bool {
        match t {
            Trait::Bold => self.bold,
            Trait::Italic => self.italic,
            Trait::Underline => self.underline,
            Trait::Strike => self.strike,
        }
    }

    pub fn set(&mut self, t: Trait, on: bool) {
        match t {
            Trait::Bold => self.bold = on,
            Trait::Italic => self.italic = on,
            Trait::Underline => self.underline = on,
            Trait::Strike => self.strike = on,
        }
    }
}

/// Letters next to each other that look the same.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Run {
    pub len: usize,
    #[serde(default)]
    pub look: Look,
}

/// A line of words with their looks. The runs always cover the text exactly, none is empty, and no two neighbours are alike.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rich {
    text: String,
    runs: Vec<Run>,
}

impl From<&str> for Rich {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}

impl Rich {
    pub fn plain(text: &str) -> Self {
        Self::with(text, Look::default())
    }

    pub fn with(text: &str, look: Look) -> Self {
        let runs = if text.is_empty() { vec![] } else { vec![Run { len: text.len(), look }] };
        Self { text: text.to_owned(), runs }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Whether what was read from a file holds together; what does not is taken as plain text.
    pub fn mended(mut self) -> Self {
        let mut at = 0;
        let whole = self.runs.iter().all(|r| {
            at += r.len;
            r.len > 0 && self.text.is_char_boundary(at)
        });
        if !whole || at != self.text.len() {
            self = Self::plain(&self.text);
        }
        // Runs of one wet piece know it by having the very same words before them.
        let mut last: Option<Arc<Rich>> = None;
        for r in &mut self.runs {
            r.look.gone &= r.look.wet.is_some();
            if let (Some(l), Some(o)) = (&last, &mut r.look.wet)
                && l == o
            {
                *o = l.clone();
            }
            last.clone_from(&r.look.wet);
        }
        self
    }

    pub fn has(&self, what: impl Fn(&Look) -> bool) -> bool {
        self.runs.iter().any(|r| what(&r.look))
    }

    /// Whether all of it was taken out.
    pub fn is_gone(&self) -> bool {
        !self.runs.is_empty() && !self.has(|l| !l.gone)
    }

    /// The words as they are once the ink is dry.
    pub fn settled(&self) -> Self {
        let mut made = Self::default();
        for (r, _) in self.runs_in(0..self.len()).filter(|(_, l)| !l.gone) {
            made.push(&self.slice(r));
        }
        made.change(0..made.len(), |l| l.wet = None);
        made
    }

    /// The words as they were before anyone else wrote in them.
    pub fn original(&self) -> Self {
        let mut made = Self::default();
        let mut last: Option<&Arc<Rich>> = None;
        for (r, l) in self.runs_in(0..self.len()) {
            match &l.wet {
                Some(o) if !l.gone => {
                    if !last.is_some_and(|l| Arc::ptr_eq(l, o)) {
                        made.push(o);
                    }
                }
                _ => made.push(&self.slice(r)),
            }
            last = l.wet.as_ref();
        }
        made.change(0..made.len(), |l| (l.wet, l.gone) = (None, false));
        made
    }

    /// Ends this line with another.
    pub fn push(&mut self, other: &Rich) {
        self.text.push_str(&other.text);
        self.runs.extend(other.runs.iter().cloned());
        self.tidy();
    }

    pub fn slice(&self, range: Range<usize>) -> Self {
        let mut at = 0;
        let mut runs = vec![];
        for r in &self.runs {
            let (from, to) = (at.max(range.start), (at + r.len).min(range.end));
            if from < to {
                runs.push(Run { len: to - from, look: r.look.clone() });
            }
            at += r.len;
        }
        Self { text: self.text[range].to_owned(), runs }
    }

    /// Puts `with` in place of a stretch.
    pub fn splice(&mut self, range: Range<usize>, with: &Rich) {
        let mut made = self.slice(0..range.start);
        made.push(with);
        made.push(&self.slice(range.end..self.len()));
        *self = made;
    }

    /// How long the number at the start is that the document's own format counts, and that nobody can write in.
    pub fn lead(&self) -> usize {
        let len = self.runs.iter().take_while(|r| r.look.is_counted()).map(|r| r.len).sum();
        if self.text[..len].ends_with([' ', '\u{3000}', '、', '）', '．']) { len } else { 0 }
    }

    /// The pieces a stretch touches that are only shown, each as a whole.
    pub fn whole(&self, range: Range<usize>) -> Vec<Range<usize>> {
        self.runs_in(0..self.len()).filter(|(r, l)| l.kept.is_some() && r.start < range.end && range.start < r.end).map(|(r, _)| r).collect()
    }

    /// The same words with another such number before them, or none.
    pub fn led(&self, by: &Rich) -> Self {
        let mut made = by.slice(0..by.lead());
        made.push(&self.slice(self.lead()..self.len()));
        made
    }

    /// The look of what is typed at a place: that of the letter before it, but a link does not go on past its end.
    pub fn look_at(&self, at: usize) -> Look {
        let mut seen = 0;
        for (i, r) in self.runs.iter().enumerate() {
            let end = seen + r.len;
            if at <= end && (at > seen || i == 0) {
                let mut look = r.look.clone();
                (look.wet, look.gone, look.kept) = (None, false, None);
                let goes_on = at < end || self.runs.get(i + 1).is_some_and(|n| n.look.link == look.link);
                if at == 0 || !goes_on {
                    look.link = None;
                }
                return look;
            }
            seen = end;
        }
        Look::default()
    }

    /// The runs a stretch touches, each with where it lies.
    pub fn runs_in(&self, range: Range<usize>) -> impl Iterator<Item = (Range<usize>, &Look)> {
        let mut at = 0;
        self.runs.iter().filter_map(move |r| {
            let (from, to) = (at.max(range.start), (at + r.len).min(range.end));
            at += r.len;
            (from < to).then_some((from..to, &r.look))
        })
    }

    pub fn change(&mut self, range: Range<usize>, mut with: impl FnMut(&mut Look)) {
        let mut runs = vec![];
        let mut at = 0;
        for r in &self.runs {
            let end = at + r.len;
            let (from, to) = (range.start.clamp(at, end), range.end.clamp(at, end));
            for (a, b, inside) in [(at, from, false), (from, to, true), (to, end, false)] {
                if a < b {
                    let mut look = r.look.clone();
                    if inside {
                        with(&mut look);
                    }
                    runs.push(Run { len: b - a, look });
                }
            }
            at = end;
        }
        self.runs = runs;
        self.tidy();
    }

    /// The place one letter back, as a person counts letters.
    pub fn before(&self, at: usize) -> Option<usize> {
        GraphemeCursor::new(at, self.len(), true).prev_boundary(&self.text, 0).ok().flatten()
    }

    pub fn after(&self, at: usize) -> Option<usize> {
        GraphemeCursor::new(at, self.len(), true).next_boundary(&self.text, 0).ok().flatten()
    }

    /// The start of the word before a place.
    pub fn word_before(&self, at: usize) -> usize {
        words_of(&self.text).into_iter().rev().find(|w| w.start < at && !self.text[w.clone()].trim().is_empty()).map_or(0, |w| w.start)
    }

    pub fn word_after(&self, at: usize) -> usize {
        words_of(&self.text).into_iter().find(|w| w.end > at && !self.text[w.clone()].trim().is_empty()).map_or(self.len(), |w| w.end)
    }

    /// The word a place is in, for a double press.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let words = words_of(&self.text);
        words.iter().find(|w| at < w.end).or(words.last()).cloned().unwrap_or(0..0)
    }

    fn tidy(&mut self) {
        let mut runs: Vec<Run> = vec![];
        for r in self.runs.drain(..).filter(|r| r.len > 0) {
            match runs.last_mut() {
                Some(last) if last.look == r.look => last.len += r.len,
                _ => runs.push(r),
            }
        }
        self.runs = runs;
    }
}
