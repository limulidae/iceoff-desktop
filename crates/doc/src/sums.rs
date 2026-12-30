//! Totals of tables. One that added up and no longer does, because a figure above it changed or a row went, is noticed,
//! and what it should be is known. One that never added up is left alone: it may mean something else.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use crate::block::{Block, Table, is_row_gone, is_sum};
use crate::rich::Rich;
use crate::wet::soak_words;

/// A figure as it is written: what stands before and after it, and its worth in ten thousandths.
struct Figure {
    before: String,
    after: String,
    worth: i64,
    places: usize,
    commas: bool,
}

/// A way of reading words: as they were, or as they will be.
type Then = fn(&Rich) -> Rich;

const ONE: i64 = 10_000;

fn figure(text: &str) -> Option<Figure> {
    let t = text.trim();
    let from = t.find(|c: char| c.is_ascii_digit())?;
    let to = t.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (before, digits, after) = (&t[..from], &t[from..to], &t[to..]);
    let (mut sign, mut name) = (1, before.to_owned());
    for minus in ['-', '−', '–'] {
        if name.contains(minus) {
            (sign, name) = (-1, name.replace(minus, ""));
        }
    }
    let known = |s: &str, of: &[&str]| s.trim().is_empty() || of.contains(&s.trim());
    if !known(&name, &["$", "NT$", "NT", "US$", "USD", "TWD", "€", "£", "¥", "＄", "￥", "+"]) || !known(after, &["元", "萬元", "萬", "万元", "万"])
    {
        return None;
    }
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let commas = whole.contains(',');
    if commas {
        let mut groups = whole.split(',');
        let first = groups.next().map_or(0, str::len);
        if !(1..=3).contains(&first) || groups.any(|g| g.len() != 3) {
            return None;
        }
    }
    let whole = whole.replace(',', "");
    if whole.len() > 13 || part.len() > 4 || !whole.chars().chain(part.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let worth = whole.parse::<i64>().ok()? * ONE + if part.is_empty() { 0 } else { format!("{part:0<4}").parse::<i64>().ok()? };
    Some(Figure { before: name, after: after.to_owned(), worth: sign * worth, places: part.len(), commas })
}

fn is_nothing(text: &str) -> bool {
    matches!(text.trim(), "" | "-" | "–" | "—" | "−")
}

/// A worth written the way the figure was that stood there.
fn written(worth: i64, like: &Figure, places: usize, commas: bool) -> String {
    let (whole, part) = (worth.abs() / ONE, worth.abs() % ONE);
    let mut digits = whole.to_string();
    if commas {
        let mut at = digits.len();
        while at > 3 {
            at -= 3;
            digits.insert(at, ',');
        }
    }
    if places > 0 {
        digits.push('.');
        digits.push_str(&format!("{part:04}")[..places]);
    }
    let sign = if worth < 0 { "-" } else { "" };
    format!("{sign}{}{digits}{}", like.before, like.after)
}

/// A table with only the rows that are there, and its figures read.
struct Grid {
    /// Which rows of the table these are.
    rows: Vec<usize>,
    text: Vec<Vec<String>>,
    /// Columns that hold nothing but figures.
    figures: Vec<usize>,
    worth: Vec<Vec<i64>>,
    /// The row that adds up those above it.
    total: Option<usize>,
    /// Rows that are added up, from the first.
    first: usize,
}

impl Grid {
    fn of(t: &Table, then: Then, all: bool) -> Option<Self> {
        let rows: Vec<usize> = (0..t.rows.len()).filter(|r| all || !is_row_gone(&t.rows[*r])).collect();
        let text: Vec<Vec<String>> = rows.iter().map(|r| t.rows[*r].iter().map(|c| then(c).text().trim().to_owned()).collect()).collect();
        // A row that is new was not there before.
        let (rows, text): (Vec<_>, Vec<_>) = rows.into_iter().zip(text).filter(|(_, t)| t.iter().any(|c| !c.is_empty())).unzip();
        let first = usize::from(t.head);
        if rows.len() < first + 2 {
            return None;
        }
        let sums: Vec<usize> = (first..rows.len()).filter(|r| is_sum(&text[*r][0])).collect();
        // Parts that are added up on their own would be counted twice.
        let total = match sums[..] {
            [r] if r + 1 == rows.len() => Some(r),
            [] => None,
            _ => return None,
        };
        let is_one = |c: &usize| {
            let all = text[first..].iter().map(|r| &r[*c]);
            all.clone().all(|t| is_nothing(t) || figure(t).is_some()) && all.filter(|t| figure(t).is_some()).count() >= 2
        };
        let figures: Vec<usize> = (1..t.columns()).filter(is_one).collect();
        let worth = text.iter().map(|r| r.iter().map(|c| figure(c).map_or(0, |f| f.worth)).collect()).collect();
        Some(Self { rows, text, figures, worth, total, first })
    }

    fn below(&self, column: usize) -> Option<i64> {
        let total = self.total.filter(|t| *t >= self.first + 2)?;
        Some(self.worth[self.first..total].iter().map(|r| r[column]).sum())
    }

    /// What the figures of a row come to that stand before the last.
    fn beside(&self, row: usize) -> Option<(usize, i64)> {
        let (last, others) = self.figures.split_last().filter(|(_, o)| o.len() >= 2)?;
        Some((*last, others.iter().map(|c| self.worth[row][*c]).sum()))
    }

    fn head(&self, column: usize) -> &str {
        if self.first > 0 { &self.text[0][column] } else { "" }
    }

    fn says(&self, row: usize, column: usize) -> (String, String, String) {
        (self.text[row][0].clone(), self.head(column).to_owned(), self.text[row][column].clone())
    }

    /// Whether the last of each row is what the others come to.
    fn is_added_across(&self) -> bool {
        let rows = self.first..self.worth.len();
        rows.len() >= 2
            && rows.clone().all(|r| self.beside(r).is_some_and(|(last, sum)| self.worth[r][last] == sum))
            && rows.into_iter().any(|r| self.beside(r).is_some_and(|b| b.1 != 0))
    }
}

/// A total that no longer adds up.
#[derive(Clone, Debug, PartialEq)]
pub struct Off {
    pub cell: usize,
    pub should: String,
}

/// The totals that were seen to add up.
#[derive(Default)]
pub struct Sums {
    down: HashSet<(String, String, String)>,
    across: HashSet<(String, String, String)>,
}

impl Sums {
    /// Remembers which totals of a table add up, as it is and as it was before the wet ink.
    pub fn learn(&mut self, t: &Table) {
        let wet = t.rows.iter().flatten().any(|c| c.has(|l| l.wet.is_some() || l.gone));
        let then: &[(Then, bool)] = if wet { &[(Rich::original, true), (Rich::settled, false)] } else { &[(Rich::clone, false)] };
        // Where a total was right before a change, it is to be right after it, whatever the change says it is.
        let mut were: HashSet<(String, String)> = HashSet::new();
        let mut across = false;
        for (then, all) in then {
            let Some(g) = Grid::of(t, *then, *all) else { continue };
            for c in &g.figures {
                let Some(total) = g.total else { break };
                let is = (g.text[total][0].clone(), g.head(*c).to_owned());
                if g.below(*c).is_some_and(|sum| sum != 0 && sum == g.worth[total][*c]) || were.contains(&is) {
                    self.down.insert(g.says(total, *c));
                    were.insert(is);
                }
            }
            across |= g.is_added_across();
            if across {
                self.across.extend((g.first..g.worth.len()).filter_map(|r| Some(g.says(r, g.beside(r)?.0))));
            }
        }
    }

    /// Totals that were right and are not any more, with what they should be.
    pub fn off(&self, t: &Table) -> Vec<Off> {
        if self.down.is_empty() && self.across.is_empty() {
            return vec![];
        }
        let Some(mut g) = Grid::of(t, Rich::settled, false) else { return vec![] };
        let mut made = vec![];
        let mut mend = |g: &mut Grid, row: usize, column: usize, sum: i64| {
            let Some(old) = figure(&g.text[row][column]).filter(|f| f.worth != sum) else { return };
            let of = |what: fn(&Figure) -> usize| {
                let down = (g.first..g.rows.len()).map(|r| (r, column));
                let across = g.figures.iter().map(|c| (row, *c));
                down.chain(across).filter_map(|(r, c)| figure(&g.text[r][c])).map(|f| what(&f)).max().unwrap_or(0)
            };
            // As many places as the figures it adds have, and none that say nothing.
            let mut places = old.places;
            while places < of(|f| f.places) && sum % [ONE, 1000, 100, 10, 1][places] != 0 {
                places += 1;
            }
            let should = written(sum, &old, places, old.commas || (old.worth.abs() < 1000 * ONE && of(|f| usize::from(f.commas)) > 0));
            made.push(Off { cell: g.rows[row] * t.columns() + column, should });
            g.worth[row][column] = sum;
        };
        let last = g.total.unwrap_or(g.rows.len());
        for r in g.first..last {
            if let Some((column, sum)) = g.beside(r).filter(|(c, _)| self.across.contains(&g.says(r, *c))) {
                mend(&mut g, r, column, sum);
            }
        }
        if let Some(total) = g.total {
            for c in g.figures.clone() {
                if let Some(sum) = g.below(c).filter(|_| self.down.contains(&g.says(total, c))) {
                    mend(&mut g, total, c, sum);
                }
            }
        }
        made
    }
}

/// A table with its totals put right. Where there is wet ink, they are wet too, and so go back with the rest.
pub fn mended(t: &Table, off: &[Off]) -> Table {
    let wet = t.rows.iter().flatten().any(|c| c.has(|l| l.wet.is_some() || l.gone));
    let mut made = t.clone();
    for one in off {
        let old = t.cell(one.cell);
        let mut look = old.look_at(0);
        (look.wet, look.gone) = (None, false);
        let new = Rich::with(&one.should, look);
        *made.cell_mut(one.cell) = if wet { soak_words(&old.original(), &new) } else { new };
    }
    made
}

/// A total that was put right, and may be told in the text too: 本季營收 4,820 萬元.
#[derive(Clone, Debug, PartialEq)]
pub struct Echo {
    pub was: String,
    pub is: String,
    /// What the table counts, as far as it says so: 萬元, 人. The text may count something else that comes to the same figure.
    pub unit: String,
}

/// What figures of money are followed by. A table seldom says it at each of them.
const MONEY: [&str; 12] = ["元", "萬", "万", "億", "亿", "塊", "块", "圓", "NT", "USD", "TWD", "dollar"];
/// What stands before a figure that only names something.
const NAMING: [&str; 14] = ["第", "編號", "编号", "號碼", "号码", "字號", "字号", "電話", "电话", "分機", "分机", "No.", "no.", "#"];

impl Echo {
    /// Whether a figure of the text may be that of the table: it counts the same, or neither says what it counts, or it is money.
    fn is_meant(&self, before: &str, after: &str) -> bool {
        if NAMING.iter().any(|n| before.trim_end().ends_with(n)) || before.ends_with(['-', '/']) || after.starts_with(['-', '/', ':']) {
            return false;
        }
        let after = after.trim_start_matches(' ');
        let money = |t: &str| MONEY.iter().any(|m| t.starts_with(m));
        let counts = after
            .chars()
            .next()
            .filter(|c| "%％‰年月日天週周時时分秒條条項项人位家件台輛辆戶户坪頁页次份個个張张本歲岁樓楼號号公平度倍".contains(*c));
        match counts {
            None => true,
            Some(c) => self.unit.contains(c) && !money(after),
        }
    }

    /// What a mended total was and is, if it is a figure one would know again.
    pub fn of(t: &Table, off: &Off) -> Option<Self> {
        let bare = |t: &str| t.trim_matches(|c: char| !c.is_ascii_digit()).to_owned();
        let column = off.cell % t.columns();
        // Beside the figure, in the head of its column, or in the corner where it holds for all of them.
        let says = [t.cell(off.cell), t.cell(column), t.cell(0)].map(|c| c.settled().text().to_owned());
        let unit = says.iter().map(|s| s.trim_matches(|c: char| c.is_ascii_digit() || c == ',' || c == '.')).collect::<Vec<_>>().join(" ");
        let one = Self { was: bare(t.cell(off.cell).settled().text()), is: bare(&off.should), unit };
        (one.was != one.is && one.was.chars().filter(char::is_ascii_digit).count() >= 3).then_some(one)
    }

    /// Where the text still tells the old total. Nowhere, once the table is as it was, or while it is not settled what it says.
    pub fn places(&self, blocks: &[Arc<Block>]) -> Vec<(usize, Range<usize>)> {
        let cells = || blocks.iter().filter_map(|b| b.as_table()).flat_map(|t| t.rows.iter().flatten());
        let says = |of: &str| cells().any(|c| c.text().contains(of) && !of_figure(c.text(), of).is_empty() && !c.has(|l| l.wet.is_some() || l.gone));
        if !says(&self.is) || says(&self.was) {
            return vec![];
        }
        let texts = blocks.iter().enumerate().filter(|(_, b)| matches!(***b, Block::Para(_)));
        let of = |text: &str| of_figure(text, &self.was).into_iter().filter(|r| self.is_meant(&text[..r.start], &text[r.end..])).collect::<Vec<_>>();
        texts.flat_map(|(i, b)| of(b.words(0).text()).into_iter().map(move |r| (i, r))).collect()
    }
}

/// Where a figure stands in a text, and is not part of another.
fn of_figure(text: &str, figure: &str) -> Vec<Range<usize>> {
    let whole = |r: &Range<usize>| {
        let (before, after) = (&text[..r.start], &text[r.end..]);
        let mut next = after.chars();
        let goes_on = match next.next() {
            Some(c) if c.is_ascii_digit() => true,
            Some(',' | '.') => next.next().is_some_and(|c| c.is_ascii_digit()),
            _ => false,
        };
        !goes_on && !before.ends_with(|c: char| c.is_ascii_digit() || c == ',' || c == '.')
    };
    text.match_indices(figure).map(|(i, m)| i..i + m.len()).filter(whole).collect()
}

/// Cells that are totals before a change and after it. They were counted, so nothing is lost in them.
pub(crate) fn counted(t: &Table) -> Vec<usize> {
    let right = |then: Then, all: bool| -> HashSet<usize> {
        let Some(g) = Grid::of(t, then, all) else { return HashSet::new() };
        let mut made = HashSet::new();
        if let Some(total) = g.total {
            made.extend(g.figures.iter().filter(|c| g.below(**c) == Some(g.worth[total][**c])).map(|c| g.rows[total] * t.columns() + c));
        }
        if g.is_added_across() {
            made.extend((g.first..g.worth.len()).filter_map(|r| Some(g.rows[r] * t.columns() + g.beside(r)?.0)));
        }
        made
    };
    right(Rich::original, true).intersection(&right(Rich::settled, false)).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Role;
    use crate::wet::soak;

    fn table(rows: &[&[&str]]) -> Table {
        let widths = vec![1. / rows[0].len() as f32; rows[0].len()];
        Table { head: true, rows: rows.iter().map(|r| r.iter().map(|c| Rich::plain(c)).collect()).collect(), widths }
    }

    fn should(s: &Sums, t: &Table) -> Vec<String> {
        s.off(t).into_iter().map(|o| format!("{} {}", o.cell, o.should)).collect()
    }

    #[test]
    fn a_total_that_was_right_is_put_right() {
        let mut s = Sums::default();
        let rent: &[&[&str]] = &[
            &["項目", "金額（元）", "負擔"],
            &["租金", "62,000", "乙方"],
            &["停車位", "6,000", "乙方"],
            &["管理費", "3,456", "乙方"],
            &["合計", "71,456", ""],
        ];
        s.learn(&table(rent));
        assert!(s.off(&table(rent)).is_empty());
        let mut now = rent.to_vec();
        now[1] = &["租金", "65,000.5", "乙方"];
        assert_eq!(should(&s, &table(&now)), ["13 74,456.5"]);
        assert_eq!(mended(&table(&now), &s.off(&table(&now))).cell(13).text(), "74,456.5");
        // While a figure is being typed it may be none.
        now[1] = &["租金", "", "乙方"];
        assert_eq!(should(&s, &table(&now)), ["13 9,456"]);
        now[1] = &["租金", "約六萬", "乙方"];
        assert!(s.off(&table(&now)).is_empty());
    }

    #[test]
    fn one_that_never_was_is_left_alone() {
        let mut s = Sums::default();
        let t: &[&[&str]] = &[&["項目", "金額"], &["一", "10"], &["二", "20"], &["合計", "40"]];
        s.learn(&table(t));
        assert!(s.off(&table(t)).is_empty());
        let mut now = t.to_vec();
        now[1] = &["一", "15"];
        assert!(s.off(&table(&now)).is_empty());
        // Shares and years are added up by nobody.
        s.learn(&table(&[&["項目", "占比"], &["一", "40%"], &["二", "60%"], &["合計", "100%"]]));
        assert!(s.down.is_empty() && s.across.is_empty());
    }

    #[test]
    fn totals_follow_across_and_down() {
        let mut s = Sums::default();
        let t: &[&[&str]] = &[
            &["方案", "十月", "十一月", "十二月", "本季"],
            &["企業", "820", "905", "1,010", "2,735"],
            &["個人", "540", "555", "548", "1,643"],
            &["教育", "142", "168", "132", "442"],
            &["合計", "1,502", "1,628", "1,690", "4,820"],
        ];
        s.learn(&table(t));
        let mut now = t.to_vec();
        now[1] = &["企業", "820", "905", "1,100", "2,735"];
        assert_eq!(should(&s, &table(&now)), ["9 2,825", "23 1,780", "24 4,910"]);
        let right = mended(&table(&now), &s.off(&table(&now)));
        assert!(s.off(&right).is_empty());
        // And from there it goes on.
        s.learn(&right);
        now = vec![
            t[0],
            &["企業", "820", "905", "1,100", "2,825"],
            &["個人", "0", "555", "548", "1,643"],
            t[3],
            &["合計", "1,502", "1,628", "1,780", "4,910"],
        ];
        assert_eq!(should(&s, &table(&now)), ["14 1,103", "21 962", "24 4,370"]);
    }

    #[test]
    fn the_text_is_told_of_a_new_total() {
        let old = table(&[&["項目", "金額"], &["租金", "4,000"], &["停車位", "820"], &["合計", "NT$4,820"]]);
        let off = Off { cell: 7, should: "NT$4,900".into() };
        let echo = Echo::of(&old, &off).unwrap();
        assert_eq!((echo.was.as_str(), echo.is.as_str()), ("4,820", "4,900"));
        let text = Arc::new(Block::para(Role::Body, "共 4,820 元，不是 14,820 或 4,820.5。"));
        assert!(echo.places(&[text.clone(), Arc::new(Block::Table(old.clone()))]).is_empty());
        assert_eq!(echo.places(&[text, Arc::new(Block::Table(mended(&old, &[off])))]), [(0, 4..9)]);
        // What counts something else, or only names it, is not the total.
        let now = Arc::new(Block::Table(mended(&old, &[Off { cell: 7, should: "NT$4,900".into() }])));
        let told = |text: &str| echo.places(&[Arc::new(Block::para(Role::Body, text)), now.clone()]).len();
        assert_eq!(told("營收 4,820 萬元"), 1);
        assert_eq!(told("a total of 4,820 this quarter"), 1);
        for other in ["共 4,820 人到場", "編號 4,820", "漲了 4,820%", "分機 4,820", "第 4,820 號", "2026-4,820"] {
            assert_eq!(told(other), 0, "{other}");
        }
        let people = table(&[&["場次", "人數（人）"], &["一", "4,000"], &["二", "820"], &["合計", "4,820"]]);
        let echo = Echo::of(&people, &Off { cell: 7, should: "4,900".into() }).unwrap();
        let now = Arc::new(Block::Table(mended(&people, &[Off { cell: 7, should: "4,900".into() }])));
        assert_eq!(echo.places(&[Arc::new(Block::para(Role::Body, "共 4,820 人到場")), now]).len(), 1);
        // A small figure stands for many things.
        assert_eq!(Echo::of(&table(&[&["", ""], &["合計", "20"]]), &Off { cell: 3, should: "25".into() }), None);
    }

    #[test]
    fn a_row_that_goes_takes_its_figure_from_the_total() {
        let mut s = Sums::default();
        let old = table(&[&["項目", "金額"], &["租金", "62,000"], &["停車位", "6,000"], &["管理費", "3,456"], &["合計", "71,456"]]);
        let new = table(&[&["項目", "金額"], &["租金", "62,000"], &["管理費", "3,456"], &["合計", "71,456"]]);
        let wet = soak(&[Arc::new(Block::Table(old))], &[Block::Table(new)], false);
        let Block::Table(t) = &*wet[0] else { panic!() };
        s.learn(t);
        assert_eq!(should(&s, t), ["9 65,456"]);
        let right = mended(t, &s.off(t));
        assert_eq!((right.cell(9).settled().text(), right.cell(9).original().text()), ("65,456", "71,456"));
        assert_eq!(counted(&right), [9]);
        // An AI that adds up itself, and wrongly.
        let old = table(&[&["項目", "金額"], &["租金", "62,000"], &["停車位", "6,000"], &["合計", "68,000"]]);
        let new = table(&[&["項目", "金額"], &["租金", "60,000"], &["停車位", "6,000"], &["合計", "67,000"]]);
        let wet = soak(&[Arc::new(Block::Table(old))], &[Block::Table(new)], false);
        let Block::Table(t) = &*wet[0] else { panic!() };
        s.learn(t);
        assert_eq!(should(&s, t), ["7 66,000"]);
        let l = crate::facts::loss(&[Arc::new(Block::Table(right))], 0..1);
        assert_eq!((l.lost, l.new), (vec!["停車位 6,000".to_owned()], vec![]));
    }
}
