//! Charts with two axes: bars, lines, areas and dots.

use crate::{Chart, Colour, Drawing, Hit, Kind, Paint, Pen, Scale, Shape, Side, Stack, Step, dot, words};

/// Where the data are, and which way they go.
struct Plot {
    left: f32,
    top: f32,
    wide: f32,
    high: f32,
    lies: bool,
    climbs: bool,
}

impl Plot {
    /// A place by how far it is along the groups, and how large its value is, both from 0 to 1.
    fn at(&self, along: f32, value: f32) -> (f32, f32) {
        if self.lies {
            (self.left + self.wide * value, self.top + self.high * if self.climbs { 1. - along } else { along })
        } else {
            (self.left + self.wide * along, self.top + self.high * (1. - value))
        }
    }

    /// How long the axis of the groups is.
    fn long(&self) -> f32 {
        if self.lies { self.high } else { self.wide }
    }
}

/// Where each part of a stack begins and ends, by series and group.
pub(crate) type Parts = Vec<Vec<Option<(f64, f64)>>>;

pub(crate) fn parts(c: &Chart, n: usize) -> Parts {
    let mut made: Parts = vec![vec![None; n]; c.series.len()];
    let stacks = |k: Kind| c.stack != Stack::Beside && matches!(k, Kind::Bars | Kind::Area | Kind::Line);
    for i in 0..n {
        for second in [false, true] {
            for kind in [Kind::Bars, Kind::Area, Kind::Line] {
                let own = || c.series.iter().enumerate().filter(move |(_, s)| s.kind == kind && s.second == second);
                let all: f64 = own().filter_map(|(_, s)| s.values.get(i).copied().flatten()).map(f64::abs).sum();
                let (mut up, mut down) = (0., 0.);
                for (k, s) in own() {
                    let Some(v) = s.values.get(i).copied().flatten() else { continue };
                    if !stacks(kind) {
                        made[k][i] = Some((0., v));
                        continue;
                    }
                    let v = if c.stack == Stack::Whole && all > 0. { v / all * 100. } else { v };
                    let from = if v < 0. { &mut down } else { &mut up };
                    made[k][i] = Some((*from, *from + v));
                    *from += v;
                }
            }
        }
        for (k, s) in c.series.iter().enumerate().filter(|(_, s)| matches!(s.kind, Kind::Dots | Kind::Range)) {
            made[k][i] = s.values.get(i).copied().flatten().map(|v| (v, v));
        }
    }
    made
}

fn scale(c: &Chart, all: &Parts, second: bool, lines: usize) -> Option<Scale> {
    let own = || c.series.iter().zip(all).filter(move |(s, _)| s.second == second);
    own().next()?;
    let ends = || own().flat_map(|(_, p)| p.iter().flatten().map(|e| e.1));
    let (mut least, mut most) = (ends().fold(f64::INFINITY, f64::min), ends().fold(f64::NEG_INFINITY, f64::max));
    let is_filled = own().any(|(s, _)| matches!(s.kind, Kind::Bars | Kind::Area));
    // A bar that does not begin at nothing lies. A line may begin where it is, if it would hardly move otherwise.
    if is_filled || (most - least) > most.abs().max(least.abs()) * 0.35 {
        (least, most) = (least.min(0.), most.max(0.));
    }
    let whole = c.stack == Stack::Whole && is_filled;
    if whole {
        (least, most) = (if least < 0. { -100. } else { 0. }, 100.);
    }
    let (from, to) = if second { (None, None) } else { (c.from, c.to) };
    Some(Scale::new(least, most, from, to, lines))
}

pub fn draw(c: &Chart, [left, top, wide, high]: [f32; 4], pen: &Pen, d: &mut Drawing) {
    let em = pen.size * 0.94;
    let is_cloud = c.series.iter().all(|s| s.kind == Kind::Dots);
    let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0).max(if is_cloud { 0 } else { c.labels.len() });
    if n == 0 || wide < em * 4. || high < em * 4. {
        return;
    }
    let all = parts(c, n);
    let whole = c.stack == Stack::Whole;
    let write = |v: f64, step: f64| if whole { format!("{v:.0}%") } else { (pen.axis)(v, step) };
    let wide_of = |t: &str| (pen.wide)(t, em, false);
    let lies = c.lies && !is_cloud;
    let lines = ((if lies { wide / (em * 6.) } else { high / (em * 3.4) }) as usize).clamp(2, 6);
    let mut first = scale(c, &all, false, lines);
    let second = scale(c, &all, true, lines);
    // Numbers side by side need more room the longer they are.
    for fewer in (1..lines).rev().filter(|_| lies) {
        let Some(s) = first else { break };
        let long = s.marks().iter().map(|m| wide_of(&write(*m, s.step))).fold(0., f32::max);
        if s.marks().len() as f32 * (long + em * 1.1) <= wide * 0.78 {
            break;
        }
        first = scale(c, &all, false, fewer);
    }
    let Some(main) = first.or(second) else { return };
    let along: Option<Scale> = is_cloud.then(|| {
        let xs = || c.series.iter().flat_map(|s| s.along.iter().flatten().copied());
        let (mut a, b) = (xs().fold(f64::INFINITY, f64::min), xs().fold(f64::NEG_INFINITY, f64::max));
        if a > 0. && b - a > b * 0.35 {
            a = 0.;
        }
        Scale::new(a, b, c.from_x, c.to_x, ((wide / (em * 6.)) as usize).clamp(2, 8))
    });

    // The room beside and below
    let mut p = Plot { climbs: c.climbs, high, left, lies, top, wide };
    if let Some(name) = c.names.1.as_ref().filter(|n| !n.trim().is_empty()) {
        // Read as it stands, not with one's head on the side.
        if lies {
            d.shapes.push(words((left + wide / 2., top + high - em * 0.7), pen.cut(name, em, wide), em, Paint(Colour::Soft, 1.), Side::Middle));
            p.high -= em * 1.6;
        } else {
            d.shapes.push(words((left, top + em * 0.6), pen.cut(name, em, wide), em, Paint(Colour::Soft, 1.), Side::Left));
            p.top += em * 1.7;
            p.high -= em * 1.7;
        }
    }
    if let Some(name) = c.names.0.as_ref().filter(|n| !n.trim().is_empty()) {
        if lies {
            d.shapes.push(words((left, p.top + em * 0.6), pen.cut(name, em, wide), em, Paint(Colour::Soft, 1.), Side::Left));
            p.top += em * 1.7;
            p.high -= em * 1.7;
        } else {
            d.shapes.push(words((left + wide / 2., p.top + p.high - em * 0.6), pen.cut(name, em, wide), em, Paint(Colour::Soft, 1.), Side::Middle));
            p.high -= em * 1.6;
        }
    }
    let marks = |s: &Scale| s.marks().into_iter().map(|m| (m, write(m, s.step))).collect::<Vec<_>>();
    let widest = |s: &Scale| marks(s).iter().map(|m| wide_of(&m.1)).fold(0., f32::max);
    let gap = em * 0.7;
    if lies {
        let longest = c.labels.iter().map(|l| wide_of(l)).fold(0., f32::max).min(wide * 0.38);
        p.left += longest + gap;
        p.wide -= longest + gap + widest(&main) / 2. + 2.;
        p.high -= em * 1.8;
        p.top += em * 0.2;
        p.high -= em * 0.2;
    } else {
        let beside = widest(&main) + gap;
        p.left += beside;
        p.wide -= beside + second.filter(|_| first.is_some()).map_or(2., |s| widest(&s) + gap);
        p.top += em * 0.5;
        p.high -= em * 0.5 + em * 1.9;
    }
    // Long names under a few bars go on in a second line.
    let twice = |l: &str, room: f32| -> Option<(String, String)> {
        let at = match l.char_indices().filter(|(_, x)| *x == ' ').map(|x| x.0).min_by_key(|i| i.abs_diff(l.len() / 2)) {
            Some(i) => i,
            None => l.char_indices().nth(l.chars().count().div_ceil(2))?.0,
        };
        let (a, b) = (l[..at].trim(), l[at..].trim());
        (wide_of(a) <= room && wide_of(b) <= room).then(|| (a.to_owned(), b.to_owned()))
    };
    let narrow = p.wide / n as f32 - em * 0.3;
    let breaks = !lies
        && !is_cloud
        && n <= 12
        && c.labels.iter().any(|l| l.chars().count() > 4)
        && c.labels.iter().any(|l| wide_of(l) > narrow)
        && c.labels.iter().all(|l| wide_of(l) <= narrow || twice(l, narrow * 0.96).is_some());
    if breaks {
        p.high -= em * 1.2;
    }
    if c.values && c.series.iter().any(|s| s.kind == Kind::Bars) {
        // The largest one needs room for its number too.
        if lies {
            let long = c.series.iter().flat_map(|s| s.values.iter().flatten()).map(|v| (pen.wide)(&(pen.value)(*v), em, false)).fold(0., f32::max);
            p.wide -= long * 0.6;
        } else {
            p.top += em * 0.8;
            p.high -= em * 0.8;
        }
    }
    let ends = c.names_at_ends(wide);
    let names = if ends {
        c.series.iter().map(|s| wide_of(&s.name)).fold(0., f32::max).min(wide * 0.24) + em * 0.9 - (p.wide / n as f32 / 2.).min(em * 3.)
    } else {
        0.
    };
    if ends {
        p.wide -= names + em * 0.2;
    }
    if p.wide < em * 2. || p.high < em * 1.5 {
        return;
    }
    d.plot = [p.left, p.top, p.wide, p.high];

    // Lines and what they stand for
    for (v, text) in marks(&main) {
        let part = main.part(v);
        let (a, b) = (p.at(0., part), p.at(1., part));
        let is_base = if main.from < 0. { v == 0. } else { v == main.from && !is_cloud };
        let paint = if is_base { Paint(Colour::Faint, 0.7) } else { Paint(Colour::Line, 1.) };
        d.shapes.push(Shape::Stroke { paint, steps: vec![Step::Go(a.0, a.1), Step::Line(b.0, b.1)], wide: 1. });
        let (at, side) = if lies { ((a.0, p.top + p.high + em * 1.), Side::Middle) } else { ((p.left - gap, a.1), Side::Right) };
        d.shapes.push(words(at, text, em, Paint(Colour::Soft, 1.), side));
    }
    if let (Some(s), true, false) = (second, first.is_some(), lies) {
        for (v, text) in marks(&s) {
            let a = p.at(1., s.part(v));
            d.shapes.push(words((a.0 + gap, a.1), text, em, Paint(Colour::Soft, 1.), Side::Left));
        }
    }
    let band = p.long() / n as f32;
    if let Some(x) = &along {
        for (v, text) in x.marks().into_iter().map(|m| (m, (pen.axis)(m, x.step))) {
            let (a, b) = (p.at(x.part(v), 0.), p.at(x.part(v), 1.));
            d.shapes.push(Shape::Stroke { paint: Paint(Colour::Line, 1.), steps: vec![Step::Go(a.0, a.1), Step::Line(b.0, b.1)], wide: 1. });
            d.shapes.push(words((a.0, a.1 + em * 1.1), text, em, Paint(Colour::Soft, 1.), Side::Middle));
        }
    } else if lies {
        let every = ((em * 1.25 / band).ceil() as usize).max(1);
        for (i, l) in c.labels.iter().enumerate().step_by(every) {
            let a = p.at((i as f32 + 0.5) / n as f32, 0.);
            d.shapes.push(words((p.left - gap, a.1), pen.cut(l, em, p.left - left - gap + 1.), em, Paint(Colour::Soft, 1.), Side::Right));
        }
    } else {
        // Each has its own, or each second and so on, but none is cut unless there are few.
        let longest = c.labels.iter().map(|l| wide_of(l)).fold(0., f32::max);
        let mut every = (((longest + em * 0.55) / band).ceil() as usize).max(1);
        if n <= 8 || breaks {
            every = 1;
        }
        for (i, l) in c.labels.iter().enumerate().step_by(every) {
            let a = p.at((i as f32 + 0.5) / n as f32, 0.);
            let (room, low) = (band * every as f32 - em * 0.3, p.top + p.high + em * 1.05);
            if let Some((x, y)) = Some(room).filter(|r| breaks && wide_of(l) > *r).and_then(|r| twice(l, r)) {
                d.shapes.push(words((a.0, low), x, em, Paint(Colour::Soft, 1.), Side::Middle));
                d.shapes.push(words((a.0, low + em * 1.2), y, em, Paint(Colour::Soft, 1.), Side::Middle));
                continue;
            }
            let text = pen.cut(l, em, room);
            d.shapes.push(words((a.0, p.top + p.high + em * 1.05), text, em, Paint(Colour::Soft, 1.), Side::Middle));
        }
    }

    if ends {
        // As near to the end of its line as the others allow
        let own = first.unwrap_or(main);
        let mut all: Vec<(usize, f32)> = (0..c.series.len()).filter_map(|k| Some((k, p.at(1., own.part(all[k][n - 1]?.1)).1))).collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let step = em * 1.35;
        for i in 1..all.len() {
            all[i].1 = all[i].1.max(all[i - 1].1 + step);
        }
        let over = all.last().map_or(0., |l| (l.1 - (p.top + p.high)).max(0.));
        if over > 0. {
            let mut foot = p.top + p.high + step;
            for a in all.iter_mut().rev() {
                a.1 = a.1.min(foot - step);
                foot = a.1;
            }
        }
        let x = p.at((n as f32 - 0.5) / n as f32, 0.).0 + em * 0.75;
        for (k, y) in all {
            let text = pen.cut(&c.series[k].name, em, left + wide - x);
            // In the ink of words, with a dot in that of the line.
            d.shapes.push(Shape::Fill(dot(x + em * 0.25, y, em * 0.27), Paint(c.colour(k, usize::MAX), 1.)));
            d.shapes.push(words((x + em * 0.85, y), text, em, Paint(Colour::Ink, 0.9), Side::Left));
        }
    }

    // What it is all about: areas at the back, then bars, lines and dots.
    let of = |s: &crate::Series| if s.second { second.unwrap_or(main) } else { first.unwrap_or(main) };
    let bars: Vec<usize> = (0..c.series.len()).filter(|k| c.series[*k].kind == Kind::Bars).collect();
    let slots = if c.stack == Stack::Beside { bars.len() } else { 1 }.max(1) as f32;
    for (k, s) in c.series.iter().enumerate().filter(|s| s.1.kind == Kind::Area) {
        let own = of(s);
        let points = |end: fn(&(f64, f64)) -> f64| -> Vec<(f32, f32)> {
            all[k]
                .iter()
                .enumerate()
                .map(|(i, v)| p.at((i as f32 + 0.5) / n as f32, own.part(v.as_ref().map_or(0., end)).clamp(-0.02, 1.02)))
                .collect()
        };
        let (up, down) = (points(|e| e.1), points(|e| e.0));
        let mut steps = line(&up, s.smooth);
        for q in down.iter().rev() {
            steps.push(Step::Line(q.0, q.1));
        }
        steps.push(Step::Close);
        let colour = c.colour(k, usize::MAX);
        d.shapes.push(Shape::Fill(steps, Paint(colour, if c.stack == Stack::Beside { 0.16 } else { 0.5 })));
        d.shapes.push(Shape::Stroke { paint: Paint(colour, 1.), steps: line(&up, s.smooth), wide: 2. });
    }
    let thick = ((band * 0.74 - 2. * (slots - 1.)) / slots).min(em * if slots > 1. { 2.6 } else { 3.4 }).max(1.);
    for (nth, k) in bars.iter().copied().enumerate() {
        let s = &c.series[k];
        let own = of(s);
        let slot = if c.stack == Stack::Beside { nth } else { 0 } as f32;
        for (i, v) in all[k].iter().enumerate() {
            let Some((from, to)) = *v else { continue };
            let middle = band * (i as f32 + 0.5) + (slot - (slots - 1.) / 2.) * (thick + 2f32.min(thick * 0.25));
            let (a, mut b) = (own.part(from).clamp(0., 1.), own.part(to).clamp(0., 1.));
            // Something that is there is seen, however small.
            let one = 1. / if lies { p.wide } else { p.high };
            if to != from && (b - a).abs() < one {
                b = if to > from { a + one } else { a - one };
            }
            let is_last = c.stack == Stack::Beside || !bars[nth + 1..].iter().any(|o| all[*o][i].is_some_and(|e| (e.1 - e.0) * (to - from) > 0.));
            // A gap parts what lies on each other.
            let shy = if !is_last && (b - a).abs() > 4. * one { 1.5 * one * (b - a).signum() } else { 0. };
            let l = p.long();
            let (q, r) = (p.at((middle - thick / 2.) / l, a), p.at((middle + thick / 2.) / l, b - shy));
            let r_ = if is_last { 3f32.min(thick / 3.) } else { 0. };
            let colour = c.colour(k, i);
            d.shapes.push(Shape::Fill(bar(q, r, r_, lies), Paint(colour, 1.)));
            let area = [q.0.min(r.0), q.1.min(r.1), (r.0 - q.0).abs(), (r.1 - q.1).abs()];
            let tip = p.at(middle / l, b);
            d.hits.push(Hit { area, at: tip, nth: i, series: k });
            if c.values {
                let value = s.values[i].unwrap_or(0.);
                let text = (pen.value)(value);
                let long = wide_of(&text);
                if c.stack == Stack::Beside {
                    let sign = if to < 0. { -1. } else { 1. };
                    if lies {
                        let side = if sign > 0. { Side::Left } else { Side::Right };
                        d.shapes.push(words((tip.0 + sign * em * 0.5, tip.1), text, em, Paint(Colour::Ink, 0.85), side));
                    } else if long < band / slots + 2. {
                        d.shapes.push(words((tip.0, tip.1 - sign * em * 0.85), text, em, Paint(Colour::Ink, 0.85), Side::Middle));
                    }
                } else {
                    let (w, h) = (area[2], area[3]);
                    if w > long + em * 0.4 && h > em * 1.3 {
                        let on = match colour {
                            Colour::Own(c) => Colour::OnOwn(c),
                            Colour::Nth(n) => Colour::On(n),
                            c => c,
                        };
                        d.shapes.push(words((area[0] + w / 2., area[1] + h / 2.), text, em, Paint(on, 1.), Side::Middle));
                    }
                }
            }
        }
    }
    let ranges: Vec<usize> = (0..c.series.len()).filter(|k| c.series[*k].kind == Kind::Range).collect();
    if let Some(last) = ranges.last() {
        for i in 0..n {
            let own: Vec<f64> = ranges.iter().filter_map(|k| all[*k][i].map(|e| e.1)).collect();
            if own.is_empty() {
                continue;
            }
            let part = |v: f64| p.at((i as f32 + 0.5) / n as f32, main.part(v));
            let (a, b) = (part(own.iter().copied().fold(f64::MAX, f64::min)), part(own.iter().copied().fold(f64::MIN, f64::max)));
            d.shapes.push(Shape::Stroke { paint: Paint(Colour::Soft, 1.), steps: vec![Step::Go(a.0, a.1), Step::Line(b.0, b.1)], wide: 1.5 });
            if let Some((_, v)) = all[*last][i] {
                let q = part(v);
                let w = (band * 0.3).min(5.);
                d.shapes.push(Shape::Stroke {
                    paint: Paint(Colour::Nth(0), 1.),
                    steps: vec![Step::Go(q.0 - w, q.1), Step::Line(q.0 + w, q.1)],
                    wide: 2.,
                });
                d.hits.push(Hit { area: [q.0 - band / 2., b.1, band, a.1 - b.1], at: q, nth: i, series: *last });
            }
        }
    }
    for (k, s) in c.series.iter().enumerate().filter(|s| matches!(s.1.kind, Kind::Line | Kind::Dots | Kind::Area)) {
        let own = of(s);
        let colour = c.colour(k, usize::MAX);
        let place = |i: usize| -> Option<(f32, f32)> {
            let y = own.part(all[k][i]?.1);
            let x = match &along {
                Some(x) => x.part(s.along.get(i).copied().flatten()?),
                None => (i as f32 + 0.5) / n as f32,
            };
            ((-0.001..=1.001).contains(&y) && (-0.001..=1.001).contains(&x)).then(|| p.at(x, y))
        };
        let points: Vec<Option<(f32, f32)>> = (0..n).map(place).collect();
        if s.kind == Kind::Line || s.kind == Kind::Dots && s.line {
            for run in points.split(Option::is_none).filter(|r| r.len() > 1) {
                let run: Vec<(f32, f32)> = run.iter().flatten().copied().collect();
                d.shapes.push(Shape::Stroke { paint: Paint(colour, 1.), steps: line(&run, s.smooth), wide: 2.2 });
            }
        }
        let alone = |i: usize| (i == 0 || points[i - 1].is_none()) && points.get(i + 1).is_none_or(Option::is_none);
        let many = n > 60;
        for (i, q) in points.iter().enumerate().filter_map(|(i, q)| Some((i, (*q)?))) {
            if s.kind == Kind::Dots && (s.dots || !s.line) || s.kind != Kind::Dots && (s.dots && !many || s.kind == Kind::Line && alone(i)) {
                let r = if s.kind == Kind::Dots { if many { 3. } else { 4. } } else { 3.4 };
                d.shapes.push(Shape::Fill(dot(q.0, q.1, r + 1.5), Paint(Colour::Back, 1.)));
                d.shapes.push(Shape::Fill(dot(q.0, q.1, r), Paint(colour, if s.kind == Kind::Dots { 0.85 } else { 1. })));
            }
            let w = if is_cloud { 14. } else { band.clamp(8., 60.) };
            d.hits.push(Hit { area: [q.0 - w / 2., q.1 - 10., w, 20.], at: q, nth: i, series: k });
            if c.values && !is_cloud && s.kind == Kind::Line {
                let text = (pen.value)(s.values[i].unwrap_or(0.));
                if wide_of(&text) < band {
                    d.shapes.push(words((q.0, q.1 - em * 1.05), text, em, Paint(Colour::Ink, 0.85), Side::Middle));
                }
            }
        }
    }
}

/// From one corner to the other, with the end that is not on the axis a little round.
fn bar(from: (f32, f32), to: (f32, f32), r: f32, lies: bool) -> Vec<Step> {
    let ((x, y), (u, v)) = (from, to);
    if lies {
        // y is one side, v the other, x where it begins and u where it ends.
        let s = (u - x).signum();
        let r = r.min((u - x).abs() / 2.) * s;
        let q = r.abs() * (v - y).signum();
        vec![
            Step::Go(x, y),
            Step::Line(u - r, y),
            Step::Curve([u - r * 0.45, y, u, y + q * 0.45, u, y + q]),
            Step::Line(u, v - q),
            Step::Curve([u, v - q * 0.45, u - r * 0.45, v, u - r, v]),
            Step::Line(x, v),
            Step::Close,
        ]
    } else {
        let s = (v - y).signum();
        let r = r.min((v - y).abs() / 2.) * s;
        let q = r.abs() * (u - x).signum();
        vec![
            Step::Go(x, y),
            Step::Line(x, v - r),
            Step::Curve([x, v - r * 0.45, x + q * 0.45, v, x + q, v]),
            Step::Line(u - q, v),
            Step::Curve([u - q * 0.45, v, u, v - r * 0.45, u, v - r]),
            Step::Line(u, y),
            Step::Close,
        ]
    }
}

pub(crate) fn line(points: &[(f32, f32)], smooth: bool) -> Vec<Step> {
    let Some(first) = points.first() else { return vec![] };
    let mut steps = vec![Step::Go(first.0, first.1)];
    if !smooth {
        steps.extend(points[1..].iter().map(|p| Step::Line(p.0, p.1)));
        return steps;
    }
    // It goes no higher and no lower than the points it goes through.
    let n = points.len();
    let slope = |i: usize| {
        let d = |a: usize| (points[a + 1].1 - points[a].1) / (points[a + 1].0 - points[a].0).max(0.001);
        match i {
            0 => d(0),
            i if i == n - 1 => d(n - 2),
            i => {
                let (a, b) = (d(i - 1), d(i));
                if a * b <= 0. { 0. } else { 2. * a * b / (a + b) }
            }
        }
    };
    if n < 2 {
        return steps;
    }
    for i in 0..n - 1 {
        let (a, b) = (points[i], points[i + 1]);
        let w = (b.0 - a.0) / 3.;
        steps.push(Step::Curve([a.0 + w, a.1 + w * slope(i), b.0 - w, b.1 - w * slope(i + 1), b.0, b.1]));
    }
    steps
}
