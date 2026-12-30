//! Blocks as plain text and back, in the few signs of Markdown that every AI knows.

use iceoff_doc::{Block, DEEPEST, Look, Marker, Para, Rich, Role, Table};

/// A look as signs around the words.
fn signs(l: &Look) -> (String, String) {
    let (mut before, mut after) = (String::new(), String::new());
    for (on, open, close) in
        [(l.marker.is_some(), "==", "=="), (l.underline, "<u>", "</u>"), (l.strike, "~~", "~~"), (l.bold, "**", "**"), (l.italic, "*", "*")]
    {
        if on {
            before.push_str(open);
            after.insert_str(0, close);
        }
    }
    (before, after)
}

fn escaped(text: &str) -> String {
    let mut made = String::with_capacity(text.len());
    let mut last = ' ';
    for c in text.chars() {
        // A sign that stands alone means nothing; two of these together would.
        if matches!(c, '*' | '`' | '\\' | '[' | '|' | '<') || (matches!(c, '=' | '~') && last == c) {
            made.push('\\');
        }
        made.push(c);
        last = c;
    }
    made
}

fn line(words: &Rich) -> String {
    let mut made = String::new();
    for (r, look) in words.runs_in(0..words.len()).filter(|(_, l)| !l.gone) {
        let text = &words.text()[r];
        // Signs stand right beside letters, never beside a space.
        let inner = text.trim();
        if inner.is_empty() {
            made.push_str(text);
            continue;
        }
        let from = text.len() - text.trim_start().len();
        let (open, close) = signs(look);
        made.push_str(&text[..from]);
        made.push_str(&open);
        match &look.link {
            Some(to) => made.push_str(&format!("[{}]({to})", escaped(inner))),
            None => made.push_str(&escaped(inner)),
        }
        made.push_str(&close);
        made.push_str(&text[from + inner.len()..]);
    }
    made
}

/// Blocks as text. `pictures` counts them through a whole document, so that each has a number of its own.
pub fn text(blocks: &[impl AsRef<Block>], pictures: &mut usize) -> String {
    let mut made = String::new();
    let mut was_list = false;
    let mut counts = [0_usize; DEEPEST as usize + 1];
    // What was taken out is no longer said.
    for b in blocks.iter().filter(|b| !b.as_ref().is_gone()) {
        let is_list = b.as_ref().as_para().is_some_and(|p| p.role.is_list());
        if !made.is_empty() {
            made.push_str(if is_list && was_list { "\n" } else { "\n\n" });
        }
        was_list = is_list;
        if !is_list {
            counts = [0; DEEPEST as usize + 1];
        }
        match b.as_ref() {
            Block::Para(p) => {
                let depth = usize::from(p.depth.min(DEEPEST));
                let before = match p.role {
                    Role::Title => "# ".to_owned(),
                    Role::Heading(n) => format!("{} ", "#".repeat(usize::from(n.clamp(1, 3)) + 1)),
                    Role::Body => String::new(),
                    Role::Quote => "> ".to_owned(),
                    Role::Bullet => "- ".to_owned(),
                    Role::Number => {
                        counts[depth] += 1;
                        counts[depth + 1..].fill(0);
                        format!("{}. ", counts[depth])
                    }
                    Role::Task(done) => format!("- [{}] ", if done { 'x' } else { ' ' }),
                };
                made.push_str(&"   ".repeat(if is_list { depth } else { 0 }));
                made.push_str(&before);
                made.push_str(&line(&p.words));
            }
            Block::Picture(p) => {
                *pictures += 1;
                made.push_str(&format!("![{}](picture:{pictures})", line(&p.caption)));
            }
            Block::Table(t) => {
                let left: Vec<_> = t.rows.iter().filter(|r| !iceoff_doc::is_row_gone(r)).collect();
                for (i, row) in left.iter().enumerate() {
                    let cells: Vec<String> = row.iter().map(line).collect();
                    made.push_str(&format!("| {} |", cells.join(" | ")));
                    if i == 0 {
                        made.push_str(&format!("\n|{}", " --- |".repeat(row.len())));
                    }
                    if i + 1 < left.len() {
                        made.push('\n');
                    }
                }
            }
        }
    }
    made
}

/// Words with signs in them.
fn rich(text: &str) -> Rich {
    let mut made = Rich::default();
    let mut look = Look::default();
    let mut plain = String::new();
    let mut rest = text;
    fn flush(made: &mut Rich, plain: &mut String, look: &Look) {
        if !plain.is_empty() {
            made.push(&Rich::with(plain, look.clone()));
            plain.clear();
        }
    }
    while let Some(c) = rest.chars().next() {
        if c == '\\' && rest[1..].starts_with(|n: char| n.is_ascii_punctuation()) {
            plain.push_str(&rest[1..2]);
            rest = &rest[2..];
            continue;
        }
        if rest.starts_with("<br") && rest.find('>').is_some_and(|e| e < 6) {
            plain.push(' ');
            rest = &rest[rest.find('>').map_or(0, |e| e + 1)..];
            continue;
        }
        if c == '['
            && let Some(end) = rest.find("](")
            && !rest[1..end].contains('[')
            && let Some(close) = rest[end..].find(')')
        {
            flush(&mut made, &mut plain, &look);
            let to = rest[end + 2..end + close].split_whitespace().next().unwrap_or_default();
            let mut words = rich(&rest[1..end]);
            let safe = ["https://", "http://", "mailto:"].iter().any(|s| to.starts_with(s));
            words.change(0..words.len(), |l| {
                let own = l.clone();
                *l = look.clone();
                l.bold |= own.bold;
                l.italic |= own.italic;
                l.link = safe.then(|| to.into());
            });
            made.push(&words);
            rest = &rest[end + close + 1..];
            continue;
        }
        let sign = ["**", "__", "~~", "==", "</u>", "<u>", "*", "`"].into_iter().find(|s| rest.starts_with(s));
        let Some(sign) = sign else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        let after = &rest[sign.len()..];
        let is_on = match sign {
            "**" => look.bold,
            "__" => false,
            "~~" => look.strike,
            "==" => look.marker.is_some(),
            "*" => look.italic,
            _ => true,
        };
        // It opens only beside a letter, and where something closes it.
        let means = match sign {
            "<u>" | "</u>" => true,
            "`" => after.contains('`') || text[..text.len() - rest.len()].contains('`'),
            "__" => false,
            _ if is_on => true,
            _ => after.contains(sign) && after.starts_with(|n: char| !n.is_whitespace()),
        };
        if !means {
            plain.push_str(sign);
            rest = after;
            continue;
        }
        flush(&mut made, &mut plain, &look);
        match sign {
            "**" => look.bold = !look.bold,
            "~~" => look.strike = !look.strike,
            "==" => look.marker = if look.marker.is_some() { None } else { Some(Marker::Yellow) },
            "*" => look.italic = !look.italic,
            "<u>" => look.underline = true,
            "</u>" => look.underline = false,
            _ => {}
        }
        rest = after;
    }
    flush(&mut made, &mut plain, &look);
    made
}

fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut made = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        if c == '|' && !escaped {
            made.push(String::new());
        } else if let Some(cell) = made.last_mut() {
            cell.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    if made.len() > 1 && made.last().is_some_and(|c| c.trim().is_empty()) {
        made.pop();
    }
    made.iter().map(|c| c.trim().to_owned()).collect()
}

/// The number at the start of a numbered line, and what follows it.
fn numbered(line: &str) -> Option<&str> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=3).contains(&digits) {
        return None;
    }
    line[digits..].strip_prefix(". ").or_else(|| line[digits..].strip_prefix(") "))
}

/// Text as blocks. `picture` gives back the picture of a number, with its new caption.
pub fn blocks(text: &str, mut picture: impl FnMut(usize, Rich) -> Option<Block>) -> Vec<Block> {
    let mut made = vec![];
    let mut table: Vec<Vec<String>> = vec![];
    let mut head = false;
    let end_table = |table: &mut Vec<Vec<String>>, head: &mut bool, made: &mut Vec<Block>| {
        let columns = table.iter().map(Vec::len).max().unwrap_or(0);
        if columns > 0 {
            let rows: Vec<Vec<Rich>> = table.iter().map(|r| (0..columns).map(|c| rich(r.get(c).map_or("", String::as_str))).collect()).collect();
            // A column is as wide as what is in it asks for, within reason.
            let wide = |c: usize| {
                rows.iter()
                    .map(|r: &Vec<Rich>| r[c].text().chars().map(|c| if c.is_ascii() { 1. } else { 2. }).sum::<f32>())
                    .fold(6., f32::max)
                    .min(36.)
            };
            let all: f32 = (0..columns).map(wide).sum();
            let widths = (0..columns).map(|c| wide(c) / all).collect();
            made.push(Block::Table(Table { head: *head, rows, widths }));
        }
        table.clear();
        *head = false;
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('|') {
            let row = cells(line);
            if row.iter().all(|c| !c.is_empty() && c.chars().all(|c| matches!(c, '-' | ':'))) {
                head = table.len() == 1;
            } else {
                table.push(row);
            }
            continue;
        }
        end_table(&mut table, &mut head, &mut made);
        if line.is_empty() || line.starts_with("```") || (line.len() > 2 && line.chars().all(|c| c == '-')) {
            continue;
        }
        if let Some(rest) = line.strip_prefix("![")
            && let Some((caption, to)) = rest.split_once("](")
        {
            let number = to.trim_end_matches(')').strip_prefix("picture:").and_then(|n| n.trim().parse().ok());
            if let Some(b) = number.and_then(|n| picture(n, rich(caption))) {
                made.push(b);
            }
            continue;
        }
        let space = raw.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 3 } else { 1 }).sum::<usize>();
        let depth = ((space + 1) / 3).min(usize::from(DEEPEST)) as u8;
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        let (role, depth, rest) = if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            (if hashes == 1 { Role::Title } else { Role::Heading((hashes - 1).min(3) as u8) }, 0, &line[hashes + 1..])
        } else if let Some(rest) = line.strip_prefix("> ") {
            (Role::Quote, 0, rest)
        } else if let Some(rest) = ["- ", "* ", "• ", "+ "].iter().find_map(|s| line.strip_prefix(s)) {
            let done = |s: &str| rest.strip_prefix(s);
            match (done("[ ] "), done("[x] ").or_else(|| done("[X] "))) {
                (Some(rest), _) => (Role::Task(false), depth, rest),
                (_, Some(rest)) => (Role::Task(true), depth, rest),
                _ => (Role::Bullet, depth, rest),
            }
        } else if let Some(rest) = numbered(line) {
            (Role::Number, depth, rest)
        } else {
            (Role::Body, 0, line)
        };
        let mut words = rich(rest.trim());
        if role.is_heading() {
            // A heading is heavy already.
            words.change(0..words.len(), |l| l.bold = false);
        }
        made.push(Block::Para(Para { depth, role, words }));
    }
    end_table(&mut table, &mut head, &mut made);
    made
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn there_and_back(t: &str) {
        let made = blocks(t, |_, _| None);
        let arcs: Vec<_> = made.into_iter().map(Arc::new).collect();
        assert_eq!(text(&arcs, &mut 0), t);
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        there_and_back("# 標題\n\n## 一章\n\n### 小節\n\n一段**很重要**的話，*輕輕地*說，~~不要~~這樣，==記得==它。");
        there_and_back("- 一\n- 二\n   - 更裡面\n- [x] 做了\n- [ ] 還沒\n1. 先\n2. 後\n\n> 引用");
        there_and_back("| 月 | 收入 |\n| --- | --- |\n| 五 | 1,200 |\n| 六 | **1,400** |");
        there_and_back("看[這裡](https://example.com/a)和 2 \\* 3 \\* 4。");
        there_and_back("a <u>line</u> under");
    }

    #[test]
    fn what_was_taken_out_is_not_read() {
        let old: Vec<_> = blocks("第一句。第二句。\n\n整段不要\n\n| 項 | 數 |\n| --- | --- |\n| 甲 | 1 |\n| 乙 | 2 |", |_, _| None)
            .into_iter()
            .map(Arc::new)
            .collect();
        let new = "第一句。\n\n| 項 | 數 |\n| --- | --- |\n| 乙 | 2 |";
        let made = iceoff_doc::soak(&old, &blocks(new, |_, _| None), false);
        assert_eq!((made.len(), text(&made, &mut 0).as_str()), (3, new));
    }

    #[test]
    fn what_an_ai_adds_around_it_is_dropped() {
        let made = blocks("```markdown\n一行\n```\n\n---\n\n__init__ 和 5 * 3 * 2", |_, _| None);
        let texts: Vec<_> = made.iter().map(|b| b.words(0).text()).collect();
        assert_eq!(texts, ["一行", "__init__ 和 5 * 3 * 2"]);
    }

    #[test]
    fn a_link_leads_only_where_links_lead() {
        let made = blocks("[x](javascript:alert)", |_, _| None);
        assert_eq!(made[0].words(0).runs()[0].look.link, None);
    }
}
