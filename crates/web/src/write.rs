use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use iceoff_doc::{Block, Marker, Rich, Role};

/// Blocks as any program can paste them.
pub fn write(blocks: &[Block]) -> String {
    let mut out = String::from("<meta charset=\"utf-8\">");
    // The lists that are open, outermost first.
    let mut open: Vec<&str> = vec![];
    for b in blocks {
        let list = match b {
            Block::Para(p) if p.role.is_list() => Some((if p.role == Role::Number { "ol" } else { "ul" }, usize::from(p.depth) + 1)),
            _ => None,
        };
        let deep = list.map_or(0, |l| l.1);
        while open.len() > deep || (open.len() == deep && list.is_some_and(|l| open.last() != Some(&l.0))) {
            out += &format!("</{}>", open.pop().unwrap_or_default());
        }
        if let Some((kind, deep)) = list {
            while open.len() < deep {
                out += &format!("<{kind}>");
                open.push(kind);
            }
        }
        match b {
            Block::Para(p) => {
                let words = rich(&p.words);
                out += &match p.role {
                    Role::Title => format!("<h1 class=\"iceoff-title\">{words}</h1>"),
                    Role::Heading(n) => format!("<h{n}>{words}</h{n}>"),
                    Role::Body => format!("<p>{words}</p>"),
                    Role::Quote => format!("<blockquote><p>{words}</p></blockquote>"),
                    Role::Bullet | Role::Number => format!("<li>{words}</li>"),
                    Role::Task(done) => format!("<li>{} {words}</li>", if done { '☑' } else { '☐' }),
                };
            }
            Block::Picture(p) => {
                let kind = match p.file.get(..4) {
                    Some([0xff, 0xd8, ..]) => "jpeg",
                    Some(b"GIF8") => "gif",
                    Some(b"RIFF") => "webp",
                    _ => "png",
                };
                let wide = (p.share * 640.).round();
                out += &format!("<p><img width=\"{wide}\" src=\"data:image/{kind};base64,{}\"></p>", BASE64_STANDARD.encode(&**p.file));
                if !p.caption.is_empty() {
                    out += &format!("<p>{}</p>", rich(&p.caption));
                }
            }
            Block::Table(t) => {
                out += "<table border=\"1\" style=\"border-collapse:collapse\">";
                for (r, row) in t.rows.iter().enumerate() {
                    let cell = if r == 0 && t.head { "th" } else { "td" };
                    out += "<tr>";
                    row.iter().for_each(|c| out += &format!("<{cell}>{}</{cell}>", rich(c)));
                    out += "</tr>";
                }
                out += "</table>";
            }
        }
    }
    open.iter().rev().for_each(|kind| out += &format!("</{kind}>"));
    out
}

fn rich(r: &Rich) -> String {
    let one = |(range, l): (std::ops::Range<usize>, &iceoff_doc::Look)| {
        let mut t = escaped(&r.text()[range]);
        let marker = l.marker.map(|m| match m {
            Marker::Yellow => "#fff2a8",
            Marker::Green => "#c9f0cf",
            Marker::Blue => "#cbe5ff",
            Marker::Pink => "#ffd3e2",
        });
        for (on, tag) in [(l.bold, "b"), (l.italic, "i"), (l.underline, "u"), (l.strike, "s")] {
            if on {
                t = format!("<{tag}>{t}</{tag}>");
            }
        }
        if let Some(m) = marker {
            t = format!("<span style=\"background-color:{m}\">{t}</span>");
        }
        l.link.as_ref().map_or(t.clone(), |to| format!("<a href=\"{}\">{t}</a>", escaped(to)))
    };
    r.runs_in(0..r.len()).map(one).collect()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iceoff_doc::{Look, Para, Picture, Table};

    use super::*;

    #[test]
    fn what_is_written_is_read_as_it_was() {
        let look = |f: fn(&mut Look)| {
            let mut l = Look::default();
            f(&mut l);
            l
        };
        let mut words = Rich::plain("a < b & \"c\" ");
        words.push(&Rich::with("bold", look(|l| l.bold = true)));
        words.push(&Rich::with(" marked", look(|l| l.marker = Some(Marker::Pink))));
        words.push(&Rich::with(" link", look(|l| l.link = Some("https://a.example/?a=1&b=2".into()))));
        let point = |role, depth, text: &str| Block::Para(Para { depth, role, words: text.into() });
        let mut table = Table::new(2, 2);
        table.rows = vec![vec!["x".into(), "y".into()], vec!["1".into(), "2".into()]];
        let blocks = vec![
            Block::para(Role::Title, "T"),
            Block::para(Role::Heading(2), "H"),
            Block::para(Role::Body, words),
            point(Role::Bullet, 0, "one"),
            point(Role::Number, 1, "two"),
            point(Role::Number, 1, "three"),
            point(Role::Bullet, 0, "four"),
            point(Role::Task(true), 0, "five"),
            Block::para(Role::Quote, "said"),
            Block::Picture(Picture { caption: Rich::default(), file: Arc::new(b"png".to_vec()), share: 0.5, size: (320, 200) }),
            Block::Table(table),
        ];
        let read = crate::read(&write(&blocks), &|_| Some((320, 200)));
        assert_eq!(read.len(), blocks.len());
        for (a, b) in read.iter().zip(&blocks) {
            match (a, b) {
                (Block::Table(a), Block::Table(b)) => assert_eq!((&a.rows, a.head), (&b.rows, b.head)),
                _ => assert_eq!(a, b),
            }
        }
    }
}
