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
    /// Ink that has not dried, and what is behind it.
    pub wet: Hsla,
    /// What wants a second look.
    pub care: Hsla,
    pub damp: Hsla,
    /// Words the AI took out.
    pub gone: Hsla,
    /// What notes beside the words are written on.
    pub note: Hsla,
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
            gone: c(0x7884_90ff),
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
            damp: c(0x0a6f_d61a),
            note: c(0xf3f6_f9ff),
            wet: c(0x0a6f_d6ff),
            care: c(0xb045_09ff),
        }
    }

    pub fn night() -> Self {
        Self {
            accent: c(0x6cb6_f7ff),
            desk: c(0x1114_18ff),
            faint: c(0x6b76_82ff),
            found: c(0xd98c_10ff),
            gone: c(0x8b96_a2ff),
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
            damp: c(0x6fc0_ff24),
            note: c(0x262c_33ff),
            wet: c(0x6fc0_ffff),
            care: c(0xf5b0_60ff),
        }
    }

    /// On paper nothing is still wet.
    pub fn paper() -> Self {
        let day = Self::day();
        Self { damp: gpui::transparent_black(), gone: gpui::transparent_black(), wet: day.ink, ..day }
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

/// Inter comes with iceoff, under a name of its own so that no other version of it is taken for it, and so does the Chinese that is set beside it: a document looks the same on every computer, and on paper.
pub const FAMILY: &str = "Iceoff Text";
pub const HAN: &str = "Iceoff Han";

/// Upright, slanted, a little heavier, bold, and bold and slanted.
pub const INTERS: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/IceoffText-Regular.ttf"),
    include_bytes!("../../../assets/fonts/IceoffText-Italic.ttf"),
    include_bytes!("../../../assets/fonts/IceoffText-Medium.ttf"),
    include_bytes!("../../../assets/fonts/IceoffText-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/IceoffText-SemiBoldItalic.ttf"),
];
/// Plain and bold.
pub const HANS: [&[u8]; 2] = [include_bytes!("../../../assets/han/IceoffHan-Regular.otf"), include_bytes!("../../../assets/han/IceoffHan-Bold.otf")];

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
                ("macos", "TC") => &[HAN, "PingFang TC"],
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
        Role::Title => setting(34., 46., FontWeight::SEMIBOLD),
        Role::Heading(1) => setting(21.5, 32., FontWeight::SEMIBOLD),
        Role::Heading(2) => setting(17.5, 30., FontWeight::SEMIBOLD),
        Role::Heading(_) => setting(15.5, 28., FontWeight::SEMIBOLD),
        _ => setting(17., 30., FontWeight::NORMAL),
    }
}

/// The air above a block, by what stands above it.
pub fn gap(above: Option<Role>, role: Role) -> f32 {
    let Some(above) = above else { return 0. };
    match role {
        Role::Title => 40.,
        Role::Heading(_) if above == Role::Title => 34.,
        // A name stands nearer to what it names than to what came before.
        Role::Heading(_) if above.is_heading() => 14.,
        Role::Heading(1) => 42.,
        Role::Heading(2) => 28.,
        Role::Heading(_) => 22.,
        r if r.is_list() && above.is_list() => 5.,
        Role::Quote if above == Role::Quote => 0.,
        _ if above == Role::Title => 26.,
        _ if above == Role::Heading(1) => 10.,
        _ if above.is_heading() => 5.,
        _ => 12.,
    }
}

/// How far a point of a list is set in for each step.
pub const STEP: f32 = 27.;
/// How far the words of a point stand in that Word counts as 一、 and （一）: the number of each step stands under the words of the one before.
pub const POINT: f32 = 36.;
pub const QUOTE: f32 = 22.;
/// The widest the words run: about 38 Chinese characters.
pub const COLUMN: f32 = 646.;
/// How far out of the words a heading's number may stand: a printed page has that much and a little more beside them.
pub const MARGIN: f32 = 88.;

/// Whether people here print on Letter, and not on A4.
pub fn is_letter() -> bool {
    let locale = crate::words::locale();
    ["-US", "-CA", "-MX", "-PH", "-CO", "-CL"].iter().any(|p| locale.ends_with(p))
}

/// A printed page. Its words are as large as on the screen beside each other: 17 of the sheet's own steps are 12 points.
pub struct Leaf {
    /// In points.
    pub size: (f32, f32),
    /// The points in one step of the sheet.
    pub step: f32,
}

impl Leaf {
    /// The paper people have where this computer is.
    pub fn here() -> &'static Self {
        static HERE: OnceLock<Leaf> = OnceLock::new();
        HERE.get_or_init(|| Self { size: if is_letter() { (612., 792.) } else { (595.28, 841.89) }, step: 454.55 / COLUMN })
    }

    /// From the paper's edge to the words, at the side and above, in the sheet's steps.
    pub fn margins(&self, fit: Fit) -> (f32, f32) {
        ((self.size.0 / (self.step * fit.size) - COLUMN) / 2., (100. - fit.less) / fit.size)
    }

    /// How much of the sheet it holds.
    pub fn holds(&self, fit: Fit) -> f32 {
        (self.size.1 / (self.step * fit.size) - 2. * self.margins(fit).1).floor()
    }
}

/// How a page holds a little more: by less margin above and below, and by letters that are smaller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub less: f32,
    pub size: f32,
}

impl Default for Fit {
    fn default() -> Self {
        Self { less: 0., size: 1. }
    }
}
pub const BAR: f32 = 48.;
