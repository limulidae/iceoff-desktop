//! What a document is made of, for programs that read it out or take it apart again.

use std::collections::BTreeMap;
use std::num::NonZeroU16;

use krilla::tagging::{Identifier, ListNumbering, Node, TableHeaderScope, Tag, TagGroup, TagTree};

use crate::Part;

/// What a block is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text,
    /// How deep it is, from 1, and what it says.
    Heading(u8, String),
    Quote,
    Item {
        depth: u8,
        numbered: bool,
    },
    Table {
        columns: usize,
        head: bool,
    },
    /// What it shows, in words.
    Picture(Option<String>),
}

/// Which words of which block, and whether it is what stands before them.
type Spot = (usize, usize, bool);

/// The pieces of the pages, by what they belong to.
pub struct Leaves(BTreeMap<Spot, Vec<(Option<usize>, Identifier)>>);

impl Leaves {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub fn add(&mut self, part: Part, id: Identifier) {
        let all = self.0.entry((part.block, part.slot, part.label)).or_default();
        // The rest of a link comes to where it began.
        let to = part.link.and_then(|l| all.iter().rposition(|a| a.0 == Some(l))).map_or(all.len(), |i| i + 1);
        all.insert(to, (part.link, id));
    }

    fn take(&mut self, spot: Spot) -> Vec<Node> {
        let mut made: Vec<Node> = vec![];
        let mut link: Option<(usize, TagGroup)> = None;
        for (of, id) in self.0.remove(&spot).unwrap_or_default() {
            if let Some((l, group)) = &mut link
                && Some(*l) == of
            {
                group.push(id);
                continue;
            }
            made.extend(link.take().map(|l| l.1.into()));
            match of {
                Some(l) => link = Some((l, TagGroup::with_children(Tag::Link, vec![id.into()]))),
                None => made.push(id.into()),
            }
        }
        made.extend(link.map(|l| l.1.into()));
        made
    }

    fn item(&mut self, i: usize) -> TagGroup {
        let mut one = TagGroup::new(Tag::LI);
        let label = self.take((i, 0, true));
        if !label.is_empty() {
            one.push(TagGroup::with_children(Tag::Lbl, label));
        }
        let mut body = TagGroup::new(Tag::LBody);
        for n in self.take((i, 0, false)) {
            body.push(n);
        }
        one.push(body);
        one
    }

    /// A list from a block on, with the lists inside it, and where it ends.
    fn list(&mut self, blocks: &[Kind], from: usize, depth: u8) -> (TagGroup, usize) {
        let numbered = matches!(blocks[from], Kind::Item { numbered: true, .. });
        let mut list = TagGroup::new(Tag::L(if numbered { ListNumbering::Decimal } else { ListNumbering::Disc }));
        let mut i = from;
        while let Some(Kind::Item { depth: d, numbered: n }) = blocks.get(i) {
            if *d < depth || (*d == depth && *n != numbered) {
                break;
            }
            if *d == depth {
                let mut one = self.item(i);
                i += 1;
                if matches!(blocks.get(i), Some(Kind::Item { depth: d, .. }) if *d > depth) {
                    let (inner, end) = self.list(blocks, i, depth + 1);
                    one.push(inner);
                    i = end;
                }
                list.push(one);
            } else {
                // Set in further without anything above it.
                let (inner, end) = self.list(blocks, i, depth + 1);
                list.push(TagGroup::with_children(Tag::LI, vec![inner.into()]));
                i = end;
            }
        }
        (list, i)
    }

    fn table(&mut self, i: usize, columns: usize, head: bool) -> TagGroup {
        let mut rows: BTreeMap<usize, Vec<Node>> = BTreeMap::new();
        let slots: Vec<usize> = self.0.range((i, 0, false)..(i + 1, 0, false)).map(|(s, _)| s.1).collect();
        let last = slots.last().map_or(0, |s| s / columns);
        for slot in 0..(last + 1) * columns {
            let inside = self.take((i, slot, false));
            let row = slot / columns;
            let cell = if head && row == 0 {
                TagGroup::with_children(Tag::TH(TableHeaderScope::Column), inside)
            } else {
                TagGroup::with_children(Tag::TD, inside)
            };
            rows.entry(row).or_default().push(cell.into());
        }
        let (mut top, mut rest) = (TagGroup::new(Tag::THead), TagGroup::new(Tag::TBody));
        for (k, cells) in rows {
            let row = TagGroup::with_children(Tag::TR, cells);
            if head && k == 0 { top.push(row) } else { rest.push(row) }
        }
        let mut table = TagGroup::new(Tag::Table);
        if head {
            table.push(top);
        }
        table.push(rest);
        table
    }

    pub fn tree(mut self, blocks: &[Kind], language: &str) -> TagTree {
        let mut tree = TagTree::new().with_lang(Some(language.to_owned()).filter(|l| !l.is_empty()));
        let mut i = 0;
        while i < blocks.len() {
            let one = match &blocks[i] {
                Kind::Text => TagGroup::with_children(Tag::P, self.take((i, 0, false))),
                Kind::Heading(depth, says) => {
                    let depth = NonZeroU16::new(u16::from(*depth)).unwrap_or(NonZeroU16::MIN);
                    TagGroup::with_children(Tag::Hn(depth, Some(says.clone())), self.take((i, 0, false)))
                }
                Kind::Quote => {
                    let inside = TagGroup::with_children(Tag::P, self.take((i, 0, false)));
                    TagGroup::with_children(Tag::BlockQuote, vec![inside.into()])
                }
                Kind::Item { depth, .. } => {
                    let (list, end) = self.list(blocks, i, *depth);
                    tree.push(list);
                    i = end;
                    continue;
                }
                Kind::Table { columns, head } => self.table(i, (*columns).max(1), *head),
                Kind::Picture(says) => {
                    let mut figure = TagGroup::with_children(Tag::Figure(says.clone()), self.take((i, 0, false)));
                    let caption = self.take((i, 1, false));
                    if !caption.is_empty() {
                        figure.push(TagGroup::with_children(Tag::Caption, caption));
                    }
                    figure
                }
            };
            tree.push(one);
            i += 1;
        }
        // Every piece has its place in the tree, whatever was said of the blocks.
        for spot in self.0.keys().copied().collect::<Vec<_>>() {
            let rest = self.take(spot);
            tree.push(TagGroup::with_children(Tag::P, rest));
        }
        tree
    }
}
