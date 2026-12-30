//! Colours, letters and measures: everything about how iceoff looks is said here once.

use std::sync::{Arc, OnceLock};

use gpui::{Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, Hsla, SharedString, rgba};
use iceoff_doc::{Marker, Role};

/// The colours of one light: day or night.
#[derive(Clone, Copy, PartialEq)]
pub struct Light {
    pub night: bool,
    /// What the sheet lies on.
    pub desk: Hsla,
    pub sheet: Hsla,
    /// Menus and what else lies above the sheet.
    pub raised: Hsla,
    pub ink: Hsla,
    /// Ink that has not dried, and the ripple under it.
    pub wet: Hsla,
    pub ripple: Hsla,
    pub soft: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub selection: Hsla,
    /// Under what the mouse is over.
    pub hover: Hsla,
    /// Under what is on.
    pub on: Hsla,
    pub shadow: Hsla,
    /// Under words that were found.
    pub found: Hsla,
}

/// The colour a document has, from its first picture: where it is on the wheel, in degrees, and how strong it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub hue: f32,
    pub strong: f32,
}

impl Tone {
    /// Of a document without pictures.
    pub const LAKE: Self = Self { hue: 201., strong: 1. };
    /// Of one whose picture has no colour: slate.
    pub const SLATE: Self = Self { hue: 214., strong: 0.24 };
}

fn c(hex: u32) -> Hsla {
    rgba(hex).into()
}

impl Light {
    pub fn day() -> Self {
        Self {
            accent: c(0x0b6b_cbff),
            desk: c(0xeff2_f5ff),
            faint: c(0x9aa5_b1ff),
            found: c(0xf5a5_1fff),
            hover: c(0x1b2b_3b0f),
            ink: c(0x1a20_27ff),
            line: c(0xdfe4_eaff),
            night: false,
            on: c(0x0b6b_cb1c),
            raised: c(0xffff_ffff),
            selection: c(0x2f8d_e838),
            shadow: c(0x1b2b_3b26),
            sheet: c(0xffff_ffff),
            soft: c(0x5c68_75ff),
            ripple: c(0x0a6f_d6c0),
            wet: c(0x0a6f_d6ff),
        }
    }

    pub fn night() -> Self {
        Self {
            accent: c(0x6cb6_f7ff),
            desk: c(0x1114_18ff),
            faint: c(0x6b76_82ff),
            found: c(0xd98c_10ff),
            hover: c(0xffff_ff12),
            ink: c(0xe4e8_ecff),
            line: c(0x2d34_3bff),
            night: true,
            on: c(0x6cb6_f72b),
            raised: c(0x2429_2fff),
            selection: c(0x4a9e_ec52),
            shadow: c(0x0000_0066),
            sheet: c(0x1a1e_23ff),
            soft: c(0xa3ad_b8ff),
            ripple: c(0x6fc0_ffc0),
            wet: c(0x6fc0_ffff),
        }
    }

    pub fn marker(&self, m: Marker) -> Hsla {
        c(match (m, self.night) {
            (Marker::Yellow, false) => 0xffee_9cff,
            (Marker::Green, false) => 0xc9ef_ceff,
            (Marker::Blue, false) => 0xc8e4_fcff,
            (Marker::Pink, false) => 0xfcd3_e1ff,
            (Marker::Yellow, true) => 0x5f52_14ff,
            (Marker::Green, true) => 0x2450_33ff,
            (Marker::Blue, true) => 0x1f4a_70ff,
            (Marker::Pink, true) => 0x6329_42ff,
        })
    }
}

/// Inter comes with iceoff, and so does the Chinese that is set beside it, but for Macs, where the system's own is as good.
pub const FAMILY: &str = "Inter";
const HAN: &str = "Iceoff Han";

pub fn face(weight: FontWeight, italic: bool, figures: bool) -> Font {
    // No arrows made of signs a person typed on purpose. Figures in tables are all of one width.
    let mut features = vec![("calt".to_owned(), 0)];
    if figures {
        features.push(("tnum".to_owned(), 1));
    }
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(chinese())),
        family: SharedString::new_static(FAMILY),
        features: FontFeatures(Arc::new(features)),
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
        weight,
    }
}

/// Whether a character belongs to Chinese, Japanese or Korean, marks included.
pub fn is_wide(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe6f}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

/// What those are written in. Asked for by its own name where it is iceoff's: on Windows, only the computer's typefaces can stand behind another.
pub fn wide_face(weight: FontWeight, italic: bool, figures: bool) -> Font {
    let font = face(weight, italic, figures);
    match chinese().split_first() {
        Some((first, rest)) if first == HAN => {
            Font { fallbacks: Some(FontFallbacks::from_fonts(rest.to_vec())), family: HAN.into(), style: FontStyle::Normal, ..font }
        }
        _ => font,
    }
}

/// The fonts for Chinese, Japanese and Korean, best first. The same character is drawn a little differently in each place, so the ones of
/// the person's own come before the others.
fn chinese() -> Vec<String> {
    static FONTS: OnceLock<Vec<String>> = OnceLock::new();
    let find = || {
        let locale = crate::words::locale();
        let mine = match locale.split('-').next() {
            Some("zh") if ["CN", "SG", "Hans"].iter().any(|p| locale.contains(p)) => "SC",
            Some("ja") => "JP",
            Some("ko") => "KR",
            _ => "TC",
        };
        let mut places = ["TC", "SC", "JP", "KR"];
        places.sort_by_key(|p| *p != mine);
        let of = |place: &str| -> &[&str] {
            match (std::env::consts::OS, place) {
                ("macos", "TC") => &["PingFang TC"],
                ("macos", "SC") => &["PingFang SC"],
                ("macos", "JP") => &["Hiragino Sans"],
                ("macos", _) => &["Apple SD Gothic Neo"],
                ("windows", "TC") => &[HAN, "Microsoft JhengHei UI"],
                ("windows", "SC") => &["Microsoft YaHei UI"],
                ("windows", "JP") => &["Yu Gothic UI"],
                ("windows", _) => &["Malgun Gothic"],
                (_, "TC") => &[HAN],
                (_, "SC") => &["Noto Sans CJK SC", "Noto Sans SC", "WenQuanYi Zen Hei"],
                (_, "JP") => &["Noto Sans CJK JP", "Noto Sans JP"],
                _ => &["Noto Sans CJK KR", "Noto Sans KR"],
            }
        };
        places.iter().flat_map(|p| of(p)).map(|f| (*f).to_owned()).collect()
    };
    FONTS.get_or_init(find).clone()
}

/// How the words of a paragraph are set.
#[derive(Clone, Copy)]
pub struct Setting {
    pub size: f32,
    pub line: f32,
    pub weight: FontWeight,
    pub bold: FontWeight,
}

const fn setting(size: f32, line: f32, weight: FontWeight) -> Setting {
    Setting { bold: FontWeight::SEMIBOLD, line, size, weight }
}

pub const CELL: Setting = setting(15., 24., FontWeight::NORMAL);
pub const CAPTION: Setting = setting(13.5, 22., FontWeight::NORMAL);

pub fn setting_of(role: Role) -> Setting {
    match role {
        Role::Title => setting(42., 58., FontWeight::SEMIBOLD),
        Role::Heading(1) => setting(26., 38., FontWeight::SEMIBOLD),
        Role::Heading(2) => setting(20.5, 32., FontWeight::SEMIBOLD),
        Role::Heading(_) => setting(17., 30., FontWeight::SEMIBOLD),
        _ => setting(17., 30., FontWeight::NORMAL),
    }
}

/// The air above a block, by what stands above it.
pub fn gap(above: Option<Role>, role: Role) -> f32 {
    let Some(above) = above else { return 0. };
    match role {
        Role::Title => 40.,
        Role::Heading(1) if above == Role::Title => 60.,
        Role::Heading(1) => 58.,
        Role::Heading(2) => 28.,
        Role::Heading(_) => 20.,
        r if r.is_list() && above.is_list() => 4.,
        Role::Quote if above == Role::Quote => 0.,
        _ if above == Role::Title => 62.,
        _ if above == Role::Heading(1) => 38.,
        _ if above.is_heading() => 8.,
        _ => 13.,
    }
}

/// How far a point of a list is set in for each step.
pub const STEP: f32 = 27.;
pub const QUOTE: f32 = 22.;
/// The widest the words run: about 38 Chinese characters.
pub const COLUMN: f32 = 646.;
/// How much of the words a printed page holds, at that width.
pub const PAGE: f32 = 985.;
pub const BAR: f32 = 48.;
