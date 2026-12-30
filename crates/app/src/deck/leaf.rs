//! Pages of a presentation on paper: each a page of a PDF.

use std::sync::Arc;

use gpui::Window;
use iceoff_pdf as pdf;
use iceoff_slides::{Affine, Deck, Page};

use super::paint::{Brush, Easel};
use super::text;
use crate::leaves::{Draft, Leaves, Making, language};
use crate::look::Light;

/// What a page is painted with.
pub fn brush<'a>(easel: &'a Easel, deck: &Deck, page: &Arc<Page>, nth: usize, dense: f32) -> Brush<'a> {
    let layout = deck.layout(page);
    let ground = text::Page {
        fine: layout.theme.name.starts_with("iceoff"),
        number: (deck.first as usize + nth).to_string(),
        palette: deck.palette(page),
        theme: layout.theme.clone(),
    };
    Brush { bare: false, dense, easel, ground, light: Light::paper(), only: None, root: page.clone(), without: None, works: false }
}

/// Some pages, each on a page of its own.
pub fn draft(deck: &Deck, which: &[usize], title: String, window: &Window) -> Draft {
    let words: Vec<String> = deck.pages.iter().flat_map(|p| p.things.iter().filter_map(|t| t.body().map(iceoff_slides::Body::text))).collect();
    let made = pdf::Pages {
        id: title.clone(),
        language: language(words.iter().map(String::as_str)),
        pages: vec![pdf::Page::default(); which.len()],
        size: deck.size,
        step: 1.,
        title,
        ..pdf::Pages::default()
    };
    let mut all = Making::default();
    all.made = made;
    let easel = Easel::default();
    easel.pots.borrow_mut().at_once = true;
    // Two points of a picture for each of a page is what is seen on paper, and no more than that.
    let dense = (3200. / deck.size.0.max(deck.size.1)).clamp(1., 3.);
    for (k, i) in which.iter().enumerate() {
        let Some(page) = deck.pages.get(*i) else { continue };
        if let Some(name) = page.title() {
            all.made.chapters.push(pdf::Chapter { depth: 0, name, page: k, y: 0. });
        }
        let mut to = Leaves::new(&mut all, window);
        to.fixed = Some((k, 0.));
        brush(&easel, deck, page, *i, dense).page(deck, page, Affine::default(), &mut to);
        easel.next();
    }
    all.done()
}
