//! What a document is, and every way of changing it. Nothing here knows of windows, so all of it can be tried without one.

mod block;
mod count;
mod editor;
mod facts;
mod place;
mod rich;
mod sums;
mod typed;
mod wet;

pub use block::{Block, DEEPEST, Para, Picture, Role, Table, is_row_gone, is_sum};
pub use count::{in_chinese, numbered};
pub use editor::{Editor, Line, Reach};
pub use facts::{Loss, loss, unknown};
pub use place::{Extent, Place, Selection};
pub use rich::{COUNTED, Look, Marker, Rich, Run, Trait};
pub use sums::{Echo, Off, Sums, mended};
pub use wet::{soak, wet_in};
