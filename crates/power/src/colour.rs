//! Colours, fills and lines, as the files of Office say them.

use std::sync::Arc;

use iceoff_office::{child, said};
use iceoff_slides::{Base, Blend, Colour, Dash, End, Fill, How, Laid, Line, Mod, Shadow, Slot, Tile, Tip};
use roxmltree::Node;

/// So many of a file's units are one point.
pub const EMU: f32 = 12700.;

pub fn name<'a>(n: Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

pub fn elements<'a, 'i>(n: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(Node::is_element)
}

pub fn number(n: Node, what: &str) -> Option<f32> {
    said(n, what)?.trim().parse().ok()
}

/// A length, in points.
pub fn length(n: Node, what: &str) -> Option<f32> {
    let v = said(n, what)?.trim();
    // Some files say it with a unit.
    for (unit, by) in [("pt", 1.), ("in", 72.), ("cm", 72. / 2.54), ("mm", 72. / 25.4), ("pc", 12.), ("pi", 12.)] {
        if let Some(v) = v.strip_suffix(unit) {
            return v.parse::<f32>().ok().map(|v| v * by);
        }
    }
    v.parse::<f64>().ok().map(|v| (v / f64::from(EMU)) as f32)
}

/// `50000` or `50%`: a half.
pub fn part(v: &str) -> Option<f32> {
    match v.trim().strip_suffix('%') {
        Some(v) => v.parse::<f32>().ok().map(|v| v / 100.),
        None => v.trim().parse::<f32>().ok().map(|v| v / 100_000.),
    }
}

pub fn part_of(n: Node, what: &str) -> Option<f32> {
    said(n, what).and_then(part)
}

pub fn is_on(n: Node, what: &str) -> Option<bool> {
    said(n, what).map(|v| matches!(v, "1" | "true" | "on"))
}

pub fn slot(name: &str) -> Option<Slot> {
    Some(match name {
        "tx1" => Slot::Text,
        "bg1" => Slot::Ground,
        "tx2" => Slot::Text2,
        "bg2" => Slot::Ground2,
        "dk1" => Slot::Dark,
        "lt1" => Slot::Light,
        "dk2" => Slot::Dark2,
        "lt2" => Slot::Light2,
        "hlink" => Slot::Link,
        "folHlink" => Slot::Seen,
        "phClr" => Slot::Given,
        a => Slot::Accent(a.strip_prefix("accent")?.parse::<u8>().ok()?.checked_sub(1).filter(|n| *n < 6)?),
    })
}

pub fn slot_name(s: Slot) -> &'static str {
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
        Slot::Accent(n) => ["accent1", "accent2", "accent3", "accent4", "accent5", "accent6"][usize::from(n.min(5))],
    }
}

fn hex(v: &str) -> Option<[u8; 3]> {
    let n = u32::from_str_radix(v.get(v.len().checked_sub(6)?..)?, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// The names that Office gives to colours, those that are met in files.
fn preset(name: &str) -> [u8; 3] {
    let n: u32 = match name {
        "white" => 0xff_ffff,
        "red" => 0xff_0000,
        "green" => 0x00_8000,
        "lime" => 0x00_ff00,
        "blue" => 0x00_00ff,
        "yellow" => 0xff_ff00,
        "cyan" | "aqua" => 0x00_ffff,
        "magenta" | "fuchsia" => 0xff_00ff,
        "gray" | "grey" => 0x80_8080,
        "silver" => 0xc0_c0c0,
        "ltGray" | "lightGray" | "lightGrey" => 0xd3_d3d3,
        "dkGray" | "darkGray" | "darkGrey" => 0xa9_a9a9,
        "navy" => 0x00_0080,
        "maroon" => 0x80_0000,
        "purple" => 0x80_0080,
        "teal" => 0x00_8080,
        "olive" => 0x80_8000,
        "orange" => 0xff_a500,
        "pink" => 0xff_c0cb,
        "brown" => 0xa5_2a2a,
        "gold" => 0xff_d700,
        "tomato" => 0xff_6347,
        "coral" => 0xff_7f50,
        "crimson" => 0xdc_143c,
        "indigo" => 0x4b_0082,
        "violet" => 0xee_82ee,
        "skyBlue" => 0x87_ceeb,
        "steelBlue" => 0x46_82b4,
        "royalBlue" => 0x41_69e1,
        "cornflowerBlue" => 0x64_95ed,
        "dkBlue" | "darkBlue" => 0x00_008b,
        "ltBlue" | "lightBlue" => 0xad_d8e6,
        "dkGreen" | "darkGreen" => 0x00_6400,
        "ltGreen" | "lightGreen" => 0x90_ee90,
        "dkRed" | "darkRed" => 0x8b_0000,
        "dkOrange" | "darkOrange" => 0xff_8c00,
        "beige" => 0xf5_f5dc,
        "ivory" => 0xff_fff0,
        "khaki" => 0xf0_e68c,
        "turquoise" => 0x40_e0d0,
        "salmon" => 0xfa_8072,
        "chocolate" => 0xd2_691e,
        "whiteSmoke" => 0xf5_f5f5,
        "aliceBlue" => 0xf0_f8ff,
        _ => 0,
    };
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// `<a:schemeClr val="accent1"><a:lumMod val="75000"/></a:schemeClr>`
pub fn colour(n: Node) -> Option<Colour> {
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let base = match name(n) {
        "srgbClr" => Base::Own(hex(said(n, "val")?)?),
        "schemeClr" => Base::Slot(slot(said(n, "val")?)?),
        "sysClr" => Base::Own(said(n, "lastClr").and_then(hex).unwrap_or(match said(n, "val") {
            Some("window") => [255; 3],
            _ => [0; 3],
        })),
        "prstClr" => Base::Own(preset(said(n, "val")?)),
        "scrgbClr" => {
            let one = |w| {
                let v = part_of(n, w).unwrap_or(0.).clamp(0., 1.);
                byte(if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 })
            };
            Base::Own([one("r"), one("g"), one("b")])
        }
        "hslClr" => {
            let hsl = [number(n, "hue").unwrap_or(0.) / 21_600_000., part_of(n, "sat").unwrap_or(0.), part_of(n, "lum").unwrap_or(0.)];
            Base::Own(iceoff_slides::Ink::from_hsl(hsl, 1.).bytes())
        }
        _ => return None,
    };
    let mods = elements(n).filter_map(|m| {
        let how = match name(m) {
            "tint" => Mod::Tint,
            "shade" => Mod::Shade,
            "alpha" => Mod::Alpha,
            "alphaMod" => Mod::AlphaMod,
            "alphaOff" => Mod::AlphaOff,
            "hue" => return Some((Mod::Hue, number(m, "val")? / 21_600_000.)),
            "hueMod" => Mod::HueMod,
            "hueOff" => return Some((Mod::HueOff, number(m, "val")? / 21_600_000.)),
            "sat" => Mod::Sat,
            "satMod" => Mod::SatMod,
            "satOff" => Mod::SatOff,
            "lum" => Mod::Lum,
            "lumMod" => Mod::LumMod,
            "lumOff" => Mod::LumOff,
            "gray" => return Some((Mod::Gray, 1.)),
            "comp" => return Some((Mod::Other, 1.)),
            "inv" => return Some((Mod::Inverse, 1.)),
            _ => return None,
        };
        Some((how, part_of(m, "val")?))
    });
    Some(Colour { base, mods: mods.collect() })
}

/// The colour right inside an element.
pub fn colour_in(n: Node) -> Option<Colour> {
    elements(n).find_map(colour)
}

/// A picture, by the name an element gives for it.
pub type Pictures<'a> = &'a dyn Fn(&str) -> Option<Arc<Vec<u8>>>;

fn sides(n: Option<Node>) -> [f32; 4] {
    n.map_or([0.; 4], |n| ["l", "t", "r", "b"].map(|s| part_of(n, s).unwrap_or(0.)))
}

pub fn tile(n: Node, pictures: Pictures) -> Option<Tile> {
    let blip = child(n, "blip")?;
    let file = pictures(said(blip, "embed").or_else(|| said(blip, "link"))?)?;
    let cover = child(blip, "alphaModFix").and_then(|a| part_of(a, "amt")).unwrap_or(1.);
    let laid = child(n, "tile").map(|t| Laid {
        off: (length(t, "tx").unwrap_or(0.), length(t, "ty").unwrap_or(0.)),
        size: (part_of(t, "sx").unwrap_or(1.), part_of(t, "sy").unwrap_or(1.)),
        turned: match said(t, "flip") {
            Some("x") => (true, false),
            Some("y") => (false, true),
            Some("xy") => (true, true),
            _ => (false, false),
        },
    });
    let inset = sides(child(n, "stretch").and_then(|s| child(s, "fillRect")));
    Some(Tile { cover, crop: sides(child(n, "srcRect")), file, inset, laid })
}

/// What an element such as `<a:solidFill>` says, or nothing if it is no such one.
pub fn fill(n: Node, pictures: Pictures) -> Option<Fill> {
    Some(match name(n) {
        "noFill" => Fill::None,
        "solidFill" => Fill::Solid(colour_in(n)?),
        "grpFill" => Fill::Group,
        "blipFill" => Fill::Picture(Arc::new(tile(n, pictures)?)),
        "pattFill" => {
            let of = |w: &str| child(n, w).and_then(colour_in);
            Fill::Pattern(
                said(n, "prst").unwrap_or("pct50").into(),
                of("fgClr").unwrap_or_else(|| Slot::Text.into()),
                of("bgClr").unwrap_or_else(|| Slot::Ground.into()),
            )
        }
        "gradFill" => {
            let mut stops: Vec<(f32, Colour)> =
                child(n, "gsLst").map(|l| elements(l).filter_map(|g| Some((part_of(g, "pos")?, colour_in(g)?))).collect()).unwrap_or_default();
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            match stops.len() {
                0 => return None,
                1 => return Some(Fill::Solid(stops.remove(0).1)),
                _ => {}
            }
            let around = |p: Node| {
                let [l, t, r, b] = sides(child(p, "fillToRect"));
                [l, t, 1. - r, 1. - b]
            };
            let how = match (child(n, "lin"), child(n, "path")) {
                (_, Some(p)) if said(p, "path") == Some("circle") => How::Round(around(p)),
                (_, Some(p)) => How::Square(around(p)),
                (Some(l), _) => How::Line(number(l, "ang").unwrap_or(0.) / 60000., is_on(l, "scaled").unwrap_or(false)),
                _ => How::Line(0., false),
            };
            Fill::Blend(Arc::new(Blend { how, stops, turns: is_on(n, "rotWithShape").unwrap_or(true) }))
        }
        _ => return None,
    })
}

pub fn fill_in(n: Node, pictures: Pictures) -> Option<Fill> {
    elements(n).find_map(|c| fill(c, pictures))
}

/// What is said of a line. Where nothing is said it is like the one behind it.
#[derive(Clone, Debug, Default)]
pub struct LineSays {
    pub wide: Option<f32>,
    pub fill: Option<Fill>,
    pub dash: Option<Dash>,
    pub round: Option<bool>,
    pub ends: [Option<End>; 2],
    pub double: Option<bool>,
}

impl LineSays {
    pub fn read(n: Node, pictures: Pictures) -> Self {
        let end = |w: &str| {
            child(n, w).map(|e| {
                let size = |v: Option<&str>| match v {
                    Some("sm") => 0,
                    Some("lg") => 2,
                    _ => 1,
                };
                let tip = match said(e, "type") {
                    Some("triangle") => Tip::Arrow,
                    Some("arrow") => Tip::Open,
                    Some("stealth") => Tip::Stealth,
                    Some("diamond") => Tip::Diamond,
                    Some("oval") => Tip::Oval,
                    _ => Tip::None,
                };
                (tip, size(said(e, "w")), size(said(e, "len")))
            })
        };
        let dash = child(n, "prstDash").and_then(|d| said(d, "val")).map(|v| match v {
            "dot" => Dash::Dot,
            "dash" => Dash::Dash,
            "lgDash" => Dash::Long,
            "dashDot" => Dash::DashDot,
            "lgDashDot" => Dash::LongDot,
            "lgDashDotDot" => Dash::LongDotDot,
            "sysDot" => Dash::SmallDot,
            "sysDash" => Dash::SmallDash,
            "sysDashDot" => Dash::SmallDashDot,
            "sysDashDotDot" => Dash::SmallDashDotDot,
            _ => Dash::Solid,
        });
        Self {
            dash: dash.or_else(|| child(n, "custDash").map(|_| Dash::Dash)),
            double: said(n, "cmpd").map(|c| c != "sng"),
            ends: [end("headEnd"), end("tailEnd")],
            fill: fill_in(n, pictures),
            round: said(n, "cap").map(|c| c == "rnd"),
            wide: length(n, "w"),
        }
    }

    pub fn over(&self, o: &Self) -> Self {
        Self {
            dash: self.dash.or(o.dash),
            double: self.double.or(o.double),
            ends: [self.ends[0].or(o.ends[0]), self.ends[1].or(o.ends[1])],
            fill: self.fill.clone().or_else(|| o.fill.clone()),
            round: self.round.or(o.round),
            wide: self.wide.or(o.wide),
        }
    }

    pub fn line(&self) -> Line {
        let usual = Line::default();
        Line {
            dash: self.dash.unwrap_or_default(),
            double: self.double.unwrap_or(false),
            ends: [self.ends[0].unwrap_or(usual.ends[0]), self.ends[1].unwrap_or(usual.ends[1])],
            fill: self.fill.clone().unwrap_or_default(),
            round: self.round.unwrap_or(false),
            wide: self.wide.unwrap_or(0.75),
        }
    }
}

/// The colour a style is used with, put where the style left it open.
pub fn given(f: &Fill, with: Option<&Colour>) -> Fill {
    match f {
        Fill::Solid(c) => Fill::Solid(c.given(with)),
        Fill::Blend(b) => Fill::Blend(Arc::new(Blend { stops: b.stops.iter().map(|(at, c)| (*at, c.given(with))).collect(), ..**b })),
        Fill::Pattern(n, a, b) => Fill::Pattern(n.clone(), a.given(with), b.given(with)),
        f => f.clone(),
    }
}

/// `<a:effectLst>`: only what is thrown behind the shape is known here.
pub fn shadow(effects: Node) -> Option<Shadow> {
    let s = child(effects, "outerShdw")?;
    let (far, way) = (length(s, "dist").unwrap_or(0.), number(s, "dir").unwrap_or(0.) / 60000.);
    let (sin, cos) = way.to_radians().sin_cos();
    Some(Shadow {
        blur: length(s, "blurRad").unwrap_or(0.),
        by: (far * cos, far * sin),
        ink: colour_in(s)?,
        size: (part_of(s, "sx").unwrap_or(1.), part_of(s, "sy").unwrap_or(1.)),
    })
}
