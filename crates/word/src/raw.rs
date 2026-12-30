//! XML as text. What is kept is copied from the file as it stands there, so pieces of it are handled as strings.

use std::fmt::Write;

pub use iceoff_office::raw::{children, escaped, get, inside, open, set};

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
