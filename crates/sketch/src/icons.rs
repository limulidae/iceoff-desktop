//! Small pictures for what is written, found by its words.

use std::sync::{Arc, OnceLock};

use iceoff_slides::{Form, Own, OwnPath, OwnStep, Shade};

pub struct Icon {
    pub name: &'static str,
    han: Vec<&'static str>,
    latin: Vec<&'static str>,
    /// What lies behind it in a lighter colour, and its lines.
    pub soft: &'static str,
    pub lines: &'static str,
}

pub fn all() -> &'static [Icon] {
    static ALL: OnceLock<Vec<Icon>> = OnceLock::new();
    ALL.get_or_init(|| {
        let one = |l: &'static str| {
            let mut f = l.split('\t');
            let mut next = || f.next().unwrap_or("");
            let (name, han, latin) =
                (next(), next().split(' ').filter(|w| !w.is_empty()).collect(), next().split(' ').filter(|w| !w.is_empty()).collect());
            Icon { han, latin, name, soft: next(), lines: next() }
        };
        include_str!("../assets/icons.tsv").lines().map(one).collect()
    })
}

pub fn named(name: &str) -> Option<&'static Icon> {
    all().iter().find(|i| i.name == name)
}

/// The one that shows best what some words are about: by its longest word, and rather one that stands early.
fn best(text: &str, taken: &[&str]) -> Option<(f32, &'static Icon)> {
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_ascii_alphanumeric() && c != '&').filter(|w| !w.is_empty()).collect();
    let mut found: Option<(f32, &Icon)> = None;
    for i in all().iter().filter(|i| !taken.contains(&i.name)) {
        let han = i.han.iter().filter_map(|w| {
            let at = low.find(w)?;
            // One letter alone is often a part of another word.
            let n = w.chars().count() as f32;
            (n > 1. || low.chars().count() < 4).then(|| n * 10. - low[..at].chars().count() as f32 * 0.3)
        });
        let latin = i.latin.iter().filter_map(|w| words.iter().position(|o| stem(o) == stem(w)).map(|n| 14. + w.len() as f32 * 0.4 - n as f32 * 0.8));
        for v in han.chain(latin) {
            if found.is_none_or(|f| v > f.0) {
                found = Some((v, i));
            }
        }
    }
    found
}

/// A word without what only says that there are more of it, or that it goes on.
fn stem(w: &str) -> &str {
    let cut = ["ing", "ies", "es", "ed", "s", "e", "y"].iter().find_map(|end| w.strip_suffix(end).filter(|w| w.len() > 3));
    cut.unwrap_or(w)
}

/// What stands for what is counted.
pub fn for_unit(of: &str) -> Option<&'static Icon> {
    named(match of {
        "元" | "塊" | "块" | "$" | "美元" | "美金" | "台幣" | "台币" => "coins",
        "人" | "位" | "名" | "人次" | "people" | "users" | "customers" => "users-three",
        "家" | "間" | "间" | "stores" => "storefront",
        "分鐘" | "分钟" | "小時" | "小时" | "秒" | "hours" | "minutes" => "clock",
        "天" | "週" | "周" | "個月" | "个月" | "年" | "工作天" | "days" | "weeks" | "months" | "years" => "calendar-check",
        "件" | "箱" | "包" => "package",
        "單" | "单" | "筆" | "笔" | "orders" => "shopping-cart",
        "戶" | "户" => "house",
        "%" => "chart-pie-slice",
        "台" | "輛" | "辆" => "truck",
        _ => return None,
    })
}

/// One for each point, each another one: from what it is about, and only then from what is said of it.
pub fn choose(points: &[(&str, &str)]) -> Vec<Option<&'static Icon>> {
    let mut taken: Vec<&str> = vec![];
    points
        .iter()
        .map(|(head, rest)| {
            let one = best(head, &taken).or_else(|| best(rest, &taken).filter(|b| b.1.name != "play-circle"))?.1;
            taken.push(one.name);
            Some(one)
        })
        .collect()
}

/// Lines and bends of an icon as a shape that is as large as somebody wants it.
pub fn form(path: &str) -> Form {
    let mut steps = vec![];
    let mut all = path;
    while let Some(c) = all.chars().next() {
        let end = all[1..].find(|c: char| c.is_ascii_uppercase()).map_or(all.len(), |i| i + 1);
        let v: Vec<Arc<str>> = all[1..end]
            .split(' ')
            .filter(|v| !v.is_empty())
            .map(|v| Arc::from(((v.parse::<f32>().unwrap_or(0.) * 10.).round() as i32).to_string()))
            .collect();
        let at = |i: usize| v.get(i).cloned().unwrap_or_else(|| "0".into());
        steps.push(match c {
            'M' => OwnStep::Go([at(0), at(1)]),
            'L' => OwnStep::Line([at(0), at(1)]),
            'C' => OwnStep::Curve([at(0), at(1), at(2), at(3), at(4), at(5)]),
            _ => OwnStep::Close,
        });
        all = &all[end..];
    }
    Form::Own(Arc::new(Own { guides: vec![], paths: vec![OwnPath { bare: false, shade: Shade::Plain, size: (2560., 2560.), steps }], words: None }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_show_what_is_written() {
        let name = |t: &str| best(t, &[]).map_or("", |i| i.1.name);
        for (says, wanted) in [
            ("提醒", "bell"),
            ("管道太多，每家銀行都不一樣", "bank"),
            ("拍照", "camera"),
            ("會計", "calculator"),
            ("Marketing plan", "megaphone"),
            ("咖啡豆", "coffee"),
            ("门店", ""),
            ("我們", ""),
        ] {
            assert_eq!(name(says), wanted, "{says}");
        }
        assert!(all().len() > 200 && all().iter().all(|i| !i.lines.is_empty()));
        let two = choose(&[("提醒", ""), ("提醒店主", "")]);
        assert!(two[0].is_some() && two[1].is_none());
        let Form::Own(o) = form(named("bell").unwrap().lines) else { panic!() };
        assert!(matches!(o.paths[0].steps[0], OwnStep::Go(_)) && o.paths[0].steps.len() > 8);
    }
}
