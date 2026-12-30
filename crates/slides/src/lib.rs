//! What a presentation is: pages, what lies on them, and every way of changing it. It knows of no window and no file.

mod colour;
mod deck;
mod form;
mod paint;
mod pen;
mod table;
mod words;

pub use colour::{Base, Colour, Ink, Mod, Palette, Slot};
pub use deck::*;
pub use form::{Drawn, Form, Own, OwnPath, OwnStep, Part, Shade};
pub use paint::{Blend, Dash, End, Fill, How, Laid, Line, Shadow, Tile, Tip};
pub use pen::{Affine, Pen, Step, bounds, dashed, far, flat, inside};
pub use table::{Cell, Flags, Row, Table, TableLook, Zone};
pub use words::*;
