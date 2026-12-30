//! The presentation itself: its pages, and what lies on them.

use std::sync::Arc;

use iceoff_calc::Graph;

use crate::colour::{Colour, Palette};
use crate::form::Form;
use crate::paint::{Fill, Line, Shadow, Tile};
use crate::pen::Affine;
use crate::table::Table;
use crate::words::{Body, Levels, Link};

/// Where something is before it is turned: left, top, width and height in points, and how it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Clockwise, in degrees.
    pub turn: f32,
    /// Turned over from left to right, and from top to bottom.
    pub over: (bool, bool),
}

impl Place {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { h, w, x, y, ..Self::default() }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn middle(self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }

    /// From its own corner to where it is.
    pub fn affine(self) -> Affine {
        let (w, h) = (self.w / 2., self.h / 2.);
        let over = Affine::scaled(if self.over.0 { -1. } else { 1. }, if self.over.1 { -1. } else { 1. });
        Affine::moved(-w, -h).then(over).then(Affine::turned(self.turn)).then(Affine::moved(self.x + w, self.y + h))
    }

    /// The same without what turns words over.
    pub fn upright(self) -> Affine {
        let (w, h) = (self.w / 2., self.h / 2.);
        // Turned over from top to bottom, words stand on their head, and are never mirrored.
        let turn = self.turn + if self.over.1 { 180. } else { 0. };
        Affine::moved(-w, -h).then(Affine::turned(turn)).then(Affine::moved(self.x + w, self.y + h))
    }

    /// What it covers on the page: left, top, width, height.
    pub fn around(self) -> [f32; 4] {
        self.affine().around([0., 0., self.w, self.h])
    }

    /// Where something stands that lies in a group which has a space of its own.
    #[must_use]
    pub fn in_group(self, [ix, iy, iw, ih]: [f32; 4], p: Self) -> Self {
        let (kx, ky) = (if iw > 0. { self.w / iw } else { 1. }, if ih > 0. { self.h / ih } else { 1. });
        // What lies on its side is stretched along its own height by the group's width.
        let lies = (p.turn.rem_euclid(180.) - 90.).abs() < 45.;
        let (sx, sy) = if lies { (ky, kx) } else { (kx, ky) };
        let (mx, my) = p.middle();
        let (mx, my, w, h) = ((mx - ix) * kx, (my - iy) * ky, p.w * sx, p.h * sy);
        Self { h, w, x: mx - w / 2., y: my - h / 2., ..p }
    }

    pub fn has(self, x: f32, y: f32) -> bool {
        let p = self.affine().back().at(x, y);
        p.0 >= 0. && p.0 <= self.w && p.1 >= 0. && p.1 <= self.h
    }
}

/// What a place on a layout is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Title,
    /// In the middle of a first page.
    MainTitle,
    Subtitle,
    Words,
    Any,
    Picture,
    Chart,
    Table,
    Diagram,
    Media,
    Date,
    Foot,
    Number,
    Head,
    /// The page itself, small, on a page of notes.
    Page,
}

impl Role {
    pub fn is_title(self) -> bool {
        matches!(self, Self::Title | Self::MainTitle)
    }

    /// Shown only where a page has one of its own.
    pub fn is_foot(self) -> bool {
        matches!(self, Self::Date | Self::Foot | Self::Number | Self::Head)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Holder {
    pub role: Role,
    pub nth: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub form: Form,
    pub fill: Fill,
    pub line: Line,
    pub shadow: Option<Shadow>,
    pub body: Option<Body>,
    /// Words alone, that grow with what is written.
    pub is_text: bool,
    /// Its fill and line are those of its layout: as long as nothing is written there is nothing to be seen.
    pub plain: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub tile: Arc<Tile>,
    /// What shows through where the picture leaves it open.
    pub back: Fill,
    pub form: Form,
    pub line: Line,
    pub shadow: Option<Shadow>,
    /// It is the first picture of a film, or stands for a sound.
    pub plays: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub graph: Graph,
    /// How somebody else has made it look. Without, it looks as iceoff makes it.
    pub dress: Option<Box<iceoff_chart::dressed::Dress<Fill>>>,
    /// What somebody has put on top of it.
    pub over: Option<Thing>,
    /// What its letters are set in, if not in what the page is.
    pub face: Option<Arc<str>>,
    /// How large its letters are, in points.
    pub size: f32,
    /// What its letters are written in, if somebody has said so.
    pub ink: Option<Colour>,
    /// The numbers behind it, as a workbook.
    pub book: Option<Arc<Vec<u8>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Shape(Shape),
    Picture(Picture),
    Table(Arc<Table>),
    Chart(Arc<Figure>),
    /// Several, in a space of their own: its left, top, width and height.
    Group(Vec<Thing>, [f32; 4]),
    /// Something that is not known here: what stands for it, if there is anything, and its name.
    Other(Vec<Thing>, Arc<str>),
}

/// Where something came from, to be written back where nobody changed it.
#[derive(Debug)]
pub struct Origin {
    /// The how manieth it was of all that is in the same place.
    pub nth: usize,
    pub raw: Arc<str>,
    /// How it was read.
    pub was: Thing,
    pub ties: Vec<Tie>,
}

/// What a name in a piece of a file refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tie {
    pub id: Arc<str>,
    pub kind: Arc<str>,
    pub to: Arc<str>,
    pub outside: bool,
}

#[derive(Clone, Debug)]
pub struct Thing {
    /// For telling it from all others of its page.
    pub id: u32,
    pub name: Arc<str>,
    /// What it shows, for those who can't see it.
    pub told: Arc<str>,
    pub at: Place,
    /// It stands where its layout says.
    pub holder: Option<Holder>,
    pub follows: bool,
    pub hidden: bool,
    pub link: Option<Arc<Link>>,
    pub what: What,
    pub origin: Option<Arc<Origin>>,
    /// Which words of the page's source it shows. A file doesn't say so: it is found out.
    pub part: Option<Portion>,
}

/// Some of the words a page was drawn from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portion {
    pub para: usize,
    pub range: std::ops::Range<usize>,
    /// They stand somewhere else as well, and that is where they are written.
    pub twice: bool,
}

/// What a page was drawn from.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub body: Body,
    /// How, by the name of it.
    pub how: Arc<str>,
    /// Somebody has chosen that. Otherwise it is what suits the words best.
    pub chosen: bool,
}

impl PartialEq for Thing {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id
            && self.at == o.at
            && self.what == o.what
            && self.name == o.name
            && self.told == o.told
            && self.holder == o.holder
            && self.follows == o.follows
            && self.hidden == o.hidden
            && self.link == o.link
    }
}

impl Thing {
    pub fn new(id: u32, at: Place, what: What) -> Self {
        Self { at, follows: false, hidden: false, holder: None, id, link: None, name: "".into(), origin: None, part: None, told: "".into(), what }
    }

    pub fn body(&self) -> Option<&Body> {
        match &self.what {
            What::Shape(s) => s.body.as_ref(),
            _ => None,
        }
    }

    pub fn body_mut(&mut self) -> Option<&mut Body> {
        match &mut self.what {
            What::Shape(s) => s.body.as_mut(),
            _ => None,
        }
    }

    /// Only shown while somebody works on the page: it says what could be put there.
    pub fn is_waiting(&self) -> bool {
        self.holder.is_some()
            && match &self.what {
                What::Shape(s) => (s.plain || s.fill == Fill::None && !s.line.is_seen()) && s.body.as_ref().is_none_or(Body::is_empty),
                _ => false,
            }
    }

    /// The same without anything of the file it came from, for going into another one.
    #[must_use]
    pub fn alone(&self) -> Self {
        let mut made = Self { origin: None, ..self.clone() };
        if let What::Group(all, _) | What::Other(all, _) = &mut made.what {
            *all = all.iter().map(Self::alone).collect();
        }
        made
    }

    /// This one and all inside it.
    pub fn each(&self, f: &mut dyn FnMut(&Thing)) {
        f(self);
        if let What::Group(all, _) | What::Other(all, _) = &self.what {
            for t in all {
                t.each(f);
            }
        }
    }
}

/// How a page comes, when it takes the place of the one before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Come {
    #[default]
    Cut,
    Fade,
    /// Pushes the other one away.
    Push(Toward),
    /// Is uncovered from one side to the other.
    Wipe(Toward),
    /// What is on both pages goes from one place to the other.
    Morph,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Toward {
    #[default]
    Left,
    Up,
    Right,
    Down,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: Arc<str>,
    pub palette: Palette,
    /// For titles, and for the rest: Latin, and Chinese.
    pub fonts: [(Arc<str>, Arc<str>); 2],
}

impl Default for Theme {
    fn default() -> Self {
        let none = || ("".into(), "".into());
        Self { fonts: [none(), none()], name: "".into(), palette: Palette::default() }
    }
}

/// What pages of one kind have in common.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub name: Arc<str>,
    /// Its part in the file, for finding it again.
    pub part: Arc<str>,
    /// How a file calls its kind: `title`, `obj`, `blank`.
    pub kind: Arc<str>,
    /// What lies under every page of it, from the master and from itself.
    pub under: Vec<Thing>,
    /// Places to be filled, with all they have from the master.
    pub places: Vec<Thing>,
    pub back: Fill,
    pub theme: Arc<Theme>,
    pub palette: Palette,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// By which a file knows it. Never changes.
    pub id: u32,
    pub layout: usize,
    pub things: Vec<Arc<Thing>>,
    /// Its own, if it has one.
    pub back: Option<Fill>,
    /// Where it makes other things of dark and light than its layout.
    pub palette: Option<Palette>,
    /// Without what its layout and master show.
    pub bare: bool,
    pub hidden: bool,
    pub come: Come,
    /// After so many seconds the next one comes by itself.
    pub stays: Option<f32>,
    /// What is seen only after so many presses: the thing, the paragraph if it is one alone, and the how manieth press.
    pub steps: Vec<Cue>,
    /// What is said while it is shown.
    pub notes: Vec<Arc<str>>,
    /// Its part in the file.
    pub part: Option<Arc<str>>,
    /// What was written, where the page was drawn from it.
    pub source: Option<Arc<Source>>,
}

impl Page {
    /// How often one has to press until all of it is there.
    pub fn presses(&self) -> usize {
        self.steps.iter().map(|c| c.press).max().unwrap_or(0)
    }

    /// Whether a thing, or a paragraph of it, is there after so many presses.
    pub fn is_there(&self, thing: u32, para: Option<usize>, press: usize) -> bool {
        let mut own = self.steps.iter().filter(|c| c.thing == thing && c.para == para).peekable();
        // What goes was there from the beginning, and what comes was not.
        let first = own.peek().is_none_or(|c| c.goes);
        own.rfind(|c| c.press <= press).map_or(first, |c| !c.goes)
    }
}

/// Something comes or goes at a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cue {
    pub thing: u32,
    pub para: Option<usize>,
    pub press: usize,
    pub goes: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    /// In points.
    pub size: (f32, f32),
    pub layouts: Vec<Arc<Layout>>,
    pub pages: Vec<Arc<Page>>,
    /// The number the first page has.
    pub first: u32,
    /// What is behind words that stand in no place of a layout.
    pub usual: Arc<Levels>,
}

impl Deck {
    pub fn layout(&self, p: &Page) -> &Layout {
        static NONE: std::sync::OnceLock<Layout> = std::sync::OnceLock::new();
        self.layouts.get(p.layout).map_or_else(|| NONE.get_or_init(Layout::default), |l| l)
    }

    pub fn palette(&self, p: &Page) -> Palette {
        p.palette.unwrap_or_else(|| self.layout(p).palette)
    }

    /// What is behind everything on a page.
    pub fn back<'a>(&'a self, p: &'a Page) -> &'a Fill {
        p.back.as_ref().unwrap_or(&self.layout(p).back)
    }
}

impl Deck {
    /// A number no page has.
    pub fn free_id(&self) -> u32 {
        self.pages.iter().map(|p| p.id).max().unwrap_or(0).max(255) + 1
    }
}

impl Page {
    pub fn thing(&self, id: u32) -> Option<&Arc<Thing>> {
        self.things.iter().find(|t| t.id == id)
    }

    pub fn free_id(&self) -> u32 {
        let mut most = 1;
        for t in &self.things {
            t.each(&mut |t| most = most.max(t.id));
        }
        most + 1
    }

    /// What it is called: its title, or the first words on it.
    pub fn title(&self) -> Option<String> {
        let said = |t: &Arc<Thing>| t.body().map(Body::text).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
        let named = self.things.iter().filter(|t| t.holder.is_some_and(|h| h.role.is_title())).find_map(said);
        named.or_else(|| self.things.iter().filter(|t| t.holder.is_none_or(|h| !h.role.is_foot())).find_map(said))
    }
}
