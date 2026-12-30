//! Opens Word files and writes them back: round FILE... [--to FOLDER]
//! Says of each what was read, whether it comes back as it was, and whether changing one word changes anything else.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iceoff_doc::{Block, Editor, Look, Rich, Role};
use iceoff_word::Word;

fn size(file: &[u8]) -> Option<(u32, u32)> {
    // Only what a PNG says of itself; the rest is taken for a square.
    match file {
        [0x89, b'P', ..] => Some((u32::from_be_bytes(file.get(16..20)?.try_into().ok()?), u32::from_be_bytes(file.get(20..24)?.try_into().ok()?))),
        [0xff, 0xd8, ..] | [b'G', b'I', ..] => Some((100, 100)),
        _ => None,
    }
}

fn plain(b: &Block) -> String {
    // What Word counts is another number once something before it is gone.
    let words: Vec<String> =
        (0..b.slots()).map(|s| b.words(s).slice(b.words(s).lead()..b.words(s).len()).text().replace('\u{2028}', "⏎").replace('\t', "→")).collect();
    match b {
        Block::Para(p) => format!("{:?}/{} {}", p.role, p.depth, words[0]),
        Block::Picture(p) => format!("Picture {:?} {:.2}", p.size, p.share),
        Block::Table(t) => format!("Table {}x{} head {} [{}]", t.rows.len(), t.columns(), t.head, words.join(" | ")),
    }
}

fn read(file: Vec<u8>) -> Vec<Block> {
    Word::open(file, size).unwrap().1
}

fn main() {
    let mut all: Vec<String> = std::env::args().skip(1).collect();
    let to = all.iter().position(|a| a == "--to").map(|i| {
        let to = PathBuf::from(&all[i + 1]);
        all.truncate(i);
        to
    });
    let show = all.len() == 1;
    let (mut good, mut bad) = (0, 0);
    for path in &all {
        let file = std::fs::read(path).unwrap();
        let name = Path::new(path).file_name().unwrap().to_string_lossy().into_owned();
        let (word, blocks) = match Word::open(file.clone(), size) {
            Ok(w) => w,
            Err(e) => {
                println!("NOT OPENED {path}: {e:#}");
                continue;
            }
        };
        if show {
            blocks.iter().for_each(|b| println!("{}", plain(b)));
        }
        let mut wrong = vec![];
        let editor = |blocks: &[Block]| Editor::new(blocks.to_vec());
        if word.write(editor(&blocks).blocks()).unwrap() != file && !blocks.is_empty() {
            wrong.push("is not the same when nothing was changed".to_owned());
        }
        let mut last = None;
        for i in 0..blocks.len() {
            for what in 0..5 {
                let mut now = blocks.clone();
                match what {
                    // A word more in each of its places.
                    0 if matches!(now[i], Block::Picture(_)) => continue,
                    0 => {
                        for s in 0..now[i].slots() {
                            let w = now[i].words_mut(s);
                            let at = w.text().char_indices().nth(w.text().chars().count() / 2).map_or(0, |c| c.0);
                            let look = w.look_at(at);
                            // Not in the middle of a piece that is only shown.
                            if w.runs_in(0..w.len()).all(|(r, l)| l.kept.is_none() || at <= r.start || at >= r.end) {
                                w.splice(at..at, &Rich::with("新增", look));
                            }
                        }
                    }
                    1 => {
                        now.remove(i);
                    }
                    2 => now.insert(i, Block::para(Role::Body, "一段新的 & <話>。")),
                    3 => {
                        let b = now.remove(i);
                        now.push(b);
                    }
                    _ => {
                        for s in 0..now[i].slots() {
                            let w = now[i].words_mut(s);
                            w.change(0..w.len(), |l: &mut Look| l.bold = !l.bold);
                        }
                    }
                }
                let now: Vec<Arc<Block>> = editor(&now).blocks().to_vec();
                let made = match word.write(&now) {
                    Ok(m) => m,
                    Err(e) => {
                        wrong.push(format!("block {i}, change {what}: {e:#}"));
                        continue;
                    }
                };
                // An empty line more, for the end of a section or after a table, is as it should be; and cells made one are one.
                let lines = |all: Vec<String>| all.into_iter().filter(|l| l != "Body/0 ").map(|l| l.replace("新增", "")).collect::<Vec<_>>();
                let again = lines(read(made.clone()).iter().map(plain).collect());
                let want = lines(now.iter().map(|b| plain(b)).collect());
                if again != want {
                    let at = again.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(again.len().min(want.len()));
                    wrong.push(format!("block {i}, change {what}, at {at}:\n      now  {:?}\n      want {:?}", again.get(at), want.get(at)));
                }
                if what == 0 {
                    last = Some(made);
                }
            }
        }
        if let (Some(to), Some(made)) = (&to, last) {
            std::fs::create_dir_all(to).unwrap();
            std::fs::write(to.join(&name), made).unwrap();
        }
        if wrong.is_empty() {
            good += 1;
        } else {
            bad += 1;
            println!("{} WRONG {path} ({} blocks)", wrong.len(), blocks.len());
            wrong.iter().take(if show { 12 } else { 2 }).for_each(|w| println!("   {w}"));
        }
    }
    println!("{good} good, {bad} with something wrong");
}
