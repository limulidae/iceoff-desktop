//! Charts on a page, as whoever made them has dressed them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Window, point, px};
use iceoff_calc::{Format, Value};
use iceoff_chart::Side;
use iceoff_chart::dressed::{Dress, Letters, Made, Piece, Tools, draw};
use iceoff_slides::{Affine, Body, Figure, Fill, Levels, Line, Look, Para, Place, Room, Shade, Step};

use super::paint::Brush;
use super::text::{Page, Text};
use crate::canvas::Canvas;
use crate::set::At;

/// A chart, ready to be painted in its own measure.
pub struct Laid {
    figure: Arc<Figure>,
    page: Page,
    size: (f32, f32),
    pub made: Made<Fill>,
    words: Vec<Option<Rc<Text>>>,
}

#[derive(Default)]
pub struct Charts(HashMap<usize, Rc<Laid>>);

fn one_line(text: &str, l: &Letters<Fill>, face: Option<&Arc<str>>, page: &Page, window: &Window) -> Text {
    let look =
        Look { bold: Some(l.bold), ink: Some(l.ink.clone()), italic: Some(l.italic), latin: face.cloned(), size: Some(l.size), ..Look::default() };
    let room = Room { pad: [0.; 4], wraps: false, ..Room::default() };
    Text::new(&Body::new(vec![Para::with(text, look)], room, Arc::new(Levels::default())), [0., 0., 9000., 0.], page, window)
}

fn write(code: Option<&str>, v: f64) -> String {
    match code.filter(|c| *c != "General") {
        Some(c) => Format::read(c).show(&Value::Number(v), 11).text.trim().to_owned(),
        // What a computer has reckoned is not always as round as it was meant.
        None => iceoff_calc::general((v * 1e10).round() / 1e10, 10),
    }
}

fn lay(f: &Arc<Figure>, d: &Dress<Fill>, size: (f32, f32), page: &Page, window: &Window) -> Laid {
    // The words, their size, and whether they are heavy or slanted.
    type Key = (String, u32, bool, bool);
    type Set = HashMap<Key, Vec<(Fill, Rc<Text>)>>;
    let set: RefCell<Set> = RefCell::default();
    let line = |text: &str, l: &Letters<Fill>| -> Rc<Text> {
        let key = (text.to_owned(), l.size.to_bits(), l.bold, l.italic);
        let mut set = set.borrow_mut();
        let own = set.entry(key).or_default();
        if let Some(t) = own.iter().find(|t| t.0 == l.ink) {
            return t.1.clone();
        }
        let made = Rc::new(one_line(text, l, f.face.as_ref(), page, window));
        own.push((l.ink.clone(), made.clone()));
        made
    };
    let tools = Tools { wide: &|t, l| if t.is_empty() { 0. } else { line(t, l).wide }, write: &write };
    let made = draw(&f.graph.chart, d, size, &tools);
    let words = made.pieces.iter().map(|p| match p {
        Piece::Words { text, letters, .. } => Some(line(text, letters)),
        _ => None,
    });
    let words = words.collect();
    Laid { figure: f.clone(), made, page: page.clone(), size, words }
}

impl Charts {
    pub fn get(&mut self, f: &Arc<Figure>, d: &Dress<Fill>, size: (f32, f32), page: &Page, window: &Window) -> Rc<Laid> {
        let key = Arc::as_ptr(f) as usize;
        let same =
            |l: &&Rc<Laid>| Arc::ptr_eq(&l.figure, f) && l.size == size && Arc::ptr_eq(&l.page.theme, &page.theme) && l.page.palette == page.palette;
        if let Some(l) = self.0.get(&key).filter(same) {
            return l.clone();
        }
        if self.0.len() > 64 {
            self.0.clear();
        }
        let made = Rc::new(lay(f, d, size, page, window));
        self.0.insert(key, made.clone());
        made
    }
}

impl Brush<'_> {
    pub fn dressed(&self, f: &Arc<Figure>, d: &Dress<Fill>, at: Place, own: Affine, canvas: &mut dyn Canvas) {
        let laid = self.easel.charts.borrow_mut().get(f, d, (at.w, at.h), &self.ground, canvas.window());
        for (piece, words) in laid.made.pieces.iter().zip(&laid.words) {
            match (piece, words) {
                (Piece::Fill(steps, fill), _) => {
                    let [l, t, r, b] = iceoff_slides::bounds(steps).unwrap_or_default();
                    self.fill(&own.steps(steps), fill, Shade::Plain, Affine::moved(l, t).then(own), (r - l, b - t), canvas);
                }
                (Piece::Shade(steps, by), _) => {
                    let ink = if *by < 0. { gpui::white().opacity(-by) } else { gpui::black().opacity(*by) };
                    canvas.path(&own.steps(steps), None, ink);
                }
                (Piece::Line(steps, s), _) => {
                    let steps: Vec<Step> = if s.dash.is_empty() {
                        steps.clone()
                    } else {
                        iceoff_slides::dashed(steps, &s.dash.iter().map(|d| d * s.wide.max(0.75)).collect::<Vec<_>>())
                    };
                    let line = Line { fill: s.ink.clone(), wide: s.wide, ..Line::default() };
                    self.line(&own.steps(&steps), &line, own, (at.w, at.h), own, canvas);
                }
                (Piece::Words { at: (x, y), side, angle, .. }, Some(t)) => {
                    let left = match side {
                        Side::Left => 0.,
                        Side::Middle => -t.wide / 2.,
                        Side::Right => -t.wide,
                    };
                    let by = Affine::moved(left, -t.high / 2.).then(Affine::turned(*angle)).then(Affine::moved(*x, *y)).then(own);
                    if by.is_plain() {
                        let [k, .., x, y] = by.0;
                        t.paint(At { origin: point(px(x), px(y)), zoom: k }, canvas);
                    } else {
                        canvas.turned(by, &mut |c| t.paint(At::plain(point(px(0.), px(0.))), c));
                    }
                }
                _ => {}
            }
        }
        if let Some(t) = &f.over {
            self.thing_at(t, Place::new(0., 0., at.w, at.h), own, None, canvas);
        }
    }
}
