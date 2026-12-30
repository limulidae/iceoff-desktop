//! How iceoff comes onto a computer, is kept new there, and leaves it again.
//!
//! What a person downloads is iceoff itself. Opened from anywhere else than its place, it offers to put itself there; there is one place for
//! it, so there is never a second copy. A new one is put beside the old one, takes its place, and has to show that it runs before the old one
//! goes. Every step is written into a log, and what fails is taken back.

mod door;
mod log;
mod news;
mod place;

pub use door::{Asked, Door, Turn, is_running, knock};
pub use log::{log, log_file};
pub use news::{File, News, fetch, news};
pub use place::{Home, Manager, Step, Swap, here, home, install, is_older_there, put_new, remove, settle_in, start, sweep};

/// When this iceoff was built, in minutes, if it was built to be given to people. One made at home has none, and is left alone.
pub fn build() -> Option<u64> {
    option_env!("ICEOFF_BUILD").and_then(|b| b.trim().parse().ok())
}

/// What people call it. None as long as nobody gave it a number.
pub fn version() -> Option<&'static str> {
    Some(env!("CARGO_PKG_VERSION")).filter(|v| *v != "0.0.0")
}
