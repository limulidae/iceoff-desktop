//! Presentations are changed, written, and read again: what comes back has to be what was wanted.

use std::sync::Arc;

use iceoff_slides::*;

use crate::Power;

/// Without the pieces of the file, which are other ones after each writing.
fn bare_look(l: &Look) -> Look {
    Look { raw: None, ..l.clone() }
}

fn bare_body(b: &mut Body) {
    // What is behind the words is said by the layout, and by a style.
    (b.raw, b.base) = (None, Arc::default());
    for p in &mut b.paras {
        let p = Arc::make_mut(p);
        p.set.raw = None;
        // The end of a paragraph has no link.
        p.end = if p.runs.is_empty() { Arc::new(Look { link: None, ..bare_look(&p.end) }) } else { Arc::default() };
        let mut text = Para::default();
        let mut at = 0;
        for r in &p.runs {
            let kind = match &r.kind {
                Kind::Counted(k, _) => Kind::Counted(k.clone(), "".into()),
                Kind::Kept(_) => Kind::Kept("".into()),
                Kind::Plain => Kind::Plain,
            };
            text.push(&p.text[at..at + r.len], Arc::new(bare_look(&r.look)), kind);
            at += r.len;
        }
        (p.text, p.runs) = (text.text, text.runs);
    }
}

fn near(v: &mut f32) {
    // A file counts in 12700th parts of a point.
    *v = ((f64::from(*v) * 12700.).round() / 12700.) as f32 + 0.;
}

fn bare_line(l: &mut Line) {
    near(&mut l.wide);
    if l.fill == Fill::None {
        *l = Line::default();
    }
}

fn bare(t: &mut Thing) {
    t.origin = None;
    for v in [&mut t.at.x, &mut t.at.y, &mut t.at.w, &mut t.at.h] {
        near(v);
    }
    match &mut t.what {
        What::Shape(s) => {
            s.body.iter_mut().for_each(bare_body);
            bare_line(&mut s.line);
            if let Some(w) = &mut s.shadow {
                for v in [&mut w.by.0, &mut w.by.1, &mut w.blur] {
                    *v = (*v * 20.).round() / 20. + 0.;
                }
            }
        }
        What::Picture(p) => {
            bare_line(&mut p.line);
            if let Some(w) = &mut p.shadow {
                for v in [&mut w.by.0, &mut w.by.1, &mut w.blur] {
                    *v = (*v * 20.).round() / 20. + 0.;
                }
            }
        }
        What::Table(t) => {
            let t = Arc::make_mut(t);
            t.columns.iter_mut().for_each(near);
            for r in &mut t.rows {
                r.raw = None;
                near(&mut r.high);
                for c in &mut r.cells {
                    let c = Arc::make_mut(c);
                    c.raw = None;
                    bare_body(&mut c.body);
                    c.edges.iter_mut().flatten().for_each(bare_line);
                }
            }
        }
        What::Group(all, inner) => {
            all.iter_mut().for_each(bare);
            inner.iter_mut().for_each(near);
        }
        What::Other(all, _) => all.clear(),
        // What lies on a chart is as large as the chart.
        What::Chart(c) => Arc::make_mut(c).over = None,
    }
}

fn plain(p: &Page) -> Page {
    let mut p = Page { part: None, steps: vec![], ..p.clone() };
    for t in &mut p.things {
        bare(Arc::make_mut(t));
    }
    p
}

/// The first place where two pages are not the same, for telling.
fn difference(a: &Page, b: &Page) -> Option<String> {
    let (a, b) = (plain(a), plain(b));
    if a == b {
        return None;
    }
    if a.things.len() != b.things.len() {
        return Some(format!("{} things, {} wanted", b.things.len(), a.things.len()));
    }
    let two = a.things.iter().zip(&b.things).find(|(a, b)| a != b);
    let Some((x, y)) = two else { return Some(format!("page: {:?}", Page { things: vec![], ..b })) };
    let (x, y) = (format!("{x:?}"), format!("{y:?}"));
    let at = x.bytes().zip(y.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(160);
    let cut = |s: &str| s.chars().skip(s.get(..at).map_or(0, |s| s.chars().count())).take(420).collect::<String>();
    Some(format!("wanted {}\n    found {}", cut(&x), cut(&y)))
}

fn each_shape(t: &mut Thing, f: &mut dyn FnMut(&mut Shape)) {
    match &mut t.what {
        What::Shape(s) => f(s),
        What::Group(all, _) => all.iter_mut().for_each(|t| each_shape(t, f)),
        _ => {}
    }
}

fn is_whole(t: &Thing) -> bool {
    let mut is = true;
    t.each(&mut |t| is &= !matches!(t.what, What::Chart(_) | What::Other(..)));
    is
}

fn anew(t: &Thing, next: &mut u32) -> Thing {
    let mut t = t.clone();
    fn go(t: &mut Thing, next: &mut u32) {
        t.id = *next;
        *next += 1;
        if let What::Group(all, _) = &mut t.what {
            all.iter_mut().for_each(|t| go(t, next));
        }
    }
    go(&mut t, next);
    t
}

const WAYS: usize = 9;

type Goes<'a> = &'a dyn Fn(&Option<Arc<Link>>) -> Option<Arc<Link>>;

/// Several ways to change a whole presentation.
fn change(deck: &mut Deck, how: usize) {
    let red = || Fill::Solid(Colour { base: Base::Slot(Slot::Accent(1)), mods: vec![(Mod::LumMod, 0.75)] });
    let each = |deck: &mut Deck, f: &dyn Fn(&mut Page)| deck.pages.iter_mut().for_each(|p| f(Arc::make_mut(p)));
    match how {
        // Words.
        0 => each(deck, &|p| {
            for t in &mut p.things {
                let write = &mut |s: &mut Shape| {
                    if let Some(b) = &mut s.body {
                        let end = b.end();
                        b.write(&(end..end), "字 <&\" A\n\u{b}二", None);
                        let end = b.end();
                        b.dress(&(Spot::default()..end), &|l| {
                            l.bold = Some(!l.bold.unwrap_or(false));
                            l.size = Some(21.5);
                        });
                        b.set(0..1, &|p| {
                            p.set.align = Some(Align::Middle);
                            p.set.line = Some(Gap::Part(1.25));
                        });
                    }
                };
                each_shape(Arc::make_mut(t), write);
            }
        }),
        // Places.
        1 => each(deck, &|p| {
            for t in &mut p.things {
                let t = Arc::make_mut(t);
                t.at = Place { h: t.at.h * 1.1, w: t.at.w * 0.9, x: t.at.x + 11., y: t.at.y - 7., ..t.at };
                t.follows = false;
                if !matches!(t.what, What::Table(_) | What::Chart(_) | What::Other(..)) {
                    t.at.turn = 15.;
                }
            }
        }),
        // Pages.
        2 => {
            let twice = Arc::new(Page { id: deck.free_id(), ..(*deck.pages[0]).clone() });
            deck.pages.insert(1, twice);
            if deck.pages.len() > 2 {
                deck.pages.remove(2);
            }
            deck.pages.reverse();
        }
        // Things that are there twice, on the same page and on another.
        3 => {
            let first: Vec<Arc<Thing>> = deck.pages[0].things.clone();
            let last = deck.pages.len() - 1;
            let theme = deck.layout(&deck.pages[0]).theme.clone();
            for (i, p) in deck.pages.iter_mut().enumerate() {
                let p = Arc::make_mut(p);
                let mut next = p.free_id();
                let own = p.things.clone();
                let more = own.iter().chain(first.iter().filter(|_| i == last && last > 0 && deck.layouts[p.layout].theme == theme));
                let more: Vec<_> = more.filter(|t| t.holder.is_none()).map(|t| Arc::new(anew(t, &mut next))).collect();
                p.things.extend(more);
            }
        }
        // How things look.
        4 => each(deck, &|p| {
            p.back = Some(Fill::Blend(Arc::new(Blend {
                how: How::Line(45., false),
                stops: vec![(0., Slot::Ground.into()), (1., Colour { base: Base::Own([200, 220, 240]), mods: vec![(Mod::Alpha, 0.5)] })],
                turns: false,
            })));
            p.hidden = !p.hidden;
            for t in &mut p.things {
                let t = Arc::make_mut(t);
                each_shape(t, &mut |s| {
                    s.plain = false;
                    s.fill = red();
                    s.line = Line { dash: Dash::Dash, ends: [(Tip::Oval, 0, 2), (Tip::Arrow, 1, 1)], ..Line::of(3., Slot::Accent(4).into()) };
                    s.shadow = Some(Shadow { blur: 6., by: (3., 4.), ink: Slot::Text.into(), size: (1., 1.) });
                    s.form = Form::Named("roundRect".into(), vec![("adj".into(), 25000.)]);
                    if let Some(b) = &mut s.body {
                        b.room.pad = [1., 2., 3., 4.];
                        b.room.anchor = Anchor::Middle;
                        b.room.fit = Fit::Grow;
                    }
                });
                if let What::Picture(p) = &mut t.what {
                    let tile = Arc::make_mut(&mut p.tile);
                    tile.crop = [0.1, 0.2, 0.05, 0.];
                }
                if let What::Table(t) = &mut t.what {
                    let t = Arc::make_mut(t);
                    t.columns.iter_mut().for_each(|c| *c += 5.);
                    t.flags.rows = !t.flags.rows;
                    let last = t.rows.last().cloned();
                    t.rows.extend(last);
                    if let Some(c) = t.rows.first_mut().and_then(|r| r.cells.first_mut()) {
                        let c = Arc::make_mut(c);
                        c.fill = Some(red());
                        c.edges[3] = Some(Line::of(2., Slot::Accent(0).into()));
                        c.body.room.anchor = Anchor::Bottom;
                        let end = c.body.end();
                        c.body.write(&(end..end), "新", None);
                    }
                }
            }
        }),
        // Less, and a page of its own.
        5 => {
            each(deck, &|p| {
                if !p.things.is_empty() {
                    p.things.remove(0);
                    p.things.pop();
                }
            });
            let text =
                Shape { body: Some(Body::new(vec![Para::plain("一"), Para::plain("二")], Room::default(), Arc::default())), ..Shape::default() };
            let id = deck.free_id();
            let things = vec![Arc::new(Thing { name: "字".into(), ..Thing::new(2, Place::new(10., 20., 300., 40.), What::Shape(text)) })];
            deck.pages.push(Arc::new(Page { id, layout: deck.pages[0].layout, things, ..Page::default() }));
        }
        // How it is shown, and what is said.
        7 => each(deck, &|p| {
            p.come = if p.come == Come::Morph { Come::Fade } else { Come::Morph };
            p.notes.push("說 <這個> & that".into());
            let cue = |(i, t): (usize, &Arc<Thing>)| Cue { goes: i == 2, para: None, press: 1 + i / 2, thing: t.id };
            p.steps = p.things.iter().take(4).enumerate().map(cue).collect();
        }),
        // Charts as if no file had them yet.
        8 => each(deck, &|p| {
            for t in p.things.iter_mut().filter(|t| matches!(t.what, What::Chart(_))) {
                *t = Arc::new(t.alone());
            }
        }),
        // Everything as if no file had it yet.
        _ => each(deck, &|p| {
            for t in &mut p.things {
                if is_whole(t) {
                    *t = Arc::new(t.alone());
                }
            }
        }),
    }
}

/// `ICEOFF_DECKS=folder ICEOFF_DECKS_OUT=folder cargo test -p iceoff-power files_of -- --nocapture`
#[test]
fn files_of_others_are_changed_and_written() {
    let Ok(from) = std::env::var("ICEOFF_DECKS") else { return };
    let to = std::env::var("ICEOFF_DECKS_OUT").ok();
    let only: Option<usize> = std::env::var("ICEOFF_WAY").ok().and_then(|w| w.parse().ok());
    let mut all: Vec<_> = walk(std::path::Path::new(&from));
    all.sort();
    let all = Arc::new(std::sync::Mutex::new(all.into_iter().enumerate()));
    let bad = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let Some((n, path)) = all.lock().unwrap().next() else { break };
                    let Ok(file) = std::fs::read(&path) else { continue };
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    for how in 0..WAYS {
                        if only.is_some_and(|o| o != how) {
                            continue;
                        }
                        let tried = std::panic::catch_unwind(|| tried(&file, how));
                        let made = match tried {
                            Ok(None) => continue,
                            Ok(Some(Ok(m))) => m,
                            Ok(Some(Err(e))) => {
                                bad.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                println!("BAD {how} {name}: {e:#}");
                                continue;
                            }
                            Err(_) => {
                                bad.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                println!("BAD {how} {name}: panic");
                                continue;
                            }
                        };
                        if let Some(to) = to.as_ref().filter(|_| n % WAYS == how || only.is_some()) {
                            std::fs::write(format!("{to}/before/{how}-{name}"), &file).unwrap();
                            std::fs::write(format!("{to}/after/{how}-{name}"), &made).unwrap();
                        }
                    }
                }
            });
        }
    });
    println!("{} bad", bad.into_inner());
}

fn walk(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut made = vec![];
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            made.extend(walk(&p));
        } else if p.extension().is_some_and(|e| ["pptx", "pptm", "ppsx", "potx"].iter().any(|k| e.eq_ignore_ascii_case(k))) {
            made.push(p);
        }
    }
    made
}

/// Nothing for a file that can't be opened at all, or has no page.
fn tried(file: &[u8], how: usize) -> Option<anyhow::Result<Vec<u8>>> {
    let (power, was) = Power::open(file.to_vec()).ok()?;
    let is_chart = |t: &Arc<Thing>| matches!(t.what, What::Chart(_));
    if was.pages.is_empty() || how == 8 && !was.pages.iter().any(|p| p.things.iter().any(is_chart)) {
        return None;
    }
    let go = || {
        anyhow::ensure!(power.save(&was)? == file, "touched for nothing");
        let mut deck = was.clone();
        change(&mut deck, how);
        let made = power.save(&deck)?;
        let (_, found) = Power::open(made.clone())?;
        anyhow::ensure!(found.pages.len() == deck.pages.len(), "{} pages, {} wanted", found.pages.len(), deck.pages.len());
        // A link to a page that is gone goes nowhere.
        let here: Vec<u32> = deck.pages.iter().map(|p| p.id).collect();
        let to = |l: &Option<Arc<Link>>| l.clone().filter(|l| if let Link::Page(p) = &**l { here.contains(p) } else { true });
        fn links(t: &mut Thing, to: Goes) {
            t.link = to(&t.link);
            if let What::Group(all, _) = &mut t.what {
                all.iter_mut().for_each(|t| links(t, to));
            }
            let words = |b: &mut Body| {
                for r in b.paras.iter_mut().flat_map(|p| &mut Arc::make_mut(p).runs) {
                    r.look = Arc::new(Look { link: to(&r.look.link), ..(*r.look).clone() });
                }
            };
            t.body_mut().into_iter().for_each(words);
            if let What::Table(t) = &mut t.what {
                Arc::make_mut(t).rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| words(&mut Arc::make_mut(c).body));
            }
        }
        deck.pages.iter_mut().flat_map(|p| &mut Arc::make_mut(p).things).for_each(|t| links(Arc::make_mut(t), &to));
        for (i, (a, b)) in deck.pages.iter().zip(&found.pages).enumerate() {
            if how == 7 {
                anyhow::ensure!(
                    (a.come, &a.steps, &a.notes) == (b.come, &b.steps, &b.notes),
                    "page {}: {:?} {:?}, {:?} {:?} wanted",
                    i + 1,
                    b.steps,
                    b.notes,
                    a.steps,
                    a.notes
                );
            }
            if how == 8 {
                // How somebody else has dressed it is not written, but all its numbers are.
                let numbers = |p: &Page| {
                    let of = |t: &Arc<Thing>| {
                        if let What::Chart(f) = &t.what {
                            Some(f.graph.chart.series.iter().map(|s| s.values.clone()).collect::<Vec<_>>())
                        } else {
                            None
                        }
                    };
                    p.things.iter().filter_map(of).collect::<Vec<_>>()
                };
                anyhow::ensure!(numbers(a) == numbers(b), "page {}: other numbers", i + 1);
                continue;
            }
            if let Some(d) = difference(a, b) {
                anyhow::bail!("page {}: {d}", i + 1);
            }
        }
        Ok(made)
    };
    Some(go())
}

fn new_one() -> (Power, Deck) {
    let names = crate::Names { blank: "空白", subtitle: "副標題", title: "標題", words: "內容" };
    Power::fresh("Microsoft JhengHei", "zh-TW", &names).unwrap()
}

/// A page of a new presentation, with something in each of its places.
fn page(deck: &Deck, id: u32, layout: usize, says: &[&str]) -> Arc<Page> {
    let mut p = Page { id, layout, ..Page::default() };
    for (i, t) in deck.layouts[layout].places.iter().filter(|t| t.holder.is_some_and(|h| !h.role.is_foot())).enumerate() {
        let mut t = Thing { follows: true, id: i as u32 + 2, origin: None, ..t.clone() };
        let What::Shape(s) = &mut t.what else { continue };
        s.plain = true;
        if let Some(b) = &mut s.body {
            b.paras = says[i].split('\n').map(|l| Arc::new(Para::plain(l))).collect();
        }
        p.things.push(Arc::new(t));
    }
    Arc::new(p)
}

#[test]
fn it_is_dressed_otherwise_and_read_again() {
    let (power, mut deck) = new_one();
    deck.pages.push(page(&deck, 256, 0, &["第一季", "營收"]));
    let (_, mut deck) = Power::open(power.save(&deck).unwrap()).unwrap();
    for look in &crate::LOOKS {
        let layouts = crate::dressed(&deck, look).unwrap();
        assert_eq!(layouts.iter().map(|l| &l.part).collect::<Vec<_>>(), deck.layouts.iter().map(|l| &l.part).collect::<Vec<_>>());
        deck.layouts = layouts;
        let (_, again) = Power::open(power.save(&deck).unwrap()).unwrap();
        assert_eq!(again.layouts, deck.layouts, "{}", look.name);
        assert_eq!(crate::look(&again).unwrap().name, look.name);
        assert_eq!(again.palette(&again.pages[0]).get(iceoff_slides::Slot::Ground).light() < 0.3, look.is_dark);
    }
}

#[test]
fn a_new_one_is_written_and_read_again() {
    let (power, mut deck) = new_one();
    assert_eq!((deck.pages.len(), deck.layouts.len(), deck.size), (0, 3, crate::SIZE));
    deck.pages.push(page(&deck, 256, 0, &["第一季", "營收 <報告>"]));
    deck.pages.push(page(&deck, 257, 1, &["重點", "一\n二\n三"]));
    let file = power.save(&deck).unwrap();
    if let Ok(to) = std::env::var("ICEOFF_NEW") {
        std::fs::write(to, &file).unwrap();
    }
    let (power, again) = Power::open(file).unwrap();
    for (a, b) in deck.pages.iter().zip(&again.pages) {
        assert_eq!(difference(a, b), None);
    }
    // One goes, and nothing of it stays in the file.
    let mut less = again.clone();
    less.pages.remove(0);
    let file = power.save(&less).unwrap();
    let package = iceoff_office::package::Package::new(file).unwrap();
    assert!(!package.has("ppt/slides/slide1.xml") && package.has("ppt/slides/slide2.xml"));
    let names = package.names();
    assert!(names.iter().all(|n| !package.text(n).unwrap_or_default().contains("第一季")));
}

#[test]
fn how_it_is_shown_is_written_and_read_again() {
    let (power, mut deck) = new_one();
    let mut first = page(&deck, 256, 1, &["One", "Two"]);
    let one = Arc::make_mut(&mut first);
    let id = one.things[1].id;
    one.notes = vec!["Ask them & wait".into(), "第二句\n換行".into()];
    one.steps = vec![Cue { goes: false, para: Some(0), press: 1, thing: id }, Cue { goes: false, para: None, press: 2, thing: one.things[0].id }];
    let mut second = page(&deck, 257, 1, &["Three", "Four"]);
    Arc::make_mut(&mut second).come = Come::Morph;
    let mut third = page(&deck, 258, 1, &["Five", "Six"]);
    Arc::make_mut(&mut third).come = Come::Push(Toward::Up);
    deck.pages = vec![first, second, third];
    let file = power.save(&deck).expect("written");
    let (power, mut again) = Power::open(file).expect("read");
    let told = |d: &Deck| d.pages.iter().map(|p| (p.come, p.steps.clone(), p.notes.clone())).collect::<Vec<_>>();
    assert_eq!(told(&again), told(&deck));
    // And once more, where it is there already.
    let p = Arc::make_mut(&mut again.pages[0]);
    (p.come, p.steps, p.notes) = (Come::Fade, vec![], vec!["Ask them & wait".into()]);
    Arc::make_mut(&mut again.pages[1]).come = Come::Cut;
    Arc::make_mut(&mut again.pages[1]).notes = vec!["Now here".into()];
    let last = Power::open(power.save(&again).expect("written")).expect("read").1;
    assert_eq!(told(&last), told(&again));
}

#[test]
fn only_what_was_changed_is_written() {
    let (power, mut deck) = new_one();
    deck.pages.extend([page(&deck, 256, 1, &["甲", "乙\n丙"]), page(&deck, 257, 1, &["丁", "戊"])]);
    let (power, was) = Power::open(power.save(&deck).unwrap()).unwrap();
    assert_eq!(power.save(&was).unwrap(), power.file(), "nothing was changed");
    let mut deck = was.clone();
    {
        let p = Arc::make_mut(&mut deck.pages[0]);
        let b = Arc::make_mut(&mut p.things[1]).body_mut().unwrap();
        let end = b.end();
        b.write(&(end..end), "！", None);
    }
    let (old, new) = (iceoff_office::package::Package::new(power.file().to_vec()).unwrap(), power.save(&deck).unwrap());
    let new = iceoff_office::package::Package::new(new).unwrap();
    let changed: Vec<String> = new.names().into_iter().filter(|n| old.part(n) != new.part(n)).collect();
    assert_eq!(changed, ["ppt/slides/slide1.xml"]);
    let text = new.text("ppt/slides/slide1.xml").unwrap();
    assert!(text.contains("丙！") && text.contains(old.text("ppt/slides/slide1.xml").unwrap().split("<p:sp>").nth(1).unwrap()));
    // The same page twice: each with a part of its own.
    let twice = Page { id: deck.free_id(), ..(*deck.pages[0]).clone() };
    deck.pages.push(Arc::new(twice));
    let (_, again) = Power::open(power.save(&deck).unwrap()).unwrap();
    assert_eq!(again.pages.len(), 3);
    assert_ne!(again.pages[0].part, again.pages[2].part);
    assert_eq!(difference(&Page { id: 0, ..(*again.pages[0]).clone() }, &Page { id: 0, ..(*again.pages[2]).clone() }), None);
}

#[test]
fn a_new_chart_can_be_read_again() {
    use iceoff_chart::{Chart, Kind, Series};
    let (power, mut deck) = new_one();
    deck.pages.push(page(&deck, 256, 1, &["重點", "一"]));
    let some = |all: &[f64]| all.iter().map(|v| Some(*v)).collect::<Vec<_>>();
    for (i, kind) in [Kind::Bars, Kind::Line, Kind::Pie, Kind::Dots].into_iter().enumerate() {
        let one = |name: &str, all: &[f64]| Series {
            along: if kind == Kind::Dots { some(&[1., 2.5, 4.]) } else { vec![] },
            kind,
            name: name.into(),
            values: some(all),
            ..Series::default()
        };
        let series =
            if kind == Kind::Pie { vec![one("一", &[3., 2., 1.])] } else { vec![one("一 & <二>", &[3., 2.5, -1.]), one("三", &[1., 2., 3.])] };
        let labels = if kind == Kind::Dots { vec![] } else { ["甲", "乙", "丙"].map(str::to_owned).to_vec() };
        let graph = iceoff_calc::Graph {
            chart: Chart { labels, legend: true, series, title: Some("標題 & 字".into()), ..Chart::default() },
            ..Default::default()
        };
        let f = iceoff_slides::Figure { book: None, dress: None, face: None, graph, ink: None, over: None, size: 14. };
        let t = Thing { name: "圖".into(), ..Thing::new(20 + i as u32, Place::new(50., 60., 400., 300.), What::Chart(Arc::new(f))) };
        Arc::make_mut(&mut deck.pages[0]).things.push(Arc::new(t));
    }
    let file = power.save(&deck).unwrap();
    let (_, again) = Power::open(file).unwrap();
    let charts = |d: &Deck| -> Vec<Arc<iceoff_slides::Figure>> {
        d.pages[0].things.iter().filter_map(|t| if let What::Chart(f) = &t.what { Some(f.clone()) } else { None }).collect()
    };
    let (was, now) = (charts(&deck), charts(&again));
    assert_eq!((was.len(), now.len()), (4, 4));
    for (a, b) in was.iter().zip(&now) {
        let (x, y) = (&a.graph.chart, &b.graph.chart);
        assert_eq!((&x.title, &x.labels), (&y.title, &y.labels));
        for (s, t) in x.series.iter().zip(&y.series) {
            assert_eq!((&s.name, s.kind, &s.values, &s.along), (&t.name, t.kind, &t.values, &t.along));
        }
        // The numbers behind it can be changed in a workbook of their own.
        let (_, book) = iceoff_excel::Excel::open(b.book.clone().unwrap().to_vec()).unwrap();
        assert!(book.sheets()[0].used().is_some());
    }
}
