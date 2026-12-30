//! The page in the middle of the window: painted, with what is chosen on it, and the mouse over it.

use gpui::{
    App, Bounds, ContentMask, CursorStyle, Element, ElementId, ElementInputHandler, Entity, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Window, fill, point, px,
    relative, rgb, size, white,
};
use iceoff_slides::{Affine, Body, Colour, Fill, Form, Look, Mod, Page, Para, Place, Role, Spot, Step, Thing, What};

use super::scene::{self, find, frame};
use super::stage::{Grip, Hold, Stage, Told};
use super::text::Text;
use crate::canvas::{Canvas, hsla};
use crate::words;
use crate::writer::Do;

pub struct Sheet {
    pub stage: Entity<Stage>,
}

const TURN: f32 = 26.;

/// An end of a straight line can go anywhere.
pub fn is_straight(t: &Thing) -> bool {
    matches!(&t.what, What::Shape(s) if matches!(&s.form, Form::Named(n, _) if matches!(&**n, "line" | "straightConnector1")))
}

/// Where it can be pulled.
pub fn grips(t: &Thing) -> Vec<Grip> {
    if is_straight(t) {
        let side = |o: bool| if o { 1 } else { -1 };
        let (x, y) = (side(t.at.over.0), side(t.at.over.1));
        return vec![(x, y), (-x, -y)];
    }
    let all = [(-1, -1), (1, -1), (1, 1), (-1, 1), (0, -1), (1, 0), (0, 1), (-1, 0)];
    let corners = if matches!(t.what, What::Picture(_) | What::Group(..)) { 4 } else { 8 };
    all[..corners].to_vec()
}

fn upright(at: Place) -> Affine {
    Place { over: (false, false), ..at }.affine()
}

pub fn grip_at(at: Place, to: Affine, (x, y): Grip) -> (f32, f32) {
    upright(at).then(to).at(at.w * (f32::from(x) + 1.) / 2., at.h * (f32::from(y) + 1.) / 2.)
}

pub fn can_turn(t: &Thing) -> bool {
    !is_straight(t) && matches!(t.what, What::Shape(_) | What::Picture(_) | What::Group(..))
}

/// The knob by which something is turned, over the middle of its upper side.
pub fn turn_at(at: Place, to: Affine) -> (f32, f32) {
    upright(at).then(to).at(at.w / 2., -TURN / to.size().max(1e-3))
}

/// The caret has the colour of the letters it writes, which is the one that is seen where it stands.
fn caret_ink(s: &Stage) -> Option<Hsla> {
    let ink = match s.look()?.ink {
        Some(Fill::Solid(c)) => c.ink(&s.deck.palette(s.now()?)),
        _ => return None,
    };
    Some(hsla(iceoff_slides::Ink { a: 1., ..ink }))
}

fn guide_ink() -> Hsla {
    rgb(0xd6_409f).into()
}

/// What stands in a place as long as nobody has written there.
fn ghost(role: Role) -> &'static str {
    match role {
        Role::Title | Role::MainTitle => words::title(),
        Role::Subtitle => words::subtitle(),
        Role::Picture => words::picture(),
        _ => words::content(),
    }
}

fn pointer((x, y): Grip, turn: f32) -> CursorStyle {
    // The arrows on the mouse go the way the side does, also on something that is turned.
    let way = (f32::from(y).atan2(f32::from(x)).to_degrees() + turn).rem_euclid(180.);
    match way {
        w if !(22.5..157.5).contains(&w) => CursorStyle::ResizeLeftRight,
        w if w < 67.5 => CursorStyle::ResizeUpLeftDownRight,
        w if w < 112.5 => CursorStyle::ResizeUpDown,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Sheet {
    fn ghosts(s: &Stage, page: &Page, to: Affine, window: &mut Window) {
        let Some(brush) = s.brush(window) else { return };
        let writing = s.seat();
        for t in page.things.iter().filter(|t| t.is_waiting() && Some(t.id) != writing) {
            let (Some(h), Some(b)) = (t.holder, t.body()) else { continue };
            if h.role.is_foot() {
                continue;
            }
            let base = b.look_of(&b.paras[0], &Look::default());
            let ink = match base.ink {
                Some(Fill::Solid(c)) => c,
                _ => iceoff_slides::Slot::Text.into(),
            };
            let faint = Colour { mods: ink.mods.iter().copied().chain([(Mod::AlphaMod, 0.34)]).collect(), ..ink };
            let para = Para { level: b.paras[0].level, ..Para::with(ghost(h.role), Look { ink: Some(Fill::Solid(faint)), ..Look::default() }) };
            let b = Body { paras: vec![para.into()], raw: None, ..b.clone() };
            let text = Text::new(&b, scene::room(t, t.at), &brush.ground, window);
            let by = brush.to_words(&text, &b, t.at, to);
            brush.put(&text, by, window);
        }
    }

    /// A frame, with some white on both sides of it, so that it is seen on any colour.
    fn outline(at: Place, to: Affine, wide: f32, ink: Hsla, window: &mut Window) {
        let steps = at.affine().then(to).steps(&frame(at.w, at.h));
        window.path(&steps, Some(px(wide + 1.5)), white().opacity(0.6));
        window.path(&steps, Some(px(wide)), ink);
    }

    fn over(s: &Stage, page: &Page, to: Affine, window: &mut Window) {
        let light = s.light;
        // What the mouse is over, unless it is chosen already.
        if let Some(h) = s.hover.as_ref().filter(|_| s.hold.is_none()) {
            let id = h.target.path[0];
            let writes = s.seat() == Some(id);
            if let Some(t) = page.thing(id).filter(|t| !s.picked.contains(&id) && !writes && !scene_is_ground(t, s)) {
                Self::outline(t.at, to, 1.5, light.accent.opacity(0.55), window);
            }
        }
        if let Some(t) = &s.typing {
            let path = if s.writes_source() { s.seat().map(|id| vec![id]).unwrap_or_default() } else { t.target.path.clone() };
            if let Some(seen) = find(page, &path, to).filter(|_| !path.is_empty()) {
                Self::outline(seen.at, seen.to, 1., light.accent.opacity(0.75), window);
            }
            let words = s.brush(window).and_then(|b| {
                let (w, at) = s.seated(&b, t.head, window)?;
                let range = t.range();
                let areas: Vec<Vec<Step>> = s.covered(&b, &range, window).into_iter().map(|(by, a)| by.then_box(a)).collect();
                let caret = (range.start == range.end).then(|| {
                    let (x, y, h) = w.text.caret(at);
                    let wide = 1.6 / w.by.size().max(1e-3);
                    w.by.then_box([x - wide / 2., y, wide, h])
                });
                let made = t.making.as_ref().map(|(p, r)| {
                    let line = |[x, y, w, h]: [f32; 4]| [x, y + h * 0.92, w, h * 0.05];
                    let all = s.covered(&b, &(Spot::new(*p, r.start)..Spot::new(*p, r.end)), window);
                    all.into_iter().map(|(by, a)| by.then_box(line(a))).collect::<Vec<_>>()
                });
                Some((areas, caret, made.unwrap_or_default()))
            });
            if let Some((areas, caret, made)) = words {
                for a in areas {
                    window.path(&a, None, light.selection);
                }
                for m in made {
                    window.path(&m, None, light.accent);
                }
                if let Some(c) = caret.filter(|_| s.focus.is_focused(window)) {
                    window.path(&c, None, caret_ink(s).unwrap_or(light.accent));
                }
            }
        }
        if s.has_looks() {
            Self::looks(s, window);
        }
        let one = s.one().filter(|_| s.typing.is_none()).map(|t| t.id);
        let card = s.picked_card();
        if let Some([x, y, w, h]) = card {
            Self::outline(Place::new(x, y, w, h), to, 1.5, light.accent, window);
        }
        for t in page.things.iter().filter(|t| card.is_none() && s.picked.contains(&t.id)) {
            Self::outline(t.at, to, 1.5, light.accent, window);
            if Some(t.id) != one || matches!(s.hold, Some(Hold::Move { .. })) {
                continue;
            }
            if can_turn(t) {
                let (x, y) = turn_at(t.at, to);
                let from = grip_at(t.at, to, (0, -1));
                let line = [Step::Go(from.0, from.1), Step::Line(x, y)];
                window.path(&line, Some(px(2.5)), white().opacity(0.6));
                window.path(&line, Some(px(1.)), light.accent);
                window.paint_quad(knob(x, y, 5., light.accent));
            }
            for g in grips(t) {
                let (x, y) = grip_at(t.at, to, g);
                window.paint_quad(knob(x, y, 4.5, light.accent));
            }
        }
        for g in &s.guides {
            let (a, b) = if g.upright { ((g.at, g.from), (g.at, g.to)) } else { ((g.from, g.at), (g.to, g.at)) };
            let (a, b) = (to.at(a.0, a.1), to.at(b.0, b.1));
            let (w, h) = if g.upright { (1., b.1 - a.1) } else { (b.0 - a.0, 1.) };
            window.paint_quad(fill(Bounds::new(point(px(a.0.round()), px(a.1.round())), size(px(w), px(h))), guide_ink()));
        }
        if let Some(Hold::Box { from, to: end, .. }) = &s.hold {
            let (a, b) = (to.at(from.0.min(end.0), from.1.min(end.1)), to.at(from.0.max(end.0), from.1.max(end.1)));
            let area = Bounds::new(point(px(a.0), px(a.1)), size(px(b.0 - a.0), px(b.1 - a.1)));
            window.paint_quad(fill(area, light.selection.opacity(0.5)).border_widths(px(1.)).border_color(light.accent));
        }
    }

    /// The other ways the page could be drawn, small, under it.
    fn looks(s: &Stage, window: &mut Window) {
        let all = s.looks(window);
        let light = s.light;
        for (b, l) in s.shelf(all.len()).into_iter().zip(&all) {
            let over = b.contains(&s.mouse);
            if l.is_now || over {
                let ring = Bounds::new(b.origin - point(px(4.), px(4.)), b.size + size(px(8.), px(8.)));
                let ink = if l.is_now { light.accent } else { light.accent.opacity(0.4) };
                window.paint_quad(fill(ring, gpui::transparent_black()).corner_radii(px(6.)).border_widths(px(2.)).border_color(ink));
            }
            window.paint_quad(fill(Bounds::new(b.origin - point(px(1.), px(1.)), b.size + size(px(2.), px(2.))), light.line));
            let k = f32::from(b.size.width) / s.deck.size.0.max(1.);
            let to = Affine::scaled(k, k).then(Affine::moved(b.origin.x.into(), b.origin.y.into()));
            window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
                super::leaf::brush(&s.easel, &s.deck, &l.page, s.page, window.scale_factor()).page(&s.deck, &l.page, to, window);
            });
        }
    }

    fn cursor(s: &Stage, p: Point<Pixels>) -> CursorStyle {
        match &s.hold {
            Some(Hold::Move { .. } | Hold::Card { .. }) => return CursorStyle::ClosedHand,
            Some(Hold::Size { grip, was, .. }) => return pointer(*grip, was.turn),
            Some(Hold::Turn { .. }) => return CursorStyle::ClosedHand,
            Some(Hold::Letters) => return CursorStyle::IBeam,
            Some(Hold::Box { .. }) => return CursorStyle::Arrow,
            _ => {}
        }
        if let (Some(g), Some(t)) = (s.grip(p), s.one()) {
            return pointer(g, t.at.turn);
        }
        if s.is_on_turn(p) {
            return CursorStyle::OpenHand;
        }
        match &s.hover {
            Some(h) if h.words => CursorStyle::IBeam,
            Some(_) => CursorStyle::OpenHand,
            None => CursorStyle::Arrow,
        }
    }

    fn hear(&self, hitbox: &Hitbox, window: &mut Window, cx: &App) {
        let cursor = Self::cursor(self.stage.read(cx), window.mouse_position());
        window.set_cursor_style(cursor, hitbox);
        let (stage, own) = (self.stage.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || !own.is_hovered(window) {
                return;
            }
            stage.update(cx, |s, cx| match e.button {
                MouseButton::Left => {
                    window.prevent_default();
                    s.press(e.position, e.click_count, e.modifiers.shift || e.modifiers.secondary(cx), window, cx);
                }
                MouseButton::Right => {
                    window.focus(&s.focus.clone(), cx);
                    let hit = s.hit(e.position, window);
                    let writes = |h: &scene::Hit| s.is_in(&h.target);
                    match hit {
                        Some(h) if writes(&h) => {}
                        Some(h) if s.picked.contains(&h.target.path[0]) => {}
                        // Rows and columns are a matter of the cell the mouse is in.
                        Some(h) if h.target.cell.is_some() => s.write_in(h.target, Some(e.position), window, cx),
                        Some(h) => s.pick(h.target.path[0], false, cx),
                        None => s.act(&Do::Leave, window, cx),
                    }
                    cx.emit(Told::Menu(e.position));
                }
                _ => {}
            });
            cx.stop_propagation();
        });
        let (stage, own) = (self.stage.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            stage.update(cx, |s, cx| {
                if s.hold.is_some() && !matches!(s.hold, Some(Hold::Page { .. })) {
                    if e.dragging() {
                        s.drag(e.position, e.modifiers.shift, e.modifiers.alt, window, cx);
                    } else {
                        s.let_go(e.position, window, cx);
                    }
                    return;
                }
                let hover = if own.is_hovered(window) { s.hit(e.position, window) } else { None };
                let near = |p: Point<Pixels>| p.y > s.view.bottom() - px(90.) && s.view.contains(&p);
                let shelf = near(e.position) || near(s.mouse);
                s.mouse = e.position;
                if hover != s.hover || !s.picked.is_empty() || shelf {
                    s.hover = hover;
                    cx.notify();
                }
            });
        });
        let stage = self.stage.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase.bubble() && e.button == MouseButton::Left && stage.read(cx).hold.is_some() {
                stage.update(cx, |s, cx| s.let_go(e.position, window, cx));
            }
        });
        let (stage, own) = (self.stage.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
            if !phase.bubble() || !own.is_hovered(window) {
                return;
            }
            stage.update(cx, |s, cx| {
                let d = e.delta.pixel_delta(px(40.));
                s.wheel(e.position, (d.x.into(), d.y.into()), e.modifiers.secondary(cx), cx);
            });
            cx.stop_propagation();
        });
    }
}

/// What fills the page is not framed each time the mouse is over it.
fn scene_is_ground(t: &Thing, s: &Stage) -> bool {
    super::stage::is_wide(t.at, s.deck.size)
}

fn knob(x: f32, y: f32, r: f32, ink: Hsla) -> gpui::PaintQuad {
    let area = Bounds::new(point(px(x - r), px(y - r)), size(px(2. * r), px(2. * r)));
    fill(area, gpui::white()).corner_radii(px(r)).border_widths(px(1.5)).border_color(ink)
}

trait Boxes {
    fn then_box(self, b: [f32; 4]) -> Vec<Step>;
}

impl Boxes for Affine {
    /// A box where this leads to.
    fn then_box(self, [x, y, w, h]: [f32; 4]) -> Vec<Step> {
        Affine::moved(x, y).then(self).steps(&frame(w, h))
    }
}

impl Element for Sheet {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.stage.update(cx, |s, _| s.view = bounds);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.stage.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.stage.clone()), cx);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let s = self.stage.read(cx);
            // Before the AI had changed it, for as long as that is asked for.
            let was = if s.peeks { s.was() } else { None };
            let Some(page) = was.clone().or_else(|| s.now().cloned()) else { return };
            let to = s.to();
            let (w, h) = s.deck.size;
            let sheet = super::paint::bounds(to, Place::new(0., 0., w, h));
            let shadow =
                gpui::BoxShadow { blur_radius: px(18.), color: s.light.shadow, inset: false, offset: point(px(0.), px(3.)), spread_radius: px(0.) };
            window.paint_drop_shadows(sheet, gpui::Corners::default(), &[shadow]);
            window.with_content_mask(Some(ContentMask { bounds: sheet }), |window| {
                if let Some(b) = s.brush(window) {
                    b.page(&s.deck, &page, to, window);
                }
                Self::ghosts(s, &page, to, window);
            });
            if was.is_none() {
                Self::over(s, &page, to, window);
            }
        });
        self.stage.update(cx, |s, cx| s.make_pots(cx));
        self.hear(hitbox, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_go_the_way_the_side_does() {
        assert_eq!(pointer((1, 0), 0.), CursorStyle::ResizeLeftRight);
        assert_eq!(pointer((0, 1), 0.), CursorStyle::ResizeUpDown);
        assert_eq!(pointer((1, 1), 0.), CursorStyle::ResizeUpLeftDownRight);
        assert_eq!(pointer((1, 0), 90.), CursorStyle::ResizeUpDown);
    }
}
