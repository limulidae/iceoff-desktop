//! What a document is made of.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::rich::Rich;

/// What a paragraph is in the document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Title,
    /// 1 to 3.
    Heading(u8),
    #[default]
    Body,
    Quote,
    Bullet,
    Number,
    /// Something to do, and whether it is done.
    Task(bool),
}

impl Role {
    pub fn is_list(self) -> bool {
        matches!(self, Role::Bullet | Role::Number | Role::Task(_))
    }

    pub fn is_heading(self) -> bool {
        matches!(self, Role::Title | Role::Heading(_))
    }
}

pub const DEEPEST: u8 = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Para {
    pub role: Role,
    /// How far a point of a list is set in.
    #[serde(default)]
    pub depth: u8,
    pub words: Rich,
}

/// Rows of cells, each cell a few words. Every row has as many cells as there are columns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// The share of the table's width each column has; together they make 1.
    pub widths: Vec<f32>,
    pub rows: Vec<Vec<Rich>>,
    /// The first row names the columns.
    pub head: bool,
}

impl Table {
    pub fn new(rows: usize, columns: usize) -> Self {
        Self { head: true, rows: vec![vec![Rich::default(); columns]; rows], widths: vec![1. / columns as f32; columns] }
    }

    pub fn columns(&self) -> usize {
        self.widths.len()
    }

    pub fn cells(&self) -> usize {
        self.rows.len() * self.columns()
    }

    pub fn cell(&self, i: usize) -> &Rich {
        &self.rows[i / self.columns()][i % self.columns()]
    }

    pub fn cell_mut(&mut self, i: usize) -> &mut Rich {
        let columns = self.columns();
        &mut self.rows[i / columns][i % columns]
    }

    /// Whether a column is one of figures, which are read best with their ends in line. A word among them does not change that.
    pub fn is_figures(&self, column: usize) -> bool {
        let body = &self.rows[usize::from(self.head).min(self.rows.len())..];
        let (mut figures, mut all) = (0, 0);
        for row in body {
            let text = row[column].text().trim();
            all += usize::from(!text.is_empty());
            figures +=
                usize::from(text.chars().any(|c| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_digit() || " .,%+-−–()$€£¥NT/:".contains(c)));
        }
        figures * 3 > all * 2
    }
}

/// Whether a row says in its first cell that it adds up the others.
pub fn is_sum(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    let short = name.chars().count() <= 14;
    short
        && ["合計", "總計", "小計", "總額", "共計", "合计", "总计", "小计", "total", "sum", "subtotal", "grand total"]
            .iter()
            .any(|s| name.starts_with(s))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// The file as it came.
    #[serde(with = "file")]
    pub file: Arc<Vec<u8>>,
    /// In its own points.
    pub size: (u32, u32),
    /// How much of the line's width it takes.
    pub share: f32,
    pub caption: Rich,
}

/// A picture's file inside a document's.
mod file {
    use std::sync::Arc;

    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(file: &Arc<Vec<u8>>, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&BASE64_STANDARD.encode(&**file))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let text = String::deserialize(from)?;
        BASE64_STANDARD.decode(text).map(Arc::new).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Para(Para),
    Picture(Picture),
    Table(Table),
}

/// Whether a row of a table was taken out as a whole.
pub fn is_row_gone(row: &[Rich]) -> bool {
    row.iter().any(Rich::is_gone) && row.iter().all(|c| c.is_empty() || c.is_gone())
}

impl Default for Block {
    fn default() -> Self {
        Block::Para(Para::default())
    }
}

impl Block {
    pub fn para(role: Role, words: impl Into<Rich>) -> Self {
        Block::Para(Para { depth: 0, role, words: words.into() })
    }

    /// How many places for words there are in it: a paragraph is one, a picture has its caption, a table its cells.
    pub fn slots(&self) -> usize {
        match self {
            Block::Table(t) => t.cells(),
            Block::Para(_) | Block::Picture(_) => 1,
        }
    }

    pub fn words(&self, slot: usize) -> &Rich {
        match self {
            Block::Para(p) => &p.words,
            Block::Picture(p) => &p.caption,
            Block::Table(t) => t.cell(slot),
        }
    }

    pub fn words_mut(&mut self, slot: usize) -> &mut Rich {
        match self {
            Block::Para(p) => &mut p.words,
            Block::Picture(p) => &mut p.caption,
            Block::Table(t) => t.cell_mut(slot),
        }
    }

    /// What was read from a file, made whole: whatever does not hold together in it is dropped rather than trusted.
    pub fn mended(self) -> Option<Self> {
        Some(match self {
            Block::Para(p) => Block::Para(Para {
                depth: p.depth.min(DEEPEST),
                role: if let Role::Heading(n) = p.role { Role::Heading(n.clamp(1, 3)) } else { p.role },
                words: p.words.mended(),
            }),
            Block::Picture(p) => {
                Block::Picture(Picture { caption: p.caption.mended(), share: if p.share.is_finite() { p.share.clamp(0.1, 1.) } else { 1. }, ..p })
            }
            Block::Table(t) => {
                let columns = t.rows.iter().map(Vec::len).max().unwrap_or(0);
                if columns == 0 {
                    return None;
                }
                let whole = t.widths.len() == columns && t.widths.iter().all(|w| w.is_finite() && *w > 0.);
                let sum: f32 = t.widths.iter().sum();
                let widths = if whole { t.widths.iter().map(|w| w / sum).collect() } else { vec![1. / columns as f32; columns] };
                let rows = t
                    .rows
                    .into_iter()
                    .map(|r| {
                        let mut r: Vec<Rich> = r.into_iter().map(Rich::mended).collect();
                        r.resize(columns, Rich::default());
                        r
                    })
                    .collect();
                Block::Table(Table { head: t.head, rows, widths })
            }
        })
    }

    /// Whether there is nothing in it at all.
    pub fn is_empty(&self) -> bool {
        self.as_para().is_some_and(|p| p.words.is_empty())
    }

    /// Whether it was taken out as a whole.
    pub fn is_gone(&self) -> bool {
        match self {
            Block::Para(p) => p.words.is_gone(),
            Block::Picture(_) => false,
            Block::Table(t) => t.rows.iter().all(|r| is_row_gone(r)),
        }
    }

    /// It as it is once the ink is dry, if there is anything of it then.
    pub fn settled(&self) -> Option<Self> {
        self.after(Rich::settled)
    }

    /// It as it was before anyone else wrote in it, if it was there.
    pub fn original(&self) -> Option<Self> {
        self.after(Rich::original)
    }

    fn after(&self, of: impl Fn(&Rich) -> Rich) -> Option<Self> {
        // What was empty already stays; what only now is goes.
        let left = |was: &[Rich], is: &[Rich]| was.iter().all(Rich::is_empty) || is.iter().any(|c| !c.is_empty());
        match self {
            Block::Para(p) => {
                let words = of(&p.words);
                left(std::slice::from_ref(&p.words), std::slice::from_ref(&words)).then(|| Block::Para(Para { words, ..p.clone() }))
            }
            Block::Picture(p) => Some(Block::Picture(Picture { caption: of(&p.caption), ..p.clone() })),
            Block::Table(t) => {
                let rows = t.rows.iter().map(|r| (r, r.iter().map(&of).collect::<Vec<_>>())).filter(|(was, is)| left(was, is));
                let rows: Vec<_> = rows.map(|r| r.1).collect();
                (!rows.is_empty()).then(|| Block::Table(Table { rows, ..t.clone() }))
            }
        }
    }

    pub fn as_para(&self) -> Option<&Para> {
        match self {
            Block::Para(p) => Some(p),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Block::Table(t) => Some(t),
            _ => None,
        }
    }
}
