//! What is only there while a presentation is shown, written into its file: how a page comes, what comes at which press, and what is said.

use std::collections::HashSet;
use std::fmt::Write;
use std::sync::Arc;

use anyhow::Context;
use iceoff_office::package::{Relations, way};
use iceoff_office::raw::escaped;
use iceoff_office::tree::{El, Kid};
use iceoff_slides::{Come, Cue, Toward};

use crate::store::Store;

const KIND: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const NAMES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";

/// Puts something behind what a page always has.
fn behind(root: &mut El, names: &[&str], new: El) {
    let at = root.kids.iter().rposition(|k| matches!(k, Kid::El(e) if names.contains(&e.local())));
    root.kids.insert(at.map_or(root.kids.len(), |i| i + 1), Kid::El(new));
}

fn is_transition(e: &El) -> bool {
    e.is("transition") || e.is("AlternateContent") && e.els().any(|c| c.els().any(|t| t.is("transition")))
}

/// How the page takes the place of the one before it.
pub fn come(root: &mut El, how: Come) {
    // When the next one comes stays as it was.
    let mut waits: Vec<(String, String)> = vec![];
    root.els().filter(|e| is_transition(e)).for_each(|e| {
        let own = if e.is("transition") { Some(e) } else { e.els().find_map(|c| c.child("transition")) };
        waits.extend(own.into_iter().flat_map(|t| &t.says).filter(|s| s.0 == "advClick" || s.0 == "advTm").cloned());
    });
    let waiting = |mut e: El| {
        for (n, v) in &waits {
            e.say(n, v);
        }
        e
    };
    root.kids.retain(|k| !matches!(k, Kid::El(e) if is_transition(e)));
    let toward = |t: Toward| match t {
        Toward::Left => "l",
        Toward::Up => "u",
        Toward::Right => "r",
        Toward::Down => "d",
    };
    let plain = |what: El| waiting(El::new("p:transition").saying("spd", "med")).holding([what]);
    let new = match how {
        Come::Cut if waits.is_empty() => return,
        Come::Cut => plain(El::new("p:cut")),
        Come::Fade => plain(El::new("p:fade")),
        Come::Push(t) => plain(El::new("p:push").saying("dir", toward(t))),
        Come::Wipe(t) => plain(El::new("p:wipe").saying("dir", toward(t))),
        Come::Morph => {
            let new = El::new("p159:morph").saying("option", "byObject");
            let new = waiting(El::new("p:transition").saying("spd", "slow").saying("p14:dur", "700")).holding([new]);
            let choice = El::new("mc:Choice")
                .saying("xmlns:p159", "http://schemas.microsoft.com/office/powerpoint/2015/09/main")
                .saying("xmlns:p14", "http://schemas.microsoft.com/office/powerpoint/2010/main")
                .saying("Requires", "p159")
                .holding([new]);
            // Older ones let it come softly.
            let other = El::new("mc:Fallback").holding([waiting(El::new("p:transition").saying("spd", "slow")).holding([El::new("p:fade")])]);
            El::new("mc:AlternateContent").saying("xmlns:mc", "http://schemas.openxmlformats.org/markup-compatibility/2006").holding([choice, other])
        }
    };
    behind(root, &["cSld", "clrMapOvr"], new);
}

/// What comes and goes at which press. All of it comes softly. `shapes` are the numbers of those things that may hold words.
pub fn steps(root: &mut El, all: &[Cue], shapes: &HashSet<u32>) {
    root.drop(&["timing"]);
    if all.is_empty() {
        return;
    }
    let mut n = 2;
    let mut next = || {
        n += 1;
        n
    };
    let mut clicks = String::new();
    let last = all.iter().map(|c| c.press).max().unwrap_or(0);
    for press in 0..=last {
        let mut effects = String::new();
        for (k, c) in all.iter().filter(|c| c.press == press).enumerate() {
            let (own, show, soft) = (next(), next(), next());
            let to = match c.para {
                Some(p) => format!("<p:spTgt spid=\"{}\"><p:txEl><p:pRg st=\"{p}\" end=\"{p}\"/></p:txEl></p:spTgt>", c.thing),
                None => format!("<p:spTgt spid=\"{}\"/>", c.thing),
            };
            let kind = if k > 0 || press == 0 { "withEffect" } else { "clickEffect" };
            let group = if shapes.contains(&c.thing) { " grpId=\"0\"" } else { "" };
            let (class, state, way) = if c.goes { ("exit", "hidden", "out") } else { ("entr", "visible", "in") };
            let set = format!(
                "<p:set><p:cBhvr><p:cTn id=\"{show}\" dur=\"1\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{}\"/></p:stCondLst></p:cTn><p:tgtEl>{to}</p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val=\"{state}\"/></p:to></p:set>",
                if c.goes { 299 } else { 0 }
            );
            let fade = format!(
                "<p:animEffect transition=\"{way}\" filter=\"fade\"><p:cBhvr><p:cTn id=\"{soft}\" dur=\"300\"/><p:tgtEl>{to}</p:tgtEl></p:cBhvr></p:animEffect>"
            );
            let (a, b) = if c.goes { (fade, set) } else { (set, fade) };
            let _ = write!(
                effects,
                "<p:par><p:cTn id=\"{own}\" presetID=\"10\" presetClass=\"{class}\" presetSubtype=\"0\" fill=\"hold\"{group} nodeType=\"{kind}\"><p:stCondLst><p:cond delay=\"0\"/></p:stCondLst><p:childTnLst>{a}{b}</p:childTnLst></p:cTn></p:par>"
            );
        }
        if effects.is_empty() {
            continue;
        }
        let (outer, inner) = (next(), next());
        let _ = write!(
            clicks,
            "<p:par><p:cTn id=\"{outer}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{}\"/></p:stCondLst><p:childTnLst><p:par><p:cTn id=\"{inner}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"0\"/></p:stCondLst><p:childTnLst>{effects}</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>",
            if press == 0 { "0" } else { "indefinite" }
        );
    }
    let mut seen = HashSet::new();
    let built: String = all
        .iter()
        .filter(|c| shapes.contains(&c.thing) && seen.insert(c.thing))
        .map(|c| {
            let how = if c.para.is_some() { "build=\"p\"" } else { "animBg=\"1\"" };
            format!("<p:bldP spid=\"{}\" grpId=\"0\" {how}/>", c.thing)
        })
        .collect();
    let built = if built.is_empty() { built } else { format!("<p:bldLst>{built}</p:bldLst>") };
    let edge = |list: &str, evt: &str| format!("<p:{list}><p:cond evt=\"{evt}\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:{list}>");
    let text = format!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><p:childTnLst><p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><p:childTnLst>{clicks}</p:childTnLst></p:cTn>{}{}</p:seq></p:childTnLst></p:cTn></p:par></p:tnLst>{built}</p:timing>",
        edge("prevCondLst", "onPrev"),
        edge("nextCondLst", "onNext")
    );
    if let Some(new) = El::parse(&text) {
        let names: Vec<String> = root.els().filter(|e| is_transition(e)).map(|e| e.local().to_owned()).collect();
        let names: Vec<&str> = ["cSld", "clrMapOvr"].into_iter().chain(names.iter().map(String::as_str)).collect();
        behind(root, &names, new);
    }
}

fn line(text: &str) -> El {
    let mut p = El::new("a:p");
    for (i, t) in text.split('\n').enumerate() {
        if i > 0 {
            p = p.holding([El::new("a:br")]);
        }
        if !t.is_empty() {
            let mut own = El::new("a:t");
            own.kids.push(Kid::Raw(escaped(t).into()));
            p = p.holding([El::new("a:r").holding([El::new("a:rPr"), own])]);
        }
    }
    p
}

fn text_of(p: &El) -> String {
    let mut made = String::new();
    fn go(e: &El, to: &mut String) {
        if e.is("br") {
            to.push('\n');
        }
        for k in &e.kids {
            match k {
                Kid::El(c) => go(c, to),
                Kid::Raw(r) if e.is("t") => to.push_str(r),
                Kid::Raw(_) => {}
            }
        }
    }
    go(p, &mut made);
    made
}

fn is_place(e: &El, kind: &str) -> bool {
    let ph = e.child("nvSpPr").and_then(|n| n.child("nvPr")).and_then(|n| n.child("ph"));
    ph.and_then(|p| p.said("type")) == Some(kind)
}

/// What is said while a page is shown. `ties` are those of the page, and `main` is the part of the whole presentation.
pub fn notes(store: &mut Store, page: &str, ties: &mut Relations, main: &str, now: &[Arc<str>]) -> anyhow::Result<()> {
    if let Some(part) = ties.kind("/notesSlide").map(str::to_owned) {
        let mut root = store.text(&part).as_deref().and_then(El::parse).context("notes that can't be read")?;
        let tree = root.child_mut("cSld").and_then(|c| c.child_mut("spTree")).context("notes without anything")?;
        if tree.els().all(|e| !is_place(e, "body")) {
            let new = El::parse(&body_place(3, "")).context("no place for notes")?;
            behind(tree, &["nvGrpSpPr", "grpSpPr", "sp", "pic"], new);
        }
        let body = tree.els_mut().find(|e| is_place(e, "body")).and_then(|e| e.child_mut("txBody")).context("no place for notes")?;
        let old: Vec<El> = body.els().filter(|e| e.is("p")).cloned().collect();
        body.drop(&["p"]);
        for (i, text) in now.iter().enumerate() {
            // What nobody has touched keeps its bold words.
            let same = old.get(i).filter(|o| text_of(o) == escaped(text)).cloned();
            body.kids.push(Kid::El(same.unwrap_or_else(|| line(text))));
        }
        if now.is_empty() {
            body.kids.push(Kid::El(El::new("a:p")));
        }
        return store.put_xml(&part, root);
    }
    if now.is_empty() {
        return Ok(());
    }
    let master = master(store, main)?;
    let part = store.free("ppt/notesSlides/notesSlide1.xml");
    let lines: String = now.iter().map(|n| line(n).write()).collect();
    let text = format!(
        "<p:notes {NAMES}><p:cSld><p:spTree>{NOBODY}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Page\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
        body_place(3, &lines)
    );
    store.put_xml(&part, El::parse(&text).context("notes that can't be written")?)?;
    store.is(&part, &format!("{KIND}.notesSlide+xml"));
    let mut own = store.ties(&part);
    own.add("notesMaster", &master, &way(&part, &master), false);
    own.add("slide", page, &way(&part, page), false);
    store.put_ties(&part, &own);
    ties.add("notesSlide", &part, &way(page, &part), false);
    Ok(())
}

const NOBODY: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";

fn body_place(id: u32, lines: &str) -> String {
    let lines = if lines.is_empty() { "<a:p/>" } else { lines };
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{lines}</p:txBody></p:sp>"
    )
}

/// What all notes have in common, made if there is none.
fn master(store: &mut Store, main: &str) -> anyhow::Result<String> {
    let mut ties = store.ties(main);
    if let Some(m) = ties.kind("/notesMaster") {
        return Ok(m.to_owned());
    }
    let slides = ties.kind("/slideMaster").context("no master")?.to_owned();
    let theme = store.ties(&slides).kind("/theme").context("a master without a theme")?.to_owned();
    // Each master has a theme of its own.
    let theme = store.copy(&theme).context("a theme that is not there")?;
    let part = store.free("ppt/notesMasters/notesMaster1.xml");
    let at = |x: u32, y: u32, w: u32, h: u32| {
        format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>")
    };
    let levels: String = (1..=9)
        .map(|i| {
            format!(
                "<a:lvl{i}pPr marL=\"{}\" algn=\"l\"><a:defRPr sz=\"1200\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{i}pPr>",
                (i - 1) * 457_200
            )
        })
        .collect();
    let text = format!(
        "<p:notesMaster {NAMES}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{NOBODY}\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Page\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\" idx=\"2\"/></p:nvPr></p:nvSpPr><p:spPr>{}<a:noFill/><a:ln w=\"12700\"><a:solidFill><a:prstClr val=\"black\"/></a:solidFill></a:ln></p:spPr></p:sp>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" sz=\"quarter\" idx=\"3\"/></p:nvPr></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"/><a:lstStyle/><a:p><a:pPr lvl=\"0\"/><a:endParaRPr/></a:p></p:txBody></p:sp>\
         </p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:notesStyle>{levels}</p:notesStyle></p:notesMaster>",
        at(685_800, 1_143_000, 5_486_400, 3_086_100),
        at(685_800, 4_400_550, 5_486_400, 3_600_450)
    );
    store.put_xml(&part, El::parse(&text).context("a master that can't be written")?)?;
    store.is(&part, &format!("{KIND}.notesMaster+xml"));
    let mut own = store.ties(&part);
    own.add("theme", &theme, &way(&part, &theme), false);
    store.put_ties(&part, &own);
    let mut root = store.text(main).as_deref().and_then(El::parse).context("no presentation in it")?;
    let id = ties.add("notesMaster", &part, &way(main, &part), false);
    let list = El::new("p:notesMasterIdLst").holding([El::new("p:notesMasterId").saying("r:id", id)]);
    root.put(&["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz"], list);
    store.put_xml(main, root)?;
    store.put_ties(main, &ties);
    Ok(part)
}
