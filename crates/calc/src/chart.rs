//! What lies on a sheet over its cells: charts, which look at cells, and pictures.

use std::sync::Arc;

use iceoff_chart::{Chart, Kind};

use crate::book::Book;
use crate::edit::Move;
use crate::format::Format;
use crate::formula::Formula;
use crate::place::{Area, At};
use crate::reckon::{Got, Reckon};
use crate::value::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// For telling it from all others of its sheet.
    pub id: u32,
    /// The how manieth it is in the file, if it came from there.
    pub nth: Option<usize>,
    pub from: Spot,
    pub to: Reach,
    pub what: Sketch,
}

/// A place in a cell, in points of a screen from its corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub at: At,
    pub by: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// It grows with the cells under it.
    Spot(Spot),
    Size(f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sketch {
    Chart(Arc<Graph>),
    Picture(Arc<Vec<u8>>),
    /// What is not known here, with a name for it.
    Other(Arc<str>),
}

/// Cells whose values are drawn: one place, or several one after the other.
pub type Source = Vec<Formula>;

/// Where one series has its things from. What is in the chart itself stands for what cannot be found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub name: Source,
    pub labels: Source,
    pub values: Source,
    pub along: Source,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub chart: Chart,
    pub title: Source,
    pub feeds: Vec<Feed>,
    /// Rows that are not to be seen are drawn too.
    pub hidden_too: bool,
    /// How the numbers beside the axis are written, if not as in the cells.
    pub format: Option<Arc<str>>,
}

/// A chart with the values the cells have now.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub chart: Chart,
    pub format: Option<Arc<Format>>,
    /// The same as a pattern.
    pub code: Option<Arc<str>>,
}

/// More would not be seen, and would take long.
const MOST: usize = 20_000;

impl Graph {
    /// Whether it is another chart than this one, not only one whose cells are elsewhere now.
    pub fn is_made_anew(&self, was: &Graph) -> bool {
        let long = |g: &Graph| g.feeds.iter().map(|f| [&f.name, &f.labels, &f.values, &f.along].map(Vec::len)).collect::<Vec<_>>();
        self.chart != was.chart || self.format != was.format || self.title.len() != was.title.len() || long(self) != long(was)
    }

    fn sources(&mut self) -> impl Iterator<Item = &mut Formula> {
        let feeds = self.feeds.iter_mut().flat_map(|f| [&mut f.name, &mut f.labels, &mut f.values, &mut f.along]);
        feeds.chain([&mut self.title]).flatten()
    }

    pub(crate) fn with(&mut self, other: impl Fn(&Formula) -> Option<Formula>) {
        for f in self.sources() {
            if let Some(new) = other(f) {
                *f = new;
            }
        }
    }

    pub(crate) fn is_other_by(&self, other: &impl Fn(&Formula) -> Option<Formula>) -> bool {
        self.feeds.iter().flat_map(|f| [&f.name, &f.labels, &f.values, &f.along]).chain([&self.title]).flatten().any(|f| other(f).is_some())
    }
}

impl Move {
    fn spot(&self, s: Spot) -> Spot {
        let (n, by) = if self.rows { (s.at.row, s.by.1) } else { (s.at.column, s.by.0) };
        let (n, by) = self.one(n).map_or((self.at, 0.), |n| (n, by));
        if self.rows { Spot { at: At::new(n, s.at.column), by: (s.by.0, by) } } else { Spot { at: At::new(s.at.row, n), by: (by, s.by.1) } }
    }

    /// Where something is after rows or columns have come or gone.
    pub fn drawing(&self, d: &mut Drawing) {
        d.from = self.spot(d.from);
        if let Reach::Spot(s) = &mut d.to {
            *s = self.spot(*s);
        }
    }
}

/// A value and how it is written.
type Item = (Value, u32);

impl Book {
    /// The cells of a source that are drawn. Each is a group of them, for a group may have several names.
    fn items(&self, sheet: u32, source: &Source, hidden_too: bool) -> Option<Vec<Vec<Item>>> {
        let mut made: Vec<Vec<Item>> = vec![];
        for f in source {
            match Reckon::new(self, (sheet, At::default()), false).got(&f.expr) {
                Got::Place(on, a) => {
                    let s = self.sheet(on)?;
                    let last = s.used().map_or(a.from, |u| u.to);
                    let to = At::new(
                        a.to.row.min(last.row.max(a.from.row).max(a.from.row + 999)),
                        a.to.column.min(last.column.max(a.from.column).max(a.from.column + 999)),
                    );
                    let a = Area { from: a.from, to };
                    let rows = || (a.from.row..=a.to.row).filter(|r| hidden_too || !s.rows.get(r).is_some_and(|r| r.hidden || r.filtered));
                    let columns = || (a.from.column..=a.to.column).filter(|c| hidden_too || !s.column(*c).is_some_and(|c| c.hidden));
                    let item = |r: u32, c: u32| {
                        let at = At::new(r, c);
                        (self.see((on, at)).clone(), s.style_at(at))
                    };
                    if a.rows() >= a.columns() {
                        made.extend(rows().take(MOST).map(|r| columns().map(|c| item(r, c)).collect()));
                    } else {
                        made.extend(columns().take(MOST).map(|c| rows().map(|r| item(r, c)).collect()));
                    }
                }
                Got::One(Value::Fault(_)) | Got::Doing(_) => return None,
                Got::One(v) => made.push(vec![(v, 0)]),
                Got::Many(g) => made.extend(g.values.iter().take(MOST).map(|v| vec![(v.clone(), 0)])),
            }
        }
        (!source.is_empty()).then_some(made)
    }

    fn format_of(&self, style: u32) -> Option<Format> {
        self.style_of(style).format.as_ref().map(|f| Format::read(f))
    }

    fn said(&self, item: &Item) -> String {
        match &item.0 {
            Value::Empty => String::new(),
            Value::Text(t) => t.to_string(),
            v => self.format_of(item.1).unwrap_or_default().show(v, 11).text.trim().to_owned(),
        }
    }

    fn words(&self, sheet: u32, source: &Source, hidden_too: bool) -> Option<String> {
        let all = self.items(sheet, source, hidden_too)?;
        let all: Vec<String> = all.iter().flatten().map(|i| self.said(i)).filter(|s| !s.is_empty()).collect();
        Some(all.join(" "))
    }

    /// The chart as it is with what is in the cells now.
    pub fn seen(&self, sheet: u32, g: &Graph) -> Seen {
        let mut c = g.chart.clone();
        if let Some(t) = self.words(sheet, &g.title, true) {
            c.title = Some(t);
        }
        let mut code = g.format.clone();
        let mut format = g.format.as_ref().filter(|f| ***f != *"General").map(|f| Format::read(f));
        for (i, (s, f)) in c.series.iter_mut().zip(&g.feeds).enumerate() {
            // A name is a name also where its row is hidden.
            if let Some(name) = self.words(sheet, &f.name, true) {
                s.name = name;
            }
            let number = |i: &Vec<Item>| i.first().and_then(|i| if let Value::Number(n) = i.0 { Some(n) } else { None });
            if let Some(all) = self.items(sheet, &f.values, g.hidden_too) {
                s.values = all.iter().map(number).collect();
                if format.is_none() && !s.second {
                    let first = all.iter().flatten().find(|i| matches!(i.0, Value::Number(_)));
                    code = first.and_then(|i| self.style_of(i.1).format.clone());
                    format = first.and_then(|i| self.format_of(i.1)).filter(|f| !f.is_general());
                }
            }
            if s.kind == Kind::Dots {
                if let Some(all) = self.items(sheet, &f.along, g.hidden_too) {
                    s.along = all.iter().map(number).collect();
                }
                // Words along the way are counted.
                if s.along.iter().all(Option::is_none) {
                    s.along = (1..=s.values.len()).map(|n| Some(n as f64)).collect();
                }
            }
            if (i == 0 || c.labels.is_empty())
                && let Some(all) = self.items(sheet, &f.labels, g.hidden_too)
            {
                c.labels = self.labels(&all);
            }
        }
        let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
        if c.labels.is_empty() {
            c.labels = (1..=n).map(|n| n.to_string()).collect();
        }
        c.labels.truncate(n.max(1));
        Seen { chart: c, code, format: format.map(Arc::new) }
    }

    /// Of names in two columns the first is often said once for several.
    fn labels(&self, all: &[Vec<Item>]) -> Vec<String> {
        let mut made = vec![];
        for group in all {
            let parts: Vec<String> = group.iter().map(|i| self.said(i)).filter(|s| !s.is_empty()).collect();
            made.push(parts.join(" "));
        }
        made
    }
}
