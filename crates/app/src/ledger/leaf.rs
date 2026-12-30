//! A sheet on paper. It is turned, made smaller and cut so that it can be read, and a person has nothing to set: the headings are on every
//! page, no page ends inside a chart, and none begins with a single row that was left over.

use gpui::{Bounds, FontWeight, Pixels, Point, Window, point, px, size};
use iceoff_calc::{Area, At, Drawing, Sheet, Sketch, Stroke, Value};
use iceoff_pdf::{self as pdf, Kind};

use super::cells::Cells;
use super::paint::{PAD, Site, paint_pane};
use super::plan::Plan;
use crate::canvas::Canvas;
use crate::leaves::{Draft, Leaves, Making};
use crate::look::{Leaf as Paper, Light};
use crate::set::{At as Place, small};

/// The points of print in one step of a sheet.
const POINT: f64 = 0.75;
/// From the paper's edge to the cells, in points: at the sides, above, and below, where it says which page it is.
const SIDE: f64 = 40.;
const TOP: f64 = 42.;
const FOOT: f64 = 50.;
/// Smaller than this, letters are no longer read with ease, and columns go to another page instead.
const LEAST: f64 = 0.55;
/// Between two runs of columns on one page.
const BETWEEN: f64 = 20.;

type Span = (u32, u32);

/// A sheet, or a part of one, cut into pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub scale: f64,
    pub lies: bool,
    /// Rows that are on every page, and columns.
    pub head: Option<Span>,
    pub side: Option<Span>,
    pub rows: Vec<Span>,
    pub columns: Vec<Span>,
    /// How many runs of columns are on one page, one under the other.
    pub under: usize,
}

/// What has to be known of a sheet for that.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub area: Area,
    pub head: Option<Span>,
    pub side: Option<Span>,
    /// Rows that hang together, and columns, as those under a chart.
    pub rows: Vec<Span>,
    pub columns: Vec<Span>,
}

/// Cuts a run of rows or columns. `edge` says where each begins.
fn cut((first, last): Span, room: f64, head: Option<Span>, whole: &[Span], edge: &dyn Fn(u32) -> f64) -> Vec<Span> {
    let long = |a: u32, b: u32| edge(b + 1) - edge(a);
    let head_long = head.map_or(0., |h| long(h.0, h.1));
    let mut made: Vec<Span> = vec![];
    let mut at = first;
    while at <= last {
        let room = room - if head.is_some_and(|h| at > h.1) { head_long } else { 0. };
        // The first that no longer fits begins the next page.
        let (mut low, mut high) = (at, last + 1);
        while low < high {
            let middle = low.midpoint(high);
            if edge(middle + 1) - edge(at) <= room + 0.01 { low = middle + 1 } else { high = middle }
        }
        let mut next = low.max(at + 1);
        if next <= last {
            while let Some(w) = whole.iter().find(|w| w.0 > at && w.0 < next && next <= w.1 && long(w.0, w.1) <= room) {
                next = w.0;
            }
            // Nobody wants a page for one row.
            let left = (next..=last).filter(|r| long(*r, *r) > 0.).count();
            if left == 1 && next > at + 6 {
                next -= 2;
            }
        }
        made.push((at, next - 1));
        at = next;
    }
    made.retain(|(a, b)| long(*a, *b) > 0. || made_empty(*a, first));
    made
}

/// A sheet with nothing in sight still has one page.
fn made_empty(at: u32, first: u32) -> bool {
    at == first
}

/// How large a page is, and how much of it is for cells, in points.
fn paper(lies: bool) -> ((f64, f64), (f64, f64)) {
    let (w, h) = Paper::here().size;
    let (w, h) = if lies { (f64::from(h), f64::from(w)) } else { (f64::from(w), f64::from(h)) };
    ((w, h), (w - 2. * SIDE, h - TOP - FOOT))
}

pub fn arrange(p: &Plan, f: &Facts) -> Cut {
    let a = f.area;
    let wide = (p.left(a.to.column + 1) - p.left(a.from.column)) * POINT;
    let (stands, lying) = (paper(false).1.0 / wide, paper(true).1.0 / wide);
    // As large as on the screen, if it can be. Upright as long as that is easy to read, and on its long side before anything is cut.
    let (mut scale, lies, fits) = match () {
        () if stands >= 0.72 => (stands.min(1.), false, true),
        () if lying >= LEAST => (lying.min(1.), true, true),
        () => (0.75, true, false),
    };
    let room = paper(lies).1;
    // What hangs together is made to fit a page of its own, as long as it can be read then.
    let most = |spans: &[Span], edge: &dyn Fn(u32) -> f64| spans.iter().map(|s| edge(s.1 + 1) - edge(s.0)).fold(0., f64::max) * POINT;
    let head_high = f.head.map_or(0., |h| p.top(h.1 + 1) - p.top(h.0));
    for need in [most(&f.rows, &|r| p.top(r)) + head_high * POINT, 0.] {
        if need * scale > room.1 && room.1 / need >= LEAST {
            scale = room.1 / need;
            break;
        }
    }
    let need = most(&f.columns, &|c| p.left(c));
    if !fits && need * scale > room.0 {
        scale = (room.0 / need).max(LEAST).min(scale);
    }
    let rows = |scale: f64| cut((a.from.row, a.to.row), room.1 / POINT / scale, f.head, &f.rows, &|r| p.top(r));
    let mut made = rows(scale);
    // A little smaller, if that saves a page that would be nearly empty.
    if (2..=4).contains(&made.len()) {
        let less = (1..=6).map(|i| scale * (1. - 0.03 * f64::from(i))).take_while(|s| *s >= LEAST.max(0.6)).find(|s| rows(*s).len() < made.len());
        if let Some(less) = less {
            (scale, made) = (less, rows(less));
        }
    }
    let side = f.side.filter(|s| !fits && (p.left(s.1 + 1) - p.left(s.0)) * POINT * scale < room.0 * 0.4);
    let runs = |share: f64| cut((a.from.column, a.to.column), share * room.0 / POINT / scale, side, &f.columns, &|c| p.left(c));
    let columns = if fits {
        vec![(a.from.column, a.to.column)]
    } else {
        // All about as wide as each other, rather than a few columns that are left over.
        let least = runs(1.).len();
        (0..50).map(|i| 0.5 + 0.01 * f64::from(i)).map(runs).find(|r| r.len() == least).unwrap_or_else(|| runs(1.))
    };
    // Those are as large as they can be then.
    let widest = columns.iter().map(|c| p.left(c.1 + 1) - p.left(c.0) + side.filter(|s| c.0 > s.1).map_or(0., |s| p.left(s.1 + 1) - p.left(s.0)));
    let larger = (room.0 / POINT / widest.fold(1., f64::max)).min(1.);
    if !fits && larger > scale && made.len() == 1 && rows(larger).len() == 1 {
        scale = larger;
    }
    // What goes on to the right goes on below, where there is room for it.
    let high = (p.top(a.to.row + 1) - p.top(a.from.row)) * POINT * scale;
    let under = if columns.len() > 1 && made.len() == 1 { (((room.1 + BETWEEN) / (high + BETWEEN)) as usize).clamp(1, columns.len()) } else { 1 };
    Cut { columns, head: f.head, lies, rows: made, scale, side, under }
}

/// One page of a print.
#[derive(Clone, Debug)]
pub struct Leaf {
    pub sheet: u32,
    pub rows: Span,
    /// Runs of columns, one under the other.
    pub columns: Vec<Span>,
    /// Which part of the print it is of.
    pub part: usize,
}

/// One area of one sheet.
#[derive(Clone, Debug)]
pub struct Part {
    pub sheet: u32,
    pub name: String,
    pub area: Area,
    pub cut: Cut,
    /// So many cells that only the rows are told apart in the file, which would be several times as large.
    is_long: bool,
    /// Tables, which have lines between their rows.
    lined: Vec<Area>,
}

impl Part {
    fn columns(&self) -> usize {
        if self.is_long { 1 } else { self.area.columns() as usize }
    }
}

/// All pages of a print, arranged, though not painted.
#[derive(Clone, Debug, Default)]
pub struct Print {
    pub parts: Vec<Part>,
    pub leaves: Vec<Leaf>,
}

fn spans(a: Area) -> (Span, Span) {
    ((a.from.row, a.to.row), (a.from.column, a.to.column))
}

/// How many cells of a row have something in them, up to a few.
fn full(s: &Sheet, row: u32, a: Area) -> usize {
    s.rows.get(&row).map_or(0, |r| r.cells.iter().filter(|c| c.0 >= a.from.column && c.0 <= a.to.column && !c.1.value.is_empty()).take(9).count())
}

impl Cells {
    /// The tables on a sheet, without the names over them and the notes under them.
    fn lined(&self, area: Area) -> Vec<Area> {
        let s = self.s();
        let mut all: Vec<Area> = vec![];
        if s.no_lines {
            return all;
        }
        for (r, row) in s.rows.range(area.from.row..=area.to.row) {
            for (c, cell) in &row.cells {
                let at = At::new(*r, *c);
                if cell.value.is_empty() || all.iter().any(|a| a.has(at)) || all.len() > 200 {
                    continue;
                }
                all.push(s.block(at));
            }
        }
        all.into_iter()
            .filter_map(|mut b| {
                b.from.row = s.heading_row(b).unwrap_or(b.from.row);
                while b.from.row < b.to.row && full(s, b.from.row, b) < 2 {
                    b.from.row += 1;
                }
                while b.from.row < b.to.row && full(s, b.to.row, b) < 2 {
                    b.to.row -= 1;
                }
                // Whoever has drawn lines has said which there are to be.
                let at = |r: u32| (b.from.column..=b.to.column).filter(move |c| self.has_edge(At::new(r, *c))).count();
                let own = (at(b.from.row) + at(b.from.row + 1)) * 2 > b.columns() as usize;
                (b.columns() > 1 && b.rows() > 1 && !own).then_some(b)
            })
            .collect()
    }

    fn has_edge(&self, at: At) -> bool {
        self.book.style_of(self.s().style_at(at)).edges.iter().any(|e| e.stroke != Stroke::None)
    }

    /// Everything on a sheet that can be seen: what is in cells, what a person has drawn around them, and what lies over them.
    fn on_paper(&self, window: &Window) -> Option<Area> {
        let (s, p) = (self.s(), self.plan());
        let mut all = s.used();
        for (r, row) in &s.rows {
            for (c, cell) in &row.cells {
                let style = self.book.style_of(cell.style);
                if style.fill.is_some() || style.edges.iter().any(|e| e.stroke != Stroke::None) {
                    let at = Area::from(At::new(*r, *c));
                    all = Some(all.map_or(at, |a| a.with(&at)));
                }
            }
        }
        for d in &s.drawings {
            if let Some(a) = self.under(d, &p) {
                all = Some(all.map_or(a, |x| x.with(&a)));
            }
        }
        let mut all = all?;
        all = self.whole(all);
        // Words may reach further than their own cell.
        let mut reach = p.left(all.to.column + 1);
        for (r, row) in &s.rows {
            let Some((c, cell)) = row.cells.iter().rev().find(|c| !c.1.value.is_empty()) else { continue };
            let (Value::Text(t), at) = (&cell.value, At::new(*r, *c)) else { continue };
            let style = self.book.style_of(cell.style);
            let about: f32 = t.chars().map(|c| if c.is_ascii() { 0.7 } else { 1.1 }).sum::<f32>() * self.em(style);
            if style.wraps || p.high(*r) == 0. || p.left(*c) + f64::from(about) < reach || s.merge_at(at).is_some() {
                continue;
            }
            if let Some(d) = self.lay(at, window) {
                reach = reach.max(p.left(*c) + f64::from(d.long + PAD));
            }
        }
        all.to.column = all.to.column.max(p.column_at(reach - 1.));
        Some(all)
    }

    /// The cells under a chart or picture.
    fn under(&self, d: &Drawing, p: &Plan) -> Option<Area> {
        if matches!(d.what, Sketch::Other(_)) {
            return None;
        }
        let [x, y, w, h] = super::figure::rect(&self.book, self.sheet, p, d);
        (w >= 2. && h >= 2.).then(|| Area { from: p.at(x, y), to: p.at(x + w - 1., y + h - 1.) })
    }

    /// Which cells the file itself says are to be printed, or to be on every page.
    fn told(&self, name: &str) -> Vec<Area> {
        let one = self.book.names().iter().find(|n| n.sheet == Some(self.sheet) && n.name.eq_ignore_ascii_case(name));
        one.map(|n| n.formula.places.iter().map(|p| p.1.area).collect()).unwrap_or_default()
    }

    /// Cuts the sheet that is shown into pages.
    fn cut(&self, only: Option<Area>, window: &Window) -> Vec<Part> {
        let (s, p) = (self.s(), self.plan());
        let mut areas = only.map_or_else(|| self.told("_xlnm.Print_Area"), |a| vec![a]);
        if let Some(seen) = self.on_paper(window) {
            areas = areas.iter().filter_map(|a| a.within(&seen)).collect();
            if areas.is_empty() {
                areas.push(seen);
            }
        } else {
            return vec![];
        }
        let titles = self.told("_xlnm.Print_Titles");
        let lined = self.lined(areas[0]);
        let over: Vec<Area> = s.drawings.iter().filter_map(|d| self.under(d, &p)).collect();
        areas
            .into_iter()
            .map(|area| {
                let within = |x: Span, y: Span| Some((x.0.max(y.0), x.1.min(y.1))).filter(|s| s.0 <= s.1);
                let (rows, columns) = spans(area);
                // What stays in sight on the screen stays on paper, or else the headings of the only long table.
                let long = lined.iter().filter(|b| b.rows() > 12 && area.has(b.from)).collect::<Vec<_>>();
                let of_table = || match long[..] {
                    [b] => s.heading_row(*b).filter(|r| *r == b.from.row).map(|r| (r, r)),
                    _ => None,
                };
                let head = titles.iter().find(|t| t.rows() < 100).map(|t| spans(*t).0);
                let head = head.or((s.frozen.0 > 0).then(|| (0, s.frozen.0 - 1))).or_else(of_table).and_then(|h| within(h, rows));
                let head = head.filter(|h| (p.top(h.1 + 1) - p.top(h.0)) * POINT < 200.);
                let side = titles.iter().find(|t| t.columns() < 100).map(|t| spans(*t).1);
                let side = side.or((s.frozen.1 > 0).then(|| (0, s.frozen.1 - 1))).or((columns.0 < columns.1).then_some((columns.0, columns.0)));
                let mut f = Facts { area, columns: vec![], head, rows: vec![], side: side.and_then(|c| within(c, columns)) };
                for a in over.iter().chain(&s.merged).filter(|a| a.meets(&area)) {
                    f.rows.push((a.from.row, a.to.row));
                    f.columns.push((a.from.column, a.to.column));
                }
                // Headings are not left alone at the foot of a page.
                f.rows.extend(lined.iter().map(|b| (b.from.row, (b.from.row + 2).min(b.to.row))));
                Part {
                    area,
                    is_long: area.rows() as usize * area.columns() as usize > 20_000,
                    cut: arrange(&p, &f),
                    lined: lined.clone(),
                    name: s.name.to_string(),
                    sheet: self.sheet,
                }
            })
            .collect()
    }

    /// Arranges some sheets on pages.
    pub fn arrange(&mut self, sheets: &[u32], only: Option<Area>, window: &Window) -> Print {
        let mut made = Print::default();
        for sheet in sheets {
            self.turn(*sheet);
            for part in self.cut(only, window) {
                let n = made.parts.len();
                for columns in part.cut.columns.chunks(part.cut.under) {
                    for rows in &part.cut.rows {
                        made.leaves.push(Leaf { columns: columns.to_vec(), part: n, rows: *rows, sheet: *sheet });
                    }
                }
                made.parts.push(part);
            }
        }
        made
    }

    /// Another sheet, for one who only looks.
    pub fn turn(&mut self, sheet: u32) {
        if self.sheet != sheet {
            self.sheet = sheet;
            self.drawn.borrow_mut().clear();
        }
    }

    /// Paints one page, with the paper's corner at `origin` and its points so large.
    pub fn paint_leaf(&self, part: &Part, leaf: &Leaf, origin: Point<Pixels>, point_: f32, canvas: &mut dyn Canvas) {
        let one = self.plan().area(Area { from: At::new(leaf.rows.0, 0), to: At::new(leaf.rows.1, 0) }).3 * part.cut.scale * POINT + BETWEEN;
        for (i, columns) in leaf.columns.iter().enumerate() {
            let down = (one * i as f64) as f32 * point_;
            self.paint_run(part, leaf.rows, *columns, origin + point(px(0.), px(down)), point_, canvas);
        }
    }

    fn paint_run(&self, part: &Part, rows: Span, columns: Span, origin: Point<Pixels>, point_: f32, canvas: &mut dyn Canvas) {
        let p = self.plan();
        let zoom = (part.cut.scale * POINT) as f32 * point_;
        let own = |s: Option<Span>, now: Span| s.filter(|s| now.0 > s.1);
        let (head, side) = (own(part.cut.head, rows), own(part.cut.side, columns));
        let high = |s: Span| p.top(s.1 + 1) - p.top(s.0);
        let wide = |s: Span| p.left(s.1 + 1) - p.left(s.0);
        let (x0, y0) = (SIDE as f32 * point_, TOP as f32 * point_);
        let (x1, y1) = (x0 + side.map_or(0., wide) as f32 * zoom, y0 + head.map_or(0., high) as f32 * zoom);
        let mut panes = vec![(rows, columns, (x1, y1), false)];
        if let Some(h) = head {
            panes.push((h, columns, (x1, y0), true));
        }
        if let Some(c) = side {
            panes.push((rows, c, (x0, y1), true));
        }
        if let (Some(h), Some(c)) = (head, side) {
            panes.push((h, c, (x0, y0), true));
        }
        let of = part.area;
        let wide_of = part.columns();
        let light = Light::paper();
        for (rows, across, (x, y), is_again) in panes {
            let area = Area { from: At::new(rows.0, across.0), to: At::new(rows.1, across.1) };
            let from = (p.left(across.0), p.top(rows.0));
            let spot = |a: Area| {
                let (l, t, w, h) = p.area(a);
                let at = origin + point(px(x + (l - from.0) as f32 * zoom), px(y + (t - from.1) as f32 * zoom));
                Bounds::new(at, size(px(w as f32 * zoom), px(h as f32 * zoom)))
            };
            let slot =
                |at: At| (at.row.saturating_sub(of.from.row)) as usize * wide_of + (at.column.saturating_sub(of.from.column)) as usize % wide_of;
            let clip = spot(area);
            canvas.apart(is_again);
            let site = Site { light, lined: Some(&part.lined), slot: &slot, spot: &spot, zoom };
            paint_pane(self, area, clip, &site, canvas);
            if is_again {
                continue;
            }
            for d in self.s().drawings.iter().filter(|d| self.under(d, &p).is_some_and(|a| a.meets(&area))) {
                let [l, t, w, h] = super::figure::rect(&self.book, self.sheet, &p, d);
                let at = origin + point(px(x + (l - from.0) as f32 * zoom), px(y + (t - from.1) as f32 * zoom));
                let b = Bounds::new(at, size(px(w as f32 * zoom), px(h as f32 * zoom)));
                self.paint_figure(d, b, (w as f32, h as f32), zoom, &light, clip, canvas);
            }
        }
    }

    /// What it says at the foot: what this is of, and which page. On one page alone there is nothing to say.
    fn paint_foot(all: &Print, n: usize, title: &str, origin: Point<Pixels>, point_: f32, canvas: &mut dyn Canvas) {
        let count = all.leaves.len();
        if count < 2 {
            return;
        }
        let part = &all.parts[all.leaves[n].part];
        let ((w, h), _) = paper(part.cut.lies);
        let light = Light::paper();
        let name = if title.trim() == part.name.trim() || title.is_empty() { part.name.clone() } else { format!("{title}　{}", part.name) };
        let set = |t: &str, window: &Window| small(t, 8.5, FontWeight::NORMAL, window);
        let number = set(&format!("{} / {count}", n + 1), canvas.window());
        let y = (h - FOOT + 20.) as f32;
        let at = Place { origin, zoom: point_ };
        number.paint(at.to((w - SIDE) as f32 - number.end_of(0), y), light.soft, &light, canvas);
        let mut name = name;
        let mut words = set(&name, canvas.window());
        while words.end_of(0) > (w * 0.6) as f32 && name.pop().is_some() {
            words = set(&format!("{name}…"), canvas.window());
        }
        words.paint(at.to(SIDE as f32, y), light.soft, &light, canvas);
    }

    /// One page as it will be, to be looked at.
    pub fn look_at(&mut self, all: &Print, n: usize, title: &str, b: Bounds<Pixels>, window: &mut Window) {
        let Some(leaf) = all.leaves.get(n) else { return };
        self.turn(leaf.sheet);
        let part = &all.parts[leaf.part];
        let point_ = f32::from(b.size.width) / paper(part.cut.lies).0.0 as f32;
        window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |window| {
            self.paint_leaf(part, leaf, b.origin, point_, window);
            Self::paint_foot(all, n, title, b.origin, point_, window);
        });
    }
}

impl Print {
    /// How large a page is, in points.
    pub fn size(&self, n: usize) -> (f32, f32) {
        let lies = self.leaves.get(n).is_some_and(|l| self.parts[l.part].cut.lies);
        let ((w, h), _) = paper(lies);
        (w as f32, h as f32)
    }
}

/// The marks of a page have steps of half a point, so that the finest line is as fine as that.
const STEP: f32 = 0.5;

/// Pages that are being painted for a file or a printer, some at a time, so that the window goes on.
pub struct Work {
    all: Print,
    title: String,
    done: usize,
    making: Making,
}

impl Work {
    pub fn new(all: Print, title: String, id: String, cells: &Cells) -> Self {
        let mut making = Making::default();
        let words = all.parts.iter().filter_map(|p| cells.book.sheet(p.sheet)).flat_map(|s| s.rows.values().take(400)).flat_map(|r| &r.cells);
        let words = words.filter_map(|c| if let Value::Text(t) = &c.1.value { Some(&**t) } else { None });
        making.made = pdf::Pages {
            blocks: all.parts.iter().map(|p| Kind::Table { columns: p.columns(), head: true }).collect(),
            id,
            language: crate::leaves::language(words),
            pages: all.leaves.iter().map(|l| pdf::Page { lies: all.parts[l.part].cut.lies, ..pdf::Page::default() }).collect(),
            size: Paper::here().size,
            step: STEP,
            title: title.clone(),
            ..pdf::Pages::default()
        };
        if all.parts.len() > 1 {
            for (k, p) in all.parts.iter().enumerate() {
                let page = all.leaves.iter().position(|l| l.part == k).unwrap_or(0);
                making.made.chapters.push(pdf::Chapter { depth: 1, name: p.name.clone(), page, y: 0. });
            }
        }
        Self { all, done: 0, making, title }
    }

    /// Goes on for a moment. Says how many pages there are and how many are done.
    pub fn go_on(&mut self, cells: &mut Cells, window: &Window) -> (usize, usize) {
        let from = std::time::Instant::now();
        let count = self.all.leaves.len();
        while self.done < count && from.elapsed().as_millis() < 40 {
            let leaf = &self.all.leaves[self.done];
            let part = &self.all.parts[leaf.part];
            cells.turn(leaf.sheet);
            let mut to = Leaves::new(&mut self.making, window);
            (to.fixed, to.block) = (Some((self.done, 0.)), leaf.part);
            cells.paint_leaf(part, leaf, Point::default(), 1. / STEP, &mut to);
            to.is_number = true;
            Cells::paint_foot(&self.all, self.done, &self.title, Point::default(), 1. / STEP, &mut to);
            self.done += 1;
        }
        (self.done, count)
    }

    pub fn done(self) -> Draft {
        self.making.done()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_calc::Book;

    fn plan() -> Plan {
        // Rows 20 high, columns 64 wide.
        let mut b = Book::new("a");
        b.sheet_mut(0).unwrap().row_height = Some(15.);
        Plan::of(b.sheet(0).unwrap(), 7.)
    }

    fn facts(rows: u32, columns: u32) -> Facts {
        Facts { area: Area { from: At::new(0, 0), to: At::new(rows - 1, columns - 1) }, ..Facts::default() }
    }

    /// Every row is on one page, and on no other.
    fn all_there(c: &Cut, rows: u32) {
        assert_eq!((c.rows[0].0, c.rows[c.rows.len() - 1].1), (0, rows - 1));
        assert!(c.rows.windows(2).all(|w| w[0].1 + 1 == w[1].0), "{:?}", c.rows);
    }

    #[test]
    fn a_small_table_stays_as_it_is() {
        let c = arrange(&plan(), &facts(20, 5));
        assert_eq!((c.scale, c.lies, c.rows.len(), c.columns.len()), (1., false, 1, 1));
    }

    #[test]
    fn a_wide_table_is_turned_and_a_wider_one_goes_on() {
        let c = arrange(&plan(), &facts(20, 17));
        assert!(c.lies && c.scale >= LEAST && c.columns.len() == 1, "{c:?}");
        let c = arrange(&plan(), &Facts { side: Some((0, 0)), ..facts(10, 40) });
        assert!(c.columns.len() > 1 && c.under > 1, "{c:?}");
        let wide: Vec<u32> = c.columns.iter().map(|c| c.1 - c.0 + 1).collect();
        assert!(wide.iter().max().unwrap() - wide.iter().min().unwrap() < 6, "{wide:?}");
        assert_eq!(wide.iter().sum::<u32>(), 40);
    }

    #[test]
    fn pages_end_where_nothing_is_cut() {
        let mut f = Facts { head: Some((0, 0)), ..facts(300, 5) };
        let c = arrange(&plan(), &f);
        all_there(&c, 300);
        let first = c.rows[0].1;
        // A chart over the end of the first page goes to the next one.
        f.rows.push((first - 3, first + 8));
        let c = arrange(&plan(), &f);
        all_there(&c, 300);
        assert_eq!(c.rows[1].0, first - 3);
        // One that is higher than a page is made to fit, or cut if it cannot be.
        f.rows = vec![(10, 80)];
        let c = arrange(&plan(), &f);
        all_there(&c, 300);
        assert!(c.rows.iter().any(|r| r.0 <= 10 && r.1 >= 80), "{c:?}");
    }

    #[test]
    fn a_page_is_saved_and_none_has_a_single_row() {
        for n in 30..400 {
            let c = arrange(&plan(), &Facts { head: Some((0, 0)), ..facts(n, 5) });
            all_there(&c, n);
            let (a, b) = c.rows[c.rows.len() - 1];
            assert!(c.rows.len() == 1 || b > a, "{n}: {c:?}");
        }
    }
}
