//! Between iceoff and other programs, words travel as HTML. `read` makes a document of what Word, Google Docs, Excel, Notion or a web page
//! put there: what each paragraph is, and what a person did to its letters. Fonts, sizes and colours stay behind, so that everything pasted
//! looks as if it had been written here. `write` does the way back.

mod read;
mod write;

pub use read::read;
pub use write::write;
