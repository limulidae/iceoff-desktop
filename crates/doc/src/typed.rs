//! What plain typing and plain text say about a paragraph.

use crate::block::{Block, Role};
use crate::rich::Rich;

/// What the signs at the start of a line make of it, and how many bytes they are, their space included.
pub fn role_of(start: &str) -> Option<(Role, usize)> {
    let sign = start.strip_suffix(' ')?;
    let role = match sign {
        "#" => Role::Heading(1),
        "##" => Role::Heading(2),
        "###" => Role::Heading(3),
        "-" | "*" | "•" => Role::Bullet,
        ">" => Role::Quote,
        "[]" | "[ ]" | "- [ ]" => Role::Task(false),
        "1." | "1)" | "1、" => Role::Number,
        _ => return None,
    };
    Some((role, start.len()))
}

/// Text from elsewhere, a paragraph for each of its lines.
pub fn blocks_of(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.trim_end_matches(['\n', '\r']).lines().collect();
    // A block of cells copied from a spreadsheet comes as lines with tabs.
    let columns = lines.first().map_or(0, |l| l.split('\t').count());
    if lines.len() > 1 && columns > 1 && lines.iter().all(|l| l.split('\t').count() == columns) {
        let mut table = crate::Table::new(lines.len(), columns);
        for (row, line) in table.rows.iter_mut().zip(&lines) {
            for (cell, text) in row.iter_mut().zip(line.split('\t')) {
                *cell = Rich::plain(text.trim());
            }
        }
        return vec![Block::Table(table)];
    }
    lines.into_iter().filter(|l| !l.trim().is_empty()).map(|l| Block::para(Role::Body, l.trim_end())).collect()
}
