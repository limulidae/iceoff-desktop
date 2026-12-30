//! Keeps a presentation on this computer: always a PowerPoint file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iceoff_power::{Names, Power};
use iceoff_slides::{Body, Deck, Para, Spot, What};

use crate::keep::Kind;
use crate::store::file_name;
use crate::words;

pub type Keep = crate::keep::Keep<Power>;

pub fn is_deck(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn is_old(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["ppt", "pps", "pot"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

impl Kind for Power {
    type What = Deck;
    const ENDING: &'static str = "pptx";

    fn save(&self, deck: &Deck) -> anyhow::Result<Vec<u8>> {
        Self::save(self, deck)
    }

    fn is_empty(deck: &Deck) -> bool {
        deck.pages.len() < 2 && deck.pages.iter().all(|p| p.things.iter().all(|t| t.is_waiting()))
    }

    fn called(deck: &Deck) -> String {
        match title(deck) {
            t if t.is_empty() => words::untitled_deck().to_owned(),
            t => file_name(&t),
        }
    }
}

/// What a presentation is called: the title of its first page that has one.
pub fn title(deck: &Deck) -> String {
    deck.pages.iter().take(3).find_map(|p| p.title()).unwrap_or_default()
}

pub fn fresh() -> anyhow::Result<(Keep, Deck)> {
    let names = Names { blank: words::blank(), subtitle: words::subtitle(), title: words::chart_title(), words: words::content() };
    let (han, language) = if words::is_taiwan() {
        ("Microsoft JhengHei", "zh-TW")
    } else if words::is_chinese() {
        ("Microsoft YaHei", "zh-CN")
    } else {
        ("Microsoft JhengHei", "en-US")
    };
    let (power, mut deck) = Power::fresh(han, language, &names)?;
    let mut page = iceoff_slides::Page { come: iceoff_slides::Come::Fade, id: 256, ..iceoff_slides::Page::default() };
    for (i, t) in deck.layouts[0].places.iter().filter(|t| !t.holder.is_some_and(|h| h.role.is_foot())).enumerate() {
        let mut t = iceoff_slides::Thing { follows: true, id: i as u32 + 2, origin: None, ..t.clone() };
        if let What::Shape(s) = &mut t.what {
            s.plain = true;
            if let Some(b) = &mut s.body {
                *b = Body::new(vec![Para::default()], b.room.clone(), b.base.clone());
                debug_assert!(b.is_in(Spot::default()));
            }
        }
        page.things.push(Arc::new(t));
    }
    deck.pages.push(Arc::new(page));
    Ok((Keep::fresh(power), deck))
}

pub fn open(path: PathBuf) -> Result<(Keep, Deck), &'static str> {
    if is_old(&path) {
        return Err(words::old_power());
    }
    let read = fs::read(&path).map_err(anyhow::Error::from).and_then(|file| {
        // A file with a password is another kind of file inside.
        if file.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
            return Ok(None);
        }
        let (power, mut deck) = Power::open(file)?;
        super::drawn::recall(&mut deck);
        let file = power.file().to_vec();
        Ok(Some((Keep::opened(power, &file, &deck, path), deck)))
    });
    match read {
        Ok(Some(made)) => Ok(made),
        Ok(None) => Err(words::has_password()),
        Err(e) => {
            eprintln!("iceoff: this presentation was not opened: {e:#}");
            Err(words::not_ours())
        }
    }
}
