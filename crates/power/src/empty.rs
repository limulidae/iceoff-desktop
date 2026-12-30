//! A presentation nobody has written anything in yet: its colours, its letters, and three kinds of pages.

use iceoff_office::raw::escaped;

use crate::store::HEAD;

const MAIN: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const DRAWN: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const TIES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const KIND: &str = "application/vnd.openxmlformats-officedocument.presentationml";

/// Dark and light, the second ones of each, six others, and links.
const COLOURS: [(&str, &str); 12] = [
    ("dk1", "1A2027"),
    ("lt1", "FFFFFF"),
    ("dk2", "123B5D"),
    ("lt2", "EEF3F8"),
    ("accent1", "0B6BCB"),
    ("accent2", "12A594"),
    ("accent3", "E5862D"),
    ("accent4", "7A5AF8"),
    ("accent5", "D6409F"),
    ("accent6", "6B7885"),
    ("hlink", "0B6BCB"),
    ("folHlink", "7A5AF8"),
];

fn ties(all: &[(&str, &str)]) -> String {
    let one = |(i, (kind, to)): (usize, &(&str, &str))| format!("<Relationship Id=\"rId{}\" Type=\"{TIES}/{kind}\" Target=\"{to}\"/>", i + 1);
    format!("{HEAD}<Relationships xmlns=\"{PACKAGE}\">{}</Relationships>", all.iter().enumerate().map(one).collect::<String>())
}

fn theme(han: &str) -> String {
    let colours: String = COLOURS.iter().map(|(n, c)| format!("<a:{n}><a:srgbClr val=\"{c}\"/></a:{n}>")).collect();
    let font = |n: &str| format!("<a:{n}Font><a:latin typeface=\"Calibri\"/><a:ea typeface=\"{}\"/><a:cs typeface=\"\"/></a:{n}Font>", escaped(han));
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = |w: u32| format!("<a:ln w=\"{w}\">{fill}<a:prstDash val=\"solid\"/></a:ln>");
    let quiet = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "{HEAD}<a:theme xmlns:a=\"{DRAWN}\" name=\"iceoff\"><a:themeElements><a:clrScheme name=\"iceoff\">{colours}</a:clrScheme>\
         <a:fontScheme name=\"iceoff\">{}{}</a:fontScheme><a:fmtScheme name=\"iceoff\"><a:fillStyleLst>{}</a:fillStyleLst>\
         <a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{}</a:bgFillStyleLst></a:fmtScheme>\
         </a:themeElements></a:theme>",
        font("major"),
        font("minor"),
        fill.repeat(3),
        line(9525),
        line(19050),
        line(28575),
        quiet.repeat(3),
        fill.repeat(3)
    )
}

const NOBODY: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";

/// A place to be filled: its number, what it is for, where it is in points, and what its words are like.
fn place(id: u32, ph: &str, name: &str, at: Option<[f32; 4]>, room: &str, levels: &str) -> String {
    let e = |v: f32| (v * 12700.) as i64;
    let at = at.map_or_else(String::new, |[x, y, w, h]| {
        format!(
            "<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>",
            e(x),
            e(y),
            e(w),
            e(h)
        )
    });
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {ph}/></p:nvPr></p:nvSpPr><p:spPr>{at}</p:spPr>\
         <p:txBody><a:bodyPr{room}</a:bodyPr><a:lstStyle>{levels}</a:lstStyle><a:p><a:r><a:rPr/><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
        escaped(name),
        escaped(name)
    )
}

fn layout(kind: &str, name: &str, places: &str) -> String {
    format!(
        "{HEAD}<p:sldLayout xmlns:a=\"{DRAWN}\" xmlns:r=\"{TIES}\" xmlns:p=\"{MAIN}\" type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{}\"><p:spTree>{NOBODY}{places}</p:spTree></p:cSld>\
         <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        escaped(name)
    )
}

/// What the kinds of pages and their places are called.
pub struct Names<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub words: &'a str,
    pub blank: &'a str,
}

/// How large a page is, in points.
pub const SIZE: (f32, f32) = (960., 540.);

pub fn file(han: &str, language: &str, n: &Names) -> anyhow::Result<Vec<u8>> {
    let ink = |c: &str| format!("<a:solidFill><a:schemeClr val=\"{c}\"/></a:solidFill>");
    let letters = |size: u32, bold: bool, c: &str, which: &str| {
        format!(
            "<a:defRPr sz=\"{size}\" b=\"{}\" kern=\"1200\">{}<a:latin typeface=\"+{which}-lt\"/><a:ea typeface=\"+{which}-ea\"/><a:cs typeface=\"+{which}-cs\"/></a:defRPr>",
            u8::from(bold),
            ink(c)
        )
    };
    let title = format!(
        "<a:lvl1pPr algn=\"l\"><a:lnSpc><a:spcPct val=\"105000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"0\"/></a:spcBef><a:buNone/>{}</a:lvl1pPr>",
        letters(3200, true, "tx1", "mj")
    );
    let words: String = (1..=9)
        .map(|i| {
            let left = (18 * i + 4 * (i - 1)) * 12700;
            format!(
                "<a:lvl{i}pPr marL=\"{left}\" indent=\"-228600\" algn=\"l\"><a:lnSpc><a:spcPct val=\"120000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"{}\"/></a:spcBef>\
                 <a:buClr><a:schemeClr val=\"accent1\"/></a:buClr><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>{}</a:lvl{i}pPr>",
                if i == 1 { 1000 } else { 500 },
                letters([2000, 1800, 1600][(i as usize - 1).min(2)], false, "tx1", "mn")
            )
        })
        .collect();
    let others: String = (1..=9)
        .map(|i| format!("<a:lvl{i}pPr marL=\"{}\" algn=\"l\">{}</a:lvl{i}pPr>", (i - 1) * 457_200, letters(1800, false, "tx1", "mn")))
        .collect();
    let no_pad = " lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\"";
    let title_at = [60., 40., 840., 64.];
    let words_at = [60., 124., 840., 356.];
    let foot = |id: u32, ph: &str, name: &str, at: Option<[f32; 4]>, side: &str| {
        let text = if ph.contains("sldNum") {
            "<a:fld id=\"{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}\" type=\"slidenum\"><a:rPr/><a:t>‹#›</a:t></a:fld>"
        } else {
            ""
        };
        let levels = at.map_or_else(String::new, |_| format!("<a:lvl1pPr algn=\"{side}\">{}</a:lvl1pPr>", letters(1100, false, "accent6", "mn")));
        let made = place(id, ph, name, at, &format!("{no_pad} anchor=\"ctr\">"), &levels);
        made.replace(&format!("<a:r><a:rPr/><a:t>{}</a:t></a:r>", escaped(name)), text)
    };
    let feet = |at: bool, id: u32| {
        let own = |v: [f32; 4]| at.then_some(v);
        foot(id, "type=\"ftr\" sz=\"quarter\" idx=\"11\"", "Footer", own([60., 500., 600., 22.]), "l")
            + &foot(id + 1, "type=\"sldNum\" sz=\"quarter\" idx=\"12\"", "Number", own([820., 500., 80., 22.]), "r")
    };
    let master = format!(
        "{HEAD}<p:sldMaster xmlns:a=\"{DRAWN}\" xmlns:r=\"{TIES}\" xmlns:p=\"{MAIN}\"><p:cSld><p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg><p:spTree>{NOBODY}{}{}{}</p:spTree></p:cSld>\
         <p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
         <p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/><p:sldLayoutId id=\"2147483650\" r:id=\"rId2\"/><p:sldLayoutId id=\"2147483651\" r:id=\"rId3\"/></p:sldLayoutIdLst>\
         <p:txStyles><p:titleStyle>{title}</p:titleStyle><p:bodyStyle>{words}</p:bodyStyle><p:otherStyle>{others}</p:otherStyle></p:txStyles></p:sldMaster>",
        ink("bg1"),
        place(2, "type=\"title\"", n.title, Some(title_at), &format!("{no_pad} anchor=\"t\"><a:normAutofit/>"), ""),
        place(3, "type=\"body\" idx=\"1\"", n.words, Some(words_at), &format!("{no_pad}><a:normAutofit/>"), ""),
        feet(true, 4)
    );
    let big = format!("<a:lvl1pPr algn=\"l\">{}</a:lvl1pPr>", letters(4800, true, "tx1", "mj"));
    let under = format!("<a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"l\"><a:buNone/>{}</a:lvl1pPr>", letters(2200, false, "accent6", "mn"));
    let first = place(2, "type=\"ctrTitle\"", n.title, Some([80., 150., 800., 130.]), &format!("{no_pad} anchor=\"b\"><a:normAutofit/>"), &big)
        + &place(3, "type=\"subTitle\" idx=\"1\"", n.subtitle, Some([80., 296., 800., 80.]), &format!("{no_pad}><a:normAutofit/>"), &under);
    let own = place(2, "type=\"title\"", n.title, None, ">", "") + &place(3, "idx=\"1\"", n.words, None, ">", "") + &feet(false, 4);
    let over = |part: &str, kind: &str| format!("<Override PartName=\"/ppt/{part}\" ContentType=\"{kind}\"/>");
    let types = format!(
        "{HEAD}<Types xmlns=\"{TYPES}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{}{}{}{}{}{}</Types>",
        over("presentation.xml", &format!("{KIND}.presentation.main+xml")),
        over("slideMasters/slideMaster1.xml", &format!("{KIND}.slideMaster+xml")),
        over("slideLayouts/slideLayout1.xml", &format!("{KIND}.slideLayout+xml")),
        over("slideLayouts/slideLayout2.xml", &format!("{KIND}.slideLayout+xml")),
        over("slideLayouts/slideLayout3.xml", &format!("{KIND}.slideLayout+xml")),
        over("theme/theme1.xml", "application/vnd.openxmlformats-officedocument.theme+xml"),
    );
    let presentation = format!(
        "{HEAD}<p:presentation xmlns:a=\"{DRAWN}\" xmlns:r=\"{TIES}\" xmlns:p=\"{MAIN}\" saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle><a:defPPr><a:defRPr lang=\"{language}\"/></a:defPPr>{others}</p:defaultTextStyle></p:presentation>"
    );
    let up = ties(&[("slideMaster", "../slideMasters/slideMaster1.xml")]);
    iceoff_office::package::made(&[
        ("[Content_Types].xml", types),
        ("_rels/.rels", ties(&[("officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", presentation),
        ("ppt/_rels/presentation.xml.rels", ties(&[("slideMaster", "slideMasters/slideMaster1.xml"), ("theme", "theme/theme1.xml")])),
        ("ppt/slideMasters/slideMaster1.xml", master),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            ties(&[
                ("slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("slideLayout", "../slideLayouts/slideLayout2.xml"),
                ("slideLayout", "../slideLayouts/slideLayout3.xml"),
                ("theme", "../theme/theme1.xml"),
            ]),
        ),
        ("ppt/slideLayouts/slideLayout1.xml", layout("title", n.title, &first)),
        ("ppt/slideLayouts/slideLayout2.xml", layout("obj", n.words, &own)),
        ("ppt/slideLayouts/slideLayout3.xml", layout("blank", n.blank, &feet(false, 2))),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", up.clone()),
        ("ppt/slideLayouts/_rels/slideLayout2.xml.rels", up.clone()),
        ("ppt/slideLayouts/_rels/slideLayout3.xml.rels", up),
        ("ppt/theme/theme1.xml", theme(han)),
    ])
}
