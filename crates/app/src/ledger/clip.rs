//! Cells on their way to other programs, and tables on their way from them.

use iceoff_calc::Area;
use iceoff_doc::{Block, Rich, Table, Trait};

use super::cells::Cells;

pub struct One {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

/// Cells as a table that documents and other programs understand.
pub fn blocks(c: &Cells, a: Area) -> Vec<Block> {
    // Of a very large piece only the words go along.
    if u64::from(a.rows()) * u64::from(a.columns()) > 20_000 {
        return vec![];
    }
    let mut t = Table::new(a.rows() as usize, a.columns() as usize);
    for at in a.cells() {
        let id = (c.sheet, at);
        let style = c.book.style_at(id);
        let mut words = Rich::plain(&c.shown(id, 17));
        words.change(0..words.len(), |l| {
            for (on, how) in [(style.bold, Trait::Bold), (style.italic, Trait::Italic), (style.strike, Trait::Strike)] {
                l.set(how, on);
            }
        });
        let (r, k) = ((at.row - a.from.row) as usize, (at.column - a.from.column) as usize);
        t.rows[r][k] = words;
    }
    vec![Block::Table(t)]
}

/// The cells of a table from elsewhere, if there is nothing else.
pub fn cells(blocks: &[Block]) -> Option<Vec<Vec<One>>> {
    let [Block::Table(t)] = blocks else { return None };
    let of = |w: &Rich| {
        let looks: Vec<_> = w.runs_in(0..w.len()).map(|r| r.1).collect();
        One {
            bold: !looks.is_empty() && looks.iter().all(|l| l.bold),
            italic: !looks.is_empty() && looks.iter().all(|l| l.italic),
            text: w.text().to_owned(),
        }
    };
    Some(t.rows.iter().map(|r| r.iter().map(of).collect()).collect())
}

/// Rows of words with tabs between them, as every program for tables writes them.
pub fn from_text(text: &str) -> Vec<Vec<One>> {
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let text = text.replace("\r\n", "\n");
    let mut all = text.chars().peekable();
    while let Some(c) = all.next() {
        let Some(row) = rows.last_mut() else { break };
        let starts = row.last().is_none_or(String::is_empty);
        match c {
            '"' if quoted && all.peek() == Some(&'"') => {
                all.next();
                row.last_mut().into_iter().for_each(|l| l.push('"'));
            }
            '"' if quoted => quoted = false,
            '"' if starts && text.contains('\t') => quoted = true,
            '\t' if !quoted => row.push(String::new()),
            '\n' | '\r' if !quoted => rows.push(vec![String::new()]),
            c => row.last_mut().into_iter().for_each(|l| l.push(c)),
        }
    }
    if rows.last().is_some_and(|r| r.len() == 1 && r[0].is_empty()) {
        rows.pop();
    }
    rows.into_iter().map(|r| r.into_iter().map(|text| One { bold: false, italic: false, text }).collect()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn rows_of_words_are_read() {
        let read = |t| super::from_text(t).into_iter().map(|r| r.into_iter().map(|o| o.text).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(read("a\tb\r\n\"c\n\"\"d\"\"\"\t\n"), [["a", "b"], ["c\n\"d\"", ""]]);
        assert_eq!(read("one"), [["one"]]);
    }
}
