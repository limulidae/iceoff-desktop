//! Keeps a workbook on this computer, by itself: always an Excel file, so that others can open it too.

use std::fs;
use std::path::{Path, PathBuf};

use iceoff_calc::{At, Book, Value};
use iceoff_excel::{Excel, No, others};

use crate::store::{file_name, folder, free, id_of, numbered, put, sum};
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

pub struct Keep {
    excel: Excel,
    /// None until there is something to keep.
    path: Option<PathBuf>,
    /// The file goes by the first words in it. Not so if a person gave it a name, or keeps it somewhere else.
    follows: bool,
    /// What the file was when it was last read or written here.
    seen: u64,
    /// As it was before anything was changed in it, unless it was begun here.
    first: Option<Vec<u8>>,
    before: Option<PathBuf>,
    /// The file of another kind that it was made of.
    from: Option<PathBuf>,
}

/// What a workbook is called: the first words on its first sheet.
pub fn title(book: &Book) -> String {
    let Some(s) = book.sheets().iter().find(|s| !s.hidden && !s.is_other) else { return String::new() };
    let first = s.rows.iter().take(20).flat_map(|(r, row)| row.cells.iter().map(move |c| (At::new(*r, c.0), &c.1.value)));
    let words = first.filter_map(|(_, v)| if let Value::Text(t) = v { Some(t.trim().to_owned()) } else { None });
    words.into_iter().find(|t| !t.is_empty()).unwrap_or_default()
}

fn called(book: &Book) -> String {
    match title(book) {
        t if t.is_empty() => words::untitled_book().to_owned(),
        t => file_name(&t),
    }
}

impl Keep {
    pub fn fresh() -> anyhow::Result<(Self, Book)> {
        let (excel, mut book) = Excel::fresh()?;
        let first = book.sheets()[0].id;
        book.rename_sheet(first, &words::sheet_name(1));
        Ok((Self { before: None, excel, first: None, follows: true, from: None, path: None, seen: 0 }, book))
    }

    pub fn open(path: PathBuf) -> Result<(Self, Book), &'static str> {
        let why = |e: &anyhow::Error| {
            eprintln!("iceoff: this workbook was not opened: {e:#}");
            match e.downcast_ref::<No>() {
                Some(No::Locked) => words::has_password(),
                Some(No::Old) => words::old_excel(),
                None => words::not_ours(),
            }
        };
        if is_made_anew(&path) {
            let made = Self::fresh().and_then(|(keep, mut book)| {
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let ending = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                let name: String = name.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(28).collect();
                others::put(&mut book, &name, &ending, &fs::read(&path)?, words::is_taiwan())?;
                Ok((Self { follows: false, from: Some(path.clone()), ..keep }, book))
            });
            return made.map_err(|e| why(&e));
        }
        let read = fs::read(&path).map_err(anyhow::Error::from).and_then(|file| {
            let seen = sum(&file);
            Ok((Excel::open(file)?, seen))
        });
        match read {
            Ok(((excel, book), seen)) => {
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let name = called(&book);
                let ours = path.parent() == Some(&folder());
                let follows = ours && (stem == name || numbered(&stem) == name);
                let first = (!follows).then(|| excel.file().to_vec());
                Ok((Self { before: None, excel, first, follows, from: None, path: Some(path), seen }, book))
            }
            Err(e) => Err(why(&e)),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The file it was read from, while nothing was written yet.
    pub fn from(&self) -> Option<&Path> {
        self.from.as_deref()
    }

    /// The copy as it was before it was changed here.
    pub fn before(&self) -> Option<&Path> {
        self.before.as_deref()
    }

    pub fn write(&mut self, book: &Book) -> anyhow::Result<()> {
        let is_empty = || book.sheets().iter().all(|s| s.used().is_none());
        let new = match (&self.path, is_empty()) {
            (None, true) => return Ok(()),
            _ => self.excel.save(book)?,
        };
        let name = called(book);
        let path = match &self.path {
            Some(p) if !self.follows || p.file_stem().is_some_and(|s| s == name.as_str() || numbered(&s.to_string_lossy()) == name) => p.clone(),
            Some(p) => {
                let new = free(&folder(), &name, EXCEL, |_| false);
                fs::rename(p, &new)?;
                self.path = Some(new.clone());
                new
            }
            None => match &self.from {
                Some(from) => {
                    let stem = from.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    free(&from.parent().map_or_else(folder, Path::to_owned), &stem, EXCEL, |_| false)
                }
                None => free(&folder(), &name, EXCEL, |_| false),
            },
        };
        let there = fs::read(&path);
        if there.as_ref().is_ok_and(|t| *t == new) {
            return Ok(());
        }
        // Should somebody else have changed it meanwhile, both stay.
        let path = match (there, path.parent(), path.file_stem()) {
            (Ok(t), Some(folder), Some(name)) if sum(&t) != self.seen => {
                let ending = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                free(folder, &name.to_string_lossy(), &ending, |_| false)
            }
            _ => path,
        };
        if let (Some(first), None) = (&self.first, &self.before) {
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let folder = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("iceoff").join("before").join(id_of(Some(&path)));
            fs::create_dir_all(&folder)?;
            let ending = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let copy = folder.join(format!("{}.{ending}", words::before(&name)));
            fs::write(&copy, first)?;
            self.before = Some(copy);
        }
        if let Some(folder) = path.parent().filter(|p| *p != Path::new("")) {
            fs::create_dir_all(folder)?;
        }
        put(&path, &new)?;
        self.seen = sum(&new);
        self.path = Some(path);
        Ok(())
    }

    /// Where the file cannot be written, because Excel has it open for one, it goes on under another name beside it.
    pub fn aside(&mut self, book: &Book) -> anyhow::Result<()> {
        let new = self.excel.save(book)?;
        let path = self.path.clone().or_else(|| self.from.clone());
        let path = path.unwrap_or_else(|| folder().join(called(book)).with_extension(EXCEL));
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let beside = path.parent().map_or_else(folder, Path::to_owned);
        let to = [beside, folder()].into_iter().map(|f| free(&f, &name, EXCEL, |_| false)).find(|to| put(to, &new).is_ok());
        self.path = Some(to.ok_or_else(|| anyhow::anyhow!("nowhere to put it"))?);
        self.seen = sum(&new);
        Ok(())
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
        let (mut keep, mut book) = Keep::fresh().unwrap();
        keep.write(&book).unwrap();
        assert!(keep.path().is_none(), "nothing is no file");
        let id = |r, c| (book.sheets()[0].id, At::new(r, c));
        let (a, b, c) = (id(0, 0), id(1, 0), id(2, 0));
        book.type_in(a, "收入");
        book.type_in(b, "1200");
        book.type_in(c, "=A2*2");
        fs::write(&path, keep.excel.save(&book).unwrap()).unwrap();
        let (mut keep, mut book) = Keep::open(path.clone()).unwrap();
        let first = fs::read(&path).unwrap();
        keep.write(&book).unwrap();
        assert!(fs::read(&path).unwrap() == first && keep.before().is_none(), "nothing changed, so nothing is written");
        let id = book.sheets()[0].id;
        book.type_in((id, At::new(1, 0)), "1500");
        keep.write(&book).unwrap();
        assert_eq!(fs::read(keep.before().unwrap()).unwrap(), first);
        let (_, again) = Keep::open(path.clone()).unwrap();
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
        let (mut keep, mut book) = Keep::open(text.clone()).unwrap();
        assert!(keep.path().is_none());
        let id = book.sheets()[0].id;
        book.type_in((id, At::new(2, 0)), "陳");
        keep.write(&book).unwrap();
        assert_eq!(keep.path().unwrap(), folder.join("名單.xlsx"));
        assert_eq!(fs::read_to_string(&text).unwrap(), "姓名,電話\n林,0912\n");
    }
}
