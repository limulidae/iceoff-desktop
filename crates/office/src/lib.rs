//! What the files of Word, Excel and PowerPoint have in common.

pub mod package;
pub mod raw;
pub mod tree;

use roxmltree::Node;

/// What an element says of itself, whatever stands before the colon.
pub fn said<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// The first element of a name right inside another.
pub fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}
