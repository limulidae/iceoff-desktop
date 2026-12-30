//! How somebody has made a chart look: places, lines, letters and colours, and what stands in for what they did not say.

use std::sync::Arc;

use iceoff_calc::{Format, Graph, Value};
use iceoff_chart::dressed::{
    Axis, Cross, Dress, Edge, FIELDS, Frame, Labels, Legend, Letters as Said, Mark, Says as Told, Sign, Spot, Stroke as Drawn, Title as Named, Worn,
};
use iceoff_chart::{Kind, Stack};
use iceoff_office::child;
use iceoff_office::said;
use iceoff_slides::{Colour, Fill, Mod, Slot};
use roxmltree::Node;

use crate::colour::{LineSays, Pictures, colour_in, elements, fill_in, name, number};

type Letters = Said<Fill>;
type Says = Told<Fill>;
type Stroke = Drawn<Fill>;
type Title = Named<Fill>;

fn val<'a>(n: Node<'a, '_>, what: &str) -> Option<&'a str> {
    child(n, what).and_then(|c| said(c, "val"))
}

fn value<T: std::str::FromStr>(n: Node, what: &str) -> Option<T> {
    val(n, what)?.trim().trim_end_matches('%').parse().ok()
}

/// Many of them are on if they are there and say nothing.
fn is_on(n: Node, what: &str) -> Option<bool> {
    child(n, what).map(|c| said(c, "val").is_none_or(|v| v != "0" && v != "false"))
}

struct Reading<'a> {
    pictures: Pictures<'a>,
    /// The number of the style that stands behind all that is not said.
    style: u32,
}

fn ink(c: Colour) -> Fill {
    Fill::Solid(c)
}

fn grey(light: f32) -> Fill {
    ink(Colour::from(Slot::Text).lighter(light))
}

impl Reading<'_> {
    /// What a `<c:spPr>` says, over what is usual there.
    fn frame(&self, n: Option<Node>, usual: Frame<Fill>) -> Frame<Fill> {
        let Some(p) = n.and_then(|n| child(n, "spPr")) else { return usual };
        let fill = match fill_in(p, self.pictures) {
            Some(Fill::None) => None,
            Some(f) => Some(f),
            None => usual.fill,
        };
        Frame { edge: self.stroke(child(p, "ln"), usual.edge), fill }
    }

    fn stroke(&self, ln: Option<Node>, usual: Option<Stroke>) -> Option<Stroke> {
        let Some(ln) = ln else { return usual };
        let says = LineSays::read(ln, self.pictures);
        let ink = match says.fill {
            Some(Fill::None) => return None,
            Some(f) => f,
            None => usual.as_ref().map(|u| u.ink.clone())?,
        };
        Some(Stroke {
            dash: says.dash.map_or_else(|| usual.as_ref().map(|u| u.dash.clone()).unwrap_or_default(), |d| d.pieces().to_vec()),
            ink,
            wide: says.wide.or(usual.map(|u| u.wide)).unwrap_or(0.75),
        })
    }

    /// The line of an axis, a grid and the like.
    fn line_of(&self, n: Node, usual: Option<Stroke>) -> Option<Stroke> {
        self.stroke(child(n, "spPr").and_then(|p| child(p, "ln")), usual)
    }

    fn letters(l: &Letters, r: Option<Node>) -> Letters {
        let Some(r) = r else { return l.clone() };
        let on = |w: &str| said(r, w).map(|v| v == "1" || v == "true");
        Letters {
            bold: on("b").unwrap_or(l.bold),
            ink: child(r, "solidFill").and_then(colour_in).map_or_else(|| l.ink.clone(), Fill::Solid),
            italic: on("i").unwrap_or(l.italic),
            size: number(r, "sz").map_or(l.size, |s| s / 100.),
        }
    }

    /// The letters of a `<c:txPr>`.
    fn letters_of(&self, n: Node, usual: &Letters) -> Letters {
        Self::letters(usual, child(n, "txPr").and_then(|t| t.descendants().find(|d| name(*d) == "defRPr")))
    }

    fn turned(n: Node) -> Option<f32> {
        let body = child(n, "txPr").or_else(|| child(n, "tx").and_then(|t| child(t, "rich"))).and_then(|t| child(t, "bodyPr"))?;
        let by = match said(body, "vert") {
            Some("vert270") => -90.,
            Some("vert") => 90.,
            _ => 0.,
        };
        // A thousand and more full turns is how a file says that it is nobody's will.
        let rot = number(body, "rot").map(|r| r / 60_000.).filter(|r| r.abs() <= 360.);
        rot.map(|r| r + by).or(Some(by).filter(|b| *b != 0.))
    }

    fn title(&self, n: Node, lines: Option<&str>, usual: &Letters, angle: f32) -> Option<Title> {
        let rich = child(n, "tx").and_then(|t| child(t, "rich"));
        let mut letters = self.letters_of(n, usual);
        if let Some(r) = rich {
            letters = Self::letters(&letters, r.descendants().find(|d| name(*d) == "defRPr"));
            letters = Self::letters(&letters, r.descendants().find(|d| name(*d) == "rPr"));
        }
        let place = child(n, "layout").and_then(|l| child(l, "manualLayout"));
        let at = place.and_then(|p| Some((value(p, "x")?, value(p, "y")?)));
        let is_edge = place.is_some_and(|p| val(p, "xMode") == Some("edge"));
        let lines: Vec<String> = lines?.lines().map(|l| l.trim().to_owned()).collect();
        if lines.iter().all(String::is_empty) {
            return None;
        }
        Some(Title { angle: Self::turned(n).unwrap_or(angle), at: at.filter(|_| is_edge), letters, lines, over: is_on(n, "overlay") == Some(true) })
    }

    /// The colour a series or a slice has when nobody has given it one.
    fn usual(&self, k: usize, n: usize) -> Colour {
        let shades = |c: Colour| {
            let part = (k as f32 + 1.) / (n as f32 + 1.);
            if n < 2 {
                c
            } else if part < 0.5 {
                c.darker(0.5 - part)
            } else {
                c.lighter((part - 0.5) * 0.9)
            }
        };
        match (self.style.max(1) - 1) % 8 {
            0 => Colour::from(Slot::Text).lighter(0.25 + 0.5 * (k as f32) / n.max(2) as f32),
            1 => {
                let c = Colour::accent((k % 6) as u8);
                match k / 6 {
                    0 => c,
                    1 => c.darker(0.4),
                    2 => c.with(Mod::LumMod, 0.8).with(Mod::LumOff, 0.2),
                    3 => c.darker(0.2),
                    _ => c.lighter(0.4),
                }
            }
            a => shades(Colour::accent(a as u8 - 2)),
        }
    }

    fn mark(&self, n: Option<Node>, turn: usize, colour: &Fill) -> Option<Mark<Fill>> {
        let of_turn =
            [Sign::Diamond, Sign::Square, Sign::Triangle, Sign::Cross, Sign::Star, Sign::Round, Sign::Plus, Sign::Dash, Sign::Dash][turn % 9];
        let sign = match n.and_then(|n| val(n, "symbol")) {
            Some("none") => return None,
            Some("circle" | "dot") => Sign::Round,
            Some("square") => Sign::Square,
            Some("diamond") => Sign::Diamond,
            Some("triangle") => Sign::Triangle,
            Some("x") => Sign::Cross,
            Some("plus") => Sign::Plus,
            Some("star") => Sign::Star,
            Some("dash") => Sign::Dash,
            _ => of_turn,
        };
        let edge = Stroke { dash: vec![], ink: colour.clone(), wide: 0.75 };
        let frame = self.frame(n, Frame { edge: Some(edge), fill: Some(colour.clone()) });
        Some(Mark { frame, sign, size: n.and_then(|n| value(n, "size")).unwrap_or(5.) + 1. })
    }

    /// The numbers and names beside what stands for them.
    fn says(&self, n: Node, usual: &Says, own: Option<&str>, cell: Option<&str>) -> Option<Says> {
        if is_on(n, "delete") == Some(true) {
            return None;
        }
        let on = |w: &str, was: bool| is_on(n, w).unwrap_or(was);
        let rich = child(n, "tx").and_then(|t| child(t, "rich"));
        let mut letters = self.letters_of(n, &usual.letters);
        if let Some(r) = rich {
            letters = Self::letters(&letters, r.descendants().find(|d| name(*d) == "rPr"));
        }
        let place = child(n, "layout").and_then(|l| child(l, "manualLayout"));
        // What stands for a value is written anew, for the value may have changed.
        let piece = |n: Node| -> String {
            let sign = match said(n, "type").filter(|_| name(n) == "fld") {
                Some("VALUE" | "YVALUE") => FIELDS[0],
                Some("CATEGORYNAME" | "XVALUE") => FIELDS[1],
                Some("SERIESNAME") => FIELDS[2],
                Some("PERCENTAGE") => FIELDS[3],
                Some("CELLRANGE") => return cell.unwrap_or_default().to_owned(),
                _ if name(n) == "br" => '\n',
                _ => return child(n, "t").and_then(|t| t.text()).unwrap_or_default().to_owned(),
            };
            sign.into()
        };
        let text = rich.map(|r| {
            let lines = r.descendants().filter(|p| name(*p) == "p");
            lines.map(|p| elements(p).map(piece).collect::<String>()).collect::<Vec<_>>().join("\n")
        });
        let format = child(n, "numFmt").filter(|f| said(*f, "sourceLinked").is_none_or(|l| l == "0" || l == "false"));
        let says = Says {
            between: child(n, "separator").and_then(|s| s.text()).map_or_else(|| usual.between.clone(), str::to_owned),
            by: place.map_or(usual.by, |p| (value(p, "x").unwrap_or(0.), value(p, "y").unwrap_or(0.))),
            code: format.and_then(|f| said(f, "formatCode")).map(str::to_owned).or_else(|| usual.code.clone()).or_else(|| own.map(str::to_owned)),
            group: on("showCatName", usual.group),
            letters,
            series: on("showSerName", usual.series),
            share: on("showPercent", usual.share),
            spot: match val(n, "dLblPos") {
                Some("bestFit") => Spot::Best,
                Some("ctr") => Spot::Middle,
                Some("inEnd") => Spot::Inside,
                Some("inBase") => Spot::Foot,
                Some("outEnd") => Spot::Outside,
                Some("t") => Spot::Above,
                Some("b") => Spot::Below,
                Some("l") => Spot::Left,
                Some("r") => Spot::Right,
                _ => usual.spot,
            },
            text: text.filter(|t| !t.trim().is_empty()),
            value: on("showVal", usual.value),
        };
        (says.value || says.group || says.series || says.share || says.text.is_some()).then_some(says)
    }

    fn axis(&self, n: Node, base: &Letters, title: Option<&str>, own: Option<&str>) -> Axis<Fill> {
        let kind = name(n);
        let scaling = child(n, "scaling");
        let of = |w: &str| scaling.and_then(|s| value::<f64>(s, w));
        let letters = self.letters_of(n, base);
        let line = Stroke { dash: vec![], ink: grey(0.5), wide: 0.75 };
        let format = child(n, "numFmt").filter(|f| said(*f, "sourceLinked").is_none_or(|l| l == "0" || l == "false"));
        let is_up = matches!(val(n, "axPos"), Some("l" | "r"));
        let bold = Letters { bold: true, ..base.clone() };
        let ticks = match val(n, "majorTickMark") {
            Some("none") => (false, false),
            Some("in") => (true, false),
            Some("cross") | None => (true, true),
            _ => (false, true),
        };
        Axis {
            angle: child(n, "txPr").and_then(|_| Self::turned(n)),
            back: scaling.and_then(|s| val(s, "orientation")) == Some("maxMin"),
            code: format.and_then(|f| said(f, "formatCode")).or(own).map(str::to_owned),
            cross: Cross::Zero,
            every: value(n, "tickLblSkip").filter(|e| *e > 0),
            from: of("min"),
            gone: is_on(n, "delete") == Some(true),
            grid: child(n, "majorGridlines").and_then(|g| self.line_of(g, Some(line.clone()))),
            labels: match val(n, "tickLblPos") {
                Some("none") => Labels::None,
                Some("low") => Labels::Low,
                Some("high") => Labels::High,
                _ => Labels::Next,
            },
            letters,
            line: self.line_of(n, Some(line)),
            log: of("logBase").filter(|b| *b > 1. && kind == "valAx"),
            step: value(n, "majorUnit").filter(|_| kind == "valAx"),
            ticks,
            title: child(n, "title").and_then(|t| self.title(t, title, &bold, if is_up { -90. } else { 0. })),
            to: of("max"),
        }
    }
}

/// How numbers that stand under groups are written: in the pattern of their cells.
fn labels(graph: &mut Graph, group: Node, axis: Option<Node>, from_1904: bool) {
    let Some(cat) = elements(group).filter(|s| name(*s) == "ser").find_map(|s| child(s, "cat")) else { return };
    let Some(cache) = cat.descendants().find(|n| matches!(name(*n), "numCache" | "numLit")) else { return };
    let own = axis.and_then(|a| child(a, "numFmt")).filter(|f| said(*f, "sourceLinked").is_none_or(|l| l == "0" || l == "false"));
    let code = own.and_then(|f| said(f, "formatCode")).or_else(|| child(cache, "formatCode").and_then(|c| c.text())).unwrap_or("General");
    let format = Format::read(code);
    let days = if from_1904 && format.is_moment() { 1462. } else { 0. };
    for l in &mut graph.chart.labels {
        if let Ok(v) = l.trim().parse::<f64>() {
            *l = if code == "General" { iceoff_calc::general(v, 10) } else { format.show(&Value::Number(v + days), 30).text.trim().to_owned() };
        }
    }
}

/// Names of several steps: the nearest stay with the groups, the others stand over several of them.
fn levels(graph: &mut Graph, groups: &[Node]) -> Vec<Vec<(usize, String)>> {
    let cat = groups.iter().flat_map(|g| elements(*g)).filter(|s| name(*s) == "ser").find_map(|s| child(s, "cat"));
    let Some(cache) = cat.and_then(|c| c.descendants().find(|n| name(*n) == "multiLvlStrCache")) else { return vec![] };
    let read = |l: Node| -> Vec<(usize, String)> {
        let of = |p: Node| Some((said(p, "idx")?.parse().ok()?, child(p, "v")?.text()?.to_owned()));
        elements(l).filter(|p| name(*p) == "pt").filter_map(of).collect()
    };
    let mut all: Vec<_> = elements(cache).filter(|l| name(*l) == "lvl").map(read).collect();
    if all.len() < 2 {
        return vec![];
    }
    let near = all.remove(0);
    for (i, l) in graph.chart.labels.iter_mut().enumerate() {
        *l = near.iter().find(|n| n.0 == i).map(|n| n.1.clone()).unwrap_or_default();
    }
    all.retain(|l| !l.is_empty());
    all
}

/// `graph` has been read from the same chart, and its series are in the same order.
pub fn dress(space: Node, graph: &mut Graph, pictures: Pictures) -> Option<Dress<Fill>> {
    let root = child(space, "chart")?;
    let plot = child(root, "plotArea")?;
    let style = value(space, "style").or_else(|| {
        // One that newer programs understand says it twice.
        space
            .descendants()
            .filter(|n| name(*n) == "style")
            .find_map(|n| said(n, "val")?.parse::<u32>().ok())
            .map(|s| if s > 100 { s - 100 } else { s })
    });
    let r = Reading { pictures, style: style.unwrap_or(2) };
    let base = Letters { bold: false, ink: Fill::Solid(Slot::Text.into()), italic: false, size: 10. };
    let base = r.letters_of(space, &base);
    let groups: Vec<Node> = elements(plot).filter(|g| name(*g).ends_with("Chart")).collect();
    let axes: Vec<Node> = elements(plot).filter(|a| matches!(name(*a), "valAx" | "catAx" | "dateAx")).collect();
    let of_group = |g: Node| -> Vec<Node> {
        let ids: Vec<&str> = elements(g).filter(|a| name(*a) == "axId").filter_map(|a| said(a, "val")).collect();
        axes.iter().copied().filter(|a| val(*a, "axId").is_some_and(|i| ids.contains(&i))).collect()
    };
    let is_cloud = groups.iter().all(|g| matches!(name(*g), "scatterChart" | "bubbleChart"));
    // The groups' and the values' axes of the first, and of the first that has others.
    let pair = |g: Node| -> [Option<Node>; 2] {
        let own = of_group(g);
        let is_x = |a: &Node| {
            if name(g) == "scatterChart" || name(g) == "bubbleChart" { !matches!(val(*a, "axPos"), Some("l" | "r")) } else { name(*a) != "valAx" }
        };
        let x = own.iter().copied().find(is_x).or_else(|| own.first().copied().filter(|_| own.len() > 1));
        let y = own.iter().copied().find(|a| Some(a.id()) != x.map(|x| x.id()));
        [x, y]
    };
    let first = groups.first().map_or([None, None], |g| pair(*g));
    let second = groups.iter().map(|g| pair(*g)).find(|p| p[1].is_some() && p[1].map(|a| a.id()) != first[1].map(|a| a.id())).unwrap_or_default();
    let code_of = |g: Node, w: &str| {
        let ser = elements(g).find(|s| name(*s) == "ser")?;
        let c = child(ser, w)?.descendants().find(|n| name(*n) == "formatCode")?.text()?;
        Some(c.to_owned()).filter(|c| c != "General")
    };
    let values_of = |a: Option<Node>| {
        let g = groups.iter().find(|g| pair(**g)[1].map(|x| x.id()) == a.map(|a| a.id()))?;
        if matches!(val(*g, "grouping"), Some("percentStacked")) {
            return Some("0%".to_owned());
        }
        code_of(*g, "val").or_else(|| code_of(*g, "yVal"))
    };
    let along = groups.first().filter(|_| is_cloud).and_then(|g| code_of(*g, "xVal"));
    let names = graph.chart.names.clone();
    let title_in = |a: Node| {
        let t = child(a, "title")?.descendants().filter(|p| name(*p) == "p");
        let lines: Vec<String> =
            t.map(|p| p.descendants().filter(|t| name(*t) == "t").filter_map(|t| t.text()).collect::<String>()).filter(|l| !l.is_empty()).collect();
        Some(lines.join("\n")).filter(|l| !l.is_empty())
    };
    let cross_of = |a: Option<Node>, other: Option<Node>| -> Cross {
        // Where an axis stands is said by the axis itself, as a place on the other.
        let (Some(a), Some(_)) = (a, other) else { return Cross::Zero };
        match val(a, "crosses") {
            Some("max") => Cross::Most,
            Some("min") => Cross::Least,
            _ => value(a, "crossesAt").map_or(Cross::Zero, Cross::At),
        }
    };
    let make = |a: Option<Node>, other: Option<Node>, name: Option<&str>, code: Option<&str>| {
        a.map(|n| Axis { cross: cross_of(a, other), ..r.axis(n, &base, title_in(n).as_deref().or(name), code) })
    };
    let made = [
        make(first[0], first[1], names.0.as_deref(), along.as_deref()),
        make(first[1], first[0], names.1.as_deref(), values_of(first[1]).as_deref()),
        make(second[0], second[1], None, None),
        make(second[1], second[0], None, values_of(second[1]).as_deref()),
    ];

    if let Some(g) = groups.first() {
        labels(graph, *g, first[0], is_on(space, "date1904") == Some(true));
    }
    let count = graph.chart.series.len();
    let levels = levels(graph, &groups);
    let mut worn = vec![];
    for g in &groups {
        let kind = name(*g);
        let sers: Vec<Node> = elements(*g).filter(|s| name(*s) == "ser").collect();
        let is_round = matches!(kind, "pieChart" | "pie3DChart" | "ofPieChart" | "doughnutChart");
        let varies = is_on(*g, "varyColors").unwrap_or(is_round) && (is_round || sers.len() == 1);
        let bare_marks = is_on(*g, "marker") == Some(false) || kind == "lineChart" && child(*g, "marker").is_none();
        let scatter = val(*g, "scatterStyle").unwrap_or_default();
        let web = val(*g, "radarStyle").unwrap_or_default();
        for ser in sers {
            let k = worn.len();
            let turn = value::<usize>(ser, "idx").unwrap_or(k);
            let colour = ink(r.usual(turn, count));
            let thick = |ink: &Fill| Some(Stroke { dash: vec![], ink: ink.clone(), wide: 2.25 });
            let is_line = matches!(kind, "lineChart" | "line3DChart" | "scatterChart" | "stockChart") || kind == "radarChart" && web != "filled";
            let frame = if is_line { Frame::default() } else { r.frame(Some(ser), Frame { edge: None, fill: Some(colour.clone()) }) };
            let line = match (is_line, kind) {
                (true, "stockChart") => r.line_of(ser, None),
                (true, "scatterChart") if scatter == "marker" => r.line_of(ser, None),
                (true, _) => r.line_of(ser, thick(&colour)),
                _ => None,
            };
            let of_mark = child(ser, "marker");
            let has_mark = is_line && !(of_mark.is_none() && (bare_marks || web == "standard" || scatter == "smooth" || scatter == "line"));
            let ink_of_mark = line.as_ref().map_or_else(|| colour.clone(), |l| l.ink.clone());
            let ink_of_mark = if kind == "scatterChart" { colour.clone() } else { ink_of_mark };
            let mark = has_mark.then(|| r.mark(of_mark, turn, &ink_of_mark)).flatten();
            let n = graph.chart.series.get(k).map_or(0, |s| s.values.len());
            let mut parts: Vec<(usize, Frame<Fill>)> = vec![];
            if varies {
                parts = (0..n.min(400)).map(|i| (i, Frame { fill: Some(ink(r.usual(i, n))), ..r.frame(Some(ser), Frame::default()) })).collect();
            }
            let mut outs = vec![];
            for p in elements(ser).filter(|p| name(*p) == "dPt") {
                let Some(i) = value::<usize>(p, "idx") else { continue };
                let was = parts.iter().position(|x| x.0 == i);
                let usual = was.map_or_else(|| frame.clone(), |w| parts[w].1.clone());
                let own = if is_line { child(p, "marker").map_or(usual.clone(), |m| r.frame(Some(m), usual)) } else { r.frame(Some(p), usual) };
                match was {
                    Some(w) => parts[w].1 = own,
                    None => parts.push((i, own)),
                }
                if let Some(o) = value::<f32>(p, "explosion") {
                    outs.push((i, o / 100.));
                }
            }
            let code = child(ser, "val")
                .or_else(|| child(ser, "yVal"))
                .and_then(|v| v.descendants().find(|n| name(*n) == "formatCode"))
                .and_then(|c| c.text());
            let code = code.filter(|c| *c != "General");
            let usual = Says {
                between: if is_round { "\n".into() } else { ", ".into() },
                by: (0., 0.),
                code: None,
                group: false,
                letters: base.clone(),
                series: false,
                share: false,
                spot: if is_line {
                    Spot::Right
                } else if graph.chart.stack == Stack::Beside || is_round {
                    Spot::Best
                } else {
                    Spot::Middle
                },
                text: None,
                value: false,
            };
            // Words from cells, which newer programs put beside the points.
            let cells: Vec<(usize, &str)> = ser
                .descendants()
                .find(|n| name(*n) == "dlblRangeCache")
                .map(|c| elements(c).filter_map(|p| Some((said(p, "idx")?.parse().ok()?, child(p, "v")?.text()?))).collect())
                .unwrap_or_default();
            let of_group = child(*g, "dLbls").and_then(|l| r.says(l, &usual, code, None));
            let of_ser = child(ser, "dLbls");
            let says = of_ser.map_or(of_group.clone(), |l| r.says(l, &usual, code, None));
            let own = of_ser.map(|l| {
                let all = elements(l).filter(|d| name(*d) == "dLbl");
                let one = |d: Node| {
                    let i = value::<usize>(d, "idx")?;
                    Some((i, r.says(d, says.as_ref().unwrap_or(&usual), code, cells.iter().find(|c| c.0 == i).map(|c| c.1))))
                };
                all.filter_map(one).collect()
            });
            let sizes = child(ser, "bubbleSize").and_then(|b| b.descendants().find(|n| matches!(name(*n), "numCache" | "numLit"))).map(|c| {
                let mut made = vec![None; n];
                for p in elements(c).filter(|p| name(*p) == "pt") {
                    let (Some(i), Some(v)) = (said(p, "idx").and_then(|i| i.parse::<usize>().ok()), child(p, "v").and_then(|v| v.text())) else {
                        continue;
                    };
                    if let Some(m) = made.get_mut(i) {
                        *m = v.trim().parse().ok();
                    }
                }
                made
            });
            worn.push(Worn {
                frame,
                line,
                mark,
                out: value::<f32>(ser, "explosion").unwrap_or(0.) / 100.,
                outs,
                own: own.unwrap_or_default(),
                parts,
                says,
                sizes: sizes.unwrap_or_default(),
                smooth: is_on(ser, "smooth").unwrap_or(kind == "scatterChart" && scatter.starts_with("smooth")),
            });
        }
    }

    let place = child(plot, "layout").and_then(|l| child(l, "manualLayout")).and_then(|p| {
        let of = |w: &str| value::<f32>(p, w);
        let (x, y, w, h) = (of("x")?, of("y")?, of("w")?, of("h")?);
        // Some say where it ends and not how large it is.
        let w = if val(p, "wMode") == Some("edge") { w - x } else { w };
        let h = if val(p, "hMode") == Some("edge") { h - y } else { h };
        Some(([x, y, w, h], val(p, "layoutTarget") == Some("inner")))
    });
    let named = Letters { bold: true, size: base.size * 1.2, ..base.clone() };
    let title = child(root, "title");
    let says = graph.chart.title.clone();
    let title = match title {
        // One that nobody has written anything into says what it is.
        Some(t) => r.title(t, says.as_deref().or_else(|| child(t, "tx").is_none().then_some("Chart Title")), &named, 0.),
        None => says.filter(|_| is_on(root, "autoTitleDeleted") != Some(true)).map(|t| Title {
            angle: 0.,
            at: None,
            letters: named,
            lines: t.lines().map(str::to_owned).collect(),
            over: false,
        }),
    };
    let legend = child(root, "legend").map(|l| {
        let place = child(l, "layout").and_then(|l| child(l, "manualLayout"));
        Legend {
            at: place.map(|p| ["x", "y", "w", "h"].map(|w| value(p, w))),
            frame: r.frame(Some(l), Frame::default()),
            letters: r.letters_of(l, &base),
            over: is_on(l, "overlay") == Some(true),
            side: match val(l, "legendPos") {
                Some("l") => Edge::Left,
                Some("t") => Edge::Top,
                Some("b") => Edge::Bottom,
                Some("tr") => Edge::Corner,
                _ => Edge::Right,
            },
            without: elements(l).filter(|e| name(*e) == "legendEntry" && is_on(*e, "delete") == Some(true)).filter_map(|e| value(e, "idx")).collect(),
        }
    });
    let bars = groups.iter().find(|g| name(**g).starts_with("bar"));
    let lines = groups.iter().find(|g| matches!(name(**g), "lineChart" | "stockChart"));
    let thin = Stroke { dash: vec![], ink: ink(Slot::Text.into()), wide: 0.75 };
    let is_area = graph.chart.series.iter().all(|s| s.kind == Kind::Area);
    let between = [first[1], second[1]].into_iter().flatten().next().and_then(|a| val(a, "crossBetween")).map_or(!is_area, |b| b != "midCat");
    Some(Dress {
        axes: made,
        between,
        bubble: groups.iter().find_map(|g| value::<f32>(*g, "bubbleScale")).unwrap_or(100.) / 100.,
        gap: bars.and_then(|b| value::<f32>(*b, "gapWidth")).unwrap_or(150.) / 100.,
        ground: r.frame(Some(space), Frame::default()),
        high_low: lines.and_then(|l| child(*l, "hiLowLines")).and_then(|l| r.line_of(l, Some(thin.clone()))),
        deep: child(root, "view3D").filter(|_| groups.iter().all(|g| name(*g).contains("3D"))).map(|v| {
            let of = |w: &str, usual: f32| value::<f32>(v, w).unwrap_or(usual);
            (of("rotX", 15.).abs(), of("rotY", 20.))
        }),
        levels,
        hole: groups.iter().find(|g| name(**g) == "doughnutChart").map_or(0., |g| value::<f32>(*g, "holeSize").unwrap_or(50.) / 100.),
        legend,
        overlap: bars.and_then(|b| value::<f32>(*b, "overlap")).unwrap_or(0.) / 100.,
        place,
        plot: r.frame(Some(plot), Frame::default()),
        starts: groups.iter().find_map(|g| value(*g, "firstSliceAng")).unwrap_or(0.),
        title,
        up_down: lines.and_then(|l| child(*l, "upDownBars")).map(|u| {
            let of = |w: &str, fill: Fill| r.frame(child(u, w), Frame { edge: Some(thin.clone()), fill: Some(fill) });
            (of("upBars", ink(Slot::Ground.into())), of("downBars", grey(0.35)), value::<f32>(u, "gapWidth").unwrap_or(150.) / 100.)
        }),
        worn,
    })
}

/// The typeface a chart is written in, if it has one of its own.
pub fn face(space: Node) -> Option<Arc<str>> {
    let r = child(space, "txPr")?.descendants().find(|d| name(*d) == "defRPr")?;
    child(r, "latin").and_then(|l| said(l, "typeface")).map(Arc::from)
}
