//! What is being typed into a cell.

use std::ops::Range;

use gpui::{FontWeight, Window};
use iceoff_calc::{Area, Id};
use iceoff_doc::{Block, Editor, Place, Rich, Role};

use crate::look::Setting;
use crate::set::{Way, Words};

pub struct Typing {
    pub editor: Editor,
    pub id: Id,
    /// Begun by typing over what was there: the arrow keys then go on to the next cell instead of through the words.
    pub fresh: bool,
    /// The caret is in the line over the sheet and not in the cell.
    pub in_line: bool,
    /// Cells picked with the mouse or the arrow keys for the formula, and where they stand in it.
    pub picked: Option<(Range<usize>, u32, Area)>,
    /// Which of the offered names is chosen.
    pub offer: usize,
    /// The offers were turned down.
    pub alone: bool,
}

/// How letters in the cell and in the line above look while they are typed.
pub const EM: f32 = 14.5;

pub fn words(rich: &Rich, em: f32, width: f32, window: &Window) -> Words {
    let setting = Setting { bold: FontWeight::SEMIBOLD, line: (em * 1.45).round(), size: em, weight: FontWeight::NORMAL };
    Words::new(rich, setting, &Way { balance: false, figures: true, fine: false, hang: false, margin: 0., width }, window)
}

impl Typing {
    pub fn new(id: Id, text: &str, fresh: bool) -> Self {
        let mut editor = Editor::new(vec![Block::para(Role::Body, text)]);
        editor.go(editor.end(), false);
        Self { alone: false, editor, fresh, id, in_line: false, offer: 0, picked: None }
    }

    pub fn text(&self) -> &str {
        self.editor.words().text()
    }

    pub fn rich(&self) -> &Rich {
        self.editor.words()
    }

    /// Bytes selected, or where the caret is.
    pub fn range(&self) -> Range<usize> {
        let s = self.editor.selection();
        s.ends().0.at..s.ends().1.at
    }

    pub fn go(&mut self, at: usize, keep: bool) {
        self.editor.go(Place { at, ..Place::default() }, keep);
    }

    pub fn is_formula(&self) -> bool {
        self.text().starts_with(['=', '＝'])
    }

    pub fn replace(&mut self, range: Range<usize>, new: &str) {
        self.editor.select(Place { at: range.start, ..Place::default() }, Place { at: range.end, ..Place::default() });
        self.editor.insert(new);
    }

    /// Whether a place could stand where the caret is: after a sign, a bracket or a comma.
    pub fn wants_place(&self) -> bool {
        if !self.is_formula() || !self.editor.selection().is_caret() || self.editor.making().is_some() {
            return false;
        }
        let before = &self.text()[..self.range().start];
        let quoted = before.matches('"').count() % 2 == 1;
        !quoted && before.trim_end().ends_with(|c: char| "=＝(（,，+＋-－*＊×/／÷^&＆<>:;；".contains(c))
    }

    /// Puts the name of some cells where the caret is, or in place of those picked last.
    pub fn pick(&mut self, sheet: u32, area: Area, name: &str) {
        let range = self.picked.as_ref().map_or_else(|| self.range(), |p| p.0.clone());
        self.replace(range.clone(), name);
        self.picked = Some((range.start..range.start + name.len(), sheet, area));
        self.fresh = true;
    }

    /// The name that is being typed: a function's, or a heading's.
    pub fn half(&self) -> Option<(Range<usize>, &str)> {
        if !self.is_formula() || !self.editor.selection().is_caret() || self.editor.making().is_some() {
            return None;
        }
        let at = self.range().start;
        let before = &self.text()[..at];
        if before.matches('"').count() % 2 == 1 || self.text()[at..].starts_with(|c: char| c.is_alphanumeric()) {
            return None;
        }
        let from = before
            .rfind(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
            .map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
        let word = &before[from..];
        (from > 0 && !word.is_empty() && !word.starts_with(|c: char| c.is_ascii_digit())).then_some((from..at, word))
    }
}
