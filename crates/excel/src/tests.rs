use std::io::Read;

use iceoff_calc::{At, Drawing, Move, Reach, Sketch, Value, at};
use iceoff_chart::{Kind, Stack};

use super::*;

fn id(p: &str) -> (u32, At) {
    (0, at(p).unwrap())
}

fn part(file: &[u8], name: &str) -> String {
    Package::new(file.to_vec()).unwrap().text(name).unwrap_or_default()
}

#[test]
fn a_new_workbook_is_written_and_read() {
    let (excel, mut b) = Excel::fresh().unwrap();
    for (p, t) in [
        ("A1", "品名"),
        ("B1", "金額"),
        ("A2", "紙 & <筆>"),
        ("B2", "1,200"),
        ("B3", "2026/3/5"),
        ("B4", "=SUM(B2,1.5)"),
        ("C1", "=SEQUENCE(3)"),
        ("D1", "=IFS(B2>5,\"大\",TRUE,\"小\")"),
        ("E1", "=1/0"),
        ("F1", "TRUE"),
        ("A9", "紙 & <筆>"),
    ] {
        b.type_in(id(p), t);
    }
    b.look(0, area("A1:B1").unwrap(), |s| (s.bold, s.fill) = (true, Some([200, 220, 255])));
    let file = excel.save(&b).unwrap();
    let xml = part(&file, "xl/worksheets/sheet1.xml");
    assert!(xml.contains("cm=\"1\"") && xml.contains("ref=\"C1:C3\"") && xml.contains("_xlfn.IFS("), "{xml}");
    assert_eq!(part(&file, "xl/sharedStrings.xml").matches("<si>").count(), 3);
    let (again, c) = Excel::open(file.clone()).unwrap();
    for (x, y) in b.sheets()[0].rows.iter().zip(&c.sheets()[0].rows) {
        assert_eq!(x.0, y.0);
        for (p, q) in x.1.cells.iter().zip(&y.1.cells) {
            assert_eq!((p.0, &p.1.value, b.style_of(p.1.style).format.as_deref()), (q.0, &q.1.value, c.style_of(q.1.style).format.as_deref()));
        }
    }
    assert!(c.style_at(id("B1")).bold && c.style_at(id("B1")).fill == Some([200, 220, 255]));
    assert_eq!(c.filled(id("C1")), area("C1:C3"));
    assert_eq!(b.formula(id("D1")).unwrap().text, c.formula(id("D1")).unwrap().text);
    // Nothing changed is nothing written.
    let same = again.save(&c).unwrap();
    for n in ["xl/worksheets/sheet1.xml", "xl/workbook.xml", "xl/styles.xml", "xl/sharedStrings.xml", "[Content_Types].xml"] {
        assert_eq!(part(&file, n), part(&same, n), "{n}");
    }
}

fn folder() -> Option<std::path::PathBuf> {
    std::env::var_os("ICEOFF_SHEETS").map(Into::into)
}

fn all(folder: &std::path::Path, into: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(folder).unwrap().flatten() {
        if e.path().is_dir() {
            all(&e.path(), into);
        } else if e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("xlsx") || x.eq_ignore_ascii_case("xlsm")) {
            into.push(e.path());
        }
    }
}

/// A small picture, as a file.
fn dot() -> std::sync::Arc<Vec<u8>> {
    let hex = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d4944415478da63fcffff3f030005fe02fea72d1c800000000049454e44ae426082";
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>().into()
}

/// Everything that a person can do with charts and pictures, done in one workbook.
fn draw_about(b: &mut Book, first: u32) {
    let ids: Vec<u32> = b.sheets().iter().filter(|s| !s.is_other).map(|s| s.id).collect();
    for id in ids {
        let s = b.sheet_mut(id).unwrap();
        let n = s.drawings.len();
        for (i, d) in s.drawings.iter_mut().enumerate() {
            if i % 3 == 0 {
                d.from.at.row += 1;
                d.from.by = (3., 5.);
            }
            if let Sketch::Chart(g) = &mut d.what
                && i % 2 == 0
            {
                let g = std::sync::Arc::make_mut(g);
                (g.title, g.chart.title) = (vec![], Some("新的 <標題> & 更多".into()));
            }
        }
        if n > 2 {
            s.drawings.pop();
        }
        if id == first {
            let name = iceoff_calc::sheet_name(&s.name);
            let place = |a: &str| vec![iceoff_calc::read(&format!("{name}!{a}")).unwrap()];
            for (k, kind) in [Kind::Bars, Kind::Line, Kind::Area, Kind::Pie, Kind::Dots, Kind::Web].into_iter().enumerate() {
                let one = |n: &str| iceoff_chart::Series { dots: true, kind, name: n.into(), ..Default::default() };
                let feed = |c: &str| iceoff_calc::Feed {
                    along: place("$A$3:$A$9"),
                    labels: place("$A$3:$A$9"),
                    name: place(&format!("${c}$2")),
                    values: place(&format!("${c}$3:${c}$9")),
                };
                let is_pie = kind == Kind::Pie;
                let chart = iceoff_chart::Chart {
                    legend: true,
                    lies: k == 0,
                    names: (Some("橫".into()), Some("直".into())),
                    series: if is_pie { vec![one("一")] } else { vec![one("一"), one("二")] },
                    stack: if kind == Kind::Area { Stack::Up } else { Stack::Beside },
                    title: Some("自己做的".into()),
                    values: k == 0,
                    ..Default::default()
                };
                let feeds = if is_pie { vec![feed("B")] } else { vec![feed("B"), feed("C")] };
                let what = Sketch::Chart(iceoff_calc::Graph { chart, feeds, ..Default::default() }.into());
                let from = iceoff_calc::Spot { at: At::new(3, 5 + k as u32), by: (4., 0.) };
                s.drawings.push(Drawing { from, id: 1000 + k as u32, nth: None, to: Reach::Size(400., 240.), what });
            }
            let from = iceoff_calc::Spot { at: At::new(20, 2), by: (0., 2.) };
            s.drawings.push(Drawing { from, id: 2000, nth: None, to: Reach::Size(50., 40.), what: Sketch::Picture(dot()) });
        }
    }
}

/// What of the charts and pictures on a sheet did not come back.
fn other_drawings(a: &Sheet, b: &Sheet) -> Option<String> {
    if a.drawings.len() != b.drawings.len() {
        return Some(format!("{} things lay on it, now {}", a.drawings.len(), b.drawings.len()));
    }
    a.drawings.iter().zip(&b.drawings).find_map(|(x, y)| {
        let near = |a: iceoff_calc::Spot, b: iceoff_calc::Spot| a.at == b.at && (a.by.0 - b.by.0).abs() < 0.01 && (a.by.1 - b.by.1).abs() < 0.01;
        let same = match (&x.what, &y.what) {
            (Sketch::Chart(g), Sketch::Chart(h)) => {
                let series = |g: &iceoff_calc::Graph| g.chart.series.iter().map(|s| (s.kind, s.second)).collect::<Vec<_>>();
                let feeds = |g: &iceoff_calc::Graph| {
                    let text = |s: &iceoff_calc::Source| s.iter().map(|f| f.text.to_string()).collect::<Vec<_>>();
                    g.feeds.iter().map(|f| [text(&f.name), text(&f.values)]).collect::<Vec<_>>()
                };
                let mut all = [series(g), series(h)];
                all.iter_mut().for_each(|s| s.sort_by_key(|s| (s.0 as u8, s.1)));
                all[0] == all[1] && (feeds(g) == feeds(h) || series(g) != series(h)) && (g.chart.lies, g.chart.stack) == (h.chart.lies, h.chart.stack)
            }
            (a, b) => a == b,
        };
        (!same || !near(x.from, y.from)).then(|| format!("{x:?}\n   has become {y:?}"))
    })
}

/// Files that others made, if a folder with some is told: each opened, written as it is, changed, and opened again.
#[test]
fn files_of_others_come_back_as_they_were() {
    let Some(folder) = folder() else { return };
    let mut files = vec![];
    all(&folder, &mut files);
    files.sort();
    let out = std::env::var_os("ICEOFF_SHEETS_OUT").map(std::path::PathBuf::from);
    let (mut bad, mut other, mut reckoned) = (0, 0, 0);
    for (i, f) in files.iter().enumerate() {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let mut file = vec![];
        std::fs::File::open(f).unwrap().read_to_end(&mut file).unwrap();
        let start = std::time::Instant::now();
        let (excel, mut b) = match Excel::open(file.clone()) {
            Ok(o) => o,
            Err(e) => {
                println!("{}: {e:#}", f.display());
                bad += 1;
                continue;
            }
        };
        if start.elapsed().as_millis() > 1500 {
            println!("{name}: opened in {:?}", start.elapsed());
        }
        let same = excel.save(&b).unwrap();
        let package = Package::new(same).unwrap();
        for p in std::iter::once(&excel.workbook).chain(excel.leaves.iter().map(|l| &l.part)).filter(|p| !p.is_empty()) {
            if package.part(p) != excel.package.part(p) {
                println!("{name}: {p} is another though nothing was changed");
                other += 1;
            }
        }
        // All formulas reckoned here, against what the file says.
        let had: Vec<_> = b.formulas().map(|id| (id, b.value(id))).collect();
        if had.len() < 60_000 {
            b.reckon_all();
        }
        let mut wrong = 0;
        for (id, was) in had {
            let now = b.see(id);
            let alike = match (&was, now) {
                (Value::Number(a), Value::Number(b)) => (a - b).abs() <= 1e-9 * a.abs().max(1.),
                (Value::Empty, _) => true,
                (a, b) => a == b,
            };
            if !alike {
                wrong += 1;
                if wrong < 4 {
                    println!("{name} {}: ={} was {was:?}, is {now:?}", id.1, b.formula(id).map_or("", |f| &f.text));
                }
            }
        }
        reckoned += wrong;
        // Something typed, something in the way, something that looks another way.
        let first = b.sheets().iter().find(|s| !s.is_other).map(|s| s.id);
        if let Some(s) = first {
            b.type_in((s, At::new(1, 1)), "123.5");
            b.type_in((s, At::new(4, 0)), "新的字");
            b.step(|b| b.shift(Move { at: 2, by: 2, rows: true, sheet: s }));
            b.step(|b| b.shift(Move { at: 1, by: 1, rows: false, sheet: s }));
            b.look(s, area("A1:C3").unwrap(), |s| s.bold = !s.bold);
            b.clear_rules(s, &[area("A1:B4").unwrap()]);
            let look = Style { fill: Some([250, 220, 220]), ..Style::default() };
            b.add_rule(s, vec![area("A1:C9").unwrap()], iceoff_calc::When::Twice(true), look);
            if let Some(a) = b.sheet(s).unwrap().used().map(|u| Area { from: At::new(u.from.row, u.from.column), to: u.to }).filter(|a| a.rows() > 1)
            {
                let only = iceoff_calc::Only::Like { all: true, tests: vec!["<>".into()] };
                b.step(|b| b.filter(s, a, a.from.column, Some(only)));
            }
            b.set_pick(s, area("B2:B6").unwrap(), Some(["甲", "乙"].map(Into::into).to_vec()));
            draw_about(&mut b, s);
            let new = excel.save(&b).unwrap();
            if let Some(out) = &out {
                std::fs::write(out.join("before").join(format!("{i:04}-{name}")), excel.file()).unwrap();
                std::fs::write(out.join("after").join(format!("{i:04}-{name}")), &new).unwrap();
            }
            match Excel::open(new) {
                Err(e) => {
                    println!("{name}: not opened again: {e:#}");
                    bad += 1;
                }
                Ok((_, c)) => {
                    for (x, y) in b.sheets().iter().zip(c.sheets()) {
                        let of = |s: &Sheet| -> Vec<(u32, u32, Value)> {
                            let mut all = vec![];
                            for (r, row) in &s.rows {
                                all.extend(row.cells.iter().filter(|c| !c.1.value.is_empty()).map(|(c, cell)| (*r, *c, cell.value.clone())));
                            }
                            all
                        };
                        let (p, q) = (of(x), of(y));
                        let code = |v: &Value| if matches!(v, Value::Fault(_)) { "fault".to_owned() } else { format!("{v:?}") };
                        if let Some((a, b)) = p.iter().zip(&q).find(|(a, b)| (a.0, a.1, code(&a.2)) != (b.0, b.1, code(&b.2))) {
                            println!("{name} {}: {a:?} has become {b:?}", x.name);
                            bad += 1;
                        } else if x.rules.iter().map(|r| (&r.areas, &r.when)).ne(y.rules.iter().map(|r| (&r.areas, &r.when))) {
                            println!("{name} {}: {:?}\n   has become {:?}", x.name, x.rules, y.rules);
                            bad += 1;
                        } else if let Some(other) = other_drawings(x, y) {
                            println!("{name} {}: {other}", x.name);
                            bad += 1;
                        } else if x.picks.iter().map(|p| &p.areas).ne(y.picks.iter().map(|p| &p.areas))
                            && x.picks.iter().all(|p| p.from.is_none_or(|f| f < 100_000))
                        {
                            println!("{name} {}: {:?}\n   has become {:?}", x.name, x.picks, y.picks);
                            bad += 1;
                        } else if x.filters != y.filters {
                            println!("{name} {}: {:?} has become {:?}", x.name, x.filters, y.filters);
                            bad += 1;
                        } else if p.len() != q.len() || x.merged != y.merged || x.frozen != y.frozen {
                            println!("{name} {}: {} cells have become {}, merged {:?} {:?}", x.name, p.len(), q.len(), x.merged, y.merged);
                            bad += 1;
                        }
                    }
                }
            }
        }
    }
    println!("{} files, {bad} bad, {other} parts not the same, {reckoned} results not the same", files.len());
}

#[test]
fn what_is_looked_at_is_kept() {
    use iceoff_calc::{Only, Span};
    let (excel, mut b) = Excel::fresh().unwrap();
    for (r, row) in ["地區,到職日,業績", "台北,2024/3/5,120", "台中,2024/3/9,80", "高雄,2025/1/2,\"1500", ",2025/7/1,300"].iter().enumerate()
    {
        for (c, t) in row.split(',').enumerate() {
            b.type_in((0, At::new(r as u32, c as u32)), t.trim_start_matches('"'));
        }
    }
    let a = b.to_filter(0, At::new(1, 1)).unwrap();
    let asks = [
        Only::These { blank: true, days: vec![], texts: vec!["台北".into(), "R&D \"甲\"".into()] },
        Only::These {
            blank: false,
            days: vec![Span { day: None, month: None, year: 2024 }, Span { day: Some(1), month: Some(7), year: 2025 }],
            texts: vec![],
        },
        Only::Like { all: true, tests: vec![">=100".into(), "<>".into()] },
        Only::Top { least: true, many: 3., percent: false },
        Only::Mean { above: false },
    ];
    for (i, o) in asks.iter().enumerate() {
        let c = i.min(2) as u32;
        b.step(|b| b.filter(0, a, c, Some(o.clone())));
        let file = excel.save(&b).unwrap();
        let (again, c2) = Excel::open(file.clone()).unwrap();
        assert_eq!(c2.sheets()[0].filters, b.sheets()[0].filters, "{}", part(&file, "xl/worksheets/sheet1.xml"));
        assert_eq!(c2.filter_seen(0), b.filter_seen(0));
        assert_eq!(c2.filter_missed(0), 0);
        assert!(part(&file, "xl/workbook.xml").contains("name=\"_xlnm._FilterDatabase\" localSheetId=\"0\" hidden=\"1\""));
        assert_eq!(part(&again.save(&c2).unwrap(), "xl/worksheets/sheet1.xml"), part(&file, "xl/worksheets/sheet1.xml"));
    }
}

#[test]
fn rules_are_kept_and_written() {
    use iceoff_calc::{Compare, Has, Mark, Signs, Style, When, read};
    let (excel, mut b) = Excel::fresh().unwrap();
    for r in 0..12 {
        b.type_in((0, At::new(r, 1)), &(r * 7 % 10).to_string());
    }
    let look = Style { bold: true, fill: Some([250, 220, 220]), ink: Some([160, 20, 20]), ..Style::default() };
    let a = area("B1:B12").unwrap();
    let all = [
        When::Compared(Compare::Between, vec![read("3").unwrap(), read("$B$2+1").unwrap()]),
        When::True(read("AND(B1<>\"\",B1<TODAY())").unwrap()),
        When::Top { least: true, many: 3., percent: false },
        When::Mean { above: false, by: 0., equal: false },
        When::Twice(true),
        When::Words(Has::In, "a\"<b".into()),
        When::Blank(true),
        When::Shade(vec![(Mark::Least, [255, 255, 255]), (Mark::Most, [200, 0, 0])]),
        When::Bar { alone: false, from: Mark::Number(0.), ink: [1, 2, 3], to: Mark::Most },
        When::Signs {
            alone: true,
            back: false,
            from: vec![(Mark::Percent(0.), true), (Mark::Percent(33.), true), (Mark::Percent(67.), false)],
            kind: Signs::Dots,
        },
    ];
    for w in &all {
        let picture = matches!(w, When::Shade(_) | When::Bar { .. } | When::Signs { .. });
        b.step(|b| {
            b.add_rule(0, vec![a], w.clone(), if picture { Style::default() } else { look.clone() });
            vec![]
        });
    }
    let file = excel.save(&b).unwrap();
    if let Some(out) = std::env::var_os("ICEOFF_SHEETS_OUT") {
        std::fs::write(std::path::Path::new(&out).join("after/rules.xlsx"), &file).unwrap();
        std::fs::write(std::path::Path::new(&out).join("before/rules.xlsx"), excel.file()).unwrap();
    }
    let same = |a: &Book, b: &Book| {
        let of = |b: &Book| {
            b.sheets()[0].rules.iter().map(|r| (r.areas.clone(), r.when.clone(), r.look.fill, r.look.ink, r.look.bold)).collect::<Vec<_>>()
        };
        assert_eq!(of(a), of(b));
    };
    let (excel, mut c) = Excel::open(file.clone()).unwrap();
    same(&b, &c);
    let sheet = "xl/worksheets/sheet1.xml";
    assert_eq!(part(&excel.save(&c).unwrap(), sheet), part(&file, sheet));
    // Taken away from some cells, with another one put in, after a row has come before them.
    c.step(|c| {
        let mut all = c.shift(Move { at: 0, by: 2, rows: true, sheet: 0 });
        c.clear_rules(0, &[area("B3:B5").unwrap()]);
        c.add_rule(0, vec![area("A1").unwrap()], When::Blank(false), look.clone());
        c.sheet_mut(0).unwrap().rules.retain(|r| r.when != When::Twice(true));
        all.clear();
        all
    });
    assert_eq!(c.sheets()[0].rules[1].areas, [area("B6:B14").unwrap()]);
    let (_, d) = Excel::open(excel.save(&c).unwrap()).unwrap();
    same(&c, &d);
    assert!(d.sheets()[0].rules.iter().any(|r| matches!(&r.when, When::True(f) if &*f.text == "AND(B6<>\"\",B6<TODAY())")));
}

#[test]
fn lists_are_kept_and_written() {
    use iceoff_calc::{List, read};
    let (excel, mut b) = Excel::fresh().unwrap();
    b.type_in(id("A1"), "狀態");
    let words = |all: &[&str]| all.iter().map(|w| std::sync::Arc::from(*w)).collect::<Vec<_>>();
    b.set_pick(0, area("A2:A9").unwrap(), Some(words(&["已出貨", "待付款 & \"急\""])));
    let file = excel.save(&b).unwrap();
    let (excel, mut c) = Excel::open(file.clone()).unwrap();
    let lists = |b: &Book| b.sheets()[0].picks.iter().map(|p| (p.areas.clone(), p.list.clone())).collect::<Vec<_>>();
    assert_eq!(lists(&b), lists(&c));

    // A file of Excel's own: a number between two, a list from cells, and one from another sheet.
    let sheet = part(&file, "xl/worksheets/sheet1.xml");
    let from = sheet.find("<dataValidations").unwrap();
    let to = sheet.find("</dataValidations>").unwrap() + "</dataValidations>".len();
    let new = "<dataValidations count=\"2\"><dataValidation type=\"whole\" allowBlank=\"1\" sqref=\"C1:C9\"><formula1>1</formula1><formula2>9</formula2></dataValidation><dataValidation type=\"list\" allowBlank=\"1\" prompt=\"選一個\" sqref=\"D2:D5 F1\"><formula1>$H$1:$H$3</formula1></dataValidation></dataValidations>";
    let end = "<extLst><ext uri=\"{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:dataValidations count=\"1\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:dataValidation type=\"list\" allowBlank=\"1\"><x14:formula1><xm:f>Sheet1!$G$5:$G$7</xm:f></x14:formula1><xm:sqref>E3</xm:sqref></x14:dataValidation></x14:dataValidations></ext></extLst></worksheet>";
    let made = format!("{}{new}{}", &sheet[..from], &sheet[to..]).replace("</worksheet>", end);
    let own = Package::new(file).unwrap().with(&[("xl/worksheets/sheet1.xml".into(), made.into_bytes())].into()).unwrap();
    let (excel2, mut d) = Excel::open(own).unwrap();
    let kinds: Vec<bool> = d.sheets()[0].picks.iter().map(|p| p.list == List::Other).collect();
    assert_eq!(kinds, [true, false, false]);
    // Rows that come move all of them, and nothing else about them is another.
    d.step(|b| b.shift(Move { at: 0, by: 1, rows: true, sheet: 0 }));
    let xml = part(&excel2.save(&d).unwrap(), "xl/worksheets/sheet1.xml");
    assert!(
        xml.contains("prompt=\"選一個\"") && xml.contains("sqref=\"D3:D6 F2\"") && xml.contains("$H$2:$H$4") && xml.contains("<xm:sqref>E4<"),
        "{xml}"
    );
    // One is changed, one goes.
    d.sheet_mut(0).unwrap().picks[2].list = List::Cells(read("$G$1:$G$2").unwrap());
    d.sheet_mut(0).unwrap().picks[2].areas = vec![area("E4:E9").unwrap()];
    d.set_pick(0, area("D1:F3").unwrap(), None);
    let file = excel2.save(&d).unwrap();
    let xml = part(&file, "xl/worksheets/sheet1.xml");
    assert!(!xml.contains("x14:dataValidation") && !xml.contains("<extLst>") && xml.contains("count=\"3\""), "{xml}");
    let (_, e) = Excel::open(file).unwrap();
    assert_eq!(lists(&d), lists(&e));

    // Without any there is no list of them.
    c.set_pick(0, area("A1:A20").unwrap(), None);
    assert!(!part(&excel.save(&c).unwrap(), "xl/worksheets/sheet1.xml").contains("dataValidation"));
}
