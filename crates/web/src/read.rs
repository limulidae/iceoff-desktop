use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use iceoff_doc::{Block, DEEPEST, Look, Marker, Para, Picture, Rich, Role, Table};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// How a picture is brought: from its address, or from its file as it came. None where it cannot be.
pub type Sized<'a> = &'a dyn Fn(&[u8]) -> Option<(u32, u32)>;

/// What a program copied, as blocks. `size` tells how large the picture in a file is, if it is one.
pub fn read(html: &str, size: Sized<'_>) -> Vec<Block> {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let mut r = Reader { blocks: vec![], size, space: None, words: Rich::default(), way: Way::default() };
    r.node(&dom.document, &Way::default());
    r.end();
    r.blocks
}

/// What the elements around a node make of it.
#[derive(Clone, Default)]
struct Way {
    look: Look,
    role: Role,
    depth: u8,
    /// The kind of list that is open.
    list: Option<Role>,
    /// Whether the point of the list has been written: what follows in the same one is an ordinary paragraph.
    pointed: Option<Rc<Cell<bool>>>,
    /// Spaces and line ends count.
    exact: bool,
}

struct Reader<'a> {
    blocks: Vec<Block>,
    size: Sized<'a>,
    /// A space is due before the next letter, and looks like what it was written in.
    space: Option<Look>,
    words: Rich,
    way: Way,
}

impl Reader<'_> {
    fn node(&mut self, node: &Handle, way: &Way) {
        match &node.data {
            NodeData::Text { contents } => self.text(&contents.borrow(), way),
            NodeData::Element { name, .. } => self.element(node, &name.local, way),
            _ => self.children(node, way),
        }
    }

    fn children(&mut self, node: &Handle, way: &Way) {
        for c in node.children.borrow().iter() {
            self.node(c, way);
        }
    }

    fn text(&mut self, text: &str, way: &Way) {
        if self.words.is_empty() {
            self.way = way.clone();
        }
        let mut made = String::new();
        for c in text.chars() {
            match c {
                '\n' if way.exact => {
                    self.words.push(&Rich::with(&std::mem::take(&mut made), way.look.clone()));
                    self.end();
                    self.way = way.clone();
                }
                '\r' | '\u{200b}' | '\u{feff}' => {}
                // Word fills with spaces that do not break; between words they are only spaces.
                ' ' | '\n' | '\t' | '\u{a0}' if !way.exact => {
                    self.space.get_or_insert_with(|| way.look.clone());
                }
                _ => {
                    let starts = self.words.is_empty() && made.is_empty();
                    if let Some(look) = self.space.take().filter(|_| !starts) {
                        if look == way.look {
                            made.push(' ');
                        } else {
                            self.words.push(&Rich::with(&std::mem::take(&mut made), way.look.clone()));
                            self.words.push(&Rich::with(" ", look));
                        }
                    }
                    made.push(if c == '\u{a0}' { ' ' } else { c });
                }
            }
        }
        self.words.push(&Rich::with(&made, way.look.clone()));
    }

    /// The paragraph is over.
    fn end(&mut self) {
        self.space = None;
        let words = std::mem::take(&mut self.words);
        if words.text().trim().is_empty() {
            return;
        }
        let way = &self.way;
        let mut role = way.role;
        if let (Some(list), Some(pointed)) = (way.list, &way.pointed) {
            role = if pointed.replace(true) { Role::Body } else { list };
        }
        self.blocks.push(Block::Para(boxed(Para { depth: if role.is_list() { way.depth.min(DEEPEST) } else { 0 }, role, words })));
    }

    fn element(&mut self, node: &Handle, name: &str, way: &Way) {
        let style = attr(node, "style").unwrap_or_default().to_lowercase();
        let said = |key: &str| of_style(&style, key);
        if matches!(name, "script" | "style" | "head" | "title" | "noscript" | "template" | "button" | "select" | "svg")
            || said("display").is_some_and(|d| d == "none")
            || said("mso-hide").is_some()
            || said("mso-list").is_some_and(|v| v == "ignore")
        {
            return;
        }
        let mut inner = way.clone();
        self.look(node, name, &style, &mut inner);
        if said("white-space").is_some_and(|w| w.starts_with("pre")) || name == "pre" {
            inner.exact = true;
        }
        match name {
            "br" => {
                self.end();
                self.way = way.clone();
            }
            "img" => self.picture(node),
            "table" => self.table(node, &inner),
            "ul" | "ol" | "menu" => {
                self.end();
                inner.depth = if way.list.is_some() { way.depth + 1 } else { 0 };
                inner.list = Some(if name == "ol" { Role::Number } else { Role::Bullet });
                inner.pointed = None;
                self.children(node, &inner);
                self.end();
            }
            "li" => {
                self.end();
                inner.list = Some(done(node).map_or(way.list.unwrap_or(Role::Bullet), Role::Task));
                inner.pointed = Some(Rc::default());
                self.children(node, &inner);
                self.end();
            }
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "section" | "article" | "header" | "footer" | "main" | "aside"
            | "nav" | "figure" | "figcaption" | "address" | "dl" | "dt" | "dd" | "pre" | "details" | "summary" | "hr" | "tr" | "body" | "form" => {
                self.end();
                let class = attr(node, "class").unwrap_or_default();
                match name {
                    "h1" if class == "iceoff-title" => inner.role = Role::Title,
                    "h1" => inner.role = Role::Heading(1),
                    "h2" => inner.role = Role::Heading(2),
                    "h3" | "h4" | "h5" | "h6" => inner.role = Role::Heading(3),
                    "blockquote" => inner.role = Role::Quote,
                    _ if class == "MsoTitle" => inner.role = Role::Title,
                    _ if class.contains("Quote") && class.starts_with("Mso") => inner.role = Role::Quote,
                    _ => {}
                }
                if inner.role.is_heading() {
                    // A heading is bold by being one.
                    inner.look.bold = false;
                    inner.list = None;
                }
                // Word writes no lists: each point is a paragraph that says how deep it is, with its mark as letters in it.
                if let Some(level) = said("mso-list").and_then(|v| v.split("level").nth(1)?.chars().next()?.to_digit(10)) {
                    inner.depth = (level as u8).saturating_sub(1);
                    inner.list = Some(if counts(&mark(node)) { Role::Number } else { Role::Bullet });
                    inner.pointed = Some(Rc::default());
                }
                self.children(node, &inner);
                self.end();
            }
            _ => self.children(node, &inner),
        }
    }

    /// What a person did to the letters.
    fn look(&self, node: &Handle, name: &str, style: &str, way: &mut Way) {
        let l = &mut way.look;
        match name {
            "b" | "strong" => l.bold = true,
            "i" | "em" | "cite" => l.italic = true,
            "u" | "ins" => l.underline = true,
            "s" | "strike" | "del" => l.strike = true,
            "mark" => l.marker = Some(Marker::Yellow),
            "a" => l.link = attr(node, "href").and_then(|h| address(&h)).or(l.link.take()),
            _ => {}
        }
        for part in style.split(';') {
            let Some((key, value)) = part.split_once(':').map(|(k, v)| (k.trim(), v.trim())) else { continue };
            match key {
                "font-weight" => l.bold = value.starts_with("bold") || value.parse::<u32>().is_ok_and(|w| w >= 600),
                "font-style" => l.italic = value.starts_with("italic") || value.starts_with("oblique"),
                "text-decoration" | "text-decoration-line" => {
                    // Decoration adds to what is around, as it does on a page.
                    l.underline |= value.contains("underline");
                    l.strike |= value.contains("line-through");
                }
                // A coloured background behind a few words is a marker; behind a whole paragraph it is decoration.
                "background" | "background-color" | "mso-highlight" if matches!(name, "span" | "mark" | "font" | "b" | "i" | "u" | "a") => {
                    l.marker = marker(value).or(if name == "mark" { l.marker } else { None });
                }
                _ => {}
            }
        }
        if l.link.is_some() {
            l.underline = false;
        }
        if way.role.is_heading() {
            l.bold = false;
        }
    }

    fn picture(&mut self, node: &Handle) {
        let Some(file) = attr(node, "src").and_then(|s| fetched(&s)) else { return };
        let Some(size) = (self.size)(&file).filter(|s| s.0 > 1 && s.1 > 1) else { return };
        let way = self.way.clone();
        self.end();
        // As wide as it was meant to be, on a page about this wide.
        let wide = attr(node, "width").and_then(|w| w.trim_end_matches("px").parse::<f32>().ok()).unwrap_or(size.0 as f32);
        self.blocks.push(Block::Picture(Picture { caption: Rich::default(), file: Arc::new(file), share: (wide / 640.).clamp(0.15, 1.), size }));
        self.way = way;
    }

    fn table(&mut self, node: &Handle, way: &Way) {
        self.end();
        let mut rows = vec![];
        rows_of(node, &mut rows);
        // A table of one cell, or one inside which there is another, is how pages are laid out, not what they say.
        if rows.iter().map(|r| r.1.len()).sum::<usize>() < 2 || within(node, "table") {
            for (_, row) in rows {
                for cell in row {
                    self.children(&cell, way);
                    self.end();
                }
            }
            return;
        }
        let mut head = rows[0].0 || rows[0].1.iter().all(|c| name_of(c) == "th");
        let mut made: Vec<Vec<Option<Rich>>> = vec![];
        for (r, (_, row)) in rows.iter().enumerate() {
            let mut c = 0;
            for cell in row {
                let span = |key: &str| attr(cell, key).and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 60);
                while made.get(r).is_some_and(|line| matches!(line.get(c), Some(Some(_)))) {
                    c += 1;
                }
                let words = self.cell(cell, way);
                for y in r..(r + span("rowspan")).min(rows.len()) {
                    for x in c..c + span("colspan") {
                        while made.len() <= y {
                            made.push(vec![]);
                        }
                        if made[y].len() <= x {
                            made[y].resize(x + 1, None);
                        }
                        made[y][x] = Some(if (y, x) == (r, c) { words.clone() } else { Rich::default() });
                    }
                }
                c += span("colspan");
            }
        }
        let columns = made.iter().map(Vec::len).max().unwrap_or(0).min(40);
        let mut rows: Vec<Vec<Rich>> = made
            .into_iter()
            .map(|r| r.into_iter().map(Option::unwrap_or_default).chain(std::iter::repeat(Rich::default())).take(columns).collect())
            .collect();
        rows.retain(|r: &Vec<Rich>| r.iter().any(|c| !c.is_empty()));
        if rows.is_empty() {
            return;
        }
        // A first row that is all bold names the columns, whatever the program called it.
        let is_bold = |c: &Rich| c.runs().iter().all(|r| r.look.bold);
        head |= rows.len() > 1 && rows[0].iter().all(|c| !c.is_empty() && is_bold(c));
        if head {
            rows[0].iter_mut().for_each(|c| c.change(0..c.len(), |l| l.bold = false));
        }
        // Each column as wide as what is in it asks for, but none too narrow to read.
        let asks =
            |c: usize| rows.iter().map(|r| r[c].text().chars().map(|x| if x > '\u{2e80}' { 2. } else { 1. }).sum::<f32>()).fold(4., f32::max).sqrt();
        let all: f32 = (0..columns).map(asks).sum();
        let widths = (0..columns).map(|c| asks(c) / all).collect();
        self.blocks.push(Block::Table(Table { head, rows, widths }));
    }

    /// Everything in a cell, on one line.
    fn cell(&self, node: &Handle, way: &Way) -> Rich {
        let mut inner = Reader { blocks: vec![], size: &|_| None, space: None, words: Rich::default(), way: Way::default() };
        inner.element(node, "div", &Way { look: way.look.clone(), ..Way::default() });
        inner.end();
        let mut words = Rich::default();
        for b in &inner.blocks {
            if !words.is_empty() {
                words.push(&Rich::plain(" "));
            }
            words.push(b.words(0));
        }
        words
    }
}

/// A paragraph that was given a box to tick as a letter is one to tick here.
fn boxed(p: Para) -> Para {
    let (rest, done) = match p.words.text().chars().next() {
        Some('☐' | '□') => (3, false),
        Some('☑' | '☒' | '✅') => (3, true),
        _ => return p,
    };
    let rest = p.words.text()[rest..].len() - p.words.text()[rest..].trim_start().len() + rest;
    Para { role: Role::Task(done), words: p.words.slice(rest..p.words.len()), ..p }
}

fn attr(node: &Handle, key: &str) -> Option<String> {
    let NodeData::Element { attrs, .. } = &node.data else { return None };
    attrs.borrow().iter().find(|a| &*a.name.local == key).map(|a| a.value.to_string())
}

fn name_of(node: &Handle) -> String {
    if let NodeData::Element { name, .. } = &node.data { name.local.to_string() } else { String::new() }
}

/// What a style says about one thing.
fn of_style<'a>(style: &'a str, key: &str) -> Option<&'a str> {
    style.split(';').filter_map(|p| p.split_once(':')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())
}

/// Whether a point of a list is one to tick, and ticked.
fn done(li: &Handle) -> Option<bool> {
    if attr(li, "role").is_some_and(|r| r == "checkbox") {
        return Some(attr(li, "aria-checked").is_some_and(|c| c == "true"));
    }
    li.children.borrow().iter().find_map(|c| match &*name_of(c) {
        "input" if attr(c, "type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) => Some(attr(c, "checked").is_some()),
        "p" | "label" | "span" | "div" => done(c),
        _ => None,
    })
}

/// The letters Word drew before a point of a list.
fn mark(node: &Handle) -> String {
    let hidden = attr(node, "style").is_some_and(|s| of_style(&s.to_lowercase(), "mso-list") == Some("ignore"));
    if hidden { all_text(node) } else { node.children.borrow().iter().map(mark).collect() }
}

fn all_text(node: &Handle) -> String {
    if let NodeData::Text { contents } = &node.data {
        return contents.borrow().to_string();
    }
    node.children.borrow().iter().map(all_text).collect()
}

/// Whether a mark counts, as "1." and "b)" and "三、" do, rather than being the same for every point.
fn counts(mark: &str) -> bool {
    let m = mark.trim_matches(|c: char| c.is_whitespace() || c == '\u{a0}');
    let body = m.trim_start_matches(['(', '（']).trim_end_matches(['.', ')', '、', '）', '．']);
    body.len() < m.len() && !body.is_empty() && body.chars().all(|c| c.is_alphanumeric() || c == '.')
}

/// The rows of a table and their cells, and whether each stands in its head.
fn rows_of(node: &Handle, rows: &mut Vec<(bool, Vec<Handle>)>) {
    for c in node.children.borrow().iter() {
        match &*name_of(c) {
            "tr" => {
                let cells = c.children.borrow().iter().filter(|c| matches!(&*name_of(c), "td" | "th")).cloned().collect::<Vec<_>>();
                if !cells.is_empty() {
                    rows.push((name_of(node) == "thead", cells));
                }
            }
            "thead" | "tbody" | "tfoot" => rows_of(c, rows),
            _ => {}
        }
    }
}

fn within(node: &Handle, name: &str) -> bool {
    node.children.borrow().iter().any(|c| name_of(c) == name || within(c, name))
}

/// Only what a link here can open.
fn address(href: &str) -> Option<Arc<str>> {
    let h = href.trim();
    let low = h.to_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|s| low.starts_with(s)).then(|| h.into())
}

/// The nearest of our four to a colour someone marked with. White and the grey of a page are no marker.
fn marker(value: &str) -> Option<Marker> {
    let (r, g, b) = colour(value)?;
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    if most - least < 0.09 || most < 0.35 {
        return None;
    }
    let turn = if most == r {
        ((g - b) / (most - least)).rem_euclid(6.)
    } else if most == g {
        (b - r) / (most - least) + 2.
    } else {
        (r - g) / (most - least) + 4.
    } * 60.;
    Some(match turn {
        25.0..75. => Marker::Yellow,
        75.0..165. => Marker::Green,
        165.0..265. => Marker::Blue,
        _ => Marker::Pink,
    })
}

fn colour(value: &str) -> Option<(f32, f32, f32)> {
    let v = value.split_whitespace().next()?;
    if let Some(hex) = v.strip_prefix('#') {
        let n = |i: usize, len: usize| u8::from_str_radix(&hex.get(i * len..i * len + len)?.repeat(3 - len), 16).ok().map(|x| f32::from(x) / 255.);
        let len = if hex.len() >= 6 { 2 } else { 1 };
        return Some((n(0, len)?, n(1, len)?, n(2, len)?));
    }
    if let Some(inner) = value.strip_prefix("rgb").and_then(|v| v.split(['(', ')']).nth(1)) {
        let n: Vec<f32> = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).filter_map(|p| p.trim().parse().ok()).collect();
        return (n.len() >= 3 && n.get(3).is_none_or(|a| *a > 0.05)).then(|| (n[0] / 255., n[1] / 255., n[2] / 255.));
    }
    Some(match v {
        "yellow" | "gold" | "khaki" | "orange" | "darkyellow" | "olive" => (1., 1., 0.),
        "lime" | "green" | "darkgreen" | "lightgreen" | "brightgreen" => (0., 1., 0.),
        "aqua" | "cyan" | "blue" | "navy" | "teal" | "turquoise" | "darkcyan" | "lightblue" | "darkblue" => (0., 0.6, 1.),
        "fuchsia" | "magenta" | "red" | "pink" | "darkred" | "purple" | "maroon" | "darkmagenta" => (1., 0.3, 0.6),
        _ => return None,
    })
}

/// A picture that came with the words: inside them, or as a file that Word put beside them for whoever pastes. No page can have any other
/// file of the computer read, and nothing is fetched from the web.
fn fetched(src: &str) -> Option<Vec<u8>> {
    if let Some(data) = src.strip_prefix("data:image/") {
        let (kind, body) = data.split_once(',')?;
        return kind.ends_with("base64").then(|| BASE64_STANDARD.decode(body.replace(char::is_whitespace, "")).ok())?;
    }
    let path = src.strip_prefix("file://")?.replace("%20", " ");
    if !(path.contains("msohtmlclip") || path.contains("msoclip")) || path.contains("..") {
        return None;
    }
    let path = if cfg!(windows) { path.trim_start_matches('/').to_owned() } else { format!("/{}", path.trim_start_matches('/')) };
    std::fs::read(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks as lines that can be read: `#` a heading, `-` a point, `*bold*`, `/slanted/`, `_under_`, `~struck~`, `=marked=`, `[link]`.
    fn seen(html: &str) -> Vec<String> {
        let rich = |r: &Rich| -> String {
            let one = |run: (std::ops::Range<usize>, &Look)| {
                let l = run.1;
                let mut t = r.text()[run.0].to_owned();
                for (on, sign) in [(l.bold, '*'), (l.italic, '/'), (l.underline, '_'), (l.strike, '~'), (l.marker.is_some(), '=')] {
                    if on {
                        t = format!("{sign}{t}{sign}");
                    }
                }
                l.link.as_ref().map_or(t.clone(), |to| format!("[{t}]({to})"))
            };
            r.runs_in(0..r.len()).map(one).collect()
        };
        let line = |b: &Block| match b {
            Block::Para(p) => {
                let sign = match p.role {
                    Role::Title => "! ".to_owned(),
                    Role::Heading(n) => "#".repeat(n.into()) + " ",
                    Role::Body => String::new(),
                    Role::Quote => "> ".to_owned(),
                    Role::Bullet => "- ".to_owned(),
                    Role::Number => "1 ".to_owned(),
                    Role::Task(done) => if done { "x " } else { "o " }.to_owned(),
                };
                "  ".repeat(p.depth.into()) + &sign + &rich(&p.words)
            }
            Block::Table(t) => {
                let rows = t.rows.iter().map(|r| r.iter().map(rich).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join(" / ");
                if t.head { format!("H {rows}") } else { rows }
            }
            Block::Picture(p) => format!("picture {}x{}", p.size.0, p.size.1),
        };
        read(html, &|f| (f == b"png").then_some((320, 200))).iter().map(line).collect()
    }

    #[test]
    fn what_word_copies() {
        let html = r#"<html xmlns:o="urn:schemas-microsoft-com:office:office"><head><meta name=Generator content="Microsoft Word 15"><style>p.MsoNormal {margin:0}</style></head>
<body lang=ZH-TW><!--StartFragment-->
<p class=MsoTitle><span style='font-family:"Calibri Light"'>冬天的湖<o:p></o:p></span></p>
<h1><b><span lang=EN-US>Why</span></b></h1>
<p class=MsoNormal>Water is <b>heaviest</b> at
 <span style='background:yellow;mso-highlight:yellow'>4 degrees</span>, <i>not</i> <u>at</u> <s>zero</s>.<o:p>&nbsp;</o:p></p>
<p class=MsoNormal><o:p>&nbsp;</o:p></p>
<p class=MsoListParagraphCxSpFirst style='margin-left:24.0pt;text-indent:-24.0pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span style='font-family:Wingdings;mso-list:Ignore'>l<span style='font:7.0pt "Times New Roman"'>&nbsp; </span></span><![endif]>first</p>
<p class=MsoListParagraphCxSpLast style='mso-list:l0 level2 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>n<span>&nbsp;&nbsp; </span></span><![endif]>deeper</p>
<p class=MsoListParagraph style='mso-list:l1 level1 lfo2'><![if !supportLists]><span style='mso-list:Ignore'>1.<span>&nbsp; </span></span><![endif]>counted</p>
<table class=MsoTableGrid border=1><tr><td width=100 valign=top><p class=MsoNormal><b>Name<o:p></o:p></b></p></td><td><p class=MsoNormal><b>Age</b></p></td></tr>
<tr><td><p class=MsoNormal>Ann</p></td><td><p class=MsoNormal>31</p></td></tr></table>
<!--EndFragment--></body></html>"#;
        assert_eq!(
            seen(html),
            [
                "! 冬天的湖",
                "# Why",
                "Water is *heaviest* at =4 degrees=, /not/ _at_ ~zero~.",
                "- first",
                "  - deeper",
                "1 counted",
                "H Name|Age / Ann|31"
            ]
        );
    }

    #[test]
    fn what_google_docs_copies() {
        let html = r#"<meta charset='utf-8'><b style="font-weight:normal;" id="docs-internal-guid-1"><h2 dir="ltr"><span style="font-weight:400;">Plan</span></h2>
<p dir="ltr"><span style="font-weight:400;font-style:normal;text-decoration:none;">Call </span><span style="font-weight:700;background-color:#ffff00;">Ann</span><span style="font-weight:400;">, see </span><a href="https://a.example/x" style="text-decoration:none;"><span style="text-decoration:underline;color:#1155cc">this</span></a></p>
<ul><li dir="ltr" aria-level="1"><p role="presentation"><span>one</span></p></li><ul><li aria-level="2"><p><span>two</span></p></li></ul><li role="checkbox" aria-checked="true"><p>done</p></li></ul></b><br class="Apple-interchange-newline">"#;
        assert_eq!(seen(html), ["## Plan", "Call =*Ann*=, see [this](https://a.example/x)", "- one", "  - two", "x done"]);
    }

    #[test]
    fn what_web_pages_and_notes_copy() {
        assert_eq!(
            seen("<div>one<br>two</div><div> </div><blockquote><p>said</p></blockquote><ol><li>a<p>more of a</p></li><li>b</li></ol>"),
            ["one", "two", "> said", "1 a", "more of a", "1 b"]
        );
        assert_eq!(
            seen("<ul><li><input type=checkbox checked> milk</li><li><label><input type=checkbox></label>eggs</li></ul>☐ call"),
            ["x milk", "o eggs", "o call"]
        );
        assert_eq!(seen("<div style='white-space:pre'>fn a() {\n    b\n}</div>"), ["fn a() {", "    b", "}"]);
        assert_eq!(seen("<script>x</script><p style='display:none'>y</p><a href='javascript:z'>z</a>"), ["z"]);
        assert_eq!(seen("<p>an <img src='data:image/png;base64,cG5n' width=120> ice</p>"), ["an", "picture 320x200", "ice"]);
        assert_eq!(seen("<img src='file:///etc/passwd'><img src='https://a.example/b.png'>"), [""; 0]);
    }

    #[test]
    fn tables_keep_their_shape() {
        assert_eq!(
            seen("<table><tr><td colspan=2>wide</td><td>c</td></tr><tr><td rowspan=2>tall</td><td>1</td><td>2</td></tr><tr><td>3</td></tr></table>"),
            ["wide||c / tall|1|2 / |3|"]
        );
        assert_eq!(
            seen("<table><tr><td><table><tr><td>in</td><td>side</td></tr></table></td></tr></table>"),
            ["|"; 0].into_iter().chain(["in|side"]).collect::<Vec<_>>()
        );
    }

    #[test]
    fn nothing_makes_it_fail() {
        for html in [
            "",
            "<",
            "<table>",
            "<table><tr><td rowspan=999999 colspan=99999999>x<td>y",
            "<li><li><ul><ul><ul><ul><ul><ul><ul><ul><li>deep",
            "<p style=';;:;mso-list:level'>a</p>",
        ] {
            read(html, &|_| None);
        }
    }
}
