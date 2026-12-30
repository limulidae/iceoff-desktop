//! Where a number is between two others, and which numbers are worth a line.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub from: f64,
    pub to: f64,
    pub step: f64,
}

impl Scale {
    /// Ends and steps that are easy to read, for numbers between these two, with about so many lines.
    pub fn new(least: f64, most: f64, from: Option<f64>, to: Option<f64>, lines: usize) -> Self {
        // One line more or less may leave much less empty room.
        let all = [lines, lines + 1, lines.saturating_sub(1)].map(|n| Self::with(least, most, from, to, n));
        let long = |s: &Self| s.to - s.from;
        let best = all[1..].iter().filter(|s| s.lines() <= lines + 2 && s.lines() >= 2).min_by(|a, b| long(a).total_cmp(&long(b)));
        *best.filter(|b| long(b) < long(&all[0]) * 0.93).unwrap_or(&all[0])
    }

    fn lines(&self) -> usize {
        ((self.to - self.from) / self.step).round() as usize
    }

    fn with(least: f64, most: f64, from: Option<f64>, to: Option<f64>, lines: usize) -> Self {
        let (mut a, mut b) = (from.unwrap_or(least), to.unwrap_or(most));
        if !a.is_finite() || !b.is_finite() {
            (a, b) = (0., 1.);
        }
        if a >= b {
            (a, b) = if a == 0. { (0., 1.) } else { (a.min(0.), a.max(0.)) };
        }
        let step = nice((b - a) / lines.max(1) as f64);
        let up = if to.is_some() { b } else { (b / step - 1e-9).ceil() * step };
        let down = if from.is_some() { a } else { (a / step + 1e-9).floor() * step };
        Self { from: down, step, to: if up > down { up } else { down + step } }
    }

    pub fn part(&self, n: f64) -> f32 {
        ((n - self.from) / (self.to - self.from)) as f32
    }

    pub fn marks(&self) -> Vec<f64> {
        let first = (self.from / self.step - 1e-9).ceil();
        let made = (0..200).map(|i| (first + f64::from(i)) * self.step).take_while(|n| *n <= self.to + self.step * 1e-6);
        // Nothing is not a very small number less than nothing.
        made.map(|n| if n.abs() < self.step * 1e-6 { 0. } else { n }).collect()
    }
}

/// One, two, five or ten times a power of ten, not smaller than this.
fn nice(n: f64) -> f64 {
    if n <= 0. || !n.is_finite() {
        return 1.;
    }
    let power = 10f64.powf(n.log10().floor());
    let first = [1., 2., 2.5, 5., 10.].into_iter().find(|s| s * power >= n * (1. - 1e-9)).unwrap_or(10.);
    first * power
}

/// A number along an axis, given how far one mark is from the next: `20,000`, and `2萬` or `20K` where they get long.
pub fn short(n: f64, step: f64, chinese: bool) -> String {
    let units: &[(f64, &str)] =
        if chinese { &[(1e12, "兆"), (1e8, "億"), (1e4, "萬")] } else { &[(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")] };
    let most = n.abs().max(step);
    let (by, unit) = if most >= 1e4 { units.iter().copied().find(|u| step >= u.0 * 0.0999).unwrap_or((1., "")) } else { (1., "") };
    let (m, s) = (n / by, step / by);
    let places = (0..8).find(|p| ((s * 10f64.powi(*p)).round() - s * 10f64.powi(*p)).abs() < 1e-6).unwrap_or(8) as usize;
    let text = format!("{:.places$}", m.abs());
    let (whole, rest) = text.split_once('.').map_or((text.as_str(), ""), |(a, b)| (a, b));
    let mut made = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            made.push(',');
        }
        made.push(c);
    }
    if !rest.is_empty() {
        made.push('.');
        made.push_str(rest);
    }
    let is_zero = made.chars().all(|c| matches!(c, '0' | '.' | ','));
    if is_zero { "0".into() } else { format!("{}{made}{unit}", if n < 0. { "-" } else { "" }) }
}
