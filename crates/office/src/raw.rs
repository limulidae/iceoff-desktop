//! XML as text. What is kept is copied from the file as it stands there, so pieces of it are handled as strings.

use std::ops::Range;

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

/// Settings with one of them put, exchanged or taken away, in the order that is wanted.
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
