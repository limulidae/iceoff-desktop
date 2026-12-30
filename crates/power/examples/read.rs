//! Opens files and says which of them can't be opened. `cargo run -p iceoff-power --example read FILE…`

fn main() {
    let (mut good, mut pages, mut bad) = (0, 0, 0);
    for f in std::env::args().skip(1) {
        let Ok(file) = std::fs::read(&f) else { continue };
        let from = std::time::Instant::now();
        match std::panic::catch_unwind(|| iceoff_power::Power::open(file)) {
            Ok(Ok((_, d))) => {
                good += 1;
                pages += d.pages.len();
                if from.elapsed().as_millis() > 700 {
                    println!("slow {f}: {:?}, {} pages", from.elapsed(), d.pages.len());
                }
            }
            Ok(Err(e)) => {
                bad += 1;
                println!("{f}: {e:#}");
            }
            Err(_) => println!("PANIC {f}"),
        }
    }
    println!("{good} good with {pages} pages, {bad} bad");
}
