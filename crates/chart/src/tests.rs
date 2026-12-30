use std::fmt::Write;

use super::*;

#[test]
fn axes_are_easy_to_read() {
    let s = Scale::new(0., 87_300., None, None, 5);
    assert_eq!((s.from, s.to, s.step), (0., 100_000., 20_000.));
    assert_eq!(s.marks().iter().map(|m| short(*m, s.step, true)).collect::<Vec<_>>(), ["0", "2萬", "4萬", "6萬", "8萬", "10萬"]);
    assert_eq!(s.marks().iter().map(|m| short(*m, s.step, false)).collect::<Vec<_>>(), ["0", "20K", "40K", "60K", "80K", "100K"]);
    let s = Scale::new(-0.12, 0.43, None, None, 5);
    assert_eq!(s.marks().iter().map(|m| short(*m, s.step, true)).collect::<Vec<_>>(), ["-0.2", "-0.1", "0", "0.1", "0.2", "0.3", "0.4", "0.5"]);
    assert_eq!(short(1500., 500., true), "1,500");
    assert_eq!(short(1.5e8, 5e7, true), "1.5億");
    assert_eq!(short(25_000., 5_000., true), "2.5萬");
}

/// A picture of a chart, for looking at it.
fn svg(c: &Chart, w: f32, h: f32) -> String {
    let wide = |t: &str, size: f32, _: bool| t.chars().map(|c| if c.is_ascii() { 0.56 } else { 1. }).sum::<f32>() * size;
    let pen = Pen { axis: &|v, s| short(v, s, true), size: 12., value: &|v| short(v, v.abs().max(1.), true), wide: &wide };
    let d = c.draw(w, h, &pen);
    let inks = ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"];
    let ink = |p: Paint| {
        let c = match p.0 {
            Colour::Nth(i) => inks[i % 8].to_owned(),
            Colour::Own([r, g, b]) => format!("rgb({r},{g},{b})"),
            Colour::Ink => "#1c2733".into(),
            Colour::Soft => "#5c6875".into(),
            Colour::Faint => "#97a1ab".into(),
            Colour::Line => "#e6eaee".into(),
            Colour::Back | Colour::On(_) | Colour::OnOwn(_) => "#fff".into(),
        };
        (c, p.1)
    };
    let path = |s: &[Step]| {
        s.iter().fold(String::new(), |mut t, s| {
            let _ = match s {
                Step::Go(x, y) => write!(t, "M{x} {y}"),
                Step::Line(x, y) => write!(t, "L{x} {y}"),
                Step::Curve([a, b, c, d, e, f]) => write!(t, "C{a} {b} {c} {d} {e} {f}"),
                Step::Close => write!(t, "Z"),
            };
            t
        })
    };
    let mut made =
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>");
    for s in &d.shapes {
        let _ = match s {
            Shape::Fill(p, i) => write!(made, "<path d=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>", path(p), ink(*i).0, i.1),
            Shape::Stroke { steps, wide, paint } => write!(
                made,
                "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{}\" stroke-width=\"{wide}\" stroke-linejoin=\"round\"/>",
                path(steps),
                ink(*paint).0,
                paint.1
            ),
            Shape::Words { at, text, size, bold, paint, side, .. } => write!(
                made,
                "<text x=\"{}\" y=\"{}\" font-size=\"{size}\" font-family=\"Noto Sans TC, Noto Sans CJK TC, sans-serif\" font-weight=\"{}\" fill=\"{}\" text-anchor=\"{}\">{}</text>",
                at.0,
                at.1 + size * 0.36,
                if *bold { 600 } else { 400 },
                ink(*paint).0,
                ["start", "middle", "end"][*side as usize],
                text.replace('&', "&amp;").replace('<', "&lt;")
            ),
        };
    }
    made + "</svg>"
}

#[test]
fn charts_are_drawn() {
    let v = |a: &[f64]| a.iter().map(|n| Some(*n)).collect::<Vec<_>>();
    let s = |name: &str, kind, a: &[f64]| Series { kind, name: name.into(), values: v(a), ..Series::default() };
    let months: Vec<String> = (1..=12).map(|m| format!("{m} 月")).collect();
    let (a, b, c) = (
        [32., 41., 38., 52., 61., 58., 72., 69., 81., 77., 90., 104.].map(|n| n * 1e4),
        [28., 30., 35., 33., 40., 47., 45., 52., 50., 58., 61., 66.].map(|n| n * 1e4),
        [12., 15., 14., 19., 22., 21., 25., 24., 28., 33., 35., 38.].map(|n| n * 1e4),
    );
    let base = Chart { labels: months.clone(), legend: true, title: Some("每月營收".into()), ..Chart::default() };
    let shops = ["信義店", "板橋店", "中山店", "台中旗艦店", "高雄店"].map(str::to_owned).to_vec();
    let all: Vec<(&str, Chart)> = vec![
        ("bars", Chart { series: vec![s("台北", Kind::Bars, &a), s("台中", Kind::Bars, &b), s("高雄", Kind::Bars, &c)], ..base.clone() }),
        ("one", Chart { series: vec![s("台北", Kind::Bars, &a)], values: true, ..base.clone() }),
        (
            "stack",
            Chart {
                series: vec![s("台北", Kind::Bars, &a), s("台中", Kind::Bars, &b), s("高雄", Kind::Bars, &c)], stack: Stack::Up, ..base.clone()
            },
        ),
        (
            "whole",
            Chart {
                series: vec![s("台北", Kind::Area, &a), s("台中", Kind::Area, &b), s("高雄", Kind::Area, &c)],
                stack: Stack::Whole,
                ..base.clone()
            },
        ),
        (
            "line",
            Chart {
                series: vec![s("台北", Kind::Line, &a), s("台中", Kind::Line, &b), Series { smooth: true, dots: true, ..s("高雄", Kind::Line, &c) }],
                ..base.clone()
            },
        ),
        ("area", Chart { series: vec![s("台北", Kind::Area, &a)], ..base.clone() }),
        (
            "lies",
            Chart {
                labels: shops.clone(),
                lies: true,
                series: vec![s("成長", Kind::Bars, &[0.12, 0.45, -0.08, 0.31, 0.22])],
                title: Some("各店成長".into()),
                values: true,
                ..Chart::default()
            },
        ),
        (
            "pie",
            Chart {
                labels: shops.clone(),
                series: vec![s("業績", Kind::Pie, &[45., 30., 14., 8., 1.6])],
                title: Some("業績佔比".into()),
                ..Chart::default()
            },
        ),
        ("ring", Chart { hole: 0.6, labels: shops.clone(), series: vec![s("業績", Kind::Pie, &[45., 30., 14., 8., 1.6])], ..Chart::default() }),
        (
            "dots",
            Chart {
                names: (Some("坪數".into()), Some("總價（萬）".into())),
                series: vec![Series {
                    along: (0..40).map(|i| Some(15. + f64::from(i * 37 % 41))).collect(),
                    ..s("物件", Kind::Dots, &(0..40).map(|i| 600. + f64::from(i * 37 % 41) * 42. + f64::from(i * 53 % 17) * 30.).collect::<Vec<_>>())
                }],
                title: Some("坪數和總價".into()),
                ..Chart::default()
            },
        ),
        (
            "web",
            Chart {
                labels: shops,
                legend: true,
                series: vec![s("今年", Kind::Web, &[4., 3., 5., 4.5, 2.]), s("去年", Kind::Web, &[3., 4., 2., 3.5, 4.])],
                ..Chart::default()
            },
        ),
        ("two", Chart { series: vec![s("營收", Kind::Bars, &a), Series { second: true, ..s("毛利率", Kind::Line, &c.map(|n| n / 1e6)) }], ..base }),
    ];
    for (name, c) in all {
        let d = svg(&c, 460., 270.);
        assert!(!d.contains("NaN") && !d.contains("inf"), "{name}");
        if let Some(out) = std::env::var_os("ICEOFF_CHARTS_OUT") {
            std::fs::write(std::path::Path::new(&out).join(format!("{name}.svg")), d).unwrap();
        }
    }
}

mod dressed {
    use crate::dressed::{Axis, Cross, Dress, Frame, Labels, Letters, Piece, Says, Spot, Tools, Worn, draw};
    use crate::{Chart, Kind, Series, Side, Stack};

    fn letters() -> Letters<u8> {
        Letters { bold: false, ink: 0, italic: false, size: 10. }
    }

    fn axis() -> Axis<u8> {
        Axis {
            angle: None,
            back: false,
            code: None,
            cross: Cross::Zero,
            every: None,
            from: None,
            gone: false,
            grid: None,
            labels: Labels::Next,
            letters: letters(),
            line: None,
            log: None,
            step: None,
            ticks: (false, false),
            title: None,
            to: None,
        }
    }

    fn dress(n: u8) -> Dress<u8> {
        let worn = |k: u8| Worn {
            frame: Frame { edge: None, fill: Some(k + 1) },
            line: None,
            mark: None,
            out: 0.,
            outs: vec![],
            own: vec![],
            parts: vec![],
            says: None,
            sizes: vec![],
            smooth: false,
        };
        Dress {
            axes: [Some(axis()), Some(axis()), None, None],
            between: true,
            bubble: 1.,
            deep: None,
            gap: 1.,
            ground: Frame::default(),
            high_low: None,
            hole: 0.,
            legend: None,
            levels: vec![],
            overlap: 0.,
            place: Some(([0., 0., 1., 1.], true)),
            plot: Frame::default(),
            starts: 0.,
            title: None,
            up_down: None,
            worn: (0..n).map(worn).collect(),
        }
    }

    fn chart(kind: Kind, all: &[&[f64]]) -> Chart {
        let one = |v: &&[f64]| Series { kind, values: v.iter().map(|v| Some(*v)).collect(), ..Series::default() };
        Chart { labels: ["甲", "乙"].map(Into::into).to_vec(), series: all.iter().map(one).collect(), ..Chart::default() }
    }

    fn drawn(c: &Chart, d: &Dress<u8>) -> Vec<Piece<u8>> {
        let write = |code: Option<&str>, v: f64| if code == Some("0%") { format!("{:.0}%", v * 100.) } else { v.to_string() };
        draw(c, d, (200., 100.), &Tools { wide: &|t, l| t.chars().count() as f32 * l.size * 0.5, write: &write }).pieces
    }

    fn boxes(pieces: &[Piece<u8>]) -> Vec<(u8, [f32; 4])> {
        let of = |p: &Piece<u8>| match p {
            Piece::Fill(steps, c) => match steps[..] {
                [crate::Step::Go(x, y), _, crate::Step::Line(u, v), ..] => Some((*c, [x.min(u), y.min(v), x.max(u), y.max(v)])),
                _ => None,
            },
            _ => None,
        };
        pieces.iter().filter_map(of).collect()
    }

    #[test]
    fn bars_are_as_wide_as_the_gap_leaves_them() {
        // Two groups on 200: each has 100, for two bars and a gap as wide as one.
        let made = drawn(&chart(Kind::Bars, &[&[10., 5.], &[5., 10.]]), &dress(2));
        let all = boxes(&made);
        assert_eq!(all.len(), 4);
        assert!((all[0].1[2] - all[0].1[0] - 100. / 3.).abs() < 0.01, "{all:?}");
        assert!((all[2].1[0] - all[0].1[2]).abs() < 0.01, "the second stands beside the first: {all:?}");
    }

    #[test]
    fn a_part_of_the_whole_never_goes_beyond_it() {
        let c = Chart { stack: Stack::Whole, ..chart(Kind::Bars, &[&[3., 1.], &[1., 1.]]) };
        let mut d = dress(2);
        d.axes[1].as_mut().expect("values").code = Some("0%".into());
        let made = drawn(&c, &d);
        let says = |t: &str| made.iter().any(|p| matches!(p, Piece::Words { text, .. } if text == t));
        assert!(says("100%") && !says("120%"));
        assert!(boxes(&made).iter().any(|b| b.1[1].abs() < 0.01), "the bars reach the top");
    }

    #[test]
    fn a_label_says_what_it_was_asked_to() {
        let mut d = dress(1);
        let says = Says {
            between: " ".into(),
            by: (0., 0.),
            code: None,
            group: true,
            letters: letters(),
            series: false,
            share: true,
            spot: Spot::Middle,
            text: None,
            value: false,
        };
        d.worn[0].says = Some(says.clone());
        d.worn[0].own = vec![(1, None)];
        let made = drawn(&chart(Kind::Pie, &[&[3., 1.]]), &d);
        let words: Vec<_> =
            made.iter().filter_map(|p| if let Piece::Words { text, side, .. } = p { Some((text.as_str(), *side)) } else { None }).collect();
        assert_eq!(words, [("甲 75%", Side::Middle)]);
        d.worn[0].own = vec![(1, Some(Says { text: Some("只有 \u{e003}".into()), ..says }))];
        let made = drawn(&chart(Kind::Pie, &[&[3., 1.]]), &d);
        assert!(made.iter().any(|p| matches!(p, Piece::Words { text, .. } if text == "只有 25%")));
    }
}
