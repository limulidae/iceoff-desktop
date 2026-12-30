//! What a file does not have yet: a new one of ours, a style, a list, a picture.

use std::time::SystemTime;

use crate::raw::{self, escaped};

pub const STYLES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
pub const NUMBERING: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub const NO_STYLES: &str = "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"></w:styles>";
pub const NO_LISTS: &str = "<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"></w:numbering>";

/// A table is held by a line above and one below, and hairlines between its rows.
pub const RULES: &str = "<w:tblBorders><w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"808790\"/><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"808790\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D9DDE2\"/></w:tblBorders>";
pub const ROOM: &str = "<w:tblCellMar><w:left w:w=\"60\" w:type=\"dxa\"/><w:right w:w=\"120\" w:type=\"dxa\"/></w:tblCellMar>";
pub const HEAD_LINE: &str = "<w:tcBorders><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"808790\"/></w:tcBorders>";

/// The time in Greenwich, as Word writes it.
pub fn now() -> String {
    let all = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (all / 86400, all % 86400);
    // Counted from a first of March, so that the day a leap year has more is the last.
    let z = days + 719_468;
    let (era, day) = (z / 146_097, z % 146_097);
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (year, month) = (era * 400 + year + u64::from(month >= 10), if month < 10 { month + 3 } else { month - 9 });
    format!("{year:04}-{month:02}-{date:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// A style by the name Word knows it by, and its id.
pub fn style(name: &str) -> (String, String) {
    // Room above and below in 20ths of a point, letters in half points, how deep in the list of contents.
    let (id, before, after, size, deep) = match name {
        "title" => ("Title", 0, 240, 48, None),
        "heading 1" => ("Heading1", 320, 90, 32, Some(0)),
        "heading 2" => ("Heading2", 240, 70, 26, Some(1)),
        "heading 3" => ("Heading3", 220, 60, 23, Some(2)),
        _ => {
            let made = "<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"12\" w:color=\"C9CFD6\"/></w:pBdr><w:ind w:left=\"360\"/></w:pPr><w:rPr><w:color w:val=\"5B636D\"/></w:rPr></w:style>";
            return ("Quote".into(), made.into());
        }
    };
    let shown = if name == "title" { "Title".to_owned() } else { name.to_owned() };
    let outline = deep.map_or(String::new(), |d: u8| format!("<w:outlineLvl w:val=\"{d}\"/>"));
    let made = format!(
        "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{shown}\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
         <w:spacing w:before=\"{before}\" w:after=\"{after}\" w:line=\"288\" w:lineRule=\"auto\"/>{outline}</w:pPr>\
         <w:rPr><w:b/><w:bCs/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr></w:style>"
    );
    (id.into(), made)
}

/// A kind of list, of points or of numbers.
pub fn list(id: u32, numbers: bool) -> String {
    let mut made = format!("<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
    for i in 0..9_u32 {
        let left = 360 * (i + 1);
        let (form, text) = if numbers { ("decimal", format!("%{}.", i + 1)) } else { ("bullet", ["•", "–", "•"][(i % 3) as usize].into()) };
        made.push_str(&format!(
            "<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{form}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/>\
             <w:pPr><w:ind w:left=\"{left}\" w:hanging=\"360\"/></w:pPr></w:lvl>"
        ));
    }
    made + "</w:abstractNum>"
}

/// A picture that stands in its line like a letter.
pub fn drawing(relation: &str, id: u32, (wide, high): (u64, u64), told: &str) -> String {
    let told = escaped(told);
    format!(
        "<w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
         <wp:extent cx=\"{wide}\" cy=\"{high}\"/><wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{told}\"/>\
         <a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
         <pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"Picture {id}\"/><pic:cNvPicPr/></pic:nvPicPr>\
         <pic:blipFill><a:blip xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"{relation}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
         <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{wide}\" cy=\"{high}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
         </a:graphicData></a:graphic></wp:inline></w:drawing>"
    )
}

/// The same drawing, larger or smaller.
pub fn resized(drawing: &str, by: f32) -> String {
    let mut made = String::with_capacity(drawing.len());
    let mut rest = drawing;
    while let Some(i) = [rest.find("<wp:extent "), rest.find("<a:ext ")].into_iter().flatten().min() {
        let tag = raw::open(&rest[i..]);
        made.push_str(&rest[..i]);
        let mut new = tag.to_owned();
        for name in ["cx=\"", "cy=\""] {
            if let Some(from) = new.find(name).map(|f| f + name.len())
                && let Some(long) = new[from..].find('"')
                && let Ok(was) = new[from..from + long].parse::<f64>()
            {
                new.replace_range(from..from + long, &((was * f64::from(by)).round() as i64).to_string());
            }
        }
        made.push_str(&new);
        rest = &rest[i + tag.len()..];
    }
    made + rest
}

/// The parts of a new file with nothing in it yet.
pub fn parts(language: &str, letter: bool) -> [(&'static str, String); 5] {
    let east = match language {
        l if l.starts_with("zh-CN") || l.starts_with("zh-Hans") => "Microsoft YaHei",
        l if l.starts_with("ja") => "Yu Gothic",
        l if l.starts_with("ko") => "Malgun Gothic",
        _ => "Microsoft JhengHei",
    };
    let paper = if letter { "w:w=\"12240\" w:h=\"15840\"" } else { "w:w=\"11906\" w:h=\"16838\"" };
    let main = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let ties = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let styles = ["title", "heading 1", "heading 2", "heading 3", "quote"].map(|n| style(n).1).concat();
    [
        (
            "[Content_Types].xml",
            format!(
                "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                 <Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
                 <Override PartName=\"/word/styles.xml\" ContentType=\"{STYLES}\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            format!(
                "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{ties}/officeDocument\" Target=\"word/document.xml\"/></Relationships>"
            ),
        ),
        (
            "word/document.xml",
            format!(
                "{HEAD}<w:document xmlns:w=\"{main}\" xmlns:r=\"{ties}\"><w:body><w:sectPr><w:pgSz {paper}/><w:pgMar w:top=\"1304\" w:right=\"1417\" w:bottom=\"1304\" w:left=\"1417\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>"
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{ties}/styles\" Target=\"styles.xml\"/></Relationships>"
            ),
        ),
        (
            "word/styles.xml",
            format!(
                "{HEAD}<w:styles xmlns:w=\"{main}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\" w:eastAsia=\"{east}\"/>\
                 <w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"en-US\" w:eastAsia=\"{}\"/></w:rPr></w:rPrDefault>\
                 <w:pPrDefault><w:pPr><w:spacing w:after=\"90\" w:line=\"312\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
                 <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{styles}</w:styles>",
                escaped(if language.is_empty() { "zh-TW" } else { language })
            ),
        ),
    ]
}
