//! From the file to the presentation.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Context;
use iceoff_office::package::{Package, Relation, Relations};
use iceoff_office::{child, said};
use iceoff_slides::{Cell, Row};
use iceoff_slides::{
    Come, Cue, Deck, Figure, Fill, Flags, Form, Holder, Layout, Levels, Line, Link, Look, Origin, Own, OwnPath, OwnStep, Page, Palette, Picture,
    Place, Role, Shade, Shadow, Shape, Table, TableLook, Thing, Tie, Toward, What, Zone,
};
use roxmltree::{Document, Node};

use crate::colour::{LineSays, colour_in, elements, fill_in, given, is_on, length, name, number, shadow, tile};
use crate::figure;
use crate::theme::{self, Styles};
use crate::words::{Hands, RoomSays, anchor, body, over, way};

const TIES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const STRICT_TIES: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";

/// The part of a tie: `r:id="rId2"`.
fn tied<'a>(n: Node<'a, '_>, what: &str) -> Option<&'a str> {
    n.attribute((TIES, what)).or_else(|| n.attribute((STRICT_TIES, what)))
}

/// What a place on a layout or a master hands on to those who stand on it.
#[derive(Clone, Default)]
struct Handed {
    place: Option<Place>,
    form: Option<Form>,
    fill: Option<Fill>,
    line: LineSays,
    shadow: Option<Option<Shadow>>,
    room: RoomSays,
    levels: Levels,
}

/// A layout or a master, as far as those on it need it.
#[derive(Default)]
struct Ground {
    holders: Vec<(Holder, Handed)>,
}

pub struct Theming {
    theme: Arc<iceoff_slides::Theme>,
    styles: Styles,
    pub xml: String,
}

struct MasterPart {
    ground: Ground,
    under: Vec<Thing>,
    back: Fill,
    map: [u8; 4],
    theming: Arc<Theming>,
    /// For titles, for words, and for all else.
    levels: [Levels; 3],
}

/// What a layout hands on, the master it stands on, and its colours.
type LayoutPart = (Ground, Arc<MasterPart>, Palette);

pub struct Reader<'a> {
    package: &'a Package,
    pictures: RefCell<HashMap<String, Option<Arc<Vec<u8>>>>>,
    usual: Levels,
    tables: HashMap<String, Arc<TableLook>>,
    /// The number of a page, by its part.
    pages: HashMap<String, u32>,
}

pub struct Read {
    pub deck: Deck,
    /// The part of the presentation itself.
    pub part: String,
}

/// Where things are read, and what they stand on.
struct Eyes<'a> {
    reader: &'a Reader<'a>,
    xml: &'a str,
    ties: &'a Relations,
    theming: &'a Theming,
    /// From the nearest to the furthest.
    grounds: Vec<&'a Ground>,
    levels: Option<&'a [Levels; 3]>,
    /// Pieces are kept as they stand.
    keeps: bool,
}

pub fn role(v: Option<&str>) -> Role {
    match v {
        Some("title") => Role::Title,
        Some("ctrTitle") => Role::MainTitle,
        Some("subTitle") => Role::Subtitle,
        Some("body") => Role::Words,
        Some("pic" | "clipArt") => Role::Picture,
        Some("chart") => Role::Chart,
        Some("tbl") => Role::Table,
        Some("dgm") => Role::Diagram,
        Some("media") => Role::Media,
        Some("dt") => Role::Date,
        Some("ftr") => Role::Foot,
        Some("sldNum") => Role::Number,
        Some("hdr") => Role::Head,
        Some("sldImg") => Role::Page,
        _ => Role::Any,
    }
}

fn shade(v: Option<&str>) -> Shade {
    match v {
        Some("none") => Shade::None,
        Some("lighten") => Shade::Lighter,
        Some("lightenLess") => Shade::Light,
        Some("darken") => Shade::Darker,
        Some("darkenLess") => Shade::Dark,
        _ => Shade::Plain,
    }
}

fn place(x: Node) -> Option<Place> {
    let (off, ext) = (child(x, "off")?, child(x, "ext")?);
    Some(Place {
        h: length(ext, "cy")?.max(0.),
        over: (is_on(x, "flipH").unwrap_or(false), is_on(x, "flipV").unwrap_or(false)),
        turn: number(x, "rot").unwrap_or(0.) / 60000.,
        w: length(ext, "cx")?.max(0.),
        x: length(off, "x")?,
        y: length(off, "y")?,
    })
}

fn form(sp: Node) -> Option<Form> {
    if let Some(g) = child(sp, "prstGeom") {
        let by = child(g, "avLst").map(|l| {
            let one = |a: Node| {
                let v = said(a, "fmla")?.strip_prefix("val ")?.trim().parse().ok()?;
                Some((Arc::from(said(a, "name")?), v))
            };
            elements(l).filter_map(one).collect()
        });
        return Some(Form::Named(said(g, "prst")?.into(), by.unwrap_or_default()));
    }
    let g = child(sp, "custGeom")?;
    let guides = ["avLst", "gdLst"]
        .iter()
        .filter_map(|w| child(g, w))
        .flat_map(|l| elements(l).filter_map(|a| Some((Arc::from(said(a, "name")?), Arc::from(said(a, "fmla")?)))).collect::<Vec<_>>())
        .collect();
    let at = |p: Node, w: &str| -> Arc<str> { said(p, w).unwrap_or("0").into() };
    let paths = child(g, "pathLst").map(|l| {
        let one = |p: Node| {
            let steps = elements(p).filter_map(|s| {
                let points: Vec<Arc<str>> = elements(s).filter(|p| name(*p) == "pt").flat_map(|p| [at(p, "x"), at(p, "y")]).collect();
                Some(match name(s) {
                    "moveTo" => OwnStep::Go(points.try_into().ok()?),
                    "lnTo" => OwnStep::Line(points.try_into().ok()?),
                    "quadBezTo" => OwnStep::Bend(points.try_into().ok()?),
                    "cubicBezTo" => OwnStep::Curve(points.try_into().ok()?),
                    "arcTo" => OwnStep::Arc([at(s, "wR"), at(s, "hR"), at(s, "stAng"), at(s, "swAng")]),
                    "close" => OwnStep::Close,
                    _ => return None,
                })
            });
            OwnPath {
                bare: is_on(p, "stroke") == Some(false),
                shade: shade(said(p, "fill")),
                size: (number(p, "w").unwrap_or(0.), number(p, "h").unwrap_or(0.)),
                steps: steps.collect(),
            }
        };
        elements(l).map(one).collect()
    });
    let words = child(g, "rect").map(|r| ["l", "t", "r", "b"].map(|w| at(r, w)));
    Some(Form::Own(Arc::new(Own { guides, paths: paths.unwrap_or_default(), words })))
}

fn tie(r: &Relation) -> Tie {
    Tie { id: r.id.as_str().into(), kind: r.kind.as_str().into(), outside: r.outside, to: r.to.as_str().into() }
}

/// The names of all that is tied to this piece, with what they refer to.
fn ties(n: Node, all: &Relations) -> Vec<Tie> {
    let mut made: Vec<Tie> = vec![];
    for a in n.descendants().filter(Node::is_element).flat_map(|e| e.attributes()) {
        if !matches!(a.namespace(), Some(TIES | STRICT_TIES)) || made.iter().any(|t| &*t.id == a.value()) {
            continue;
        }
        if let Some(r) = all.get(a.value()) {
            made.push(tie(r));
        }
    }
    made
}

/// Where a link goes. Pages are known by their part.
pub fn link(n: Node, ties: &Relations, page: &dyn Fn(&str) -> Option<u32>) -> Option<Link> {
    let action = said(n, "action").unwrap_or_default();
    if let Some(jump) = action.strip_prefix("ppaction://hlinkshowjump?jump=") {
        return Some(match jump {
            "nextslide" => Link::Next,
            "previousslide" => Link::Back,
            "firstslide" => Link::First,
            "lastslide" => Link::Last,
            "endshow" => Link::End,
            _ => return None,
        });
    }
    match tied(n, "id").and_then(|i| ties.get(i)) {
        Some(r) if r.outside => Some(Link::Web(r.to.as_str().into())),
        Some(r) if action.contains("hlinksldjump") => page(&r.to).map(Link::Page),
        _ if !action.is_empty() => Some(Link::Other(action.into())),
        _ => None,
    }
}

impl Eyes<'_> {
    fn picture(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let r = self.ties.get(id).filter(|r| !r.outside)?;
        self.reader.pictures.borrow_mut().entry(r.to.clone()).or_insert_with(|| self.reader.package.part(&r.to).map(Arc::new)).clone()
    }

    fn link(&self, n: Node) -> Option<Link> {
        link(n, self.ties, &|p| self.reader.pages.get(p).copied())
    }

    fn handed(&self, h: Holder) -> Handed {
        let mut made = Handed::default();
        let mut role = h.role;
        for (i, g) in self.grounds.iter().enumerate() {
            let same = |r: Role| match r {
                Role::MainTitle => Role::Title,
                Role::Subtitle | Role::Any | Role::Chart | Role::Table | Role::Diagram | Role::Media | Role::Picture => Role::Words,
                r => r,
            };
            let found = if i == 0 && self.grounds.len() > 1 {
                let by_number = g.holders.iter().find(|(o, _)| o.nth == h.nth && (o.nth != 0 || same(o.role) == same(role)));
                by_number.or_else(|| g.holders.iter().find(|(o, _)| o.role == role)).or_else(|| {
                    // Titles, dates and numbers are found by what they are.
                    g.holders.iter().find(|(o, _)| same(o.role) == same(role) && (role.is_title() || role.is_foot()))
                })
            } else {
                g.holders.iter().find(|(o, _)| same(o.role) == same(role))
            };
            let Some((o, has)) = found else { continue };
            role = if h.role == Role::Any { o.role } else { role };
            made = Handed {
                fill: made.fill.or_else(|| has.fill.clone()),
                form: made.form.or_else(|| has.form.clone()),
                levels: over(&made.levels, &has.levels),
                line: made.line.over(&has.line),
                place: made.place.or(has.place),
                room: made.room.over(&has.room),
                shadow: made.shadow.or_else(|| has.shadow.clone()),
            };
        }
        made
    }

    fn hands<'b>(&'b self, pictures: &'b dyn Fn(&str) -> Option<Arc<Vec<u8>>>, link: &'b dyn Fn(Node) -> Option<Link>) -> Hands<'b> {
        Hands { link, pictures, xml: self.xml }
    }

    /// Everything on a page, a layout or a master, from the back to the front.
    fn tree(&self, tree: Node) -> Vec<Thing> {
        elements(tree).enumerate().filter_map(|(i, n)| self.thing(n, i)).collect()
    }

    fn thing(&self, n: Node, nth: usize) -> Option<Thing> {
        let mut t = self.seen(n)?;
        if self.keeps {
            let mut ties = ties(n, self.ties);
            // What a diagram looks like is tied to the page, and only its words know by which name.
            let drawing = ties.iter().find(|t| t.kind.ends_with("/diagramData")).and_then(|t| self.drawing(&t.to));
            ties.extend(drawing.map(|r| tie(&r)));
            t.origin = Some(Arc::new(Origin { nth, raw: self.xml[n.range()].into(), ties, was: t.clone() }));
        }
        Some(t)
    }

    /// The part in which a diagram is drawn, by the part of its words.
    fn drawing(&self, words: &str) -> Option<Relation> {
        let model = self.reader.package.text(words)?;
        let model = Document::parse(&model).ok()?;
        let id = model.descendants().find(|n| name(*n) == "dataModelExt").and_then(|n| said(n, "relId"));
        let part = id.and_then(|i| self.ties.get(i)).or_else(|| {
            // Without that name, the only one there is.
            let mut all = self.ties.all.iter().filter(|r| r.kind.ends_with("/diagramDrawing"));
            all.next().filter(|_| all.next().is_none())
        })?;
        Some(part.clone())
    }

    fn seen(&self, n: Node) -> Option<Thing> {
        if name(n) == "AlternateContent" {
            // What is known here, or what is there for those who don't know it.
            let choice = child(n, "Choice");
            let known =
                choice.and_then(|c| said(c, "Requires")).is_some_and(|r| r.split_whitespace().all(|r| matches!(r, "p14" | "a16" | "a14" | "v")));
            let inside = |c: Option<Node>| c.and_then(|c| elements(c).find_map(|n| self.seen(n)));
            let (first, second) = if known { (choice, child(n, "Fallback")) } else { (child(n, "Fallback"), choice) };
            let mut t = inside(second.filter(|_| known)).or_else(|| inside(first)).or_else(|| inside(second))?;
            let (at, name) = (t.at, t.name.clone());
            t.origin = None;
            let what = What::Other(vec![Thing { at: Place { x: 0., y: 0., ..at }, ..t.clone() }], name);
            return Some(Thing { at: Place { over: (false, false), turn: 0., ..at }, what, ..t });
        }
        let nv = elements(n).find(|c| name(*c).starts_with("nv"))?;
        let c = child(nv, "cNvPr")?;
        let holder = child(nv, "nvPr")
            .and_then(|p| child(p, "ph"))
            .map(|p| Holder { nth: number(p, "idx").unwrap_or(0.) as u32, role: role(said(p, "type")) });
        let link = |n: Node| self.link(n);
        let mut t = Thing {
            follows: false,
            hidden: is_on(c, "hidden").unwrap_or(false),
            holder,
            link: child(c, "hlinkClick").and_then(link).map(Arc::new),
            name: said(c, "name").unwrap_or_default().into(),
            told: said(c, "descr").unwrap_or_default().into(),
            ..Thing::new(number(c, "id").unwrap_or(0.) as u32, Place::default(), What::Group(vec![], [0.; 4]))
        };
        let handed = holder.map(|h| self.handed(h)).unwrap_or_default();
        match name(n) {
            "sp" | "cxnSp" => {
                let sp = child(n, "spPr")?;
                let own = child(sp, "xfrm").and_then(place);
                t.follows = own.is_none();
                t.at = own.or(handed.place)?;
                t.what = What::Shape(self.shape(n, sp, holder, &handed, t.at));
            }
            "pic" => {
                let sp = child(n, "spPr")?;
                let own = child(sp, "xfrm").and_then(place);
                t.follows = own.is_none();
                t.at = own.or(handed.place)?;
                let pictures = |id: &str| self.picture(id);
                let tile = child(n, "blipFill").and_then(|b| tile(b, &pictures));
                let plays = child(nv, "nvPr")
                    .is_some_and(|p| elements(p).any(|e| matches!(name(e), "videoFile" | "audioFile" | "wavAudioFile" | "quickTimeFile")));
                let (_, line, shadow) = self.dress(n, sp, &handed);
                let back = fill_in(sp, &pictures).unwrap_or_default();
                t.what = match tile {
                    Some(tile) => What::Picture(Picture { back, form: form(sp).unwrap_or_default(), line, plays, shadow, tile: Arc::new(tile) }),
                    None => What::Other(vec![], t.name.clone()),
                };
            }
            "grpSp" => {
                let x = child(n, "grpSpPr").and_then(|p| child(p, "xfrm"));
                let at = x.and_then(place).unwrap_or_default();
                let inner = x.and_then(|x| {
                    let (o, e) = (child(x, "chOff")?, child(x, "chExt")?);
                    Some([length(o, "x")?, length(o, "y")?, length(e, "cx")?, length(e, "cy")?])
                });
                t.at = at;
                let inside = Eyes { grounds: vec![], ..*self };
                t.what = What::Group(inside.tree(n), inner.unwrap_or([at.x, at.y, at.w, at.h]));
            }
            "graphicFrame" => {
                let own = child(n, "xfrm").and_then(place);
                t.follows = own.is_none();
                t.at = own.or(handed.place)?;
                let data = child(n, "graphic").and_then(|g| child(g, "graphicData"))?;
                t.what = self.graphic(data, &t);
            }
            "contentPart" => t.what = What::Other(vec![], t.name.clone()),
            _ => return None,
        }
        Some(t)
    }

    /// The fill, the line and the shadow of something, with what its style and its ground say.
    fn dress(&self, n: Node, sp: Node, handed: &Handed) -> (Fill, Line, Option<Shadow>) {
        let pictures = |id: &str| self.picture(id);
        let style = child(n, "style");
        let refers = |w: &str| {
            let r = style.and_then(|s| child(s, w))?;
            Some((number(r, "idx").unwrap_or(0.) as usize, colour_in(r)))
        };
        let by_style = refers("fillRef").map(|(i, c)| given(&self.theming.styles.fill(i), c.as_ref()));
        let fill = fill_in(sp, &pictures).or(by_style).or_else(|| handed.fill.clone()).unwrap_or_default();
        let own = child(sp, "ln").map(|l| LineSays::read(l, &pictures)).unwrap_or_default();
        let by_style = refers("lnRef").map(|(i, c)| {
            let mut l = i.checked_sub(1).and_then(|i| self.theming.styles.lines.get(i)).cloned().unwrap_or_default();
            l.fill = l.fill.map(|f| given(&f, c.as_ref()));
            l
        });
        let line = own.over(&by_style.unwrap_or_default()).over(&handed.line).line();
        let shadow = match child(sp, "effectLst") {
            Some(e) => shadow(e),
            None => match refers("effectRef") {
                Some((i, c)) => i
                    .checked_sub(1)
                    .and_then(|i| self.theming.styles.shadows.get(i))
                    .cloned()
                    .flatten()
                    .map(|s| Shadow { ink: s.ink.given(c.as_ref()), ..s }),
                None => handed.shadow.clone().flatten(),
            },
        };
        (fill, line, shadow)
    }

    /// What is behind each step of some words, besides what they say themselves.
    fn base(&self, holder: Option<Holder>, handed: &Handed) -> Levels {
        let Some(h) = holder else { return self.reader.usual.clone() };
        let nth = match h.role {
            r if r.is_title() => 0,
            r if r.is_foot() => 2,
            _ => 1,
        };
        let master = self.levels.map_or_else(Levels::default, |l| over(&l[nth], &self.reader.usual));
        over(&handed.levels, &master)
    }

    fn shape(&self, n: Node, sp: Node, holder: Option<Holder>, handed: &Handed, _at: Place) -> Shape {
        let (fill, line, shadow) = self.dress(n, sp, handed);
        let pictures = |id: &str| self.picture(id);
        let link = |n: Node| self.link(n);
        let hands = self.hands(&pictures, &link);
        let written = child(n, "txBody");
        let says = written.and_then(|b| child(b, "bodyPr")).map(RoomSays::read).unwrap_or_default().over(&handed.room);
        let own = written.and_then(|b| child(b, "lstStyle")).map(|l| hands.levels(l)).unwrap_or_default();
        let mut base = self.base(holder, handed);
        // What a style says of letters is behind all that anybody says of them.
        if let Some(f) = child(n, "style").and_then(|s| child(s, "fontRef")) {
            let font = match said(f, "idx") {
                Some("major") => Some(("+mj-lt", "+mj-ea")),
                Some("minor") => Some(("+mn-lt", "+mn-ea")),
                _ => None,
            };
            let look =
                Look { east: font.map(|f| f.1.into()), ink: colour_in(f).map(Fill::Solid), latin: font.map(|f| f.0.into()), ..Look::default() };
            for l in &mut base {
                l.look = look.over(&l.look);
            }
        }
        let base = Arc::new(over(&own, &base));
        let is_text = child(n, "nvSpPr").and_then(|p| child(p, "cNvSpPr")).and_then(|p| is_on(p, "txBox")).unwrap_or(false);
        let body = match written {
            Some(b) => Some(body(b, &says, base, &hands)),
            None if name(n) == "sp" => Some(iceoff_slides::Body::new(vec![], says.room(), base)),
            None => None,
        };
        let is_line = name(n) == "cxnSp";
        let form = form(sp).or_else(|| handed.form.clone()).unwrap_or_else(|| Form::named(if is_line { "line" } else { "rect" }));
        let plain = holder.is_some() && fill_in(sp, &pictures).is_none() && child(sp, "ln").is_none() && child(n, "style").is_none();
        Shape { body, fill, form, is_text, line, plain, shadow }
    }

    fn graphic(&self, data: Node, t: &Thing) -> What {
        let other = |all: Vec<Thing>| What::Other(all, t.name.clone());
        let uri = said(data, "uri").unwrap_or_default();
        if let Some(tbl) = child(data, "tbl") {
            return What::Table(Arc::new(self.table(tbl)));
        }
        if uri.ends_with("/chart") {
            let chart = child(data, "chart").and_then(|c| tied(c, "id")).and_then(|i| self.ties.get(i)).and_then(|r| self.figure(&r.to, t.at));
            return chart.map_or_else(|| other(vec![]), |f| What::Chart(Arc::new(f)));
        }
        if uri.ends_with("/diagram") {
            return other(self.diagram(data, t.at).unwrap_or_default());
        }
        // Something of another program: the picture that stands for it.
        let pic = data.descendants().find(|n| name(*n) == "pic");
        let quiet = Eyes { grounds: vec![], keeps: false, ..*self };
        let mut all: Vec<Thing> = pic.and_then(|p| quiet.seen(p)).into_iter().collect();
        for p in &mut all {
            p.at = Place::new(0., 0., t.at.w, t.at.h);
        }
        other(all)
    }

    fn figure(&self, part: &str, at: Place) -> Option<Figure> {
        let package = self.reader.package;
        let xml = package.text(part)?;
        let mut graph = iceoff_excel::chart(&xml, Some(&self.theming.xml))?;
        let d = Document::parse(&xml).ok()?;
        // What is said for the whole of it, or for the names under it.
        let root = d.root_element();
        let says = child(root, "txPr").or_else(|| root.descendants().find(|n| name(*n).ends_with("Ax")).and_then(|a| child(a, "txPr")));
        let look = says.and_then(|t| t.descendants().find(|n| name(*n) == "defRPr"));
        let ties = package.relations(part);
        let book = ties.kind("/package").and_then(|p| package.part(p)).map(Arc::new);
        let pictures = |id: &str| ties.get(id).filter(|r| !r.outside).and_then(|r| package.part(&r.to)).map(Arc::new);
        let dress = figure::dress(root, &mut graph, &pictures).map(Box::new);
        Some(Figure {
            book,
            dress,
            face: figure::face(root),
            over: ties.kind("/chartUserShapes").and_then(|p| self.over(p, at)),
            graph,
            ink: look.and_then(|l| child(l, "solidFill")).and_then(colour_in),
            size: look.and_then(|l| number(l, "sz")).map_or(18., |s| s / 100.),
        })
    }

    /// Things on top of a chart, which are where they are as parts of it.
    fn over(&self, part: &str, at: Place) -> Option<Thing> {
        let package = self.reader.package;
        let xml = package.text(part)?;
        let d = Document::parse(&xml).ok()?;
        let ties = package.relations(part);
        let eyes = Eyes { grounds: vec![], keeps: false, ties: &ties, xml: &xml, ..*self };
        let of = |n: Option<Node>, w: &str| n.and_then(|n| child(n, w)).and_then(|v| v.text()).and_then(|v| v.trim().parse::<f32>().ok());
        let one = |a: Node| {
            let from = child(a, "from");
            let (x, y) = (of(from, "x")? * at.w, of(from, "y")? * at.h);
            let (w, h) = match (child(a, "to"), child(a, "ext")) {
                (Some(to), _) => (of(Some(to), "x")? * at.w - x, of(Some(to), "y")? * at.h - y),
                (_, Some(e)) => (length(e, "cx")?, length(e, "cy")?),
                _ => return None,
            };
            let mut t = elements(a).find_map(|n| eyes.seen(n))?;
            t.at = Place { h, w, x, y, ..t.at };
            Some(t)
        };
        let all: Vec<Thing> = elements(d.root_element()).filter(|a| name(*a).ends_with("Anchor")).filter_map(one).collect();
        (!all.is_empty()).then(|| Thing::new(0, Place::new(0., 0., at.w, at.h), What::Group(all, [0., 0., at.w, at.h])))
    }

    /// A diagram is drawn as it was when it was saved: that is a part of its own.
    fn diagram(&self, data: Node, at: Place) -> Option<Vec<Thing>> {
        let ids = child(data, "relIds")?;
        let package = self.reader.package;
        let part = self.drawing(&self.ties.get(tied(ids, "dm")?)?.to)?;
        let xml = package.text(&part.to)?;
        let d = Document::parse(&xml).ok()?;
        let ties = package.relations(&part.to);
        let eyes = Eyes { grounds: vec![], keeps: false, ties: &ties, xml: &xml, ..*self };
        let mut all = eyes.tree(child(d.root_element(), "spTree")?);
        // Its words stand in a place of their own.
        for (t, n) in all.iter_mut().zip(d.descendants().filter(|n| name(*n) == "sp")) {
            let (Some(x), What::Shape(s)) = (child(n, "txXfrm").and_then(place), &mut t.what) else { continue };
            let [l, u, r, b] = s.form.draw(t.at.w, t.at.h).words;
            if let Some(b2) = &mut s.body {
                let p = &mut b2.room.pad;
                *p = [p[0] + x.x - t.at.x - l, p[1] + x.y - t.at.y - u, p[2] + t.at.x + r - x.x - x.w, p[3] + t.at.y + b - x.y - x.h];
                b2.room.turn = x.turn - t.at.turn;
            }
        }
        let _ = at;
        Some(all)
    }

    fn table(&self, tbl: Node) -> Table {
        let pictures = |id: &str| self.picture(id);
        let link = |n: Node| self.link(n);
        let hands = self.hands(&pictures, &link);
        let p = child(tbl, "tblPr");
        let on = |w: &str| p.and_then(|p| is_on(p, w)).unwrap_or(false);
        let look = p.and_then(|p| {
            child(p, "tableStyle").map(|s| Arc::new(self.zones(s))).or_else(|| {
                let id = child(p, "tableStyleId")?.text()?.trim().to_uppercase();
                self.reader.tables.get(&id).cloned().or_else(|| crate::styles::known(&id))
            })
        });
        let style = p.and_then(|p| child(p, "tableStyleId")).and_then(|s| s.text()).map(|s| s.trim().into());
        let base = Arc::new(self.reader.usual.clone());
        let edge = |p: Option<Node>, w: &str| {
            p.and_then(|p| child(p, w)).map(|l| LineSays::read(l, &pictures)).map(|l| Line { wide: l.wide.unwrap_or(1.), ..l.line() })
        };
        let cell = |tc: Node| {
            let p = child(tc, "tcPr");
            let mut b = match child(tc, "txBody") {
                Some(t) => body(t, &RoomSays::default(), base.clone(), &hands),
                None => iceoff_slides::Body::new(vec![], iceoff_slides::Room::default(), base.clone()),
            };
            for (i, w) in ["marL", "marT", "marR", "marB"].into_iter().enumerate() {
                b.room.pad[i] = p.and_then(|p| length(p, w)).unwrap_or(b.room.pad[i]);
            }
            b.room.anchor = anchor(p.and_then(|p| said(p, "anchor"))).unwrap_or_default();
            b.room.centred = p.and_then(|p| is_on(p, "anchorCtr")).unwrap_or(false);
            b.room.way = p.and_then(|p| said(p, "vert")).map(way).unwrap_or_default();
            let span = |w: &str| number(tc, w).unwrap_or(1.).clamp(1., 1000.) as u16;
            Arc::new(Cell {
                body: b,
                edges: ["lnL", "lnR", "lnT", "lnB"].map(|w| edge(p, w)),
                fill: p.and_then(|p| fill_in(p, &pictures)),
                over: (span("gridSpan"), span("rowSpan")),
                raw: self.keeps.then(|| self.xml[tc.range()].into()),
                under: is_on(tc, "hMerge").unwrap_or(false) || is_on(tc, "vMerge").unwrap_or(false),
            })
        };
        let columns: Vec<f32> = child(tbl, "tblGrid").map(|g| elements(g).filter_map(|c| length(c, "w")).collect()).unwrap_or_default();
        let rows = elements(tbl).filter(|r| name(*r) == "tr").map(|r| {
            let mut cells: Vec<_> = elements(r).filter(|c| name(*c) == "tc").map(cell).collect();
            cells.resize_with(columns.len().max(cells.len()), Arc::default);
            Row { cells, high: length(r, "h").unwrap_or(0.), raw: self.keeps.then(|| self.xml[r.range()].into()) }
        });
        Table {
            rows: rows.collect(),
            columns,
            flags: Flags {
                columns: on("bandCol"),
                first_column: on("firstCol"),
                first_row: on("firstRow"),
                last_column: on("lastCol"),
                last_row: on("lastRow"),
                rows: on("bandRow"),
            },
            look,
            style,
        }
    }

    /// A style of tables.
    fn zones(&self, s: Node) -> TableLook {
        let pictures = |id: &str| self.picture(id);
        let styles = &self.theming.styles;
        let refers = |n: Node| Some((number(n, "idx").unwrap_or(0.) as usize, colour_in(n)));
        let filled = |c: Node| {
            let own = child(c, "fill").and_then(|f| fill_in(f, &pictures));
            own.or_else(|| child(c, "fillRef").and_then(refers).map(|(i, c)| given(&styles.fill(i), c.as_ref())))
        };
        let zone = |w: &str| {
            let Some(z) = child(s, w) else { return Zone::default() };
            let (t, c) = (child(z, "tcTxStyle"), child(z, "tcStyle"));
            let borders = c.and_then(|c| child(c, "tcBdr"));
            let edge = |w: &str| {
                let e = borders.and_then(|b| child(b, w))?;
                if let Some(l) = child(e, "ln") {
                    return Some(Line { ..LineSays::read(l, &pictures).line() });
                }
                let (i, c) = child(e, "lnRef").and_then(refers)?;
                let mut l = i.checked_sub(1).and_then(|i| styles.lines.get(i)).cloned().unwrap_or_default();
                l.fill = l.fill.map(|f| given(&f, c.as_ref()));
                Some(l.line())
            };
            Zone {
                bold: t.and_then(|t| said(t, "b")).map(|b| b == "on"),
                edges: ["left", "right", "top", "bottom", "insideH", "insideV"].map(edge),
                fill: c.and_then(filled),
                ink: t.and_then(colour_in),
                italic: t.and_then(|t| said(t, "i")).map(|b| b == "on"),
            }
        };
        TableLook {
            columns: [zone("band1V"), zone("band2V")],
            first_column: zone("firstCol"),
            first_row: zone("firstRow"),
            ground: child(s, "tblBg").and_then(filled),
            last_column: zone("lastCol"),
            last_row: zone("lastRow"),
            rows: [zone("band1H"), zone("band2H")],
            whole: zone("wholeTbl"),
        }
    }

    fn back(&self, c: Node) -> Option<Fill> {
        let bg = child(c, "bg")?;
        let pictures = |id: &str| self.picture(id);
        if let Some(p) = child(bg, "bgPr") {
            return fill_in(p, &pictures);
        }
        let r = child(bg, "bgRef")?;
        Some(given(&self.theming.styles.fill(number(r, "idx")? as usize), colour_in(r).as_ref()))
    }

    /// What the places here hand on.
    fn ground(&self, tree: Node, things: &[Thing]) -> Ground {
        let _ = things;
        let pictures = |id: &str| self.picture(id);
        let link = |n: Node| self.link(n);
        let hands = self.hands(&pictures, &link);
        let one = |n: Node| {
            let nv = elements(n).find(|c| name(*c).starts_with("nv"))?;
            let p = child(nv, "nvPr").and_then(|p| child(p, "ph"))?;
            let h = Holder { nth: number(p, "idx").unwrap_or(0.) as u32, role: role(said(p, "type")) };
            let sp = child(n, "spPr");
            let b = child(n, "txBody");
            let refers = child(n, "style").and_then(|s| child(s, "fillRef"));
            let by_style = refers.map(|r| given(&self.theming.styles.fill(number(r, "idx").unwrap_or(0.) as usize), colour_in(r).as_ref()));
            Some((
                h,
                Handed {
                    fill: sp.and_then(|s| fill_in(s, &pictures)).or(by_style),
                    form: sp.and_then(form),
                    levels: b.and_then(|b| child(b, "lstStyle")).map(|l| hands.levels(l)).unwrap_or_default(),
                    line: sp.and_then(|s| child(s, "ln")).map(|l| LineSays::read(l, &pictures)).unwrap_or_default(),
                    place: sp.and_then(|s| child(s, "xfrm")).and_then(place),
                    room: b.and_then(|b| child(b, "bodyPr")).map(RoomSays::read).unwrap_or_default(),
                    shadow: sp.and_then(|s| child(s, "effectLst")).map(shadow),
                },
            ))
        };
        Ground { holders: elements(tree).filter(|n| matches!(name(*n), "sp" | "pic" | "graphicFrame")).filter_map(one).collect() }
    }
}

/// `<p:cSld>` and what is in it.
fn sheet<'a, 'i>(d: &'a Document<'i>) -> anyhow::Result<(Node<'a, 'i>, Node<'a, 'i>)> {
    let c = child(d.root_element(), "cSld").context("a page without anything")?;
    Ok((c, child(c, "spTree").context("a page without a tree")?))
}

fn come(root: Node) -> Come {
    let t = root.descendants().find(|n| name(*n) == "transition");
    let Some(kind) = t.and_then(|t| elements(t).find(|e| !matches!(name(*e), "sndAc" | "extLst"))) else { return Come::Cut };
    let toward = match said(kind, "dir") {
        Some("u" | "lu" | "ru") => Toward::Up,
        Some("r") => Toward::Right,
        Some("d" | "ld" | "rd") => Toward::Down,
        _ => Toward::Left,
    };
    match name(kind) {
        "cut" => Come::Cut,
        "push" | "cover" | "pull" | "pan" => Come::Push(toward),
        "wipe" | "split" | "blinds" | "strips" | "comb" => Come::Wipe(toward),
        "morph" => Come::Morph,
        _ => Come::Fade,
    }
}

/// How long a page stays, where nobody is to press. The times of a rehearsal are not meant: a talk goes as fast as whoever speaks.
fn stays(root: Node) -> Option<f32> {
    let t = root.descendants().find(|n| name(*n) == "transition" && said(*n, "advClick") == Some("0"))?;
    said(t, "advTm")?.parse::<f32>().ok().map(|t| t / 1000.)
}

/// What comes and goes at which press.
fn steps(root: Node) -> Vec<Cue> {
    let mut made: Vec<Cue> = vec![];
    let main = root.descendants().find(|n| name(*n) == "cTn" && said(*n, "nodeType") == Some("mainSeq"));
    let Some(all) = main.and_then(|m| child(m, "childTnLst")) else { return made };
    let mut press = 0;
    for click in elements(all) {
        let effects: Vec<Node> = click.descendants().filter(|n| name(*n) == "cTn" && said(*n, "presetClass").is_some()).collect();
        if effects.first().is_none_or(|e| said(*e, "nodeType") == Some("clickEffect")) {
            press += 1;
        }
        for e in effects {
            let goes = match said(e, "presetClass") {
                Some("entr") => false,
                Some("exit") => true,
                _ => continue,
            };
            let Some(t) = e.descendants().find(|n| name(*n) == "spTgt") else { continue };
            let Some(thing) = said(t, "spid").and_then(|i| i.parse().ok()) else { continue };
            let range = t.descendants().find(|n| name(*n) == "pRg");
            let (from, to) = (range.and_then(|r| number(r, "st")), range.and_then(|r| number(r, "end")));
            let paras: Vec<Option<usize>> = match (from, to) {
                (Some(a), Some(b)) => (a as usize..=(b as usize).min(a as usize + 200)).map(Some).collect(),
                _ => vec![None],
            };
            for para in paras {
                let s = Cue { goes, para, press, thing };
                if !made.contains(&s) {
                    made.push(s);
                }
            }
        }
    }
    made
}

impl<'a> Reader<'a> {
    pub fn read(package: &'a Package) -> anyhow::Result<Read> {
        let part = package.main(&["presentationml.presentation", "presentationml.slideshow", "presentationml.template", "ms-powerpoint"])?;
        let xml = package.text(&part).context("no presentation in it")?;
        let d = Document::parse(&xml)?;
        let root = d.root_element();
        let ties = package.relations(&part);
        let size =
            child(root, "sldSz").and_then(|s| Some((length(s, "cx")?, length(s, "cy")?))).filter(|s| s.0 > 1. && s.1 > 1.).unwrap_or((720., 540.));
        let mut all: Vec<(u32, String)> = vec![];
        for n in child(root, "sldIdLst").into_iter().flat_map(elements).filter(|n| name(*n) == "sldId") {
            let (Some(id), Some(r)) = (said(n, "id").and_then(|i| i.parse().ok()), tied(n, "id").and_then(|i| ties.get(i))) else { continue };
            all.push((id, r.to.clone()));
        }
        let mut reader = Self {
            package,
            pages: all.iter().map(|(i, p)| (p.clone(), *i)).collect(),
            pictures: RefCell::default(),
            tables: HashMap::new(),
            usual: Levels::default(),
        };
        let nothing = |_: &str| None;
        let no_link = |_: Node| None;
        if let Some(l) = child(root, "defaultTextStyle") {
            reader.usual = Hands { link: &no_link, pictures: &nothing, xml: &xml }.levels(l);
        }
        let mut themes: HashMap<String, Arc<Theming>> = HashMap::new();
        // The styles of tables look at the theme of the first master.
        let first = ties.all.iter().find(|r| r.kind.ends_with("/slideMaster")).map(|r| r.to.clone());
        let first = first.and_then(|m| package.relations(&m).kind("/theme").map(str::to_owned));
        if let (Some(theme), Some(styles)) = (first, ties.kind("/tableStyles").and_then(|p| package.text(p))) {
            let theming = reader.theming(&theme, &mut themes);
            if let Ok(d) = Document::parse(&styles) {
                let none = Relations::default();
                let eyes = Eyes { grounds: vec![], keeps: false, levels: None, reader: &reader, theming: &theming, ties: &none, xml: &styles };
                let all = elements(d.root_element()).filter_map(|s| Some((said(s, "styleId")?.to_uppercase(), Arc::new(eyes.zones(s)))));
                let all: HashMap<_, _> = all.collect();
                reader.tables = all;
            }
        }
        let mut masters: HashMap<String, Arc<MasterPart>> = HashMap::new();
        let mut layouts: HashMap<String, (usize, Arc<LayoutPart>)> = HashMap::new();
        let first = number(root, "firstSlideNum").unwrap_or(1.).max(0.) as u32;
        let mut deck = Deck { first, size, usual: Arc::new(reader.usual.clone()), ..Deck::default() };
        // All layouts of all masters, in their order, used or not.
        for m in child(root, "sldMasterIdLst").into_iter().flat_map(elements).filter_map(|n| ties.get(tied(n, "id")?)) {
            let Ok(master) = reader.master(&m.to, &mut themes, &mut masters) else { continue };
            let Some(xml) = package.text(&m.to) else { continue };
            let Ok(d) = Document::parse(&xml) else { continue };
            let ties = package.relations(&m.to);
            for l in child(d.root_element(), "sldLayoutIdLst").into_iter().flat_map(elements).filter_map(|n| ties.get(tied(n, "id")?)) {
                let _ = reader.layout(&l.to, &master, &mut layouts, &mut deck);
            }
        }
        for (id, part) in all {
            match reader.page(id, &part, &mut themes, &mut masters, &mut layouts, &mut deck) {
                Ok(p) => deck.pages.push(Arc::new(p)),
                Err(e) => return Err(e.context(format!("page {id}"))),
            }
        }
        Ok(Read { deck, part })
    }

    fn theming(&self, part: &str, themes: &mut HashMap<String, Arc<Theming>>) -> Arc<Theming> {
        if let Some(t) = themes.get(part) {
            return t.clone();
        }
        let xml = self.package.text(part).unwrap_or_default();
        let ties = self.package.relations(part);
        let pictures = |id: &str| ties.get(id).and_then(|r| self.package.part(&r.to)).map(Arc::new);
        let (theme, styles) = Document::parse(&xml).map(|d| theme::read(d.root_element(), &pictures)).unwrap_or_default();
        let made = Arc::new(Theming { styles, theme: Arc::new(theme), xml });
        themes.insert(part.to_owned(), made.clone());
        made
    }

    fn master(
        &self,
        part: &str,
        themes: &mut HashMap<String, Arc<Theming>>,
        all: &mut HashMap<String, Arc<MasterPart>>,
    ) -> anyhow::Result<Arc<MasterPart>> {
        if let Some(m) = all.get(part) {
            return Ok(m.clone());
        }
        let xml = self.package.text(part).context("a master is missing")?;
        let d = Document::parse(&xml)?;
        let ties = self.package.relations(part);
        let theming = ties
            .kind("/theme")
            .map(|t| self.theming(t, themes))
            .unwrap_or_else(|| Arc::new(Theming { styles: Styles::default(), theme: Arc::default(), xml: String::new() }));
        let nothing = |_: &str| None;
        let no_link = |_: Node| None;
        let hands = Hands { link: &no_link, pictures: &nothing, xml: &xml };
        let styles = child(d.root_element(), "txStyles");
        let levels = ["titleStyle", "bodyStyle", "otherStyle"].map(|w| styles.and_then(|s| child(s, w)).map(|l| hands.levels(l)).unwrap_or_default());
        let (c, tree) = sheet(&d)?;
        let eyes = Eyes { grounds: vec![], keeps: false, levels: Some(&levels), reader: self, theming: &theming, ties: &ties, xml: &xml };
        let things = eyes.tree(tree);
        let ground = eyes.ground(tree, &things);
        let back = eyes.back(c).unwrap_or_else(|| Fill::Solid(iceoff_slides::Slot::Ground.into()));
        let map = child(d.root_element(), "clrMap").map_or([0, 1, 2, 3], theme::map);
        let under = things.into_iter().filter(|t| t.holder.is_none()).collect();
        let made = Arc::new(MasterPart { back, ground, levels, map, theming, under });
        all.insert(part.to_owned(), made.clone());
        Ok(made)
    }

    #[expect(clippy::type_complexity, reason = "it is only handed on")]
    fn layout(
        &self,
        part: &str,
        master: &Arc<MasterPart>,
        all: &mut HashMap<String, (usize, Arc<(Ground, Arc<MasterPart>, Palette)>)>,
        deck: &mut Deck,
    ) -> anyhow::Result<(usize, Arc<(Ground, Arc<MasterPart>, Palette)>)> {
        if let Some(l) = all.get(part) {
            return Ok(l.clone());
        }
        let xml = self.package.text(part).context("a layout is missing")?;
        let d = Document::parse(&xml)?;
        let root = d.root_element();
        let ties = self.package.relations(part);
        let eyes = Eyes {
            grounds: vec![&master.ground],
            keeps: false,
            levels: Some(&master.levels),
            reader: self,
            theming: &master.theming,
            ties: &ties,
            xml: &xml,
        };
        let (c, tree) = sheet(&d)?;
        let things = eyes.tree(tree);
        let ground = eyes.ground(tree, &things);
        let map = over_map(root).unwrap_or(master.map);
        let palette = Palette { map, own: master.theming.theme.palette.own };
        let (places, own): (Vec<_>, Vec<_>) = things.into_iter().partition(|t| t.holder.is_some());
        let shows = is_on(root, "showMasterSp").unwrap_or(true);
        let under = if shows { master.under.iter().cloned().chain(own).collect() } else { own };
        deck.layouts.push(Arc::new(Layout {
            back: eyes.back(c).unwrap_or_else(|| master.back.clone()),
            kind: said(root, "type").unwrap_or_default().into(),
            name: said(c, "name").unwrap_or_default().into(),
            palette,
            part: part.into(),
            places,
            theme: master.theming.theme.clone(),
            under,
        }));
        let made = (deck.layouts.len() - 1, Arc::new((ground, master.clone(), palette)));
        all.insert(part.to_owned(), made.clone());
        Ok(made)
    }

    #[expect(clippy::type_complexity, reason = "it is only handed on")]
    fn page(
        &self,
        id: u32,
        part: &str,
        themes: &mut HashMap<String, Arc<Theming>>,
        masters: &mut HashMap<String, Arc<MasterPart>>,
        layouts: &mut HashMap<String, (usize, Arc<(Ground, Arc<MasterPart>, Palette)>)>,
        deck: &mut Deck,
    ) -> anyhow::Result<Page> {
        let xml = self.package.text(part).context("a page is missing")?;
        let d = Document::parse(&xml)?;
        let root = d.root_element();
        let ties = self.package.relations(part);
        let of = ties.kind("/slideLayout").context("a page without a layout")?;
        let master = self.package.relations(of).kind("/slideMaster").context("a layout without a master")?.to_owned();
        let master = self.master(&master, themes, masters)?;
        let (layout, l) = self.layout(of, &master, layouts, deck)?;
        // A page may bring colours of its own.
        let own = ties.kind("/themeOverride").and_then(|t| self.package.text(t));
        let eyes = Eyes {
            grounds: vec![&l.0, &master.ground],
            keeps: true,
            levels: Some(&master.levels),
            reader: self,
            theming: &master.theming,
            ties: &ties,
            xml: &xml,
        };
        let (c, tree) = sheet(&d)?;
        let things = eyes.tree(tree);
        let mut palette = over_map(root).map(|map| Palette { map, ..l.2 });
        if let Some(own) = own.and_then(|o| Document::parse(&o).ok().and_then(|d| own_colours(d.root_element()))) {
            palette = Some(Palette { own, ..palette.unwrap_or(l.2) });
        }
        let notes = ties.kind("/notesSlide").and_then(|p| self.package.text(p)).map(|x| notes(&x)).unwrap_or_default();
        Ok(Page {
            back: eyes.back(c),
            bare: is_on(root, "showMasterSp") == Some(false),
            come: come(root),
            hidden: is_on(root, "show") == Some(false),
            id,
            layout,
            notes,
            palette,
            part: Some(part.into()),
            source: None,
            stays: stays(root),
            steps: steps(root),
            things: things.into_iter().map(Arc::new).collect(),
        })
    }
}

fn own_colours(root: Node) -> Option<[[u8; 3]; 12]> {
    let c = child(root, "clrScheme")?;
    let mut own = Palette::default().own;
    for (n, i) in elements(c).zip([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]) {
        own[i] = colour_in(n)?.ink(&Palette::default()).bytes();
    }
    Some(own)
}

fn over_map(root: Node) -> Option<[u8; 4]> {
    child(root, "clrMapOvr").and_then(|o| child(o, "overrideClrMapping")).map(theme::map)
}

/// What is said while a page is shown.
fn notes(xml: &str) -> Vec<Arc<str>> {
    let Ok(d) = Document::parse(xml) else { return vec![] };
    let is = |n: &Node| name(*n) == "sp" && n.descendants().any(|p| name(p) == "ph" && said(p, "type") == Some("body"));
    let Some(sp) = d.descendants().find(is) else { return vec![] };
    let line = |p: Node| -> Arc<str> {
        p.descendants()
            .filter_map(|n| match name(n) {
                "t" => n.text(),
                "br" => Some("\n"),
                _ => None,
            })
            .collect::<String>()
            .into()
    };
    let all: Vec<Arc<str>> = sp.descendants().filter(|n| name(*n) == "p").map(line).collect();
    if all.iter().all(|l| l.trim().is_empty()) { vec![] } else { all }
}
