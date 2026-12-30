//! What goes to other programs and comes from them. GPUI carries plain words and pictures; this adds how they look.

use std::sync::Mutex;

use iceoff_doc::Block;

/// Kept for as long as iceoff runs: on Linux, what was copied is there only while its owner is.
static CLIP: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

fn with<R>(what: impl FnOnce(&mut arboard::Clipboard) -> Option<R>) -> Option<R> {
    let mut clip = CLIP.lock().ok()?;
    if clip.is_none() {
        *clip = arboard::Clipboard::new().ok();
    }
    what(clip.as_mut()?)
}

/// Puts blocks there for any program, and says whether it could.
pub fn put(blocks: &[Block], text: &str) -> bool {
    // Under Wayland only the window that has the keyboard may, and that is GPUI's to do.
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()) {
        return false;
    }
    let html = iceoff_web::write(blocks);
    with(|c| c.set().html(html, Some(text.to_owned())).ok()).is_some()
}

/// What another program put there, if it says more than the bare words.
pub fn take() -> Vec<Block> {
    let Some(html) = with(|c| c.get().html().ok()) else { return vec![] };
    iceoff_web::read(&html, &size_of)
}

/// How large a picture is, if the file is one.
pub fn size_of(file: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(file)).with_guessed_format().ok()?.into_dimensions().ok().filter(|s| s.0 > 0 && s.1 > 0)
}
