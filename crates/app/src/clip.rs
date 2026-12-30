//! What goes to other programs and comes from them. GPUI carries plain words and pictures; this adds how they look.

use std::io::Cursor;

use image::ImageDecoder;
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
/// A chart that was copied, for windows of another kind. What the computer has of it are its numbers as words.
pub struct ChartClip {
    pub graph: iceoff_calc::Graph,
    pub text: String,
}

impl gpui::Global for ChartClip {}

/// The chart that was copied last, if it is still what the computer has.
pub fn chart(text: &str, cx: &gpui::App) -> Option<iceoff_calc::Graph> {
    cx.try_global::<ChartClip>().filter(|c| !c.text.is_empty() && c.text == text).map(|c| c.graph.clone())
}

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
    use image::metadata::Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
    if iceoff_meta::is_drawing(file) {
        // As many points as a screen has for it.
        return iceoff_meta::size_of(file).map(|s| ((s.0 / 0.75).ceil() as u32, (s.1 / 0.75).ceil() as u32)).filter(|s| s.0 > 0 && s.1 > 0);
    }
    let mut picture = image::ImageReader::new(Cursor::new(file)).with_guessed_format().ok()?.into_decoder().ok()?;
    let (w, h) = picture.dimensions();
    let lies = matches!(picture.orientation(), Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH));
    Some(if lies { (h, w) } else { (w, h) }).filter(|s| s.0 > 0 && s.1 > 0)
}

/// Whether a picture's file has it the way it is to be seen.
pub fn is_upright(file: &[u8]) -> bool {
    let picture = image::ImageReader::new(Cursor::new(file)).with_guessed_format().ok().and_then(|r| r.into_decoder().ok());
    picture.is_none_or(|mut p| matches!(p.orientation(), Ok(image::metadata::Orientation::NoTransforms)))
}

/// A picture's points, the way up it was taken: phones keep it lying and say so beside it.
pub fn points_of(file: &[u8]) -> Option<image::RgbaImage> {
    if iceoff_meta::is_drawing(file) {
        // Twice as many as it is large, for screens that show two where others show one.
        let (w, h) = size_of(file)?;
        let k = (2400. / w.max(h) as f32).min(2.);
        return crate::vector::points(file, (w as f32 * k) as u32, (h as f32 * k) as u32);
    }
    let mut picture = image::ImageReader::new(Cursor::new(file)).with_guessed_format().ok()?.into_decoder().ok()?;
    let way = picture.orientation().ok();
    let mut points = image::DynamicImage::from_decoder(picture).ok()?;
    if let Some(way) = way {
        points.apply_orientation(way);
    }
    Some(points.into_rgba8())
}

/// A picture as Office can show it, the way it is to be seen, and how large it is.
pub fn for_office(file: &[u8]) -> Option<(Vec<u8>, (u32, u32))> {
    use image::ImageFormat::{Gif, Jpeg, Png};
    let size = size_of(file)?;
    if matches!(image::guess_format(file), Ok(Gif | Jpeg | Png)) && is_upright(file) {
        return Some((file.to_vec(), size));
    }
    let mut made = Cursor::new(vec![]);
    points_of(file)?.write_to(&mut made, Png).ok()?;
    Some((made.into_inner(), size))
}
