//! Charts and pictures, from where a file keeps them.

use iceoff_calc::{At, Drawing, Feed, Graph, Ink, Reach, Sketch, Source, Spot};
use iceoff_chart::{Colour, Kind, Series, Stack};
use iceoff_office::package::Package;
use iceoff_office::{child, said};
use roxmltree::{Document, Node};

use crate::looks::{Colours, OFFICE_ACCENTS, tinted};
use crate::names::from_file;
use crate::shift::split;

/// So many of a file's units are one point of a screen.
pub const EMU: f32 = 9525.;

fn name<'a>(n: Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

fn elements<'a, 'b>(n: Node<'a, 'b>) -> impl Iterator<Item = Node<'a, 'b>> {
    n.children().filter(Node::is_element)
}

fn number(n: Node) -> Option<f64> {
    n.text()?.trim().parse().ok()
}

/// `<c:barDir val="col"/>`
fn val<'a>(n: Node<'a, '_>, what: &str) -> Option<&'a str> {
    child(n, what).and_then(|c| said(c, "val"))
}

/// Many of them are on if they are there and say nothing.
fn is_on(n: Node, what: &str) -> Option<bool> {
    child(n, what).map(|c| said(c, "val").is_none_or(|v| v != "0" && v != "false"))
}

/// All that lies on a sheet, in the order of the file.
pub fn read(package: &Package, part: &str, colours: &Colours) -> Vec<Drawing> {
    let Some(xml) = package.text(part) else { return vec![] };
    let Ok(d) = Document::parse(&xml) else { return vec![] };
    let relations = package.relations(part);
    let spot = |n: Node| {
        let of = |what: &str| child(n, what).and_then(number).unwrap_or(0.);
        Spot {
            at: At::new(of("row").clamp(0., 1_048_575.) as u32, of("col").clamp(0., 16_383.) as u32),
            by: (of("colOff") as f32 / EMU, of("rowOff") as f32 / EMU),
        }
    };
    let mut made = vec![];
    for (nth, n) in anchors(d.root_element()).into_iter().enumerate() {
        let Some(from) = child(n, "from").map(spot) else { continue };
        let to = match (child(n, "to"), child(n, "ext")) {
            (Some(to), _) => Reach::Spot(spot(to)),
            (_, Some(e)) => {
                let of = |what: &str| said(e, what).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.) / EMU;
                Reach::Size(of("cx"), of("cy"))
            }
            _ => continue,
        };
        let link = |n: Node| {
            n.attributes()
                .find(|a| matches!(a.name(), "id" | "embed") && a.namespace().is_some())
                .and_then(|a| relations.get(a.value()))
                .map(|r| r.to.clone())
        };
        let inside = |what: &str, uri: &str| {
            n.descendants().find(|c| name(*c) == what && c.parent().and_then(|p| said(p, "uri")).is_some_and(|u| u.ends_with(uri)))
        };
        let what = if let Some(part) = inside("chart", "/chart").and_then(link) {
            package.text(&part).and_then(|x| chart(&x, colours)).map(|g| Sketch::Chart(g.into()))
        } else if let Some(pic) = child(n, "pic") {
            // One that lies in the file, as it is, or as it was drawn anew for those who can't show it.
            pic.descendants().find(|b| name(*b) == "blip").and_then(link).and_then(|p| package.part(&p)).map(|b| Sketch::Picture(b.into()))
        } else {
            None
        };
        let title = n.descendants().find(|c| name(*c) == "cNvPr").and_then(|c| said(c, "name")).unwrap_or_default();
        made.push(Drawing { from, id: nth as u32 + 1, nth: Some(nth), to, what: what.unwrap_or_else(|| Sketch::Other(title.into())) });
    }
    made
}

/// Everything that is held somewhere, also where a file says it in two ways.
fn anchors<'a, 'b>(root: Node<'a, 'b>) -> Vec<Node<'a, 'b>> {
    let mut made = vec![];
    for n in elements(root) {
        match name(n) {
            "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor" => made.push(n),
            "AlternateContent" => made.extend(elements(n).flat_map(anchors)),
            _ => {}
        }
    }
    made
}

fn source(f: Option<&str>) -> Source {
    let Some(f) = f.map(str::trim) else { return vec![] };
    let f = f.strip_prefix('(').and_then(|f| f.strip_suffix(')')).unwrap_or(f);
    let all: Option<Vec<_>> = split(f).into_iter().map(|p| iceoff_calc::read(&from_file(p)).ok()).collect();
    all.unwrap_or_default()
}

/// What `<c:cat>`, `<c:val>` and the like refer to, and what was there when the file was saved.
fn refers(n: Node) -> (Source, Vec<Option<String>>) {
    let Some(of) = elements(n).next() else { return (vec![], vec![]) };
    let f = source(child(of, "f").and_then(|f| f.text()));
    let cache = elements(of).find(|c| name(*c).ends_with("Cache")).unwrap_or(of);
    let count = val(cache, "ptCount").and_then(|c| c.parse::<usize>().ok()).unwrap_or(0).min(20_000);
    let mut made = vec![None; count];
    // Names in several columns, the last of them first.
    let levels: Vec<Node> = elements(cache).filter(|l| name(*l) == "lvl").collect();
    let levels = if levels.is_empty() { vec![cache] } else { levels };
    for l in levels.into_iter().rev() {
        for p in elements(l).filter(|p| name(*p) == "pt") {
            let Some(i) = said(p, "idx").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < 20_000) else { continue };
            let Some(v) = child(p, "v").and_then(|v| v.text()) else { continue };
            if made.len() <= i {
                made.resize(i + 1, None);
            }
            made[i] = Some(made[i].take().map_or_else(|| v.to_owned(), |old: String| format!("{old} {v}")));
        }
    }
    (f, made)
}

/// Words a person wrote, or those of a cell.
fn words(tx: Node) -> (Source, Option<String>) {
    if let Some(r) = child(tx, "strRef") {
        let (f, was) = refers_to(r);
        return (f, was.into_iter().flatten().next());
    }
    if let Some(v) = child(tx, "v").and_then(|v| v.text()) {
        return (vec![], Some(v.to_owned()));
    }
    let lines: Vec<String> = tx
        .descendants()
        .filter(|p| name(*p) == "p")
        .map(|p| p.descendants().filter(|t| name(*t) == "t").filter_map(|t| t.text()).collect::<String>())
        .collect();
    (vec![], Some(lines.join("\n")).filter(|t| !t.trim().is_empty()))
}

fn refers_to(r: Node) -> (Source, Vec<Option<String>>) {
    // The same as a reference inside something.
    r.parent().map(refers).unwrap_or_default()
}

/// The colour of a `<a:solidFill>`, or whose turn it is.
fn colour(n: Node, colours: &Colours) -> Option<Colour> {
    let c = elements(n).next()?;
    let change = |what: &str| child(c, what).and_then(|m| said(m, "val")).and_then(|v| v.parse::<f64>().ok()).map(|v| v / 100_000.);
    let (more, off) = (change("lumMod"), change("lumOff"));
    let base = match name(c) {
        "srgbClr" => Colours::hex(said(c, "val")?)?,
        "sysClr" => Colours::hex(said(c, "lastClr")?)?,
        "schemeClr" => {
            let i = match said(c, "val")? {
                "bg1" | "lt1" => 0,
                "tx1" | "dk1" => 1,
                "bg2" | "lt2" => 2,
                "tx2" | "dk2" => 3,
                a => 3 + a.strip_prefix("accent")?.parse::<usize>().ok()?,
            };
            let ink = colours.theme(i)?;
            // The colours every file has that nobody has thought about are ours, which can be told apart by more people.
            if i > 3 && more.is_none() && off.is_none() && (colours.kept || OFFICE_ACCENTS.contains(&(i - 4, ink))) {
                return Some(Colour::Nth(i - 4));
            }
            ink
        }
        _ => return None,
    };
    if let Some(i) = iceoff_chart::DAY.iter().position(|d| *d == base).filter(|_| !colours.kept) {
        return Some(Colour::Nth(if more.is_some() { i + 8 } else { i }));
    }
    Some(Colour::Own(lighter(base, more.unwrap_or(1.), off.unwrap_or(0.))))
}

fn lighter(c: Ink, more: f64, off: f64) -> Ink {
    if more == 1. && off == 0. {
        return c;
    }
    // Both say it of how light it is, as tints do.
    let l = |c: Ink| f64::midpoint(f64::from(*c.iter().max().unwrap_or(&0)), f64::from(*c.iter().min().unwrap_or(&0))) / 255.;
    let (was, to) = (l(c), (l(c) * more + off).clamp(0., 1.));
    if to < was { tinted(c, if was > 0. { to / was - 1. } else { 0. }) } else { tinted(c, if was < 1. { (to - was) / (1. - was) } else { 0. }) }
}

pub fn chart(xml: &str, colours: &Colours) -> Option<Graph> {
    let d = Document::parse(xml).ok()?;
    let root = child(d.root_element(), "chart")?;
    let plot = child(root, "plotArea")?;
    let groups: Vec<Node> = elements(plot).filter(|g| name(*g).ends_with("Chart")).collect();
    let mut g = Graph { hidden_too: is_on(root, "plotVisOnly") == Some(false), ..Graph::default() };
    let c = &mut g.chart;
    let axes: Vec<Node> = elements(plot).filter(|a| matches!(name(*a), "valAx" | "catAx" | "dateAx" | "serAx")).collect();
    let of_group = |g: Node| -> Vec<Node> {
        let ids: Vec<&str> = elements(g).filter(|a| name(*a) == "axId").filter_map(|a| said(a, "val")).collect();
        axes.iter().copied().filter(|a| val(*a, "axId").is_some_and(|i| ids.contains(&i))).collect()
    };
    // The one the values are measured on. Of the two that dots have, the one that stands.
    let measure = |g: Node| -> Option<Node> {
        let all: Vec<Node> = of_group(g).into_iter().filter(|a| name(*a) == "valAx").collect();
        all.iter().copied().find(|a| all.len() < 2 || matches!(val(*a, "axPos"), Some("l" | "r"))).or(all.last().copied())
    };
    let main = groups.iter().find_map(|g| measure(*g));
    let main_id = main.and_then(|m| val(m, "axId"));
    let end = |a: Option<Node>, what: &str| a.and_then(|a| child(a, "scaling")).and_then(|s| val(s, what)).and_then(|v| v.parse::<f64>().ok());
    (c.from, c.to) = (end(main, "min"), end(main, "max"));
    let across = groups.first().and_then(|g| of_group(*g).into_iter().find(|a| Some(a.id()) != main.map(|m| m.id())));
    if across.is_some_and(|a| name(a) == "valAx") {
        (c.from_x, c.to_x) = (end(across, "min"), end(across, "max"));
    }
    let title = |a: Option<Node>| a.and_then(|a| child(a, "title")).and_then(|t| child(t, "tx")).and_then(|t| words(t).1);
    c.names = (title(across), title(main));
    let turned = across.and_then(|a| child(a, "scaling")).and_then(|s| val(s, "orientation")) == Some("maxMin");
    if let Some(f) = main.and_then(|m| child(m, "numFmt")).filter(|f| said(*f, "sourceLinked").is_none_or(|l| l == "0" || l == "false")) {
        g.format = said(f, "formatCode").map(Into::into);
    }
    c.legend = child(root, "legend").is_some();

    for group in &groups {
        let grouping = val(*group, "grouping").unwrap_or_default();
        let kind = match name(*group) {
            "barChart" | "bar3DChart" => Kind::Bars,
            // Days with more prices than Excel knows a kind for.
            "lineChart" if child(*group, "hiLowLines").is_some() => Kind::Range,
            "lineChart" | "line3DChart" => Kind::Line,
            "areaChart" | "area3DChart" => Kind::Area,
            "pieChart" | "pie3DChart" | "ofPieChart" | "doughnutChart" => Kind::Pie,
            "scatterChart" | "bubbleChart" => Kind::Dots,
            "radarChart" => Kind::Web,
            "stockChart" => Kind::Range,
            _ => return None,
        };
        if kind == Kind::Bars && val(*group, "barDir") == Some("bar") {
            c.lies = true;
            c.climbs = !turned;
        }
        if name(*group) == "doughnutChart" {
            c.hole = val(*group, "holeSize").and_then(|h| h.trim_end_matches('%').parse::<f32>().ok()).map_or(0.5, |h| h / 100.).clamp(0.45, 0.8);
        }
        match grouping {
            "stacked" => c.stack = Stack::Up,
            "percentStacked" => c.stack = Stack::Whole,
            _ => {}
        }
        let shows = |n: Node| child(n, "dLbls").is_some_and(|l| is_on(l, "delete") != Some(true) && is_on(l, "showVal") == Some(true));
        c.values |= shows(*group);
        let second = measure(*group).and_then(|m| val(m, "axId")).is_some_and(|i| Some(i) != main_id);
        let style = val(*group, "scatterStyle").unwrap_or_default();
        let bare_marks = is_on(*group, "marker") == Some(false) || kind == Kind::Line && child(*group, "marker").is_none();
        let sers: Vec<Node> = elements(*group).filter(|s| name(*s) == "ser").collect();
        c.varies |= kind == Kind::Bars && sers.len() == 1 && is_on(*group, "varyColors") == Some(true) && groups.len() == 1;
        for ser in sers {
            let mut s = Series { kind, second, ..Series::default() };
            let mut feed = Feed::default();
            if let Some(tx) = child(ser, "tx") {
                let (f, was) = words(tx);
                (feed.name, s.name) = (f, was.unwrap_or_default());
            }
            let on = |what: &str| child(ser, what).map(refers).unwrap_or_default();
            let numbers = |v: Vec<Option<String>>| v.into_iter().map(|v| v.and_then(|v| v.trim().parse().ok())).collect::<Vec<Option<f64>>>();
            let is_dots = kind == Kind::Dots;
            let (f, was) = on(if is_dots { "yVal" } else { "val" });
            (feed.values, s.values) = (f, numbers(was));
            if is_dots {
                let (f, was) = on("xVal");
                (feed.along, s.along) = (f, numbers(was));
            } else {
                let (f, was) = on("cat");
                if c.labels.is_empty() {
                    c.labels = was.into_iter().map(Option::unwrap_or_default).collect();
                }
                feed.labels = f;
            }
            let look = child(ser, "spPr");
            let line = look.and_then(|l| child(l, "ln"));
            let fill = |n: Option<Node>| n.and_then(|n| child(n, "solidFill")).and_then(|f| colour(f, colours));
            let is_line = matches!(kind, Kind::Line | Kind::Dots | Kind::Web);
            s.ink = if is_line { fill(line) } else { fill(look) };
            let marker = child(ser, "marker");
            let no_marks = marker.and_then(|m| val(m, "symbol")).map(|m| m == "none");
            if is_dots {
                s.line = !line.is_some_and(|l| child(l, "noFill").is_some())
                    && style != "marker"
                    && name(*group) != "bubbleChart"
                    && (line.is_some() || style != "lineMarker");
                s.dots = !no_marks.unwrap_or(false);
                if s.ink.is_none() || !s.line {
                    s.ink = fill(marker.and_then(|m| child(m, "spPr"))).or(s.ink).or_else(|| fill(look));
                }
            } else {
                s.dots = kind == Kind::Line && !no_marks.unwrap_or(bare_marks);
            }
            s.smooth = is_on(ser, "smooth") == Some(true);
            s.inks =
                elements(ser).filter(|p| name(*p) == "dPt").filter_map(|p| Some((val(p, "idx")?.parse().ok()?, fill(child(p, "spPr"))?))).collect();
            c.values |= shows(ser);
            // Which turn it is, also where others come before it that are drawn in another way.
            if s.ink.is_none() {
                s.ink = val(ser, "idx").and_then(|i| i.parse().ok()).map(Colour::Nth);
            }
            c.series.push(s);
            g.feeds.push(feed);
        }
    }
    if c.series.is_empty() {
        return None;
    }
    if let Some(t) = child(root, "title") {
        let (f, was) = child(t, "tx").map(words).unwrap_or_default();
        (g.title, c.title) = (f, was);
    }
    // One alone gives the chart its name, unless somebody took that away.
    if c.title.is_none() && g.title.is_empty() && c.series.len() == 1 && is_on(root, "autoTitleDeleted") != Some(true) {
        (g.title, c.title) = (g.feeds[0].name.clone(), Some(c.series[0].name.clone()).filter(|n| !n.is_empty()));
    }
    Some(g)
}
