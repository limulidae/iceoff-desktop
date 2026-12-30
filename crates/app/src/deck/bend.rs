//! Words that follow a curve or fill a form: every letter becomes its shape, and every place of it goes somewhere else.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use iceoff_slides::Warp;

/// Where a place in words as wide and high as the first two goes, in a box as large as the last two.
pub fn bend(w: &Warp, (tw, th): (f32, f32), (bw, bh): (f32, f32)) -> impl Fn(f32, f32) -> (f32, f32) + use<> {
    let name = w.name.trim_start_matches("text").to_owned();
    let a = w.by.unwrap_or(match &*name {
        "Inflate" | "Deflate" => 0.1875,
        "InflateTop" | "InflateBottom" | "DeflateTop" | "DeflateBottom" => 0.4,
        "Wave1" | "Wave2" => 0.125,
        "DoubleWave1" | "Wave4" => 0.0625,
        "CanUp" | "CanDown" => 0.143,
        "RingInside" | "RingOutside" => 0.4,
        "SlantUp" | "SlantDown" | "CascadeUp" | "CascadeDown" => 0.444,
        "CurveUp" | "CurveDown" => 0.46,
        "Triangle" | "TriangleInverted" => 0.5,
        "FadeUp" | "FadeDown" | "FadeLeft" | "FadeRight" => 0.333,
        _ => 0.25,
    });
    let (tw, th) = (tw.max(1.), th.max(1.));
    move |x, y| {
        let follows = match &*name {
            "ArchUp" | "ArchUpPour" | "Circle" | "CirclePour" | "Button" | "ButtonPour" => Some(false),
            "ArchDown" | "ArchDownPour" => Some(true),
            _ => None,
        };
        if let Some(below) = follows {
            let (rx, ry) = (bw / 2., bh / 2.);
            // The feet stand on a circle that much smaller, and no more than all of it is used.
            let mean = ((rx + ry) / 2. - th / 2.).max(1.);
            let most = if name.starts_with("Circle") { TAU } else { PI };
            let k = (most * mean / tw).min(1.);
            let by = (x - tw / 2.) * k / mean;
            let (angle, deep) = if below { (FRAC_PI_2 - by, th - y) } else { (-FRAC_PI_2 + by, y) };
            return (rx + (rx - deep) * angle.cos(), ry + (ry - deep) * angle.sin());
        }
        let (u, v) = (x / tw, y / th);
        let hill = (u * PI).sin();
        let side = (2. * u - 1.).abs();
        let bowl = side * side;
        let (top, foot) = match &*name {
            "Inflate" => (a * (1. - hill), 1. - a * (1. - hill)),
            "InflateTop" => (a * (1. - hill), 1.),
            "InflateBottom" => (0., 1. - a * (1. - hill)),
            "Deflate" => (a * hill, 1. - a * hill),
            "DeflateTop" => (a * hill, 1.),
            "DeflateBottom" => (0., 1. - a * hill),
            "Wave1" | "Wave2" | "DoubleWave1" | "Wave4" => {
                let turns = if name.starts_with("Wave1") || name.starts_with("Wave2") { TAU } else { 2. * TAU };
                let s = (u * turns).sin() * if name == "Wave2" { 1. } else { -1. };
                (a + a * s, 1. - a + a * s)
            }
            "CanUp" | "RingInside" => (a * bowl, 1. - a + a * bowl),
            "CanDown" | "RingOutside" => (a * (1. - bowl), 1. - a * bowl),
            "SlantUp" => (a * (1. - u), 1. - a * u),
            "SlantDown" => (a * u, 1. - a * (1. - u)),
            "CascadeUp" => (a * (1. - u), 1.),
            "CascadeDown" => (a * u, 1.),
            "CurveUp" => (a * (1. - u) * (1. - u), 1. - a * (1. - (1. - u) * (1. - u))),
            "CurveDown" => (a * u * u, 1. - a * (1. - u * u)),
            "Triangle" => (a * side, 1.),
            "TriangleInverted" => (0., 1. - a * side),
            "Chevron" => (a * side, 1. - a * (1. - side)),
            "ChevronInverted" => (a * (1. - side), 1. - a * side),
            "FadeRight" => (a * u, 1. - a * u),
            "FadeLeft" => (a * (1. - u), 1. - a * (1. - u)),
            "Stop" => {
                let c = (a - u).max(u - 1. + a).max(0.);
                (c, 1. - c)
            }
            _ => (0., 1.),
        };
        let u = match &*name {
            "FadeUp" => 0.5 + (u - 0.5) * (1. - 2. * a * (1. - v)),
            "FadeDown" => 0.5 + (u - 0.5) * (1. - 2. * a * v),
            _ => u,
        };
        (u * bw, (top + (foot - top) * v) * bh)
    }
}
