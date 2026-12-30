//! Pieces of a presentation, as a file says them. Each function changes only what is no longer as it was.

use std::sync::Arc;

use iceoff_office::package::{Relations, way};
use iceoff_office::raw::escaped;
use iceoff_office::tree::{El, Kid};
use iceoff_slides::{
    Align, Anchor, Base, Body, Caps, Colour, Count, Dash, Dot, End, Fill, Fit, Form, Gap, How, Kind, Line, Link, Look, Marks, Mod, OwnStep, Para,
    Place, Room, Run, Set, Shade, Shadow, Slot, TURN, Tile, Tip, Way,
};
use roxmltree::{Document, Node};

use crate::colour::EMU;
use crate::store::Store;
use crate::words::Hands;

pub const FILL: &str = "noFill|solidFill|gradFill|blipFill|pattFill|grpFill";
pub const DRAWN: &[&str] = &["xfrm", "custGeom|prstGeom", FILL, "ln", "effectLst|effectDag", "scene3d", "sp3d", "extLst"];
const LINE: &[&str] = &[FILL, "prstDash|custDash", "round|bevel|miter", "headEnd", "tailEnd", "extLst"];
const LETTERS: &[&str] = &[
    "ln",
    FILL,
    "effectLst|effectDag",
    "highlight",
    "uLnTx|uLn",
    "uFillTx|uFill",
    "latin",
    "ea",
    "cs",
    "sym",
    "hlinkClick",
    "hlinkMouseOver",
    "rtl",
    "extLst",
];
const PARA: &[&str] = &[
    "lnSpc",
    "spcBef",
    "spcAft",
    "buClrTx|buClr",
    "buSzTx|buSzPct|buSzPts",
    "buFontTx|buFont",
    "buNone|buAutoNum|buChar|buBlip",
    "tabLst",
    "defRPr",
    "extLst",
];
const ROOM: &[&str] = &["prstTxWarp", "noAutofit|normAutofit|spAutoFit", "scene3d", "sp3d|flatTx", "extLst"];
const EFFECTS: &[&str] = &["blur", "fillOverlay", "glow", "innerShdw", "outerShdw", "prstShdw", "reflection", "softEdge"];

pub fn emu(v: f32) -> String {
    ((f64::from(v) * f64::from(EMU)).round() as i64).to_string()
}

fn thousandths(v: f32) -> String {
    ((f64::from(v) * 100_000.).round() as i64).to_string()
}

fn degrees(v: f32) -> String {
    ((f64::from(v) * 60000.).round() as i64).to_string()
}

fn hundredths(v: f32) -> String {
    ((v * 100.).round() as i32).to_string()
}

fn on(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}

fn slot_name(s: Slot) -> String {
    match s {
        Slot::Text => "tx1",
        Slot::Ground => "bg1",
        Slot::Text2 => "tx2",
        Slot::Ground2 => "bg2",
        Slot::Dark => "dk1",
        Slot::Light => "lt1",
        Slot::Dark2 => "dk2",
        Slot::Light2 => "lt2",
        Slot::Link => "hlink",
        Slot::Seen => "folHlink",
        Slot::Given => "phClr",
        Slot::Accent(n) => return format!("accent{}", n + 1),
    }
    .to_owned()
}

pub fn colour(c: &Colour) -> El {
    let el = match c.base {
        Base::Slot(s) => El::new("a:schemeClr").saying("val", slot_name(s)),
        Base::Own([r, g, b]) => El::new("a:srgbClr").saying("val", format!("{r:02X}{g:02X}{b:02X}")),
    };
    el.holding(c.mods.iter().map(|(m, v)| {
        let turn = |n: &str| El::new(n).saying("val", ((f64::from(*v) * 21_600_000.).round() as i64).to_string());
        let part = |n: &str| El::new(n).saying("val", thousandths(*v));
        match m {
            Mod::Tint => part("a:tint"),
            Mod::Shade => part("a:shade"),
            Mod::Alpha => part("a:alpha"),
            Mod::AlphaMod => part("a:alphaMod"),
            Mod::AlphaOff => part("a:alphaOff"),
            Mod::Hue => turn("a:hue"),
            Mod::HueMod => part("a:hueMod"),
            Mod::HueOff => turn("a:hueOff"),
            Mod::Sat => part("a:sat"),
            Mod::SatMod => part("a:satMod"),
            Mod::SatOff => part("a:satOff"),
            Mod::Lum => part("a:lum"),
            Mod::LumMod => part("a:lumMod"),
            Mod::LumOff => part("a:lumOff"),
            Mod::Gray => El::new("a:gray"),
            Mod::Other => El::new("a:comp"),
            Mod::Inverse => El::new("a:inv"),
        }
    }))
}

fn holding(name: &str, c: &Colour) -> El {
    El::new(name).holding([colour(c)])
}

fn sides(name: &str, [l, t, r, b]: [f32; 4]) -> El {
    let mut e = El::new(name);
    for (n, v) in [("l", l), ("t", t), ("r", r), ("b", b)] {
        if v != 0. {
            e.say(n, thousandths(v));
        }
    }
    e
}

/// What a page is written with: the parts of the file, and what the page refers to.
pub struct Pen<'a, 'b> {
    pub store: &'a mut Store<'b>,
    pub part: String,
    pub ties: Relations,
    /// The part of each page, by its number.
    pub pages: &'a dyn Fn(u32) -> Option<String>,
    /// Numbers of pages, by their part.
    pub numbers: &'a dyn Fn(&str) -> Option<u32>,
}

impl Pen<'_, '_> {
    pub fn tie(&mut self, kind: &str, to: &str) -> String {
        self.ties.add(kind, to, &way(&self.part, to), false)
    }

    fn picture(&mut self, file: &Arc<Vec<u8>>) -> String {
        let part = self.store.picture(file, &self.ties);
        self.tie("image", &part)
    }

    /// A piece of the file is read as if it stood on this page.
    fn read<T>(&self, raw: &str, f: &dyn Fn(&Hands, Node) -> T) -> Option<T> {
        let mut root = El::new("p:w");
        root.kids.push(Kid::Raw(raw.into()));
        for (n, to) in crate::store::NAMES {
            root.say(&format!("xmlns:{n}"), to);
        }
        let text = root.write();
        let d = Document::parse(&text).ok()?;
        let pictures = |id: &str| self.ties.get(id).filter(|r| !r.outside).and_then(|r| self.store.part(&r.to)).map(Arc::new);
        let link = |n: Node| crate::read::link(n, &self.ties, self.numbers);
        let hands = Hands { link: &link, pictures: &pictures, xml: &text };
        Some(f(&hands, d.root_element().first_element_child()?))
    }

    fn blip(&mut self, t: &Tile) -> El {
        let mut b = El::new("a:blip").saying("r:embed", self.picture(&t.file));
        if t.cover < 1. {
            b = b.holding([El::new("a:alphaModFix").saying("amt", thousandths(t.cover))]);
        }
        b
    }

    /// A picture as a fill, under its own name or that of a picture on the page.
    pub fn tile(&mut self, name: &str, t: &Tile) -> El {
        let mut made = El::new(name).holding([self.blip(t)]);
        if t.crop != [0.; 4] {
            made = made.holding([sides("a:srcRect", t.crop)]);
        }
        let laid = match &t.laid {
            Some(l) => El::new("a:tile")
                .saying("tx", emu(l.off.0))
                .saying("ty", emu(l.off.1))
                .saying("sx", thousandths(l.size.0))
                .saying("sy", thousandths(l.size.1))
                .saying(
                    "flip",
                    match l.turned {
                        (true, true) => "xy",
                        (true, _) => "x",
                        (_, true) => "y",
                        _ => "none",
                    },
                )
                .saying("algn", "tl"),
            None => El::new("a:stretch").holding([sides("a:fillRect", t.inset)]),
        };
        made.holding([laid])
    }

    pub fn fill(&mut self, f: &Fill) -> El {
        match f {
            Fill::None => El::new("a:noFill"),
            Fill::Group => El::new("a:grpFill"),
            Fill::Solid(c) => holding("a:solidFill", c),
            Fill::Pattern(n, a, b) => El::new("a:pattFill").saying("prst", n).holding([holding("a:fgClr", a), holding("a:bgClr", b)]),
            Fill::Picture(t) => self.tile("a:blipFill", t),
            Fill::Blend(b) => {
                let stops = b.stops.iter().map(|(at, c)| El::new("a:gs").saying("pos", thousandths(*at)).holding([colour(c)]));
                let around = |[l, t, r, b]: [f32; 4]| sides("a:fillToRect", [l, t, 1. - r, 1. - b]);
                let how = match b.how {
                    How::Line(a, bent) => El::new("a:lin").saying("ang", degrees(a)).saying("scaled", on(bent)),
                    How::Round(at) => El::new("a:path").saying("path", "circle").holding([around(at)]),
                    How::Square(at) => El::new("a:path").saying("path", "rect").holding([around(at)]),
                };
                El::new("a:gradFill").saying("rotWithShape", on(b.turns)).holding([El::new("a:gsLst").holding(stops), how])
            }
        }
    }

    /// `<a:ln>` with what is new about a line.
    pub fn line(&mut self, el: &mut El, was: Option<&Line>, now: &Line) {
        let is = |f: &dyn Fn(&Line) -> bool| was.is_some_and(f);
        if !is(&|w| w.wide == now.wide) {
            el.say("w", emu(now.wide));
        }
        if !is(&|w| w.round == now.round) {
            el.say("cap", if now.round { "rnd" } else { "flat" });
        }
        if !is(&|w| w.double == now.double) {
            el.say("cmpd", if now.double { "dbl" } else { "sng" });
        }
        if !is(&|w| w.fill == now.fill) {
            let f = self.fill(&now.fill);
            el.put(LINE, f);
        }
        if !is(&|w| w.dash == now.dash) {
            el.put(LINE, El::new("a:prstDash").saying("val", dash(now.dash)));
        }
        for (i, n) in ["a:headEnd", "a:tailEnd"].into_iter().enumerate() {
            if !is(&|w| w.ends[i] == now.ends[i]) {
                el.put(LINE, tip(n, now.ends[i]));
            }
        }
    }

    pub fn link(&mut self, name: &str, l: &Link) -> El {
        let jump = |w: &str| (String::new(), format!("ppaction://hlinkshowjump?jump={w}"));
        let (id, action) = match l {
            Link::Web(to) => (self.ties.add("hyperlink", to, to, true), String::new()),
            Link::Page(n) => match (self.pages)(*n) {
                Some(p) => (self.tie("slide", &p), "ppaction://hlinksldjump".to_owned()),
                None => (String::new(), "ppaction://noaction".to_owned()),
            },
            Link::Next => jump("nextslide"),
            Link::Back => jump("previousslide"),
            Link::First => jump("firstslide"),
            Link::Last => jump("lastslide"),
            Link::End => jump("endshow"),
            Link::Other(a) => (String::new(), a.to_string()),
        };
        let mut e = El::new(name).saying("r:id", id);
        if !action.is_empty() {
            e.say("action", action);
        }
        e
    }

    /// How letters look, under one of the names that says so.
    fn look(&mut self, name: &str, now: &Look) -> El {
        let raw = now.raw.as_deref().and_then(|r| Some((El::parse(r)?.called(name), self.read(r, &|h, n| h.look(n))?)));
        let (mut el, was) = raw.unwrap_or_else(|| (El::new(&format!("a:{name}")), Look::default()));
        macro_rules! new {
            ($f:ident) => {
                was.$f != now.$f
            };
        }
        if new!(size) {
            el.say_or_not("sz", now.size.map(hundredths));
        }
        if new!(bold) {
            el.say_or_not("b", now.bold.map(on));
        }
        if new!(italic) {
            el.say_or_not("i", now.italic.map(on));
        }
        if new!(under) {
            el.say_or_not("u", now.under.map(|u| if u { "sng" } else { "none" }));
        }
        if new!(strike) {
            el.say_or_not("strike", now.strike.map(|u| if u { "sngStrike" } else { "noStrike" }));
        }
        if new!(lift) {
            el.say_or_not("baseline", now.lift.map(thousandths));
        }
        if new!(apart) {
            el.say_or_not("spc", now.apart.map(hundredths));
        }
        if new!(caps) {
            let say = |c| match c {
                Caps::None => "none",
                Caps::Small => "small",
                Caps::All => "all",
            };
            el.say_or_not("cap", now.caps.map(say));
        }
        if new!(ink) {
            match &now.ink {
                Some(f) => {
                    let f = self.fill(f);
                    el.put(LETTERS, f);
                }
                None => el.drop(&FILL.split('|').collect::<Vec<_>>()),
            }
        }
        if new!(mark) {
            match &now.mark {
                Some(c) => {
                    el.put(LETTERS, holding("a:highlight", c));
                }
                None => el.drop(&["highlight"]),
            }
        }
        for (new, name, font) in [(new!(latin), "a:latin", &now.latin), (new!(east), "a:ea", &now.east)] {
            match font {
                Some(f) if new => {
                    el.put(LETTERS, El::new(name).saying("typeface", f));
                }
                None if new => el.drop(&[&name[2..]]),
                _ => {}
            }
        }
        if new!(link) {
            match now.link.as_deref() {
                Some(l) => {
                    let l = self.link("a:hlinkClick", l);
                    el.put(LETTERS, l);
                }
                None => el.drop(&["hlinkClick"]),
            }
        }
        el
    }

    fn set(&mut self, p: &Para) -> Option<El> {
        let now = &p.set;
        let raw = now.raw.as_deref().and_then(|r| Some((El::parse(r)?, self.read(r, &|h, n| h.set(n))?)));
        let (mut el, was) = raw.unwrap_or_else(|| (El::new("a:pPr"), Set::default()));
        if el.said("lvl").and_then(|l| l.parse().ok()).unwrap_or(0) != p.level {
            el.say_or_not("lvl", (p.level > 0).then(|| p.level.to_string()));
        }
        for (was, now, name) in
            [(was.left, now.left, "marL"), (was.right, now.right, "marR"), (was.first, now.first, "indent"), (was.step, now.step, "defTabSz")]
        {
            if was != now {
                el.say_or_not(name, now.map(emu));
            }
        }
        if was.align != now.align {
            el.say_or_not("algn", now.align.map(align));
        }
        if was.backward != now.backward {
            el.say_or_not("rtl", now.backward.map(on));
        }
        for (was, now, name) in [(was.line, now.line, "a:lnSpc"), (was.before, now.before, "a:spcBef"), (was.after, now.after, "a:spcAft")] {
            if was == now {
                continue;
            }
            match now {
                Some(Gap::Part(v)) => el.put(PARA, El::new(name).holding([El::new("a:spcPct").saying("val", thousandths(v))])),
                Some(Gap::Points(v)) => el.put(PARA, El::new(name).holding([El::new("a:spcPts").saying("val", hundredths(v))])),
                None => {
                    el.drop(&[&name[2..]]);
                    &mut el
                }
            };
        }
        if was.dot_ink != now.dot_ink {
            match &now.dot_ink {
                Some(Some(c)) => el.put(PARA, holding("a:buClr", c)),
                Some(None) => el.put(PARA, El::new("a:buClrTx")),
                None => {
                    el.drop(&["buClr", "buClrTx"]);
                    &mut el
                }
            };
        }
        if was.dot_size != now.dot_size {
            match now.dot_size {
                Some(Gap::Part(v)) => el.put(PARA, El::new("a:buSzPct").saying("val", thousandths(v))),
                Some(Gap::Points(v)) => el.put(PARA, El::new("a:buSzPts").saying("val", hundredths(v))),
                None => {
                    el.drop(&["buSzTx", "buSzPct", "buSzPts"]);
                    &mut el
                }
            };
        }
        if was.dot_font != now.dot_font {
            match &now.dot_font {
                Some(Some(f)) => el.put(PARA, El::new("a:buFont").saying("typeface", f)),
                Some(None) => el.put(PARA, El::new("a:buFontTx")),
                None => {
                    el.drop(&["buFont", "buFontTx"]);
                    &mut el
                }
            };
        }
        if was.dot != now.dot {
            let new = now.dot.as_ref().map(|d| match d {
                Dot::None => El::new("a:buNone"),
                Dot::Sign(s) => El::new("a:buChar").saying("char", s),
                Dot::Count(c, from) => {
                    let mut e = El::new("a:buAutoNum").saying("type", count(*c));
                    if *from > 1 {
                        e.say("startAt", from.to_string());
                    }
                    e
                }
                Dot::Picture(f) => El::new("a:buBlip").holding([El::new("a:blip").saying("r:embed", self.picture(f))]),
            });
            match new {
                Some(n) => {
                    el.put(PARA, n);
                }
                None => el.drop(&["buNone", "buAutoNum", "buChar", "buBlip"]),
            }
        }
        if was.tabs != now.tabs {
            match &now.tabs {
                Some(t) => {
                    let one = |(at, a): &(f32, Align)| {
                        El::new("a:tab").saying("pos", emu(*at)).saying(
                            "algn",
                            match a {
                                Align::Middle => "ctr",
                                Align::Right => "r",
                                _ => "l",
                            },
                        )
                    };
                    el.put(PARA, El::new("a:tabLst").holding(t.iter().map(one)));
                }
                None => el.drop(&["tabLst"]),
            }
        }
        (!el.says.is_empty() || !el.kids.is_empty()).then_some(el)
    }

    fn para(&mut self, p: &Para) -> El {
        let mut made = El::new("a:p").holding(self.set(p));
        let mut at = 0;
        for r in &p.runs {
            let text = &p.text[at..at + r.len];
            at += r.len;
            self.run(&mut made, text, r);
        }
        let own_end = p.end.raw.as_deref().and_then(El::parse).is_some_and(|e| e.is("endParaRPr"));
        if p.runs.is_empty() || own_end {
            // A link is nothing that the end of a paragraph has.
            let mut end = self.look("endParaRPr", &Look { link: None, ..(*p.end).clone() });
            end.drop(&["hlinkClick", "hlinkMouseOver"]);
            if !end.says.is_empty() || !end.kids.is_empty() {
                made = made.holding([end]);
            }
        }
        made
    }

    fn run(&mut self, to: &mut El, text: &str, r: &Run) {
        match &r.kind {
            Kind::Kept(raw) => to.kids.push(Kid::Raw(raw.clone())),
            Kind::Counted(_, raw) => {
                let Some(mut f) = El::parse(raw) else { return };
                let look = self.look("rPr", &r.look);
                f.put(&["rPr", "pPr", "t"], look);
                to.kids.push(Kid::El(f));
            }
            Kind::Plain => {
                let look = self.look("rPr", &r.look);
                for (i, piece) in text.split(TURN).enumerate() {
                    if i > 0 {
                        to.kids.push(Kid::El(El::new("a:br").holding([look.clone()])));
                    }
                    if !piece.is_empty() {
                        let mut t = El::new("a:t");
                        t.kids.push(Kid::Raw(escaped(piece).into()));
                        to.kids.push(Kid::El(El::new("a:r").holding([look.clone(), t])));
                    }
                }
            }
        }
    }

    /// The words in a shape or a cell. `el` is what the file has of them.
    pub fn body(&mut self, el: &mut El, was: Option<&Body>, now: &Body, in_cell: bool) {
        const ORDER: &[&str] = &["bodyPr", "lstStyle", "p"];
        let has = was.filter(|_| el.child("p").is_some());
        room(el.need(ORDER, "a:bodyPr"), was.map(|b| &b.room), &now.room, in_cell);
        el.need(ORDER, "a:lstStyle");
        let old: Vec<El> = el.els().filter(|e| e.is("p")).cloned().collect();
        el.drop(&["p"]);
        for (i, p) in now.paras.iter().enumerate() {
            let same = has.filter(|h| h.paras.len() == old.len()).and_then(|h| {
                let is = |w: &Arc<Para>| Arc::ptr_eq(w, p) || w == p;
                let here = h.paras.get(i).is_some_and(is).then_some(i);
                here.or_else(|| h.paras.iter().position(is)).map(|i| old[i].clone())
            });
            let new = match same {
                Some(s) => s,
                None => self.para(p),
            };
            el.kids.push(Kid::El(new));
        }
    }
}

fn align(a: Align) -> &'static str {
    match a {
        Align::Left => "l",
        Align::Middle => "ctr",
        Align::Right => "r",
        Align::Both => "just",
    }
}

fn dash(d: Dash) -> &'static str {
    match d {
        Dash::Solid => "solid",
        Dash::Dot => "dot",
        Dash::Dash => "dash",
        Dash::Long => "lgDash",
        Dash::DashDot => "dashDot",
        Dash::LongDot => "lgDashDot",
        Dash::LongDotDot => "lgDashDotDot",
        Dash::SmallDot => "sysDot",
        Dash::SmallDash => "sysDash",
        Dash::SmallDashDot => "sysDashDot",
        Dash::SmallDashDotDot => "sysDashDotDot",
    }
}

fn tip(name: &str, (tip, wide, long): End) -> El {
    let size = |s: u8| ["sm", "med", "lg"][usize::from(s).min(2)];
    let kind = match tip {
        Tip::None => return El::new(name).saying("type", "none"),
        Tip::Arrow => "triangle",
        Tip::Open => "arrow",
        Tip::Stealth => "stealth",
        Tip::Diamond => "diamond",
        Tip::Oval => "oval",
    };
    El::new(name).saying("type", kind).saying("w", size(wide)).saying("len", size(long))
}

fn count(c: Count) -> String {
    let marks = |m| match m {
        Marks::None => "Plain",
        Marks::Stop => "Period",
        Marks::Close => "ParenR",
        Marks::Both => "ParenBoth",
    };
    // Letters without anything around them are nothing a file knows.
    let around = |m| if m == Marks::None { "Period" } else { marks(m) };
    match c {
        Count::Arabic(m) => format!("arabic{}", marks(m)),
        Count::Letters(m) => format!("alphaLc{}", around(m)),
        Count::Capitals(m) => format!("alphaUc{}", around(m)),
        Count::Roman(m) => format!("romanLc{}", around(m)),
        Count::RomanCapitals(m) => format!("romanUc{}", around(m)),
        Count::Han(Marks::None) => "ea1ChtPlain".into(),
        Count::Han(_) => "ea1ChtPeriod".into(),
        Count::Circle => "circleNumDbPlain".into(),
    }
}

fn anchor(a: Anchor) -> &'static str {
    match a {
        Anchor::Top => "t",
        Anchor::Middle => "ctr",
        Anchor::Bottom => "b",
    }
}

fn way_name(w: Way) -> &'static str {
    match w {
        Way::Across => "horz",
        Way::Right => "vert",
        Way::Left => "vert270",
        Way::Down => "eaVert",
        Way::Stacked => "wordArtVert",
    }
}

/// `<a:bodyPr>`. In a table most of it is said by the cell.
fn room(el: &mut El, was: Option<&Room>, now: &Room, in_cell: bool) {
    if in_cell {
        return;
    }
    let usual = Room::default();
    let was = was.unwrap_or(&usual);
    for (i, n) in ["lIns", "tIns", "rIns", "bIns"].into_iter().enumerate() {
        if was.pad[i] != now.pad[i] {
            el.say(n, emu(now.pad[i]));
        }
    }
    if was.anchor != now.anchor {
        el.say("anchor", anchor(now.anchor));
    }
    if was.centred != now.centred {
        el.say("anchorCtr", on(now.centred));
    }
    if was.wraps != now.wraps {
        el.say("wrap", if now.wraps { "square" } else { "none" });
    }
    if was.columns != now.columns {
        el.say("numCol", now.columns.to_string());
    }
    if was.between != now.between {
        el.say("spcCol", emu(now.between));
    }
    if was.way != now.way {
        el.say("vert", way_name(now.way));
    }
    if was.turn != now.turn {
        el.say("rot", degrees(now.turn));
    }
    if was.upright != now.upright {
        el.say("upright", on(now.upright));
    }
    if was.fit != now.fit {
        el.put(
            ROOM,
            match now.fit {
                Fit::None => El::new("a:noAutofit"),
                Fit::Grow => El::new("a:spAutoFit"),
                Fit::Shrink(size, line) => {
                    let mut e = El::new("a:normAutofit");
                    if size < 1. {
                        e.say("fontScale", thousandths(size));
                    }
                    if line > 0. {
                        e.say("lnSpcReduction", thousandths(line));
                    }
                    e
                }
            },
        );
    }
    if was.warp != now.warp {
        let name = now.warp.as_ref().map_or("textNoShape", |w| &w.name);
        let mut by = El::new("a:avLst");
        if let Some(v) = now.warp.as_ref().and_then(|w| w.by) {
            by = by.holding([El::new("a:gd").saying("name", "adj").saying("fmla", format!("val {}", thousandths(v)))]);
        }
        el.put(ROOM, El::new("a:prstTxWarp").saying("prst", name).holding([by]));
    }
}

/// What a cell says of the room for its words.
pub fn cell_room(el: &mut El, was: Option<&Room>, now: &Room) {
    let usual = Room::default();
    let was = was.unwrap_or(&usual);
    for (i, n) in ["marL", "marT", "marR", "marB"].into_iter().enumerate() {
        if was.pad[i] != now.pad[i] {
            el.say(n, emu(now.pad[i]));
        }
    }
    if was.anchor != now.anchor {
        el.say("anchor", anchor(now.anchor));
    }
    if was.centred != now.centred {
        el.say("anchorCtr", on(now.centred));
    }
    if was.way != now.way {
        el.say("vert", way_name(now.way));
    }
}

pub fn shadow(sp: &mut El, now: Option<&Shadow>) {
    let el = sp.need(DRAWN, "a:effectLst");
    let Some(s) = now else { return el.drop(&["outerShdw"]) };
    let far = s.by.0.hypot(s.by.1);
    let way = s.by.1.atan2(s.by.0).to_degrees().rem_euclid(360.);
    let new = El::new("a:outerShdw")
        .saying("blurRad", emu(s.blur))
        .saying("dist", emu(far))
        .saying("dir", degrees(way))
        .saying("sx", thousandths(s.size.0))
        .saying("sy", thousandths(s.size.1))
        .saying("algn", "ctr")
        .saying("rotWithShape", "0")
        .holding([colour(&s.ink)]);
    el.put(EFFECTS, new);
}

pub fn form(f: &Form) -> El {
    let guide = |n: &str, v: &str| El::new("a:gd").saying("name", n).saying("fmla", v);
    let own = match f {
        Form::Named(n, by) => {
            let by = by.iter().map(|(n, v)| guide(n, &format!("val {}", v.round() as i64)));
            return El::new("a:prstGeom").saying("prst", n).holding([El::new("a:avLst").holding(by)]);
        }
        Form::Own(o) => o,
    };
    let point = |x: &str, y: &str| El::new("a:pt").saying("x", x).saying("y", y);
    let paths = own.paths.iter().map(|p| {
        let mut e = El::new("a:path").saying("w", format!("{:.0}", p.size.0)).saying("h", format!("{:.0}", p.size.1));
        let shade = match p.shade {
            Shade::Plain => None,
            Shade::None => Some("none"),
            Shade::Lighter => Some("lighten"),
            Shade::Light => Some("lightenLess"),
            Shade::Darker => Some("darken"),
            Shade::Dark => Some("darkenLess"),
        };
        e.say_or_not("fill", shade);
        e.say_or_not("stroke", p.bare.then_some("0"));
        e.holding(p.steps.iter().map(|s| match s {
            OwnStep::Go([x, y]) => El::new("a:moveTo").holding([point(x, y)]),
            OwnStep::Line([x, y]) => El::new("a:lnTo").holding([point(x, y)]),
            OwnStep::Bend(p) => El::new("a:quadBezTo").holding(p.chunks(2).map(|p| point(&p[0], &p[1]))),
            OwnStep::Curve(p) => El::new("a:cubicBezTo").holding(p.chunks(2).map(|p| point(&p[0], &p[1]))),
            OwnStep::Arc([w, h, from, by]) => El::new("a:arcTo").saying("wR", w).saying("hR", h).saying("stAng", from).saying("swAng", by),
            OwnStep::Close => El::new("a:close"),
        }))
    });
    let mut made = El::new("a:custGeom").holding([
        El::new("a:avLst"),
        El::new("a:gdLst").holding(own.guides.iter().map(|(n, v)| guide(n, v))),
        El::new("a:ahLst"),
        El::new("a:cxnLst"),
    ]);
    if let Some([l, t, r, b]) = &own.words {
        made = made.holding([El::new("a:rect").saying("l", l).saying("t", t).saying("r", r).saying("b", b)]);
    }
    made.holding([El::new("a:pathLst").holding(paths)])
}

/// `<a:xfrm>`, with what it says of the space inside a group left as it is.
pub fn place(el: &mut El, was: Option<Place>, p: Place) {
    const ORDER: &[&str] = &["off", "ext", "chOff", "chExt"];
    let is = |f: &dyn Fn(Place) -> bool| was.is_some_and(f);
    if !is(&|w| w.turn == p.turn) {
        el.say_or_not("rot", (p.turn != 0.).then(|| degrees(p.turn)));
    }
    if !is(&|w| w.over == p.over) {
        el.say_or_not("flipH", p.over.0.then_some("1"));
        el.say_or_not("flipV", p.over.1.then_some("1"));
    }
    if !is(&|w| (w.x, w.y) == (p.x, p.y)) || el.child("off").is_none() {
        el.put(ORDER, El::new("a:off").saying("x", emu(p.x)).saying("y", emu(p.y)));
    }
    if !is(&|w| (w.w, w.h) == (p.w, p.h)) || el.child("ext").is_none() {
        el.put(ORDER, El::new("a:ext").saying("cx", emu(p.w)).saying("cy", emu(p.h)));
    }
}

pub fn inner(el: &mut El, [x, y, w, h]: [f32; 4]) {
    const ORDER: &[&str] = &["off", "ext", "chOff", "chExt"];
    el.put(ORDER, El::new("a:chOff").saying("x", emu(x)).saying("y", emu(y)));
    el.put(ORDER, El::new("a:chExt").saying("cx", emu(w)).saying("cy", emu(h)));
}
