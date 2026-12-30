//! Finding words in the document.

use std::ops::Range;
use std::sync::Arc;

use iceoff_doc::{Block, Place};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub block: usize,
    pub slot: usize,
    pub range: Range<usize>,
}

impl Hit {
    pub fn ends(&self) -> (Place, Place) {
        (Place::new(self.block, self.slot, self.range.start), Place::new(self.block, self.slot, self.range.end))
    }
}

/// Everywhere a text stands in the document. Capital letters and small ones are the same, and so are the wide and narrow
/// forms of a letter that Chinese input methods mix.
pub fn find(blocks: &[Arc<Block>], wanted: &str) -> Vec<Hit> {
    let wanted: Vec<char> = wanted.chars().map(plain).collect();
    let mut hits = vec![];
    if wanted.is_empty() {
        return hits;
    }
    for (block, b) in blocks.iter().enumerate() {
        for slot in 0..b.slots() {
            let text = b.words(slot).text();
            let letters: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, plain(c))).collect();
            let mut i = 0;
            while i + wanted.len() <= letters.len() {
                if letters[i..i + wanted.len()].iter().zip(&wanted).all(|(a, b)| a.1 == *b) {
                    let end = letters.get(i + wanted.len()).map_or(text.len(), |l| l.0);
                    hits.push(Hit { block, range: letters[i].0..end, slot });
                    i += wanted.len();
                } else {
                    i += 1;
                }
            }
        }
    }
    hits
}

fn plain(c: char) -> char {
    let c = match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' | '\u{a0}' => ' ',
        '’' | '‘' => '\'',
        '“' | '”' => '"',
        c => c,
    };
    c.to_lowercase().next().unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceoff_doc::Role;

    #[test]
    fn finds_what_a_person_means() {
        let blocks: Vec<Arc<Block>> = ["Ice, ice and ＩＣＥ", "冰，冰塊"].iter().map(|t| Arc::new(Block::para(Role::Body, *t))).collect();
        assert_eq!(find(&blocks, "ice").len(), 3);
        assert_eq!(find(&blocks, "冰").iter().map(|h| h.range.clone()).collect::<Vec<_>>(), [0..3, 6..9]);
        assert_eq!(find(&blocks, "冰塊")[0].ends().1, Place::new(1, 0, 12));
        assert!(find(&blocks, "").is_empty());
    }
}
