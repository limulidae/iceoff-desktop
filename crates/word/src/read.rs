//! From Word's paragraphs to iceoff's, and where each came from.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use iceoff_doc::{Block, Para, Picture, Rich, Role, Table};
use roxmltree::{Document, Node};

use crate::flat::{Eyes, Flat};
use crate::styles::{Lists, Says, child, said, val};

/// Where a block comes from.
#[derive(Clone, Debug)]
pub enum Origin {
    Para {
        flat: Arc<Flat>,
        /// How much of its letters is the box of something to do, which iceoff draws itself.
        mark: usize,
    },
    /// A picture in the paragraph, and which of its anchors it is.
    Picture(usize),
    Table,
    /// Something of which only the letters are shown.
    Whole,
}

/// An element right inside the body.
#[derive(Clone, Debug)]
pub struct Part {
    pub range: Range<usize>,
    /// The blocks it gave.
    pub blocks: Range<usize>,
}

#[derive(Default)]
pub struct Found {
    pub parts: Vec<Part>,
    pub blocks: Vec<Block>,
    pub origins: Vec<Origin>,
}

/// Looks a picture's file up by its name in the document.
pub type Pictures<'a> = &'a dyn Fn(&str) -> Option<(Arc<Vec<u8>>, (u32, u32))>;

pub struct Reader<'a> {
    pub eyes: Eyes<'a>,
    pub lists: Lists,
    pub pictures: Pictures<'a>,
    /// What is in each cell of a table, by where the cell begins.
    pub cells: HashMap<usize, Vec<Flat>>,
    /// How wide the lines are, in the file's measure for pictures.
    pub wide: f32,
    /// The size most letters have, in half points.
    usual: u32,
    titled: bool,
    counts: Counts,
}

/// The numbers iceoff gives the points of lists: they begin anew after anything that is no list.
#[derive(Default)]
pub struct Counts([u32; iceoff_doc::DEEPEST as usize + 1]);

impl Counts {
    pub fn next(&mut self, b: &Block) -> u32 {
        let Some(p) = b.as_para().filter(|p| p.role.is_list()) else {
            self.0.fill(0);
            return 0;
        };
        let deep = usize::from(p.depth.min(iceoff_doc::DEEPEST));
        self.0[deep + 1..].fill(0);
        self.0[deep] = if p.role == Role::Number { self.0[deep] + 1 } else { 0 };
        self.0[deep]
    }
}

pub fn body<'a, 'i>(d: &'a Document<'i>) -> Option<Node<'a, 'i>> {
    child(d.root_element(), "body")
}

/// What is right inside the body, but for the last section's settings.
pub fn elements<'a, 'i>(body: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    let mut all: Vec<Node> = body.children().filter(Node::is_element).collect();
    if all.last().is_some_and(|n| n.tag_name().name() == "sectPr") {
        all.pop();
    }
    all
}

/// How wide a line is on the document's paper.
pub fn width(body: Node) -> f32 {
    let of = |n: Option<Node>, name: &str| n.and_then(|n| said(n, name)?.parse::<f32>().ok());
    let section = body.children().rfind(|n| n.tag_name().name() == "sectPr");
    let (size, margin) = (section.and_then(|s| child(s, "pgSz")), section.and_then(|s| child(s, "pgMar")));
    let paper = of(size, "w").unwrap_or(11906.);
    let sides = of(margin, "left").unwrap_or(1440.) + of(margin, "right").unwrap_or(1440.);
    (paper - sides).max(1440.) * 635.
}

/// The settings of a paragraph and the style it names.
pub fn settings<'a, 'i>(p: Node<'a, 'i>) -> (Option<Node<'a, 'i>>, Option<&'a str>) {
    let ppr = child(p, "pPr");
    (ppr, ppr.and_then(|n| val(n, "pStyle")))
}

const BOXES: [(&str, bool); 6] = [("☐", false), ("□", false), ("☑", true), ("☒", true), ("■", true), ("✔", true)];

/// Whether a line begins with a box, how long that is with the space after it, and whether it is ticked.
fn boxed(text: &str) -> Option<(usize, bool)> {
    let (sign, on) = BOXES.iter().find(|b| text.starts_with(b.0))?;
    let rest = &text[sign.len()..];
    let blank = rest.len() - rest.trim_start_matches([' ', '\u{3000}', '\t']).len();
    (blank > 0).then_some((sign.len() + blank, *on))
}

/// The rows of a table and the cells in each, some of which a program may have put into a box of their own.
pub fn within<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Vec<Node<'a, 'i>> {
    let mut made = vec![];
    for c in n.children().filter(Node::is_element) {
        match c.tag_name().name() {
            is if is == name => made.push(c),
            "sdt" => made.extend(child(c, "sdtContent").map(|c| within(c, name)).unwrap_or_default()),
            "customXml" | "ins" => made.extend(within(c, name)),
            _ => {}
        }
    }
    made
}

/// How many columns a cell goes over.
pub fn span(cell: Node) -> usize {
    child(cell, "tcPr").and_then(|p| val(p, "gridSpan")?.parse::<usize>().ok()).unwrap_or(1).clamp(1, 63)
}

fn number(n: Node, name: &str) -> Option<f32> {
    said(n, name)?.trim_end_matches("dxa").parse().ok().filter(|w: &f32| w.is_finite())
}

/// A paragraph with a number that is Word's own.
fn point_of(b: &Block) -> Option<&Para> {
    b.as_para().filter(|p| p.role == Role::Body && p.words.lead() > 0)
}

impl<'a> Reader<'a> {
    pub fn new(eyes: Eyes<'a>, lists: Lists, pictures: Pictures<'a>) -> Self {
        Self { cells: HashMap::new(), counts: Counts::default(), eyes, lists, pictures, titled: false, usual: 24, wide: 1. }
    }

    pub fn read(&mut self, body: Node) -> Found {
        self.wide = width(body);
        self.usual = self.commonest(body);
        let mut found = Found::default();
        for n in elements(body) {
            let from = found.blocks.len();
            match n.tag_name().name() {
                "p" => self.para(n, &mut found),
                "tbl" => {
                    if let Some(t) = self.table(n) {
                        found.blocks.push(Block::Table(t));
                        found.origins.push(Origin::Table);
                    }
                }
                _ => {
                    // Such as a list of contents: its lines are shown, and it goes back as it was.
                    let lines: Vec<String> = n.descendants().filter(|d| d.tag_name().name() == "p").map(|p| self.plain(p)).collect();
                    let text = lines.join("\u{2028}");
                    if !text.trim().is_empty() {
                        let look = iceoff_doc::Look { kept: Some(self.eyes.xml[n.range()].into()), ..Default::default() };
                        found.blocks.push(Block::para(Role::Body, Rich::with(&text, look)));
                        found.origins.push(Origin::Whole);
                    }
                }
            }
            for b in &found.blocks[from..] {
                self.counts.next(b);
            }
            found.parts.push(Part { blocks: from..found.blocks.len(), range: n.range() });
        }
        // Where headings take the first steps of a list, the first points still are the first ones among themselves.
        let mut steps: Vec<u8> = found.blocks.iter().filter_map(point_of).map(|p| p.depth).collect();
        steps.sort_unstable();
        steps.dedup();
        for b in &mut found.blocks {
            if point_of(b).is_some()
                && let Block::Para(p) = b
            {
                p.depth = steps.iter().position(|s| *s == p.depth).unwrap_or(0) as u8;
            }
        }
        found
    }

    fn plain(&self, p: Node) -> String {
        self.eyes.flat(p, &Says::default()).text
    }

    /// The size a run's letters have, if it says one or its style does.
    fn size(&self, run: Node) -> Option<u32> {
        let rpr = child(run, "rPr")?;
        val(rpr, "sz").and_then(|s| s.parse().ok()).or_else(|| self.eyes.styles.letters(val(rpr, "rStyle")?).size)
    }

    /// Each run's size with how many letters have it.
    fn sizes(&self, p: Node) -> Vec<(u32, usize)> {
        let (_, style) = settings(p);
        let usual = self.eyes.styles.says(style).size.unwrap_or(20);
        let runs = p.descendants().filter(|n| n.tag_name().name() == "r");
        let long = |r: Node| r.children().filter(|n| n.tag_name().name() == "t").filter_map(|t| t.text()).map(|t| t.trim().chars().count()).sum();
        runs.map(|r| (self.size(r).unwrap_or(usual), long(r))).filter(|s| s.1 > 0).collect()
    }

    fn commonest(&self, body: Node) -> u32 {
        let mut all: Vec<(u32, usize)> = vec![];
        for (size, n) in body.children().filter(|n| n.tag_name().name() == "p").flat_map(|p| self.sizes(p)) {
            match all.iter_mut().find(|a| a.0 == size) {
                Some(a) => a.1 += n,
                None => all.push((size, n)),
            }
        }
        all.into_iter().max_by_key(|a| a.1).map_or(24, |a| a.0)
    }

    /// Many a document has headings that are only larger letters. They are shown as what they are meant to be.
    fn meant(&mut self, p: Node, flat: &Flat, early: bool) -> Option<Role> {
        let text = flat.text.trim();
        let long = text.chars().count();
        if long == 0 || long > 40 || text.ends_with(['。', '；', '，', '、', '：', ':', ';', ',', '.']) {
            return None;
        }
        let least = self.sizes(p).into_iter().map(|s| s.0).min()? as f32 / self.usual.max(1) as f32;
        if early && !self.titled && least >= 1.25 {
            return Some(Role::Title);
        }
        let bold = flat.segs.iter().all(|s| s.look.bold || flat.text[s.range.clone()].trim().is_empty());
        let article = text.starts_with('第') && iceoff_doc::numbered(text) > 0 && long <= 24;
        match () {
            () if least >= 1.2 || article => Some(Role::Heading(1)),
            () if bold && long <= 30 => Some(Role::Heading(2)),
            () => None,
        }
    }

    fn para(&mut self, p: Node, found: &mut Found) {
        let (ppr, style) = settings(p);
        let own = Says::of(ppr, None);
        let styled = self.eyes.styles.says(style);
        let says = own.clone().or(&styled);
        let names = self.eyes.styles.names(style);
        let is = |name: &str| names.contains(&name);
        let named = names.iter().find_map(|n| n.strip_prefix("heading ")?.trim().parse::<u8>().ok());
        let heading = named.or_else(|| says.outline.filter(|o| *o < 9).map(|o| o + 1)).map(|n| Role::Heading(n.clamp(1, 3)));
        let role = if is("title") { Some(Role::Title) } else { heading };
        // What a heading's style says of its letters goes for the whole of it, and iceoff has its own way of showing one.
        let mut letters = if role.is_some() { Says::default() } else { Says { list: None, outline: None, ..styled } };
        letters.size = None;
        let mut flat = self.eyes.flat(p, &letters);
        let list = says.list.as_deref().filter(|l| *l != "0").map(|l| (l.to_owned(), usize::from(says.deep.unwrap_or(0)).min(8)));
        let label = list.as_ref().and_then(|(l, deep)| self.lists.next(l, *deep).map(|(t, point)| (t, point, self.lists.is_plain(l, *deep))));
        let deep = list.map_or(0, |l| l.1.min(usize::from(iceoff_doc::DEEPEST)) as u8);
        let (mut depth, mut mark, mut lead) = (0, 0, String::new());
        let early = found.blocks.iter().filter(|b| !b.is_empty()).count() < 3;
        let role = match (role, label) {
            (Some(role), Some((text, false, _))) => {
                lead = text;
                role
            }
            (Some(role), _) => role,
            (None, Some((_, true, _))) => {
                depth = deep;
                Role::Bullet
            }
            // Where Word counts on over what is between, iceoff would begin anew. Then its number is shown as it is.
            (None, Some((text, false, true))) if text == format!("{}.", self.counts.0[usize::from(deep)] + 1) => {
                depth = deep;
                Role::Number
            }
            (None, Some((text, ..))) => {
                lead = text;
                depth = deep;
                Role::Body
            }
            (None, None) if is("quote") || is("intense quote") => Role::Quote,
            (None, None) => match boxed(&flat.text) {
                Some((long, on)) => {
                    mark = long;
                    Role::Task(on)
                }
                None if own.outline == Some(9) => Role::Body,
                None => self.meant(p, &flat, early).unwrap_or_default(),
            },
        };
        self.titled |= role == Role::Title;
        if !lead.is_empty() {
            let end = if lead.ends_with(['.', ')', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9']) { " " } else { "\u{3000}" };
            let end = if lead.ends_with(['、', '）', '．']) { "" } else { end };
            flat.lead(&format!("{lead}{end}"), !role.is_heading());
        }
        let pictures: Vec<usize> = (0..flat.anchors.len()).filter(|i| flat.anchors[*i].picture.is_some()).collect();
        let shown: Vec<(usize, Picture)> = pictures.into_iter().filter_map(|i| Some((i, self.picture(&flat, i)?))).collect();
        let mut words = flat.rich();
        if mark > 0 {
            words = words.slice(mark..words.len());
        }
        if !words.is_empty() || shown.is_empty() {
            found.blocks.push(Block::Para(Para { depth, role, words }));
            found.origins.push(Origin::Para { flat: Arc::new(flat), mark });
        }
        for (i, picture) in shown {
            found.blocks.push(Block::Picture(picture));
            found.origins.push(Origin::Picture(i));
        }
    }

    fn picture(&self, flat: &Flat, i: usize) -> Option<Picture> {
        let d = flat.anchors[i].picture.as_ref()?;
        let (file, size) = (self.pictures)(&d.relation)?;
        Some(Picture { caption: Rich::default(), file, share: (d.wide / self.wide).clamp(0.1, 1.), size })
    }

    /// The paragraphs of a cell, and those of a table within it as one.
    fn cell(&mut self, cell: Node) -> Vec<Flat> {
        let mut made = vec![];
        for n in cell.children().filter(Node::is_element) {
            match n.tag_name().name() {
                "tcPr" => {}
                "p" => {
                    let (ppr, style) = settings(n);
                    let styled = self.eyes.styles.says(style);
                    let says = Says::of(ppr, None).or(&styled);
                    let mut flat = self.eyes.flat(n, &styled);
                    if let Some((lead, point)) =
                        says.list.as_deref().filter(|l| *l != "0").and_then(|l| self.lists.next(l, usize::from(says.deep.unwrap_or(0)).min(8)))
                    {
                        flat.lead(&if point { "• ".to_owned() } else { format!("{lead} ") }, true);
                    }
                    made.push(flat);
                }
                _ => {
                    let raw = &self.eyes.xml[n.range()];
                    let text = n.descendants().filter(|d| d.tag_name().name() == "p").map(|p| self.plain(p)).collect::<Vec<_>>().join("\u{2028}");
                    let mut flat = Flat::default();
                    if !text.is_empty() {
                        flat.push(&text, iceoff_doc::Look { kept: Some(raw.into()), ..Default::default() }, Default::default());
                    }
                    made.push(flat);
                }
            }
        }
        made
    }

    fn table(&mut self, t: Node) -> Option<Table> {
        let mut rows: Vec<Vec<Rich>> = vec![];
        for row in within(t, "tr") {
            let skipped = child(row, "trPr").and_then(|p| val(p, "gridBefore")?.parse::<usize>().ok()).unwrap_or(0).min(62);
            let mut made = vec![Rich::default(); skipped];
            for c in within(row, "tc") {
                let flats = self.cell(c);
                made.push(joined(&flats));
                self.cells.insert(c.range().start, flats);
                made.resize(made.len() + span(c) - 1, Rich::default());
            }
            rows.push(made);
        }
        let columns = rows.iter().map(Vec::len).max().filter(|c| *c > 0)?;
        rows.iter_mut().for_each(|r| r.resize(columns, Rich::default()));
        let mut widths: Vec<f32> =
            child(t, "tblGrid").map(|g| within(g, "gridCol").into_iter().filter_map(|c| number(c, "w")).collect()).unwrap_or_default();
        if widths.len() != columns || widths.iter().any(|w| *w <= 0.) {
            widths = vec![1.; columns];
        }
        let sum: f32 = widths.iter().sum();
        // Told to be one, or looking like one: letters in the first row that are all bold.
        let marked = within(t, "tr").first().and_then(|r| child(*r, "trPr")).is_some_and(|p| child(p, "tblHeader").is_some());
        let look = child(t, "tblPr").and_then(|p| child(p, "tblLook")).and_then(|l| {
            let bits = said(l, "val").and_then(|v| u32::from_str_radix(v, 16).ok()).is_some_and(|v| v & 0x20 != 0);
            said(l, "firstRow").map(|f| f == "1" || f == "true").or(Some(bits))
        });
        let styled = child(t, "tblPr").and_then(|p| val(p, "tblStyle")).is_some() && look == Some(true);
        let bold = rows.len() > 1 && rows[0].iter().all(|c| c.is_empty() || !c.has(|l| !l.bold)) && rows[0].iter().any(|c| !c.is_empty());
        let head = rows.len() > 1 && (marked || styled || bold);
        Some(Table { head, rows, widths: widths.iter().map(|w| w / sum).collect() })
    }
}

/// The paragraphs of a cell as one, each on a line of its own.
pub fn joined(all: &[Flat]) -> Rich {
    let mut made = Rich::default();
    for (i, f) in all.iter().enumerate() {
        if i > 0 {
            made.push(&Rich::plain("\u{2028}"));
        }
        made.push(&f.rich());
    }
    made
}
