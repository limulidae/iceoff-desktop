//! What a paragraph is in Word's words, and the numbers Word counts by itself.

use std::collections::HashMap;

use roxmltree::{Document, Node};

pub fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

/// Something said of an element, whatever is before the colon.
pub fn said<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// The `val` of a setting: of `<w:sz w:val="24"/>` it is 24.
pub fn val<'a>(settings: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(settings, name).and_then(|n| said(n, "val"))
}

/// Whether a setting that is on by being there is on.
pub fn flag(settings: Node, name: &str) -> Option<bool> {
    child(settings, name).map(|n| !matches!(said(n, "val"), Some("0" | "false" | "off" | "none")))
}

/// What a style, or a paragraph itself, says about how it looks. Nothing where it says nothing.
#[derive(Clone, Debug, Default)]
pub struct Says {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    /// In half points.
    pub size: Option<u32>,
    /// 0 is a first heading, and 9 none.
    pub outline: Option<u8>,
    /// The list it counts in, and how deep.
    pub list: Option<String>,
    pub deep: Option<u8>,
}

impl Says {
    pub fn of(ppr: Option<Node>, rpr: Option<Node>) -> Self {
        let mut made = Self::default();
        if let Some(r) = rpr {
            made.bold = flag(r, "b");
            made.italic = flag(r, "i");
            made.underline = flag(r, "u");
            made.strike = match (flag(r, "strike"), flag(r, "dstrike")) {
                (None, None) => None,
                (a, b) => Some(a == Some(true) || b == Some(true)),
            };
            made.size = val(r, "sz").and_then(|s| s.parse().ok());
        }
        if let Some(p) = ppr {
            made.outline = val(p, "outlineLvl").and_then(|s| s.parse().ok());
            if let Some(n) = child(p, "numPr") {
                made.list = val(n, "numId").map(str::to_owned);
                made.deep = val(n, "ilvl").and_then(|s| s.parse().ok());
            }
        }
        made
    }

    /// This, and where it says nothing, the other.
    pub fn or(self, other: &Self) -> Self {
        Self {
            bold: self.bold.or(other.bold),
            italic: self.italic.or(other.italic),
            underline: self.underline.or(other.underline),
            strike: self.strike.or(other.strike),
            size: self.size.or(other.size),
            outline: self.outline.or(other.outline),
            list: self.list.or_else(|| other.list.clone()),
            deep: self.deep.or(other.deep),
        }
    }
}

#[derive(Debug, Default)]
struct Style {
    /// Its name in English, which is the same whatever language Word speaks.
    name: String,
    based: Option<String>,
    says: Says,
}

#[derive(Debug, Default)]
pub struct Styles {
    all: HashMap<String, Style>,
    /// For paragraphs that name none.
    usual: Option<String>,
    all_say: Says,
}

impl Styles {
    pub fn read(xml: &str) -> Self {
        let Ok(d) = Document::parse(xml) else { return Self::default() };
        let mut made = Self::default();
        if let Some(defaults) = child(d.root_element(), "docDefaults") {
            let r = child(defaults, "rPrDefault").and_then(|n| child(n, "rPr"));
            let p = child(defaults, "pPrDefault").and_then(|n| child(n, "pPr"));
            made.all_say = Says::of(p, r);
        }
        for s in d.root_element().children().filter(|n| n.tag_name().name() == "style") {
            let Some(id) = said(s, "styleId") else { continue };
            if said(s, "type") == Some("paragraph") && matches!(said(s, "default"), Some("1" | "true" | "on")) {
                made.usual = Some(id.to_owned());
            }
            let name = val(s, "name").unwrap_or(id).to_lowercase();
            made.all
                .insert(id.to_owned(), Style { based: val(s, "basedOn").map(str::to_owned), name, says: Says::of(child(s, "pPr"), child(s, "rPr")) });
        }
        made
    }

    /// The names of a style and of those it is made from, the nearest first.
    fn line(&self, id: Option<&str>) -> Vec<&Style> {
        let mut made = vec![];
        let mut next = id.map(str::to_owned);
        while let Some(s) = next.as_ref().and_then(|id| self.all.get(id)) {
            made.push(s);
            // Two that are made from each other would go round for ever.
            if made.len() > 20 {
                break;
            }
            next = s.based.clone();
        }
        made
    }

    /// All a paragraph's style says, with what goes for every paragraph.
    pub fn says(&self, id: Option<&str>) -> Says {
        self.line(id.or(self.usual.as_deref())).into_iter().fold(Says::default(), |all, s| all.or(&s.says)).or(&self.all_say)
    }

    /// What a style for letters says.
    pub fn letters(&self, id: &str) -> Says {
        self.line(Some(id)).into_iter().fold(Says::default(), |all, s| all.or(&s.says))
    }

    pub fn names(&self, id: Option<&str>) -> Vec<&str> {
        self.line(id).into_iter().map(|s| s.name.as_str()).collect()
    }

    /// The style with a name, if the file has it.
    pub fn named(&self, name: &str) -> Option<&str> {
        self.all.iter().find(|(_, s)| s.name == name).map(|(id, _)| id.as_str())
    }
}

#[derive(Clone, Debug, Default)]
struct Level {
    form: String,
    text: String,
    start: u32,
}

/// The lists of a file, counted as they are met.
#[derive(Debug, Default)]
pub struct Lists {
    /// Of each list, the kind it is.
    kinds: HashMap<String, String>,
    levels: HashMap<String, Vec<Level>>,
    counts: HashMap<String, Vec<u32>>,
    /// Where a list of its own begins to count.
    starts: HashMap<String, Vec<Option<u32>>>,
    begun: Vec<String>,
}

impl Lists {
    pub fn read(xml: &str) -> Self {
        let Ok(d) = Document::parse(xml) else { return Self::default() };
        let mut made = Self::default();
        let level = |l: Node| Level {
            form: val(l, "numFmt").unwrap_or("decimal").to_owned(),
            start: val(l, "start").and_then(|s| s.parse().ok()).unwrap_or(1),
            text: val(l, "lvlText").unwrap_or_default().to_owned(),
        };
        for n in d.root_element().children().filter(Node::is_element) {
            match n.tag_name().name() {
                "abstractNum" => {
                    let id = said(n, "abstractNumId").unwrap_or_default().to_owned();
                    made.levels.insert(id, n.children().filter(|c| c.tag_name().name() == "lvl").map(level).collect());
                }
                "num" => {
                    let id = said(n, "numId").unwrap_or_default().to_owned();
                    let starts = n.children().filter(|c| c.tag_name().name() == "lvlOverride").fold(vec![None; 9], |mut all, o| {
                        let at = said(o, "ilvl").and_then(|i| i.parse::<usize>().ok()).unwrap_or(0).min(8);
                        all[at] = val(o, "startOverride").and_then(|s| s.parse().ok());
                        all
                    });
                    made.starts.insert(id.clone(), starts);
                    made.kinds.insert(id, val(n, "abstractNumId").unwrap_or_default().to_owned());
                }
                _ => {}
            }
        }
        made
    }

    /// What Word writes before a paragraph of a list, and whether that is a point. Each call counts one further.
    pub fn next(&mut self, list: &str, deep: usize) -> Option<(String, bool)> {
        let kind = self.kinds.get(list)?.clone();
        let levels = self.levels.get(&kind)?;
        let level = levels.get(deep)?.clone();
        if level.form == "bullet" {
            return Some((level.text, true));
        }
        let first = !self.begun.iter().any(|b| b == list);
        let starts = self.starts.get(list).cloned().unwrap_or_default();
        let counts = self.counts.entry(kind).or_insert_with(|| vec![0; 9]);
        if first {
            self.begun.push(list.to_owned());
            for (i, s) in starts.iter().enumerate() {
                if s.is_some() {
                    counts[i] = 0;
                }
            }
        }
        let start = |i: usize| starts.get(i).copied().flatten().unwrap_or_else(|| levels.get(i).map_or(1, |l| l.start));
        for (i, c) in counts.iter_mut().enumerate().take(deep + 1) {
            if *c == 0 {
                *c = start(i);
            } else if i == deep {
                *c += 1;
            }
        }
        counts[deep + 1..].iter_mut().for_each(|c| *c = 0);
        let mut made = level.text.clone();
        for (i, c) in counts.iter().enumerate().take(deep + 1) {
            made = made.replace(&format!("%{}", i + 1), &counted(*c, levels.get(i).map_or("decimal", |l| &l.form)));
        }
        Some((made, false))
    }

    /// Whether a list counts 1. 2. 3., which iceoff does itself.
    pub fn is_plain(&self, list: &str, deep: usize) -> bool {
        let level = self.kinds.get(list).and_then(|k| self.levels.get(k)).and_then(|l| l.get(deep));
        level.is_some_and(|l| l.form == "decimal" && l.text == format!("%{}.", deep + 1))
    }
}

/// A count as Word writes it in one of its many ways.
fn counted(n: u32, form: &str) -> String {
    let letter = |from: char| {
        let n = n.max(1) - 1;
        let c = char::from_u32(from as u32 + n % 26).unwrap_or(from);
        c.to_string().repeat((n / 26 + 1) as usize)
    };
    let of = |all: &str| all.chars().nth((n.max(1) as usize - 1) % all.chars().count()).map(String::from).unwrap_or_default();
    match form {
        "upperRoman" => roman(n),
        "lowerRoman" => roman(n).to_lowercase(),
        "upperLetter" => letter('A'),
        "lowerLetter" => letter('a'),
        "decimalZero" => format!("{n:02}"),
        "decimalFullWidth" | "decimalFullWidth2" => n.to_string().chars().filter_map(|c| char::from_u32(c as u32 + 0xfee0)).collect(),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" if (1..=20).contains(&n) => {
            char::from_u32(0x245f + n).map(String::from).unwrap_or_default()
        }
        "taiwaneseCounting" | "taiwaneseCountingThousand" | "chineseCounting" | "chineseCountingThousand" | "japaneseCounting" | "koreanCounting" => {
            iceoff_doc::in_chinese(n as usize)
        }
        "ideographTraditional" => of("甲乙丙丁戊己庚辛壬癸"),
        "ideographZodiac" => of("子丑寅卯辰巳午未申酉戌亥"),
        "ideographLegalTraditional" | "chineseLegalSimplified" => {
            let plain = iceoff_doc::in_chinese(n as usize);
            plain
                .chars()
                .map(|c| "一二三四五六七八九十百零".chars().zip("壹貳參肆伍陸柒捌玖拾佰零".chars()).find(|p| p.0 == c).map_or(c, |p| p.1))
                .collect()
        }
        "none" => String::new(),
        _ => n.to_string(),
    }
}

fn roman(mut n: u32) -> String {
    const SIGNS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut made = String::new();
    for (value, sign) in SIGNS {
        while n >= value && made.len() < 40 {
            made.push_str(sign);
            n -= value;
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_word_writes_them() {
        let of = |n, form: &str| counted(n, form);
        assert_eq!(
            [of(4, "upperRoman"), of(28, "lowerLetter"), of(12, "taiwaneseCountingThousand"), of(3, "ideographTraditional")],
            ["IV", "bb", "十二", "丙"]
        );
        assert_eq!([of(12, "ideographLegalTraditional"), of(3, "decimalEnclosedCircle"), of(10, "decimalFullWidth")], ["拾貳", "③", "１０"]);
    }

    #[test]
    fn lists_count_on_and_begin_again() {
        let xml = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="1">
            <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="taiwaneseCountingThousand"/><w:lvlText w:val="第%1條"/></w:lvl>
            <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2."/></w:lvl></w:abstractNum>
            <w:num w:numId="5"><w:abstractNumId w:val="1"/></w:num>
            <w:num w:numId="6"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num></w:numbering>"#;
        let mut l = Lists::read(xml);
        let mut next = |list: &str, deep| l.next(list, deep).unwrap().0;
        let all = [next("5", 0), next("5", 1), next("5", 1), next("5", 0), next("5", 1), next("6", 0), next("6", 0)];
        assert_eq!(all, ["第一條", "1.", "2.", "第二條", "1.", "第一條", "第二條"]);
        assert!(l.is_plain("5", 1) && !l.is_plain("5", 0));
    }
}
