//! Which charts make sense of a table, and the same chart in another look.

use iceoff_calc::{Area, At, Book, Feed, Graph, Source, Value, letters, sheet_name};
use iceoff_chart::{Chart, Kind, Series, Stack};

use crate::words as say;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Look {
    Bars,
    Lying,
    Stacked,
    Whole,
    Line,
    Area,
    Pie,
    Ring,
    Dots,
}

/// A chart that would do, and what it needs for that: sums that nobody has made yet.
#[derive(Clone, Debug)]
pub struct Offer {
    pub graph: Graph,
    pub sums: Option<Sums>,
    pub name: String,
}

/// For each name in one column, what stands beside it in another, added up.
#[derive(Clone, Debug, PartialEq)]
pub struct Sums {
    pub by: u32,
    /// None if the rows are only counted.
    pub of: Option<u32>,
    pub rows: (u32, u32),
    /// Each name, and for a month its first day and that of the next.
    pub each: Vec<(String, Option<(f64, f64)>)>,
    pub heads: (String, String),
}

/// A table as it is seen by somebody who wants to draw it.
#[derive(Clone, Debug)]
pub struct Table {
    pub sheet: u32,
    pub head: Option<u32>,
    pub rows: (u32, u32),
    pub label: Option<u32>,
    /// What it is about in time.
    is_time: bool,
    /// Columns of numbers.
    pub numbers: Vec<u32>,
    words: Vec<u32>,
    days: Option<u32>,
}

pub fn is_sum(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    ["合計", "總計", "小計", "總和", "加總", "总计", "合计", "total", "sum", "subtotal", "grand total"].contains(&n.as_str())
}

/// Numbers that only tell one from the other.
fn is_name_like(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    ["編號", "序號", "代號", "號碼", "電話", "手機", "統編", "郵遞區號", "編碼", "項次"].iter().any(|w| n.contains(w))
        || matches!(n.as_str(), "id" | "no" | "no." | "#" | "zip" | "phone")
}

fn is_time_like(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    let n = n.trim_start_matches(|c: char| c.is_ascii_digit() || " /-.年度第民國一二三四五六七八九十".contains(c));
    ["月", "年", "日", "週", "周", "季", "月份", "季度", "年度", "q1", "q2", "q3", "q4"].iter().any(|w| n.starts_with(w))
        || ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec", "mon", "tue", "wed", "thu", "fri", "sat", "sun"]
            .iter()
            .any(|w| n.starts_with(w) && n.len() < 10)
}

fn said(book: &Book, id: (u32, At)) -> String {
    let style = book.style_at(id);
    let format = style.format.as_ref().map(|f| iceoff_calc::Format::read(f)).unwrap_or_default();
    format.show(book.see(id), 11).text.trim().to_owned()
}

fn is_moment(book: &Book, id: (u32, At)) -> bool {
    book.style_at(id).format.as_ref().is_some_and(|f| iceoff_calc::Format::read(f).is_moment())
}

pub fn read(book: &Book, sheet: u32, area: Area, has_head: bool, wanted: Option<(u32, u32)>) -> Option<Table> {
    let head = has_head.then_some(area.from.row);
    let first = area.from.row + u32::from(has_head);
    let mut last = area.to.row;
    let name = |c: u32| head.map(|r| said(book, (sheet, At::new(r, c)))).unwrap_or_default();
    while last > first && (area.from.column..=area.to.column).any(|c| matches!(book.see((sheet, At::new(last, c))), Value::Text(t) if is_sum(t))) {
        last -= 1;
    }
    let (mut numbers, mut words, mut days, mut years) = (vec![], vec![], None, None);
    for c in area.from.column..=area.to.column {
        let (mut n, mut w, mut d, mut y) = (0, 0, 0, 0);
        for r in first..=last.min(first + 400) {
            let id = (sheet, At::new(r, c));
            match book.see(id) {
                Value::Number(_) if is_moment(book, id) => d += 1,
                Value::Number(v) => {
                    n += 1;
                    y += usize::from((1900. ..2150.).contains(v) && v.fract() == 0.);
                }
                Value::Text(_) => w += 1,
                _ => {}
            }
        }
        let all = n + w + d;
        if all == 0 {
        } else if d * 2 > all {
            days = days.or(Some(c));
        } else if w * 2 > all {
            words.push(c);
        } else if n * 2 > all {
            // Years on the left are what the others are about.
            if y == n && years.is_none() && numbers.is_empty() && n > 1 {
                years = Some(c);
            } else if !is_name_like(&name(c)) {
                numbers.push(c);
            }
        }
    }
    let label = [days, years, words.first().copied()].into_iter().flatten().min();
    if numbers.len() > 2 {
        numbers.retain(|c| !is_sum(&name(*c)));
    }
    if let Some((from, to)) = wanted {
        let some: Vec<u32> = numbers.iter().copied().filter(|c| (from..=to).contains(c)).collect();
        if !some.is_empty() {
            numbers = some;
        }
    }
    let is_time = label
        .is_some_and(|l| Some(l) == days || Some(l) == years || (first..=last).take(12).all(|r| is_time_like(&said(book, (sheet, At::new(r, l))))));
    (last > first || numbers.len() > 1).then_some(Table { days, head, is_time, label, numbers, rows: (first, last), sheet, words })
}

fn place(book: &Book, sheet: u32, a: Area) -> Source {
    let name = book.sheet(sheet).map(|s| sheet_name(&s.name)).unwrap_or_default();
    let one = |at: At| format!("${}${}", letters(at.column), at.row + 1);
    let text = if a.is_one() { format!("{name}!{}", one(a.from)) } else { format!("{name}!{}:{}", one(a.from), one(a.to)) };
    iceoff_calc::read(&text).map(|f| vec![f]).unwrap_or_default()
}

/// The series of a chart in another look.
pub fn dress(c: &mut Chart, look: Look) {
    let is_pie = matches!(look, Look::Pie | Look::Ring);
    let kind = match look {
        Look::Bars | Look::Lying | Look::Stacked | Look::Whole => Kind::Bars,
        Look::Line => Kind::Line,
        Look::Area => Kind::Area,
        Look::Pie | Look::Ring => Kind::Pie,
        Look::Dots => Kind::Dots,
    };
    for s in &mut c.series {
        (s.kind, s.second, s.smooth, s.line) = (kind, false, false, false);
        s.dots = matches!(kind, Kind::Dots);
    }
    c.lies = look == Look::Lying;
    c.climbs = false;
    c.varies = false;
    c.stack = match look {
        Look::Stacked => Stack::Up,
        Look::Whole => Stack::Whole,
        Look::Area if c.series.len() > 1 => Stack::Up,
        _ => Stack::Beside,
    };
    c.hole = if look == Look::Ring { 0.6 } else { 0. };
    c.legend = c.series.len() > 1 || is_pie;
}

/// Which look a chart has. None if it is one that is not offered here.
pub fn look_of(c: &Chart) -> Option<Look> {
    let first = c.series.first()?;
    if c.series.iter().any(|s| s.kind != first.kind || s.second) {
        return None;
    }
    Some(match (first.kind, c.stack) {
        (Kind::Bars, Stack::Up) if !c.lies => Look::Stacked,
        (Kind::Bars, Stack::Whole) if !c.lies => Look::Whole,
        (Kind::Bars, Stack::Beside) if c.lies => Look::Lying,
        (Kind::Bars, Stack::Beside) => Look::Bars,
        (Kind::Line, Stack::Beside) => Look::Line,
        (Kind::Area, _) => Look::Area,
        (Kind::Pie, _) if c.hole > 0. => Look::Ring,
        (Kind::Pie, _) => Look::Pie,
        (Kind::Dots, _) => Look::Dots,
        _ => return None,
    })
}

/// The looks a chart could have besides, by what is in it.
pub fn looks_for(c: &Chart) -> Vec<Look> {
    let k = c.series.len();
    let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    if c.series.first().is_some_and(|s| matches!(s.kind, Kind::Dots | Kind::Range | Kind::Web)) {
        return vec![];
    }
    let up = c.series.iter().all(|s| s.values.iter().flatten().all(|v| *v >= 0.));
    let mut made = vec![Look::Bars, Look::Lying];
    if k > 1 && up {
        made.extend([Look::Stacked, Look::Whole]);
    }
    made.push(Look::Line);
    if up {
        made.push(Look::Area);
    }
    if k == 1 && up && n <= 24 {
        made.extend([Look::Pie, Look::Ring]);
    }
    made
}

fn title(book: &Book, t: &Table) -> Option<String> {
    let s = book.sheet(t.sheet)?;
    // A name that stands over the table alone
    let top = t.head.unwrap_or(t.rows.0);
    for r in (top.saturating_sub(2)..top).rev() {
        let full: Vec<At> =
            s.rows.get(&r).map(|x| x.cells.iter().filter(|c| !c.1.value.is_empty()).map(|c| At::new(r, c.0)).collect()).unwrap_or_default();
        if let [one] = full[..]
            && let Value::Text(w) = book.see((t.sheet, one))
            && w.chars().count() < 40
        {
            return Some(w.trim().to_owned());
        }
    }
    let usual = s.name.trim_end_matches(|c: char| c.is_ascii_digit()).trim().to_lowercase();
    (!["sheet", "工作表", "工作簿", "表"].contains(&usual.as_str()) && s.name.chars().count() < 24).then(|| s.name.to_string())
}

/// The charts that say something of a table, the most likely first.
pub fn offers(book: &Book, t: &Table) -> Vec<Offer> {
    let (first, last) = t.rows;
    let n = (last - first + 1) as usize;
    let cell = |r: u32, c: u32| (t.sheet, At::new(r, c));
    let name = |c: u32| t.head.map(|r| said(book, cell(r, c))).filter(|n| !n.is_empty()).unwrap_or_else(|| letters(c));
    let labels: Vec<String> = t.label.map(|l| (first..=last).map(|r| said(book, cell(r, l))).collect()).unwrap_or_default();
    let mut different = labels.clone();
    different.sort();
    different.dedup();
    // The same names again and again: what a person wants to see is what they come to.
    let repeats = |c: u32| {
        let mut all: Vec<String> = (first..=last).map(|r| said(book, cell(r, c))).filter(|s| !s.is_empty()).collect();
        let long = all.len();
        all.sort();
        all.dedup();
        (2..=40).contains(&all.len()) && all.len() * 5 < long * 4 && long > 4
    };
    let is_list = !labels.is_empty() && different.len() * 5 < labels.len() * 4
        || n > 40
        || t.words.iter().any(|c| repeats(*c)) && t.words.len() + usize::from(t.days.is_some()) > 1;
    let mut made: Vec<Offer> = vec![];
    if is_list {
        made.extend(summed(book, t, &repeats));
    }
    // Numbers of one kind only: shares and money have no axis in common.
    let is_share = |c: u32| {
        (first..=last)
            .find_map(|r| {
                matches!(book.see(cell(r, c)), Value::Number(_)).then(|| book.style_at(cell(r, c)).format.as_ref().is_some_and(|f| f.contains('%')))
            })
            .unwrap_or(false)
    };
    let most =
        |c: u32| (first..=last).filter_map(|r| if let Value::Number(n) = book.see(cell(r, c)) { Some(n.abs()) } else { None }).fold(0., f64::max);
    let mut groups: Vec<Vec<u32>> = vec![];
    for c in &t.numbers {
        let same = |g: &&mut Vec<u32>| {
            let (a, b) = (most(g[0]), most(*c));
            is_share(g[0]) == is_share(*c) && (a == 0. || b == 0. || a / b < 40. && b / a < 40.)
        };
        match groups.iter_mut().find(same) {
            Some(g) => g.push(*c),
            None => groups.push(vec![*c]),
        }
    }
    if made.len() >= 6 || is_list && !t.is_time {
        made.truncate(6);
        return made;
    }
    let whole = title(book, t);
    let column = |c: u32| place(book, t.sheet, Area { from: At::new(first, c), to: At::new(last, c) });
    let by_columns = |g: &[u32]| {
        let feeds: Vec<Feed> = g
            .iter()
            .take(8)
            .map(|c| Feed {
                labels: t.label.map(column).unwrap_or_default(),
                name: t.head.map(|r| place(book, t.sheet, At::new(r, *c).into())).unwrap_or_default(),
                values: column(*c),
                ..Feed::default()
            })
            .collect();
        let series = g.iter().take(8).map(|c| Series { name: name(*c), ..Series::default() }).collect();
        let title = if g.len() == 1 {
            let own = name(g[0]);
            Some(
                whole
                    .as_ref()
                    .filter(|w| !w.contains(&own) && w.chars().count() + own.chars().count() < 26)
                    .map_or(own.clone(), |w| format!("{w}：{own}")),
            )
        } else {
            whole.clone()
        };
        Graph { chart: Chart { series, title: title.filter(|t| !t.is_empty()), ..Chart::default() }, feeds, ..Graph::default() }
    };
    let by_rows = |g: &[u32]| {
        let across = |r: u32| place(book, t.sheet, Area { from: At::new(r, g[0]), to: At::new(r, g[g.len() - 1]) });
        let rows: Vec<u32> = (first..=last).take(8).collect();
        let feeds = rows
            .iter()
            .map(|r| Feed {
                labels: t.head.map(across).unwrap_or_default(),
                name: t.label.map(|l| place(book, t.sheet, At::new(*r, l).into())).unwrap_or_default(),
                values: across(*r),
                ..Feed::default()
            })
            .collect();
        let series = rows.iter().map(|_| Series::default()).collect();
        Graph { chart: Chart { series, title: whole.clone(), ..Chart::default() }, feeds, ..Graph::default() }
    };
    let mut add = |look: Look, mut graph: Graph, name: &str| {
        let seen = book.seen(t.sheet, &graph).chart;
        graph.chart.series.iter_mut().zip(seen.series).for_each(|(s, now)| (s.name, s.values) = (now.name, now.values));
        dress(&mut graph.chart, look);
        graph.chart.labels = seen.labels;
        // A few numbers are said as well.
        graph.chart.values = graph.chart.series.len() == 1 && n <= 12 && matches!(look, Look::Bars | Look::Lying);
        made.push(Offer { graph, name: name.to_owned(), sums: None });
    };
    let up = |g: &[u32]| g.iter().all(|c| (first..=last).all(|r| !matches!(book.see(cell(r, *c)), Value::Number(n) if *n < 0.)));
    let long = labels.iter().map(|l| l.chars().map(|c| if crate::look::is_wide(c) { 2 } else { 1 }).sum::<usize>()).max().unwrap_or(0);
    let head_is_time = t.numbers.len() > 2 && t.numbers.iter().all(|c| is_time_like(&name(*c)));
    for (i, g) in groups.iter().enumerate() {
        let graph = by_columns(g);
        let k = g.len();
        if i > 0 {
            add(if t.is_time { Look::Line } else { Look::Bars }, graph, &if k == 1 { name(g[0]) } else { String::new() });
            continue;
        }
        let ordered = |a: Vec<(Look, &'static str)>| a;
        let turns = k > 1 && k <= 40 && n <= 8 && (g[g.len() - 1] - g[0]) as usize == k - 1 && t.label.is_some() && t.head.is_some();
        if turns && head_is_time {
            add(Look::Line, by_rows(g), say::a_line());
            add(Look::Bars, by_rows(g), say::beside());
        }
        let all = match (t.is_time, k) {
            (true, 1) if n > 6 => ordered(vec![(Look::Line, say::a_line()), (Look::Bars, say::columns()), (Look::Area, say::an_area())]),
            (true, 1) => ordered(vec![(Look::Bars, say::columns()), (Look::Line, say::a_line()), (Look::Lying, say::lying())]),
            (true, _) => {
                ordered(vec![(Look::Line, say::a_line()), (Look::Bars, say::beside()), (Look::Stacked, say::stacked()), (Look::Whole, say::whole())])
            }
            (_, 1) if n > 8 || long > 10 => ordered(vec![(Look::Lying, say::lying()), (Look::Bars, say::columns()), (Look::Ring, say::shares())]),
            (_, 1) => ordered(vec![(Look::Bars, say::columns()), (Look::Lying, say::lying()), (Look::Ring, say::shares())]),
            _ => {
                ordered(vec![(Look::Bars, say::beside()), (Look::Stacked, say::stacked()), (Look::Lying, say::lying()), (Look::Whole, say::whole())])
            }
        };
        for (look, name) in all {
            let fits = match look {
                Look::Ring | Look::Pie => up(g) && n <= 10,
                Look::Stacked | Look::Whole | Look::Area => up(g) && !is_share(g[0]),
                _ => true,
            };
            if fits {
                add(look, graph.clone(), name);
            }
        }
        if turns && !head_is_time {
            add(if up(g) { Look::Stacked } else { Look::Bars }, by_rows(g), say::other_way());
        }
        // Two things measured of many: whether one goes with the other.
        if k >= 2 && !t.is_time && n > 7 {
            let mut graph = Graph::default();
            graph.feeds.push(Feed { along: column(g[0]), values: column(g[1]), ..Feed::default() });
            graph.chart = Chart { names: (Some(name(g[0])), Some(name(g[1]))), series: vec![Series::default()], title: None, ..Chart::default() };
            add(Look::Dots, graph, say::together());
        }
    }
    made.truncate(6);
    made
}

/// First day of a month, counted in days, and what it is called.
fn month(day: f64, by: i32) -> (f64, i32, u32) {
    let (y, m, _) = iceoff_calc::date(day.floor() as i64);
    let n = y as i32 * 12 + m as i32 - 1 + by;
    let (y, m) = (n.div_euclid(12), n.rem_euclid(12) as u32 + 1);
    (iceoff_calc::serial(i64::from(y), i64::from(m), 1) as f64, y, m)
}

fn summed(book: &Book, t: &Table, repeats: &dyn Fn(u32) -> bool) -> Vec<Offer> {
    let (first, last) = t.rows;
    let cell = |r: u32, c: u32| (t.sheet, At::new(r, c));
    let name = |c: u32| t.head.map(|r| said(book, cell(r, c))).filter(|n| !n.is_empty()).unwrap_or_else(|| letters(c));
    // Of several numbers, the one that is most likely what it is about: money over pieces, and what comes last over what comes first.
    let weigh = |c: &u32| {
        let n = name(*c);
        let money = ["金額", "營收", "業績", "銷售額", "總價", "小計", "費用", "支出", "收入", "amount", "revenue", "sales", "cost"]
            .iter()
            .any(|w| n.to_lowercase().contains(w));
        let unit = ["單價", "price", "折扣", "率"].iter().any(|w| n.contains(w));
        (money, !unit, *c)
    };
    let mut all: Vec<u32> = t.numbers.clone();
    all.sort_by_key(|c| std::cmp::Reverse(weigh(c)));
    let of = all.first().copied();
    let value = |r: u32| of.map_or(1., |c| if let Value::Number(n) = book.see(cell(r, c)) { *n } else { 0. });
    let mut made = vec![];
    let mut add = |by: u32, each: Vec<(String, Option<(f64, f64)>)>, values: Vec<f64>, looks: &[(Look, &str)]| {
        let heads =
            (if each.iter().any(|e| e.1.is_some()) { say::month().to_owned() } else { name(by) }, of.map_or(say::how_many_rows().to_owned(), name));
        let sums = Sums { by, each: each.clone(), heads: heads.clone(), of, rows: t.rows };
        for (look, what) in looks {
            let series = vec![Series { name: heads.1.clone(), values: values.iter().map(|v| Some(*v)).collect(), ..Series::default() }];
            let mut chart =
                Chart { labels: each.iter().map(|e| e.0.clone()).collect(), series, title: Some(say::each(&heads.0, &heads.1)), ..Chart::default() };
            dress(&mut chart, *look);
            chart.values = values.len() <= 12 && matches!(look, Look::Bars | Look::Lying);
            made.push(Offer { graph: Graph { chart, ..Graph::default() }, name: (*what).to_owned(), sums: Some(sums.clone()) });
        }
    };
    let up = (first..=last).all(|r| value(r) >= 0.);
    let words: Vec<u32> = t.words.iter().copied().filter(|c| repeats(*c)).take(2).collect();
    for (i, c) in words.iter().enumerate() {
        let mut each: Vec<(String, f64)> = vec![];
        for r in first..=last {
            let name = said(book, cell(r, *c));
            if name.is_empty() {
                continue;
            }
            match each.iter_mut().find(|e| e.0 == name) {
                Some(e) => e.1 += value(r),
                None => each.push((name, value(r))),
            }
        }
        each.sort_by(|a, b| b.1.total_cmp(&a.1));
        let values = each.iter().map(|e| e.1).collect();
        let lies = each.len() > 6;
        let mut looks = vec![if lies { (Look::Lying, say::lying()) } else { (Look::Bars, say::columns()) }];
        if up && each.len() <= 8 && i == 0 {
            looks.push((Look::Ring, say::shares()));
        }
        add(*c, each.into_iter().map(|e| (e.0, None)).collect(), values, &looks);
    }
    if let Some(c) = t.days {
        let days: Vec<(f64, f64)> =
            (first..=last).filter_map(|r| if let Value::Number(d) = book.see(cell(r, c)) { Some((*d, value(r))) } else { None }).collect();
        let (a, b) = (days.iter().map(|d| d.0).fold(f64::MAX, f64::min), days.iter().map(|d| d.0).fold(f64::MIN, f64::max));
        if days.len() > 4 && b - a > 45. && b - a < 366. * 4. {
            let mut each = vec![];
            let mut values = vec![];
            let years = month(a, 0).1 != month(b, 0).1;
            for i in 0..60 {
                let (from, y, m) = month(a, i);
                if from > b {
                    break;
                }
                let to = month(a, i + 1).0;
                each.push((say::a_month(years.then_some(y), m), Some((from, to))));
                values.push(days.iter().filter(|d| d.0 >= from && d.0 < to).map(|d| d.1).sum());
            }
            let looks: &[(Look, &str)] = if each.len() > 6 {
                &[(Look::Line, say::a_line()), (Look::Bars, say::columns())]
            } else {
                &[(Look::Bars, say::columns()), (Look::Line, say::a_line())]
            };
            add(c, each, values, looks);
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> (Book, Table) {
        let mut b = Book::new("業績");
        for (r, row) in rows.iter().enumerate() {
            row.iter().enumerate().for_each(|(c, t)| b.type_in((0, At::new(r as u32, c as u32)), t));
        }
        let a = Area { from: At::default(), to: At::new(rows.len() as u32 - 1, rows[0].len() as u32 - 1) };
        let t = read(&b, 0, a, true, None).unwrap();
        (b, t)
    }

    #[test]
    fn months_go_along_and_shares_stand_alone() {
        let (b, t) = table(&[
            &["月份", "台北", "台中", "毛利率"],
            &["1月", "320000", "280000", "12%"],
            &["2月", "410000", "300000", "14%"],
            &["3月", "380000", "350000", "13%"],
            &["合計", "=SUM(B2:B4)", "=SUM(C2:C4)", ""],
        ]);
        assert_eq!((t.rows, t.label, t.is_time, &t.numbers[..]), ((1, 3), Some(0), true, &[1, 2, 3][..]));
        let all = offers(&b, &t);
        let first = &all[0].graph;
        assert_eq!(first.chart.series[0].kind, Kind::Line);
        assert_eq!(first.feeds.iter().map(|f| &*f.values[0].text).collect::<Vec<_>>(), ["業績!$B$2:$B$4", "業績!$C$2:$C$4"]);
        assert_eq!(first.chart.labels, ["1月", "2月", "3月"]);
        assert_eq!(all.last().unwrap().graph.chart.series.iter().map(|s| &s.name[..]).collect::<Vec<_>>(), ["毛利率"]);
    }

    #[test]
    fn a_list_of_orders_is_added_up_by_customer_and_month() {
        let rows = [
            ["單號", "日期", "客戶", "金額"],
            ["1001", "2026/1/5", "日出", "100"],
            ["1002", "2026/1/20", "河岸", "300"],
            ["1003", "2026/2/3", "日出", "50"],
            ["1004", "2026/2/9", "河岸", "25"],
            ["1005", "2026/3/1", "日出", "70"],
            ["1006", "2026/4/1", "日出", "5"],
        ];
        let rows: Vec<&[&str]> = rows.iter().map(|r| &r[..]).collect();
        let (b, t) = table(&rows);
        let all = offers(&b, &t);
        let sums: Vec<_> = all.iter().filter_map(|o| Some((o.sums.as_ref()?, &o.graph.chart))).collect();
        let (by, chart) = sums[0];
        assert_eq!((by.by, by.of, chart.title.as_deref()), (2, Some(3), Some(&*say::each("客戶", "金額"))));
        assert_eq!((&chart.labels[..], &chart.series[0].values[..]), (&["河岸".to_owned(), "日出".into()][..], &[Some(325.), Some(225.)][..]));
        let months = sums.iter().find(|s| s.0.each[0].1.is_some()).unwrap();
        assert_eq!(months.1.series[0].values, [Some(400.), Some(75.), Some(70.), Some(5.)]);
    }

    #[test]
    fn a_chart_changes_its_look_and_back() {
        let mut c = Chart { series: vec![Series { values: vec![Some(1.), Some(2.)], ..Series::default() }], ..Chart::default() };
        for look in looks_for(&c) {
            dress(&mut c, look);
            assert_eq!(look_of(&c), Some(look));
        }
    }
}
