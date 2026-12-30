//! Pies, rings and webs.

use std::f32::consts::{PI, TAU};

use crate::{Chart, Colour, Drawing, Hit, Paint, Pen, Scale, Shape, Side, Step, dot, words};

pub(crate) fn arc(c: (f32, f32), r: f32, from: f32, to: f32, into: &mut Vec<Step>) {
    let n = (((to - from).abs() / (PI / 2.)).ceil() as usize).max(1);
    let by = (to - from) / n as f32;
    let k = 4. / 3. * (by / 4.).tan() * r;
    for i in 0..n {
        let (a, b) = (from + by * i as f32, from + by * (i + 1) as f32);
        let p = |t: f32| (c.0 + r * t.cos(), c.1 + r * t.sin());
        let ((x, y), (u, v)) = (p(a), p(b));
        into.push(Step::Curve([x - k * a.sin(), y + k * a.cos(), u + k * b.sin(), v - k * b.cos(), u, v]));
    }
}

/// The parts of a whole. The names stand beside it, each with its share.
pub fn pie(c: &Chart, [left, top, wide, high]: [f32; 4], pen: &Pen, d: &mut Drawing) {
    let s = &c.series[0];
    let parts: Vec<(usize, f64)> = s.values.iter().enumerate().filter_map(|(i, v)| v.filter(|v| *v > 0.).map(|v| (i, v))).collect();
    let all: f64 = parts.iter().map(|p| p.1).sum();
    if all <= 0. {
        return;
    }
    let em = pen.size;
    let line = (em * 1.7).min(high / parts.len() as f32).max(em * 1.25);
    let share = |v: f64| {
        let p = v / all * 100.;
        if p >= 10. || p.fract().abs() < 0.05 { format!("{p:.0}%") } else { format!("{p:.1}%") }
    };
    let name = |i: usize| c.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
    let widest = parts.iter().map(|p| (pen.wide)(&name(p.0), em, false)).fold(0., f32::max);
    let shares = (pen.wide)("88.8%", em, true) + em;
    let is_beside = wide > high * 1.15;
    let rows = if is_beside { ((high / line) as usize).max(1) } else { 0 };
    let list = if is_beside { (widest + em * 1.3 + shares).min(wide * 0.52) } else { 0. };
    let r = (((wide - list - em * 1.5).max(em) / 2.).min(high / 2.)).max(4.);
    let centre =
        if is_beside { (left + r + ((wide - list - em * 1.5 - 2. * r) / 2.).max(0.), top + high / 2.) } else { (left + wide / 2., top + high / 2.) };
    let inner = r * c.hole.clamp(0., 0.9);
    let mut from = -PI / 2.;
    for (i, v) in &parts {
        let to = from + (v / all) as f32 * TAU;
        let paint = c.colour(0, *i);
        let mut steps = vec![];
        let at = |a: f32, r: f32| (centre.0 + r * a.cos(), centre.1 + r * a.sin());
        // The gap between two is as wide inside as outside.
        let gap = |r: f32| if parts.len() > 1 { (1. / r.max(1.)).min((to - from) / 4.) } else { 0. };
        let (a, b) = (from + gap(r), to - gap(r));
        let p = at(a, r);
        steps.push(Step::Go(p.0, p.1));
        arc(centre, r, a, b, &mut steps);
        if inner > 1. {
            let (a, b) = (from + gap(inner), to - gap(inner));
            let q = at(b, inner);
            steps.push(Step::Line(q.0, q.1));
            arc(centre, inner, b, a, &mut steps);
        } else if parts.len() > 1 {
            let q = at((from + to) / 2., (1. / ((to - from) / 2.).sin().abs().max(0.05)).min(r * 0.5));
            steps.push(Step::Line(q.0, q.1));
        }
        steps.push(Step::Close);
        d.shapes.push(Shape::Fill(steps, Paint(paint, 1.)));
        let middle = (from + to) / 2.;
        let at = at(middle, if inner > 1. { (r + inner) / 2. } else { r * 0.66 });
        // The share stands in the part if there is room for it.
        let text = share(*v);
        let size = em * 0.96;
        let across = (to - from).min(PI) * if inner > 1. { (r + inner) / 2. } else { r * 0.66 };
        let deep = if inner > 1. { r - inner } else { r };
        if across > (pen.wide)(&text, size, true) * 1.2 && deep > size * 2. {
            let on = match paint {
                Colour::Own(c) => Colour::OnOwn(c),
                Colour::Nth(n) => Colour::On(n),
                c => c,
            };
            d.shapes.push(words(at, text, size, Paint(on, 1.), Side::Middle).bold());
        }
        d.hits.push(Hit { area: [at.0 - deep / 3., at.1 - deep / 3., deep / 1.5, deep / 1.5], at, nth: *i, series: 0 });
        from = to;
    }
    d.plot = [centre.0 - r, centre.1 - r, 2. * r, 2. * r];
    if !is_beside {
        return;
    }
    let shown = if parts.len() > rows { rows.saturating_sub(1) } else { parts.len() };
    let x = (centre.0 + r + em * 1.6).min(left + wide - list);
    let mut y = top + (high - shown.max(1) as f32 * line - if shown < parts.len() { line } else { 0. }) / 2. + line / 2.;
    for (i, v) in parts.iter().take(shown) {
        d.shapes.push(Shape::Fill(dot(x + em * 0.36, y, em * 0.36), Paint(c.colour(0, *i), 1.)));
        let text = pen.cut(&name(*i), em, list - em * 1.3 - shares);
        d.shapes.push(words((x + em * 1.2, y), text, em, Paint(Colour::Ink, 1.), Side::Left));
        d.shapes.push(words((x + list, y), share(*v), em, Paint(Colour::Soft, 1.), Side::Right));
        y += line;
    }
    if shown < parts.len() {
        d.shapes.push(words((x + em * 1.2, y), "…", em, Paint(Colour::Soft, 1.), Side::Left));
    }
}

/// Each value on a ray of its own.
pub fn web(c: &Chart, [left, top, wide, high]: [f32; 4], pen: &Pen, d: &mut Drawing) {
    let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    if n < 3 {
        return;
    }
    let em = pen.size * 0.94;
    let all = || c.series.iter().flat_map(|s| s.values.iter().flatten().copied());
    let scale = Scale::new(all().fold(0., f64::min), all().fold(f64::MIN, f64::max), c.from, c.to, 4);
    let widest = c.labels.iter().map(|l| (pen.wide)(l, em, false)).fold(0., f32::max).min(wide * 0.25);
    let r = ((wide / 2. - widest - em).min(high / 2. - em * 1.8)).max(10.);
    let o = (left + wide / 2., top + high / 2.);
    let at = |i: usize, part: f32| {
        let a = TAU * i as f32 / n as f32 - PI / 2.;
        (o.0 + r * part * a.cos(), o.1 + r * part * a.sin())
    };
    let round = |part: &dyn Fn(usize) -> f32| {
        let mut steps: Vec<Step> = (0..n)
            .map(|i| {
                let p = at(i, part(i));
                if i == 0 { Step::Go(p.0, p.1) } else { Step::Line(p.0, p.1) }
            })
            .collect();
        steps.push(Step::Close);
        steps
    };
    for m in scale.marks().into_iter().filter(|m| *m > scale.from) {
        d.shapes.push(Shape::Stroke { paint: Paint(Colour::Line, 1.), steps: round(&|_| scale.part(m)), wide: 1. });
    }
    for i in 0..n {
        let p = at(i, 1.);
        d.shapes.push(Shape::Stroke { paint: Paint(Colour::Line, 1.), steps: vec![Step::Go(o.0, o.1), Step::Line(p.0, p.1)], wide: 1. });
        let q = at(i, 1. + em * 0.9 / r);
        let side = if (q.0 - o.0).abs() < 2. {
            Side::Middle
        } else if q.0 > o.0 {
            Side::Right
        } else {
            Side::Left
        };
        let side = match side {
            Side::Right => Side::Left,
            Side::Left => Side::Right,
            s => s,
        };
        let text = pen.cut(c.labels.get(i).map_or("", String::as_str), em, widest + 1.);
        d.shapes.push(words(q, text, em, Paint(Colour::Soft, 1.), side));
    }
    for (k, s) in c.series.iter().enumerate() {
        let colour = c.colour(k, usize::MAX);
        let part = |i: usize| s.values.get(i).copied().flatten().map_or(0., |v| scale.part(v).clamp(0., 1.));
        if c.series.len() < 4 {
            d.shapes.push(Shape::Fill(round(&part), Paint(colour, 0.12)));
        }
        d.shapes.push(Shape::Stroke { paint: Paint(colour, 1.), steps: round(&part), wide: 2. });
        for i in 0..n.min(s.values.len()) {
            let p = at(i, part(i));
            d.hits.push(Hit { area: [p.0 - 8., p.1 - 8., 16., 16.], at: p, nth: i, series: k });
        }
    }
    d.plot = [o.0 - r, o.1 - r, 2. * r, 2. * r];
}
