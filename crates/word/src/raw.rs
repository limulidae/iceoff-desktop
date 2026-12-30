//! XML as text. What is kept is copied from the file as it stands there, so pieces of it are handled as strings.

use std::fmt::Write;
use std::ops::Range;

/// The order Word wants the settings of a run in.
pub const RUN: &[&str] = &[
    "rStyle",
    "rFonts",
    "b",
    "bCs",
    "i",
    "iCs",
    "caps",
    "smallCaps",
    "strike",
    "dstrike",
    "outline",
    "shadow",
    "emboss",
    "imprint",
    "noProof",
    "snapToGrid",
    "vanish",
    "webHidden",
    "color",
    "spacing",
    "w",
    "kern",
    "position",
    "sz",
    "szCs",
    "highlight",
    "u",
    "effect",
    "bdr",
    "shd",
    "fitText",
    "vertAlign",
    "rtl",
    "cs",
    "em",
    "lang",
    "eastAsianLayout",
    "specVanish",
    "oMath",
    "rPrChange",
];

/// And those of a paragraph.
pub const PARA: &[&str] = &[
    "pStyle",
    "keepNext",
    "keepLines",
    "pageBreakBefore",
    "framePr",
    "widowControl",
    "numPr",
    "suppressLineNumbers",
    "pBdr",
    "shd",
    "tabs",
    "suppressAutoHyphens",
    "kinsoku",
    "wordWrap",
    "overflowPunct",
    "topLinePunct",
    "autoSpaceDE",
    "autoSpaceDN",
    "bidi",
    "adjustRightInd",
    "snapToGrid",
    "spacing",
    "ind",
    "contextualSpacing",
    "mirrorIndents",
    "suppressOverlap",
    "jc",
    "textDirection",
    "textAlignment",
    "textboxTightWrap",
    "outlineLvl",
    "divId",
    "cnfStyle",
    "rPr",
    "sectPr",
    "pPrChange",
];

/// The elements right inside a piece of XML that is well formed, by their names without what is before the colon.
pub fn children(raw: &str) -> Vec<(&str, Range<usize>)> {
    let mut made = vec![];
    let (mut at, mut deep, mut from, mut name) = (0, 0_usize, 0, "");
    while let Some(i) = raw[at..].find('<').map(|i| at + i) {
        let end = end_of(raw, i);
        let tag = &raw[i..end];
        at = end;
        if tag.starts_with("<!") || tag.starts_with("<?") {
            continue;
        }
        if tag.starts_with("</") {
            deep = deep.saturating_sub(1);
            if deep == 0 {
                made.push((name, from..end));
            }
            continue;
        }
        if deep == 0 {
            (from, name) = (i, name_of(tag));
        }
        if !tag.ends_with("/>") {
            deep += 1;
        } else if deep == 0 {
            made.push((name, from..end));
        }
    }
    made
}

/// Where the tag that begins at a place ends. A sign for "greater" may stand in what is said of an element.
fn end_of(raw: &str, from: usize) -> usize {
    if raw[from..].starts_with("<!--") {
        return raw[from..].find("-->").map_or(raw.len(), |i| from + i + 3);
    }
    let mut quote = None;
    for (i, b) in raw.bytes().enumerate().skip(from) {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), b) if q == b => quote = None,
            (None, b'>') => return i + 1,
            _ => {}
        }
    }
    raw.len()
}

fn name_of(tag: &str) -> &str {
    let name = tag.trim_start_matches(['<', '/']);
    let name = &name[..name.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(name.len())];
    name.rsplit(':').next().unwrap_or(name)
}

/// What is inside an element, without its own tags.
pub fn inside(raw: &str) -> &str {
    let open = end_of(raw, 0);
    if raw[..open].ends_with("/>") {
        return "";
    }
    &raw[open..raw.rfind("</").unwrap_or(raw.len()).max(open)]
}

/// The element's own first tag.
pub fn open(raw: &str) -> &str {
    &raw[..end_of(raw, 0)]
}

/// Settings with one of them put, exchanged or taken away, in the order Word wants.
pub fn set(settings: &str, order: &[&str], name: &str, to: Option<&str>) -> String {
    let rank = |n: &str| order.iter().position(|o| *o == n).unwrap_or(order.len());
    let mut all: Vec<(usize, &str)> = children(settings).into_iter().filter(|(n, _)| *n != name).map(|(n, r)| (rank(n), &settings[r])).collect();
    if let Some(to) = to {
        let at = all.iter().position(|a| a.0 > rank(name)).unwrap_or(all.len());
        all.insert(at, (rank(name), to));
    }
    all.into_iter().map(|a| a.1).collect()
}

/// One of the settings, as it stands there.
pub fn get<'a>(settings: &'a str, name: &str) -> Option<&'a str> {
    children(settings).into_iter().find(|(n, _)| *n == name).map(|(_, r)| &settings[r])
}

pub fn escaped(text: &str) -> String {
    let mut made = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => made.push_str("&amp;"),
            '<' => made.push_str("&lt;"),
            '>' => made.push_str("&gt;"),
            '"' => made.push_str("&quot;"),
            // XML knows no other signs below a space.
            c if (c as u32) < 32 && !"\t\n\r".contains(c) || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => made.push(c),
        }
    }
    made
}

/// Letters as they stand in a run. A line that ends within its paragraph is a break, and a tab is one.
pub fn letters(text: &str, gone: bool) -> String {
    let mut made = String::new();
    let tag = if gone { "w:delText" } else { "w:t" };
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\t', '\n', '\u{2028}', '\u{2011}']).unwrap_or(rest.len());
        if end > 0 {
            let _ = write!(made, "<{tag} xml:space=\"preserve\">{}</{tag}>", escaped(&rest[..end]));
        }
        let Some(c) = rest[end..].chars().next() else { break };
        made.push_str(match c {
            '\t' => "<w:tab/>",
            '\u{2011}' => "<w:noBreakHyphen/>",
            _ => "<w:br/>",
        });
        rest = &rest[end + c.len_utf8()..];
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_changed_one_by_one() {
        let s = r#"<w:rFonts w:ascii="a>b"/><w:sz w:val="24"/><w:rPrChange><w:rPr><w:b/></w:rPr></w:rPrChange>"#;
        assert_eq!(children(s).into_iter().map(|c| c.0).collect::<Vec<_>>(), ["rFonts", "sz", "rPrChange"]);
        let bold = set(s, RUN, "b", Some("<w:b/>"));
        assert!(bold.starts_with(r#"<w:rFonts w:ascii="a>b"/><w:b/><w:sz"#));
        assert_eq!(set(&bold, RUN, "b", None), s);
        assert_eq!(inside("<a x='>'><b/></a>"), "<b/>");
        assert_eq!((inside("<a/>"), open("<a b='1'>x</a>")), ("", "<a b='1'>"));
    }

    #[test]
    fn letters_are_written_so_that_nothing_goes_wrong() {
        assert_eq!(letters("a<\tb\u{1}\u{2028}", false), "<w:t xml:space=\"preserve\">a&lt;</w:t><w:tab/><w:t xml:space=\"preserve\">b</w:t><w:br/>");
    }
}
