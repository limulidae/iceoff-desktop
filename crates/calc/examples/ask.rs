//! Reads lines of a cell, a tab and what is typed there, and says what every formula comes to.

use std::io::BufRead;

use iceoff_calc::{Book, at};

fn main() {
    let mut b = Book::new("Sheet1");
    let mut all = vec![];
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Some((place, text)) = line.split_once('\t')
            && let Some(at) = at(place)
        {
            b.put((0, at), text);
            all.push(((0, at), text.to_owned()));
        }
    }
    b.reckon(all.iter().map(|a| a.0).collect());
    for (id, _) in all.iter().filter(|a| a.1.starts_with('=')) {
        println!("{}\t{}", id.1, b.see(*id));
    }
}
