//! A paragraph of Word's laid flat: its letters in one line, and for each stretch of them where they come from.

use std::ops::Range;
use std::sync::Arc;

use iceoff_doc::{COUNTED, Look, Marker, Rich};
use roxmltree::Node;

use crate::raw;
use crate::styles::{Says, Styles, child, flag, said, val};

/// Where a stretch of letters comes from.
#[derive(Clone, Debug, Default)]
pub struct Source {
    /// The settings of the run, as they stand there, without the tags around them.
    pub settings: String,
    /// The tag that opens the link it is in, and which link that is.
    pub link: Option<(usize, String)>,
    /// The tag of the change it is part of, if it was put in or taken out by someone and nobody has decided yet.
    pub change: Option<(bool, String)>,
    /// Counted by Word and not in the file at all.
    pub counted: bool,
}

#[derive(Clone, Debug)]
pub struct Seg {
    pub range: Range<usize>,
    pub look: Look,
    pub source: Source,
}

/// Something with no letters, like a bookmark: it stays between the letters it was between.
#[derive(Clone, Debug)]
pub struct Anchor {
    pub at: usize,
    pub raw: String,
    /// The name of a picture's file inside the package, and its size in the file's own measure.
    pub picture: Option<Drawn>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub relation: String,
    pub wide: f32,
    pub high: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub text: String,
    pub segs: Vec<Seg>,
    pub anchors: Vec<Anchor>,
}

pub struct Eyes<'a> {
    pub xml: &'a str,
    pub styles: &'a Styles,
    /// Where a link goes, by its name in the file.
    pub links: &'a dyn Fn(&str) -> Option<String>,
}

#[derive(Clone, Default)]
struct Within {
    link: Option<(usize, String, Arc<str>)>,
    change: Option<(bool, String)>,
}

impl Eyes<'_> {
    fn raw(&self, n: Node) -> &str {
        &self.xml[n.range()]
    }

    /// `says` is what the paragraph's style says of its letters.
    pub fn flat(&self, p: Node, says: &Says) -> Flat {
        let mut made = Flat::default();
        self.go(p, says, &Within::default(), &mut made);
        made
    }

    fn go(&self, p: Node, says: &Says, within: &Within, made: &mut Flat) {
        let all: Vec<Node> = p.children().filter(Node::is_element).collect();
        let mut i = 0;
        while i < all.len() {
            let n = all[i];
            i += 1;
            match n.tag_name().name() {
                "pPr" | "proofErr" | "rPr" => {}
                "r" => {
                    // A field runs from its beginning to its end, over several runs. All of it is one piece.
                    if let Some(end) = field(&all[i - 1..]) {
                        let run = &all[i - 1..i + end];
                        i += end;
                        let raw: String = run.iter().map(|r| self.raw(*r)).collect();
                        self.piece(made, &raw, &shown(run), says, run[0], within);
                    } else {
                        self.run(n, says, within, made);
                    }
                }
                "hyperlink" => {
                    let to = match (said(n, "id").and_then(|id| (self.links)(id)), said(n, "anchor")) {
                        (Some(to), Some(a)) => format!("{to}#{a}"),
                        (Some(to), None) => to,
                        (None, Some(a)) => format!("#{a}"),
                        (None, None) => String::new(),
                    };
                    let open = raw::open(self.raw(n)).to_owned();
                    let link = (!to.is_empty()).then(|| (n.range().start, open, to.into()));
                    self.go(n, says, &Within { link: link.or_else(|| within.link.clone()), ..within.clone() }, made);
                }
                name @ ("ins" | "del" | "moveFrom" | "moveTo") => {
                    let open = raw::open(self.raw(n)).to_owned();
                    self.go(n, says, &Within { change: Some((matches!(name, "del" | "moveFrom"), open)), ..within.clone() }, made);
                }
                "smartTag" | "customXml" => self.go(n, says, within, made),
                _ => {
                    let text = shown(&[n]);
                    if text.is_empty() {
                        made.anchors.push(Anchor { at: made.text.len(), picture: None, raw: self.raw(n).to_owned() });
                    } else {
                        self.piece(made, self.raw(n), &text, says, n, within);
                    }
                }
            }
        }
    }

    fn look(&self, rpr: Option<Node>, says: &Says, within: &Within) -> Look {
        let own = Says::of(None, rpr);
        let named = rpr.and_then(|r| val(r, "rStyle"));
        let of = named.map(|s| self.styles.letters(s)).unwrap_or_default();
        // A link is drawn as one already.
        let line = own.underline.or(if within.link.is_some() { None } else { of.underline }).or(says.underline);
        let marker = rpr.and_then(|r| val(r, "highlight")).and_then(|c| match c {
            "none" | "white" | "black" => None,
            "green" | "darkGreen" => Some(Marker::Green),
            "cyan" | "blue" | "darkBlue" | "darkCyan" => Some(Marker::Blue),
            "magenta" | "red" | "darkRed" | "darkMagenta" => Some(Marker::Pink),
            _ => Some(Marker::Yellow),
        });
        Look {
            bold: own.bold.or(of.bold).or(says.bold).unwrap_or(false),
            gone: within.change.as_ref().is_some_and(|c| c.0),
            italic: own.italic.or(of.italic).or(says.italic).unwrap_or(false),
            kept: None,
            link: within.link.as_ref().map(|l| l.2.clone()),
            marker,
            strike: own.strike.or(of.strike).or(says.strike).unwrap_or(false),
            underline: line.unwrap_or(false) && within.link.is_none(),
            wet: within.change.as_ref().map(|_| Arc::new(Rich::default())),
        }
    }

    fn source(&self, rpr: Option<Node>, within: &Within) -> Source {
        Source {
            change: within.change.clone(),
            counted: false,
            link: within.link.as_ref().map(|l| (l.0, l.1.clone())),
            settings: rpr.map(|r| raw::inside(self.raw(r)).to_owned()).unwrap_or_default(),
        }
    }

    /// Something that is shown and otherwise left alone.
    fn piece(&self, made: &mut Flat, raw: &str, text: &str, says: &Says, like: Node, within: &Within) {
        let rpr = child(like, "rPr").or_else(|| like.descendants().find(|d| d.tag_name().name() == "rPr"));
        let text = if text.is_empty() { "\u{25aa}" } else { text };
        let look = Look { kept: Some(raw.into()), ..self.look(rpr, says, within) };
        made.push(text, look, self.source(rpr, within));
    }

    fn run(&self, r: Node, says: &Says, within: &Within, made: &mut Flat) {
        let rpr = child(r, "rPr");
        let look = self.look(rpr, says, within);
        let source = self.source(rpr, within);
        let hidden = rpr.is_some_and(|r| flag(r, "vanish") == Some(true));
        let around = |n: Node| format!("<w:r>{}{}</w:r>", rpr.map_or("", |r| self.raw(r)), self.raw(n));
        for n in r.children().filter(Node::is_element) {
            let name = n.tag_name().name();
            let text = match name {
                "rPr" | "lastRenderedPageBreak" => continue,
                _ if hidden => "",
                "t" | "delText" => n.text().unwrap_or_default(),
                "tab" | "ptab" => "\t",
                "cr" => "\u{2028}",
                "br" if matches!(said(n, "type"), None | Some("textWrapping")) => "\u{2028}",
                "noBreakHyphen" => "\u{2011}",
                "footnoteReference" | "endnoteReference" => {
                    let id = said(n, "id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(1);
                    self.piece(made, &around(n), &raised(id), says, r, within);
                    continue;
                }
                "sym" => {
                    self.piece(made, &around(n), "", says, r, within);
                    continue;
                }
                "ruby" => {
                    let base = child(n, "rubyBase").map(|b| shown(&[b])).unwrap_or_default();
                    self.piece(made, &around(n), &base, says, r, within);
                    continue;
                }
                "drawing" | "pict" | "object" | "AlternateContent" => {
                    match drawn(n) {
                        Some(d) => made.anchors.push(Anchor { at: made.text.len(), picture: Some(d), raw: around(n) }),
                        None => {
                            let text = shown(&[n]);
                            let text = if text.trim().is_empty() { "〔圖〕".to_owned() } else { format!("〔{}〕", text.trim()) };
                            self.piece(made, &around(n), &text, says, r, within);
                        }
                    }
                    continue;
                }
                _ => "",
            };
            if text.is_empty() {
                if !matches!(name, "t" | "delText") || hidden {
                    made.anchors.push(Anchor { at: made.text.len(), picture: None, raw: around(n) });
                }
            } else {
                // A line that ends in the middle of the file's text is a space in Word.
                let text = if matches!(name, "t" | "delText") { text.replace(['\n', '\r'], " ") } else { text.to_owned() };
                made.push(&text, look.clone(), source.clone());
            }
        }
    }
}

impl Flat {
    pub fn push(&mut self, text: &str, look: Look, source: Source) {
        let from = self.text.len();
        self.text.push_str(text);
        self.segs.push(Seg { look, range: from..self.text.len(), source });
    }

    /// Puts before the letters what Word counts by itself.
    /// That of a heading is one of iceoff's own; that of anything else is only shown.
    pub fn lead(&mut self, text: &str, shown: bool) {
        let kept = shown.then(|| COUNTED.into());
        let look = Look { bold: self.segs.first().is_some_and(|s| s.look.bold), kept, ..Look::default() };
        self.segs.iter_mut().for_each(|s| s.range = s.range.start + text.len()..s.range.end + text.len());
        self.anchors.iter_mut().for_each(|a| a.at += text.len());
        self.text.insert_str(0, text);
        self.segs.insert(0, Seg { look, range: 0..text.len(), source: Source { counted: true, ..Source::default() } });
    }

    /// How long the number at the start of `words` is that Word counts by itself, if it is still there: that one or another.
    pub fn lead_of(&self, words: &Rich) -> usize {
        let counted = self.counted();
        match words.lead() {
            0 if counted == 0 || self.segs[0].look.is_counted() => 0,
            0 if words.text().starts_with(&self.text[..counted]) => counted,
            0 => iceoff_doc::numbered(words.text()),
            own => own,
        }
    }

    /// How much of the letters is counted by Word.
    pub fn counted(&self) -> usize {
        self.segs.first().filter(|s| s.source.counted).map_or(0, |s| s.range.end)
    }

    pub fn rich(&self) -> Rich {
        let mut made = Rich::default();
        for s in &self.segs {
            made.push(&Rich::with(&self.text[s.range.clone()], s.look.clone()));
        }
        made
    }
}

/// How many runs further on the field that begins here ends, if one does.
fn field(all: &[Node]) -> Option<usize> {
    let mut open = 0_i32;
    for (k, n) in all.iter().enumerate() {
        for c in n.children().filter(|c| c.tag_name().name() == "fldChar") {
            match said(c, "fldCharType") {
                Some("begin") => open += 1,
                Some("end") => open -= 1,
                _ => {}
            }
        }
        if open <= 0 {
            return (k > 0 || n.children().any(|c| c.tag_name().name() == "fldChar")).then_some(k).filter(|_| open == 0);
        }
    }
    None
}

/// The letters a person sees of something.
fn shown(all: &[Node]) -> String {
    let mut made = String::new();
    // Before its result, a field says how it is made.
    let mut hidden = 0;
    for n in all.iter().flat_map(Node::descendants).filter(Node::is_element) {
        match (n.tag_name().name(), said(n, "fldCharType")) {
            ("fldChar", Some("begin")) => hidden += 1,
            ("fldChar", Some("separate")) => hidden -= 1,
            // One that never had a result ends without having shown any.
            ("fldChar", Some("end")) => hidden = 0,
            ("t", _) if hidden <= 0 => made.push_str(n.text().unwrap_or_default()),
            ("tab", _) if hidden <= 0 && n.parent().is_some_and(|p| p.tag_name().name() == "r") => made.push('\t'),
            // Of what is there twice, for old and new programs, once is enough.
            ("Fallback", _) => break,
            _ => {}
        }
    }
    made
}

fn raised(n: u32) -> String {
    n.to_string().chars().map(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().nth(c as usize - '0' as usize).unwrap_or(c)).collect()
}

/// A picture that is a file in the package, and nothing else.
fn drawn(n: Node) -> Option<Drawn> {
    if n.descendants().any(|d| matches!(d.tag_name().name(), "txbxContent" | "wsp" | "chart" | "wgp")) {
        return None;
    }
    let blips: Vec<Node> = n.descendants().filter(|d| d.tag_name().name() == "blip").collect();
    let [blip] = blips[..] else { return None };
    let extent = n.descendants().find(|d| d.tag_name().name() == "extent")?;
    let of = |name| said(extent, name).and_then(|v| v.parse::<f32>().ok());
    Some(Drawn { high: of("cy")?, relation: said(blip, "embed")?.to_owned(), wide: of("cx")? })
}
