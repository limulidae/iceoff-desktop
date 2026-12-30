//! Colours, letters and measures: everything about how iceoff looks is said here once.

use std::sync::Arc;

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

/// Inter comes with iceoff. Chinese is written in what the computer has, for that is what its owner is used to reading.
pub const FAMILY: &str = "Inter";

pub fn face(weight: FontWeight, italic: bool, figures: bool) -> Font {
    // No arrows made of signs a person typed on purpose. Figures in tables are all of one width.
    let mut features = vec![("calt".to_owned(), 0)];
    if figures {
        features.push(("tnum".to_owned(), 1));
    }
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(chinese().iter().map(|f| (*f).to_owned()).collect())),
        family: SharedString::new_static(FAMILY),
        features: FontFeatures(Arc::new(features)),
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
        weight,
    }
}

fn chinese() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["PingFang TC", "Hiragino Sans GB"]
    } else if cfg!(target_os = "windows") {
        &["Microsoft JhengHei UI", "Microsoft YaHei UI", "Yu Gothic UI"]
    } else {
        &["Noto Sans CJK TC", "Noto Sans TC", "Source Han Sans TC", "WenQuanYi Zen Hei"]
    }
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
        Role::Title => setting(36., 50., FontWeight::SEMIBOLD),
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
        Role::Heading(1) if above == Role::Title => 26.,
        Role::Heading(1) => 40.,
        Role::Heading(2) => 28.,
        Role::Heading(_) => 20.,
        r if r.is_list() && above.is_list() => 4.,
        Role::Quote if above == Role::Quote => 0.,
        _ if above == Role::Title => 16.,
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
