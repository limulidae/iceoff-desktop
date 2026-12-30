//! Lines and bends, and what can be done to them.

pub use iceoff_chart::Step;

/// Moves, turns and stretches places: `x * a + y * c + e`, `x * b + y * d + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f32; 6]);

impl Default for Affine {
    fn default() -> Self {
        Self([1., 0., 0., 1., 0., 0.])
    }
}

impl Affine {
    pub fn moved(x: f32, y: f32) -> Self {
        Self([1., 0., 0., 1., x, y])
    }

    pub fn scaled(x: f32, y: f32) -> Self {
        Self([x, 0., 0., y, 0., 0.])
    }

    /// Clockwise, in degrees.
    pub fn turned(by: f32) -> Self {
        let (s, c) = by.to_radians().sin_cos();
        // A quarter is a quarter, and not almost one.
        let clean = |v: f32| if (v - v.round()).abs() < 1e-6 { v.round() } else { v };
        let (s, c) = (clean(s), clean(c));
        Self([c, s, -s, c, 0., 0.])
    }

    /// First this one, then another.
    #[must_use]
    pub fn then(self, o: Self) -> Self {
        let ([a, b, c, d, e, f], [g, h, i, j, k, l]) = (self.0, o.0);
        Self([a * g + b * i, a * h + b * j, c * g + d * i, c * h + d * j, e * g + f * i + k, e * h + f * j + l])
    }

    pub fn at(self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (x * a + y * c + e, x * b + y * d + f)
    }

    pub fn back(self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let n = a * d - b * c;
        let n = if n.abs() < 1e-12 { 1e-12 } else { n };
        Self([d / n, -b / n, -c / n, a / n, (c * f - d * e) / n, (b * e - a * f) / n])
    }

    /// Neither turns nor turns over, and is as wide as it is high.
    pub fn is_plain(self) -> bool {
        let [a, b, c, d, ..] = self.0;
        b.abs() < 1e-5 && c.abs() < 1e-5 && a > 0. && (a - d).abs() < 1e-4 * a.abs().max(1.)
    }

    /// Only moves and stretches.
    pub fn is_straight(self) -> bool {
        self.0[1].abs() < 1e-5 && self.0[2].abs() < 1e-5
    }

    /// How much larger things get.
    pub fn size(self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }

    pub fn step(self, s: &Step) -> Step {
        match *s {
            Step::Go(x, y) => {
                let p = self.at(x, y);
                Step::Go(p.0, p.1)
            }
            Step::Line(x, y) => {
                let p = self.at(x, y);
                Step::Line(p.0, p.1)
            }
            Step::Curve([a, b, c, d, e, f]) => {
                let (p, q, r) = (self.at(a, b), self.at(c, d), self.at(e, f));
                Step::Curve([p.0, p.1, q.0, q.1, r.0, r.1])
            }
            Step::Close => Step::Close,
        }
    }

    pub fn steps(self, s: &[Step]) -> Vec<Step> {
        s.iter().map(|s| self.step(s)).collect()
    }

    /// What lies around some place after it: left, top, width, height.
    pub fn around(self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let all = [self.at(x, y), self.at(x + w, y), self.at(x, y + h), self.at(x + w, y + h)];
        let least = all.iter().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let most = all.iter().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
        [least.0, least.1, most.0 - least.0, most.1 - least.1]
    }
}

/// Draws one line after the other.
#[derive(Clone, Debug, Default)]
pub struct Pen {
    pub steps: Vec<Step>,
    pub(crate) at: (f32, f32),
}

impl Pen {
    pub fn go(&mut self, x: f32, y: f32) -> &mut Self {
        self.steps.push(Step::Go(x, y));
        self.at = (x, y);
        self
    }

    pub fn line(&mut self, x: f32, y: f32) -> &mut Self {
        self.steps.push(Step::Line(x, y));
        self.at = (x, y);
        self
    }

    pub fn curve(&mut self, c: [f32; 6]) -> &mut Self {
        self.steps.push(Step::Curve(c));
        self.at = (c[4], c[5]);
        self
    }

    /// Bent to one place only.
    pub fn bend(&mut self, [x, y, tx, ty]: [f32; 4]) -> &mut Self {
        let (fx, fy) = self.at;
        let third = |a: f32, b: f32| a + (b - a) * 2. / 3.;
        self.curve([third(fx, x), third(fy, y), third(tx, x), third(ty, y), tx, ty])
    }

    pub fn close(&mut self) -> &mut Self {
        self.steps.push(Step::Close);
        self
    }

    pub fn all(&mut self, points: &[(f32, f32)]) -> &mut Self {
        for (i, p) in points.iter().enumerate() {
            if i == 0 {
                self.go(p.0, p.1)
            } else {
                self.line(p.0, p.1)
            };
        }
        self.close()
    }

    /// Along an ellipse of these halves, from where the pen is: at which angle that is, and how far to go, in degrees, clockwise.
    pub fn arc(&mut self, w: f32, h: f32, from: f32, by: f32) -> &mut Self {
        if by == 0. {
            return self;
        }
        let (w, h) = (w.abs().max(1e-4), h.abs().max(1e-4));
        // The angle as it is seen, as one of the circle that was pressed flat.
        let real = |deg: f32| {
            let r = deg.to_radians();
            let turns = (deg / 360.).floor();
            let t = (w * r.sin()).atan2(h * r.cos()).to_degrees().rem_euclid(360.);
            // Just below a whole turn is not nothing.
            let t = if deg.rem_euclid(360.) < 1e-3 && t > 359. { 0. } else { t };
            (t + turns * 360.).to_radians()
        };
        let (a, b) = (real(from), if by.abs() >= 360. { real(from) + by.signum() * std::f32::consts::TAU } else { real(from + by) });
        let (cx, cy) = (self.at.0 - w * a.cos(), self.at.1 - h * a.sin());
        let n = ((b - a).abs() / std::f32::consts::FRAC_PI_2 - 1e-3).ceil().max(1.);
        let one = (b - a) / n;
        let k = 4. / 3. * (one / 4.).tan();
        for i in 0..n as usize {
            let (s, e) = (a + one * i as f32, a + one * (i + 1) as f32);
            self.curve([
                cx + w * (s.cos() - k * s.sin()),
                cy + h * (s.sin() + k * s.cos()),
                cx + w * (e.cos() + k * e.sin()),
                cy + h * (e.sin() - k * e.cos()),
                cx + w * e.cos(),
                cy + h * e.sin(),
            ]);
        }
        self
    }

    pub fn oval(&mut self, cx: f32, cy: f32, w: f32, h: f32) -> &mut Self {
        self.go(cx - w, cy).arc(w, h, 180., 90.).arc(w, h, 270., 90.).arc(w, h, 0., 90.).arc(w, h, 90., 90.).close()
    }

    pub fn oval_back(&mut self, cx: f32, cy: f32, w: f32, h: f32) -> &mut Self {
        self.go(cx - w, cy).arc(w, h, 180., -90.).arc(w, h, 90., -90.).arc(w, h, 0., -90.).arc(w, h, 270., -90.).close()
    }

    pub fn rect(&mut self, l: f32, t: f32, r: f32, b: f32) -> &mut Self {
        self.all(&[(l, t), (r, t), (r, b), (l, b)])
    }

    pub fn round(&mut self, l: f32, t: f32, r: f32, b: f32, by: f32) -> &mut Self {
        self.go(l, t + by).arc(by, by, 180., 90.).line(r - by, t).arc(by, by, 270., 90.);
        self.line(r, b - by).arc(by, by, 0., 90.).line(l + by, b).arc(by, by, 90., 90.).close()
    }
}

/// Some lines as places only, near enough that nobody sees the difference.
pub fn flat(steps: &[Step], by: f32) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut all: Vec<(Vec<(f32, f32)>, bool)> = vec![];
    for s in steps {
        match *s {
            Step::Go(x, y) => all.push((vec![(x, y)], false)),
            Step::Line(x, y) => {
                if let Some(l) = all.last_mut() {
                    l.0.push((x, y));
                }
            }
            Step::Curve([a, b, c, d, e, f]) => {
                let Some(l) = all.last_mut() else { continue };
                let Some(&(x, y)) = l.0.last() else { continue };
                let long = (a - x).hypot(b - y) + (c - a).hypot(d - b) + (e - c).hypot(f - d);
                let n = ((long / by.max(0.01)).sqrt() * 1.2).ceil().clamp(2., 64.) as usize;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1. - t;
                    let (p, q, r, s) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                    l.0.push((p * x + q * a + r * c + s * e, p * y + q * b + r * d + s * f));
                }
            }
            Step::Close => {
                if let Some(l) = all.last_mut() {
                    l.1 = true;
                    let first = l.0.first().copied();
                    // What comes without lifting the pen begins where this began.
                    if let Some(p) = first {
                        all.push((vec![p], false));
                    }
                }
            }
        }
    }
    all.retain(|l| l.0.len() > 1);
    all
}

/// A line cut into pieces: so long each piece and each gap, one after the other.
pub fn dashed(steps: &[Step], pieces: &[f32]) -> Vec<Step> {
    if pieces.iter().sum::<f32>() <= 0.01 {
        return steps.to_vec();
    }
    let mut made = vec![];
    for (mut line, closed) in flat(steps, 1.) {
        if closed && let Some(&p) = line.first() {
            line.push(p);
        }
        let (mut nth, mut left, mut on) = (0, pieces[0], true);
        made.push(Step::Go(line[0].0, line[0].1));
        for w in line.windows(2) {
            let (mut a, b) = (w[0], w[1]);
            let mut long = (b.0 - a.0).hypot(b.1 - a.1);
            while long > left {
                let t = left / long;
                a = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                long -= left;
                made.push(if on { Step::Line(a.0, a.1) } else { Step::Go(a.0, a.1) });
                on = !on;
                nth = (nth + 1) % pieces.len();
                left = pieces[nth].max(0.01);
                if made.len() > 40_000 {
                    return made;
                }
            }
            left -= long;
            if on && long > 0. {
                made.push(Step::Line(b.0, b.1));
            }
        }
    }
    made
}

/// The box around some lines: left, top, right, bottom.
pub fn bounds(steps: &[Step]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    let mut see = |x: f32, y: f32| {
        let o = b.unwrap_or([x, y, x, y]);
        b = Some([o[0].min(x), o[1].min(y), o[2].max(x), o[3].max(y)]);
    };
    let mut at = (0., 0.);
    for s in steps {
        match *s {
            Step::Go(x, y) | Step::Line(x, y) => {
                see(x, y);
                at = (x, y);
            }
            Step::Curve([a, b, c, d, e, f]) => {
                // Where it bends furthest, and not the places it leans to.
                for i in 1..=8 {
                    let t = i as f32 / 8.;
                    let u = 1. - t;
                    let (p, q, r, s) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                    see(p * at.0 + q * a + r * c + s * e, p * at.1 + q * b + r * d + s * f);
                }
                at = (e, f);
            }
            Step::Close => {}
        }
    }
    b
}

/// Whether a place is inside some lines.
pub fn inside(steps: &[Step], x: f32, y: f32) -> bool {
    let mut n = 0i32;
    for (line, _) in flat(steps, 1.) {
        for (i, a) in line.iter().enumerate() {
            let b = line[(i + 1) % line.len()];
            if (a.1 <= y) != (b.1 <= y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                n += if a.1 < b.1 { 1 } else { -1 };
            }
        }
    }
    n != 0
}

/// How far a place is from some lines.
pub fn far(steps: &[Step], x: f32, y: f32) -> f32 {
    let mut least = f32::MAX;
    for (line, closed) in flat(steps, 1.) {
        let n = if closed { line.len() } else { line.len() - 1 };
        for i in 0..n {
            let (a, b) = (line[i], line[(i + 1) % line.len()]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
            least = least.min((a.0 + dx * t - x).hypot(a.1 + dy * t - y));
        }
    }
    least
}
