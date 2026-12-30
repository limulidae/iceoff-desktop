//! The ways in which a page can be drawn. Each of them is given what the page says, and puts it on paper.

use iceoff_slides::{Align, Anchor, Colour, Fill, Form, Mod, Shape, Step};

use crate::hand::{Hand, Says, Style};
use crate::icons::{self, Icon};
use crate::sense::{Kind, Num, Point, Talk, is_wide, length};

pub fn draw(kind: Kind, t: &Talk, h: &mut Hand) {
    match kind {
        Kind::Cards => cards(t, h),
        Kind::Steps => steps(t, h),
        Kind::Timeline => timeline(t, h),
        Kind::Trend => trend(t, h),
        Kind::Ranking => ranking(t, h),
        Kind::Metrics => metrics(t, h),
        Kind::Parts => parts(t, h),
        Kind::Versus => versus(t, h),
        Kind::People => people(t, h),
        Kind::Figure => figure(t, h),
        Kind::Statement => statement(t, h),
        Kind::Quote => quote(t, h),
        Kind::List => list(t, h),
    }
}

fn head(p: &Point) -> Says {
    Says { para: p.para, range: p.head.clone() }
}

fn rest(p: &Point) -> Option<Says> {
    p.rest.clone().map(|range| Says { para: p.para, range })
}

fn whole(p: &Point) -> Says {
    Says { para: p.para, range: p.all.clone() }
}

fn subs<'a>(t: &'a Talk, p: &'a Point) -> impl Iterator<Item = Says> + 'a {
    p.subs.iter().map(|s| Says { para: *s, range: 0..t.paras[*s].len() })
}

fn icons_of(t: &Talk) -> Vec<Option<&'static Icon>> {
    let more: Vec<String> = t.points.iter().map(|p| p.subs.iter().map(|s| t.paras[*s].as_str()).collect::<Vec<_>>().join(" ")).collect();
    let said: Vec<(&str, String)> = (0..t.points.len()).map(|i| (t.head(i), format!("{} {}", t.rest(i), more[i]))).collect();
    let mut made = icons::choose(&said.iter().map(|(h, r)| (*h, r.as_str())).collect::<Vec<_>>());
    for i in 0..made.len() {
        if made[i].is_none()
            && let Some(icon) = t.points[i].num.as_ref().and_then(|n| icons::for_unit(&n.of))
            && made.iter().flatten().all(|o| o.name != icon.name)
        {
            made[i] = Some(icon);
        }
    }
    made
}

/// Rather no icons than one without. What somebody has only begun to write may still find its own.
fn have_all(t: &Talk, icons: &[Option<&'static Icon>]) -> bool {
    icons.iter().any(Option::is_some) && icons.iter().zip(&t.points).all(|(i, p)| i.is_some() || length(&t.paras[p.para][p.all.clone()]) < 2.)
}

const TEXT: [f32; 10] = [24., 22., 21., 20., 18., 17., 16., 15., 14., 13.];

/// How the words of one card stand below each other: its heading, what is said of it, and the points under it.
struct Stack {
    head: Style,
    rest: Style,
    gap: f32,
}

impl Stack {
    fn new(size: f32, ink: &Colour, soft: &Colour) -> Self {
        Self { gap: size * 0.4, head: Style::new(size * 1.22, ink.clone()).bold(), rest: Style { lines: 1.22, ..Style::new(size, soft.clone()) } }
    }

    fn high(&self, h: &Hand, t: &Talk, p: &Point, wide: f32) -> f32 {
        let mut y = h.high(&head(p), &self.head, wide);
        if let Some(r) = rest(p) {
            y += self.gap + h.high(&r, &self.rest, wide);
        }
        for s in subs(t, p) {
            y += self.gap + h.high(&s, &self.rest, wide - self.rest.size);
        }
        y
    }

    /// Whether no word is so long that it would have to be cut.
    fn whole(&self, h: &Hand, t: &Talk, p: &Point, wide: f32) -> bool {
        let ok = |s: &Says, style: &Style, wide: f32| {
            let words = h.text(s).split(|c: char| c.is_whitespace() || is_wide(c)).filter(|w| w.len() > 5);
            words.max_by_key(|w| w.len()).is_none_or(|w| h.wide_of(w, style) <= wide)
        };
        ok(&head(p), &self.head, wide)
            && rest(p).is_none_or(|r| ok(&r, &self.rest, wide))
            && subs(t, p).all(|s| ok(&s, &self.rest, wide - self.rest.size))
    }

    /// Puts them there, and says how far down they go.
    fn put(&self, h: &mut Hand, t: &Talk, p: &Point, [x, y, w]: [f32; 3], dot: &Colour) -> f32 {
        let mut y = y;
        let high = h.high(&head(p), &self.head, w);
        h.says('a', &head(p), &self.head, [x, y, w, high]);
        y += high;
        if let Some(r) = rest(p) {
            y += self.gap;
            let high = h.high(&r, &self.rest, w);
            h.says('b', &r, &self.rest, [x, y, w, high]);
            y += high;
        }
        for (i, s) in subs(t, p).enumerate() {
            y += self.gap;
            let (size, left) = (self.rest.size, self.rest.size);
            let high = h.high(&s, &self.rest, w - left);
            let d = size * 0.34;
            h.shape(&format!("{}d{i}", p.para), "ellipse", Fill::Solid(dot.clone()), [x, y + size * 0.74 - d / 2., d, d]);
            h.says('s', &s, &self.rest, [x + left, y, w - left, high]);
            y += high;
        }
        y
    }
}

/// How many beside each other, and how many rows.
fn grid(n: usize, wide: bool) -> (usize, usize) {
    let across = match n {
        0..=3 => n.max(1),
        4 if wide => 2,
        4 => 4,
        5 | 6 => 3,
        _ => 4,
    };
    (across, n.div_ceil(across))
}

fn cards(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let said = t.points.iter().map(|p| length(&t.paras[p.para]) + subs(t, p).map(|s| length(h.text(&s))).sum::<f32>()).fold(0., f32::max);
    let (across, rows) = grid(n, said > 34. || t.points.iter().any(|p| length(&t.paras[p.para][p.head.clone()]) > 11.) || w < 640. * u);
    let gap = 18. * u;
    let (cw, ch) = ((w - gap * (across as f32 - 1.)) / across as f32, (all - gap * (rows as f32 - 1.)) / rows as f32);
    let icons = icons_of(t);
    let has_icons = have_all(t, &icons);
    let pad = if rows > 1 { 18. } else { 24. } * u;
    // Beside the words where cards lie, above them where they stand.
    let lies = cw > ch * 1.45;
    let tile = if lies && !has_icons {
        4. * u
    } else if lies {
        (ch * 0.36).clamp(46. * u, 72. * u)
    } else if ch > 260. * u {
        (cw * 0.34).clamp(64. * u, 92. * u)
    } else {
        46. * u
    };
    let (ink, soft) = (Hand::ink(), Hand::soft());
    let room = |size: f32| if lies { cw - pad * 2. - tile - 16. * u } else { cw - pad * 2. - size * 0.01 };
    let above = if has_icons && !lies {
        tile + 24. * u
    } else if lies {
        0.
    } else {
        22. * u
    };
    let size = h.fit(&TEXT, &|s| {
        let k = Stack::new(s, &ink, &soft);
        t.points.iter().all(|p| k.high(h, t, p, room(s)) + above <= ch - pad * 2. && k.whole(h, t, p, room(s)))
    });
    let k = Stack::new(size, &ink, &soft);
    let most = t.points.iter().map(|p| k.high(h, t, p, room(size))).fold(0., f32::max);
    // Cards are as high as they need to be, and never look lost on the page.
    let need = most + above + pad * 2.;
    let ch = need
        .max(
            ch * if !has_icons && rows == 1 {
                0.52
            } else if rows == 1 {
                0.86
            } else {
                0.92
            },
        )
        .min(ch);
    // Low ones stand nearer to the middle.
    let y = y + (all - ch * rows as f32 - gap * (rows as f32 - 1.)) * if has_icons { 0. } else { 0.34 };
    for (i, p) in t.points.iter().enumerate() {
        let (cx, cy) = (x + (i % across) as f32 * (cw + gap), y + (i / across) as f32 * (ch + gap));
        // The last row fills its width too.
        let last = n - (i / across) * across;
        let (cx, cw) = if last < across {
            let own = (w - gap * (last as f32 - 1.)) / last as f32;
            (x + (i % across) as f32 * (own + gap), own)
        } else {
            (cx, cw)
        };
        let leads = t.strong == Some(i);
        let c = h.accent(0);
        let on = h.over(&c);
        h.panel(&format!("{}p", p.para), if leads { h.lit(0) } else { Fill::Solid(h.tint(0)) }, 14. * u, [cx, cy, cw, ch]);
        let k = if leads { Stack::new(size, &on, &on.clone().with(Mod::Alpha, 0.82)) } else { Stack::new(size, &ink, &soft) };
        let accent = if leads { on.clone() } else { c.clone() };
        let behind = if leads { on.clone().with(Mod::Alpha, 0.24) } else { h.faded(0, 0.22) };
        if lies {
            let wide = cw - pad * 2. - tile - 16. * u;
            let high = k.high(h, t, p, wide);
            let top = cy + (ch - high) / 2.;
            if !has_icons {
                h.panel(&format!("{}e", p.para), Fill::Solid(accent.clone()), 2. * u, [cx + pad, top + 3. * u, tile, (high - 6. * u).max(tile)]);
            } else if let Some(icon) = icons[i] {
                h.icon(&p.para.to_string(), icon, &accent, &behind, [cx + pad, cy + (ch - tile) / 2., tile, tile]);
            }
            k.put(h, t, p, [cx + pad + tile + 16. * u, top, wide], &accent);
        } else {
            if let Some(icon) = icons[i].filter(|_| has_icons) {
                h.icon(&p.para.to_string(), icon, &accent, &behind, [cx + pad - tile * 0.06, cy + pad, tile, tile]);
            }
            if !has_icons {
                h.panel(&format!("{}e", p.para), Fill::Solid(accent.clone()), 2. * u, [cx + pad, cy + pad + 4. * u, 30. * u, 4. * u]);
            }
            let top = if has_icons { cy + ch - pad - most } else { cy + pad };
            k.put(h, t, p, [cx + pad, top.max(cy + pad + above), cw - pad * 2.], &accent);
        }
    }
}

fn steps(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let nf = n as f32;
    let icons = icons_of(t);
    let has_icons = have_all(t, &icons);
    let point = 24. * u;
    let gap = 6. * u;
    let cw = (w - gap * (nf - 1.)) / nf;
    let pad = 22. * u;
    let wide = cw - pad * 2. - point * 0.4;
    let white = h.over(&h.accent(0));
    let soft = white.clone().with(Mod::Alpha, 0.84);
    // One colour of letters can be read on all of them.
    let is_pale = white.ink(&h.paper.palette).light() < 0.5;
    let (from, by) = match (is_pale, h.is_dark()) {
        (false, _) => (1., 0.42),
        (true, true) => (0.8, 0.36),
        (true, false) => (1., 0.2),
    };
    let tile = (cw * 0.28).clamp(46. * u, 76. * u);
    let top = 54. * u + if has_icons { tile + 20. * u } else { 0. };
    let size = h.fit(&TEXT, &|s| {
        t.points.iter().all(|p| {
            let k = Stack::new(s, &white, &soft);
            k.high(h, t, p, wide) + top + pad * 2. <= all && k.whole(h, t, p, wide)
        })
    });
    let k = Stack::new(size, &white, &soft);
    let most = t.points.iter().map(|p| k.high(h, t, p, wide)).fold(0., f32::max);
    let ch = (most + top + pad * 2.).max(all * 0.84).min(all);
    for (i, p) in t.points.iter().enumerate() {
        let cx = x + i as f32 * (cw + gap);
        let (l, r) = (cx, cx + cw);
        let (up, down, mid) = (y, y + ch, y + ch / 2.);
        // Each goes into the next.
        let mut s = vec![Step::Go(l, up), Step::Line(r, up), Step::Line(r + point, mid), Step::Line(r, down), Step::Line(l, down)];
        if i > 0 {
            s.push(Step::Line(l + point, mid));
        }
        if i + 1 == n {
            s = vec![Step::Go(l, up), Step::Line(r, up), Step::Line(r, down), Step::Line(l, down), Step::Line(l + point, mid)];
        }
        s.push(Step::Close);
        // Deeper from one to the next.
        let deep = if n > 1 { i as f32 / (nf - 1.) } else { 0. };
        let fill = h.accent(0).with(Mod::LumMod, from - by * deep);
        let white = h.over(&fill);
        let soft = white.clone().with(Mod::Alpha, 0.84);
        let k = Stack::new(size, &white, &soft);
        h.drawn(&format!("{}p", p.para), Fill::Solid(fill), &s);
        let left = l + pad + if i > 0 { point * 0.8 } else { 0. };
        h.puts(&format!("{}c", p.para), &(i + 1).to_string(), &Style::new(36. * u, white.clone()).bold(), [left, y + pad - 6. * u, wide, 44. * u]);
        if let Some(icon) = icons[i].filter(|_| has_icons) {
            h.icon(&p.para.to_string(), icon, &white, &white.clone().with(Mod::Alpha, 0.26), [left - 3. * u, y + pad + 48. * u, tile, tile]);
        }
        let at = y + (ch - pad - most).max(pad + top);
        k.put(h, t, p, [left, at, wide], &white);
    }
}

fn timeline(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let nf = n as f32;
    let at: Vec<f64> = t.points.iter().map(|p| p.when.map_or(0., |w| w.at)).collect();
    // A year that begins again: 11 月, 1 月.
    let mut days = at.clone();
    for i in 1..n {
        while days[i] < days[i - 1]
            && days[i] + 365.25 > days[i - 1]
            && t.points[i].when.is_some_and(|w| w.kind == crate::sense::Clock::Day)
            && days[i] < 400. + days[i - 1]
        {
            days[i] += 365.25;
        }
    }
    let real = days.windows(2).all(|d| d[1] > d[0]);
    // Above and below in turns, so that each has the room of two.
    let turns = n > 3;
    let slot = if turns { w / (nf + 1.) * 2. } else { w / nf };
    let wide = slot - 22. * u;
    let ends = (x + 9. * u, x + w - if turns { wide.min(slot) * 0.55 } else { wide });
    let least = (ends.1 - ends.0) / (nf - 1.).max(1.) * if turns { 0.62 } else { 0.86 };
    let mut xs: Vec<f32> = (0..n)
        .map(|i| {
            let part = if real { ((days[i] - days[0]) / (days[n - 1] - days[0]).max(1e-9)) as f32 } else { i as f32 / (nf - 1.).max(1.) };
            ends.0 + (ends.1 - ends.0) * part
        })
        .collect();
    // True distances, but never so little that words have no room.
    for _ in 0..60 {
        for i in 1..n {
            let d = xs[i] - xs[i - 1];
            if d < least {
                let by = (least - d) / 2.;
                if i > 1 {
                    xs[i - 1] -= by
                } else {
                    xs[i] += by
                }
                if i + 1 < n { xs[i] += by } else { xs[i - 1] -= by }
            }
        }
        xs[0] = ends.0;
        xs[n - 1] = ends.1;
    }
    let ink = h.word(0);
    let half = if turns { all / 2. - 26. * u } else { all * 0.62 };
    let styles = |s: f32| {
        let text = Style { lines: 1.2, ..Style::new(s, Hand::ink()) };
        (Style::new(s * 1.55, ink.clone()).bold(), text.clone(), Style { ink: Hand::soft(), size: s * 0.88, ..text })
    };
    // As far as the next one on the same side.
    let room = |i: usize| if turns { (xs.get(i + 2).map_or(x + w + 9. * u, |n| n - 16. * u) - xs[i]).min(wide) } else { wide };
    let high = |h: &Hand, i: usize, s: f32| {
        let (day, text, small) = styles(s);
        let p = &t.points[i];
        let mut all = h.high(&head(p), &day, room(i)) + rest(p).map_or(0., |r| 4. * u + h.high(&r, &text, room(i)));
        for s in subs(t, p) {
            all += 4. * u + h.high(&s, &small, room(i));
        }
        all
    };
    let size = h.fit(&[25., 24., 23., 22., 21., 20., 19., 18., 17., 16., 15., 14., 13.], &|s| {
        (0..n).all(|i| high(h, i, s) <= half && h.measure(&head(&t.points[i]), &styles(s).0, 1e4).0 <= room(i))
    });
    let (day, text, small) = styles(size);
    let line = if turns { y + all / 2. } else { y + 40. * u };
    let last = xs[n - 1];
    h.panel("track", Fill::Solid(h.faded(0, 0.25)), 2. * u, [x, line - 2. * u, w, 4. * u]);
    h.panel("way", Fill::Solid(ink.clone()), 2. * u, [x, line - 2. * u, last - x, 4. * u]);
    let strong = t.strong.unwrap_or(n - 1);
    for (i, p) in t.points.iter().enumerate() {
        let r = if i == strong { 11. } else { 8. } * u;
        if i == strong {
            let o = r * 1.9;
            h.shape(&format!("{}o", p.para), "ellipse", Fill::Solid(h.faded(0, 0.22)), [xs[i] - o, line - o, o * 2., o * 2.]);
        }
        h.shape(&format!("{}p", p.para), "ellipse", Fill::Solid(ink.clone()), [xs[i] - r, line - r, r * 2., r * 2.]);
        let up = turns && i % 2 == 0;
        let (left, wide) = (xs[i] - 9. * u, room(i));
        let own = high(h, i, size);
        let mut top = if up { line - 26. * u - own } else { line + 26. * u };
        if turns {
            let (a, b) = if up { (line - 26. * u, line - 12. * u) } else { (line + 12. * u, line + 26. * u) };
            h.line(&format!("{}l", p.para), 1.2 * u, h.faded(0, 0.45), (xs[i], a), (xs[i], b));
        }
        let mut put = |h: &mut Hand, piece: char, s: &Says, style: &Style| {
            let high = h.high(s, style, wide);
            h.says(piece, s, style, [left, top, wide, high]);
            top += high + 4. * u;
        };
        put(h, 'a', &head(p), &day);
        if let Some(r) = rest(p) {
            put(h, 'b', &r, &text);
        }
        for s in subs(t, p) {
            put(h, 's', &s, &small);
        }
    }
}

/// Which words say the number, and which what it is.
fn sides<'a>(t: &Talk, p: &'a Point) -> Option<(Says, Option<Says>, &'a Num)> {
    let n = p.num.as_ref()?;
    let number = n.all();
    let pure = |r: &std::ops::Range<usize>| number.start <= r.start + 1 && number.end + 1 >= r.end;
    if pure(&p.head) {
        return Some((head(p), rest(p), n));
    }
    if let Some(r) = p.rest.as_ref().filter(|r| pure(r)) {
        return Some((Says { para: p.para, range: r.clone() }, Some(head(p)), n));
    }
    // The number is what it ends with, so it needs no saying twice.
    before(t, p).map(|l| (Says { para: p.para, range: number }, Some(l), n))
}

fn ranking(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let most = t.points.iter().filter_map(|p| p.num.as_ref()).map(|n| n.value).fold(0., f64::max).max(1e-9);
    let top = t.points.iter().position(|p| p.num.as_ref().is_some_and(|n| n.value == most));
    let strong = t.strong.or(top);
    let row = (all / n as f32).min(88. * u);
    let bar = row * 0.62;
    let size = (bar * 0.46).clamp(14. * u, 23. * u);
    let name = Style::new(size, Hand::ink()).at(Align::Left, Anchor::Middle);
    let sides: Vec<_> = t.points.iter().map(|p| sides(t, p)).collect();
    let label = |i: usize| match &sides[i] {
        Some((_, Some(l), _)) => l.clone(),
        _ => whole(&t.points[i]),
    };
    let wide = (0..n).map(|i| h.measure(&label(i), &name, w * 0.36).0).fold(0., f32::max) + 20. * u;
    let value = Style::new(size * 1.2, Hand::ink()).bold().at(Align::Left, Anchor::Middle);
    let right = (0..n)
        .filter_map(|i| t.points[i].num.as_ref().map(|m| h.measure(&Says { para: t.points[i].para, range: m.all() }, &value, 1e4).0))
        .fold(0., f32::max)
        + 22. * u;
    let (left, long) = (x + wide, w - wide - right);
    h.line("axis", 1.2 * u, Hand::hair(), (left, y), (left, y + row * n as f32));
    for (i, p) in t.points.iter().enumerate() {
        let cy = y + row * (i as f32 + 0.5);
        let Some(m) = &p.num else {
            h.says('a', &whole(p), &name, [x, cy - row / 2., w, row]);
            continue;
        };
        let is = Some(i) == strong;
        let long = (long * (m.value / most) as f32).max(3. * u);
        let fill = if is { h.lit(0) } else { Fill::Solid(h.faded(0, 0.3)) };
        let form = Form::Named("round2SameRect".into(), vec![("adj1".into(), 14_000.), ("adj2".into(), 0.)]);
        // Lying: its round end is the far one.
        h.put(&format!("{}p", p.para), Shape { fill, form, ..Shape::default() }, [left + long / 2. - bar / 2., cy - long / 2., bar, long]);
        if let Some(b) = h.made.last_mut() {
            b.at.turn = 90.;
        }
        h.says(if sides[i].as_ref().is_some_and(|s| s.0 == head(p)) { 'b' } else { 'a' }, &label(i), &name, [x, cy - row / 2., wide - 12. * u, row]);
        let ink = if is { h.word(0) } else { Hand::ink() };
        let (says, piece) = match &sides[i] {
            Some((s, ..)) => (s.clone(), if *s == head(p) { 'a' } else { 'b' }),
            None => (Says { para: p.para, range: m.all() }, 'n'),
        };
        let room = (x + w - left - long - 12. * u).max(right);
        h.says(piece, &says, &value.clone().inked(ink), [left + long + 12. * u, cy - row / 2., room, row]);
    }
}

/// A ring of which a part is filled, with nothing in it.
fn ring(h: &mut Hand, code: &str, part: f32, (x, y): (f32, f32), r: f32, ink: &Colour, back: &Colour) {
    h.arc(&format!("{code}o"), Fill::Solid(back.clone()), (x, y), (r, r * 0.66), (0., 1.));
    if part > 0.002 {
        h.arc(&format!("{code}r"), Fill::Solid(ink.clone()), (x, y), (r, r * 0.66), (0., part));
    }
}

/// Two bars under each other: how it was and how it is.
fn two(h: &mut Hand, t: &Talk, p: &Point, [x, y, w, high]: [f32; 4], ink: &Colour, back: &Colour, words: &Colour) {
    let Some((a, b)) = &p.pair else { return };
    let most = a.value.max(b.value) as f32;
    let size = (high * 0.2).clamp(12. * h.u, 20. * h.u);
    let bar = high * 0.36;
    let style = Style::new(size, words.clone()).bold().at(Align::Left, Anchor::Middle);
    let room = [a, b].iter().map(|n| h.measure(&Says { para: p.para, range: n.all() }, &style, 1e4).0).fold(0., f32::max) + 10. * h.u;
    let _ = t;
    for (i, (n, c)) in [(a, back), (b, ink)].into_iter().enumerate() {
        let top = y + i as f32 * (high - bar);
        let long = ((w - room) * n.value as f32 / most).max(3. * h.u);
        h.panel(&format!("{}{}", p.para, ['f', 'g'][i]), Fill::Solid(c.clone()), 4. * h.u, [x, top, long, bar]);
        h.says('n', &Says { para: p.para, range: n.all() }, &style, [x + long + 8. * h.u, top, room, bar]);
    }
}

/// What stands before a number that a point ends with, unless it says nothing without the number.
fn before(t: &Talk, p: &Point) -> Option<Says> {
    let (text, m) = (&t.paras[p.para], p.num.as_ref()?.all());
    let said = text.get(p.all.start..m.start)?.trim_end();
    let open = |s: &str| {
        s.ends_with([
            '佔', '占', '是', '為', '为', '達', '达', '到', '約', '约', '共', '有', '了', '過', '过', '每', '第', '近', '超', '（', '(', '降', '升',
        ]) || s.rsplit(' ').next().is_some_and(|w| {
            matches!(
                w.to_ascii_lowercase().as_str(),
                "is" | "are" | "of" | "at" | "to" | "by" | "was" | "were" | "in" | "over" | "about" | "a" | "the" | "for" | "with" | "from"
            )
        })
    };
    (p.pair.is_none() && text[m.end..p.all.end].trim().is_empty() && length(said) >= 2. && !open(said))
        .then(|| Says { para: p.para, range: p.all.start..p.all.start + said.len() })
}

fn metrics(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let gap = 26. * u;
    let cw = (w - gap * (n as f32 - 1.)) / n as f32;
    let strong = t.strong.unwrap_or(0);
    let pad = 24. * u;
    let wide = cw - pad * 2.;
    let icons = icons_of(t);
    let number = |i: usize| -> (Says, char, Option<Says>) {
        let p = &t.points[i];
        match sides(t, p) {
            Some((s, r, _)) if s == head(p) => (s, 'a', r),
            Some((s, l, _)) => (s, 'b', l),
            None => (Says { para: p.para, range: p.num.as_ref().map_or(p.head.clone(), Num::all) }, 'n', Some(whole(p))),
        }
    };
    // Digits large, and what they count smaller behind them.
    let big = |i: usize, size: f32, ink: Colour| {
        let p = &t.points[i];
        let base = number(i).0.range.start;
        let style = Style { lines: 1., ..Style::new(size, ink) }.bold().at(Align::Left, Anchor::Bottom);
        match &p.num {
            Some(m) if !m.unit.is_empty() && m.unit.start >= base && (m.is_part() || m.unit.len() > 1) => {
                style.part(m.digits.end - base..m.unit.end - base, if m.is_part() { 0.62 } else { 0.42 }, None)
            }
            _ => style,
        }
    };
    let ink = Hand::ink();
    let size = h.fit(&[84., 76., 70., 64., 58., 52., 46., 40., 34., 28.], &|s| {
        (0..n).all(|i| {
            let m = h.measure(&number(i).0, &big(i, s, ink.clone()), 1e4);
            m.0 <= wide
        })
    });
    let line = size * 1.12;
    let label = |s: f32, ink: Colour| Style { lines: 1.22, ..Style::new(s, ink) };
    let text = h.fit(&[23., 22., 21., 20., 18., 17., 16., 15., 14., 13.], &|s| {
        (0..n).all(|i| number(i).2.is_none_or(|l| h.high(&l, &label(s, ink.clone()), wide) <= all * 0.32))
    });
    let most = (0..n).filter_map(|i| number(i).2).map(|l| h.high(&l, &label(text, ink.clone()), wide)).fold(0., f32::max);
    // Something to look at in all of them, or in none.
    let shown = |i: usize| {
        let p = &t.points[i];
        p.pair.is_some() || p.num.as_ref().and_then(Num::part).is_some() || icons[i].is_some()
    };
    let has_all = (0..n).all(|i| shown(i) || length(&t.paras[t.points[i].para]) < 2.);
    let picture = if has_all { (all - pad * 2. - line - most - 40. * u).clamp(0., 136. * u) } else { 0. };
    let ch = (pad * 2. + line + 10. * u + most + if picture > 40. * u { picture + 26. * u } else { 0. })
        .max(all * if has_all { 0.86 } else { 0.5 })
        .min(all);
    let y = y + (all - ch) * if has_all { 0. } else { 0.34 };
    for (i, p) in t.points.iter().enumerate() {
        let cx = x + i as f32 * (cw + gap);
        let is = i == strong;
        let c = h.word(0);
        let on = h.over(&h.accent(0));
        if is {
            h.panel(&format!("{}p", p.para), h.lit(0), 16. * u, [cx, y, cw, ch]);
        } else {
            h.panel(&format!("{}p", p.para), Fill::Solid(h.tint(0)), 16. * u, [cx, y, cw, ch]);
        }
        let (main, plain, back) =
            if is { (on.clone(), on.clone(), on.clone().with(Mod::Alpha, 0.26)) } else { (c.clone(), ink.clone(), h.faded(0, 0.2)) };
        let (says, piece, said) = number(i);
        let left = cx + pad;
        h.says(piece, &says, &big(i, size, main.clone()), [left, y + pad, wide + pad * 0.6, line]);
        if let Some(l) = said {
            let high = h.high(&l, &label(text, plain.clone()), wide);
            h.says(
                if piece == 'a' { 'b' } else { 'a' },
                &l,
                &label(text, if is { plain.clone() } else { Hand::soft() }),
                [left, y + pad + line + 10. * u, wide, high],
            );
        }
        if picture <= 40. * u {
            continue;
        }
        let top = y + ch - pad - picture;
        let code = p.para.to_string();
        if p.pair.is_some() {
            two(h, t, p, [left, top + picture * 0.12, wide, picture * 0.88], &main, &back, &plain);
        } else if let Some(part) = p.num.as_ref().and_then(Num::part) {
            let r = picture / 2.;
            ring(h, &code, part, (left + r, top + r), r, &main, &back);
        } else if let Some(icon) = icons[i] {
            let s = picture * 0.86;
            h.icon(&code, icon, &main, &back, [left - s * 0.06, top + picture - s, s, s]);
        }
    }
}

/// Digits as they are usually written: 2,700.
fn grouped(v: f64) -> String {
    let v = (v * 100.).round() / 100.;
    let whole = v.trunc() as i64;
    let mut made = whole.abs().to_string();
    let mut i = made.len();
    while i > 3 {
        i -= 3;
        made.insert(i, ',');
    }
    let part = (v.fract().abs() * 100.).round() as i64;
    if part > 0 {
        made += format!(".{part:02}").trim_end_matches('0');
    }
    if whole < 0 { format!("-{made}") } else { made }
}

/// What the title says all of it is, as digits, how much one of them is worth, and what stands behind them.
fn total(t: &Talk) -> Option<(f64, String, String)> {
    let all = crate::sense::numbers(&t.title);
    let n = all.into_iter().find(|n| !n.is_part() && !n.of.is_empty() && n.value > 0. && n.of != "倍")?;
    let digits = &t.title[n.digits.clone()];
    let shown: String = digits.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let before: String = digits.chars().take_while(|c| !c.is_ascii_digit()).filter(|c| *c != '+').collect();
    Some((shown.parse().ok()?, before, t.title[n.digits.end..n.unit.end].to_owned()))
}

fn parts(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let r = (all / 2.).min(w * 0.21);
    let (cx, cy) = (x + r + 10. * u, y + all / 2.);
    let sum: f64 = t.points.iter().filter_map(|p| p.num.as_ref()).map(|n| n.value).sum();
    let whole_of = sum.max(100.);
    let colour = |h: &Hand, i: usize| if n > 3 && i + 1 == n { h.accent(0).with(Mod::Alpha, 0.35) } else { h.accent(i) };
    let mut from = 0.;
    if sum < 98.5 {
        h.arc("rest", Fill::Solid(Hand::hair()), (cx, cy), (r, r * 0.6), (0., 1.));
    }
    for (i, p) in t.points.iter().enumerate() {
        let Some(v) = p.num.as_ref().map(|m| (m.value / whole_of) as f32) else { continue };
        // A little air between them.
        let air = if n > 1 { 2.4 * u / (r * std::f32::consts::TAU) } else { 0. };
        h.arc(&format!("{}p", p.para), Fill::Solid(colour(h, i)), (cx, cy), (r, r * 0.6), (from + air / 2., (from + v - air / 2.).max(from + air)));
        from += v;
    }
    let left = cx + r + 56. * u;
    let wide = x + w - left;
    let row = (all / n as f32).min(108. * u);
    let top = y + (all - row * n as f32) / 2.;
    let budget = total(t);
    let size = (row * 0.24).clamp(14. * u, 24. * u);
    let name = Style::new(size, Hand::ink()).at(Align::Left, Anchor::Middle);
    let value = Style::new(size * 1.7, Hand::ink()).bold().at(Align::Right, Anchor::Middle);
    let small = Style::new(size * 0.86, Hand::soft()).at(Align::Left, Anchor::Middle);
    let strong = t.strong.or_else(|| {
        let most = t.points.iter().filter_map(|p| p.num.as_ref()).map(|n| n.value).fold(0., f64::max);
        t.points.iter().position(|p| p.num.as_ref().is_some_and(|n| n.value == most))
    });
    if let Some((_, before, unit)) = &budget {
        // All of it, in its middle.
        let n = crate::sense::numbers(&t.title).into_iter().find(|n| !n.is_part() && !n.of.is_empty());
        let digits = n.map_or_else(String::new, |n| t.title[n.digits.clone()].to_owned());
        let digits = if digits.starts_with(before.as_str()) { digits } else { format!("{before}{digits}") };
        let wide = r * 1.1;
        let size = (r * 0.36).min(wide / length(&digits).max(1.));
        let unit = unit.trim();
        let up = if unit.is_empty() { 0. } else { r * 0.12 };
        h.puts(
            "all",
            &digits,
            &Style::new(size, Hand::ink()).bold().at(Align::Middle, Anchor::Middle),
            [cx - r * 0.58, cy - r * 0.26 - up, r * 1.16, r * 0.52],
        );
        if !unit.is_empty() {
            h.puts(
                "unit",
                unit,
                &Style::new(r * 0.15, Hand::soft()).at(Align::Middle, Anchor::Middle),
                [cx - r * 0.58, cy + r * 0.1, r * 1.16, r * 0.24],
            );
        }
    } else if let Some(i) = strong {
        let p = &t.points[i];
        if let Some(m) = &p.num {
            let s = Says { para: p.para, range: m.all() };
            let style = Style::new(r * 0.42, Hand::ink()).bold().at(Align::Middle, Anchor::Middle);
            h.says('n', &s, &style, [cx - r * 0.58, cy - r * 0.4, r * 1.16, r * 0.8]);
        }
    }
    for (i, p) in t.points.iter().enumerate() {
        let ty = top + row * i as f32;
        if i > 0 {
            h.line(&format!("{}l", p.para), u, Hand::hair(), (left, ty), (left + wide, ty));
        }
        let d = size * 0.7;
        h.panel(&format!("{}k", p.para), Fill::Solid(colour(h, i)), d * 0.3, [left, ty + (row - d) / 2., d, d]);
        let (number, piece, said) = match sides(t, p) {
            Some((s, l, _)) if s == head(p) => (s, 'a', l),
            Some((s, l, _)) => (s, 'b', l),
            None => (Says { para: p.para, range: p.num.as_ref().map_or(p.head.clone(), Num::all) }, 'n', Some(whole(p))),
        };
        let vw = h.measure(&number, &value, 1e4).0 + 4. * u;
        h.says(piece, &number, &value, [left + wide - vw.max(80. * u), ty, vw.max(80. * u), row]);
        let room = [left + d + 14. * u, ty, wide - d - 24. * u - vw.max(80. * u), row];
        let amount = budget.as_ref().zip(p.num.as_ref()).map(|((all, before, unit), m)| format!("{before}{}{unit}", grouped(all * m.value / 100.)));
        if let Some(l) = said {
            let other = if piece == 'a' { 'b' } else { 'a' };
            if let Some(a) = amount {
                let a_high = small.size * 1.4;
                let high = h.high(&l, &name, room[2]);
                let start = ty + (row - high - a_high - 2. * u) / 2.;
                h.says(other, &l, &name, [room[0], start, room[2], high]);
                h.puts(&format!("{}w", p.para), &a, &small, [room[0], start + high + 2. * u, room[2], a_high]);
            } else {
                h.says(other, &l, &name, room);
            }
        }
    }
}

/// Whether the second is what became of the first.
fn is_change(a: &str, b: &str) -> bool {
    const PAST: [&str; 14] = ["以前", "之前", "過去", "过去", "原本", "原來", "原来", "舊", "旧", "目前", "before", "old", "today", "from"];
    const NOW: [&str; 14] = ["現在", "现在", "之後", "之后", "以後", "以后", "未來", "未来", "新", "改", "after", "new", "tomorrow", "to"];
    let starts = |s: &str, all: &[&str]| {
        let low = s.trim().to_lowercase();
        let first = low.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_owned();
        all.iter().any(|w| if w.is_ascii() { first == *w } else { low.starts_with(w) || low.ends_with(w) })
    };
    starts(a, &PAST) || starts(b, &NOW)
}

/// A column for each time, as high as its number, and how much has become of it from the first to the last.
fn trend(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let value = |i: usize| t.points[i].num.as_ref().map_or(0., |n| n.value);
    let most = (0..n).map(value).fold(0., f64::max).max(1e-9);
    let (first, last) = (value(0), value(n - 1));
    let change = if first > 0. { (last - first) / first * 100. } else { 0. };
    let says_change = change.abs() >= 1. && change.abs() < 1000.;
    let side = if says_change { w * 0.27 } else { 0. };
    let gap = if n > 7 { 14. } else { 26. } * u;
    let wide = w - side - if says_change { 40. * u } else { 0. };
    let slot = (wide + gap) / n as f32;
    let bar = (slot - gap).min(110. * u);
    let strong = t.strong.unwrap_or(n - 1);
    let day = |s: f32| Style::new(s, Hand::soft()).at(Align::Middle, Anchor::Top);
    let digits = |s: f32, ink: Colour| Style { lines: 1., ..Style::new(s * 1.2, ink) }.bold().at(Align::Middle, Anchor::Bottom);
    let number = |i: usize| {
        let p = &t.points[i];
        sides(t, p).map_or_else(|| (whole(p), None), |(s, l, _)| (s, l))
    };
    let size = h.fit(&[20., 19., 18., 17., 16., 15., 14., 13., 12., 11.], &|s| {
        (0..n).all(|i| {
            let (v, d) = number(i);
            h.measure(&v, &digits(s, Hand::ink()), 1e4).0 <= slot - 4. * u && d.is_none_or(|d| h.measure(&d, &day(s), 1e4).0 <= slot - 4. * u)
        })
    });
    let (above, below) = (size * 1.9, size * 1.9);
    let base = y + all - below;
    let high = all - above - below;
    let word = h.word(0);
    for (i, p) in t.points.iter().enumerate() {
        let cx = x + slot * i as f32 + (slot - gap) / 2.;
        let tall = (high * (value(i).max(0.) / most) as f32).max(3. * u);
        let is = i == strong;
        let form = Form::Named("round2SameRect".into(), vec![("adj1".into(), 9_000.), ("adj2".into(), 0.)]);
        let fill = if is { h.lit(0) } else { Fill::Solid(h.faded(0, 0.3)) };
        h.put(&format!("{}p", p.para), Shape { fill, form, ..Shape::default() }, [cx - bar / 2., base - tall, bar, tall]);
        let (v, d) = number(i);
        let piece = if v == head(p) { 'a' } else { 'b' };
        let ink = if is { word.clone() } else { Hand::ink() };
        h.says(piece, &v, &digits(size, ink), [cx - slot / 2., base - tall - above, slot, above - 6. * u]);
        if let Some(d) = d {
            h.says(if piece == 'a' { 'b' } else { 'a' }, &d, &day(size), [cx - slot / 2., base + 8. * u, slot, below - 8. * u]);
        }
    }
    h.line("axis", 1.2 * u, Hand::hair(), (x, base), (x + wide, base));
    if !says_change {
        return;
    }
    let left = x + w - side;
    let said = format!("{}{}%", if change < 0. { "−" } else { "+" }, change.abs().round());
    let big = h.fit(&[72., 64., 56., 48., 42., 36.], &|s| h.wide_of(&said, &Style::new(s, word.clone()).bold()) <= side - 44. * u);
    let from = |i: usize| number(i).1.map(|d| h.text(&d).to_owned()).unwrap_or_default();
    let span = format!("{} → {}", from(0), from(n - 1));
    let ph = big * 1.2 + 78. * u;
    let top = y + (all - ph) / 2.;
    h.panel("side", Fill::Solid(h.tint(0)), 16. * u, [left, top, side, ph]);
    h.puts(
        "change",
        &said,
        &Style { lines: 1., ..Style::new(big, word) }.bold().at(Align::Middle, Anchor::Bottom),
        [left, top + 22. * u, side, big * 1.1],
    );
    let small = h.fit(&[18., 17., 16., 15., 14., 13., 12., 11.], &|s| h.wide_of(&span, &Style::new(s, Hand::soft())) <= side - 28. * u);
    h.puts("span", &span, &Style::new(small, Hand::soft()).at(Align::Middle, Anchor::Top), [left, top + 30. * u + big * 1.1, side, 30. * u]);
}

fn versus(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let u = h.u;
    let goes = is_change(t.head(0), t.head(1));
    let gap = if goes { 56. } else { 22. } * u;
    let cw = (w - gap) / 2.;
    let pad = 28. * u;
    let wide = cw - pad * 2.;
    let c = h.accent(0);
    let on = h.over(&c);
    let (ink, soft) = (Hand::ink(), Hand::soft());
    let airy = |s: f32, ink: &Colour, soft: &Colour| Stack { gap: s * 0.62, ..Stack::new(s, ink, soft) };
    let size = h.fit(&TEXT, &|s| {
        t.points.iter().all(|p| airy(s, &ink, &soft).high(h, t, p, wide) <= all - pad * 2. && airy(s, &ink, &soft).whole(h, t, p, wide))
    });
    let most = t.points.iter().map(|p| airy(size, &ink, &soft).high(h, t, p, wide)).fold(0., f32::max);
    let ch = (most + pad * 2.).max(all * 0.88).min(all);
    for (i, p) in t.points.iter().take(2).enumerate() {
        let cx = x + i as f32 * (cw + gap);
        // From one to the other only if one comes after the other; else they stand beside each other.
        let after = goes && i == 1;
        h.panel(&format!("{}p", p.para), if after { h.lit(0) } else { Fill::Solid(h.tint(if goes { 0 } else { i })) }, 16. * u, [cx, y, cw, ch]);
        let c = if goes { c.clone() } else { h.accent(i) };
        if !goes {
            h.panel(&format!("{}e", p.para), Fill::Solid(c.clone()), 2.5 * u, [cx + pad, y + pad - 2. * u, 44. * u, 5. * u]);
        }
        let k = if after { airy(size, &on, &on.clone().with(Mod::Alpha, 0.86)) } else { airy(size, &ink, &soft) };
        k.put(h, t, p, [cx + pad, y + pad + if goes { 0. } else { 20. * u }, wide], if after { &on } else { &c });
    }
    if !goes {
        return;
    }
    let s = 26. * u;
    let (mx, my) = (x + w / 2., y + ch / 2.);
    h.shape("arrow", "rightArrow", Fill::Solid(c), [mx - s * 0.72, my - s / 2., s * 1.44, s]);
}

/// The letters somebody is known by: 以安, DK.
fn initials(name: &str) -> String {
    let name = name.trim();
    if name.chars().next().is_some_and(is_wide) {
        let all: Vec<char> = name.chars().filter(|c| is_wide(*c)).collect();
        // 王主任 is called by the family's name.
        let from = if crate::sense::is_somebody(name) { 0..1 } else { all.len().saturating_sub(2)..all.len() };
        return all[from].iter().collect();
    }
    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect()
}

fn people(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let (ink, soft) = (Hand::ink(), Hand::soft());
    // A few stand beside each other, many lie in two columns.
    if n <= 4 {
        let gap = 18. * u;
        let cw = (w - gap * (n as f32 - 1.)) / n as f32;
        let r = (cw * 0.27).min(all * 0.2).min(68. * u);
        let wide = cw - 32. * u;
        let k = |s: f32| {
            let k = Stack::new(s, &ink, &soft);
            Stack { head: k.head.at(Align::Middle, Anchor::Top), rest: k.rest.at(Align::Middle, Anchor::Top), gap: s * 0.35 }
        };
        let size = h.fit(&TEXT, &|s| t.points.iter().all(|p| k(s).high(h, t, p, wide) + r * 2. + 72. * u <= all && k(s).whole(h, t, p, wide)));
        let most = t.points.iter().map(|p| k(size).high(h, t, p, wide)).fold(0., f32::max);
        let ch = (most + r * 2. + 74. * u).max(all * 0.86).min(all);
        for (i, p) in t.points.iter().enumerate() {
            let cx = x + i as f32 * (cw + gap);
            h.panel(&format!("{}p", p.para), Fill::Solid(h.tint(0)), 14. * u, [cx, y, cw, ch]);
            let c = h.deep(i);
            let top = y + (ch - most - r * 2. - 20. * u) / 2.;
            h.shape(&format!("{}o", p.para), "ellipse", Fill::Solid(c.clone()), [cx + cw / 2. - r, top, r * 2., r * 2.]);
            let on = h.over(&c);
            h.puts(
                &format!("{}c", p.para),
                &initials(t.head(i)),
                &Style::new(r * 0.68, on).bold().at(Align::Middle, Anchor::Middle),
                [cx + cw / 2. - r, top, r * 2., r * 2.],
            );
            k(size).put(h, t, p, [cx + 16. * u, top + r * 2. + 20. * u, wide], &c);
        }
        return;
    }
    let gap = 16. * u;
    let (cw, rows) = ((w - gap) / 2., n.div_ceil(2));
    let ch = ((all - gap * (rows as f32 - 1.)) / rows as f32).min(104. * u);
    let r = (ch * 0.32).min(34. * u);
    let wide = cw - r * 2. - 52. * u;
    let size = h.fit(&TEXT, &|s| t.points.iter().all(|p| Stack::new(s, &ink, &soft).high(h, t, p, wide) <= ch - 16. * u));
    let k = Stack { gap: size * 0.2, ..Stack::new(size, &ink, &soft) };
    for (i, p) in t.points.iter().enumerate() {
        let (cx, cy) = (x + (i % 2) as f32 * (cw + gap), y + (i / 2) as f32 * (ch + gap));
        h.panel(&format!("{}p", p.para), Fill::Solid(h.tint(0)), 12. * u, [cx, cy, cw, ch]);
        let c = h.deep(i);
        h.shape(&format!("{}o", p.para), "ellipse", Fill::Solid(c.clone()), [cx + 18. * u, cy + ch / 2. - r, r * 2., r * 2.]);
        let on = h.over(&c);
        h.puts(
            &format!("{}c", p.para),
            &initials(t.head(i)),
            &Style::new(r * 0.66, on).bold().at(Align::Middle, Anchor::Middle),
            [cx + 18. * u, cy + ch / 2. - r, r * 2., r * 2.],
        );
        let high = k.high(h, t, p, wide);
        k.put(h, t, p, [cx + r * 2. + 34. * u, cy + (ch - high) / 2., wide], &c);
    }
}

fn figure(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let u = h.u;
    let p = &t.points[0];
    let Some(m) = p.num.clone() else { return statement(t, h) };
    let c = h.word(0);
    let left = w * 0.54;
    let base = m.digits.start;
    let big = |s: f32| {
        let style = Style { lines: 1., ..Style::new(s, c.clone()) }.bold().at(Align::Left, Anchor::Bottom);
        if m.unit.is_empty() { style } else { style.part(m.digits.end - base..m.unit.end - base, if m.is_part() { 0.66 } else { 0.36 }, None) }
    };
    let number = Says { para: p.para, range: m.all() };
    let size = h.fit(&[176., 156., 136., 120., 104., 90., 76., 64., 52.], &|s| h.measure(&number, &big(s), 1e4).0 <= left);
    let pure = m.digits.start <= p.head.start && m.unit.end + 1 >= p.head.end && p.rest.is_some();
    let said = if pure { rest(p) } else { Some(whole(p)) };
    let text = Style { lines: 1.3, ..Style::new(27. * u, Hand::ink()) };
    let high = said.as_ref().map_or(0., |s| h.high(s, &text, left - 20. * u));
    let need = size + 10. * u + high;
    let top = y + ((all - need) / 2.).max(0.);
    h.says(if pure { 'a' } else { 'n' }, &number, &big(size), [x, top, left + 20. * u, size]);
    if let Some(s) = said {
        h.says(if pure { 'b' } else { 'a' }, &s, &text, [x, top + size + 10. * u, left - 20. * u, high]);
    }
    let (px, pw) = (x + w * 0.6, w * 0.4);
    let code = p.para.to_string();
    if p.pair.is_some() {
        let high = all * 0.56;
        two(h, t, p, [px, y + (all - high) / 2., pw, high], &c, &h.faded(0, 0.25), &Hand::ink());
    } else if let Some(part) = m.part() {
        // A hundred of them, and how many it is.
        let side = pw.min(all * 0.94);
        let step = side / 10.;
        let d = step * 0.74;
        let many = (part * 100.).round() as usize;
        let (ox, oy) = (px + pw - side, y + (all - side) / 2.);
        for (k, count, fill) in [("r", 0..many, c.clone()), ("o", many..100, h.faded(0, 0.18))] {
            let mut s = vec![];
            for i in count {
                let (cx, cy) = (ox + (i % 10) as f32 * step + step / 2., oy + (i / 10) as f32 * step + step / 2.);
                circle(&mut s, cx, cy, d / 2.);
            }
            if !s.is_empty() {
                h.drawn(&format!("{code}{k}"), Fill::Solid(fill), &s);
            }
        }
    } else if let Some(icon) = icons_of(t)[0].or_else(|| icons::for_unit(&m.of)) {
        let s = pw.min(all) * 0.8;
        h.shape("back", "ellipse", Fill::Solid(h.tint(0)), [px + pw - s * 1.16, y + (all - s * 1.16) / 2., s * 1.16, s * 1.16]);
        h.icon(&code, icon, &c, &h.faded(0, 0.22), [px + pw - s * 0.89, y + (all - s * 0.62) / 2., s * 0.62, s * 0.62]);
    }
}

fn circle(s: &mut Vec<Step>, x: f32, y: f32, r: f32) {
    let k = r * 0.5523;
    s.push(Step::Go(x + r, y));
    s.push(Step::Curve([x + r, y + k, x + k, y + r, x, y + r]));
    s.push(Step::Curve([x - k, y + r, x - r, y + k, x - r, y]));
    s.push(Step::Curve([x - r, y - k, x - k, y - r, x, y - r]));
    s.push(Step::Curve([x + k, y - r, x + r, y - k, x + r, y]));
    s.push(Step::Close);
}

fn statement(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let u = h.u;
    let p = &t.points[0];
    let icon = icons_of(t)[0];
    let wide = if icon.is_some() { w * 0.62 } else { w * 0.86 };
    let c = h.accent(0);
    let (a, b) = (head(p), rest(p));
    let big = |s: f32| Style { lines: 1.18, ..Style::new(s, Hand::ink()) }.bold();
    let small = Style { lines: 1.3, ..Style::new(22. * u, Hand::soft()) };
    let under =
        |h: &Hand| b.as_ref().map_or(0., |b| 16. * u + h.high(b, &small, wide)) + subs(t, p).map(|s| 10. * u + h.high(&s, &small, wide)).sum::<f32>();
    // Rather two lines than three larger ones.
    let calm = [60., 54., 48., 44., 40.]
        .map(|s| s * u)
        .into_iter()
        .find(|s| h.high(&a, &big(*s), wide) < s * 1.18 * 2.6 && h.high(&a, &big(*s), wide) + under(h) <= all * 0.8);
    let size =
        calm.unwrap_or_else(|| h.fit(&[60., 54., 48., 44., 40., 36., 32., 28., 24., 20.], &|s| h.high(&a, &big(s), wide) + under(h) <= all * 0.8));
    let high = h.high(&a, &big(size), wide);
    let all_high = high + under(h);
    let mut top = y + (all - all_high) / 2.;
    h.panel("bar", Fill::Solid(c.clone()), 3. * u, [x, top + 6. * u, 6. * u, all_high - 6. * u]);
    h.says('a', &a, &big(size), [x + 30. * u, top, wide, high]);
    top += high;
    if let Some(b) = &b {
        let high = h.high(b, &small, wide);
        h.says('b', b, &small, [x + 30. * u, top + 16. * u, wide, high]);
        top += 16. * u + high;
    }
    for s in subs(t, p).collect::<Vec<_>>() {
        let high = h.high(&s, &small, wide);
        h.says('s', &s, &small, [x + 30. * u, top + 10. * u, wide, high]);
        top += 10. * u + high;
    }
    if let Some(icon) = icon {
        let s = (w * 0.27).min(all * 0.8);
        h.shape("back", "ellipse", Fill::Solid(h.tint(0)), [x + w - s, y + (all - s) / 2., s, s]);
        let i = s * 0.54;
        h.icon(&p.para.to_string(), icon, &c, &h.faded(0, 0.22), [x + w - s / 2. - i / 2., y + all / 2. - i / 2., i, i]);
    }
}

fn quote(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let u = h.u;
    let p = &t.points[0];
    let text = &t.paras[p.para][p.all.clone()];
    let end = text.rfind(['」', '”', '"', '』']).map(|i| i + text[i..].chars().next().map_or(0, char::len_utf8));
    let start = p.all.start;
    let (said, by) = match end {
        Some(e) => {
            let after = &text[e..];
            let next = after.trim_start_matches([' ', '，', ',', '—', '–', '-', '。', '：', ':']);
            let from = e + after.len() - next.len();
            (0..e, (!next.is_empty()).then_some(from..text.len()))
        }
        None => (0..text.len(), None),
    };
    // The marks are drawn, and not written.
    let first = text.chars().next().map_or(0, char::len_utf8);
    let last = text[said.clone()].chars().next_back().map_or(0, char::len_utf8);
    let words = Says { para: p.para, range: start + said.start + first..start + said.end - last };
    let by = by.map(|r| Says { para: p.para, range: start + r.start..start + r.end });
    let c = h.word(0);
    let wide = w - 110. * u;
    let big = |s: f32| Style { lines: 1.34, ..Style::new(s, Hand::ink()) };
    let size = h.fit(&[44., 40., 36., 32., 28., 25., 22., 20.], &|s| h.high(&words, &big(s), wide) <= all * 0.66);
    let high = h.high(&words, &big(size), wide);
    let small = Style::new(20. * u, Hand::soft()).at(Align::Left, Anchor::Middle);
    let need = high + if by.is_some() { 56. * u } else { 0. };
    let top = y + (all - need) / 2.;
    if let Some(i) = icons::named("quotes") {
        h.icon("mark", i, &c, &h.faded(0, 0.25), [x - 6. * u, top - 12. * u, 78. * u, 78. * u]);
    }
    h.says('a', &words, &big(size), [x + 96. * u, top, wide, high]);
    if let Some(b) = by {
        h.line("by", 2.4 * u, c, (x + 96. * u, top + high + 40. * u), (x + 128. * u, top + high + 40. * u));
        h.says('b', &b, &small, [x + 142. * u, top + high + 24. * u, wide - 46. * u, 32. * u]);
    }
}

fn list(t: &Talk, h: &mut Hand) {
    let [x, y, w, all] = h.paper.area;
    let (n, u) = (t.points.len(), h.u);
    let longest = t.points.iter().map(|p| length(&t.paras[p.para])).fold(0., f32::max);
    let two = n > 5 || n > 3 && longest <= 16.;
    let columns = if two { 2 } else { 1 };
    let rows = n.div_ceil(columns);
    let gap = 44. * u;
    let cw = (w - gap * (columns as f32 - 1.)) / columns as f32;
    let row = (all / rows as f32).min(if two { 104. } else { 92. } * u);
    let (ink, soft) = (Hand::ink(), Hand::soft());
    let left = 46. * u;
    let has_rest = t.points.iter().any(|p| p.rest.is_some());
    let make = |s: f32| {
        let k = Stack::new(s, &ink, &soft);
        let head = Style { bold: has_rest, size: if has_rest { s * 1.12 } else { s * 1.1 }, lines: 1.2, ..k.head };
        Stack { gap: s * 0.22, head, rest: k.rest }
    };
    let size = h.fit(&[24., 22., 21., 20., 18., 17., 16., 15., 14., 13., 12., 11.], &|s| {
        let highs: Vec<f32> = t.points.iter().map(|p| make(s).high(h, t, p, cw - left) + 18. * u).collect();
        highs.chunks(rows).all(|c| c.iter().map(|v| v.max(0.)).sum::<f32>() <= all)
    });
    let k = make(size);
    let highs: Vec<f32> = t.points.iter().map(|p| k.high(h, t, p, cw - left) + 18. * u).collect();
    let c = h.accent(0);
    for (column, some) in t.points.chunks(rows).enumerate() {
        let own = &highs[column * rows..column * rows + some.len()];
        let free = (all - own.iter().sum::<f32>()).max(0.) / rows as f32;
        let mut top = y;
        let cx = x + column as f32 * (cw + gap);
        for (i, p) in some.iter().enumerate() {
            let high = own[i] + free.min((row - own[i]).max(0.));
            let nth = column * rows + i;
            if i > 0 {
                h.line(&format!("{}l", p.para), u, Hand::hair(), (cx, top), (cx + cw, top));
            }
            let d = (size * 1.5).clamp(26. * u, 36. * u);
            let inner = top + (high - own[i]) / 2. + 9. * u;
            let line = h.high(&Says { para: p.para, range: p.head.start..p.head.start }, &k.head, cw);
            let mid = inner + line / 2. + size * 0.07;
            let is = t.strong == Some(nth);
            h.shape(&format!("{}o", p.para), "ellipse", Fill::Solid(if is { c.clone() } else { h.faded(0, 0.14) }), [cx, mid - d / 2., d, d]);
            let on = if is { h.over(&c) } else { c.clone() };
            h.puts(
                &format!("{}c", p.para),
                &(nth + 1).to_string(),
                &Style::new(d * 0.5, on).bold().at(Align::Middle, Anchor::Middle),
                [cx, mid - d / 2., d, d],
            );
            k.put(h, t, p, [cx + left, inner, cw - left], &c);
            top += high;
        }
    }
}
