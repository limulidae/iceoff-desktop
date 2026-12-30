//! Showing a presentation: on the whole screen for those who watch, and beside it a window for whoever speaks.

mod carry;
mod hall;
mod play;
mod speaker;

use std::rc::Rc;

use gpui::{
    Action, AnyElement, App, AppContext, Bounds, ContentMask, CursorHideMode, DisplayId, Entity, IntoElement, KeyBinding, KeyBindingContextPredicate,
    ParentElement, Pixels, PlatformDisplay, SharedString, Styled, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowHandle,
    WindowOptions, canvas, div, point, prelude::*, px, size,
};
use iceoff_slides::{Affine, Deck};

use super::leaf;
use super::paint::Easel;
use carry::{Carried, Dry};
use play::{At, Layer, Play};

pub use play::Over;

/// What the keys and buttons do while a presentation is shown.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(no_json)]
pub enum Walk {
    Next,
    Back,
    Enter,
    First,
    Last,
    Cover {
        white: bool,
    },
    /// All pages, to choose one.
    All,
    Speaker,
    Closer(i8),
    Leave,
}

/// How somebody wants it shown.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(no_json)]
pub enum Present {
    All,
    Here,
    /// In a window, with that of whoever speaks beside it.
    Inside,
}

/// Where the two windows are.
#[derive(Clone, Default)]
struct Rooms {
    hall: Option<WindowHandle<hall::Hall>>,
    speaker: Option<WindowHandle<speaker::Speaker>>,
}

/// One presentation that is shown, as long as this is held.
pub struct Show {
    pub play: Entity<Play>,
    rooms: Rc<std::cell::RefCell<Rooms>>,
    _awake: iceoff_awake::Awake,
}

pub fn keys(cx: &App) -> Vec<KeyBinding> {
    let hall = KeyBindingContextPredicate::parse("Hall").ok().map(Rc::new);
    [
        ("right", Walk::Next),
        ("down", Walk::Next),
        ("space", Walk::Next),
        ("pagedown", Walk::Next),
        ("n", Walk::Next),
        ("enter", Walk::Enter),
        ("left", Walk::Back),
        ("up", Walk::Back),
        ("pageup", Walk::Back),
        ("backspace", Walk::Back),
        ("p", Walk::Back),
        ("home", Walk::First),
        ("end", Walk::Last),
        ("b", Walk::Cover { white: false }),
        (".", Walk::Cover { white: false }),
        ("w", Walk::Cover { white: true }),
        (",", Walk::Cover { white: true }),
        ("g", Walk::All),
        ("tab", Walk::All),
        ("/", Walk::All),
        ("s", Walk::Speaker),
        ("+", Walk::Closer(1)),
        ("=", Walk::Closer(1)),
        ("shift-=", Walk::Closer(1)),
        ("-", Walk::Closer(-1)),
        ("escape", Walk::Leave),
    ]
    .into_iter()
    .filter_map(|(key, what)| KeyBinding::load(key, Box::new(what), hall.clone(), false, None, cx).ok())
    .collect()
}

type Screen = Rc<dyn PlatformDisplay>;

/// The one this window is on, and another one.
fn screens(window: &Window, cx: &App) -> (Option<Screen>, Option<Screen>) {
    let own = window.display(cx).or_else(|| cx.primary_display());
    let other = cx.displays().into_iter().find(|d| own.as_ref().is_some_and(|o| o.id() != d.id()));
    (own, other)
}

/// Two windows beside each other: the one that is shared, and that of whoever speaks.
fn beside(all: Option<Bounds<Pixels>>, (w, h): (f32, f32)) -> (Bounds<Pixels>, Bounds<Pixels>) {
    const GAP: f32 = 16.;
    let all = all.unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(860.))));
    let (wide, high) = (f32::from(all.size.width), f32::from(all.size.height));
    let own = (wide * 0.44).max(720.).min(wide - 2. * GAP);
    let left = (wide - own - 3. * GAP).max(480.);
    let tall = (left * h / w.max(1.) + crate::look::BAR).min(high - 2. * GAP);
    let at = |x: f32, y: f32| all.origin + point(px(x), px(y));
    let hall = Bounds::new(at(GAP, GAP), size(px(left), px(tall)));
    (hall, Bounds::new(at(wide - own - GAP, GAP), size(px(own), px((own * 0.72).max(480.).min(high - 2. * GAP)))))
}

/// Whether a window can be told on which screen it opens.
fn can_choose() -> bool {
    !(cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()))
}

impl Show {
    /// `inside` shows it in a window, as one wants it in a call, where only that window is shared.
    pub fn start(deck: Deck, page: usize, name: String, inside: bool, window: &Window, cx: &mut App) -> Self {
        let play = cx.new(|_| Play::new(deck, page, name));
        let rooms = Rc::new(std::cell::RefCell::new(Rooms::default()));
        let (own, other) = screens(window, cx);
        cx.set_cursor_hide_mode(CursorHideMode::OnTypingAndAction);
        let show = Self { _awake: iceoff_awake::stay_awake(), play, rooms };
        let to = other.as_ref().or(own.as_ref()).map(|d| (d.id(), d.bounds()));
        if inside {
            let (hall, speaker) = beside(own.as_ref().map(|d| d.visible_bounds()), show.play.read(cx).deck.size);
            let id = own.map(|d| d.id());
            show.open_hall(id.map(|i| (i, hall)), true, cx);
            show.open_speaker(id.map(|i| (i, speaker)), true, cx);
        } else {
            show.open_hall(to, false, cx);
            if other.is_some() {
                show.open_speaker(own.map(|d| (d.id(), d.visible_bounds())), can_choose(), cx);
            }
        }
        show
    }

    fn open_hall(&self, on: Option<(DisplayId, Bounds<Pixels>)>, inside: bool, cx: &mut App) {
        let (play, rooms) = (self.play.clone(), self.rooms.clone());
        let bounds = match on {
            Some((_, b)) => b,
            None => Bounds::centered(None, size(px(960.), px(540. + crate::look::BAR)), cx),
        };
        let whole = !inside && !cfg!(target_os = "macos");
        let options = WindowOptions {
            app_id: Some("ai.iceoff.iceoff".into()),
            display_id: on.map(|o| o.0),
            titlebar: inside.then(|| bar(crate::words::show())),
            window_bounds: Some(if whole { WindowBounds::Fullscreen(bounds) } else { WindowBounds::Windowed(bounds) }),
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(320.), px(220.))),
            ..WindowOptions::default()
        };
        let shown = self.clone_rooms();
        let opened = cx.open_window(options, move |window, cx| {
            if !inside && cfg!(target_os = "macos") {
                // Without the long flight to a desktop of its own, and the other screens stay as they are.
                window.toggle_simple_fullscreen();
            }
            window.activate_window();
            cx.new(|cx| hall::Hall::new(play, shown, inside, window, cx))
        });
        cx.spawn(async move |_| {
            rooms.borrow_mut().hall = opened.await.ok();
        })
        .detach();
    }

    fn clone_rooms(&self) -> Rc<std::cell::RefCell<Rooms>> {
        self.rooms.clone()
    }

    fn open_speaker(&self, on: Option<(DisplayId, Bounds<Pixels>)>, large: bool, cx: &mut App) {
        open_speaker(&self.play, &self.rooms, on, large, cx);
    }
}

fn bar(title: &str) -> TitlebarOptions {
    TitlebarOptions { appears_transparent: true, title: Some(title.to_owned().into()), traffic_light_position: Some(point(px(18.), px(17.))) }
}

fn open_speaker(play: &Entity<Play>, rooms: &Rc<std::cell::RefCell<Rooms>>, on: Option<(DisplayId, Bounds<Pixels>)>, large: bool, cx: &mut App) {
    if let Some(w) = rooms.borrow().speaker
        && w.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    let bounds = match (on, large) {
        (Some((_, b)), true) => b,
        _ => Bounds::centered(on.map(|o| o.0), size(px(1120.), px(720.)), cx),
    };
    let options = WindowOptions {
        app_id: Some("ai.iceoff.iceoff".into()),
        display_id: on.map(|o| o.0),
        titlebar: Some(bar(crate::words::speaker())),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(720.), px(480.))),
        ..WindowOptions::default()
    };
    let (play, rooms) = (play.clone(), rooms.clone());
    let shared = rooms.clone();
    let opened = cx.open_window(options, move |window, cx| {
        window.activate_window();
        cx.new(|cx| speaker::Speaker::new(play, shared, window, cx))
    });
    cx.spawn(async move |_| {
        rooms.borrow_mut().speaker = opened.await.ok();
    })
    .detach();
}

/// The two windows change places.
fn swap(play: &Entity<Play>, rooms: &Rc<std::cell::RefCell<Rooms>>, cx: &mut App) {
    let (Some(hall), Some(speaker)) = (rooms.borrow().hall, rooms.borrow().speaker) else { return };
    let on = |window: &Window, cx: &App| window.display(cx).map(|d| (d.id(), d.bounds(), d.visible_bounds()));
    let (Ok(a), Ok(b)) = (hall.update(cx, |_, w, cx| on(w, cx)), speaker.update(cx, |_, w, cx| on(w, cx))) else { return };
    let (Some(a), Some(b)) = (a, b) else { return };
    if a.0 == b.0 {
        return;
    }
    let _ = hall.update(cx, |_, w, _| w.remove_window());
    let _ = speaker.update(cx, |_, w, _| w.remove_window());
    rooms.replace(Rooms::default());
    let show = Show { _awake: iceoff_awake::stay_awake(), play: play.clone(), rooms: rooms.clone() };
    show.open_hall(Some((b.0, b.1)), false, cx);
    show.open_speaker(Some((a.0, a.2)), true, cx);
}

/// Where a page of some size lies within bounds, as large as it can be.
fn fit(size: (f32, f32), b: Bounds<Pixels>, dense: f32) -> Affine {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let k = (w / size.0.max(1.)).min(h / size.1.max(1.)).max(1e-3);
    let whole = |v: f32| (v * dense).round() / dense;
    let (x, y) = (f32::from(b.origin.x) + (w - size.0 * k) / 2., f32::from(b.origin.y) + (h - size.1 * k) / 2.);
    Affine::scaled(k, k).then(Affine::moved(whole(x), whole(y)))
}

pub fn area([x, y, w, h]: [f32; 4]) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

fn paint(deck: &Deck, easel: &Easel, l: &Layer, zoom: Affine, b: Bounds<Pixels>, window: &mut Window) {
    let dense = window.scale_factor();
    let base = fit(deck.size, b, dense);
    let (w, h) = deck.size;
    let page = &deck.pages[l.page];
    let by = base.back().then(l.to).then(Affine::moved(l.by.0 * w, l.by.1 * h)).then(base).then(zoom);
    let is_still = l.to == Affine::default() && l.by == (0., 0.) && zoom == Affine::default();
    let [x, y, r, d] = l.seen;
    let seen = area(base.then(zoom).around([x * w, y * h, (r - x) * w, (d - y) * h]));
    window.with_content_mask(Some(ContentMask { bounds: seen.intersect(&b) }), |window| {
        let mut brush = leaf::brush(easel, deck, page, l.page, dense);
        let mut all = |c: &mut dyn crate::canvas::Canvas| {
            if l.ground {
                brush.under(deck, page, base, c);
            }
            for p in &l.all {
                (brush.bare, brush.only) = (p.bare, p.only.clone());
                brush.thing(&page.things[p.nth], base, None, c);
            }
        };
        if is_still { all(window) } else { all(&mut Carried { by, to: window }) }
    });
}

/// Pictures of a page that is not seen yet are made beforehand, so that it is all there when it comes.
fn prepare(deck: &Deck, easel: &Rc<Easel>, at: At, b: Bounds<Pixels>, window: &Window, cx: &mut App) {
    let l = Layer::whole(deck, at);
    let dense = window.scale_factor();
    let base = fit(deck.size, b, dense);
    let page = &deck.pages[at.0];
    let was = std::mem::replace(&mut easel.pots.borrow_mut().at_once, false);
    let brush = leaf::brush(easel, deck, page, at.0, dense);
    let mut dry = Dry(window);
    brush.under(deck, page, base, &mut dry);
    l.all.iter().for_each(|p| brush.thing(&page.things[p.nth], base, None, &mut dry));
    easel.pots.borrow_mut().at_once = was;
    fetch(easel, None, cx);
}

/// Makes what is wanted beside everything else, and has the view painted again when it is there.
fn fetch(easel: &Rc<Easel>, view: Option<gpui::EntityId>, cx: &mut App) {
    let jobs = std::mem::take(&mut easel.pots.borrow_mut().wanted);
    for job in jobs {
        let made = cx.background_spawn(async move { job.done() });
        let easel = easel.clone();
        cx.spawn(async move |cx| {
            let made = made.await;
            easel.pots.borrow_mut().put(made);
            if let Some(v) = view {
                cx.update(|cx| cx.notify(v));
            }
        })
        .detach();
    }
}

/// Some layers of pages, one over the other, in as much room as there is.
fn scene(deck: &std::sync::Arc<Deck>, easel: &Rc<Easel>, layers: Vec<Layer>, zoom: Affine) -> AnyElement {
    let all = layers.into_iter().map(|l| {
        let (deck, easel, alpha) = (deck.clone(), easel.clone(), l.alpha);
        let drawing = canvas(|_, _, _| {}, move |b, (), window, _| paint(&deck, &easel, &l, zoom, b, window));
        div().absolute().inset_0().when(alpha < 0.999, |d| d.opacity(alpha)).child(drawing.size_full())
    });
    div().relative().size_full().children(all).into_any_element()
}

/// All a page has, small.
fn small(deck: &std::sync::Arc<Deck>, easel: &Rc<Easel>, page: usize, view: gpui::EntityId) -> impl Styled + IntoElement {
    let (deck, easel) = (deck.clone(), easel.clone());
    canvas(
        |_, _, _| {},
        move |b, (), window, cx| {
            // Those that are not in sight cost nothing.
            if !window.content_mask().bounds.intersects(&b) {
                return;
            }
            let l = Layer::whole(&deck, (page, usize::MAX));
            paint(&deck, &easel, &l, Affine::default(), b, window);
            fetch(&easel, Some(view), cx);
        },
    )
}

/// A time as `12:05`, or `1:02:05`.
fn clock(seconds: u64) -> SharedString {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }.into()
}
