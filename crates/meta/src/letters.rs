//! Which letters the bytes of an old file stand for.

/// The typeface of signs and Greek letters that formulas are written with.
const SYMBOL: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
const SYMBOL_HIGH: &str = "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪\u{0}〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";

pub fn symbol(b: u8) -> char {
    let c = match b {
        0x20..=0x7e => SYMBOL.chars().nth(usize::from(b) - 0x20),
        0xa0..=0xfe => SYMBOL_HIGH.chars().nth(usize::from(b) - 0xa0),
        _ => None,
    };
    c.filter(|c| *c != '\0').unwrap_or(' ')
}

pub fn is_symbol(font: &str) -> bool {
    font.eq_ignore_ascii_case("symbol")
}

/// `set` is what a typeface says of its letters.
pub fn read(bytes: &[u8], set: u8, font: &str) -> String {
    if is_symbol(font) {
        return bytes.iter().map(|b| symbol(*b)).collect();
    }
    let of = match set {
        128 => encoding_rs::SHIFT_JIS,
        129 | 130 => encoding_rs::EUC_KR,
        134 => encoding_rs::GBK,
        136 => encoding_rs::BIG5,
        161 => encoding_rs::WINDOWS_1253,
        162 => encoding_rs::WINDOWS_1254,
        163 => encoding_rs::WINDOWS_1258,
        177 => encoding_rs::WINDOWS_1255,
        178 => encoding_rs::WINDOWS_1256,
        186 => encoding_rs::WINDOWS_1257,
        204 => encoding_rs::WINDOWS_1251,
        222 => encoding_rs::WINDOWS_874,
        238 => encoding_rs::WINDOWS_1250,
        _ => encoding_rs::WINDOWS_1252,
    };
    of.decode_without_bom_handling(bytes).0.into_owned()
}

/// How many bytes each letter had, for what stands beside them byte by byte.
pub fn lengths(text: &str, bytes: usize) -> Vec<usize> {
    if text.chars().count() == bytes {
        return vec![1; bytes];
    }
    text.chars().map(|c| if c.is_ascii() || (0xff61..=0xff9f).contains(&(c as u32)) { 1 } else { 2 }).collect()
}
