//! From iceoff's blocks back to Word's paragraphs. What nobody touched is copied letter by letter; of a paragraph that was changed, only
//! the letters that are other ones are written anew, and they take on how those beside them are set.

use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;
use std::sync::Arc;

use iceoff_doc::{Block, DEEPEST, Look, Marker, Para, Picture, Rich, Role, Table};
use roxmltree::{Document, Node};

use crate::Word;
use crate::align;
use crate::flat::{Eyes, Flat, Seg, Source};
use crate::fresh;
use crate::raw::{self, PARA, RUN, escaped, letters};
use crate::read::{Counts, Origin, body, elements, joined, settings, span, within};
use crate::styles::{Says, Styles, child, said, val};
use iceoff_office::package::{Changes, Relations, before_end, with_part};

const TYPES: &str = "[Content_Types].xml";

pub struct Writer<'a> {
    word: &'a Word,
    nodes: Vec<Node<'a, 'a>>,
    eyes: Eyes<'a>,
    pub relations: Relations,
    pub changes: Changes,
    styles: Styles,
    /// Numbers for what is added, larger than any there are.
    next: u32,
    now: String,
    /// The list that new points count in, and new numbers.
    lists: [Option<String>; 2],
    /// The list each depth is counting in where the writing is now.
    counting: [Option<String>; DEEPEST as usize + 1],
    /// The list the next paragraph has to count in, if that is another one than it had.
    count_in: Option<String>,
    /// What was written last is a table of ours, and wants room below.
    room: bool,
    /// How the last point was set that Word counts in its own way: what is written after it may be another.
    near: Option<(u8, Pattern)>,
    wide: f32,
}

/// How paragraphs of a kind are set in this file.
#[derive(Clone, Default)]
struct Pattern {
    para: String,
    run: String,
    look: Look,
}

fn same_kind(a: Role, b: Role) -> bool {
    a == b || matches!((a, b), (Role::Task(_), Role::Task(_)))
}

fn marker(m: Marker) -> &'static str {
    match m {
        Marker::Yellow => "<w:highlight w:val=\"yellow\"/>",
        Marker::Green => "<w:highlight w:val=\"green\"/>",
        Marker::Blue => "<w:highlight w:val=\"cyan\"/>",
        Marker::Pink => "<w:highlight w:val=\"magenta\"/>",
    }
}

/// A run's settings, changed where its letters look different now.
fn restyled(settings: &str, was: &Look, is: &Look) -> String {
    let mut made = settings.to_owned();
    if was.bold != is.bold {
        made = raw::set(&made, RUN, "b", Some(if is.bold { "<w:b/>" } else { "<w:b w:val=\"0\"/>" }));
    }
    if was.italic != is.italic {
        made = raw::set(&made, RUN, "i", Some(if is.italic { "<w:i/>" } else { "<w:i w:val=\"0\"/>" }));
    }
    if was.strike != is.strike {
        made = raw::set(&made, RUN, "dstrike", None);
        made = raw::set(&made, RUN, "strike", Some(if is.strike { "<w:strike/>" } else { "<w:strike w:val=\"0\"/>" }));
    }
    if was.underline != is.underline {
        made = raw::set(&made, RUN, "u", Some(if is.underline { "<w:u w:val=\"single\"/>" } else { "<w:u w:val=\"none\"/>" }));
    }
    if was.marker != is.marker {
        made = raw::set(&made, RUN, "highlight", is.marker.map(marker));
    }
    made
}

fn run(settings: &str, inside: &str) -> String {
    if inside.is_empty() {
        return String::new();
    }
    if settings.is_empty() { format!("<w:r>{inside}</w:r>") } else { format!("<w:r><w:rPr>{settings}</w:rPr>{inside}</w:r>") }
}

/// Where each letter of a new text stood in the old one, by the place it begins at.
fn origins(old: &str, new: &str) -> Vec<Option<usize>> {
    let all = |text: &str| text.char_indices().collect::<Vec<(usize, char)>>();
    let (a, b) = (all(old), all(new));
    let only = |all: &[(usize, char)]| all.iter().map(|c| c.1).collect::<Vec<char>>();
    let mut made = vec![None; new.len()];
    for (i, j) in align::pairs(&only(&a), &only(&b)) {
        made[b[j].0] = Some(a[i].0);
    }
    made
}

impl<'a> Writer<'a> {
    pub fn new(word: &'a Word, d: &'a Document<'a>, links: &'a dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let body = body(d)?;
        let largest = d.descendants().filter_map(|n| said(n, "id")?.parse::<u32>().ok()).filter(|n| *n < 1 << 30).max().unwrap_or(0);
        Some(Self {
            changes: Changes::new(),
            eyes: Eyes { links, styles: &word.styles, xml: &word.xml },
            count_in: None,
            counting: Default::default(),
            lists: [None, None],
            next: largest + 1,
            nodes: elements(body),
            now: fresh::now(),
            relations: word.relations.clone(),
            room: false,
            near: None,
            styles: Styles::read(&word.package.text(&word.places.styles).unwrap_or_default()),
            wide: crate::read::width(body),
            word,
        })
    }

    fn number(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    pub fn write(&mut self, new: &[Arc<Block>]) -> String {
        let word = self.word;
        let is = align::blocks(&word.old, new);
        // Which part each of the old blocks is in.
        let mut home = vec![0; word.old.len()];
        for (q, p) in word.parts.iter().enumerate() {
            p.blocks.clone().for_each(|b| home[b] = q);
        }
        let mut stays = vec![false; word.parts.len()];
        is.iter().flatten().for_each(|m| stays[home[m.0]] = true);
        // What has no letters goes after the last thing before it that is still there; so does what must not get lost of what is gone.
        let mut after: HashMap<Option<usize>, String> = HashMap::new();
        let mut last = None;
        for (q, p) in word.parts.iter().enumerate() {
            if stays[q] {
                last = Some(q);
            } else {
                let raw = if p.blocks.is_empty() { word.xml[p.range.clone()].to_owned() } else { self.remains(self.nodes[q]) };
                after.entry(last).or_default().push_str(&raw);
            }
        }
        let (from, to) = match (word.parts.first(), word.parts.last()) {
            (Some(a), Some(b)) => (a.range.start, b.range.end),
            _ => (word.inside, word.inside),
        };
        let mut out = String::with_capacity(word.xml.len() + 1024);
        out.push_str(&word.xml[..from]);
        out.push_str(after.get(&None).map_or("", String::as_str));
        let mut told = vec![false; word.parts.len()];
        let mut j = 0;
        let mut counts = Counts::default();
        let first: Vec<bool> = word.old.iter().map(|b| counts.next(b) == 1).collect();
        while j < new.len() {
            self.count_in = self.counts_in(&new[j], is[j].map(|m| (m.0, self.nodes[home[m.0]], first[m.0])));
            let Some((o, same)) = is[j] else {
                out.push_str(&self.fresh(&new[j]));
                j += 1;
                continue;
            };
            let q = home[o];
            let own = word.parts[q].blocks.clone();
            self.near = self.point_of(q).or(self.near.take());
            // The pictures of a paragraph that stand right after it still, in their order.
            let mut beside = vec![];
            while let Some((p, true)) = is.get(j + 1 + beside.len()).copied().flatten() {
                if own.contains(&p) && matches!(word.origins[p], Origin::Picture(_)) && beside.last().map_or(p > o, |l| p > *l) {
                    beside.push(p);
                } else {
                    break;
                }
            }
            let whole = same && self.count_in.is_none() && o == own.start && beside.len() + 1 == own.len();
            self.room = false;
            let raw = &word.xml[word.parts[q].range.clone()];
            let made = match (&word.origins[o], &*new[j]) {
                _ if whole => raw.to_owned(),
                (Origin::Para { flat, mark }, Block::Para(p)) => {
                    let Some(was) = word.old[o].as_para() else { unreachable!("a paragraph gives one") };
                    let kept: Vec<usize> =
                        beside.iter().filter_map(|b| if let Origin::Picture(a) = word.origins[*b] { Some(a) } else { None }).collect();
                    let flat = flat.clone();
                    self.para(self.nodes[q], &flat, *mark, was, p, &kept)
                }
                (Origin::Picture(a), Block::Picture(p)) => {
                    beside.clear();
                    self.moved_picture(self.nodes[q], *a, &word.old[o], p)
                }
                (Origin::Table, Block::Table(t)) => self.table(self.nodes[q], t),
                (Origin::Whole, _) if same => raw.to_owned(),
                _ => self.fresh(&new[j]),
            };
            out.push_str(&made);
            j += 1 + beside.len();
            if !std::mem::replace(&mut told[q], true) {
                out.push_str(after.get(&Some(q)).map_or("", String::as_str));
            }
        }
        // Word wants a paragraph after a table, and at least one of them.
        if new.last().is_none_or(|b| b.as_table().is_some()) && !word.xml[to..].trim_start().starts_with("<w:p") && !out.ends_with("</w:p>") {
            out.push_str("<w:p/>");
        }
        out.push_str(&word.xml[to..]);
        out
    }

    /// The list a number has to count in, if that is another one than it had. Numbers that follow each other count on, and those after
    /// anything else begin anew.
    fn counts_in(&mut self, b: &Block, was: Option<(usize, Node, bool)>) -> Option<String> {
        let Some(p) = b.as_para().filter(|p| p.role.is_list()) else {
            self.counting = Default::default();
            return None;
        };
        let deep = usize::from(p.depth.min(DEEPEST));
        self.counting[deep + 1..].fill(None);
        if p.role != Role::Number {
            self.counting[deep] = None;
            return None;
        }
        let was = was.filter(|w| self.word.old[w.0].as_para().is_some_and(|o| o.role == Role::Number && o.depth == p.depth));
        let own = was.and_then(|w| {
            let (ppr, style) = settings(w.1);
            Says::of(ppr, None).or(&self.word.styles.says(style)).list
        });
        if let Some(on) = &self.counting[deep] {
            return (own.as_ref() != Some(on)).then(|| on.clone());
        }
        if own.is_some() && was.is_some_and(|w| w.2) {
            self.counting[deep] = own;
            return None;
        }
        let like = own.or_else(|| list_of(&self.pattern(Role::Number, p.depth)?.para));
        let new = match (like, &self.lists[1]) {
            (Some(l), _) => self.begun(&l, deep),
            (None, Some(l)) => self.begun(&l.clone(), deep),
            (None, None) => {
                let l = self.new_list(true);
                self.lists[1] = Some(l.clone());
                l
            }
        };
        self.counting[deep] = Some(new.clone());
        Some(new)
    }

    /// A list like another one that begins to count anew.
    fn begun(&mut self, like: &str, deep: usize) -> String {
        let place = self.word.places.numbering.clone();
        let had = self.changes.get(&place).map(|b| String::from_utf8_lossy(b).into_owned()).or_else(|| self.word.package.text(&place));
        let Some(xml) = had else { return like.to_owned() };
        let Some((kind, id)) = Document::parse(&xml).ok().and_then(|d| {
            let lists = || d.root_element().children().filter(|n| n.tag_name().name() == "num");
            let kind = lists().find(|n| said(*n, "numId") == Some(like)).and_then(|n| val(n, "abstractNumId"))?.to_owned();
            Some((kind, lists().filter_map(|n| said(n, "numId")?.parse::<u32>().ok()).max().unwrap_or(0) + 1))
        }) else {
            return like.to_owned();
        };
        let new = format!(
            "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{}\"/><w:lvlOverride w:ilvl=\"{deep}\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>",
            escaped(&kind)
        );
        self.changes.insert(place, before_end(&xml, &new).into_bytes());
        id.to_string()
    }

    /// The settings of a paragraph that has to count in another list than it did.
    fn counted_in(&mut self, settings: String, depth: u8) -> String {
        match self.count_in.take() {
            Some(l) => {
                let new = format!("<w:numPr><w:ilvl w:val=\"{depth}\"/><w:numId w:val=\"{l}\"/></w:numPr>");
                raw::set(&settings, PARA, "numPr", Some(&new))
            }
            None => settings,
        }
    }

    /// What a paragraph that is gone leaves behind: the end of a section, or half of a field whose other half is somewhere else.
    fn remains(&self, p: Node) -> String {
        if p.tag_name().name() != "p" {
            return String::new();
        }
        let raw = |n: Node| &self.word.xml[n.range()];
        let section = child(p, "pPr").and_then(|n| child(n, "sectPr")).map(raw);
        let ends = |kind: &str| p.descendants().filter(|n| n.tag_name().name() == "fldChar" && said(*n, "fldCharType") == Some(kind)).count();
        let half = if ends("begin") == ends("end") {
            String::new()
        } else {
            let of = |n: &Node| n.descendants().any(|d| matches!(d.tag_name().name(), "fldChar" | "instrText"));
            p.children().filter(|n| n.tag_name().name() == "r" && of(n)).map(raw).collect()
        };
        match (section, half.is_empty()) {
            (None, true) => String::new(),
            (s, _) => format!("<w:p>{}{half}</w:p>", s.map_or(String::new(), |s| format!("<w:pPr>{s}</w:pPr>"))),
        }
    }

    /// How most paragraphs of a kind are set in this file, if it has any.
    fn pattern(&self, role: Role, depth: u8) -> Option<Pattern> {
        let mut all: Vec<(Pattern, usize)> = vec![];
        for (q, part) in self.word.parts.iter().enumerate() {
            let Some(b) = part.blocks.clone().next() else { continue };
            let (Origin::Para { flat, .. }, Some(p)) = (&self.word.origins[b], self.word.old[b].as_para()) else { continue };
            if !same_kind(p.role, role) || p.depth != depth || p.words.text().trim().is_empty() || (role == Role::Body && flat.counted() > 0) {
                continue;
            }
            let Some(seg) = flat.segs.iter().filter(|s| !s.source.counted && s.look.kept.is_none()).max_by_key(|s| s.range.len()) else { continue };
            let raw = child(self.nodes[q], "pPr").map_or("", |n| raw::inside(&self.word.xml[n.range()]));
            let para = ["sectPr", "pPrChange", "framePr"].iter().fold(raw.to_owned(), |all, name| raw::set(&all, PARA, name, None));
            let para = undecided(&para, None);
            match all.iter_mut().find(|(p, _)| p.para == para && p.run == seg.source.settings) {
                Some((_, n)) => *n += 1,
                None => all.push((Pattern { look: seg.look.clone(), para, run: raw::set(&seg.source.settings, RUN, "rPrChange", None) }, 1)),
            }
        }
        all.into_iter().rev().max_by_key(|(_, n)| *n).map(|a| a.0)
    }

    /// How the first point of a list is set that Word counts in its own way.
    fn any_point(&self, depth: u8) -> Option<(u8, Pattern)> {
        let all = || (0..self.word.parts.len()).filter_map(|q| self.point_of(q));
        all().find(|p| p.0 == depth).or_else(|| all().next())
    }

    fn point_of(&self, q: usize) -> Option<(u8, Pattern)> {
        let b = self.word.parts[q].blocks.clone().next()?;
        let Origin::Para { flat, .. } = &self.word.origins[b] else { return None };
        let depth = self.word.old[b].as_para()?.depth;
        flat.segs.first().filter(|s| s.look.is_counted())?;
        let seg = flat.segs.iter().find(|s| !s.source.counted && s.look.kept.is_none())?;
        let raw = child(self.nodes[q], "pPr").map_or("", |n| raw::inside(&self.word.xml[n.range()]));
        let para = ["sectPr", "pPrChange", "framePr"].iter().fold(raw.to_owned(), |all, name| raw::set(&all, PARA, name, None));
        let run = raw::set(&seg.source.settings, RUN, "rPrChange", None);
        Some((depth, Pattern { look: seg.look.clone(), para: undecided(&para, None), run }))
    }

    /// The settings of a paragraph of a kind, as Word's own styles have it.
    fn styled(&mut self, role: Role, depth: u8) -> Pattern {
        let mut made = Pattern::default();
        let name = match role {
            Role::Title => "title",
            Role::Heading(1) => "heading 1",
            Role::Heading(2) => "heading 2",
            Role::Heading(_) => "heading 3",
            Role::Quote => "quote",
            Role::Bullet | Role::Number => {
                // Which list a number counts in is settled by what is before it.
                let list = match (role, &self.lists[0]) {
                    (Role::Number, _) => String::new(),
                    (_, Some(l)) => l.clone(),
                    (_, None) => self.new_list(false),
                };
                if role != Role::Number {
                    self.lists[0] = Some(list.clone());
                }
                made.para = format!("<w:numPr><w:ilvl w:val=\"{depth}\"/><w:numId w:val=\"{list}\"/></w:numPr>");
                return made;
            }
            Role::Task(_) => {
                made.para = "<w:ind w:left=\"360\" w:hanging=\"360\"/>".into();
                return made;
            }
            Role::Body => return made,
        };
        made.para = format!("<w:pStyle w:val=\"{}\"/>", escaped(&self.style(name)));
        made
    }

    /// The id of a style by its name. One the file lacks is added to it.
    fn style(&mut self, name: &str) -> String {
        if let Some(id) = self.styles.named(name) {
            return id.to_owned();
        }
        let place = self.word.places.styles.clone();
        let had = self.changes.get(&place).map(|b| String::from_utf8_lossy(b).into_owned()).or_else(|| self.word.package.text(&place));
        let (id, new) = fresh::style(name);
        let xml = before_end(&had.unwrap_or_else(|| fresh::NO_STYLES.to_owned()), &new);
        self.styles = Styles::read(&xml);
        if self.word.package.part(&place).is_none() {
            self.relations.add("styles", &place, "styles.xml", false);
            self.kind_of_part(&place, fresh::STYLES);
        }
        self.changes.insert(place, xml.into_bytes());
        id
    }

    fn new_list(&mut self, numbers: bool) -> String {
        let place = self.word.places.numbering.clone();
        let had = self.changes.get(&place).map(|b| String::from_utf8_lossy(b).into_owned()).or_else(|| self.word.package.text(&place));
        if self.word.package.part(&place).is_none() {
            self.relations.add("numbering", &place, "numbering.xml", false);
            self.kind_of_part(&place, fresh::NUMBERING);
        }
        let xml = had.unwrap_or_else(|| fresh::NO_LISTS.to_owned());
        let largest = Document::parse(&xml).ok().and_then(|d| {
            let of = |n: Node| said(n, "abstractNumId").or(said(n, "numId"))?.parse::<u32>().ok();
            d.root_element().children().filter_map(of).max()
        });
        let id = largest.unwrap_or(0) + 1;
        let kind = fresh::list(id, numbers);
        // All kinds of lists have to stand before the lists themselves.
        let first = xml.find("<w:num ").unwrap_or_else(|| xml.rfind("</").unwrap_or(xml.len()));
        let xml = if xml.trim_end().ends_with("/>") { before_end(&xml, &kind) } else { format!("{}{kind}{}", &xml[..first], &xml[first..]) };
        let xml = before_end(&xml, &format!("<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{id}\"/></w:num>"));
        self.changes.insert(place, xml.into_bytes());
        id.to_string()
    }

    fn kind_of_part(&mut self, place: &str, kind: &str) {
        let types = with_part(&self.had_types(), place, kind);
        self.changes.insert(TYPES.into(), types.into_bytes());
    }

    fn had_types(&self) -> String {
        let made = self.changes.get(TYPES).map(|b| String::from_utf8_lossy(b).into_owned());
        made.or_else(|| self.word.package.text(TYPES)).unwrap_or_default()
    }

    fn types(&mut self, new: &str) {
        let had = self.had_types();
        if !had.contains(new) {
            self.changes.insert(TYPES.into(), before_end(&had, new).into_bytes());
        }
    }

    // Paragraphs

    fn para(&mut self, p: Node, flat: &Flat, mark: usize, was: &Para, is: &Para, pictures: &[usize]) -> String {
        let raw = &self.word.xml[p.range()];
        let mut settings = child(p, "pPr").map_or("", |n| raw::inside(&self.word.xml[n.range()])).to_owned();
        let mut base = None;
        // Where only another number is shown, nothing changed.
        let bare = |w: &Rich| w.slice(flat.lead_of(w)..w.len());
        let shown = flat.counted() > 0 && flat.lead_of(&is.words) > 0;
        if shown
            && was.role == is.role
            && was.depth == is.depth
            && self.count_in.is_none()
            && flat.anchors.is_empty()
            && bare(&was.words) == bare(&is.words)
        {
            return raw.to_owned();
        }
        if !same_kind(was.role, is.role) || was.depth != is.depth {
            let section = raw::get(&settings, "sectPr").map(str::to_owned);
            let pattern = match self.pattern(is.role, is.depth) {
                Some(p) => p,
                None => {
                    let made = self.styled(is.role, is.depth);
                    let mut left = settings.clone();
                    for name in ["pStyle", "numPr", "outlineLvl"]
                        .into_iter()
                        .chain((made.para.contains("<w:ind") || made.para.contains("numPr")).then_some("ind"))
                    {
                        left = raw::set(&left, PARA, name, None);
                    }
                    for (name, r) in raw::children(&made.para) {
                        left = raw::set(&left, PARA, name, Some(&made.para[r]));
                    }
                    Pattern { para: left, ..made }
                }
            };
            settings = raw::set(&pattern.para, PARA, "sectPr", section.as_deref());
            // Letters that were only set larger to be a heading are not that any more.
            if self.pattern(is.role, is.depth).is_some() {
                base = Some(pattern);
            }
        }
        settings = self.counted_in(settings, is.depth);
        // Who writes into a number that Word counts, or takes it out, wants what they wrote.
        if flat.counted() > 0 && flat.lead_of(&is.words) == 0 {
            settings = raw::set(&settings, PARA, "numPr", Some("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"0\"/></w:numPr>"));
        }
        // A short line in bold would be taken for a heading the next time. It says that it is none.
        if is.role == Role::Body && !is.words.is_empty() && !is.words.has(|l| !l.bold && l.kept.is_none()) && is.words.text().chars().count() <= 40 {
            settings = raw::set(&settings, PARA, "outlineLvl", Some("<w:outlineLvl w:val=\"9\"/>"));
        }
        settings = undecided(&settings, self.fate(&is.words).as_deref());
        let made = self.runs(flat, mark, is, base.as_ref(), pictures);
        let around = if settings.is_empty() { String::new() } else { format!("<w:pPr>{settings}</w:pPr>") };
        format!("{}{around}{made}</w:p>", raw::open(raw).trim_end_matches("/>").trim_end_matches('>').to_owned() + ">")
    }

    /// Whether a paragraph as a whole was put in or taken out and nobody has decided on it: the tag that says so.
    fn fate(&mut self, words: &Rich) -> Option<String> {
        let none = |l: &Look| !l.gone && l.wet.as_ref().is_some_and(|w| w.is_empty());
        let runs = words.runs();
        match () {
            () if runs.is_empty() => None,
            () if words.is_gone() => Some(format!("<w:del {}/>", self.signed())),
            () if runs.iter().all(|r| none(&r.look)) => Some(format!("<w:ins {}/>", self.signed())),
            () => None,
        }
    }

    fn signed(&mut self) -> String {
        format!("w:id=\"{}\" w:author=\"iceoff\" w:date=\"{}\"", self.number(), self.now)
    }

    fn link(&mut self, to: &str) -> String {
        if let Some(name) = to.strip_prefix('#') {
            return format!("<w:hyperlink w:anchor=\"{}\">", escaped(name));
        }
        let id = self.relations.add("hyperlink", to, to, true);
        format!("<w:hyperlink xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{id}\">")
    }

    /// The letters of a paragraph, as runs.
    fn runs(&mut self, flat: &Flat, mark: usize, is: &Para, base: Option<&Pattern>, pictures: &[usize]) -> String {
        let counted = flat.counted();
        // The number that Word counts is not written.
        let words = is.words.slice(flat.lead_of(&is.words)..is.words.len());
        let skip = counted.max(mark);
        let mut out = Out::default();
        if let Role::Task(on) = is.role {
            let had = flat.segs.iter().find(|s| s.range.start < mark);
            match had.and_then(|s| Some((s, s.look.kept.as_ref()?))) {
                // A box that Word itself can tick.
                Some((s, kept)) if s.range.end <= mark => {
                    out.push(&ticked(kept, on));
                    out.push(&run(&s.source.settings, &letters(&flat.text[s.range.end..mark], false)));
                }
                _ => {
                    let blank = if mark > 0 { flat.text[..mark].chars().skip(1).collect() } else { " ".to_owned() };
                    let settings = had.map(|s| s.source.settings.clone()).or(base.map(|b| b.run.clone())).unwrap_or_default();
                    out.push(&run(&settings, &letters(&format!("{}{blank}", if on { '☑' } else { '☐' }), false)));
                }
            }
        }
        let from = origins(&flat.text[skip..], words.text());
        let from: Vec<Option<usize>> = from.into_iter().map(|f| f.map(|f| f + skip)).collect();
        let seg_at = |at: usize| flat.segs.iter().position(|s| s.range.contains(&at));
        // New letters are set as those before them, or else as those after.
        let mut of: Vec<Option<usize>> = from.iter().map(|f| f.and_then(seg_at)).collect();
        let plain = |s: &Seg| s.look.kept.is_none() && !s.source.counted;
        let mut near = None;
        for (at, _) in words.text().char_indices() {
            match of[at] {
                Some(s) if plain(&flat.segs[s]) => near = Some(s),
                Some(_) => {}
                None => of[at] = near,
            }
        }
        let first = of.iter().flatten().copied().find(|s| plain(&flat.segs[*s])).or_else(|| flat.segs.iter().position(plain));
        let mut anchors = flat.anchors.iter().enumerate().filter(|(i, a)| a.picture.is_none() || pictures.contains(i)).peekable();
        let mut last_wet: Option<Arc<Rich>> = None;
        for (range, look) in words.runs_in(0..words.len()) {
            if let Some(kept) = look.kept.as_ref().filter(|_| !look.is_counted()) {
                let at = from[range.start];
                while let Some((_, a)) = anchors.next_if(|(_, a)| at.is_some_and(|at| a.at <= at)) {
                    out.push(&a.raw);
                }
                let seg = flat
                    .segs
                    .iter()
                    .find(|s| s.look.kept.as_ref() == Some(kept))
                    .filter(|s| flat.text[s.range.clone()] == words.text()[range.clone()]);
                // It is written only into the file it is from, where what it speaks of is.
                if seg.is_some() || self.word.pieces.get(kept).is_some_and(|t| *t == words.text()[range.clone()]) {
                    let source = seg.map(|s| s.source.clone()).unwrap_or_default();
                    self.around(&mut out, look, &source, seg.map(|s| &s.look));
                    out.push(kept);
                    continue;
                }
            }
            let mut from_here = range.start;
            let ends: Vec<usize> = words.text()[range.clone()].char_indices().map(|(i, _)| range.start + i).skip(1).chain([range.end]).collect();
            for end in ends {
                // As long as the letters are of one piece they go on in one run.
                let on = end < range.end
                    && of[end] == of[from_here]
                    && !anchors.peek().is_some_and(|(_, a)| from[end].is_some_and(|f| a.at <= f && from[from_here].is_none_or(|b| a.at > b)));
                if on {
                    continue;
                }
                let text = &words.text()[from_here..end];
                while let Some((_, a)) = anchors.next_if(|(_, a)| from[from_here].is_some_and(|f| a.at <= f)) {
                    out.push(&a.raw);
                }
                let seg = of[from_here].or(first).map(|s| &flat.segs[s]);
                let source = seg.map(|s| s.source.clone()).unwrap_or_default();
                let (had, settings) = match base {
                    Some(b) => (b.look.clone(), b.run.clone()),
                    None => seg.map(|s| (s.look.clone(), s.source.settings.clone())).unwrap_or_default(),
                };
                let settings = raw::set(&restyled(&settings, &had, look), RUN, "rPrChange", None);
                // What stood here before is said once, before what stands here now.
                if let Some(w) = look.wet.as_ref().filter(|w| !look.gone && !w.is_empty() && !last_wet.as_ref().is_some_and(|l| Arc::ptr_eq(l, w))) {
                    let gone = Look { gone: true, ..look.clone() };
                    self.around(&mut out, &gone, &Source::default(), None);
                    for (r, l) in w.runs_in(0..w.len()) {
                        out.push(&run(&restyled(&settings, look, l), &letters(&w.text()[r], true)));
                    }
                }
                last_wet.clone_from(&look.wet);
                let fresh = Source { change: source.change.clone(), ..Source::default() };
                let own = if of[from_here].is_some() || look.link.is_none() { &source } else { &fresh };
                self.around(&mut out, look, own, seg.map(|s| &s.look));
                out.push(&run(&settings, &letters(text, look.gone)));
                from_here = end;
            }
        }
        out.end();
        for (_, a) in anchors {
            out.push(&a.raw);
        }
        out.made
    }

    /// Opens the link and the change that what comes next is in.
    fn around(&mut self, out: &mut Out, look: &Look, source: &Source, was: Option<&Look>) {
        let link = match &look.link {
            None => None,
            Some(to) => match &source.link {
                Some((_, open)) if was.is_some_and(|w| w.link.as_ref() == Some(to)) => Some(open.clone()),
                _ if out.to.as_ref() == Some(to) => out.link.clone(),
                _ => Some(self.link(to)),
            },
        };
        out.link(link);
        out.to.clone_from(&look.link);
        let change = look.wet.as_ref().map(|_| match &source.change {
            // What was moved is taken out in one place and put in at another, as anything else is.
            Some((gone, open)) if *gone == look.gone && !open.starts_with("<w:move") => (look.gone, open.clone()),
            _ if out.change.as_ref().is_some_and(|c| c.0 == look.gone) => out.change.clone().unwrap_or_default(),
            _ => (look.gone, format!("<w:{} {}>", if look.gone { "del" } else { "ins" }, self.signed())),
        });
        out.change(change);
    }

    // What is new

    fn fresh(&mut self, b: &Block) -> String {
        match b {
            Block::Para(p) => self.fresh_para(p),
            Block::Table(t) => {
                self.room = true;
                self.fresh_table(t)
            }
            Block::Picture(p) => {
                let drawing = self.drawing(p);
                let caption =
                    if p.caption.is_empty() { String::new() } else { self.fresh_para(&Para { words: p.caption.clone(), ..Para::default() }) };
                format!("<w:p>{}</w:p>{caption}", run("", &drawing))
            }
        }
    }

    fn fresh_para(&mut self, p: &Para) -> String {
        if p.words.lead() > 0
            && let Some((_, like)) = self.near.clone().filter(|n| n.0 == p.depth).or_else(|| self.any_point(p.depth))
        {
            self.room = false;
            let words = p.words.slice(p.words.lead()..p.words.len());
            return self.set_para(&Para { words, ..p.clone() }, &like);
        }
        let mut pattern = match self.pattern(p.role, p.depth) {
            Some(p) => p,
            None => {
                let mut made = self.styled(p.role, p.depth);
                if p.words.text().matches('\t').count() == 1 {
                    // What stands after the tab ends with the line, as it does in iceoff.
                    let end = (self.wide / 635.) as u32;
                    made.para = raw::set(&made.para, PARA, "tabs", Some(&format!("<w:tabs><w:tab w:val=\"right\" w:pos=\"{end}\"/></w:tabs>")));
                }
                if self.room && !p.role.is_heading() {
                    made.para = raw::set(&made.para, PARA, "spacing", Some("<w:spacing w:before=\"200\"/>"));
                }
                made
            }
        };
        self.room = false;
        pattern.para = self.counted_in(pattern.para, p.depth);
        self.set_para(p, &pattern)
    }

    fn set_para(&mut self, p: &Para, pattern: &Pattern) -> String {
        let settings = undecided(&pattern.para, self.fate(&p.words).as_deref());
        let made = self.runs(&Flat::default(), 0, p, Some(pattern), &[]);
        format!("<w:p>{}{made}</w:p>", if settings.is_empty() { String::new() } else { format!("<w:pPr>{settings}</w:pPr>") })
    }

    fn drawing(&mut self, p: &Picture) -> String {
        let (ending, kind) = match &p.file[..] {
            [0x89, b'P', ..] => ("png", "image/png"),
            [0xff, 0xd8, ..] => ("jpeg", "image/jpeg"),
            [b'G', b'I', ..] => ("gif", "image/gif"),
            [b'B', b'M', ..] => ("bmp", "image/bmp"),
            [b'R', b'I', b'F', b'F', ..] => ("webp", "image/webp"),
            _ => ("tiff", "image/tiff"),
        };
        let n = self.number();
        let folder = self.word.main.rsplit_once('/').map_or(String::new(), |f| format!("{}/", f.0));
        let name = format!("media/iceoff{n}.{ending}");
        let id = self.relations.add("image", &format!("{folder}{name}"), &name, false);
        self.changes.insert(format!("{folder}{name}"), p.file.to_vec());
        self.types(&format!("<Default Extension=\"{ending}\" ContentType=\"{kind}\"/>"));
        let wide = self.wide * p.share.clamp(0.05, 1.);
        fresh::drawing(&id, n, (wide as u64, (wide * p.size.1 as f32 / p.size.0.max(1) as f32) as u64), p.caption.text())
    }

    /// A picture that stands by itself now, as large as it is now.
    fn moved_picture(&mut self, p: Node, anchor: usize, old: &Block, is: &Picture) -> String {
        let flat = self.eyes.flat(p, &Says::default());
        let (Some(a), Block::Picture(was)) = (flat.anchors.get(anchor), old) else {
            return self.fresh(&Block::Picture(is.clone()));
        };
        let raw = if (was.share - is.share).abs() > 0.002 { fresh::resized(&a.raw, is.share / was.share) } else { a.raw.clone() };
        let settings = child(p, "pPr").map(|n| raw::set(raw::inside(&self.word.xml[n.range()]), PARA, "sectPr", None)).unwrap_or_default();
        let caption = if is.caption.is_empty() { String::new() } else { self.fresh_para(&Para { words: is.caption.clone(), ..Para::default() }) };
        let alone = flat.text.is_empty();
        // It keeps what the paragraph has besides, if that had nothing but the picture.
        let others: String =
            if alone { flat.anchors.iter().filter(|b| b.picture.is_none()).map(|b| b.raw.as_str()).collect() } else { String::new() };
        let section = child(p, "pPr").and_then(|n| child(n, "sectPr")).filter(|_| alone).map_or("", |n| &self.word.xml[n.range()]);
        format!("<w:p><w:pPr>{settings}{section}</w:pPr>{others}{raw}</w:p>{caption}")
    }

    // Tables

    fn table(&mut self, t: Node, is: &Table) -> String {
        let at = t.range().start;
        let rows = within(t, "tr");
        // The cells there are, each with the column it begins in, and what is in them.
        let mut cells: Vec<Vec<(usize, Node, Vec<Flat>)>> = vec![];
        for r in &rows {
            let mut column = child(*r, "trPr").and_then(|p| val(p, "gridBefore")?.parse::<usize>().ok()).unwrap_or(0);
            let mut made = vec![];
            for c in within(*r, "tc") {
                let flats = self.word.cells.get(&c.range().start).cloned().unwrap_or_default();
                made.push((column, c, flats));
                column += span(c);
            }
            cells.push(made);
        }
        let columns = cells.iter().flat_map(|r| r.last().map(|c| c.0 + span(c.1))).max().unwrap_or(1);
        let text = |r: usize, c: usize| cells[r].iter().find(|x| x.0 == c).map(|x| joined(&x.2)).unwrap_or_default();
        let old: Vec<Vec<Rich>> = (0..rows.len()).map(|r| (0..columns).map(|c| text(r, c)).collect()).collect();
        let moved = if columns == is.columns() && rows.len() == is.rows.len() { uncovered(&cells, is) } else { None };
        let is = moved.as_ref().unwrap_or(is);
        // Which of the old columns each is, and then which of the old rows.
        let across: Vec<Option<usize>> = if columns == is.columns() {
            (0..columns).map(Some).collect()
        } else {
            let of = |all: &[Vec<Rich>], c: usize| all.iter().map(|r| r[c].text().to_owned()).collect::<Vec<_>>();
            let (a, b): (Vec<_>, Vec<_>) = ((0..columns).map(|c| of(&old, c)).collect(), (0..is.columns()).map(|c| of(&is.rows, c)).collect());
            let mut made = vec![None; is.columns()];
            align::pairs(&a, &b).into_iter().for_each(|(i, j)| made[j] = Some(i));
            made
        };
        let seen: Vec<Vec<&Rich>> = old.iter().map(|r| across.iter().flatten().map(|c| &r[*c]).collect()).collect();
        let now: Vec<Vec<&Rich>> = is.rows.iter().map(|r| r.iter().zip(&across).filter(|a| a.1.is_some()).map(|a| a.0).collect()).collect();
        let mut down: Vec<Option<usize>> = vec![None; now.len()];
        align::pairs(&seen, &now).into_iter().for_each(|(i, j)| down[j] = Some(i));
        self.rows_between(&mut down, &seen, &now);
        let mut edits: Vec<(Range<usize>, String)> = vec![];
        let end = rows.last().map_or_else(|| t.range().end - "</w:tbl>".len(), |r| r.range().end);
        // Rows that are gone go, and new ones are put before the next that is still there.
        for (i, r) in rows.iter().enumerate() {
            if !down.contains(&Some(i)) {
                edits.push((r.range(), String::new()));
            }
        }
        for (j, row) in is.rows.iter().enumerate() {
            match down[j] {
                Some(i) => self.row(&cells[i], row, &across, &mut edits),
                None => {
                    let next = down[j + 1..].iter().flatten().next().map_or(end, |i| rows[*i].range().start);
                    let like = down[..j].iter().rev().flatten().next().or(down[j + 1..].iter().flatten().next()).copied().unwrap_or(0);
                    let new = match rows.get(like) {
                        Some(r) => self.new_row(*r, &cells[like], row, &across, columns),
                        None => self.plain_row(row, false),
                    };
                    edits.push((next..next, new));
                }
            }
        }
        self.grid(t, is, columns, &across, &mut edits);
        edits.sort_by_key(|e| (e.0.start, e.0.end));
        let raw = &self.word.xml[t.range()];
        let mut made = String::with_capacity(raw.len());
        let mut done = 0;
        for (r, new) in edits {
            let (from, to) = (r.start - at, r.end - at);
            if from >= done {
                made.push_str(&raw[done..from]);
                made.push_str(&new);
                done = to;
            }
        }
        made.push_str(&raw[done..]);
        made
    }

    /// Rows between the same two others that were changed are the same rows, one after the other.
    fn rows_between(&self, down: &mut [Option<usize>], old: &[Vec<&Rich>], new: &[Vec<&Rich>]) {
        let mut j = 0;
        while j < down.len() {
            if down[j].is_some() {
                j += 1;
                continue;
            }
            let end = (j..down.len()).find(|k| down[*k].is_some()).unwrap_or(down.len());
            let from = if j == 0 { 0 } else { down[j - 1].map_or(0, |i| i + 1) };
            let to = down.get(end).copied().flatten().unwrap_or(old.len());
            let alike = |i: usize, j: usize| old[i].iter().zip(&new[j]).filter(|(a, b)| !a.is_empty() && a.text() == b.text()).count();
            let (a, b) = (from..to.max(from), j..end);
            if a.len() == b.len() {
                a.zip(b).for_each(|(i, j)| down[j] = Some(i));
            } else {
                let mut free: Vec<usize> = a.collect();
                for j in b {
                    if let Some(k) = (0..free.len()).filter(|k| alike(free[*k], j) > 0).max_by_key(|k| alike(free[*k], j)) {
                        down[j] = Some(free[k]);
                        free.drain(..=k);
                    }
                }
            }
            j = end;
        }
    }

    fn row(&mut self, cells: &[(usize, Node, Vec<Flat>)], row: &[Rich], across: &[Option<usize>], edits: &mut Vec<(Range<usize>, String)>) {
        // Columns that are gone.
        for (c, n, _) in cells {
            if !(*c..c + span(*n)).any(|c| across.contains(&Some(c))) {
                edits.push((n.range(), String::new()));
            }
        }
        for (k, words) in row.iter().enumerate() {
            match across[k] {
                Some(c) => {
                    let Some((first, n, flats)) = cells.iter().find(|x| (x.0..x.0 + span(x.1)).contains(&c)) else { continue };
                    if *first == c && joined(flats) != *words {
                        self.cell(*n, flats, words, edits);
                    }
                }
                None => {
                    let next = across[k + 1..].iter().flatten().find_map(|c| cells.iter().find(|x| x.0 == *c));
                    let like = across[..k].iter().rev().flatten().find_map(|c| cells.iter().find(|x| x.0 == *c)).or(next).or(cells.first());
                    let Some(like) = like else { continue };
                    let at = next.map_or_else(|| cells.last().map_or(0, |c| c.1.range().end), |n| n.1.range().start);
                    let new = self.new_cell(like.1, &like.2, words);
                    edits.push((at..at, new));
                }
            }
        }
    }

    /// Changes the paragraphs of a cell to what stands in it now, line by line.
    fn cell(&mut self, cell: Node, flats: &[Flat], words: &Rich, edits: &mut Vec<(Range<usize>, String)>) {
        let nodes: Vec<Node> = cell.children().filter(|n| n.is_element() && n.tag_name().name() != "tcPr").collect();
        let mut lines = if flats.len() == 1 { vec![words.clone()] } else { split(words) };
        if lines.is_empty() {
            lines.push(Rich::default());
        }
        let same: Vec<String> = flats.iter().map(|f| f.text.clone()).collect();
        let now: Vec<String> = lines.iter().map(|l| l.text().to_owned()).collect();
        let mut of: Vec<Option<usize>> = vec![None; lines.len()];
        align::pairs(&same, &now).into_iter().for_each(|(i, j)| of[j] = Some(i));
        for j in 0..of.len() {
            if of[j].is_none() {
                let from = of[..j].iter().rev().flatten().next().map_or(0, |i| i + 1);
                let to = of[j + 1..].iter().flatten().next().copied().unwrap_or(flats.len());
                of[j] = (from..to).next();
            }
        }
        for (i, n) in nodes.iter().enumerate() {
            // A cell ends with a paragraph, whatever is in it.
            if !of.contains(&Some(i)) {
                edits.push((n.range(), String::new()));
            }
        }
        for (j, line) in lines.iter().enumerate() {
            match of[j] {
                Some(i) if flats[i].rich() == *line => {}
                // A table in the cell, for one. It stays, or is replaced by what is written instead.
                Some(i) if nodes[i].tag_name().name() != "p" => {
                    if flats[i].text != line.text() || line.has(|l| l.kept.is_none()) {
                        let new = self.like(None, None, line);
                        edits.push((nodes[i].range(), new));
                    }
                }
                Some(i) => {
                    let para = Para { words: line.clone(), ..Para::default() };
                    let new = self.para(nodes[i], &flats[i], 0, &Para::default(), &para, &pictures_of(&flats[i]));
                    edits.push((nodes[i].range(), new));
                }
                None => {
                    let like = of[..j].iter().rev().flatten().next().copied().unwrap_or(0);
                    let at = of[j + 1..]
                        .iter()
                        .flatten()
                        .next()
                        .map_or_else(|| nodes.last().map_or(cell.range().end, |n| n.range().end), |i| nodes[*i].range().start);
                    let new = self.like(nodes.get(like).copied(), flats.get(like), line);
                    edits.push((at..at, new));
                }
            }
        }
    }

    /// A new paragraph set as another one is.
    fn like(&mut self, p: Option<Node>, flat: Option<&Flat>, words: &Rich) -> String {
        let seg = flat.and_then(|f| f.segs.iter().filter(|s| !s.source.counted).max_by_key(|s| s.range.len()));
        let mut para = p.and_then(|p| child(p, "pPr")).map_or("", |n| raw::inside(&self.word.xml[n.range()])).to_owned();
        // An empty cell says at its end how letters would be set.
        let end = raw::get(&para, "rPr").map(|r| undecided_run(raw::inside(r))).unwrap_or_default();
        para = undecided(&raw::set(&para, PARA, "sectPr", None), None);
        let lead = if para.contains("<w:numPr") { words.lead() } else { 0 };
        let words = &words.slice(lead..words.len());
        let pattern = match seg {
            Some(s) => Pattern { look: s.look.clone(), para, run: s.source.settings.clone() },
            None => Pattern { look: Look::default(), para, run: end },
        };
        self.set_para(&Para { words: words.clone(), ..Para::default() }, &pattern)
    }

    fn new_cell(&mut self, like: Node, flats: &[Flat], words: &Rich) -> String {
        let settings = child(like, "tcPr").map_or("", |n| raw::inside(&self.word.xml[n.range()]));
        let settings: String =
            raw::children(settings).into_iter().filter(|c| !matches!(c.0, "gridSpan" | "vMerge" | "hMerge")).map(|c| &settings[c.1]).collect();
        let first = like.children().find(|n| n.tag_name().name() == "p");
        let inside: String = split(words).iter().map(|l| self.like(first, flats.first(), l)).collect();
        let inside = if inside.is_empty() { self.like(first, flats.first(), &Rich::default()) } else { inside };
        format!("<w:tc><w:tcPr>{settings}</w:tcPr>{inside}</w:tc>")
    }

    fn new_row(&mut self, like: Node, cells: &[(usize, Node, Vec<Flat>)], row: &[Rich], across: &[Option<usize>], columns: usize) -> String {
        let settings = child(like, "trPr").map_or("", |n| raw::inside(&self.word.xml[n.range()]));
        let settings: String = raw::children(settings)
            .into_iter()
            .filter(|c| !matches!(c.0, "tblHeader" | "ins" | "del" | "gridBefore" | "gridAfter"))
            .map(|c| &settings[c.1])
            .collect();
        let mut made = String::new();
        for (k, words) in row.iter().enumerate() {
            let c = across[k].unwrap_or(k.min(columns - 1));
            let like = cells.iter().find(|x| (x.0..x.0 + span(x.1)).contains(&c)).or(cells.first());
            made.push_str(&match like {
                Some((_, n, flats)) => self.new_cell(*n, flats, words),
                None => format!("<w:tc>{}</w:tc>", self.like(None, None, words)),
            });
        }
        format!("<w:tr>{}{made}</w:tr>", if settings.is_empty() { String::new() } else { format!("<w:trPr>{settings}</w:trPr>") })
    }

    /// The widths of the columns, if they are other ones or more or fewer.
    fn grid(&self, t: Node, is: &Table, columns: usize, across: &[Option<usize>], edits: &mut Vec<(Range<usize>, String)>) {
        let Some(grid) = child(t, "tblGrid") else { return };
        let old: Vec<f32> = within(grid, "gridCol").into_iter().filter_map(|c| said(c, "w")?.parse().ok()).collect();
        let sum: f32 = old.iter().sum();
        let same = old.len() == is.widths.len() && old.iter().zip(&is.widths).all(|(a, b)| (a / sum - b).abs() < 0.004);
        if same || sum <= 0. {
            return;
        }
        let new: Vec<u32> = is.widths.iter().map(|w| (w * sum).round() as u32).collect();
        let all = new.iter().fold(String::new(), |mut all, w| {
            let _ = write!(all, "<w:gridCol w:w=\"{w}\"/>");
            all
        });
        edits.push((grid.range(), format!("<w:tblGrid>{all}</w:tblGrid>")));
        if columns == is.columns() || across.iter().flatten().count() > 0 {
            for row in within(t, "tr") {
                let mut c = 0;
                for cell in within(row, "tc") {
                    let own = c..c + span(cell);
                    c = own.end;
                    let wide: u32 = across.iter().zip(&new).filter(|(a, _)| a.is_some_and(|a| own.contains(&a))).map(|a| a.1).sum();
                    if let Some(n) = child(cell, "tcPr").and_then(|p| child(p, "tcW")).filter(|_| wide > 0) {
                        edits.push((n.range(), format!("<w:tcW w:w=\"{wide}\" w:type=\"dxa\"/>")));
                    }
                }
            }
        }
    }

    fn plain_row(&mut self, row: &[Rich], head: bool) -> String {
        let mut made = String::from(if head { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
        for words in row {
            made.push_str("<w:tc>");
            made.push_str(&self.like(None, None, words));
            made.push_str("</w:tc>");
        }
        made + "</w:tr>"
    }

    fn fresh_table(&mut self, t: &Table) -> String {
        let all = self.wide / 635.;
        let widths: Vec<u32> = t.widths.iter().map(|w| (w * all).round() as u32).collect();
        let mut made = format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/>{}<w:tblLayout w:type=\"fixed\"/>{}</w:tblPr><w:tblGrid>",
            widths.iter().sum::<u32>(),
            fresh::RULES,
            fresh::ROOM
        );
        widths.iter().for_each(|w| made.push_str(&format!("<w:gridCol w:w=\"{w}\"/>")));
        made.push_str("</w:tblGrid>");
        let figures: Vec<bool> = (0..t.columns()).map(|c| t.is_figures(c)).collect();
        for (r, row) in t.rows.iter().enumerate() {
            let head = t.head && r == 0;
            let strong = head || (r > 0 && r + 1 == t.rows.len() && iceoff_doc::is_sum(row[0].text()));
            made.push_str(if head { "<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>" } else { "<w:tr><w:trPr><w:cantSplit/></w:trPr>" });
            for (c, words) in row.iter().enumerate() {
                let line = if head { fresh::HEAD_LINE } else { "" };
                let _ = write!(made, "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>{line}</w:tcPr>", widths[c]);
                // A short table is not cut in two by the end of a page.
                let on = if t.rows.len() <= 14 && r + 1 < t.rows.len() { "<w:keepNext/>" } else { "" };
                let para = format!(
                    "{on}<w:keepLines/><w:spacing w:before=\"40\" w:after=\"40\"/>{}",
                    if figures[c] { "<w:jc w:val=\"right\"/>" } else { "" }
                );
                let pattern =
                    Pattern { look: Look { bold: strong, ..Look::default() }, para, run: if strong { "<w:b/>".into() } else { String::new() } };
                let lines = split(words);
                for l in &lines {
                    let words = if strong {
                        let mut w = l.clone();
                        w.change(0..w.len(), |l| l.bold = true);
                        w
                    } else {
                        l.clone()
                    };
                    made.push_str(&self.set_para(&Para { words, ..Para::default() }, &pattern));
                }
                made.push_str("</w:tc>");
            }
            made.push_str("</w:tr>");
        }
        made + "</w:tbl>"
    }
}

/// All pictures of a cell's paragraph stay where they are: iceoff does not show them there yet.
fn pictures_of(flat: &Flat) -> Vec<usize> {
    (0..flat.anchors.len()).filter(|i| flat.anchors[*i].picture.is_some()).collect()
}

/// Of cells that were made one, only the first has a place for letters. What was written in the others goes there.
fn uncovered(cells: &[Vec<(usize, Node, Vec<Flat>)>], is: &Table) -> Option<Table> {
    let goes_on = |n: Node| child(n, "tcPr").and_then(|p| child(p, "vMerge")).is_some_and(|m| said(m, "val") != Some("restart"));
    let mut made = is.clone();
    let mut any = false;
    for r in 0..cells.len() {
        for c in 0..is.columns() {
            if is.rows[r][c].is_empty() {
                continue;
            }
            let own = |r: usize| cells[r].iter().find(|x| (x.0..x.0 + span(x.1)).contains(&c));
            let mut row = r;
            while row > 0 && own(row).is_some_and(|x| goes_on(x.1)) && own(row).is_some_and(|x| joined(&x.2).is_empty()) {
                row -= 1;
            }
            let Some((first, ..)) = own(row).or_else(|| cells[row].last()) else { continue };
            if (row, *first) != (r, c) {
                let words = std::mem::take(&mut made.rows[r][c]);
                let to = &mut made.rows[row][*first];
                if !to.is_empty() {
                    to.push(&Rich::plain("\u{2028}"));
                }
                to.push(&words);
                any = true;
            }
        }
    }
    any.then_some(made)
}

/// The lines of a cell. What is only shown is one piece, however many lines it has.
fn split(words: &Rich) -> Vec<Rich> {
    let mut made = vec![];
    let mut from = 0;
    for (range, _) in words.runs_in(0..words.len()).filter(|(_, l)| l.kept.is_none()) {
        for (i, c) in words.text()[range.clone()].char_indices().filter(|c| matches!(c.1, '\u{2028}' | '\n')) {
            made.push(words.slice(from..range.start + i));
            from = range.start + i + c.len_utf8();
        }
    }
    made.push(words.slice(from..words.len()));
    made
}

/// The list that settings name.
fn list_of(settings: &str) -> Option<String> {
    let id = raw::get(raw::inside(raw::get(settings, "numPr")?), "numId")?;
    let from = id.find("val=\"")? + 5;
    Some(id[from..from + id[from..].find('"')?].to_owned())
}

/// The settings of a paragraph without a word of whether it was put in or taken out, or with a new one.
fn undecided(settings: &str, fate: Option<&str>) -> String {
    let had = raw::get(settings, "rPr").map(raw::inside);
    if had.is_none() && fate.is_none() {
        return settings.to_owned();
    }
    let run = format!("{}{}", fate.unwrap_or_default(), undecided_run(had.unwrap_or_default()));
    let run = (!run.is_empty()).then(|| format!("<w:rPr>{run}</w:rPr>"));
    raw::set(settings, PARA, "rPr", run.as_deref())
}

fn undecided_run(settings: &str) -> String {
    raw::children(settings).into_iter().filter(|c| !matches!(c.0, "ins" | "del" | "moveFrom" | "moveTo")).map(|c| &settings[c.1]).collect()
}

/// A box of Word's own, ticked or not.
fn ticked(raw: &str, on: bool) -> String {
    let (is, was, sign) = if on { ("1", "0", ['☐', '☒']) } else { ("0", "1", ['☒', '☐']) };
    let said = |v: &str| format!("<w14:checked w14:val=\"{v}\"/>");
    let word = |v: &str| format!("<w14:checked w14:val=\"{v}\"/>").replace('1', "true").replace('0', "false");
    raw.replace(&said(was), &said(is))
        .replace(&word(was), &said(is))
        .replace(sign[0], &sign[1].to_string())
        .replace(if on { '□' } else { '☑' }, if on { "☒" } else { "☐" })
}

/// Runs as they are written, with the links and changes around them.
#[derive(Default)]
struct Out {
    made: String,
    link: Option<String>,
    /// Where that link goes.
    to: Option<Arc<str>>,
    change: Option<(bool, String)>,
}

impl Out {
    fn push(&mut self, raw: &str) {
        self.made.push_str(raw);
    }

    fn end(&mut self) {
        self.change(None);
        self.link(None);
    }

    fn change(&mut self, to: Option<(bool, String)>) {
        if self.change == to {
            return;
        }
        if let Some((gone, _)) = &self.change {
            self.made.push_str(if *gone { "</w:del>" } else { "</w:ins>" });
        }
        if let Some((_, open)) = &to {
            self.made.push_str(open);
        }
        self.change = to;
    }

    fn link(&mut self, to: Option<String>) {
        if self.link == to {
            return;
        }
        self.change(None);
        if self.link.is_some() {
            self.made.push_str("</w:hyperlink>");
        }
        if let Some(open) = &to {
            self.made.push_str(open);
        }
        self.link = to;
    }
}
