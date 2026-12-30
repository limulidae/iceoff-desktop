//! Asks a real AI, through a real AnyOwl, for what people ask for most, and shows what the document would look like afterwards.
//! try DOCUMENTS-FOLDER, with ANYOWL_HOME where AnyOwl keeps its things.

use std::sync::Arc;
use std::time::Instant;

use iceoff_ai::{Answer, Event, Leaf, Matter, Owl, Passage, Talk, answer, question, talk, talk_question, text};
use iceoff_doc::{Block, Role, loss, soak, unknown};

struct Try {
    file: &'static str,
    /// The words the first block begins with, and how many blocks it is about.
    from: &'static str,
    blocks: usize,
    wish: &'static str,
}

const fn t(file: &'static str, from: &'static str, blocks: usize, wish: &'static str) -> Try {
    Try { blocks, file, from, wish }
}

const TRIES: [Try; 9] = [
    t("contract", "任一方欲提前", 1, "更好懂"),
    t("contract", "逾期超過十日", 1, "更短"),
    t("contract", "第四條", 3, "更好懂"),
    t("report", "本季新增 214", 1, "更短"),
    t("report", "", 1, "把這張表照本季的金額從少排到多"),
    t("report", "企業方案在十一月", 1, "企業方案占本季營收幾成？"),
    t("report", "雲端費用較上季", 1, "翻成英文"),
    t("notes", "場地比想像中亮", 1, "改成清單，一點一件事"),
    t("notes", "+", 1, "寫一封短信給房東，約時間點交，順便問迴路和冷氣"),
];

/// A question and its answer, and after how long its first word came and its last.
fn asked(owl: &Owl, system: &str, text: &str, wish: &str) -> Result<String, String> {
    let began = Instant::now();
    let mut first = None;
    let mut end = Err(String::new());
    owl.ask(system, text, wish, |e| match e {
        Event::Text(_) => {
            first.get_or_insert_with(|| began.elapsed().as_secs_f32());
        }
        Event::Done(text) => end = Ok(text),
        Event::Failed(t) => end = Err(format!("{:?} {}", t.why, t.said)),
        _ => {}
    });
    println!("--- answer, first word after {:.1} s, all after {:.1} s", first.unwrap_or(0.), began.elapsed().as_secs_f32());
    end
}

/// Presentations: one from a report, one from a sentence, and then a page and all of them changed.
fn slides(owl: &Owl, report: &str) {
    let mut pages: Vec<Leaf> = vec![];
    for (from, only, wish) in [
        (None, None, "跟第一次開咖啡店的人講怎麼選地點，五頁"),
        (Some(report), None, "做成給董事會的簡報，六頁"),
        (None, Some(2), "更短"),
        (None, Some(3), "幫我寫講稿"),
        (None, None, "翻成英文"),
    ] {
        println!("=== slides | {wish}{}", if from.is_some() { " | from the report" } else { "" });
        let there: &[Leaf] = if only.is_none() && wish != "翻成英文" { &[] } else { &pages };
        let (system, text) = talk_question(&Matter { from, only, pages: there, today: "2026-12-30" }, wish);
        match asked(owl, &system, &text, wish) {
            Err(why) => println!("FAILED {why}"),
            Ok(raw) => {
                println!("{raw}\n--- understood as");
                match talk(&raw, true) {
                    Talk::Note(n) => println!("NOTE {n}"),
                    Talk::Pages(all) => {
                        for p in &all {
                            println!(
                                "{:?} gone {} | {:?} | {:?} | {} points | {} lines to say",
                                p.nth,
                                p.gone,
                                p.title,
                                p.under,
                                p.points.len(),
                                p.notes.len()
                            );
                        }
                        let said = all.iter().map(Leaf::text).collect::<Vec<_>>().join("\n");
                        println!("--- figures from nowhere: {:?}", unknown(&said, &text));
                        if there.is_empty() {
                            pages = all.into_iter().enumerate().map(|(i, p)| Leaf { nth: Some(i + 1), ..p }).collect();
                        }
                    }
                }
            }
        }
    }
}

fn main() {
    let folder = std::env::args().nth(1).expect("the folder with the documents");
    let owl = Owl::new(std::env::temp_dir().join("iceoff-try.token"), "iceoff", "A try");
    if std::env::args().nth(2).is_some_and(|w| w == "slides") {
        let file = std::fs::read_to_string(format!("{folder}/report.iceoff")).unwrap();
        let file: serde_json::Value = serde_json::from_str(&file).unwrap();
        let all: Vec<Arc<Block>> = serde_json::from_value::<Vec<Block>>(file["blocks"].clone()).unwrap().into_iter().map(Arc::new).collect();
        return slides(&owl, &text(&all, &mut 0));
    }
    for one in &TRIES {
        let file = std::fs::read_to_string(format!("{folder}/{}.iceoff", one.file)).unwrap();
        let file: serde_json::Value = serde_json::from_str(&file).unwrap();
        let mut all: Vec<Arc<Block>> = serde_json::from_value::<Vec<Block>>(file["blocks"].clone()).unwrap().into_iter().map(Arc::new).collect();
        if one.from == "+" {
            all.push(Arc::new(Block::para(Role::Body, "")));
        }
        let from = match one.from {
            "" => all.iter().position(|b| b.as_table().is_some()),
            "+" => Some(all.len() - 1),
            from => all.iter().position(|b| b.words(0).text().starts_with(from)),
        };
        let range = from.map(|f| f..f + one.blocks).unwrap();
        let (system, text_) = question(&all, &Passage { blocks: range.clone(), words: None }, one.wish);
        println!("=== {} | {}", one.file, one.wish);
        println!("--- before\n{}", text(&all[range.clone()], &mut 0));
        match asked(&owl, &system, &text_, one.wish) {
            Err(why) => println!("FAILED {why}"),
            Ok(raw) => match answer(&raw, true, &all, &all[range.clone()], one.wish) {
                Answer::Note(note) => println!("NOTE {note}"),
                Answer::Blocks(new) => {
                    println!("{}", text(&new.iter().cloned().map(Arc::new).collect::<Vec<_>>(), &mut 0));
                    let mut after = all[..range.start].to_vec();
                    let new = soak(&all[range.clone()], &new, false);
                    let end = range.start + new.len();
                    after.extend(new);
                    after.extend_from_slice(&all[range.end..]);
                    println!("--- told beside it: {:?}", loss(&after, range.start..end));
                }
            },
        }
    }
}
