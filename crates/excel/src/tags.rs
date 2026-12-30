//! XML read from front to back without building anything of it. The cells of a workbook can fill a hundred million letters.

use std::borrow::Cow;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Is {
    Open,
    Close,
    /// `<a/>`
    Alone,
}

#[derive(Clone, Debug)]
pub struct Tag<'a> {
    /// Without what stands before the colon.
    pub name: &'a str,
    /// All that it says of itself.
    pub said: &'a str,
    pub is: Is,
    pub at: Range<usize>,
}

impl<'a> Tag<'a> {
    pub fn get(&self, name: &str) -> Option<Cow<'a, str>> {
        self.each().find(|(n, _, _)| *n == name).map(|(_, v, _)| plain(v))
    }

    pub fn number<T: std::str::FromStr>(&self, name: &str) -> Option<T> {
        self.each().find(|(n, _, _)| *n == name).and_then(|(_, v, _)| v.trim().parse().ok())
    }

    pub fn is_on(&self, name: &str) -> bool {
        self.get(name).is_some_and(|v| matches!(&*v, "1" | "true" | "on"))
    }

    /// Each thing said: its name without what is before the colon, its value as it stands there, and all of it.
    pub fn each(&self) -> impl Iterator<Item = (&'a str, &'a str, &'a str)> + use<'a> {
        let said = self.said;
        let mut at = 0;
        std::iter::from_fn(move || {
            let rest = &said[at..];
            let from = at + (rest.len() - rest.trim_start().len());
            let equal = from + said[from..].find('=')?;
            let quote = equal + said[equal..].find(['"', '\''])?;
            let mark = said.as_bytes()[quote] as char;
            let end = quote + 1 + said[quote + 1..].find(mark)?;
            at = end + 1;
            let name = said[from..equal].trim();
            Some((name.rsplit(':').next().unwrap_or(name), &said[quote + 1..end], &said[from..=end]))
        })
    }
}

pub struct Tags<'a> {
    pub xml: &'a str,
    pub at: usize,
}

impl<'a> Tags<'a> {
    pub fn new(xml: &'a str) -> Self {
        Self { at: 0, xml }
    }

    /// Goes on behind the end of the element whose first tag this is, and gives what is inside.
    pub fn over(&mut self, open: &Tag) -> &'a str {
        if open.is != Is::Open {
            return "";
        }
        let (from, mut deep) = (self.at, 1);
        while let Some(t) = self.next() {
            match t.is {
                Is::Open => deep += 1,
                Is::Close => deep -= 1,
                Is::Alone => {}
            }
            if deep == 0 {
                return &self.xml[from..t.at.start];
            }
        }
        &self.xml[from..]
    }

    /// The letters from here to the next tag of the element that is open, those of what is in it too.
    pub fn words(&mut self, open: &Tag) -> Cow<'a, str> {
        plain(self.over(open))
    }
}

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        let bytes = self.xml.as_bytes();
        loop {
            let from = self.at + self.xml[self.at..].find('<')?;
            let rest = &self.xml[from..];
            if rest.starts_with("<!--") {
                self.at = from + rest.find("-->")? + 3;
                continue;
            }
            if rest.starts_with("<![CDATA[") {
                self.at = from + rest.find("]]>")? + 3;
                continue;
            }
            if rest.starts_with("<?") || rest.starts_with("<!") {
                self.at = from + rest.find('>')? + 1;
                continue;
            }
            // A sign for "greater" may stand in what is said.
            let mut end = from + 1;
            let mut quote = 0;
            loop {
                let b = *bytes.get(end)?;
                match quote {
                    0 if b == b'>' => break,
                    0 if b == b'"' || b == b'\'' => quote = b,
                    q if q == b => quote = 0,
                    _ => {}
                }
                end += 1;
            }
            self.at = end + 1;
            let inside = &self.xml[from + 1..end];
            let (inside, is) = match (inside.strip_prefix('/'), inside.strip_suffix('/')) {
                (Some(i), _) => (i, Is::Close),
                (_, Some(i)) => (i, Is::Alone),
                _ => (inside, Is::Open),
            };
            let cut = inside.bytes().position(|b| b.is_ascii_whitespace()).unwrap_or(inside.len());
            let name = &inside[..cut];
            return Some(Tag { at: from..end + 1, is, name: name.rsplit(':').next().unwrap_or(name), said: &inside[cut..] });
        }
    }
}

/// Letters as they are meant, from how they stand in XML.
pub fn plain(raw: &str) -> Cow<'_, str> {
    if !raw.contains(['&', '<', '\r']) {
        return Cow::Borrowed(raw);
    }
    let mut made = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find(['&', '<', '\r']) {
        made.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(cdata) = rest.strip_prefix("<![CDATA[") {
            let end = cdata.find("]]>").unwrap_or(cdata.len());
            made.push_str(&cdata[..end]);
            rest = cdata.get(end + 3..).unwrap_or("");
        } else if rest.starts_with('<') {
            rest = rest.find('>').map_or("", |i| &rest[i + 1..]);
        } else if rest.starts_with('\r') {
            // XML knows one end of a line only.
            made.push('\n');
            rest = rest[1..].strip_prefix('\n').unwrap_or(&rest[1..]);
        } else {
            let end = rest.find(';').filter(|e| *e < 12);
            let c = end.and_then(|e| match &rest[1..e] {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                n => {
                    let n = n.strip_prefix('#')?;
                    char::from_u32(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)
                }
            });
            made.push(c.unwrap_or('&'));
            rest = &rest[c.and(end).map_or(1, |e| e + 1)..];
        }
    }
    made.push_str(rest);
    Cow::Owned(made)
}

/// Letters of a cell. Excel writes what XML has no sign for as `_x0007_`.
pub fn letters(raw: &str) -> Cow<'_, str> {
    let text = plain(raw);
    if !text.contains("_x") {
        return text;
    }
    let mut made = String::with_capacity(text.len());
    let mut rest = &*text;
    while let Some(i) = rest.find("_x") {
        made.push_str(&rest[..i]);
        rest = &rest[i..];
        let c =
            rest.get(2..6).filter(|_| rest.as_bytes().get(6) == Some(&b'_')).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        made.push_str(&c.map_or("_x".into(), String::from));
        rest = &rest[if c.is_some() { 7 } else { 2 }..];
    }
    made.push_str(rest);
    Cow::Owned(made)
}

/// And back.
pub fn written(text: &str) -> String {
    let mut made = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        match c {
            '&' => made.push_str("&amp;"),
            '<' => made.push_str("&lt;"),
            '>' => made.push_str("&gt;"),
            '_' if text.as_bytes().get(i + 1) == Some(&b'x')
                && text.as_bytes().get(i + 6) == Some(&b'_')
                && text.get(i + 2..i + 6).is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit())) =>
            {
                made.push_str("_x005F_");
            }
            c if (c as u32) < 32 && !matches!(c, '\t' | '\n') => made.push_str(&format!("_x{:04X}_", c as u32)),
            '\u{fffe}' | '\u{ffff}' => {}
            c => made.push(c),
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_is_read_from_front_to_back() {
        let xml = r#"<?xml version="1.0"?><!-- <a> --><x:a b="1>2" c='&quot;'><b/>t<![CDATA[<z>]]></x:a>"#;
        let all: Vec<_> = Tags::new(xml).map(|t| (t.name, t.is)).collect();
        assert_eq!(all, [("a", Is::Open), ("b", Is::Alone), ("a", Is::Close)]);
        let mut tags = Tags::new(xml);
        let a = tags.next().unwrap();
        assert_eq!((a.get("b").as_deref(), a.get("c").as_deref(), a.number::<u8>("d")), (Some("1>2"), Some("\""), None));
        assert_eq!(tags.words(&a), "t<z>");
    }

    #[test]
    fn letters_come_back_as_they_were() {
        for t in ["a\u{7}b", "_x0007_", "a_x", "1 < 2 & 3", "合約\n二"] {
            assert_eq!(letters(&written(t)), t);
        }
        assert_eq!(letters("a_x000D_\r\nb&#20013;"), "a\r\nb中");
    }
}
