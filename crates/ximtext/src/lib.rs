//! Under X11, what an input method writes comes as "compound text": pieces in many old encodings, each announced by an escape.
//!
//! The crate GPUI brings for this knows some of them. On a computer set to Taiwan's Chinese every character comes as Big5, which it turns
//! into nonsense, and an encoding it has never heard of ends the program. This one reads all that X11 makes, and never fails.

use encoding_rs::{BIG5, EUC_JP, EUC_KR, Encoding, GBK, mem::decode_latin1};
use std::convert::Infallible;

const ESCAPE: u8 = 0x1b;

pub fn utf8_to_compound_text(text: &str) -> Vec<u8> {
    [b"\x1b%G", text.as_bytes(), b"\x1b%@"].concat()
}

/// What the bytes above or below 128 stand for at a point in the text.
#[derive(Clone, Copy)]
enum Set {
    Ascii,
    Latin1,
    One(&'static Encoding),
    Two(&'static Encoding),
    Unknown,
}

pub fn compound_text_to_utf8(bytes: &[u8]) -> Result<String, Infallible> {
    let (mut low, mut high) = (Set::Ascii, Set::Latin1);
    let (mut out, mut rest) = (String::new(), bytes);
    while let Some(&first) = rest.first() {
        if first == ESCAPE {
            rest = escape(rest, &mut low, &mut high, &mut out);
            continue;
        }
        let upper = first >= 0x80;
        let end = rest.iter().position(|b| *b == ESCAPE || (*b >= 0x80) != upper).unwrap_or(rest.len());
        let (piece, after) = rest.split_at(end);
        read(piece, if upper { high } else { low }, &mut out);
        rest = after;
    }
    Ok(out)
}

fn read(piece: &[u8], set: Set, out: &mut String) {
    let raised = || piece.iter().map(|b| if *b > 0x20 { b | 0x80 } else { *b }).collect::<Vec<_>>();
    match set {
        Set::Ascii => out.push_str(&String::from_utf8_lossy(piece)),
        Set::Latin1 => out.push_str(&decode_latin1(piece)),
        Set::One(e) | Set::Two(e) => out.push_str(&e.decode_without_bom_handling(&raised()).0),
        Set::Unknown => out.push('\u{fffd}'),
    }
}

/// Takes one escape, and what belongs to it, off the front.
fn escape<'a>(text: &'a [u8], low: &mut Set, high: &mut Set, out: &mut String) -> &'a [u8] {
    match text {
        // UTF-8, up to the next escape.
        [_, b'%', b'G', rest @ ..] => {
            let end = rest.iter().position(|b| *b == ESCAPE).unwrap_or(rest.len());
            out.push_str(&String::from_utf8_lossy(&rest[..end]));
            &rest[end..]
        }
        // A named encoding: its length in two bytes, then its name, a 2, and the text.
        [_, b'%', b'/', _, m, l, rest @ ..] => {
            let length = (usize::from(m & 0x7f) * 128 + usize::from(l & 0x7f)).min(rest.len());
            let (part, after) = rest.split_at(length);
            if let Some(at) = part.iter().position(|b| *b == 2) {
                match named(&part[..at]) {
                    Some(e) => out.push_str(&e.decode_without_bom_handling(&part[at + 1..]).0),
                    None => out.push('\u{fffd}'),
                }
            }
            after
        }
        [_, b'%', _, rest @ ..] => rest,
        [_, b'$', place @ (b'(' | b')'), set, rest @ ..] => {
            *if *place == b'(' { low } else { high } = match set {
                b'A' => Set::Two(GBK),
                b'B' => Set::Two(EUC_JP),
                b'C' => Set::Two(EUC_KR),
                _ => Set::Unknown,
            };
            rest
        }
        [_, b'(', b'B' | b'J', rest @ ..] => {
            *low = Set::Ascii;
            rest
        }
        [_, b'-', set, rest @ ..] => {
            *high = match set {
                b'A' => Set::Latin1,
                b'B' => latin("iso-8859-2"),
                b'C' => latin("iso-8859-3"),
                b'D' => latin("iso-8859-4"),
                b'F' => latin("iso-8859-7"),
                b'G' => latin("iso-8859-6"),
                b'H' => latin("iso-8859-8"),
                b'L' => latin("iso-8859-5"),
                b'M' => latin("iso-8859-9"),
                b'T' => latin("windows-874"),
                b'V' => latin("iso-8859-10"),
                b'Y' => latin("iso-8859-13"),
                b'_' => latin("iso-8859-14"),
                b'b' => latin("iso-8859-15"),
                b'f' => latin("iso-8859-16"),
                _ => Set::Unknown,
            };
            rest
        }
        // Half-width Japanese, which stands above 128 by itself.
        [_, b')', b'I', rest @ ..] => {
            *high = Set::One(encoding_rs::SHIFT_JIS);
            rest
        }
        [_, _, _, rest @ ..] => rest,
        _ => &[],
    }
}

fn latin(name: &str) -> Set {
    Encoding::for_label(name.as_bytes()).map_or(Set::Unknown, Set::One)
}

/// X11 puts a number after the name, as in `big5-0`.
fn named(name: &[u8]) -> Option<&'static Encoding> {
    let name = name.to_ascii_lowercase();
    if name.starts_with(b"big5") {
        return Some(BIG5);
    }
    let end = name.iter().rposition(|b| *b == b'-').unwrap_or(name.len());
    Encoding::for_label(&name).or_else(|| Encoding::for_label(&name[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads(bytes: &[u8]) -> String {
        compound_text_to_utf8(bytes).unwrap()
    }

    #[test]
    fn reads_what_a_computer_in_taiwan_sends() {
        let sent = b"\x1b%/2\x80\x8dbig5-0\x02\xa9p\xa6n\xa3\xbf\xb0C 4\x1b%/2\x80\x89big5-0\x02\xa1y";
        assert_eq!(reads(sent), "妳好ˋ°C 4『");
    }

    #[test]
    fn reads_what_a_computer_in_america_sends() {
        let sent = b"\x1b%G\xe5\xa6\xb3\x1b%@\x1b$(B9%\x1b%G\xcb\x8b\x1b%@\xb0\x1b(BC 4\x1b$(B!X";
        assert_eq!(reads(sent), "妳好ˋ°C 4『");
    }

    #[test]
    fn reads_what_a_computer_in_china_sends() {
        let sent = b"\x1b%G\xe5\xa6\xb3\x1b%@\x1b$(A:C\x1b%G\xcb\x8b\x1b%@\xb0\x1b(BC 4\x1b$(A!:";
        assert_eq!(reads(sent), "妳好ˋ°C 4『");
        assert_eq!(reads(b"\x1b$(C3M"), "넌");
        assert_eq!(reads(b"\x1b-L\xd6\x1b-A\xe9"), "жé");
    }

    #[test]
    fn what_it_writes_it_reads() {
        assert_eq!(reads(&utf8_to_compound_text("冰 ice 😀")), "冰 ice 😀");
    }

    #[test]
    fn nothing_makes_it_fail() {
        for sent in [&b"\x1b"[..], b"\x1b$", b"\x1b%/", b"\x1b%/2\xff\xffbig5", b"\x1b$(Gab", b"\x1b%Gab\xff", b"\x1b%/2\x80\x86what-9\x02ab"] {
            reads(sent);
        }
    }
}
