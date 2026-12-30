//! Themes: colours, typefaces, and the fills, lines and shadows that shapes refer to by a number.

use std::sync::Arc;

use iceoff_office::{child, said};
use iceoff_slides::{Fill, Palette, Shadow, Theme};
use roxmltree::Node;

use crate::colour::{LineSays, Pictures, colour_in, elements, fill, name, shadow};

#[derive(Clone, Debug, Default)]
pub struct Styles {
    pub fills: Vec<Fill>,
    pub lines: Vec<LineSays>,
    pub shadows: Vec<Option<Shadow>>,
    pub backs: Vec<Fill>,
}

impl Styles {
    /// By the number a shape gives: from 1 on those for shapes, from 1001 on those for pages.
    pub fn fill(&self, i: usize) -> Fill {
        let found = if i > 1000 { self.backs.get(i - 1001) } else { i.checked_sub(1).and_then(|i| self.fills.get(i)) };
        found.cloned().unwrap_or(Fill::None)
    }
}

pub fn read(root: Node, pictures: Pictures) -> (Theme, Styles) {
    let mut t = Theme { name: said(root, "name").unwrap_or_default().into(), ..Theme::default() };
    let mut s = Styles::default();
    let Some(all) = child(root, "themeElements") else { return (t, s) };
    if let Some(c) = child(all, "clrScheme") {
        let mut own = Palette::default().own;
        for n in elements(c) {
            let i = match name(n) {
                "dk1" => 0,
                "lt1" => 1,
                "dk2" => 2,
                "lt2" => 3,
                "hlink" => 10,
                "folHlink" => 11,
                a => match a.strip_prefix("accent").and_then(|a| a.parse::<usize>().ok()) {
                    Some(i @ 1..=6) => 3 + i,
                    _ => continue,
                },
            };
            if let Some(c) = colour_in(n) {
                own[i] = c.ink(&Palette::default()).bytes();
            }
        }
        t.palette.own = own;
    }
    if let Some(f) = child(all, "fontScheme") {
        for (i, w) in ["majorFont", "minorFont"].into_iter().enumerate() {
            let Some(f) = child(f, w) else { continue };
            let one = |w: &str| child(f, w).and_then(|f| said(f, "typeface")).unwrap_or_default();
            // Where the theme names no Chinese one, it names one for each script.
            let script = |s: &str| elements(f).find(|e| said(*e, "script") == Some(s)).and_then(|e| said(e, "typeface"));
            let east = Some(one("ea")).filter(|e| !e.is_empty()).or_else(|| script("Hant")).or_else(|| script("Hans")).unwrap_or_default();
            t.fonts[i] = (one("latin").into(), Arc::from(east));
        }
    }
    if let Some(f) = child(all, "fmtScheme") {
        let fills = |w: &str| -> Vec<Fill> {
            child(f, w).map(|l| elements(l).map(|n| fill(n, pictures).unwrap_or(Fill::None)).collect()).unwrap_or_default()
        };
        s.fills = fills("fillStyleLst");
        s.backs = fills("bgFillStyleLst");
        s.lines = child(f, "lnStyleLst").map(|l| elements(l).map(|n| LineSays::read(n, pictures)).collect()).unwrap_or_default();
        s.shadows = child(f, "effectStyleLst").map(|l| elements(l).map(|n| child(n, "effectLst").and_then(shadow)).collect()).unwrap_or_default();
    }
    (t, s)
}

/// What a page or master makes of light and dark: `<p:clrMap bg1="lt1" tx1="dk1" …/>`.
pub fn map(n: Node) -> [u8; 4] {
    let of = |w: &str, usual: u8| match said(n, w) {
        Some("dk1") => 0,
        Some("lt1") => 1,
        Some("dk2") => 2,
        Some("lt2") => 3,
        Some(a) => a.strip_prefix("accent").and_then(|a| a.parse::<u8>().ok()).map_or(usual, |i| 3 + i.min(6)),
        None => usual,
    };
    [of("tx1", 0), of("bg1", 1), of("tx2", 2), of("bg2", 3)]
}
