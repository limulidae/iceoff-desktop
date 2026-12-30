//! The AI writes in the document itself. This is the way there and back: what a person wants of a passage goes out as plain text, and what
//! comes back is blocks again. The AI is the one the person already has, reached through AnyOwl on their own computer.

mod owl;
mod plain;
mod wish;

pub use owl::{Event, Owl, Trouble, Why, get_it};
pub use plain::{blocks, text};
pub use wish::{Answer, Passage, answer, question};
