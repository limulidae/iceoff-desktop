//! A piece of XML that can be changed. What nobody touches comes out as it went in.

use std::sync::Arc;

use crate::raw::escaped;

#[derive(Clone, Debug, PartialEq)]
pub enum Kid {
    El(El),
    /// Letters, remarks and all else, as they stand in the file: elements too, if nobody has to look into them.
    Raw(Arc<str>),
}

/// An element: its name with what stands before the colon, what is said of it, and what is in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct El {
    pub name: String,
    /// Values as they stand in the file.
    pub says: Vec<(String, String)>,
    pub kids: Vec<Kid>,
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// Where the tag that begins at a place ends.
fn end_of(raw: &str, from: usize) -> usize {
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

fn tag(raw: &str) -> El {
    let raw = raw.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
    let at = raw.find(char::is_whitespace).unwrap_or(raw.len());
    let mut made = El::new(&raw[..at]);
    let mut left = &raw[at..];
    while let Some(i) = left.find('=') {
        let name = left[..i].trim();
        let value = left[i + 1..].trim_start();
        let Some(quote) = value.chars().next().filter(|q| matches!(q, '"' | '\'')) else { break };
        let Some(end) = value[1..].find(quote) else { break };
        let said = &value[1..=end];
        made.says.push((name.to_owned(), if quote == '\'' { said.replace('"', "&quot;") } else { said.to_owned() }));
        left = &value[end + 2..];
    }
    made
}

impl El {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_owned(), ..Self::default() }
    }

    /// The first element of a piece of XML that is well formed.
    pub fn parse(raw: &str) -> Option<Self> {
        let mut open: Vec<Self> = vec![];
        let mut at = 0;
        while let Some(i) = raw[at..].find('<').map(|i| at + i) {
            if let Some(o) = open.last_mut().filter(|_| i > at) {
                o.kids.push(Kid::Raw(raw[at..i].into()));
            }
            let rest = &raw[i..];
            let long = |from: &str, to: &str| rest.starts_with(from).then(|| rest.find(to).map_or(raw.len(), |e| i + e + to.len()));
            if let Some(end) = long("<!--", "-->").or_else(|| long("<![CDATA[", "]]>")).or_else(|| long("<?", "?>")).or_else(|| long("<!", ">")) {
                if let Some(o) = open.last_mut() {
                    o.kids.push(Kid::Raw(raw[i..end].into()));
                }
                at = end;
                continue;
            }
            let end = end_of(raw, i);
            let one = &raw[i..end];
            at = end;
            let done = if one.starts_with("</") {
                open.pop()?
            } else {
                let made = tag(one);
                if !one.ends_with("/>") {
                    open.push(made);
                    continue;
                }
                made
            };
            match open.last_mut() {
                Some(o) => o.kids.push(Kid::El(done)),
                None => return Some(done),
            }
        }
        None
    }

    pub fn write_to(&self, to: &mut String) {
        to.push('<');
        to.push_str(&self.name);
        for (n, v) in &self.says {
            to.push(' ');
            to.push_str(n);
            to.push_str("=\"");
            to.push_str(v);
            to.push('"');
        }
        if self.kids.is_empty() {
            to.push_str("/>");
            return;
        }
        to.push('>');
        for k in &self.kids {
            match k {
                Kid::El(e) => e.write_to(to),
                Kid::Raw(r) => to.push_str(r),
            }
        }
        to.push_str("</");
        to.push_str(&self.name);
        to.push('>');
    }

    pub fn write(&self) -> String {
        let mut made = String::new();
        self.write_to(&mut made);
        made
    }

    pub fn local(&self) -> &str {
        local(&self.name)
    }

    pub fn is(&self, name: &str) -> bool {
        self.local() == name
    }

    /// The same under another name, with what stands before the colon.
    pub fn called(mut self, name: &str) -> Self {
        self.name = match self.name.split_once(':') {
            Some((of, _)) => format!("{of}:{name}"),
            None => name.to_owned(),
        };
        self
    }

    pub fn said(&self, name: &str) -> Option<&str> {
        self.says.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub fn say(&mut self, name: &str, value: impl AsRef<str>) -> &mut Self {
        let value = escaped(value.as_ref()).replace(['\n', '\r', '\t'], " ");
        match self.says.iter_mut().find(|(n, _)| n == name) {
            Some(s) => s.1 = value,
            None => self.says.push((name.to_owned(), value)),
        }
        self
    }

    pub fn unsay(&mut self, name: &str) {
        self.says.retain(|(n, _)| n != name);
    }

    pub fn say_or_not(&mut self, name: &str, value: Option<impl AsRef<str>>) {
        match value {
            Some(v) => {
                self.say(name, v);
            }
            None => self.unsay(name),
        }
    }

    #[must_use]
    pub fn saying(mut self, name: &str, value: impl AsRef<str>) -> Self {
        self.say(name, value);
        self
    }

    #[must_use]
    pub fn holding(mut self, all: impl IntoIterator<Item = Self>) -> Self {
        self.kids.extend(all.into_iter().map(Kid::El));
        self
    }

    pub fn els(&self) -> impl Iterator<Item = &Self> {
        self.kids.iter().filter_map(|k| if let Kid::El(e) = k { Some(e) } else { None })
    }

    pub fn els_mut(&mut self) -> impl Iterator<Item = &mut Self> {
        self.kids.iter_mut().filter_map(|k| if let Kid::El(e) = k { Some(e) } else { None })
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.els().find(|e| e.is(name))
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Self> {
        self.els_mut().find(|e| e.is(name))
    }

    /// Takes away all of these names.
    pub fn drop(&mut self, names: &[&str]) {
        self.kids.retain(|k| if let Kid::El(e) = k { !names.contains(&e.local()) } else { true });
    }

    /// Puts one where it belongs among those that are there. An order is a list of names, and those between bars take the place of each other.
    pub fn put(&mut self, order: &[&str], new: Self) -> &mut Self {
        let rank = |n: &str| order.iter().position(|o| o.split('|').any(|o| o == n));
        let own = rank(new.local());
        if let Some(o) = own {
            let same: Vec<&str> = order[o].split('|').collect();
            self.drop(&same);
        } else {
            let name = new.local().to_owned();
            self.drop(&[&name]);
        }
        let after = |k: &Kid| if let Kid::El(e) = k { rank(e.local()).unwrap_or(order.len()) > own.unwrap_or(order.len()) } else { false };
        let at = self.kids.iter().position(after).unwrap_or(self.kids.len());
        self.kids.insert(at, Kid::El(new));
        self
    }

    /// The one of a name, made where it belongs if it isn't there.
    pub fn need(&mut self, order: &[&str], name: &str) -> &mut Self {
        if self.child(local(name)).is_none() {
            self.put(order, Self::new(name));
        }
        self.child_mut(local(name)).expect("it was just put there")
    }

    /// This one and all in it.
    pub fn each(&mut self, f: &mut dyn FnMut(&mut Self)) {
        f(self);
        self.els_mut().for_each(|e| e.each(f));
    }

    /// Takes away all in it of which this is so.
    pub fn without(&mut self, f: &dyn Fn(&Self) -> bool) {
        self.kids.retain_mut(|k| match k {
            Kid::El(e) if f(e) => false,
            Kid::El(e) => {
                e.without(f);
                true
            }
            Kid::Raw(_) => true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_touches_comes_out_as_it_went_in() {
        let raw = "<a:p x=\"1 &gt; 0\" r:id=\"rId1\"><!-- <b> --><a:r><a:t> 字 &amp; </a:t></a:r><a:e/><![CDATA[<z>]]></a:p>";
        assert_eq!(El::parse(raw).unwrap().write(), raw);
        assert_eq!(El::parse("<?xml version=\"1.0\"?>\n<a b='\"'/>").unwrap().write(), "<a b=\"&quot;\"/>");
    }

    #[test]
    fn a_new_one_goes_where_it_belongs() {
        const ORDER: &[&str] = &["xfrm", "prstGeom|custGeom", "ln"];
        let mut e = El::parse("<p:spPr><a:xfrm/><a:custGeom/><a:other/></p:spPr>").unwrap();
        e.put(ORDER, El::new("a:ln"));
        e.put(ORDER, El::new("a:prstGeom").saying("prst", "a\"b"));
        assert_eq!(e.write(), "<p:spPr><a:xfrm/><a:prstGeom prst=\"a&quot;b\"/><a:ln/><a:other/></p:spPr>");
    }
}
