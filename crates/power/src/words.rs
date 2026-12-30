//! Words in shapes, as the files say them.

use std::sync::Arc;

use iceoff_office::{child, said};
use iceoff_slides::{
    Align, Anchor, Body, Caps, Count, Dot, Fit, Gap, Kind, Level, Levels, Link, Look, Marks, Para, Room, Set, THING, TURN, Warp, Way,
};
use roxmltree::Node;

use crate::colour::{Pictures, colour_in, elements, fill, is_on, length, name, number, part, part_of};

/// What somebody who reads words has at hand.
pub struct Hands<'a> {
    pub xml: &'a str,
    pub pictures: Pictures<'a>,
    pub link: &'a dyn Fn(Node) -> Option<Link>,
}

impl<'a> Hands<'a> {
    fn raw(&self, n: Node) -> Arc<str> {
        self.xml[n.range()].into()
    }

    pub fn look(&self, n: Node) -> Look {
        let font = |w: &str| child(n, w).and_then(|f| said(f, "typeface")).filter(|f| !f.is_empty()).map(Arc::from);
        Look {
            apart: said(n, "spc").and_then(|v| v.trim_end_matches("pt").parse::<f32>().ok()).map(|v| v / 100.),
            bold: is_on(n, "b"),
            caps: said(n, "cap").map(|c| match c {
                "all" => Caps::All,
                "small" => Caps::Small,
                _ => Caps::None,
            }),
            east: font("ea"),
            ink: elements(n).find_map(|c| fill(c, self.pictures)),
            italic: is_on(n, "i"),
            latin: font("latin"),
            lift: part_of(n, "baseline"),
            link: child(n, "hlinkClick").and_then(|l| (self.link)(l)).map(Arc::new),
            mark: child(n, "highlight").and_then(colour_in),
            raw: Some(self.raw(n)),
            size: number(n, "sz").map(|s| s / 100.).filter(|s| *s > 0.),
            strike: said(n, "strike").map(|s| s != "noStrike"),
            under: said(n, "u").map(|u| u != "none"),
        }
    }

    pub fn set(&self, n: Node) -> Set {
        let gap = |w: &str| {
            let g = child(n, w)?;
            let p = child(g, "spcPct").and_then(|p| said(p, "val")).and_then(part).map(Gap::Part);
            p.or_else(|| child(g, "spcPts").and_then(|p| number(p, "val")).map(|v| Gap::Points(v / 100.)))
        };
        let dot = elements(n).find_map(|c| {
            Some(match name(c) {
                "buNone" => Dot::None,
                "buChar" => Dot::Sign(said(c, "char").unwrap_or("•").into()),
                "buAutoNum" => {
                    let (count, from) = (count(said(c, "type").unwrap_or("arabicPeriod")), number(c, "startAt").unwrap_or(1.) as u32);
                    Dot::Count(count, from)
                }
                "buBlip" => {
                    let id = child(c, "blip").and_then(|b| said(b, "embed"));
                    id.and_then(|i| (self.pictures)(i)).map_or_else(|| Dot::Sign("•".into()), Dot::Picture)
                }
                _ => return None,
            })
        });
        Set {
            after: gap("spcAft"),
            align: said(n, "algn").map(|a| match a {
                "ctr" => Align::Middle,
                "r" => Align::Right,
                "just" | "dist" | "justLow" | "thaiDist" => Align::Both,
                _ => Align::Left,
            }),
            backward: is_on(n, "rtl"),
            before: gap("spcBef"),
            dot,
            dot_font: child(n, "buFont").and_then(|f| said(f, "typeface")).map(|f| Some(f.into())).or_else(|| child(n, "buFontTx").map(|_| None)),
            dot_ink: child(n, "buClr").map(colour_in).or_else(|| child(n, "buClrTx").map(|_| None)),
            dot_size: child(n, "buSzPct")
                .and_then(|p| part_of(p, "val"))
                .map(Gap::Part)
                .or_else(|| child(n, "buSzPts").and_then(|p| number(p, "val")).map(|v| Gap::Points(v / 100.)))
                .or_else(|| child(n, "buSzTx").map(|_| Gap::Part(1.))),
            first: length(n, "indent"),
            left: length(n, "marL"),
            line: gap("lnSpc"),
            raw: Some(self.raw(n)),
            right: length(n, "marR"),
            step: length(n, "defTabSz"),
            tabs: child(n, "tabLst").map(|t| {
                let one = |t: Node| {
                    let a = match said(t, "algn") {
                        Some("ctr") => Align::Middle,
                        Some("r" | "dec") => Align::Right,
                        _ => Align::Left,
                    };
                    Some((length(t, "pos")?, a))
                };
                Arc::new(elements(t).filter_map(one).collect())
            }),
        }
    }

    /// `<a:lstStyle>` and all that are like it.
    pub fn levels(&self, n: Node) -> Levels {
        let mut made = Levels::default();
        let read = |n: Node| Level {
            look: child(n, "defRPr").map(|r| Look { raw: None, ..self.look(r) }).unwrap_or_default(),
            set: Set { raw: None, ..self.set(n) },
        };
        let usual = child(n, "defPPr").map(read);
        for (i, l) in made.iter_mut().enumerate() {
            let own = child(n, &format!("lvl{}pPr", i + 1)).map(read);
            *l = match (own, &usual) {
                (Some(o), Some(u)) => Level { look: o.look.over(&u.look), set: o.set.over(&u.set) },
                (Some(o), None) => o,
                (None, Some(u)) => u.clone(),
                _ => continue,
            };
        }
        made
    }

    pub fn paras(&self, body: Node) -> Vec<Para> {
        elements(body).filter(|p| name(*p) == "p").map(|p| self.para(p)).collect()
    }

    fn para(&self, p: Node) -> Para {
        let mut made = Para::default();
        if let Some(s) = child(p, "pPr") {
            made.set = self.set(s);
            made.level = number(s, "lvl").unwrap_or(0.).clamp(0., 8.) as u8;
        }
        let look = |r: Node| child(r, "rPr").map(|l| self.look(l)).unwrap_or_default();
        for r in elements(p) {
            match name(r) {
                "r" => {
                    let text =
                        child(r, "t").and_then(|t| t.text()).unwrap_or_default().replace(['\n', '\r'], " ").replace("_x000B_", &TURN.to_string());
                    made.push(&text, Arc::new(look(r)), Kind::Plain);
                }
                "br" => made.push(&TURN.to_string(), Arc::new(look(r)), Kind::Plain),
                "fld" => {
                    let text = child(r, "t").and_then(|t| t.text()).unwrap_or_default();
                    let text = if text.is_empty() { "‹#›" } else { text };
                    made.push(text, Arc::new(look(r)), Kind::Counted(said(r, "type").unwrap_or_default().into(), self.raw(r)));
                }
                "pPr" | "endParaRPr" => {}
                // A formula, and whatever may come: its letters are shown, and it stays as it is.
                _ => {
                    let text: String = r.descendants().filter(|t| name(*t) == "t").filter_map(|t| t.text()).collect();
                    let text = if text.trim().is_empty() { THING.to_string() } else { text };
                    made.push(&text, Arc::default(), Kind::Kept(self.raw(r)));
                }
            }
        }
        made.end = match child(p, "endParaRPr") {
            Some(e) => Arc::new(self.look(e)),
            None => made.runs.last().map(|r| r.look.clone()).unwrap_or_default(),
        };
        made
    }
}

fn count(kind: &str) -> Count {
    let marks = |k: &str| match k {
        k if k.ends_with("ParenBoth") => Marks::Both,
        k if k.ends_with("ParenR") => Marks::Close,
        k if k.ends_with("Plain") => Marks::None,
        _ => Marks::Stop,
    };
    let m = marks(kind);
    match kind {
        k if k.starts_with("alphaLc") => Count::Letters(m),
        k if k.starts_with("alphaUc") => Count::Capitals(m),
        k if k.starts_with("romanLc") => Count::Roman(m),
        k if k.starts_with("romanUc") => Count::RomanCapitals(m),
        k if k.starts_with("circle") => Count::Circle,
        k if k.starts_with("ea1Cht") || k.starts_with("ea1Chs") || k.starts_with("ea1Jpn") => Count::Han(m),
        _ => Count::Arabic(m),
    }
}

/// What `<a:bodyPr>` says. What it does not say is said by the layout.
#[derive(Clone, Debug, Default)]
pub struct RoomSays {
    pad: [Option<f32>; 4],
    anchor: Option<Anchor>,
    centred: Option<bool>,
    wraps: Option<bool>,
    fit: Option<Fit>,
    columns: Option<u8>,
    between: Option<f32>,
    way: Option<Way>,
    turn: Option<f32>,
    upright: Option<bool>,
    warp: Option<Option<Warp>>,
}

impl RoomSays {
    pub fn read(n: Node) -> Self {
        let fit = elements(n).find_map(|c| match name(c) {
            "noAutofit" => Some(Fit::None),
            "spAutoFit" => Some(Fit::Grow),
            "normAutofit" => Some(Fit::Shrink(part_of(c, "fontScale").unwrap_or(1.), part_of(c, "lnSpcReduction").unwrap_or(0.))),
            _ => None,
        });
        Self {
            anchor: anchor(said(n, "anchor")),
            between: length(n, "spcCol"),
            centred: is_on(n, "anchorCtr"),
            columns: number(n, "numCol").map(|c| c.clamp(1., 16.) as u8),
            fit,
            pad: ["lIns", "tIns", "rIns", "bIns"].map(|w| length(n, w)),
            turn: number(n, "rot").map(|r| r / 60000.),
            upright: is_on(n, "upright"),
            warp: child(n, "prstTxWarp").map(|w| {
                let prst = said(w, "prst").filter(|p| *p != "textNoShape")?;
                let by = w.descendants().filter(|g| name(*g) == "gd").find_map(|g| said(g, "fmla")?.strip_prefix("val ")?.trim().parse::<f32>().ok());
                // Those that follow a circle say with it where they begin.
                let by = by.filter(|_| !prst.contains("Arch") && !prst.contains("Circle") && !prst.contains("Button"));
                Some(Warp { by: by.map(|b| (b / 100_000.).clamp(0., 0.5)), name: prst.into() })
            }),
            way: said(n, "vert").map(way),
            wraps: said(n, "wrap").map(|w| w != "none"),
        }
    }

    pub fn over(&self, o: &Self) -> Self {
        let pad = [0, 1, 2, 3].map(|i| self.pad[i].or(o.pad[i]));
        macro_rules! or {
            ($($f:ident),*) => { Self { pad, $($f: self.$f.clone().or_else(|| o.$f.clone())),* } };
        }
        or!(anchor, centred, wraps, fit, columns, between, way, turn, upright, warp)
    }

    pub fn room(&self) -> Room {
        let u = Room::default();
        Room {
            anchor: self.anchor.unwrap_or(u.anchor),
            between: self.between.unwrap_or(u.between),
            centred: self.centred.unwrap_or(u.centred),
            columns: self.columns.unwrap_or(u.columns),
            fit: self.fit.unwrap_or(u.fit),
            pad: [0, 1, 2, 3].map(|i| self.pad[i].unwrap_or(u.pad[i])),
            turn: self.turn.unwrap_or(u.turn),
            upright: self.upright.unwrap_or(u.upright),
            warp: self.warp.clone().flatten(),
            way: self.way.unwrap_or(u.way),
            wraps: self.wraps.unwrap_or(u.wraps),
        }
    }
}

pub fn anchor(v: Option<&str>) -> Option<Anchor> {
    Some(match v? {
        "ctr" => Anchor::Middle,
        "b" => Anchor::Bottom,
        _ => Anchor::Top,
    })
}

pub fn way(v: &str) -> Way {
    match v {
        "vert" => Way::Right,
        "vert270" => Way::Left,
        "eaVert" | "mongolianVert" => Way::Down,
        "wordArtVert" | "wordArtVertRtl" => Way::Stacked,
        _ => Way::Across,
    }
}

/// Steps, and what is behind them.
pub fn over(a: &Levels, b: &Levels) -> Levels {
    std::array::from_fn(|i| Level { look: a[i].look.over(&b[i].look), set: a[i].set.over(&b[i].set) })
}

/// The words of a `<p:txBody>`, with the raw text of what it says of the room and the steps.
pub fn body(n: Node, says: &RoomSays, base: Arc<Levels>, hands: &Hands) -> Body {
    let raw = |w: &str| child(n, w).map(|c| hands.xml[c.range()].to_owned()).unwrap_or_default();
    let raw = Arc::new((raw("bodyPr"), raw("lstStyle")));
    Body { raw: Some(raw), ..Body::new(hands.paras(n), says.room(), base) }
}
