//! Where each letter of a paragraph stands.
//!
//! The letters come measured by whatever font drew them. What is added here is what a typesetter does by eye:
//! a little air between Chinese and Latin, no holes where two punctuation marks meet, marks that hang at the end of a
//! line rather than starting the next one, lines of Chinese that end together, and headings whose lines are about as long.

use std::ops::Range;

use icu_segmenter::{WordSegmenter, options::WordBreakInvariantOptions};

/// What a letter is to its neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Chinese characters, kana and the like, each in a square of its own.
    Han,
    /// Latin letters and figures, and those of every other script that makes words of them.
    Word,
    Space,
    /// What comes after it on its line goes to the line's end.
    Tab,
    /// （「《
    Open,
    /// ）」》
    Close,
    /// ，。、；：！？
    Stop,
    Other,
}

impl Kind {
    pub fn of(c: char) -> Self {
        match c {
            ' ' | '\u{a0}' | '\u{3000}' => Kind::Space,
            '\t' => Kind::Tab,
            '（' | '「' | '『' | '《' | '〈' | '【' | '〔' | '［' | '｛' | '〖' | '〝' => Kind::Open,
            '）' | '」' | '』' | '》' | '〉' | '】' | '〕' | '］' | '｝' | '〗' | '〞' => Kind::Close,
            '，' | '。' | '、' | '；' | '：' | '！' | '？' | '．' => Kind::Stop,
            '\u{2e80}'..='\u{2fdf}'
            | '\u{3005}'..='\u{3007}'
            | '\u{3021}'..='\u{3029}'
            | '\u{3040}'..='\u{31ff}'
            | '\u{3400}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{20000}'..='\u{3ffff}' => Kind::Han,
            c if c.is_alphanumeric() => Kind::Word,
            _ => Kind::Other,
        }
    }

    fn is_mark(self) -> bool {
        matches!(self, Kind::Open | Kind::Close | Kind::Stop)
    }
}

/// One letter as its font measured it.
#[derive(Clone, Copy, Debug)]
pub struct Letter {
    /// Where it starts in the text, in bytes.
    pub at: usize,
    pub kind: Kind,
    pub advance: f32,
    /// The size it is written in.
    pub em: f32,
    /// How much of its advance is empty before its ink and after it. Only asked of punctuation.
    pub blank: (f32, f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub width: f32,
    /// Lines about as long as each other, for headings.
    pub balance: bool,
    /// Marks may stand past the end of a line.
    pub hang: bool,
    /// Up to where the text stands before its first line, in the margin.
    pub hung: usize,
    /// Words of Chinese stay whole, and no last line has only a letter or two. Not while the paragraph is being written: its lines would
    /// jump about.
    pub fine: bool,
    /// Some air where Chinese and Latin meet. Without it lines break where another program breaks them.
    pub air: bool,
}

/// Where a letter came to stand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    /// Where its room begins: the caret before it stands here.
    pub x: f32,
    /// How much room it has.
    pub advance: f32,
    /// Where its font is to draw it from.
    pub draw: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The text on it, in bytes.
    pub range: Range<usize>,
    pub letters: Range<usize>,
    /// To the end of its last letter, spaces after it left out.
    pub width: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    pub lines: Vec<Line>,
    pub spots: Vec<Spot>,
}

/// The air between Chinese and Latin, in ems.
const AIR: f32 = 0.19;
/// The most two marks leave between them.
const BETWEEN: f32 = 0.24;
/// The most a gap grows by to make a line of Chinese end where the others do.
const STRETCH: f32 = 0.11;

/// What the letters are worth next to each other, whatever line they come to be on.
struct Measured<'a> {
    letters: &'a [Letter],
    /// Air put before a letter that has one before it on its line.
    air: Vec<f32>,
    /// Taken off a letter's front and back because of its neighbours.
    trim: Vec<(f32, f32)>,
    /// Where each letter would start if there were one line.
    from: Vec<f32>,
    /// How far the first line begins before the others.
    hung: f32,
    airy: bool,
}

impl<'a> Measured<'a> {
    fn new(letters: &'a [Letter], hung: usize, airy: bool) -> Self {
        let n = letters.len();
        let (mut air, mut trim) = (vec![0.; n], vec![(0., 0.); n]);
        for i in if airy { 1..n } else { 0..0 } {
            let (a, b) = (letters[i - 1], letters[i]);
            let em = (a.em + b.em) / 2.;
            if matches!((a.kind, b.kind), (Kind::Han, Kind::Word) | (Kind::Word, Kind::Han)) {
                air[i] = AIR * em;
            } else if a.kind.is_mark() && b.kind.is_mark() {
                let over = (a.blank.1 + b.blank.0 - BETWEEN * em).max(0.);
                let back = over.min(a.blank.1);
                trim[i - 1].1 = back;
                trim[i].0 = over - back;
            }
            // A space a person typed there is that same air, so that a page typed both ways still looks like one.
            if i + 1 < n
                && b.at >= hung
                && b.kind == Kind::Space
                && matches!((a.kind, letters[i + 1].kind), (Kind::Han, Kind::Word) | (Kind::Word, Kind::Han))
            {
                trim[i].1 = (b.advance - AIR * em).max(0.);
            }
        }
        let mut from = Vec::with_capacity(n + 1);
        let mut x = 0.;
        for i in 0..n {
            x += air[i];
            from.push(x);
            x += letters[i].advance - trim[i].0 - trim[i].1;
        }
        from.push(x);
        let hung = if hung > 0 { from[letters.partition_point(|l| l.at < hung)] } else { 0. };
        Self { air, airy, from, hung, letters, trim }
    }

    /// What is taken off the first letter of a line: a bracket's empty half has nothing to stand clear of there.
    fn lead(&self, i: usize) -> f32 {
        let l = self.letters[i];
        if self.airy && l.kind == Kind::Open { (l.blank.0 - self.trim[i].0 - 0.04 * l.em).max(0.) } else { 0. }
    }

    /// The end of the last letter that shows.
    fn shown(&self, letters: &Range<usize>) -> usize {
        let mut end = letters.end;
        while end > letters.start && self.letters[end - 1].kind == Kind::Space {
            end -= 1;
        }
        end
    }

    fn width(&self, letters: Range<usize>) -> f32 {
        let end = self.shown(&letters);
        if end == letters.start {
            return 0.;
        }
        let last = end - 1;
        self.from[last] + self.advance(last, true)
            - self.from[letters.start]
            - self.lead(letters.start)
            - if letters.start == 0 { self.hung } else { 0. }
    }

    /// A letter's room. At the end of a line it is not made smaller for what comes after.
    fn advance(&self, i: usize, last: bool) -> f32 {
        self.letters[i].advance - self.trim[i].0 - if last { 0. } else { self.trim[i].1 }
    }

    /// How much of a line's last letter need not fit.
    fn over(&self, letters: &Range<usize>, hang: bool) -> f32 {
        let end = self.shown(letters);
        if end == letters.start {
            return 0.;
        }
        let l = self.letters[end - 1];
        match l.kind {
            Kind::Stop if hang => l.advance,
            Kind::Stop | Kind::Close => l.blank.1,
            _ => 0.,
        }
    }
}

/// Sets a paragraph. `letters` are those of `text`, in its order.
pub fn set(text: &str, letters: &[Letter], rules: Rules) -> Lines {
    if letters.is_empty() {
        return Lines { lines: vec![Line { letters: 0..0, range: 0..0, width: 0. }], spots: vec![] };
    }
    let m = Measured::new(letters, rules.hung, rules.air);
    let mut stops = stops(text, letters);
    stops.retain(|s| letters.get(*s).is_none_or(|l| l.at > rules.hung));
    let han =
        letters.iter().filter(|l| l.kind == Kind::Han).count() * 2 > letters.iter().filter(|l| !matches!(l.kind, Kind::Han | Kind::Space)).count();
    let words = if rules.fine && han && !rules.balance && m.width(0..letters.len()) > rules.width { words_of(text) } else { vec![] };
    let mut ranges = broken(&m, &stops, &words, rules.width, rules.hang);
    if rules.balance && ranges.len() > 1 && ranges.len() < 5 {
        ranges = balanced(&m, &stops, text, &ranges, rules).unwrap_or(ranges);
    }
    let mut spots = Vec::with_capacity(letters.len());
    let count = ranges.len();
    let lines = ranges
        .into_iter()
        .enumerate()
        .map(|(k, r)| {
            let end = m.shown(&r);
            let mut width = m.width(r.clone());
            let mut stretch = vec![0.; r.len()];
            let tabs = letters[r.clone()].iter().filter(|l| l.kind == Kind::Tab).count();
            if tabs > 0 && letters[r.end - 1].kind != Kind::Tab {
                // Each takes its part of what the line has left.
                let each = (rules.width - width).max(0.) / tabs as f32;
                for i in r.clone().skip(1).filter(|i| letters[i - 1].kind == Kind::Tab) {
                    stretch[i - r.start] = each;
                }
                width += each * tabs as f32;
            } else if han && rules.air && !rules.balance && k + 1 < count {
                // The mark at the end is set where the others' are, half out if need be, and the line is drawn out to meet it.
                let last = end.saturating_sub(1).max(r.start);
                let over = if letters[last].kind.is_mark() { letters[last].blank.1 } else { 0. };
                let slack = rules.width + over - width;
                if slack > 0. {
                    stretched(&m, r.start..end, slack, &mut stretch);
                    width += stretch.iter().sum::<f32>();
                }
            }
            let mut x = if r.start == 0 { -m.hung } else { 0. };
            for i in r.clone() {
                let first = i == r.start;
                let lead = if first { m.lead(i) } else { m.trim[i].0 };
                x += if first { 0. } else { m.air[i] } + stretch[i - r.start];
                let advance = m.advance(i, i + 1 >= end) - if first { m.lead(i) } else { 0. };
                spots.push(Spot { advance, draw: x - lead, x });
                x += advance;
            }
            let range = letters[r.start].at..letters.get(r.end).map_or(text.len(), |l| l.at);
            Line { letters: r, range, width }
        })
        .collect();
    Lines { lines, spots }
}

/// Draws a line out by up to `slack`, most at its spaces, never inside a word.
fn stretched(m: &Measured, r: Range<usize>, slack: f32, into: &mut [f32]) {
    let share = |i: usize| -> f32 {
        let (a, b) = (m.letters[i - 1].kind, m.letters[i].kind);
        match (a, b) {
            (Kind::Word | Kind::Other, Kind::Word | Kind::Other) | (_, Kind::Space) => 0.,
            (Kind::Space, _) => 1.6,
            (a, b) if a.is_mark() || b.is_mark() => 0.7,
            _ => 1.,
        }
    };
    let whole: f32 = (r.start + 1..r.end).map(share).sum();
    if whole <= 0. {
        return;
    }
    let each = slack / whole;
    // A line that would have to be pulled apart is better left short.
    if each > STRETCH * m.letters[r.start].em {
        return;
    }
    for i in r.start + 1..r.end {
        into[i - r.start] = each * share(i);
    }
}

/// The letters a line may start with, the end of the text included.
fn stops(text: &str, letters: &[Letter]) -> Vec<usize> {
    let mut found: Vec<usize> = unicode_linebreak::linebreaks(text).filter_map(|(at, _)| letters.binary_search_by_key(&at, |l| l.at).ok()).collect();
    found.push(letters.len());
    found
}

fn words_of(text: &str) -> Vec<usize> {
    WordSegmenter::new_dictionary(WordBreakInvariantOptions::default()).segment_str(text).collect()
}

/// The most a line is drawn out, in ems for each letter, to keep a word whole.
const GIVE: f32 = 0.06;
/// The fewest letters a last line has.
const FEWEST: usize = 3;
/// Drawn out so far for the last line's sake.
const GIVE_LAST: f32 = 0.09;

/// The lines. `words` says where words begin; without it lines are as long as they can be.
fn broken(m: &Measured, stops: &[usize], words: &[usize], width: f32, hang: bool) -> Vec<Range<usize>> {
    let fits = |r: Range<usize>| m.width(r.clone()) - m.over(&r, hang) <= width + 0.01;
    // Whether a line that ends here can still be drawn out to the others' length without anyone seeing it.
    let holds = |r: Range<usize>, give: f32| {
        let em = m.letters[r.start].em;
        width - m.width(r.clone()) <= give * em * r.len() as f32
    };
    let count = m.letters.len();
    let mut lines: Vec<Range<usize>> = vec![];
    let (mut start, mut next) = (0, 0);
    while start < count {
        while next < stops.len() && (stops[next] <= start || fits(start..stops[next])) {
            next += 1;
        }
        let far = next.checked_sub(1).map_or(0, |k| stops[k]);
        if far <= start {
            // A word longer than a line is cut where the line ends.
            let mut cut = start + 1;
            while cut + 1 < stops[next] && fits(start..cut + 1) {
                cut += 1;
            }
            lines.push(start..cut);
            start = cut;
            continue;
        }
        if far == count {
            lines.push(start..far);
            break;
        }
        let whole = |k: &usize| words.binary_search(&m.letters[*k].at).is_ok();
        let kept = stops[..next].iter().rev().copied().take_while(|k| *k > start && far - k <= 3).find(whole).filter(|k| holds(start..*k, GIVE));
        let cut = if words.is_empty() { far } else { kept.unwrap_or(far) };
        lines.push(start..cut);
        start = cut;
        next = next.saturating_sub(4);
    }
    // A last line of a letter or two gets some of the line before it.
    if let (false, [.., before, last]) = (words.is_empty(), lines.as_mut_slice())
        && m.shown(last) - last.start < FEWEST
    {
        let least = m.shown(last).saturating_sub(FEWEST);
        let ways = || stops.iter().rev().copied().skip_while(|k| *k > least).take_while(|k| *k > before.start && last.start - k <= 5);
        let whole = ways().find(|k| words.binary_search(&m.letters[*k].at).is_ok() && holds(before.start..*k, GIVE_LAST));
        if let Some(k) = whole.or_else(|| ways().find(|k| holds(before.start..*k, GIVE_LAST))) {
            before.end = k;
            last.start = k;
        }
    }
    lines
}

/// Breaks a heading into as many lines as it needs, about as long as each other, and where a person reading it aloud might breathe:
/// after a comma rather than between words, and never between "of" and what it is of.
fn balanced(m: &Measured, stops: &[usize], text: &str, needed: &[Range<usize>], rules: Rules) -> Option<Vec<Range<usize>>> {
    // A word had to be cut, so there is nothing to choose.
    if needed.iter().any(|r| !stops.contains(&r.end)) {
        return None;
    }
    let words = words_of(text);
    // A word of one letter leans on its neighbour more often than not.
    let alone = |k: usize| words.get(k).zip(words.get(k + 1)).is_some_and(|(a, b)| text[*a..*b].chars().count() == 1);
    let harm = |i: usize| -> f32 {
        let Some(before) = m.letters[..i].iter().rfind(|l| l.kind != Kind::Space) else { return 0. };
        let char_at = |l: &Letter| text[l.at..].chars().next().unwrap_or(' ');
        let (last, next) = (char_at(before), char_at(&m.letters[i]));
        match before.kind {
            Kind::Stop => 0.,
            _ if rules.fine && "和與跟或及並但而".contains(next) => 0.04,
            _ if rules.fine && last == '的' => 0.08,
            _ if words.binary_search(&m.letters[i].at).is_err() => 0.5,
            _ if "的之和與跟或在是把被對從向給為不很最更太每各第這那幾".contains(last) || "的了嗎呢吧啊著過們裡上下中".contains(next) => {
                0.3
            }
            Kind::Close => 0.02,
            _ if last.is_ascii_digit() && !next.is_ascii() => 0.4,
            _ if last.is_ascii_digit() && text[m.letters[i].at..].chars().take_while(|c| c.is_alphabetic()).count() < 8 => 0.3,
            _ if rules.fine && words.binary_search(&m.letters[i].at).is_ok_and(|k| alone(k) || k > 0 && alone(k - 1)) => 0.16,
            _ if m.letters[i - 1].kind == Kind::Space => 0.05,
            _ => 0.08,
        }
    };
    let whole = m.width(0..m.letters.len()) / needed.len() as f32;
    let cost = |r: Range<usize>| -> Option<f32> {
        let width = m.width(r.clone());
        (width - m.over(&r, rules.hang) <= rules.width + 0.01).then(|| ((width - whole) / rules.width).powi(2) * 2.)
    };
    // The best way to set all up to each stop in one line, then in two, and so on.
    let mut best: Vec<Option<(f32, Vec<usize>)>> = stops.iter().map(|s| Some((cost(0..*s)?, vec![0]))).collect();
    for _ in 1..needed.len() {
        best = (0..stops.len())
            .map(|k| {
                let ways = (0..k).filter_map(|j| {
                    let (so_far, starts) = best[j].as_ref()?;
                    Some((so_far + harm(stops[j]) + cost(stops[j]..stops[k])?, starts, stops[j]))
                });
                let (cost, starts, start) = ways.min_by(|a, b| a.0.total_cmp(&b.0))?;
                Some((cost, starts.iter().copied().chain([start]).collect()))
            })
            .collect();
    }
    let (_, starts) = best.pop()??;
    Some((0..starts.len()).map(|i| starts[i]..starts.get(i + 1).copied().unwrap_or(m.letters.len())).collect())
}

impl Lines {
    /// The line a place in the text is on. Where a line was broken the place is both at the end of one and the start of
    /// the next; `late` says it is the end.
    pub fn line_of(&self, at: usize, late: bool) -> usize {
        let after = self.lines.partition_point(|l| l.range.start <= at).saturating_sub(1);
        if late && after > 0 && self.lines[after].range.start == at { after - 1 } else { after }
    }

    /// Where the caret stands on a line.
    pub fn x_of(&self, letters: &[Letter], at: usize, line: usize) -> f32 {
        let l = &self.lines[line];
        if at >= l.range.end {
            return l.letters.clone().last().map_or(0., |i| self.spots[i].x + self.spots[i].advance);
        }
        let i = letters.partition_point(|l| l.at <= at).saturating_sub(1).clamp(l.letters.start, l.letters.end.max(1) - 1);
        self.spots.get(i).map_or(0., |s| s.x)
    }

    /// The place nearest to a point on a line, and whether it is the line's end where the next begins.
    pub fn at_x(&self, letters: &[Letter], x: f32, line: usize) -> (usize, bool) {
        let l = &self.lines[line];
        for i in l.letters.clone() {
            let s = self.spots[i];
            if x < s.x + s.advance / 2. {
                return (letters[i].at, false);
            }
        }
        let last = line + 1 == self.lines.len();
        // The space a line was broken at is not seen; the caret goes before it.
        if !last && let Some(i) = l.letters.clone().last().filter(|i| letters[*i].kind == Kind::Space) {
            return (letters[i].at, false);
        }
        (l.range.end, !last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font whose Chinese is square, whose Latin is half as wide, and whose marks stand in one half of their square.
    fn letters(text: &str) -> Vec<Letter> {
        text.char_indices()
            .map(|(at, c)| {
                let kind = Kind::of(c);
                let blank = match kind {
                    Kind::Open => (5., 1.),
                    Kind::Close | Kind::Stop => (1., 5.),
                    _ => (0., 0.),
                };
                Letter { advance: if kind.is_mark() || kind == Kind::Han { 10. } else { 5. }, at, blank, em: 10., kind }
            })
            .collect()
    }

    fn lines(text: &str, width: f32) -> Vec<String> {
        broken_with(text, Rules { air: true, balance: false, fine: false, hang: true, hung: 0, width })
    }

    fn broken_with(text: &str, rules: Rules) -> Vec<String> {
        set(text, &letters(text), rules).lines.iter().map(|l| text[l.range.clone()].to_owned()).collect()
    }

    #[test]
    fn a_mark_hangs_rather_than_start_a_line() {
        assert_eq!(lines("冬天的水，會結冰。", 40.), ["冬天的水，", "會結冰。"]);
        assert_eq!(lines("冬天的「水」會", 40.), ["冬天的", "「水」會"]);
    }

    #[test]
    fn words_stay_whole_and_last_lines_are_not_short() {
        let with = |text: &str, width: f32| broken_with(text, Rules { air: true, balance: false, fine: true, hang: true, hung: 0, width });
        let long = "這一季的教育方案同樣受到各地學期長短不一的影響而在今年的十二月回落了一點點然後才又慢慢回來";
        assert!(with(long, 280.)[0].ends_with("今年的"), "{:?}", with(long, 280.));
        let left = with("冬天的水會從上面開始結成很厚很厚的一層冰。", 190.);
        assert!(left.len() == 2 && left[1].chars().count() >= 3, "{left:?}");
    }

    #[test]
    fn a_tab_sends_the_rest_to_the_end() {
        let text = "ab\tcd";
        let set = set(text, &letters(text), Rules { air: true, balance: false, fine: false, hang: true, hung: 0, width: 200. });
        assert_eq!(set.lines.len(), 1);
        assert!((set.lines[0].width - 200.).abs() < 0.01 && (set.spots[4].x + set.spots[4].advance - 200.).abs() < 0.01);
    }

    #[test]
    fn a_number_stands_before_the_line() {
        let text = "四、冬天的水";
        let set = set(text, &letters(text), Rules { air: true, balance: false, fine: false, hang: true, hung: "四、".len(), width: 40. });
        assert_eq!((set.lines.len(), set.spots[2].x, set.lines[0].width), (1, 0., 40.));
        assert!(set.spots[0].x < -15.);
    }

    #[test]
    fn chinese_and_latin_have_the_same_air_typed_or_not() {
        let width = |t: &str| set(t, &letters(t), Rules { air: true, balance: false, fine: false, hang: true, hung: 0, width: 900. }).lines[0].width;
        assert!((width("用iceoff寫") - width("用 iceoff 寫")).abs() < 0.01);
        assert!((width("用a") - (15. + AIR * 10.)).abs() < 0.01);
    }

    #[test]
    fn two_marks_leave_no_hole() {
        let t = "好。」他說";
        let s = set(t, &letters(t), Rules { air: true, balance: false, fine: false, hang: true, hung: 0, width: 900. });
        assert!((s.spots[2].x - (20. - (6. - 2.4))).abs() < 0.01);
    }

    #[test]
    fn lines_of_chinese_end_together() {
        let t = "冬天的水面上結了一層薄薄的冰而魚還在底下游著呢";
        let s = set(t, &letters(t), Rules { air: true, balance: false, fine: false, hang: true, hung: 0, width: 105. });
        assert!(s.lines[..s.lines.len() - 1].iter().all(|l| (l.width - 105.).abs() < 0.01), "{:?}", s.lines);
        assert!(s.lines.last().unwrap().width < 105.);
    }

    #[test]
    fn a_heading_in_two_lines_has_no_lone_letter() {
        let set = |text| broken_with(text, Rules { air: true, balance: true, fine: false, hang: true, hung: 0, width: 100. });
        assert_eq!(set("冬天的水面為什麼會結冰"), ["冬天的水面", "為什麼會結冰"]);
        assert_eq!(set("冬天的湖，為什麼不會結到底"), ["冬天的湖，", "為什麼不會結到底"]);
        assert_eq!(set("Mac上冬天的湖都結成冰了"), ["Mac上冬天的湖", "都結成冰了"]);
        assert_eq!(set("Why a lake never freezes"), ["Why a lake ", "never freezes"]);
    }

    #[test]
    fn a_word_too_long_is_cut_and_nothing_is_lost() {
        for width in [1., 7., 23., 50., 120.] {
            for text in [
                "a",
                "extraordinarily long words, 跟中文（混在一起）。 ",
                "   ",
                "https://example.com/a/very/long/path?with=things",
                "「」「」。。。",
            ] {
                let l = letters(text);
                let s = set(text, &l, Rules { air: true, balance: false, fine: false, hang: false, hung: 0, width });
                assert_eq!(s.lines.iter().map(|l| &text[l.range.clone()]).collect::<String>(), text);
                assert_eq!(s.spots.len(), l.len());
                // Pressing where the caret is put finds the same place again.
                for (k, line) in s.lines.iter().enumerate() {
                    for i in line.letters.clone().filter(|i| s.spots[*i].advance > 0.1) {
                        assert_eq!(s.at_x(&l, s.x_of(&l, l[i].at, k) + 0.01, k).0, l[i].at);
                    }
                }
            }
        }
    }
}
