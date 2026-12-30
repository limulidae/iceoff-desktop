use std::io::{Cursor, Write};
use std::sync::Arc;

use iceoff_doc::{Block, Editor, Look, Marker, Para, Picture, Rich, Role, Table, soak};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::{Word, fresh, raw};

const MAIN: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:m=\"m\" xmlns:w14=\"w14\"";

/// A file with these paragraphs in it, and something else that nobody looks at.
fn file(body: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in fresh::parts("zh-TW", false) {
        let text = match name {
            "word/document.xml" => {
                format!("<w:document {MAIN}><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr></w:body></w:document>")
            }
            _ => text,
        };
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.start_file("customXml/secret.bin", SimpleFileOptions::default()).unwrap();
    zip.write_all(b"\0left alone\xff").unwrap();
    zip.finish().unwrap().into_inner()
}

fn open(body: &str) -> (Word, Vec<Block>) {
    Word::open(file(body), |_| Some((40, 20))).unwrap()
}

fn text(b: &Block) -> &str {
    b.words(0).text()
}

/// The body as it is written after a change.
fn written(word: &Word, blocks: Vec<Block>) -> String {
    let made = word.write(Editor::new(blocks).blocks()).unwrap();
    let (again, _) = Word::open(made, |_| Some((40, 20))).unwrap();
    assert_eq!(again.package.part("customXml/secret.bin").unwrap(), b"\0left alone\xff");
    let xml = &again.xml;
    xml[xml.find("<w:body>").unwrap() + 8..xml.rfind("<w:sectPr>").unwrap()].to_owned()
}

fn edit(blocks: &mut [Block], block: usize, from: &str, to: &str) {
    let w = blocks[block].words_mut(0);
    let at = w.text().find(from).unwrap();
    let look = w.look_at(at + from.len());
    w.splice(at..at + from.len(), &Rich::with(to, look));
}

const CLAUSE: &str = "<w:p w:rsidR=\"00A1\"><w:pPr><w:jc w:val=\"both\"/><w:spacing w:line=\"360\"/></w:pPr><w:bookmarkStart w:id=\"7\" w:name=\"rent\"/>\
<w:r><w:rPr><w:rFonts w:eastAsia=\"標楷體\"/><w:sz w:val=\"28\"/></w:rPr><w:t>乙方應於每月 5 日前</w:t></w:r><w:bookmarkEnd w:id=\"7\"/>\
<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:footnoteReference w:id=\"2\"/></w:r>\
<w:r><w:rPr><w:rFonts w:eastAsia=\"標楷體\"/><w:b/><w:color w:val=\"FF0000\"/></w:rPr><w:t>匯入租金</w:t></w:r></w:p>";

#[test]
fn of_a_paragraph_only_the_new_letters_are_new() {
    let (word, mut blocks) = open(&format!("<w:p><w:r><w:t>別的</w:t></w:r></w:p>{CLAUSE}"));
    assert_eq!(text(&blocks[1]), "乙方應於每月 5 日前²匯入租金");
    edit(&mut blocks, 1, "5 日", "10 日");
    let made = written(&word, blocks);
    // Everything but the 5 is as it was: the font, the size, the red, the bookmark, the footnote.
    let want = format!("<w:p><w:r><w:t>別的</w:t></w:r></w:p>{CLAUSE}")
        .replace("<w:t>乙方應於每月 5 日前</w:t>", "<w:t xml:space=\"preserve\">乙方應於每月 10 日前</w:t>")
        .replace("<w:t>匯入租金</w:t>", "<w:t xml:space=\"preserve\">匯入租金</w:t>");
    assert_eq!(made, want);
}

#[test]
fn a_look_is_put_on_top_of_what_the_letters_have() {
    let (word, mut blocks) = open(CLAUSE);
    let w = blocks[0].words_mut(0);
    let at = w.text().find("每月").unwrap();
    w.change(at..at + "每月".len(), |l| (l.bold, l.marker) = (true, Some(Marker::Yellow)));
    let at = w.text().find("匯入").unwrap();
    w.change(at..at + "匯入".len(), |l| l.bold = false);
    let made = written(&word, blocks);
    assert!(
        made.contains(
            "<w:rFonts w:eastAsia=\"標楷體\"/><w:b/><w:sz w:val=\"28\"/><w:highlight w:val=\"yellow\"/></w:rPr><w:t xml:space=\"preserve\">每月<"
        ),
        "{made}"
    );
    assert!(
        made.contains("<w:rFonts w:eastAsia=\"標楷體\"/><w:b w:val=\"0\"/><w:color w:val=\"FF0000\"/></w:rPr><w:t xml:space=\"preserve\">匯入<"),
        "{made}"
    );
}

#[test]
fn what_someone_tracked_is_wet_and_what_is_wet_is_tracked() {
    let tracked = "<w:p><w:r><w:t xml:space=\"preserve\">租金 </w:t></w:r><w:del w:id=\"1\" w:author=\"Lin\"><w:r><w:delText>六萬</w:delText></w:r></w:del>\
                   <w:ins w:id=\"2\" w:author=\"Lin\"><w:r><w:t>七萬</w:t></w:r></w:ins><w:r><w:t>元。</w:t></w:r></w:p>";
    let (word, blocks) = open(tracked);
    let was = |b: &Block| (b.original().unwrap().words(0).text().to_owned(), b.settled().unwrap().words(0).text().to_owned());
    assert_eq!(was(&blocks[0]), ("租金 六萬元。".into(), "租金 七萬元。".into()));
    // Someone goes on writing in it: whose change it was is still said.
    let mut more = blocks.clone();
    edit(&mut more, 0, "元。", "元整。");
    let made = written(&word, more);
    assert!(made.contains("<w:del w:id=\"1\" w:author=\"Lin\"><w:r><w:delText") && made.contains("<w:ins w:id=\"2\" w:author=\"Lin\">"), "{made}");
    // It is accepted, and then nothing says so any more.
    let made = written(&word, blocks.iter().filter_map(Block::settled).collect());
    assert!(!made.contains("w:ins") && !made.contains("w:del") && made.contains("七萬"), "{made}");
    // What the AI wrote and nobody has decided on, Word shows as well.
    let (word, blocks) = open(CLAUSE);
    let old: Vec<Arc<Block>> = blocks.into_iter().map(Arc::new).collect();
    let mut new = old[0].words(0).clone();
    let at = new.text().find("匯入").unwrap();
    new.splice(at..at + "匯入".len(), &Rich::plain("付清"));
    let wet = soak(&old, &[Block::para(Role::Body, new)], false);
    let made = word.write(&wet).unwrap();
    let (again, blocks) = Word::open(made, |_| None).unwrap();
    assert!(again.xml.contains("<w:del w:id=") && again.xml.contains("w:author=\"iceoff\""), "{}", again.xml);
    assert_eq!(was(&blocks[0]).0, "乙方應於每月 5 日前²匯入租金");
    assert_eq!(was(&blocks[0]).1, "乙方應於每月 5 日前²付清租金");
}

#[test]
fn numbers_that_word_counts_are_shown_and_not_written() {
    let numbering = "<w:numbering xmlns:w=\"w\"><w:abstractNum w:abstractNumId=\"1\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/>\
        <w:numFmt w:val=\"taiwaneseCountingThousand\"/><w:lvlText w:val=\"第%1條\"/></w:lvl></w:abstractNum><w:num w:numId=\"3\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>";
    let head = |t: &str| {
        format!(
            "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"3\"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"
        )
    };
    let body = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
    let all = [head("標的"), body("甲。"), head("租金"), body("乙，依第一條。"), head("保證金"), body("丙。")];
    let package = iceoff_office::package::Package::new(file(&all.concat())).unwrap();
    let file = package.with(&[("word/numbering.xml".to_owned(), numbering.as_bytes().to_vec())].into()).unwrap();
    let (word, blocks) = Word::open(file, |_| None).unwrap();
    assert_eq!(text(&blocks[2]), "第二條　租金");
    assert_eq!(blocks[2].as_para().unwrap().role, Role::Heading(1));
    // The last goes to the top. iceoff counts anew, and so will Word by itself.
    let mut e = Editor::new(blocks);
    e.carry_chapter(4..6, 0);
    assert_eq!((text(&e.blocks()[0]), text(&e.blocks()[2])), ("第一條　保證金", "第二條　標的"));
    let settled: Vec<Block> = e.blocks().iter().filter_map(|b| b.settled()).collect();
    let made = written(&word, settled);
    let quoted = body("乙，依第二條。").replace("<w:t>", "<w:t xml:space=\"preserve\">");
    let loose = |t: &str| t.replace(" xml:space=\"preserve\"", "");
    assert_eq!(loose(&made), loose(&[&*all[4], &*all[5], &*all[0], &*all[1], &*all[2], &*quoted].concat()));
}

#[test]
fn points_that_word_counts_go_on_counting() {
    let level = |i: u8, form: &str, text: &str| {
        format!("<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{form}\"/><w:lvlText w:val=\"{text}\"/></w:lvl>")
    };
    let han = "taiwaneseCountingThousand";
    let numbering = format!(
        "<w:numbering xmlns:w=\"w\"><w:abstractNum w:abstractNumId=\"1\">{}{}{}</w:abstractNum><w:num w:numId=\"3\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>",
        level(0, han, "第%1條"),
        level(1, han, "%2、"),
        level(2, han, "（%3）")
    );
    let one = |deep: u8, t: &str| {
        let style = if deep == 0 { "<w:pStyle w:val=\"Heading1\"/>" } else { "" };
        let run = if t.is_empty() { String::new() } else { format!("<w:r><w:t>{t}</w:t></w:r>") };
        format!("<w:p><w:pPr>{style}<w:numPr><w:ilvl w:val=\"{deep}\"/><w:numId w:val=\"3\"/></w:numPr></w:pPr>{run}</w:p>")
    };
    let all = [one(0, "租金"), one(1, "每月五日前付。"), one(2, "以匯款付。"), one(1, "逾期加計利息。"), one(0, "期間"), one(1, "二年。")];
    let package = iceoff_office::package::Package::new(file(&all.concat())).unwrap();
    let file = package.with(&[("word/numbering.xml".to_owned(), numbering.into_bytes())].into()).unwrap();
    let (word, blocks) = Word::open(file, |_| None).unwrap();
    let mut e = Editor::new(blocks);
    let shown = |e: &Editor| e.blocks().iter().map(|b| text(b).to_owned()).collect::<Vec<_>>();
    assert_eq!(shown(&e), ["第一條　租金", "一、每月五日前付。", "（一）以匯款付。", "二、逾期加計利息。", "第二條　期間", "一、二年。"]);
    let count = |e: &mut Editor| {
        let new = word.recount(e.blocks(), |_| None).unwrap();
        e.recount(new);
    };
    // Enter makes another point, and those after it count on.
    e.go(iceoff_doc::Place::new(1, 0, usize::MAX), false);
    e.enter();
    e.insert("得以支票付。");
    count(&mut e);
    assert_eq!(shown(&e)[1..5], ["一、每月五日前付。", "二、得以支票付。", "（一）以匯款付。", "三、逾期加計利息。"]);
    let made = |e: &Editor| written(&word, e.blocks().iter().map(|b| (**b).clone()).collect()).replace(" xml:space=\"preserve\"", "");
    let mut want = all.to_vec();
    want.insert(2, one(1, "得以支票付。"));
    assert_eq!(made(&e), want.concat());
    // Nobody writes before the number, and the first Backspace takes it.
    e.go(iceoff_doc::Place::new(2, 0, 0), false);
    e.erase(false, iceoff_doc::Reach::Letter);
    count(&mut e);
    assert_eq!(shown(&e)[1..5], ["一、每月五日前付。", "得以支票付。", "（一）以匯款付。", "二、逾期加計利息。"]);
    e.undo();
    count(&mut e);
    assert_eq!(shown(&e)[2], "二、得以支票付。");
    (0..3).for_each(|_| e.erase_block(1));
    count(&mut e);
    assert_eq!(shown(&e)[1..3], ["一、逾期加計利息。", "第二條　期間"]);
    assert_eq!(made(&e), [&all[..1], &all[3..]].concat().concat());
    // An AI that gives the point back without its number has not taken that out.
    let new = soak(&e.blocks()[1..2], &[Block::para(Role::Body, "逾期加計年息百分之五。")], false);
    assert_eq!(new[0].settled().unwrap().words(0).text(), "一、逾期加計年息百分之五。");
    let new = soak(&e.blocks()[1..2], &[Block::para(Role::Body, "一、逾期加計年息。")], false);
    assert_eq!(new[0].settled().unwrap().words(0).text(), "一、逾期加計年息。");
}

#[test]
fn new_paragraphs_are_set_as_the_others_of_their_kind() {
    let plain =
        "<w:p><w:pPr><w:ind w:firstLine=\"480\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"26\"/></w:rPr><w:t>第一段文字，寫得比較長一點。</w:t></w:r></w:p>";
    let (word, mut blocks) = open(plain);
    blocks.push(Block::para(Role::Body, "新的一段。"));
    blocks.push(Block::para(Role::Heading(2), "小標題"));
    blocks.push(Block::Para(Para { depth: 0, role: Role::Number, words: "一點".into() }));
    blocks.push(Block::para(Role::Task(true), "做好了"));
    let made = word.write(Editor::new(blocks.clone()).blocks()).unwrap();
    let (again, read) = Word::open(made, |_| None).unwrap();
    assert!(
        again.xml.contains(
            "<w:p><w:pPr><w:ind w:firstLine=\"480\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"26\"/></w:rPr><w:t xml:space=\"preserve\">新的一段。"
        )
    );
    assert_eq!(read, blocks);
}

#[test]
fn a_list_after_something_else_begins_with_one_again() {
    let n = |t: &str| Block::para(Role::Number, t);
    let b = |t: &str| Block::para(Role::Body, t);
    let blocks = vec![n("甲"), n("乙"), b("中間"), n("丙"), n("丁")];
    let word = Word::new("zh-TW", false).unwrap();
    let made = word.write(Editor::new(blocks.clone()).blocks()).unwrap();
    // What is read is what Word would show: had it counted on, these would not be numbers of ours.
    let (word, read) = Word::open(made, |_| None).unwrap();
    assert_eq!(read, blocks);
    // Something comes between two that belonged together, and then goes again.
    let apart = vec![n("甲"), b("插進來"), n("乙"), b("中間"), n("丙"), n("戊"), n("丁")];
    let made = word.write(Editor::new(apart.clone()).blocks()).unwrap();
    let (word, read) = Word::open(made, |_| None).unwrap();
    assert_eq!(read, apart);
    let together = vec![n("甲"), n("乙"), n("丙"), n("丁")];
    let made = word.write(Editor::new(together.clone()).blocks()).unwrap();
    assert_eq!(Word::open(made, |_| None).unwrap().1, together);
}

#[test]
fn a_whole_document_of_ours_comes_back_as_it_was() {
    let mut words = Rich::plain("字 & <b> ");
    words.push(&Rich::with("粗", Look { bold: true, ..Look::default() }));
    words.push(&Rich::with("連結", Look { link: Some("https://example.com/?a=1&b=2".into()), ..Look::default() }));
    words.push(&Rich::with("底線", Look { underline: true, italic: true, ..Look::default() }));
    let mut table = Table::new(3, 2);
    for (i, t) in ["項目", "金額", "租金", "62,000", "合計", "71,456"].into_iter().enumerate() {
        *table.cell_mut(i) = Rich::with(t, Look { bold: !(2..4).contains(&i), ..Look::default() });
    }
    table.widths = vec![0.75, 0.25];
    let png = Arc::new(vec![0x89, b'P', b'N', b'G', 1, 2, 3]);
    let blocks = vec![
        Block::para(Role::Title, "合約"),
        Block::para(Role::Heading(1), "第一條　標的"),
        Block::para(Role::Body, words),
        Block::Table(table),
        Block::para(Role::Bullet, "點"),
        Block::Para(Para { depth: 1, role: Role::Bullet, words: "裡面的點".into() }),
        Block::para(Role::Quote, "引用"),
        Block::Picture(Picture { caption: Rich::default(), file: png, share: 0.5, size: (40, 20) }),
        Block::para(Role::Body, "甲方：林秀珍\t乙方：禾木"),
    ];
    let word = Word::new("zh-TW", false).unwrap();
    let made = word.write(Editor::new(blocks.clone()).blocks()).unwrap();
    let read = Word::open(made, |_| Some((40, 20))).unwrap().1;
    for (a, b) in read.iter().zip(&blocks) {
        match (a, b) {
            (Block::Table(a), Block::Table(b)) => {
                assert_eq!((&a.rows, a.head), (&b.rows, b.head));
                assert!((a.widths[0] - 0.75).abs() < 0.01);
            }
            (Block::Picture(a), Block::Picture(b)) => assert!(a.file == b.file && (a.share - b.share).abs() < 0.01),
            _ => assert_eq!(a, b),
        }
    }
    assert_eq!(read.len(), blocks.len());
}

#[test]
fn a_table_keeps_all_but_what_was_changed() {
    let cell = |w: u32, t: &str| {
        format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/><w:shd w:fill=\"EEEEEE\"/></w:tcPr><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>{t}</w:t></w:r></w:p></w:tc>"
        )
    };
    let row = |a: &str, b: &str| format!("<w:tr w:rsidR=\"1\"><w:trPr><w:trHeight w:val=\"400\"/></w:trPr>{}{}</w:tr>", cell(3000, a), cell(1000, b));
    let table = format!(
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"X\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"1000\"/></w:tblGrid>{}{}{}</w:tbl><w:p/>",
        row("a", "1"),
        row("b", "2"),
        row("c", "3")
    );
    let (word, mut blocks) = open(&table);
    let Block::Table(t) = &mut blocks[0] else { panic!() };
    assert_eq!(t.rows.len(), 3);
    // One cell is changed, a row goes and another comes.
    let look = t.rows[0][1].look_at(1);
    t.rows[0][1] = Rich::with("10", look.clone());
    t.rows.remove(1);
    t.rows.push(vec![Rich::with("d", look.clone()), Rich::with("4", look)]);
    let made = written(&word, blocks.clone());
    let want = table.replace(&row("b", "2"), "").replace(">1</w:t>", " xml:space=\"preserve\">10</w:t>");
    assert_eq!(
        made.replace(&row("d", "4").replace("<w:tr w:rsidR=\"1\">", "<w:tr>").replace("<w:t>", "<w:t xml:space=\"preserve\">"), ""),
        want,
        "{made}"
    );
    // A column more in the middle, and the first is made narrower for it.
    let Block::Table(t) = &mut blocks[0] else { panic!() };
    t.widths = vec![0.5, 0.25, 0.25];
    t.rows.iter_mut().for_each(|r| r.insert(1, Rich::plain("x")));
    let made = written(&word, blocks);
    assert!(made.contains("<w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"1000\"/>"), "{made}");
    assert_eq!(made.matches(">x</w:t>").count(), 3);
}

#[test]
fn fields_formulas_and_the_end_of_a_section_stay() {
    let field = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> REF rent </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>第三條</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let math = "<m:oMath><m:r><m:t>a+b</m:t></m:r></m:oMath>";
    let section = "<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"16838\" w:h=\"11906\"/></w:sectPr></w:pPr><w:r><w:t>橫的一節到這裡</w:t></w:r></w:p>";
    let (word, mut blocks) =
        open(&format!("<w:p><w:r><w:t>見</w:t></w:r>{field}<w:r><w:t>與</w:t></w:r>{math}</w:p>{section}<w:p><w:r><w:t>完</w:t></w:r></w:p>"));
    assert_eq!(text(&blocks[0]), "見第三條與a+b");
    edit(&mut blocks, 0, "見", "參見");
    blocks.remove(1);
    let made = written(&word, blocks);
    assert!(made.contains(field) && made.contains(math), "{made}");
    assert!(made.contains("<w:sectPr><w:pgSz w:w=\"16838\"") && !made.contains("橫的一節"), "{made}");
}

#[test]
fn a_tickof_words_own_can_be_ticked() {
    let boxed = "<w:p><w:sdt><w:sdtPr><w14:checkbox><w14:checked w14:val=\"0\"/></w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:t>☐</w:t></w:r></w:sdtContent></w:sdt><w:r><w:t xml:space=\"preserve\"> 買票</w:t></w:r></w:p>";
    let (word, blocks) = open(boxed);
    assert_eq!(blocks, [Block::para(Role::Task(false), "買票")]);
    let made = written(&word, vec![Block::para(Role::Task(true), "買票")]);
    let (tick, _) = boxed.split_once("</w:sdt>").unwrap();
    assert!(made.starts_with(&tick.replace("\"0\"", "\"1\"").replace('☐', "☒")) && made.contains("買票"), "{made}");
}

#[test]
fn a_file_that_is_something_else_is_not_opened() {
    assert!(Word::open(b"not a zip".to_vec(), |_| None).is_err());
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    zip.start_file("a.txt", SimpleFileOptions::default()).unwrap();
    assert!(Word::open(zip.finish().unwrap().into_inner(), |_| None).is_err());
    assert_eq!(raw::inside("<a/>"), "");
}
