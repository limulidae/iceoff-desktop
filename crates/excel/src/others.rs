//! Tables that are no Excel files of today: plain text with commas in it, Excel files from before 2007, and those of LibreOffice. What is in
//! them comes along. They are never written; what is made of them is a new Excel file.

use std::io::Cursor;
use std::sync::Arc;

use anyhow::{Context, bail};
use calamine::{Data, Reader, Sheets};
use iceoff_calc::{Area, At, Book, COLUMNS, Cell, ROWS, Style, Value, What};

use crate::No;

/// Whether a file with this ending is one of them.
pub fn is_other(ending: &str) -> bool {
    is_text(ending) || ["xls", "xlt", "xlsb", "ods"].iter().any(|e| ending.eq_ignore_ascii_case(e))
}

pub fn is_text(ending: &str) -> bool {
    ["csv", "tsv", "tab"].iter().any(|e| ending.eq_ignore_ascii_case(e))
}

/// Puts what is in such a file into an empty workbook. `taiwan` breaks a tie between two ways of writing Chinese.
pub fn put(book: &mut Book, name: &str, ending: &str, file: &[u8], taiwan: bool) -> anyhow::Result<()> {
    if is_text(ending) { text(book, name, file, taiwan) } else { table(book, file) }
}

/// The letters of a file, whatever they were written with.
pub fn letters(file: &[u8], taiwan: bool) -> String {
    if let Some((with, skip)) = encoding_rs::Encoding::for_bom(file) {
        return with.decode_without_bom_handling(&file[skip..]).0.into_owned();
    }
    if let Ok(t) = std::str::from_utf8(file) {
        return t.to_owned();
    }
    // Two bytes to a letter, with every other one nothing where the letters are plain.
    let some = &file[..file.len().min(4000)];
    let nothing = |from: usize| some.iter().skip(from).step_by(2).filter(|b| **b == 0).count() * 5 > some.len();
    if nothing(1) {
        return encoding_rs::UTF_16LE.decode_without_bom_handling(file).0.into_owned();
    }
    if nothing(0) {
        return encoding_rs::UTF_16BE.decode_without_bom_handling(file).0.into_owned();
    }
    let mut finds = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    finds.feed(file, true);
    let found = finds.guess(taiwan.then_some(b"tw".as_slice()), chardetng::Utf8Detection::Deny);
    // Little text says little. Where it can be what is usual here, it is.
    let (big5, _, odd) = encoding_rs::BIG5.decode(file);
    if taiwan && !odd && file.len() < 4000 {
        return big5.into_owned();
    }
    found.decode(file).0.into_owned()
}

/// What stands between the cells of a line: whatever is there as often in most lines.
fn between(text: &str) -> char {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(30).collect();
    let score = |c: char| {
        let mut quoted = false;
        let count = |l: &str, quoted: &mut bool| {
            l.chars()
                .filter(|x| {
                    *quoted ^= *x == '"';
                    *x == c && !*quoted
                })
                .count()
        };
        let counts: Vec<usize> = lines.iter().map(|l| count(l, &mut quoted)).collect();
        let usual = counts.first().copied().unwrap_or(0);
        if usual == 0 { 0 } else { counts.iter().filter(|n| **n == usual).count() * 100 + usual.min(50) }
    };
    [',', '\t', ';', '|'].into_iter().rev().max_by_key(|c| score(*c)).unwrap_or(',')
}

/// The cells of each line. A cell in quotes may have anything in it, lines too.
fn lines(text: &str, by: char) -> Vec<Vec<String>> {
    let mut made = vec![];
    let (mut line, mut cell) = (vec![], String::new());
    let (mut quoted, mut begun) = (false, false);
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if !begun => (quoted, begun) = (true, true),
            c if quoted => cell.push(c),
            c if c == by => {
                line.push(std::mem::take(&mut cell));
                begun = false;
            }
            '\r' if letters.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                line.push(std::mem::take(&mut cell));
                made.push(std::mem::take(&mut line));
                begun = false;
            }
            c => {
                begun |= !c.is_whitespace();
                cell.push(c);
            }
        }
    }
    if !cell.is_empty() || !line.is_empty() {
        line.push(cell);
        made.push(line);
    }
    while made.last().is_some_and(|l| l.iter().all(|c| c.trim().is_empty())) {
        made.pop();
    }
    made
}

/// Only what is a day beyond doubt is taken for one: `3-4` may be a size, and `MAR1` the name of a gene.
fn is_day(t: &str) -> bool {
    let parts: Vec<&str> = t.trim().split(' ').next().unwrap_or("").split(['/', '-', '.', '年', '月', '日']).filter(|p| !p.is_empty()).collect();
    parts.len() == 3 && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())) && (parts[0].len() == 4 || parts[2].len() == 4)
}

fn text(book: &mut Book, name: &str, file: &[u8], taiwan: bool) -> anyhow::Result<()> {
    let text = letters(file, taiwan);
    // Some say themselves what stands between the cells.
    let (by, text) = match text.strip_prefix("sep=").and_then(|t| Some((t.chars().next()?, t.split_once('\n')?.1))) {
        Some(told) => told,
        None => (between(&text), text.as_str()),
    };
    let all = lines(text, by);
    let year = iceoff_calc::this_year();
    let columns = all.iter().map(Vec::len).max().unwrap_or(0).min(COLUMNS as usize);
    // A column has days in it if nearly everything in it is one.
    let days: Vec<bool> = (0..columns)
        .map(|c| {
            let some = all.iter().skip(1).filter_map(|l| l.get(c)).map(|t| t.trim()).filter(|t| !t.is_empty()).take(500);
            let (n, d) = some.fold((0, 0), |(n, d), t| (n + 1, d + usize::from(is_day(t))));
            d > 0 && d * 10 >= n * 8
        })
        .collect();
    let has_head = all.len() > 1
        && all[0].len() > 1
        && all[0].iter().all(|t| !t.trim().is_empty() && matches!(iceoff_calc::typed(t, year).value, Value::Text(_)));
    let head = book.style(Style { bold: true, ..Style::default() });
    // What is too long for one sheet goes on on another.
    for (k, some) in all.chunks(ROWS as usize).enumerate() {
        let sheet = if k == 0 { book.sheets()[0].id } else { book.add_sheet(&format!("{name} {}", k + 1)) };
        if k == 0 && !name.trim().is_empty() {
            book.rename_sheet(sheet, name);
        }
        for (r, line) in some.iter().enumerate() {
            for (c, t) in line.iter().take(columns).enumerate() {
                if t.trim().is_empty() {
                    continue;
                }
                let id = (sheet, At::new(r as u32, c as u32));
                if k == 0 && r == 0 && has_head {
                    book.set(id, Cell { style: head, value: Value::Text(t.trim().into()), what: What::Plain });
                    continue;
                }
                let read = iceoff_calc::typed(t, year);
                let is_moment = read.format.as_ref().is_some_and(|f| iceoff_calc::Format::read(f).is_moment());
                // What only looks like a formula is what somebody has written, and is not to do anything.
                let (value, format) = match read.value {
                    Value::Number(_) if is_moment && !(days[c] && is_day(t)) => (Value::Text(t.as_str().into()), None),
                    Value::Text(_) => (Value::Text(t.as_str().into()), None),
                    v => (v, read.format),
                };
                let style = format.map_or(0, |f| book.style(Style { format: Some(f.into()), ..Style::default() }));
                book.set(id, Cell { style, value, what: What::Plain });
            }
        }
        if k == 0
            && has_head
            && let Some(s) = book.sheet_mut(sheet)
        {
            s.frozen = (1, 0);
        }
    }
    Ok(())
}

fn table(book: &mut Book, file: &[u8]) -> anyhow::Result<()> {
    let mut from: Sheets<_> = calamine::open_workbook_auto_from_rs(Cursor::new(file)).map_err(|e| {
        let e = e.to_string();
        if e.to_lowercase().contains("password") { anyhow::Error::from(No::Locked) } else { anyhow::anyhow!("{e}") }
    })?;
    let about: Vec<_> = from.sheets_metadata().to_vec();
    if about.is_empty() {
        bail!("a workbook without sheets");
    }
    let mut formulas = vec![];
    let mut first = true;
    for s in about.iter().filter(|s| s.typ == calamine::SheetType::WorkSheet) {
        let Ok(cells) = from.worksheet_range(&s.name) else { continue };
        let sheet = if std::mem::take(&mut first) { book.sheets()[0].id } else { book.add_sheet(&s.name) };
        book.rename_sheet(sheet, &s.name);
        if s.visible != calamine::SheetVisible::Visible
            && let Some(s) = book.sheet_mut(sheet)
        {
            s.hidden = true;
        }
        let (r0, c0) = cells.start().unwrap_or_default();
        for (r, c, v) in cells.used_cells() {
            let at = At::new(r0 + r as u32, c0 + c as u32);
            if at.row >= ROWS || at.column >= COLUMNS {
                continue;
            }
            let day = |v: f64| {
                if v.fract() == 0. {
                    "yyyy/m/d"
                } else if v < 1. {
                    "h:mm"
                } else {
                    "yyyy/m/d h:mm"
                }
            };
            let (value, format) = match v {
                Data::Int(n) => (Value::Number(*n as f64), None),
                Data::Float(n) => (Value::Number(*n), None),
                Data::String(t) => (Value::Text(t.as_str().into()), None),
                Data::Bool(b) => (Value::from(*b), None),
                Data::DateTime(d) => (Value::Number(d.as_f64()), Some(if d.is_duration() { "[h]:mm" } else { day(d.as_f64()) })),
                Data::DateTimeIso(t) | Data::DurationIso(t) => {
                    let read = iceoff_calc::typed(&t.replace('T', " "), iceoff_calc::this_year());
                    match read.value {
                        Value::Number(n) => (Value::Number(n), Some(day(n))),
                        _ => (Value::Text(t.as_str().into()), None),
                    }
                }
                Data::Error(e) => (Value::Text(e.to_string().into()), None),
                Data::Empty => continue,
            };
            let style = format.map_or(0, |f| book.style(Style { format: Some(Arc::from(f)), ..Style::default() }));
            book.set((sheet, at), Cell { style, value, what: What::Plain });
        }
        if let Ok(all) = from.worksheet_formula(&s.name) {
            let (r0, c0) = all.start().unwrap_or_default();
            formulas.extend(
                all.used_cells().filter(|f| !f.2.trim().is_empty()).map(|(r, c, f)| {
                    ((sheet, At::new(r0 + r as u32, c0 + c as u32)), f.trim_start_matches("of:").trim_start_matches('=').to_owned())
                }),
            );
        }
    }
    if first {
        bail!("no sheet could be read");
    }
    // A formula is taken over if it comes to what the file says it does. Otherwise what it came to stays.
    let mut made = vec![];
    for (id, f) in formulas {
        let was = book.cell(id).cloned().unwrap_or_default();
        if let Some(w) = Book::work(&f, true) {
            book.set(id, Cell { what: What::Formula(w.into()), ..was.clone() });
            made.push((id, was));
        }
    }
    book.tie_all();
    book.reckon_all();
    let wrong: Vec<_> = made
        .iter()
        .filter(|(id, was)| match (&was.value, book.see(*id)) {
            (Value::Number(a), Value::Number(b)) => (a - b).abs() > 1e-6 * a.abs().max(1.),
            (Value::Text(_), Value::Fault(_)) => false,
            (Value::Empty, Value::Text(t)) => !t.is_empty(),
            (a, b) => a != b,
        })
        .cloned()
        .collect();
    if !wrong.is_empty() {
        for (id, was) in wrong {
            book.set(id, was);
        }
        book.tie_all();
        book.reckon_all();
    }
    Ok(())
}

/// A sheet as plain text, for programs that take nothing else. It says at its beginning how it is written, or Excel takes Chinese for something else.
pub fn as_text(book: &Book, sheet: u32) -> anyhow::Result<Vec<u8>> {
    let s = book.sheet(sheet).context("no such sheet")?;
    let mut made = "\u{feff}".to_owned();
    let Some(used) = s.used() else { return Ok(made.into_bytes()) };
    let area = Area { from: At::default(), to: used.to };
    for r in area.from.row..=area.to.row {
        for c in area.from.column..=area.to.column {
            if c > 0 {
                made.push(',');
            }
            let id = (sheet, At::new(r, c));
            let v = book.see(id);
            let text = match (v, &book.style_at(id).format) {
                // Days as they are seen, and numbers as they are: another program is to reckon with them.
                (Value::Number(_), Some(f)) if iceoff_calc::Format::read(f).is_moment() => iceoff_calc::Format::read(f).show(v, 11).text,
                (Value::Number(n), _) => iceoff_calc::general(*n, 15),
                (Value::Empty, _) => String::new(),
                (v, _) => v.to_string(),
            };
            if text.contains([',', '"', '\n', '\r']) || text != text.trim() {
                made.push('"');
                made.push_str(&text.replace('"', "\"\""));
                made.push('"');
            } else {
                made.push_str(&text);
            }
        }
        made.push_str("\r\n");
    }
    Ok(made.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(file: &[u8]) -> Book {
        let mut b = Book::new("Sheet1");
        put(&mut b, "訂單", "csv", file, true).unwrap();
        b
    }

    fn row(b: &Book, r: u32) -> Vec<Value> {
        (0..6).map(|c| b.value((b.sheets()[0].id, At::new(r, c)))).collect()
    }

    #[test]
    fn text_with_commas_is_read_as_it_is_meant() {
        let text = "編號,日期,尺寸,金額,備註,公式\r\n0012,2026/3/5,3-4,\"1,200\",\"說\"\"好\"\"\n了\",=1+1\r\n0013,2026-12-31,5-6,-3.5,,MAR1\r\n\r\n";
        let big5 = encoding_rs::BIG5.encode(text).0.into_owned();
        let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for file in [text.as_bytes(), &big5, &utf16, format!("\u{feff}{text}").as_bytes()] {
            let b = read(file);
            assert_eq!(&*b.sheets()[0].name, "訂單");
            let one = row(&b, 1);
            assert_eq!(one[0], Value::Text("0012".into()));
            assert!(matches!(one[1], Value::Number(n) if n > 46000.), "{one:?}");
            assert_eq!(one[2], Value::Text("3-4".into()));
            assert_eq!(one[3], Value::Number(1200.));
            assert_eq!(one[4], Value::Text("說\"好\"\n了".into()));
            assert_eq!(one[5], Value::Text("=1+1".into()));
            assert_eq!(row(&b, 2)[5], Value::Text("MAR1".into()));
            assert_eq!(b.sheets()[0].frozen, (1, 0));
        }
        let b = read(text.as_bytes());
        let again = read(&as_text(&b, b.sheets()[0].id).unwrap());
        for r in 0..3 {
            assert_eq!(row(&b, r), row(&again, r));
        }
        assert_eq!(row(&read(b"a;b;c\n1,5;2;3\n"), 1)[2], Value::Number(3.));
        assert_eq!(row(&read(b"sep=|\na|b\n1|2\n"), 1)[1], Value::Number(2.));
    }
}
