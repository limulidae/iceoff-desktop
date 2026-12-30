//! Which typeface words are set in: the one they ask for if this computer has it, and else one that is as wide.

use std::cell::RefCell;
use std::collections::HashSet;

use gpui::{Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, Window};
use iceoff_slides::{Look, Theme};

use crate::look::{FAMILY, HAN, face, is_wide, wide_face};

thread_local! {
    static HERE: RefCell<Option<HashSet<String>>> = const { RefCell::new(None) };
}

fn is_here(name: &str, window: &Window) -> bool {
    HERE.with_borrow_mut(|h| {
        h.get_or_insert_with(|| window.text_system().all_font_names().into_iter().map(|n| n.to_lowercase()).collect()).contains(&name.to_lowercase())
    })
}

/// Those that were made to be as wide as another, letter by letter.
pub fn twin(name: &str) -> &'static [&'static str] {
    match name {
        "Calibri" | "Calibri Light" => &["Carlito"],
        "Cambria" => &["Caladea"],
        "Arial" | "Helvetica" | "Helvetica Neue" | "Arial Unicode MS" => &["Liberation Sans", "Arimo", "Helvetica"],
        "Times New Roman" | "Times" => &["Liberation Serif", "Tinos", "Times"],
        "Courier New" | "Courier" => &["Liberation Mono", "Cousine", "Courier"],
        "Consolas" | "Menlo" | "Monaco" => &["Liberation Mono", "Courier New"],
        "Georgia" => &["Gelasio", "Liberation Serif", "Times New Roman"],
        "Palatino" | "Palatino Linotype" | "Book Antiqua" => &["Palatino Linotype", "Palatino", "P052", "Liberation Serif", "Times New Roman"],
        "Century Schoolbook" | "New Century Schoolbook" | "Century" => &["Century Schoolbook", "C059", "Liberation Serif", "Times New Roman"],
        "Arial Narrow" => &["Liberation Sans Narrow", "Nimbus Sans Narrow", "Arial", "Liberation Sans"],
        // Those with feet have others with feet in their place.
        "Garamond"
        | "Baskerville"
        | "Baskerville Old Face"
        | "Bookman Old Style"
        | "Bookman"
        | "Constantia"
        | "Didot"
        | "Goudy Old Style"
        | "Hoefler Text"
        | "Perpetua"
        | "Rockwell"
        | "Bodoni MT"
        | "Californian FB"
        | "Cochin"
        | "Minion Pro"
        | "Adobe Garamond Pro"
        | "Lucida Bright"
        | "Centaur"
        | "High Tower Text"
        | "Sylfaen"
        | "Times New Roman PS"
        | "CG Times"
        | "Playfair Display"
        | "Merriweather"
        | "Lora" => &["Liberation Serif", "Times New Roman", "Times"],
        "新細明體" | "PMingLiU" | "MingLiU" | "細明體" | "宋体" | "SimSun" | "PMingLiU-ExtB" => {
            &["PMingLiU", "新細明體", "Songti TC", "SimSun", "Songti SC"]
        }
        "標楷體" | "DFKai-SB" | "BiauKai" | "楷体" | "KaiTi" => &["DFKai-SB", "標楷體", "BiauKai", "Kaiti TC", "KaiTi", "AR PL UKai TW"],
        "微軟正黑體" | "Microsoft JhengHei" | "Microsoft JhengHei UI" => &["Microsoft JhengHei", "微軟正黑體", "PingFang TC"],
        "微软雅黑" | "Microsoft YaHei" | "Microsoft YaHei UI" => &["Microsoft YaHei", "微软雅黑", "PingFang SC"],
        _ => &[],
    }
}

fn named(name: &str, window: &Window) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    if is_here(name, window) {
        return Some(name.to_owned());
    }
    twin(name).iter().find(|t| is_here(t, window)).map(|t| (*t).to_owned())
}

/// The name that is meant by `+mn-lt` and its like.
fn meant<'a>(name: &'a str, t: &'a Theme) -> &'a str {
    match name {
        "+mj-lt" | "+mj-cs" => &t.fonts[0].0,
        "+mn-lt" | "+mn-cs" => &t.fonts[1].0,
        "+mj-ea" => &t.fonts[0].1,
        "+mn-ea" => &t.fonts[1].1,
        n => n,
    }
}

/// Whether a file asks for the letters iceoff itself writes with.
fn is_ours(name: &str) -> bool {
    matches!(name, FAMILY | HAN | "Inter" | "Source Han Sans TC" | "Noto Sans TC")
}

pub fn font(l: &Look, wide: bool, t: &Theme, window: &Window) -> Font {
    let (bold, italic) = (l.bold.unwrap_or(false), l.italic.unwrap_or(false));
    let usual = if wide { "+mn-ea" } else { "+mn-lt" };
    let asked = meant((if wide { &l.east } else { &l.latin }).as_deref().unwrap_or(usual), t);
    let ours = || (if wide { wide_face } else { face })(if bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }, italic, false);
    if is_ours(asked) {
        return ours();
    }
    let Some(family) = named(asked, window) else { return ours() };
    let back = ours();
    let fallbacks = back.fallbacks.as_ref().map(|f| f.fallback_list().to_vec()).unwrap_or_default();
    let fallbacks = [FAMILY.to_owned(), HAN.to_owned()].into_iter().chain(fallbacks).collect();
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(fallbacks)),
        family: family.into(),
        features: FontFeatures::default(),
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
        weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL },
    }
}

/// Letters of a typeface of signs, as everybody has them.
pub fn sign(font: Option<&str>, c: char) -> char {
    let Some(font) = font else { return c };
    let low = match c as u32 {
        n @ 0xf020..=0xf0ff => char::from((n - 0xf000) as u8),
        _ => c,
    };
    match font {
        "Wingdings" => match low {
            'l' => '●',
            'n' | '§' => '■',
            'q' => '❑',
            'o' | '¨' => '□',
            'v' => '❖',
            'Ø' => '➢',
            'ü' => '✓',
            'û' => '✗',
            'à' | 'è' => '➔',
            'ð' => '⇨',
            'J' => '☺',
            'u' => '◆',
            'w' => '◆',
            'Ÿ' => '•',
            'F' => '☞',
            '¡' => '○',
            'x' => '☒',
            'þ' => '☑',
            _ => '•',
        },
        "Wingdings 2" => match low {
            'P' => '✓',
            'O' => '✗',
            '£' => '□',
            _ => '•',
        },
        "Wingdings 3" => match low {
            '}' | '\u{84}' => '▶',
            _ => '▸',
        },
        "Symbol" => match low {
            '·' => '•',
            '®' => '→',
            '¬' => '←',
            _ => low,
        },
        "Webdings" => '•',
        _ => c,
    }
}

/// Whether a letter is set in the typeface for Chinese. Quotes and dashes go with their neighbours.
pub fn wide_at(text: &str, at: usize, c: char) -> bool {
    if matches!(c, '“' | '”' | '‘' | '’' | '…' | '—' | '·' | '‧') {
        let near = |c: Option<char>| c.is_some_and(is_wide);
        return near(text[..at].chars().next_back()) || near(text[at + c.len_utf8()..].chars().next());
    }
    is_wide(c)
}
