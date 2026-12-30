//! Reads what a page of a presentation says, and draws it.
//!
//! What somebody wrote stays the source: every word that is seen knows where in it it stands, so it can be written in the drawing itself, and every
//! number that is drawn is reckoned from what is written. In a file there are only ordinary shapes. Their names say which words they show, so the
//! source can be put together again from them.

mod cover;
mod forms;
mod hand;
pub mod icons;
pub mod sense;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

pub use cover::{ALL as COVERS, Cover, cover};
pub use hand::{Hand, Paper, Ruler, Says, Style};
use iceoff_slides::{Body, Dot, Marks, Page, Para, Portion, Set, Source, Spot, Thing};
pub use sense::{Kind, Talk};

/// What lies on a page besides its title, when it is drawn in one way.
pub fn draw(kind: Kind, talk: &Talk, source: &Body, paper: &Paper) -> Vec<Thing> {
    if talk.points.is_empty() {
        return vec![];
    }
    let Some(lead) = talk.lead else {
        let mut h = Hand::new(paper, source);
        forms::draw(kind, talk, &mut h);
        return h.made;
    };
    // What stands over all of them comes first, and the drawing has the room below it.
    let mut h = Hand::new(paper, source);
    let [x, y, w, all] = paper.area;
    let says = Says { para: lead, range: 0..source.paras.get(lead).map_or(0, |p| p.text.len()) };
    let size =
        h.fit(&[28., 26., 24., 22., 20., 18., 16.], &|s| h.high(&says, &Style { lines: 1.25, ..Style::new(s, Hand::ink()) }.bold(), w) <= s * 3.4);
    let style = Style { lines: 1.25, ..Style::new(size, Hand::ink()) }.bold();
    let high = h.high(&says, &style, w).min(all * 0.4);
    h.says('q', &says, &style, [x, y, w, high]);
    let mut made = std::mem::take(&mut h.made);
    let down = high + 22. * h.u;
    let below = Paper { area: [x, y + down, w, all - down], base: paper.base.clone(), palette: paper.palette, ruler: paper.ruler, size: paper.size };
    let mut h = Hand::new(&below, source);
    forms::draw(kind, talk, &mut h);
    made.append(&mut h.made);
    made
}

/// By which a drawn thing is known in a file: how the page was drawn, whether somebody chose that, which piece it is, and where it was put.
struct Name<'a> {
    how: &'a str,
    chosen: bool,
    piece: &'a str,
    sum: &'a str,
}

/// Two letters that are others when something was moved.
fn sum(t: &Thing) -> String {
    let e = |v: f32| (f64::from(v) * 12700.).round() as i64;
    let n = [t.at.x, t.at.y, t.at.w, t.at.h].iter().fold(7_i64, |n, v| (n.wrapping_mul(31).wrapping_add(e(*v))) & 0xff_ffff);
    let letter = |n: i64| char::from_digit((n % 36) as u32, 36).unwrap_or('0');
    [letter(n / 36), letter(n)].iter().collect()
}

impl<'a> Name<'a> {
    fn read(name: &'a str) -> Option<Self> {
        let mut f = name.strip_prefix("iceoff:")?.split(':');
        let how = f.next()?;
        let (piece, sum) = (f.next()?, f.next()?);
        let own = how.trim_end_matches('!');
        if Kind::of(own).is_none() && Cover::of(own).is_none() {
            return None;
        }
        Some(Self { chosen: own.len() < how.len(), how: own, piece, sum })
    }
}

/// The way in which something was drawn, as its name says it.
fn how(t: &Thing) -> Option<&str> {
    Name::read(&t.name).map(|n| n.how)
}

pub fn is_drawn(t: &Thing) -> bool {
    t.part.is_some() || Name::read(&t.name).is_some()
}

/// A body whose points each have a paragraph of their own: A → B → C becomes three.
fn parted(talk: &Talk, body: &Body) -> Option<Body> {
    let p = &talk.points;
    if p.len() < 2 || p.iter().any(|q| q.para != p[0].para) {
        return None;
    }
    let old = &body.paras[p[0].para];
    let one = |q: &sense::Point| {
        let cut = body.cut(&(Spot::new(q.para, q.all.start)..Spot::new(q.para, q.all.end))).into_iter().next().unwrap_or_default();
        Arc::new(Para {
            level: old.level,
            set: Set {
                dot: if talk.ordered { Some(Dot::Count(iceoff_slides::Count::Arabic(Marks::Stop), 1)) } else { old.set.dot.clone() },
                ..old.set.clone()
            },
            ..cut
        })
    };
    let mut paras = body.paras.clone();
    paras.splice(p[0].para..=p[0].para, p.iter().map(one));
    Some(Body { paras, ..body.clone() })
}

/// Draws a page anew from its source.
///
/// `kind` is how it is to be drawn; without it, it is drawn in the way that suits its words best. `writing` is the paragraph somebody is in: it is
/// shown even if there is nothing in it yet.
pub fn redraw(page: &mut Page, title: &str, paper: &Paper, kind: Option<Kind>, writing: Option<usize>) {
    let Some(source) = page.source.clone() else { return };
    let mut source = (*source).clone();
    let mut talk = sense::read(title, &source.body, writing);
    if let Some(body) = parted(&talk, &source.body) {
        source.body = body;
        talk = sense::read(title, &source.body, None);
    }
    let kinds = talk.kinds();
    let kind = kind.filter(|k| talk.has_room(*k)).or_else(|| kinds.first().copied()).unwrap_or(Kind::List);
    source.how = kind.code().into();
    let mut made = draw(kind, &talk, &source.body, paper);
    made.iter_mut().for_each(|t| glued(t, &source.body));
    lay(page, made, &source.how, source.chosen, false);
    page.source = Some(Arc::new(source));
}

/// What stood between two pieces of a point is said by the letter of the second one, unless it is a colon.
fn glued(t: &mut Thing, body: &Body) {
    let Some(part) = t.part.as_ref().filter(|_| t.name.ends_with('b')) else { return };
    let before = body.paras.get(part.para).and_then(|p| p.text.get(..part.range.start)).unwrap_or("");
    let letter = match before.chars().next_back() {
        Some(' ') if !before.trim_end().ends_with([':', '：', ',', '，', '-', '–', '—', '|', '｜']) => 'S',
        Some('，') => 'M',
        Some('：' | ' ' | ':' | '—' | '–' | '｜' | '|') | None => return,
        Some(_) => 'N',
    };
    t.name = format!("{}{letter}", t.name.trim_end_matches('b')).into();
}

/// Puts what was drawn where it was before, or else over what fills the page. `under` everything on first pages.
fn lay(page: &mut Page, mut made: Vec<Thing>, how: &str, chosen: bool, under: bool) {
    // Whoever is known by the same piece keeps its number, so that what comes and goes with a press still does.
    let mut known: HashMap<String, Vec<u32>> = HashMap::new();
    let at = page.things.iter().position(|t| is_drawn(t));
    for t in page.things.iter().filter(|t| is_drawn(t)) {
        if let Some(n) = Name::read(&t.name) {
            known.entry(n.piece.to_owned()).or_default().push(t.id);
        }
    }
    let mut next = page.free_id();
    page.things.retain(|t| !is_drawn(t));
    for t in &mut made {
        t.id = match known.get_mut(&*t.name).filter(|k| !k.is_empty()) {
            Some(k) => k.remove(0),
            None => {
                next += 1;
                next - 1
            }
        };
        t.name = format!("iceoff:{how}{}:{}:{}", if chosen { "!" } else { "" }, t.name, sum(t)).into();
    }
    let at = at.unwrap_or_else(|| {
        if under {
            return 0;
        }
        // Over what fills the page, and under what somebody has put on it.
        page.things.iter().rposition(|t| t.holder.is_some_and(|h| h.role.is_title())).map_or(0, |i| i + 1)
    });
    page.things.splice(at.min(page.things.len())..at.min(page.things.len()), made.into_iter().map(Arc::new));
}

/// Finds out what a page of a file was drawn from. If something was moved by hand, it is nothing but shapes from now on.
pub fn recall(page: &mut Page, like: &Body) {
    let named: Vec<(usize, Name)> = page.things.iter().enumerate().filter_map(|(i, t)| Name::read(&t.name).map(|n| (i, n))).collect();
    let Some((_, first)) = named.first() else { return };
    let (how, chosen) = (first.how.to_owned(), first.chosen);
    if named.iter().any(|(i, n)| n.how != how || n.sum != sum(&page.things[*i])) {
        return;
    }
    if Cover::of(&how).is_some() {
        page.source = Some(Arc::new(Source { body: Body::default(), chosen, how: how.into() }));
        return;
    }
    let mut pieces: Vec<(usize, char, usize, String, Option<&str>)> = vec![];
    for (i, n) in &named {
        let digits: String = n.piece.chars().take_while(char::is_ascii_digit).collect();
        let (Ok(para), mut kind) = (digits.parse::<usize>(), n.piece[digits.len()..].chars()) else { continue };
        let (Some(k @ ('a' | 'b' | 's' | 'q' | 'S' | 'M' | 'N')), None) = (kind.next(), kind.next()) else { continue };
        let Some(b) = page.things[*i].body() else { continue };
        // Shapes without a word have a body in a file too.
        if b.is_empty() {
            continue;
        }
        let glue = match k {
            'S' => Some(" "),
            'M' => Some("，"),
            'N' => Some(""),
            _ => None,
        };
        pieces.push((para, if glue.is_some() { 'b' } else { k }, *i, b.text().replace('\n', " "), glue));
    }
    pieces.sort_by_key(|p| (p.0, p.1));
    if pieces.is_empty() {
        return;
    }
    let under = u8::from(pieces.iter().any(|p| p.1 == 'q'));
    let mut paras: Vec<Para> = vec![];
    let mut parts: Vec<(usize, usize, Range<usize>)> = vec![];
    let mut last = None;
    for (para, k, i, text, glue) in pieces {
        if last == Some(para) && k == 'b' {
            if let Some(p) = paras.last_mut() {
                let glue = glue.unwrap_or(if p.text.chars().chain(text.chars()).any(sense::is_wide) { "：" } else { ": " });
                let from = p.text.len() + glue.len();
                p.push(&format!("{glue}{text}"), Arc::default(), iceoff_slides::Kind::Plain);
                parts.push((i, paras.len() - 1, from..from + text.len()));
            }
            continue;
        }
        // The marks around what somebody said are drawn, and not written.
        let quoted = how == "quote" && k == 'a';
        let (text, all) = if quoted {
            let (from, to) = if text.chars().any(sense::is_wide) { ("「", "」") } else { ("\"", "\"") };
            (format!("{from}{text}{to}"), from.len()..from.len() + text.len())
        } else {
            let all = 0..text.len();
            (text, all)
        };
        paras.push(Para { level: if k == 'q' { 0 } else { under + u8::from(k == 's') }, ..Para::plain(&text) });
        parts.push((i, paras.len() - 1, all));
        last = Some(para);
    }
    for (i, para, range) in parts {
        Arc::make_mut(&mut page.things[i]).part = Some(Portion { para, range, twice: false });
    }
    let body = Body::new(paras, like.room.clone(), like.base.clone());
    page.source = Some(Arc::new(Source { body, chosen, how: how.into() }));
}

/// The page goes on without its source: what lies on it is moved and changed like anything else.
pub fn set_free(page: &mut Page) {
    page.source = None;
    for t in &mut page.things {
        if is_drawn(t) {
            let t = Arc::make_mut(t);
            t.part = None;
            let said = t.body().map(|b| b.text().chars().take(20).collect::<String>()).unwrap_or_default();
            t.name = said.into();
        }
    }
}

#[cfg(test)]
mod tests {
    use iceoff_slides::{Holder, Palette, Place, Role, Room, Shape, What};

    use super::*;

    /// Measures by counting letters.
    struct Plain;

    impl Ruler for Plain {
        fn measure(&self, body: &Body, wide: f32) -> (f32, f32) {
            let (mut w, mut h) = (0_f32, 0.);
            for p in &body.paras {
                let size = body.look_of(p, &p.look_at(0)).size.unwrap_or(18.);
                let own = sense::length(&p.text) * size;
                let lines = (own / wide.max(size)).ceil().max(1.);
                w = w.max(own.min(wide));
                h += lines * size * 1.3;
            }
            (w, h)
        }
    }

    fn paper() -> Paper<'static> {
        Paper { area: [60., 124., 840., 356.], base: Arc::default(), palette: Palette::default(), ruler: &Plain, size: (960., 540.) }
    }

    fn page(text: &str) -> Page {
        let paras = text.lines().map(Para::plain).collect();
        let body = Body::new(paras, Room::default(), Arc::default());
        Page { source: Some(Arc::new(Source { body, chosen: false, how: "".into() })), ..Page::default() }
    }

    const PAGES: [&str; 12] = [
        "2027 Q1：推出多店管理\n2027 Q3：付費店家達到 5,000 家\n2028 Q1：進入馬來西亞\n2028 Q2：單月損益兩平",
        "餐飲：21 萬家\n零售：18 萬家\n美容美髮：9 萬家\n課後教室：6 萬家",
        "產品研發：45%\n業務和通路：35%\n客服：20%",
        "74 分鐘：店主每天花在對帳的時間\n三成：月底才發現帳對不起來\n1.8 萬元：每家店每月因此少收的錢",
        "管道太多：現金、刷卡、外送平台各有報表\n時間對不上：平台隔七天才撥款，手續費又先扣掉\n沒有人專門管：老闆打烊後自己來",
        "拍照 → 比對 → 提醒",
        "以前：每天對帳 74 分鐘\n現在：每天 3 分鐘",
        "94% 的店家第三個月還在付費",
        "我們只做一件事",
        "「終於可以準時關店了。」台北，早餐店老闆",
        "每天的營業時間要寫在門口\n零錢準備好再開門\n地板先擦過\n燈全部打開\n確認刷卡機有紙\n打開外送平台\n試喝一杯咖啡",
        "周以安：執行長\n林書瑋：技術長",
    ];

    #[test]
    fn every_drawing_shows_every_word_and_stays_on_the_page() {
        for text in PAGES {
            let mut p = page(text);
            redraw(&mut p, "接下來 6,000 萬元", &paper(), None, None);
            let source = p.source.clone().unwrap();
            let kinds = sense::read("", &source.body, None).kinds();
            for k in kinds {
                redraw(&mut p, "接下來 6,000 萬元", &paper(), Some(k), None);
                assert_eq!(&*p.source.as_ref().unwrap().how, k.code());
                let mut seen: Vec<(usize, Range<usize>)> =
                    p.things.iter().filter_map(|t| t.part.as_ref()).map(|p| (p.para, p.range.clone())).collect();
                seen.sort_by_key(|s| (s.0, s.1.start));
                for (i, para) in source.body.paras.iter().enumerate() {
                    let said: String = seen.iter().filter(|s| s.0 == i).map(|s| &para.text[s.1.clone()]).collect();
                    for c in para.text.chars().filter(|c| c.is_alphanumeric()) {
                        assert!(said.contains(c), "{k:?} of {text:?}: {c} is missing from {said:?}");
                    }
                }
                for t in &p.things {
                    let [x, y, w, h] = t.at.around();
                    assert!(x > -1. && y > -1. && x + w < 961. && y + h < 541., "{k:?} of {text:?}: {} at {:?}", t.name, t.at);
                }
                let mut ids: Vec<u32> = p.things.iter().map(|t| t.id).collect();
                ids.sort_unstable();
                ids.dedup();
                assert_eq!(ids.len(), p.things.len());
            }
        }
    }

    #[test]
    fn the_source_is_found_again_in_the_names() {
        for text in PAGES {
            let mut p = page(text);
            redraw(&mut p, "", &paper(), None, None);
            let source = p.source.take().unwrap();
            for t in &mut p.things {
                Arc::make_mut(t).part = None;
            }
            recall(&mut p, &Body::default());
            let found = p.source.clone().unwrap();
            assert_eq!(found.how, source.how);
            let plain = |b: &Body| b.text().replace(['「', '」', '，', '。', ' '], "").replace('：', "");
            assert_eq!(plain(&found.body), plain(&source.body), "{text:?}");
            let kept: Vec<u32> = p.things.iter().map(|t| t.id).collect();
            redraw(&mut p, "", &paper(), Kind::of(&found.how), None);
            assert_eq!(kept, p.things.iter().map(|t| t.id).collect::<Vec<_>>());
            // Something was moved: from now on it is what it is.
            Arc::make_mut(&mut p.things[0]).at.x += 3.;
            p.source = None;
            recall(&mut p, &Body::default());
            assert!(p.source.is_none());
        }
    }

    /// A first page with a title and what is said under it.
    fn first(title: &str) -> (Page, Vec<Thing>) {
        let place = |id: u32, role: Role, at: Place, text: &str| {
            let mut t = Thing::new(
                id,
                at,
                What::Shape(Shape { body: Some(Body::new(vec![Para::plain(text)], Room::default(), Arc::default())), ..Shape::default() }),
            );
            (t.holder, t.follows) = (Some(Holder { nth: 0, role }), true);
            t
        };
        let places =
            [place(2, Role::MainTitle, Place::new(80., 150., 800., 130.), ""), place(3, Role::Subtitle, Place::new(80., 296., 800., 80.), "")];
        let mut own = places.clone();
        for (t, text) in own.iter_mut().zip([title, "2027"]) {
            t.body_mut().unwrap().paras = vec![Para::plain(text).into()];
        }
        (Page { id: 256, things: own.into_iter().map(Arc::new).collect(), ..Page::default() }, places.to_vec())
    }

    #[test]
    fn a_first_page_is_drawn_and_drawn_otherwise() {
        let (mut page, places) = first("咖啡店第一年");
        let was = page.clone();
        let base = Arc::default();
        let paper = Paper { area: [60., 124., 840., 356.], base, palette: Palette::default(), ruler: &Plain, size: (960., 540.) };
        let icons = icons::choose(&[("咖啡", ""), ("提醒", "")]).into_iter().flatten().collect::<Vec<_>>();
        for way in [Cover::Tiles, Cover::Field, Cover::Band, Cover::Tiles] {
            cover(&mut page, way, false, &paper, &icons, &places);
            assert_eq!(page.source.as_ref().unwrap().how, way.code().into());
            assert!(page.things.len() > 6 && page.things.iter().filter(|t| t.holder.is_some()).all(|t| !t.follows));
            let mut ids: Vec<u32> = page.things.iter().map(|t| t.id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), page.things.len());
            // It is known again from the file.
            let mut again = Page { source: None, ..page.clone() };
            recall(&mut again, &Body::default());
            assert_eq!(again.source.as_ref().map(|s| s.how.clone()), Some(way.code().into()));
        }
        cover(&mut page, Cover::Plain, true, &paper, &icons, &places);
        assert_eq!(page.things, was.things);
        // What somebody has moved stays there.
        Arc::make_mut(&mut page.things[0]).at.x = 11.;
        Arc::make_mut(&mut page.things[0]).follows = false;
        cover(&mut page, Cover::Field, true, &paper, &icons, &places);
        assert!(page.things.iter().any(|t| t.at.x == 11. && t.holder.is_some()));
    }

    #[test]
    fn what_was_written_is_found_again() {
        let paper = |base| Paper { area: [60., 124., 840., 356.], base, palette: Palette::default(), ruler: &Plain, size: (960., 540.) };
        for text in [
            "先問為什麼\n寫下來再開會\n小的先上線",
            "蒸發：太陽把水曬熱\n凝結：變成小水滴",
            "9:00 報到，領筆電\n9:30 認識團隊\n11:00 資安說明",
            "北區 5,200 萬\n中區 2,900 萬\n海外 1,200 萬",
            "第 1 週 86 公斤\n第 2 週 71 公斤\n第 3 週 52 公斤",
            "拍照，拍下當天的日結單\n比對，自動跟銀行核對",
            "Cloud\n\tPay for what we use\n\tUpdated for us\nOur own\n\tOne large bill",
            "要不要開據點\n\t好處：當天到\n\t壞處：每年多 480 萬元",
            "薪水什麼時候發？每月 5 日\n可以在家上班嗎？每週兩天",
            "\"I know my street now.\" Maria",
            "「終於可以準時關店了。」老闆",
            "Repeat customers 64%\nRevenue: $1.2M\nBread sold 410,000",
        ] {
            let paras = text.lines().map(|l| Para { level: u8::from(l.starts_with('\t')), ..Para::plain(l.trim_start()) }.into()).collect::<Vec<_>>();
            let body = Body::new(vec![], Room::default(), Arc::default());
            let source = Source { body: Body { paras, ..body.clone() }, chosen: false, how: "".into() };
            let talk = sense::read("", &source.body, None);
            for kind in talk.kinds() {
                let mut page = Page { source: Some(Arc::new(source.clone())), ..Page::default() };
                redraw(&mut page, "", &paper(Arc::default()), Some(kind), None);
                page.source = None;
                for t in &mut page.things {
                    let t = Arc::make_mut(t);
                    t.part = None;
                    // As a file has it, where every shape could be written in.
                    if let What::Shape(s) = &mut t.what {
                        s.body.get_or_insert_with(|| Body::new(vec![Para::default()], Room::default(), Arc::default()));
                    }
                }
                recall(&mut page, &body);
                let found = page.source.as_ref().map(|s| s.body.paras.iter().map(|p| (p.level, p.text.clone())).collect::<Vec<_>>());
                let was = source.body.paras.iter().map(|p| (p.level, p.text.clone())).collect::<Vec<_>>();
                assert_eq!(found, Some(was), "{kind:?}");
            }
        }
    }
}
