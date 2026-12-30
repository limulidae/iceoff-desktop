//! Keeps a workbook on this computer, by itself: always an Excel file, so that others can open it too.

use std::fs;
use std::path::{Path, PathBuf};

use iceoff_calc::{At, Book, Value};
use iceoff_excel::{Excel, No, others};

use crate::keep::Kind;
use crate::store::file_name;
use crate::words;

pub const EXCEL: &str = "xlsx";

pub fn is_excel(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["xlsx", "xlsm", "xltx", "xltm"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn is_book(path: &Path) -> bool {
    is_excel(path) || is_made_anew(path)
}

/// Cells with commas between them, and nothing else.
pub fn is_text(path: &Path) -> bool {
    path.extension().is_some_and(|e| others::is_text(&e.to_string_lossy()))
}

/// Read here, and never written: a new Excel file is made of it once something is changed.
pub fn is_made_anew(path: &Path) -> bool {
    path.extension().is_some_and(|e| others::is_other(&e.to_string_lossy()))
}

pub type Keep = crate::keep::Keep<Excel>;

impl Kind for Excel {
    type What = Book;
    const ENDING: &'static str = EXCEL;

    fn save(&self, book: &Book) -> anyhow::Result<Vec<u8>> {
        Self::save(self, book)
    }

    fn is_empty(book: &Book) -> bool {
        book.sheets().iter().all(|s| s.used().is_none())
    }

    fn called(book: &Book) -> String {
        match title(book) {
            t if t.is_empty() => words::untitled_book().to_owned(),
            t => file_name(&t),
        }
    }
}

/// What a workbook says, as words: every sheet with its rows, each cell as it is seen.
pub fn words_of(book: &Book) -> String {
    let mut made = String::new();
    for s in book.sheets().iter().filter(|s| !s.hidden && !s.is_other) {
        made.push_str(&format!("## {}\n", s.name));
        for (r, row) in &s.rows {
            let of = |c: u32| {
                let id = (s.id, At::new(*r, c));
                let format = book.style_at(id).format.as_ref().map_or_else(iceoff_calc::Format::default, |f| iceoff_calc::Format::read(f));
                format.show(book.see(id), 24).text
            };
            let cells: Vec<String> = row.cells.iter().map(|c| of(c.0)).collect();
            if cells.iter().any(|c| !c.is_empty()) {
                made.push_str(&cells.join(" | "));
                made.push('\n');
            }
        }
    }
    made
}

/// What a workbook is called: the first words on its first sheet.
pub fn title(book: &Book) -> String {
    let Some(s) = book.sheets().iter().find(|s| !s.hidden && !s.is_other) else { return String::new() };
    let first = s.rows.iter().take(20).flat_map(|(r, row)| row.cells.iter().map(move |c| (At::new(*r, c.0), &c.1.value)));
    let words = first.filter_map(|(_, v)| if let Value::Text(t) = v { Some(t.trim().to_owned()) } else { None });
    words.into_iter().find(|t| !t.is_empty()).unwrap_or_default()
}

pub fn fresh() -> anyhow::Result<(Keep, Book)> {
    let (excel, mut book) = Excel::fresh()?;
    let first = book.sheets()[0].id;
    book.rename_sheet(first, &words::sheet_name(1));
    Ok((Keep::fresh(excel), book))
}

pub fn open(path: PathBuf) -> Result<(Keep, Book), &'static str> {
    let why = |e: &anyhow::Error| {
        eprintln!("iceoff: this workbook was not opened: {e:#}");
        match e.downcast_ref::<No>() {
            Some(No::Locked) => words::has_password(),
            Some(No::Old) => words::old_excel(),
            None => words::not_ours(),
        }
    };
    if is_made_anew(&path) {
        let made = fresh().and_then(|(keep, mut book)| {
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ending = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let name: String = name.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(28).collect();
            others::put(&mut book, &name, &ending, &fs::read(&path)?, words::is_taiwan())?;
            Ok((Keep::made_of(keep.kind, path.clone()), book))
        });
        return made.map_err(|e| why(&e));
    }
    let read = fs::read(&path).map_err(anyhow::Error::from).and_then(Excel::open);
    match read {
        Ok((excel, book)) => {
            let file = excel.file().to_vec();
            Ok((Keep::opened(excel, &file, &book, path), book))
        }
        Err(e) => Err(why(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workbook_is_kept_as_an_excel_file() {
        let folder = std::env::temp_dir().join(format!("iceoff-keep-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("帳.xlsx");
        let (mut keep, mut book) = fresh().unwrap();
        keep.write(&book).unwrap();
        assert!(keep.path().is_none(), "nothing is no file");
        let id = |r, c| (book.sheets()[0].id, At::new(r, c));
        let (a, b, c) = (id(0, 0), id(1, 0), id(2, 0));
        book.type_in(a, "收入");
        book.type_in(b, "1200");
        book.type_in(c, "=A2*2");
        fs::write(&path, keep.kind.save(&book).unwrap()).unwrap();
        let (mut keep, mut book) = open(path.clone()).unwrap();
        let first = fs::read(&path).unwrap();
        keep.write(&book).unwrap();
        assert!(fs::read(&path).unwrap() == first && keep.before().is_none(), "nothing changed, so nothing is written");
        let id = book.sheets()[0].id;
        book.type_in((id, At::new(1, 0)), "1500");
        keep.write(&book).unwrap();
        assert_eq!(fs::read(keep.before().unwrap()).unwrap(), first);
        let (_, again) = open(path.clone()).unwrap();
        assert_eq!(*again.see((again.sheets()[0].id, At::new(2, 0))), Value::Number(3000.));
        // Somebody else writes in it too: theirs stays as well.
        fs::write(&path, &first).unwrap();
        book.type_in((id, At::new(1, 0)), "9");
        keep.write(&book).unwrap();
        assert_eq!((fs::read(&path).unwrap() == first, keep.path().unwrap().file_name().unwrap().to_owned()), (true, "帳 2.xlsx".into()));
        assert_eq!(title(&book), "收入");
        // Plain text stays as it is, and what becomes of it is a workbook beside it.
        let text = folder.join("名單.csv");
        fs::write(&text, "姓名,電話\n林,0912\n").unwrap();
        let (mut keep, mut book) = open(text.clone()).unwrap();
        assert!(keep.path().is_none());
        let id = book.sheets()[0].id;
        book.type_in((id, At::new(2, 0)), "陳");
        keep.write(&book).unwrap();
        assert_eq!(keep.path().unwrap(), folder.join("名單.xlsx"));
        assert_eq!(fs::read_to_string(&text).unwrap(), "姓名,電話\n林,0912\n");
    }
}
