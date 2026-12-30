//! What was changed, written into the file it was opened from.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, bail};
use iceoff_office::package::{Relations, way};
use iceoff_office::tree::{El, Kid};
use iceoff_slides::{Body, Cell, Deck, Fill, Form, Holder, Origin, Page, Picture, Role, Row, Shape, Table, Thing, What};

use crate::Power;
use crate::say::{self, DRAWN, FILL, Pen, emu};
use crate::shown;
use crate::store::Store;

const KIND: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const EMPTY: &str = "<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>";

/// Names of ties that a piece uses: `r:id="rId3"`.
fn used(el: &El, to: &mut HashSet<String>) {
    for (n, v) in &el.says {
        if n.contains(':') && !n.starts_with("xml") && !v.is_empty() {
            to.insert(v.clone());
        }
    }
    el.kids.iter().for_each(|k| match k {
        Kid::El(e) => used(e, to),
        Kid::Raw(r) if r.contains('<') => {
            if let Some(e) = El::parse(r) {
                used(&e, to);
            }
        }
        Kid::Raw(_) => {}
    });
}

fn origins(all: &[Thing], to: &mut HashSet<*const Origin>) {
    for t in all {
        t.each(&mut |t| {
            t.origin.iter().for_each(|o| {
                to.insert(Arc::as_ptr(o));
            });
        });
    }
}

fn role_name(r: Role) -> Option<&'static str> {
    Some(match r {
        Role::Title => "title",
        Role::MainTitle => "ctrTitle",
        Role::Subtitle => "subTitle",
        Role::Words => "body",
        Role::Any => return None,
        Role::Picture => "pic",
        Role::Chart => "chart",
        Role::Table => "tbl",
        Role::Diagram => "dgm",
        Role::Media => "media",
        Role::Date => "dt",
        Role::Foot => "ftr",
        Role::Number => "sldNum",
        Role::Head => "hdr",
        Role::Page => "sldImg",
    })
}

fn holder(h: Holder) -> El {
    let mut e = El::new("p:ph");
    e.say_or_not("type", role_name(h.role));
    e.say_or_not("idx", (h.nth > 0).then(|| h.nth.to_string()));
    e
}

/// Takes the name away that tells one thing from all others in the world: two must not have the same.
fn without_mark(el: &mut El) {
    let has = |e: &El| e.is("ext") && e.els().any(|c| c.is("creationId") || c.is("rowId") || c.is("colId"));
    el.without(&has);
    el.without(&|e| e.is("extLst") && e.els().next().is_none());
}

/// One page while it is written.
struct Sheet<'p, 'a, 'b> {
    pen: &'p mut Pen<'a, 'b>,
    /// Those that were on this page when the file was opened.
    own: HashSet<*const Origin>,
    taken: HashSet<*const Origin>,
}

impl Sheet<'_, '_, '_> {
    /// Things in their new order, with what is between them that nobody here knows.
    fn tree(&mut self, el: &mut El, was: &[&Thing], now: &[&Thing]) -> anyhow::Result<()> {
        let known: HashMap<usize, *const Origin> = was.iter().filter_map(|t| t.origin.as_ref()).map(|o| (o.nth, Arc::as_ptr(o))).collect();
        let stays: HashSet<*const Origin> = now.iter().filter_map(|t| t.origin.as_ref()).map(Arc::as_ptr).collect();
        let (mut head, mut tail) = (vec![], vec![]);
        let mut beside: HashMap<Option<*const Origin>, Vec<Kid>> = HashMap::new();
        let mut last = None;
        for (i, e) in std::mem::take(&mut el.kids).into_iter().filter(|k| matches!(k, Kid::El(_))).enumerate() {
            let Kid::El(e) = e else { continue };
            match known.get(&i) {
                Some(o) if stays.contains(o) => last = Some(*o),
                Some(_) => {}
                None if e.is("nvGrpSpPr") || e.is("grpSpPr") => head.push(Kid::El(e)),
                None if e.is("extLst") => tail.push(Kid::El(e)),
                None => beside.entry(last).or_default().push(Kid::El(e)),
            }
        }
        el.kids = head;
        el.kids.extend(beside.remove(&None).unwrap_or_default());
        for t in now {
            let new = self.thing(t)?;
            el.kids.push(new);
            if let Some(o) = &t.origin {
                el.kids.extend(beside.remove(&Some(Arc::as_ptr(o))).unwrap_or_default());
            }
        }
        el.kids.extend(tail);
        Ok(())
    }

    fn thing(&mut self, t: &Thing) -> anyhow::Result<Kid> {
        let Some(o) = &t.origin else { return self.fresh(t).map(Kid::El) };
        let at_home = self.own.contains(&Arc::as_ptr(o)) && self.taken.insert(Arc::as_ptr(o));
        if at_home && *t == o.was {
            // All in it are taken with it.
            t.each(&mut |t| {
                t.origin.iter().for_each(|o| {
                    self.taken.insert(Arc::as_ptr(o));
                });
            });
            return Ok(Kid::Raw(o.raw.clone()));
        }
        let mut el = El::parse(&o.raw).context("a piece that can't be read again")?;
        if !at_home {
            self.bring(&mut el, o);
            without_mark(&mut el);
        }
        self.patch(&mut el, &o.was, t)?;
        Ok(Kid::El(el))
    }

    /// Ties what comes from another page, or is there for the second time, to all it needs.
    fn bring(&mut self, el: &mut El, o: &Origin) {
        let mut names: HashMap<String, String> = HashMap::new();
        let mut ties: Vec<_> = o.ties.iter().collect();
        ties.sort_by_key(|t| !t.kind.ends_with("/diagramDrawing"));
        for t in ties {
            let id = if t.outside {
                self.pen.ties.add(&t.kind, &t.to, &t.to, true)
            } else {
                let to = if crate::store::is_shared(&t.kind) { None } else { self.pen.store.copy(&t.to) };
                let to = to.unwrap_or_else(|| t.to.to_string());
                if t.kind.ends_with("/diagramData") {
                    // The words of a diagram name the part in which it is drawn as this page does.
                    let text = self.pen.store.text(&to).unwrap_or_default();
                    let text = names.iter().fold(text, |text, (a, b)| text.replace(&format!("relId=\"{a}\""), &format!("relId=\"{b}\"")));
                    self.pen.store.put(&to, text.into_bytes());
                }
                let way = way(&self.pen.part, &to);
                self.pen.ties.add(&t.kind, &to, &way, false)
            };
            names.insert(t.id.to_string(), id);
        }
        el.each(&mut |e| {
            for (n, v) in &mut e.says {
                if let Some(new) = names.get(v).filter(|_| n.contains(':') && !n.starts_with("xml")) {
                    v.clone_from(new);
                }
            }
        });
    }

    fn patch(&mut self, el: &mut El, was: &Thing, now: &Thing) -> anyhow::Result<()> {
        if el.is("AlternateContent") {
            for branch in el.els_mut() {
                for e in branch.els_mut() {
                    self.named(e, was, now);
                    if was.at != now.at {
                        // It may be turned there, which nobody said here.
                        let x = place_of(e);
                        say::place(x, Some(iceoff_slides::Place { h: -1., w: -1., x: f32::MIN, y: f32::MIN, ..now.at }), now.at);
                    }
                }
            }
            return Ok(());
        }
        self.named(el, was, now);
        if now.follows {
            if !was.follows {
                match el.child_mut("spPr") {
                    Some(sp) => sp.drop(&["xfrm"]),
                    None => el.drop(&["xfrm"]),
                }
            }
        } else if was.follows || was.at != now.at {
            say::place(place_of(el), (!was.follows).then_some(was.at), now.at);
        }
        match (&was.what, &now.what) {
            (What::Shape(a), What::Shape(b)) => self.shape(el, Some(a), b),
            (What::Picture(a), What::Picture(b)) => self.picture(el, Some(a), b),
            (What::Table(a), What::Table(b)) if a != b => {
                let tbl = el.child_mut("graphic").and_then(|g| g.child_mut("graphicData")).and_then(|d| d.child_mut("tbl"));
                self.table(tbl.context("a table without one")?, Some(a), b);
            }
            (What::Group(a, x), What::Group(b, y)) => {
                if x != y {
                    say::inner(place_of(el), *y);
                }
                if a != b {
                    self.tree(el, &a.iter().collect::<Vec<_>>(), &b.iter().collect::<Vec<_>>())?;
                }
            }
            (a, b) if a == b => {}
            _ => bail!("something has become another thing"),
        }
        Ok(())
    }

    /// What everything has: its number, its name, what it shows, and where a press on it goes.
    fn named(&mut self, el: &mut El, was: &Thing, now: &Thing) {
        let Some(nv) = el.els_mut().find(|c| c.local().starts_with("nv")) else { return };
        if was.holder != now.holder {
            let p = nv.need(&["cNvPr", "nvPr"], "p:nvPr");
            match now.holder {
                Some(h) => {
                    p.put(&["ph"], holder(h));
                }
                None => p.drop(&["ph"]),
            }
        }
        let link = match (&was.link, &now.link) {
            (a, b) if a == b => None,
            (_, Some(l)) => Some(Some(self.pen.link("a:hlinkClick", l))),
            _ => Some(None),
        };
        let Some(c) = nv.child_mut("cNvPr") else { return };
        if was.id != now.id {
            c.say("id", now.id.to_string());
            without_mark(c);
        }
        if was.name != now.name {
            c.say("name", &now.name);
        }
        if was.told != now.told {
            c.say_or_not("descr", (!now.told.is_empty()).then_some(&now.told));
        }
        if was.hidden != now.hidden {
            c.say_or_not("hidden", now.hidden.then_some("1"));
        }
        match link {
            Some(Some(l)) => {
                c.put(&["hlinkClick", "hlinkHover", "extLst"], l);
            }
            Some(None) => c.drop(&["hlinkClick"]),
            None => {}
        }
    }

    /// The fill, the line, the shadow and the form, which shapes and pictures have.
    fn drawn(&mut self, sp: &mut El, was: Option<Drawn>, now: &Drawn) {
        if was.as_ref().is_none_or(|w| w.form != now.form) {
            sp.drop(&["custGeom", "prstGeom"]);
            sp.put(DRAWN, say::form(now.form));
        }
        if was.as_ref().map_or(!now.plain, |w| w.fill != now.fill) {
            let f = self.pen.fill(now.fill);
            sp.drop(&FILL.split('|').collect::<Vec<_>>());
            sp.put(DRAWN, f);
        }
        if was.as_ref().map_or(!now.plain && now.line.is_seen(), |w| w.line != now.line) {
            self.pen.line(sp.need(DRAWN, "a:ln"), was.as_ref().map(|w| w.line), now.line);
        }
        if was.as_ref().map_or(!now.plain && now.shadow.is_some(), |w| w.shadow != now.shadow) {
            say::shadow(sp, now.shadow);
        }
    }

    fn shape(&mut self, el: &mut El, was: Option<&Shape>, now: &Shape) {
        const ORDER: &[&str] = &["nvSpPr", "nvCxnSpPr", "spPr", "style", "txBody", "extLst"];
        let sp = el.need(ORDER, "p:spPr");
        self.drawn(sp, was.map(Drawn::shape), &Drawn::shape(now));
        let was_body = was.and_then(|w| w.body.as_ref());
        if let Some(b) = now.body.as_ref().filter(|b| was_body != Some(b)) {
            self.pen.body(el.need(ORDER, "p:txBody"), was_body, b, false);
        }
    }

    fn picture(&mut self, el: &mut El, was: Option<&Picture>, now: &Picture) {
        const ORDER: &[&str] = &["nvPicPr", "blipFill", "spPr", "style", "extLst"];
        const TILE: &[&str] = &["blip", "srcRect", "tile|stretch"];
        if was.is_none_or(|w| w.tile != now.tile) {
            let new = self.pen.tile("p:blipFill", &now.tile);
            match el.child_mut("blipFill").filter(|_| was.is_some_and(|w| w.tile.file == now.tile.file && w.tile.cover == now.tile.cover)) {
                // The same picture: only what is seen of it has changed.
                Some(old) => {
                    old.drop(&["srcRect", "tile", "stretch"]);
                    for e in new.els().filter(|e| !e.is("blip")) {
                        old.put(TILE, e.clone());
                    }
                }
                None => {
                    el.put(ORDER, new);
                }
            }
        }
        let sp = el.need(ORDER, "p:spPr");
        self.drawn(sp, was.map(Drawn::picture), &Drawn::picture(now));
    }

    fn table(&mut self, el: &mut El, was: Option<&Table>, now: &Table) {
        const ORDER: &[&str] = &["tblPr", "tblGrid", "tr"];
        const SAYS: &[&str] = &[FILL, "effectLst|effectDag", "tableStyle|tableStyleId", "extLst"];
        if was.is_none_or(|w| w.flags != now.flags || w.style != now.style) {
            let p = el.need(ORDER, "a:tblPr");
            let (f, w) = (now.flags, was.map(|w| w.flags).unwrap_or_default());
            for (n, now, was) in [
                ("firstRow", f.first_row, w.first_row),
                ("firstCol", f.first_column, w.first_column),
                ("lastRow", f.last_row, w.last_row),
                ("lastCol", f.last_column, w.last_column),
                ("bandRow", f.rows, w.rows),
                ("bandCol", f.columns, w.columns),
            ] {
                if now != was {
                    p.say_or_not(n, now.then_some("1"));
                }
            }
            if was.is_none_or(|w| w.style != now.style) {
                p.drop(&["tableStyle", "tableStyleId"]);
                if let Some(s) = &now.style {
                    let mut id = El::new("a:tableStyleId");
                    id.kids.push(Kid::Raw(iceoff_office::raw::escaped(s).into()));
                    p.put(SAYS, id);
                }
            }
        }
        if was.is_none_or(|w| w.columns != now.columns) {
            let g = el.need(ORDER, "a:tblGrid");
            if g.els().count() == now.columns.len() {
                for (c, w) in g.els_mut().zip(&now.columns) {
                    c.say("w", emu(*w));
                }
            } else {
                g.kids = now.columns.iter().map(|w| Kid::El(El::new("a:gridCol").saying("w", emu(*w)))).collect();
            }
        }
        // Each cell and each row is known by the piece of the file it was read from.
        let mut cells: HashMap<*const u8, &Cell> = HashMap::new();
        let mut rows: HashMap<*const u8, &Row> = HashMap::new();
        for r in was.iter().flat_map(|w| &w.rows) {
            r.raw.iter().for_each(|raw| {
                rows.insert(raw.as_ptr(), r);
            });
            r.cells.iter().filter_map(|c| Some((c.raw.as_ref()?.as_ptr(), &**c))).for_each(|(p, c)| {
                cells.insert(p, c);
            });
        }
        let mut taken = HashSet::new();
        el.drop(&["tr"]);
        for (y, r) in now.rows.iter().enumerate() {
            let own = r.raw.as_ref().and_then(|raw| Some((raw, *rows.get(&raw.as_ptr())?)));
            let first = own.is_none_or(|(raw, _)| taken.insert(raw.as_ptr()));
            if let Some((raw, _)) = own.filter(|(_, was)| first && *was == r) {
                el.kids.push(Kid::Raw(raw.clone()));
                continue;
            }
            let mut tr = own.and_then(|(raw, _)| El::parse(raw)).unwrap_or_else(|| El::new("a:tr"));
            if !first {
                without_mark(&mut tr);
            }
            if own.is_none_or(|(_, w)| w.high != r.high) {
                tr.say("h", emu(r.high));
            }
            let tail: Vec<Kid> = tr.els().filter(|e| e.is("extLst")).cloned().map(Kid::El).collect();
            tr.kids.clear();
            for (x, c) in r.cells.iter().enumerate().take(now.columns.len().max(1)) {
                let was = c.raw.as_ref().and_then(|raw| Some((raw, *cells.get(&raw.as_ptr())?)));
                let new = match was {
                    Some((raw, w)) if w == &**c => Kid::Raw(raw.clone()),
                    was => Kid::El(self.cell(was.and_then(|(raw, w)| Some((El::parse(raw)?, w))), c, now, (y, x))),
                };
                tr.kids.push(new);
            }
            tr.kids.extend(tail);
            el.kids.push(Kid::El(tr));
        }
    }

    fn cell(&mut self, was: Option<(El, &Cell)>, now: &Cell, table: &Table, (y, x): (usize, usize)) -> El {
        const ORDER: &[&str] = &["txBody", "tcPr", "extLst"];
        const SAYS: &[&str] = &["lnL", "lnR", "lnT", "lnB", "lnTlToBr", "lnBlToTr", "cell3D", FILL, "headers", "extLst"];
        let (mut el, was) = was.map_or_else(|| (El::new("a:tc"), None), |(e, w)| (e, Some(w)));
        if was.is_none_or(|w| w.over != now.over || w.under != now.under) {
            el.say_or_not("rowSpan", (now.over.1 > 1).then(|| now.over.1.to_string()));
            el.say_or_not("gridSpan", (now.over.0 > 1).then(|| now.over.0.to_string()));
            // The one that goes over it, and on which side it is.
            let over = now.under.then(|| {
                (0..=y).rev().flat_map(|r| (0..=x).rev().map(move |c| (r, c))).find(|(r, c)| {
                    let o = &table.rows[*r].cells[*c];
                    !o.under && r + usize::from(o.over.1.max(1)) > y && c + usize::from(o.over.0.max(1)) > x
                })
            });
            let over = over.flatten();
            el.say_or_not("hMerge", over.filter(|o| o.1 < x).map(|_| "1"));
            el.say_or_not("vMerge", over.filter(|o| o.0 < y).map(|_| "1"));
        }
        let was_body = was.map(|w| &w.body);
        if was_body != Some(&now.body) || el.child("txBody").is_none() {
            self.pen.body(el.need(ORDER, "a:txBody"), was_body, &now.body, true);
        }
        let p = el.need(ORDER, "a:tcPr");
        say::cell_room(p, was.map(|w| &w.body.room), &now.body.room);
        if was.is_none_or(|w| w.fill != now.fill) {
            match &now.fill {
                Some(f) => {
                    let f = self.pen.fill(f);
                    p.put(SAYS, f);
                }
                None => p.drop(&FILL.split('|').collect::<Vec<_>>()),
            }
        }
        for (i, n) in ["a:lnL", "a:lnR", "a:lnT", "a:lnB"].into_iter().enumerate() {
            let was = was.and_then(|w| w.edges[i].as_ref());
            match &now.edges[i] {
                e if was == e.as_ref() => {}
                Some(l) => self.pen.line(p.need(SAYS, n), was, l),
                None => p.drop(&[&n[2..]]),
            }
        }
        el
    }

    /// Something that no file has yet.
    fn fresh(&mut self, t: &Thing) -> anyhow::Result<El> {
        let named = |kind: &str, own: El, p: Option<&Holder>| {
            let c = El::new("p:cNvPr").saying("id", t.id.to_string()).saying("name", &t.name);
            let p = El::new("p:nvPr").holding(p.map(|h| holder(*h)));
            El::new(kind).holding([c, own, p])
        };
        let bare = Thing { at: t.at, follows: true, holder: t.holder, ..Thing::new(t.id, t.at, t.what.clone()) };
        let bare = Thing { name: t.name.clone(), ..bare };
        let mut el = match &t.what {
            What::Shape(s) => {
                let straight = matches!(&s.form, Form::Named(n, _) if &**n == "line" || n.contains("Connector"));
                let mut el = if straight && s.body.as_ref().is_none_or(Body::is_empty) {
                    El::new("p:cxnSp").holding([named("p:nvCxnSpPr", El::new("p:cNvCxnSpPr"), None)])
                } else {
                    let mut own = El::new("p:cNvSpPr");
                    own.say_or_not("txBox", s.is_text.then_some("1"));
                    if t.holder.is_some() {
                        own = own.holding([El::new("a:spLocks").saying("noGrp", "1")]);
                    }
                    El::new("p:sp").holding([named("p:nvSpPr", own, t.holder.as_ref())])
                };
                let is_line = el.is("cxnSp");
                let s = if is_line { &Shape { body: None, ..s.clone() } } else { s };
                self.shape(&mut el, None, s);
                if t.follows {
                    // Its form is that of its place too.
                    if let Some(sp) = el.child_mut("spPr").filter(|_| s.plain) {
                        sp.drop(&["custGeom", "prstGeom"]);
                    }
                }
                el
            }
            What::Picture(p) => {
                let own = El::new("p:cNvPicPr").holding([El::new("a:picLocks").saying("noChangeAspect", "1")]);
                let mut el = El::new("p:pic").holding([named("p:nvPicPr", own, t.holder.as_ref())]);
                self.picture(&mut el, None, p);
                el
            }
            What::Table(table) => {
                let own = El::new("p:cNvGraphicFramePr").holding([El::new("a:graphicFrameLocks").saying("noGrp", "1")]);
                let mut tbl = El::new("a:tbl").holding([El::new("a:tblPr"), El::new("a:tblGrid")]);
                self.table(&mut tbl, None, table);
                let data = El::new("a:graphicData").saying("uri", "http://schemas.openxmlformats.org/drawingml/2006/table").holding([tbl]);
                El::new("p:graphicFrame").holding([
                    named("p:nvGraphicFramePr", own, t.holder.as_ref()),
                    El::new("p:xfrm"),
                    El::new("a:graphic").holding([data]),
                ])
            }
            What::Group(all, inner) => {
                let mut el = El::new("p:grpSp").holding([named("p:nvGrpSpPr", El::new("p:cNvGrpSpPr"), None), El::new("p:grpSpPr")]);
                say::place(place_of(&mut el), None, t.at);
                say::inner(place_of(&mut el), *inner);
                self.tree(&mut el, &[], &all.iter().collect::<Vec<_>>())?;
                el
            }
            What::Other(all, _) if !all.is_empty() => {
                let mut el = El::new("p:grpSp").holding([named("p:nvGrpSpPr", El::new("p:cNvGrpSpPr"), None), El::new("p:grpSpPr")]);
                say::place(place_of(&mut el), None, t.at);
                say::inner(place_of(&mut el), [0., 0., t.at.w, t.at.h]);
                self.tree(&mut el, &[], &all.iter().collect::<Vec<_>>())?;
                el
            }
            What::Chart(f) => {
                let part = self.pen.store.chart(f)?;
                let id = self.pen.tie("chart", &part);
                let own = El::new("p:cNvGraphicFramePr").holding([El::new("a:graphicFrameLocks").saying("noGrp", "1")]);
                let uri = "http://schemas.openxmlformats.org/drawingml/2006/chart";
                let chart = El::new("c:chart").saying("xmlns:c", uri).saying("r:id", id);
                El::new("p:graphicFrame").holding([
                    named("p:nvGraphicFramePr", own, t.holder.as_ref()),
                    El::new("p:xfrm"),
                    El::new("a:graphic").holding([El::new("a:graphicData").saying("uri", uri).holding([chart])]),
                ])
            }
            What::Other(..) => bail!("{} can't be written anew", t.name),
        };
        self.named(&mut el, &bare, t);
        if !t.follows {
            say::place(place_of(&mut el), None, t.at);
        }
        Ok(el)
    }

    fn page(&mut self, root: &mut El, was: Option<&Page>, now: &Page) -> anyhow::Result<()> {
        let nothing = Page::default();
        let w = was.unwrap_or(&nothing);
        if w.hidden != now.hidden {
            root.say_or_not("show", now.hidden.then_some("0"));
        }
        if w.bare != now.bare {
            root.say_or_not("showMasterSp", now.bare.then_some("0"));
        }
        let c = root.child_mut("cSld").context("a page without anything")?;
        if w.back != now.back {
            match &now.back {
                Some(f) => {
                    let f = if *f == Fill::Group { El::new("a:noFill") } else { self.pen.fill(f) };
                    let bg = El::new("p:bgPr").holding([f, El::new("a:effectLst")]);
                    c.put(&["bg", "spTree", "custDataLst", "controls", "extLst"], El::new("p:bg").holding([bg]));
                }
                None => c.drop(&["bg"]),
            }
        }
        if w.things != now.things || was.is_none() {
            let (was, now): (Vec<&Thing>, Vec<&Thing>) = (w.things.iter().map(|t| &**t).collect(), now.things.iter().map(|t| &**t).collect());
            self.tree(c.child_mut("spTree").context("a page without a tree")?, &was, &now)?;
        }
        Ok(())
    }
}

/// How something is drawn, whatever it is.
struct Drawn<'a> {
    form: &'a Form,
    fill: &'a Fill,
    line: &'a iceoff_slides::Line,
    shadow: Option<&'a iceoff_slides::Shadow>,
    plain: bool,
}

impl<'a> Drawn<'a> {
    fn shape(s: &'a Shape) -> Self {
        Self { fill: &s.fill, form: &s.form, line: &s.line, plain: s.plain, shadow: s.shadow.as_ref() }
    }

    fn picture(p: &'a Picture) -> Self {
        Self { fill: &p.back, form: &p.form, line: &p.line, plain: false, shadow: p.shadow.as_ref() }
    }
}

/// Where a thing says where it is.
fn place_of(el: &mut El) -> &mut El {
    if el.is("graphicFrame") || el.is("contentPart") {
        let name = if el.is("graphicFrame") { "p:xfrm" } else { "p14:xfrm" };
        return el.need(&["nvGraphicFramePr|nvContentPartPr", "xfrm", "graphic"], name);
    }
    let name = if el.is("grpSp") { "p:grpSpPr" } else { "p:spPr" };
    el.need(&["nvSpPr|nvPicPr|nvCxnSpPr|nvGrpSpPr", "blipFill", "spPr|grpSpPr", "style", "txBody"], name).need(DRAWN, "a:xfrm")
}

/// All numbers of things on a page, with how many paragraphs each has.
fn numbers(el: &El, to: &mut HashMap<String, usize>) {
    for e in el.els() {
        if let Some(id) = e.els().find(|c| c.local().starts_with("nv")).and_then(|n| n.child("cNvPr")).and_then(|c| c.said("id")) {
            to.insert(id.to_owned(), e.child("txBody").map_or(0, |b| b.els().filter(|p| p.is("p")).count()));
        }
        numbers(e, to);
    }
}

/// What moves what isn't there any more is taken away.
fn timing(root: &mut El, ids: &HashMap<String, usize>) {
    let is_gone = |e: &El| {
        e.is("spTgt") && {
            let paras = e.said("spid").and_then(|i| ids.get(i));
            let from = e.child("txEl").and_then(|t| t.child("pRg")).and_then(|r| r.said("st")).and_then(|s| s.parse::<usize>().ok());
            paras.is_none_or(|n| from.is_some_and(|f| f >= *n))
        }
    };
    fn any(e: &El, f: &dyn Fn(&El) -> bool) -> bool {
        f(e) || e.els().any(|e| any(e, f))
    }
    /// Whether anything is left of it.
    fn clean(e: &mut El, is_gone: &dyn Fn(&El) -> bool) -> bool {
        if !any(e, is_gone) {
            return true;
        }
        let Some(c) = e.child_mut("cTn") else { return false };
        if c.said("presetClass").is_some() || c.els().filter(|k| !k.is("childTnLst")).any(|k| any(k, is_gone)) {
            return false;
        }
        let Some(all) = c.child_mut("childTnLst") else { return false };
        all.kids.retain_mut(|k| if let Kid::El(e) = k { clean(e, is_gone) } else { true });
        all.els().next().is_some()
    }
    let Some(t) = root.child_mut("timing") else { return };
    if !any(t, &is_gone) && !any(t, &|e| e.said("spid").is_some_and(|i| !ids.contains_key(i))) {
        return;
    }
    let stays = match t.child_mut("tnLst") {
        Some(l) => {
            l.kids.retain_mut(|k| if let Kid::El(e) = k { clean(e, &is_gone) } else { true });
            l.els().next().is_some()
        }
        None => false,
    };
    if let Some(b) = t.child_mut("bldLst") {
        b.kids.retain(|k| if let Kid::El(e) = k { e.said("spid").is_none_or(|i| ids.contains_key(i)) } else { true });
        if b.els().next().is_none() {
            t.drop(&["bldLst"]);
        }
    }
    if !stays {
        root.drop(&["timing"]);
    }
}

/// To which group of pages each belongs, when some have been moved: those that still follow each other keep theirs, and one that was carried
/// elsewhere goes with the one before it.
fn sections(was: &[Option<usize>]) -> Vec<usize> {
    let known: Vec<(usize, usize)> = was.iter().enumerate().filter_map(|(i, s)| Some((i, (*s)?))).collect();
    let mut best: Vec<(usize, Option<usize>)> = vec![];
    for (i, (_, s)) in known.iter().enumerate() {
        let before = (0..i).filter(|j| known[*j].1 <= *s).max_by_key(|j| best[*j].0);
        best.push((before.map_or(0, |b| best[b].0) + 1, before));
    }
    let mut keeps = HashSet::new();
    let mut at = (0..best.len()).max_by_key(|i| best[*i].0);
    while let Some(i) = at {
        keeps.insert(known[i].0);
        at = best[i].1;
    }
    let mut last = keeps.iter().min().and_then(|i| was[*i]).unwrap_or(0);
    was.iter()
        .enumerate()
        .map(|(i, s)| {
            if let Some(s) = s.filter(|_| keeps.contains(&i)) {
                last = s;
            }
            last
        })
        .collect()
}

/// Where all pages are.
struct Pages<'a> {
    parts: HashMap<u32, String>,
    numbers: HashMap<String, u32>,
    /// Those that are gone, by their part.
    lost: HashMap<&'a str, u32>,
}

impl Power {
    /// The file with all that is new. Pages and things that nobody touched are copied to the letter.
    pub fn save(&self, deck: &Deck) -> anyhow::Result<Vec<u8>> {
        let mut store = Store::new(&self.package);
        let old: HashMap<u32, &Arc<Page>> = self.was.pages.iter().map(|p| (p.id, p)).collect();
        let by_part: HashMap<&str, &Arc<Page>> = self.was.pages.iter().filter_map(|p| Some((&**p.part.as_ref()?, p))).collect();
        // Those that stay where they are, and then the rest.
        let in_place = |p: &Page| old.get(&p.id).filter(|o| o.part.is_some() && o.part == p.part).copied();
        let mut parts: HashMap<u32, String> = HashMap::new();
        for p in &deck.pages {
            if let Some(part) = in_place(p).and_then(|_| p.part.as_ref())
                && parts.insert(p.id, part.to_string()).is_some()
            {
                bail!("two pages with one number");
            }
        }
        for p in deck.pages.iter().filter(|p| in_place(p).is_none()) {
            let part = match p.part.as_deref().filter(|p| by_part.contains_key(p)).and_then(|p| store.copy(p)) {
                Some(copy) => copy,
                None => {
                    let part = store.free("ppt/slides/slide1.xml");
                    store.is(&part, &format!("{KIND}.slide+xml"));
                    // The name is taken from here on.
                    store.put(&part, vec![]);
                    part
                }
            };
            if parts.insert(p.id, part).is_some() {
                bail!("two pages with one number");
            }
        }
        let mut left: Vec<String> = vec![];
        let lost: HashMap<&str, u32> =
            self.was.pages.iter().filter(|p| !deck.pages.iter().any(|n| n.id == p.id)).filter_map(|p| Some((&**p.part.as_ref()?, p.id))).collect();
        let numbers: HashMap<String, u32> = self
            .was
            .pages
            .iter()
            .filter_map(|p| Some((p.part.as_ref()?.to_string(), p.id)))
            .chain(parts.iter().map(|(i, p)| (p.clone(), *i)))
            .collect();
        let all = Pages { lost, numbers, parts };
        for p in &deck.pages {
            let part = &all.parts[&p.id];
            let own = in_place(p);
            if own.is_some_and(|o| Arc::ptr_eq(o, p) || **o == **p)
                && (all.lost.is_empty() || !store.ties(part).all.iter().any(|r| all.lost.contains_key(&*r.to)))
            {
                continue;
            }
            let was = own.or_else(|| p.part.as_deref().and_then(|p| by_part.get(p)).copied());
            self.page(&mut store, deck, p, was, &all, &mut left).with_context(|| format!("page {}", p.id))?;
        }
        self.pages(&mut store, deck, &all.parts, &mut left)?;
        // It is dressed otherwise now.
        if let Some(look) = crate::look(deck).filter(|l| crate::look(&self.was).is_some_and(|w| w.name != l.name)) {
            let clothes = crate::clothes(deck, look).context("a look without its parts")?;
            for (part, text) in clothes
                .into_iter()
                .filter(|(p, _)| ["ppt/theme/", "ppt/slideMasters/slideMaster", "ppt/slideLayouts/slideLayout"].iter().any(|d| p.starts_with(d)))
            {
                store.put(part, text.into_bytes());
            }
        }
        if store.is_same() {
            return Ok(self.package.file().to_vec());
        }
        store.file(&left)
    }

    fn page(&self, store: &mut Store, deck: &Deck, now: &Page, was: Option<&Arc<Page>>, all: &Pages, left: &mut Vec<String>) -> anyhow::Result<()> {
        let Pages { lost, numbers: numbers_of, parts } = all;
        let part = &parts[&now.id];
        let text = store.text(part).filter(|t| !t.is_empty()).unwrap_or_else(|| EMPTY.to_owned());
        let mut root = El::parse(&text).context("a page that can't be read")?;
        let is_copy = was.is_none_or(|w| w.id != now.id);
        if is_copy {
            without_mark(&mut root);
        }
        let mut before = HashSet::new();
        used(&root, &mut before);
        let ties = store.ties(part);
        let pages = |id: u32| parts.get(&id).cloned();
        let ids = |p: &str| numbers_of.get(p).copied();
        let mut pen = Pen { numbers: &ids, pages: &pages, part: part.clone(), store, ties };
        let layout = deck.layouts.get(now.layout).context("a page without a layout")?;
        if was.is_none_or(|w| w.layout != now.layout) {
            let old: Vec<String> = pen.ties.all.iter().filter(|r| r.kind.ends_with("/slideLayout")).map(|r| r.id.clone()).collect();
            pen.ties.drop(&old.iter().map(String::as_str).collect::<Vec<_>>());
            pen.tie("slideLayout", &layout.part);
        }
        let mut own = HashSet::new();
        was.iter().flat_map(|w| &w.things).for_each(|t| origins(std::slice::from_ref(&**t), &mut own));
        let mut sheet = Sheet { own, pen: &mut pen, taken: HashSet::new() };
        sheet.page(&mut root, was.map(|w| &**w), now)?;
        let taken = sheet.taken;
        // What was copied as it stands is looked into from here on.
        let mut root = El::parse(&root.write()).context("a page that can't be read again")?;
        let mut there = HashMap::new();
        numbers(&root, &mut there);
        timing(&mut root, &there);
        let nothing = Page::default();
        let w = was.map_or(&nothing, |w| &**w);
        if w.come != now.come {
            shown::come(&mut root, now.come);
        }
        if w.steps != now.steps {
            let mut shapes = HashSet::new();
            root.each(&mut |e| {
                if e.is("sp") {
                    shapes.extend(e.child("nvSpPr").and_then(|n| n.child("cNvPr")).and_then(|c| c.said("id")?.parse::<u32>().ok()));
                }
            });
            shown::steps(&mut root, &now.steps, &shapes);
        }
        if w.notes != now.notes {
            shown::notes(pen.store, part, &mut pen.ties, &self.part, &now.notes)?;
        }
        root.without(&|e| (e.is("stCxn") || e.is("endCxn")) && e.said("id").is_some_and(|i| !there.contains_key(i)));
        // A link goes nowhere when its page is gone.
        let gone: HashSet<&str> = pen.ties.all.iter().filter(|r| lost.contains_key(&*r.to)).map(|r| r.id.as_str()).collect();
        let known: HashSet<&str> = pen.ties.all.iter().map(|r| r.id.as_str()).collect();
        let is_bad = |e: &El| {
            e.says.iter().any(|(n, v)| {
                n.contains(':') && !n.starts_with("xml") && !v.is_empty() && {
                    gone.contains(v.as_str()) || n.starts_with("r:") && !known.contains(v.as_str()) && !before.contains(v)
                }
            })
        };
        root.without(&|e| matches!(e.local(), "hlinkClick" | "hlinkHover" | "hlinkMouseOver" | "snd") && is_bad(e));
        let mut after = HashSet::new();
        used(&root, &mut after);
        let mut drop: Vec<String> = before.difference(&after).filter(|i| pen.ties.get(i).is_some()).cloned().collect();
        // Nobody names the part in which a diagram is drawn.
        for t in was.iter().flat_map(|w| &w.things) {
            t.each(&mut |t| {
                for o in t.origin.iter().filter(|o| !taken.contains(&Arc::as_ptr(o))) {
                    drop.extend(o.ties.iter().filter(|t| t.kind.ends_with("/diagramDrawing")).map(|t| t.id.to_string()));
                }
            });
        }
        drop.extend(pen.ties.all.iter().filter(|r| lost.contains_key(&*r.to)).map(|r| r.id.clone()));
        left.extend(drop.iter().filter_map(|i| pen.ties.get(i)).filter(|r| !r.outside).map(|r| r.to.clone()));
        pen.ties.drop(&drop.iter().map(String::as_str).collect::<Vec<_>>());
        let ties = pen.ties;
        store.put_xml(part, root)?;
        store.put_ties(part, &ties);
        Ok(())
    }

    /// The list of all pages in their order.
    fn pages(&self, store: &mut Store, deck: &Deck, parts: &HashMap<u32, String>, left: &mut Vec<String>) -> anyhow::Result<()> {
        let ids = |d: &Deck| d.pages.iter().map(|p| p.id).collect::<Vec<_>>();
        if ids(deck) == ids(&self.was) {
            return Ok(());
        }
        let mut root = store.text(&self.part).as_deref().and_then(El::parse).context("no presentation in it")?;
        let mut ties: Relations = store.ties(&self.part);
        const ORDER: &[&str] = &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz"];
        let list = root.need(ORDER, "p:sldIdLst");
        let mut had: HashMap<u32, El> = HashMap::new();
        let mut unknown = vec![];
        for k in std::mem::take(&mut list.kids) {
            let Kid::El(e) = k else { continue };
            match e.said("id").and_then(|i| i.parse::<u32>().ok()).filter(|i| self.was.pages.iter().any(|p| p.id == *i)) {
                Some(id) => {
                    had.insert(id, e);
                }
                None => unknown.push(Kid::El(e)),
            }
        }
        for p in &deck.pages {
            let el = had.remove(&p.id).unwrap_or_else(|| {
                let part = &parts[&p.id];
                let id = ties.add("slide", part, &way(&self.part, part), false);
                El::new("p:sldId").saying("id", p.id.to_string()).saying("r:id", id)
            });
            list.kids.push(Kid::El(el));
        }
        list.kids.extend(unknown);
        // Those that are gone, and whatever names them.
        let name = |e: &El| e.says.iter().find(|(n, _)| n.contains(':') && n.ends_with(":id")).map(|(_, v)| v.clone());
        let gone: Vec<String> = had.values().filter_map(name).collect();
        left.extend(gone.iter().filter_map(|g| ties.get(g)).map(|r| r.to.clone()));
        ties.drop(&gone.iter().map(String::as_str).collect::<Vec<_>>());
        if let Some(shows) = root.child_mut("custShowLst") {
            shows.without(&|e| e.is("sld") && name(e).is_some_and(|n| gone.contains(&n)));
        }
        root.each(&mut |e| {
            if !e.is("sectionLst") {
                return;
            }
            let mut of: HashMap<u32, usize> = HashMap::new();
            for (i, s) in e.els().filter(|s| s.is("section")).enumerate() {
                let all = s.child("sldIdLst").into_iter().flat_map(El::els).filter_map(|p| p.said("id")?.parse().ok());
                all.for_each(|p| {
                    of.insert(p, i);
                });
            }
            let now = sections(&deck.pages.iter().map(|p| of.get(&p.id).copied()).collect::<Vec<_>>());
            for (i, s) in e.els_mut().filter(|s| s.is("section")).enumerate() {
                let mark = s.name.split_once(':').map_or("p14", |n| n.0).to_owned();
                let list = s.need(&["sldIdLst", "extLst"], &format!("{mark}:sldIdLst"));
                let own = deck.pages.iter().zip(&now).filter(|(_, n)| **n == i);
                list.kids = own.map(|(p, _)| Kid::El(El::new(&format!("{mark}:sldId")).saying("id", p.id.to_string()))).collect();
            }
        });
        store.put_xml(&self.part, root)?;
        store.put_ties(&self.part, &ties);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::sections;

    #[test]
    fn a_page_carried_elsewhere_goes_with_those_beside_it() {
        assert_eq!(sections(&[Some(0), Some(0), None, Some(1)]), [0, 0, 0, 1]);
        assert_eq!(sections(&[Some(2), Some(0), Some(0), Some(1), Some(2)]), [0, 0, 0, 1, 2]);
        assert_eq!(sections(&[None, Some(1), Some(1), Some(0), Some(1)]), [1; 5]);
        assert_eq!(sections(&[]), [0; 0]);
    }
}
