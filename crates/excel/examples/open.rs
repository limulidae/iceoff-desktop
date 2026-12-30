//! Opens a workbook, says what is in it and how long that takes, and writes it to where it is told.

use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let mut given = std::env::args().skip(1);
    let file = std::fs::read(given.next().unwrap_or_default())?;
    let start = Instant::now();
    let (excel, book) = iceoff_excel::Excel::open(file)?;
    println!("opened in {:?}", start.elapsed());
    for s in book.sheets() {
        println!("{}: {:?}, {} rows", s.name, s.used().map(|a| a.to_string()), s.rows.len());
    }
    if std::env::var_os("CELLS").is_some() {
        for s in book.sheets() {
            for (r, row) in &s.rows {
                row.cells.iter().for_each(|(c, cell)| println!("{} {}: {:?} {:?}", s.name, iceoff_calc::At::new(*r, *c), cell.value, cell.what));
            }
        }
    }
    println!("{} formulas, {} styles, {} names", book.formulas().count(), book.styles().len(), book.names().len());
    let start = Instant::now();
    let new = excel.save(&book)?;
    println!("written in {:?}", start.elapsed());
    if let Some(to) = given.next() {
        std::fs::write(to, new)?;
    }
    Ok(())
}
