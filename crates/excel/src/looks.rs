//! How cells look, from the file's `styles.xml` and back into it.

use std::fmt::Write;
use std::sync::Arc;

use iceoff_calc::{Across, Down, Edge, Ink, Stroke, Style};
use iceoff_office::raw::{self, children};
use iceoff_office::{child, said};
use roxmltree::{Document, Node};

pub const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// The colours of the workbook's theme, and those that go by a number.
#[derive(Clone, Debug)]
pub struct Colours {
    theme: Vec<Ink>,
    numbered: Vec<Ink>,
    /// Charts keep the colours they have, also those that nobody has thought about.
    pub kept: bool,
}

const OFFICE: [u32; 12] =
    [0xff_ffff, 0, 0xe7_e6e6, 0x44_546a, 0x44_72c4, 0xed_7d31, 0xa5_a5a5, 0xff_c000, 0x5b_9bd5, 0x70_ad47, 0x05_63c1, 0x95_4f72];

/// The six that are for charts, as Office has had them since 2007.
pub const OFFICE_ACCENTS: [(usize, Ink); 24] = {
    const ALL: [[u32; 6]; 4] = [
        [0x44_72c4, 0xed_7d31, 0xa5_a5a5, 0xff_c000, 0x5b_9bd5, 0x70_ad47],
        [0x5b_9bd5, 0xed_7d31, 0xa5_a5a5, 0xff_c000, 0x44_72c4, 0x70_ad47],
        [0x4f_81bd, 0xc0_504d, 0x9b_bb59, 0x80_64a2, 0x4b_acc6, 0xf7_9646],
        [0x15_6082, 0xe9_7132, 0x19_6b24, 0x0f_9ed5, 0xa0_2b93, 0x4e_a72e],
    ];
    let mut made = [(0, [0; 3]); 24];
    let mut i = 0;
    while i < 24 {
        made[i] = (i % 6, ink(ALL[i / 6][i % 6]));
        i += 1;
    }
    made
};

const NUMBERED: [u32; 56] = [
    0x00_0000, 0xff_ffff, 0xff_0000, 0x00_ff00, 0x00_00ff, 0xff_ff00, 0xff_00ff, 0x00_ffff, 0x80_0000, 0x00_8000, 0x00_0080, 0x80_8000, 0x80_0080,
    0x00_8080, 0xc0_c0c0, 0x80_8080, 0x99_99ff, 0x99_3366, 0xff_ffcc, 0xcc_ffff, 0x66_0066, 0xff_8080, 0x00_66cc, 0xcc_ccff, 0x00_0080, 0xff_00ff,
    0xff_ff00, 0x00_ffff, 0x80_0080, 0x80_0000, 0x00_8080, 0x00_00ff, 0x00_ccff, 0xcc_ffff, 0xcc_ffcc, 0xff_ff99, 0x99_ccff, 0xff_99cc, 0xcc_99ff,
    0xff_cc99, 0x33_66ff, 0x33_cccc, 0x99_cc00, 0xff_cc00, 0xff_9900, 0xff_6600, 0x66_6699, 0x96_9696, 0x00_3366, 0x33_9966, 0x00_3300, 0x33_3300,
    0x99_3300, 0x99_3366, 0x33_3399, 0x33_3333,
];

const fn ink(n: u32) -> Ink {
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// `FF1F4E79` or `1F4E79`.
fn hex(text: &str) -> Option<Ink> {
    u32::from_str_radix(text.get(text.len().checked_sub(6)?..)?, 16).ok().map(ink)
}

/// Lighter or darker by a part of what is left to white or black.
pub fn tinted(c: Ink, tint: f64) -> Ink {
    if tint == 0. {
        return c;
    }
    let [r, g, b] = c.map(|c| f64::from(c) / 255.);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (mut l, d) = (f64::midpoint(most, least), most - least);
    let s = if d == 0. { 0. } else { d / (1. - (2. * l - 1.).abs()) };
    let h = if d == 0. {
        0.
    } else if most == r {
        ((g - b) / d).rem_euclid(6.)
    } else if most == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    l = if tint < 0. { l * (1. + tint) } else { l * (1. - tint) + tint };
    let c = (1. - (2. * l - 1.).abs()) * s;
    let x = c * (1. - (h.rem_euclid(2.) - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    [r, g, b].map(|v| ((v + l - c / 2.) * 255.).round().clamp(0., 255.) as u8)
}

impl Colours {
    pub fn read(theme: Option<&str>, styles: Option<Node>) -> Self {
        let mut made = OFFICE.map(ink).to_vec();
        if let Some(d) = theme.and_then(|t| Document::parse(t).ok())
            && let Some(all) = d.descendants().find(|n| n.tag_name().name() == "clrScheme")
        {
            for (i, n) in all.children().filter(Node::is_element).take(12).enumerate() {
                let c = n.children().find(Node::is_element).and_then(|c| said(c, "lastClr").or_else(|| said(c, "val")).and_then(hex));
                // Light and dark change places between the theme and those who refer to it.
                let to = [1, 0, 3, 2].get(i).copied().unwrap_or(i);
                if let Some(c) = c {
                    made[to] = c;
                }
            }
        }
        let own = styles.and_then(|s| child(s, "colors")).and_then(|c| child(c, "indexedColors"));
        let own: Vec<Ink> = own.map(|o| o.children().filter_map(|n| said(n, "rgb").and_then(hex)).collect()).unwrap_or_default();
        Self {
            numbered: if own.is_empty() { NUMBERED[..8].iter().chain(&NUMBERED).copied().map(ink).collect() } else { own },
            kept: false,
            theme: made,
        }
    }

    pub fn hex(text: &str) -> Option<Ink> {
        hex(text)
    }

    /// Light, dark, light and dark once more, and the six that are for charts.
    pub fn theme(&self, i: usize) -> Option<Ink> {
        self.theme.get(i).copied()
    }

    pub fn of(&self, n: Node) -> Option<Ink> {
        if said(n, "auto").is_some_and(|a| a != "0") {
            return None;
        }
        let tint = said(n, "tint").and_then(|t| t.parse().ok()).unwrap_or(0.);
        let c = if let Some(rgb) = said(n, "rgb") {
            hex(rgb)?
        } else if let Some(t) = said(n, "theme").and_then(|t| t.parse::<usize>().ok()) {
            *self.theme.get(t)?
        } else {
            *self.numbered.get(said(n, "indexed")?.parse::<usize>().ok()?)?
        };
        Some(tinted(c, tint))
    }
}

/// The patterns that go by a number, as they are in Taiwan where countries differ.
fn pattern(id: u32) -> Option<&'static str> {
    Some(match id {
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "\"$\"#,##0;\\-\"$\"#,##0",
        6 => "\"$\"#,##0;[Red]\\-\"$\"#,##0",
        7 => "\"$\"#,##0.00;\\-\"$\"#,##0.00",
        8 => "\"$\"#,##0.00;[Red]\\-\"$\"#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "yyyy/m/d",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "yyyy/m/d h:mm",
        27 | 36 | 50 | 57 => "[$-404]e/m/d",
        28 | 29 | 51 | 54 | 58 => "[$-404]e\"年\"m\"月\"d\"日\"",
        30 => "m/d/yy",
        31 => "yyyy\"年\"m\"月\"d\"日\"",
        32 | 55 => "hh\"時\"mm\"分\"",
        33 | 56 => "hh\"時\"mm\"分\"ss\"秒\"",
        34 | 52 => "上午/下午hh\"時\"mm\"分\"",
        35 | 53 => "上午/下午hh\"時\"mm\"分\"ss\"秒\"",
        37 => "#,##0;\\-#,##0",
        38 => "#,##0;[Red]\\-#,##0",
        39 => "#,##0.00;\\-#,##0.00",
        40 => "#,##0.00;[Red]\\-#,##0.00",
        41 => "_-* #,##0_-;\\-* #,##0_-;_-* \"-\"_-;_-@_-",
        42 => "_-\"$\"* #,##0_-;\\-\"$\"* #,##0_-;_-\"$\"* \"-\"_-;_-@_-",
        43 => "_-* #,##0.00_-;\\-* #,##0.00_-;_-* \"-\"??_-;_-@_-",
        44 => "_-\"$\"* #,##0.00_-;\\-\"$\"* #,##0.00_-;_-\"$\"* \"-\"??_-;_-@_-",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

const FONT: &[&str] =
    &["b", "i", "strike", "condense", "extend", "outline", "shadow", "u", "vertAlign", "sz", "color", "name", "family", "charset", "scheme"];
const BORDER: &[&str] = &["start", "end", "left", "right", "top", "bottom", "diagonal", "vertical", "horizontal"];
const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];

const STROKES: [(&str, Stroke); 13] = [
    ("none", Stroke::None),
    ("hair", Stroke::Hair),
    ("thin", Stroke::Thin),
    ("medium", Stroke::Medium),
    ("thick", Stroke::Thick),
    ("dashed", Stroke::Dashed),
    ("dotted", Stroke::Dotted),
    ("double", Stroke::Double),
    ("mediumDashed", Stroke::Dashed),
    ("dashDot", Stroke::Dashed),
    ("mediumDashDot", Stroke::Dashed),
    ("dashDotDot", Stroke::Dashed),
    ("slantDashDot", Stroke::Dashed),
];

const ACROSS: [(&str, Across); 8] = [
    ("general", Across::ByKind),
    ("left", Across::Left),
    ("center", Across::Middle),
    ("right", Across::Right),
    ("fill", Across::Fill),
    ("centerContinuous", Across::Over),
    ("justify", Across::Left),
    ("distributed", Across::Middle),
];

/// The usual letters, and how large they are.
pub type Usual = (Arc<str>, u16);

pub struct Looks {
    pub xml: String,
    pub usual: Usual,
    /// By the number that cells refer to.
    pub all: Vec<Style>,
    /// How cells look that a rule applies to.
    pub rules: Vec<Style>,
    pub colours: Colours,
}

fn is_on(n: Node, name: &str) -> bool {
    child(n, name).is_some_and(|c| !matches!(said(c, "val"), Some("0" | "false" | "none")))
}

struct Letters {
    look: Style,
    name: Arc<str>,
    size: u16,
}

fn letters(n: Node, colours: &Colours) -> Letters {
    let val = |name: &str| child(n, name).and_then(|c| said(c, "val"));
    let mut look = Style { bold: is_on(n, "b"), italic: is_on(n, "i"), strike: is_on(n, "strike"), ..Style::default() };
    look.underline = is_on(n, "u");
    look.ink = child(n, "color").and_then(|c| colours.of(c)).filter(|c| *c != [0; 3]);
    let size = val("sz").and_then(|s| s.parse::<f64>().ok()).map_or(0, |s| (s * 10.).round() as u16);
    Letters { look, name: val("name").or_else(|| val("rFont")).unwrap_or_default().into(), size }
}

fn filled(n: Node, colours: &Colours, by_rule: bool) -> Option<Ink> {
    if let Some(g) = child(n, "gradientFill") {
        // One colour between those it goes from and to.
        let all: Vec<Ink> = g.children().filter_map(|s| child(s, "color").and_then(|c| colours.of(c))).collect();
        return (!all.is_empty()).then(|| [0, 1, 2].map(|i| (all.iter().map(|c| u32::from(c[i])).sum::<u32>() / all.len() as u32) as u8));
    }
    let p = child(n, "patternFill")?;
    let of = |name: &str| child(p, name).and_then(|c| colours.of(c));
    let kind = said(p, "patternType").unwrap_or(if by_rule { "solid" } else { "none" });
    // Rules have it the other way round.
    let (front, back) = if by_rule && kind == "solid" { (of("bgColor").or_else(|| of("fgColor")), None) } else { (of("fgColor"), of("bgColor")) };
    let part = match kind {
        "none" => return None,
        "solid" => return front.or(Some([0; 3])).filter(|_| front.is_some() || !by_rule),
        "darkGray" => 0.75,
        "mediumGray" | "darkGrid" | "darkTrellis" => 0.5,
        "gray125" => 0.125,
        "gray0625" => 0.0625,
        _ => 0.25,
    };
    let (front, back) = (front.unwrap_or([0; 3]), back.unwrap_or([255; 3]));
    Some([0, 1, 2].map(|i| (f64::from(front[i]) * part + f64::from(back[i]) * (1. - part)).round() as u8))
}

fn edges(n: Node, colours: &Colours) -> [Edge; 4] {
    SIDES.map(|s| {
        let Some(e) = child(n, s) else { return Edge::default() };
        let stroke = said(e, "style").and_then(|s| STROKES.iter().find(|k| k.0 == s)).map_or(Stroke::None, |k| k.1);
        let ink = child(e, "color").and_then(|c| colours.of(c)).filter(|c| *c != [0; 3]);
        Edge { ink: ink.filter(|_| stroke != Stroke::None), stroke }
    })
}

fn placed(look: &mut Style, n: Node) {
    look.across = said(n, "horizontal").and_then(|h| ACROSS.iter().find(|a| a.0 == h)).map_or(Across::ByKind, |a| a.1);
    look.down = match said(n, "vertical") {
        Some("top") => Down::Top,
        Some("center" | "distributed" | "justify") => Down::Middle,
        _ => Down::Bottom,
    };
    let is = |name: &str| matches!(said(n, name), Some("1" | "true"));
    look.wraps = is("wrapText") || matches!(said(n, "horizontal"), Some("justify" | "distributed"));
    look.shrinks = is("shrinkToFit");
    look.indent = said(n, "indent").and_then(|i| i.parse::<u8>().ok()).unwrap_or(0);
    look.turn = match said(n, "textRotation").and_then(|t| t.parse::<i16>().ok()).unwrap_or(0) {
        t @ (0..=90 | 255) => t,
        t @ 91..=180 => 90 - t,
        _ => 0,
    };
}

impl Looks {
    pub fn read(xml: String, theme: Option<&str>) -> Self {
        let Ok(d) = Document::parse(&xml) else {
            let usual = ("Calibri".into(), 110);
            return Self { all: vec![Style::default()], colours: Colours::read(theme, None), rules: vec![], usual, xml: String::new() };
        };
        let root = d.root_element();
        let colours = Colours::read(theme, Some(root));
        let list = |name: &str| child(root, name).into_iter().flat_map(|n| n.children().filter(Node::is_element)).collect::<Vec<_>>();
        let formats: Vec<(u32, Arc<str>)> =
            list("numFmts").iter().filter_map(|n| Some((said(*n, "numFmtId")?.parse().ok()?, said(*n, "formatCode")?.into()))).collect();
        let format = |id: u32| {
            let own = formats.iter().find(|f| f.0 == id).map(|f| f.1.clone());
            own.or_else(|| pattern(id).map(Arc::from)).filter(|f| !f.eq_ignore_ascii_case("general"))
        };
        let fonts: Vec<Letters> = list("fonts").into_iter().map(|n| letters(n, &colours)).collect();
        let fills: Vec<Option<Ink>> = list("fills").into_iter().map(|n| filled(n, &colours, false)).collect();
        let borders: Vec<[Edge; 4]> = list("borders").into_iter().map(|n| edges(n, &colours)).collect();
        let xfs = list("cellXfs");
        let number = |n: Node, name: &str| said(n, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let first = xfs.first().and_then(|x| fonts.get(number(*x, "fontId"))).or(fonts.first());
        let usual: Usual = first.map_or_else(|| ("Calibri".into(), 110), |f| (f.name.clone(), if f.size == 0 { 110 } else { f.size }));
        let with_letters = |look: &mut Style, f: &Letters| {
            let Style { bold, italic, strike, underline, ink, .. } = f.look;
            (look.bold, look.italic, look.strike, look.underline, look.ink) = (bold, italic, strike, underline, ink);
            look.letters = Some(f.name.clone()).filter(|n| !n.is_empty() && *n != usual.0);
            look.size = Some(f.size).filter(|s| *s != 0 && *s != usual.1);
        };
        let mut all: Vec<Style> = xfs
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let mut look = Style { from: Some(i as u32), same: true, ..Style::default() };
                if let Some(f) = fonts.get(number(*x, "fontId")) {
                    with_letters(&mut look, f);
                }
                look.fill = fills.get(number(*x, "fillId")).copied().flatten();
                look.edges = borders.get(number(*x, "borderId")).copied().unwrap_or_default();
                look.format = format(number(*x, "numFmtId") as u32);
                if let Some(a) = child(*x, "alignment") {
                    placed(&mut look, a);
                }
                look
            })
            .collect();
        if all.is_empty() {
            all.push(Style { from: Some(0), same: true, ..Style::default() });
        }
        let rules = list("dxfs")
            .into_iter()
            .map(|n| {
                let mut look = Style::default();
                if let Some(f) = child(n, "font") {
                    with_letters(&mut look, &letters(f, &colours));
                }
                look.fill = child(n, "fill").and_then(|f| filled(f, &colours, true));
                look.edges = child(n, "border").map(|b| edges(b, &colours)).unwrap_or_default();
                look.format = child(n, "numFmt").and_then(|f| said(f, "formatCode")).map(Arc::from);
                look
            })
            .collect();
        Self { all, colours, rules, usual, xml }
    }

    /// How wide a digit is, which is what widths of columns are counted in.
    pub fn digit(&self) -> f32 {
        let part = match &*self.usual.0 {
            "Arial" | "Helvetica" | "Segoe UI" | "Microsoft Sans Serif" | "Tahoma" => 0.556,
            "Verdana" => 0.636,
            _ => 0.507,
        };
        (f32::from(self.usual.1) / 10. / 72. * 96. * part).floor().max(4.)
    }

    /// Finds or makes a place in the file for each of these. Gives their numbers, and the file's new part if it needs one.
    /// The second ones are how cells look that a rule applies to.
    pub fn write(&self, styles: &[&Style], ruled: &[&Style]) -> (Vec<u32>, Vec<u32>, Option<String>) {
        let mut w = Writer::new(self);
        let made: Vec<u32> = styles.iter().map(|s| w.place(s)).collect();
        let marks = ruled.iter().map(|s| w.dxfs.place(by_rule(s)) as u32).collect();
        (made, marks, w.done())
    }
}

/// A list in the file, and what is new in it.
#[derive(Default)]
struct List {
    all: Vec<String>,
    old: usize,
}

impl List {
    fn place(&mut self, new: String) -> usize {
        self.all.iter().position(|a| *a == new).unwrap_or_else(|| {
            self.all.push(new);
            self.all.len() - 1
        })
    }
}

struct Writer<'a> {
    looks: &'a Looks,
    parts: Vec<(&'a str, &'a str)>,
    formats: List,
    fonts: List,
    fills: List,
    borders: List,
    xfs: List,
    dxfs: List,
}

/// How a cell looks that a rule applies to: only what it says.
fn by_rule(s: &Style) -> String {
    let mut font = String::new();
    for (is, name) in [(s.bold, "b"), (s.italic, "i"), (s.strike, "strike"), (s.underline, "u")] {
        if is {
            let _ = write!(font, "<{name}/>");
        }
    }
    font.push_str(&s.ink.map(|c| ink_tag("color", Some(c))).unwrap_or_default());
    let font = if font.is_empty() { font } else { format!("<font>{font}</font>") };
    let fill = s.fill.map(|c| format!("<fill><patternFill>{}</patternFill></fill>", ink_tag("bgColor", Some(c)))).unwrap_or_default();
    format!("<dxf>{font}{fill}</dxf>")
}

/// The first tag of an element with other values in it. Those that are nothing are taken out.
pub fn with(tag: &str, new: &[(&str, Option<String>)]) -> String {
    let mut tags = crate::tags::Tags::new(tag);
    let Some(t) = tags.next() else { return tag.to_owned() };
    let name = tag[1..].split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or_default();
    let mut made = format!("<{name}");
    let mut left: Vec<&(&str, Option<String>)> = new.iter().collect();
    for (n, _, whole) in t.each() {
        // A name with something before its colon is another one.
        let own = whole.split('=').next().unwrap_or_default().trim();
        if let Some(i) = left.iter().position(|l| l.0 == own && own == n) {
            if let (_, Some(v)) = left.remove(i) {
                let _ = write!(made, " {own}=\"{}\"", raw::escaped(v));
            }
        } else {
            let _ = write!(made, " {whole}");
        }
    }
    for (n, v) in left {
        if let Some(v) = v {
            let _ = write!(made, " {n}=\"{}\"", raw::escaped(v));
        }
    }
    made.push_str(if tag.ends_with("/>") { "/>" } else { ">" });
    made
}

/// The element with another first tag.
pub fn dressed(element: &str, new: &[(&str, Option<String>)]) -> String {
    let open = raw::open(element);
    format!("{}{}", with(open, new), &element[open.len()..])
}

fn ink_tag(name: &str, c: Option<Ink>) -> String {
    c.map_or_else(|| format!("<{name} theme=\"1\"/>"), |[r, g, b]| format!("<{name} rgb=\"FF{r:02X}{g:02X}{b:02X}\"/>"))
}

const EMPTY: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
    "<fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>",
    "<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>",
    "<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>",
    "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
    "<cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs></styleSheet>"
);

impl<'a> Writer<'a> {
    fn new(looks: &'a Looks) -> Self {
        let xml = if looks.xml.is_empty() { EMPTY } else { &looks.xml };
        let root = crate::tops(xml);
        let list = |name: &str| {
            let part = root.iter().find(|p| p.0 == name).map_or("", |p| p.1);
            let inside = raw::inside(part);
            let all: Vec<String> = children(inside).into_iter().map(|(_, r)| inside[r].to_owned()).collect();
            List { old: all.len(), all }
        };
        Self {
            borders: list("borders"),
            fills: list("fills"),
            fonts: list("fonts"),
            formats: list("numFmts"),
            xfs: list("cellXfs"),
            dxfs: list("dxfs"),
            looks,
            parts: root,
        }
    }

    fn place(&mut self, s: &Style) -> u32 {
        let base = s.from.unwrap_or(0);
        if s.same && s.from.is_some() {
            return base;
        }
        let plain = Style::default();
        let was = self.looks.all.get(base as usize).unwrap_or(&plain);
        let mut xf = self
            .xfs
            .all
            .get(base as usize)
            .cloned()
            .unwrap_or_else(|| "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>".into());
        let number = |xf: &str, name: &str| crate::tags::Tags::new(xf).next().and_then(|t| t.number::<usize>(name)).unwrap_or(0);
        let mut said: Vec<(&str, Option<String>)> = vec![];
        let on = || Some("1".to_owned());

        if (&s.format, s.format.is_some()) != (&was.format, was.format.is_some()) {
            said.extend([("numFmtId", Some(self.format(s.format.as_deref()).to_string())), ("applyNumberFormat", on())]);
        }
        if (s.bold, s.italic, s.underline, s.strike, s.size, s.ink, &s.letters)
            != (was.bold, was.italic, was.underline, was.strike, was.size, was.ink, &was.letters)
        {
            let old = self.fonts.all.get(number(&xf, "fontId")).cloned().unwrap_or_else(|| "<font/>".into());
            let mut inside = raw::inside(&old).to_owned();
            let mut set = |name: &str, to: Option<String>| inside = raw::set(&inside, FONT, name, to.as_deref());
            let flag = |is: bool, name: &str| is.then(|| format!("<{name}/>"));
            if s.bold != was.bold {
                set("b", flag(s.bold, "b"));
            }
            if s.italic != was.italic {
                set("i", flag(s.italic, "i"));
            }
            if s.strike != was.strike {
                set("strike", flag(s.strike, "strike"));
            }
            if s.underline != was.underline {
                set("u", flag(s.underline, "u"));
            }
            if s.size != was.size {
                let size = f64::from(s.size.unwrap_or(self.looks.usual.1)) / 10.;
                set("sz", Some(format!("<sz val=\"{size}\"/>")));
            }
            if s.ink != was.ink {
                set("color", Some(ink_tag("color", s.ink)));
            }
            if s.letters != was.letters {
                set("name", Some(format!("<name val=\"{}\"/>", raw::escaped(s.letters.as_deref().unwrap_or(&self.looks.usual.0)))));
                ["family", "charset", "scheme"].iter().for_each(|n| set(n, None));
            }
            // Some programs do not mind the order. Excel does.
            let mut parts = children(&inside);
            parts.sort_by_key(|(n, _)| FONT.iter().position(|f| f == n).unwrap_or(FONT.len()));
            let sorted: String = parts.into_iter().map(|(_, r)| &inside[r]).collect();
            let id = self.fonts.place(format!("<font>{sorted}</font>"));
            said.extend([("fontId", Some(id.to_string())), ("applyFont", on())]);
        }
        if s.fill != was.fill {
            let id = s.fill.map_or(0, |f| {
                let front = ink_tag("fgColor", Some(f));
                self.fills.place(format!("<fill><patternFill patternType=\"solid\">{front}<bgColor indexed=\"64\"/></patternFill></fill>"))
            });
            said.extend([("fillId", Some(id.to_string())), ("applyFill", on())]);
        }
        if s.edges != was.edges {
            let old = self.borders.all.get(number(&xf, "borderId")).cloned().unwrap_or_else(|| "<border/>".into());
            let mut inside = raw::inside(&old).to_owned();
            for (i, side) in SIDES.iter().enumerate().filter(|(i, _)| s.edges[*i] != was.edges[*i]) {
                let e = s.edges[i];
                let kind = STROKES.iter().find(|k| k.1 == e.stroke).map_or("thin", |k| k.0);
                let ink = e.ink.map_or_else(|| "<color auto=\"1\"/>".to_owned(), |c| ink_tag("color", Some(c)));
                let new = if e.stroke == Stroke::None { format!("<{side}/>") } else { format!("<{side} style=\"{kind}\">{ink}</{side}>") };
                inside = raw::set(&inside, BORDER, side, Some(&new));
            }
            let open = raw::open(&old).trim_end_matches("/>").trim_end_matches('>').to_owned();
            let id = self.borders.place(format!("{open}>{inside}</border>"));
            said.extend([("borderId", Some(id.to_string())), ("applyBorder", on())]);
        }
        let of = |s: &Style| (s.across, s.down, s.wraps, s.shrinks, s.indent, s.turn);
        if of(s) != of(was) {
            let inside = raw::inside(&xf).to_owned();
            let old = raw::get(&inside, "alignment").unwrap_or("<alignment/>").to_owned();
            let mut new: Vec<(&str, Option<String>)> = vec![];
            if s.across != was.across {
                new.push(("horizontal", ACROSS.iter().find(|a| a.1 == s.across).filter(|_| s.across != Across::ByKind).map(|a| a.0.to_owned())));
            }
            if s.down != was.down {
                new.push((
                    "vertical",
                    match s.down {
                        Down::Top => Some("top".into()),
                        Down::Middle => Some("center".into()),
                        Down::Bottom => None,
                    },
                ));
            }
            let flag = |is: bool| is.then(|| "1".to_owned());
            if s.wraps != was.wraps {
                new.push(("wrapText", flag(s.wraps)));
            }
            if s.shrinks != was.shrinks {
                new.push(("shrinkToFit", flag(s.shrinks)));
            }
            if s.indent != was.indent {
                new.push(("indent", (s.indent > 0).then(|| s.indent.to_string())));
            }
            if s.turn != was.turn {
                new.push(("textRotation", (s.turn != 0).then(|| if s.turn < 0 { 90 - s.turn } else { s.turn }.to_string())));
            }
            let inside = raw::set(&inside, &["alignment", "protection", "extLst"], "alignment", Some(&dressed(&old, &new)));
            let open = raw::open(&xf).trim_end_matches("/>").trim_end_matches('>').to_owned();
            xf = format!("{open}>{inside}</xf>");
            said.push(("applyAlignment", on()));
        }
        let id = self.xfs.place(dressed(&xf, &said));
        id as u32
    }

    fn format(&mut self, code: Option<&str>) -> u32 {
        let Some(code) = code else { return 0 };
        // Those with a number of their own that mean the same everywhere.
        if let Some(id) = [1, 2, 3, 4, 9, 10, 11, 12, 13, 14, 20, 21, 45, 46, 47, 49].into_iter().find(|i| pattern(*i) == Some(code)) {
            return id;
        }
        let of = |f: &String| {
            let t = crate::tags::Tags::new(f).next()?;
            Some((t.number::<u32>("numFmtId")?, t.get("formatCode")?.into_owned()))
        };
        let known: Vec<(u32, String)> = self.formats.all.iter().filter_map(of).collect();
        known.iter().find(|k| k.1 == code).map(|k| k.0).unwrap_or_else(|| {
            let id = known.iter().map(|k| k.0 + 1).max().unwrap_or(0).max(164);
            self.formats.all.push(format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", raw::escaped(code)));
            id
        })
    }

    fn done(self) -> Option<String> {
        let lists = [
            ("numFmts", self.formats),
            ("fonts", self.fonts),
            ("fills", self.fills),
            ("borders", self.borders),
            ("cellXfs", self.xfs),
            ("dxfs", self.dxfs),
        ];
        if lists.iter().all(|l| l.1.all.len() == l.1.old) {
            return None;
        }
        let xml = if self.looks.xml.is_empty() { EMPTY } else { &self.looks.xml };
        // In a part whose own elements have something before their names, new ones have to say what they are.
        let of = if crate::is_named_apart(xml) { format!(" xmlns=\"{MAIN}\"") } else { String::new() };
        let mut made = xml.to_owned();
        for (name, list) in lists.into_iter().rev().filter(|l| l.1.all.len() > l.1.old) {
            let new: String = list.all[list.old..].iter().map(|n| own(n, &of)).collect();
            match self.parts.iter().find(|p| p.0 == name) {
                Some((_, old)) => {
                    let with = dressed(&iceoff_office::package::before_end(old, &new), &[("count", Some(list.all.len().to_string()))]);
                    made = made.replacen(old, &with, 1);
                }
                // It has its place after all that cells refer to.
                None if name == "dxfs" => {
                    let before = self.parts.iter().rfind(|p| matches!(p.0, "cellXfs" | "cellStyles")).map_or("", |p| p.1);
                    let at = made.find(before).map_or(0, |i| i + before.len());
                    made.insert_str(at, &format!("<{name}{of} count=\"{}\">{new}</{name}>", list.all.len()));
                }
                None => {
                    let at = made
                        .find("<styleSheet")
                        .or_else(|| made.find(":styleSheet"))
                        .and_then(|i| made[i..].find('>').map(|e| i + e + 1))
                        .unwrap_or(0);
                    made.insert_str(at, &format!("<{name}{of} count=\"{}\">{new}</{name}>", list.all.len()));
                }
            }
        }
        Some(made)
    }
}

/// An element that says more of itself.
pub fn own(element: &str, more: &str) -> String {
    let at = element.find([' ', '/', '>']).unwrap_or(0);
    format!("{}{more}{}", &element[..at], &element[at..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_get_lighter_and_darker() {
        assert_eq!(tinted([0x44, 0x72, 0xc4], 0.799_981_688_894_314), [0xda, 0xe3, 0xf3]);
        assert_eq!(tinted([255; 3], -0.149_998_474_074_526_2), [217; 3]);
    }

    #[test]
    fn a_changed_look_keeps_what_it_does_not_know() {
        let xml = EMPTY.replace("<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>", "<xf numFmtId=\"9\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" quotePrefix=\"1\"><alignment readingOrder=\"2\"/><protection locked=\"0\"/></xf>");
        let looks = Looks::read(xml, None);
        assert_eq!((looks.all[0].format.as_deref(), looks.usual.1, looks.digit()), (Some("0%"), 110, 7.));
        let mut s = looks.all[0].clone();
        (s.bold, s.same, s.across, s.fill, s.format) = (true, false, Across::Middle, Some([255, 0, 0]), Some("0.0;[Red]-0.0".into()));
        s.edges[3] = Edge { ink: None, stroke: Stroke::Thin };
        let (ids, _, new) = looks.write(&[&looks.all[0], &s, &s], &[]);
        assert_eq!(ids, [0, 1, 1]);
        let again = Looks::read(new.unwrap(), None);
        assert_eq!(again.all[1], Style { from: Some(1), same: true, ..s });
        assert!(
            again.xml.contains("quotePrefix=\"1\"")
                && again.xml.contains("<alignment readingOrder=\"2\" horizontal=\"center\"/><protection locked=\"0\"/>")
        );
        assert!(again.xml.contains("<cellXfs count=\"2\">") && again.xml.contains("<numFmts count=\"1\">"));
    }
}
