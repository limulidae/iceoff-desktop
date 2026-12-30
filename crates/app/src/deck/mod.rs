//! The window of a presentation.

mod askbar;
mod bend;
mod chart;
mod drawn;
pub mod fonts;
mod keep;
mod leaf;
mod moving;
mod notes;
mod paint;
mod podium;
pub mod pots;
pub mod print;
pub mod raster;
mod scene;
mod sheet;
pub mod show;
mod stage;
mod strip;
mod text;
pub mod turned;
mod typing;
mod wish;

pub use keep::{Keep, fresh, is_deck, is_old, open};
pub use podium::Podium;
pub use stage::Act;
pub use wish::Matters;

/// Writes presentations as PDFs, for whoever compares them with those of other programs.
#[cfg(debug_assertions)]
pub fn write_all(files: &[std::path::PathBuf], to: std::path::PathBuf, cx: &mut gpui::App) {
    use gpui::AppContext;
    let files = files.to_vec();
    let opened = cx.open_window(gpui::WindowOptions { show: false, focus: false, ..Default::default() }, |_, cx| cx.new(|_| gpui::Empty));
    cx.spawn(async move |cx| {
        if let Ok(w) = opened.await {
            for f in files {
                let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                if f.extension().is_some_and(|e| e == "txt") {
                    let text = std::fs::read_to_string(&f).unwrap_or_default();
                    let made = w.update(cx, |_, window, _| {
                        let (keep, deck) = drawn::from_words(&text, window)?;
                        let all: Vec<usize> = (0..deck.pages.len()).collect();
                        let paper = leaf::draft(&deck, &all, name.clone(), window).write()?;
                        std::fs::write(to.join(format!("{name}.pdf")), paper)?;
                        let file = keep.kind.save(&deck)?;
                        std::fs::write(to.join(format!("{name}.pptx")), &file)?;
                        // What was written has to be found again.
                        let mut again = iceoff_power::Power::open(file)?.1;
                        drawn::recall(&mut again);
                        for (i, (a, b)) in deck.pages.iter().zip(&again.pages).enumerate() {
                            let said = |p: &iceoff_slides::Page| {
                                p.source.as_ref().map(|s| (s.how.clone(), s.body.paras.iter().map(|p| (p.level, p.text.clone())).collect::<Vec<_>>()))
                            };
                            if said(a) != said(b) {
                                eprintln!("{name} page {}: {:?}\n   became {:?}", i + 1, said(a), said(b));
                            }
                        }
                        anyhow::Ok(())
                    });
                    eprintln!("{name}: {made:?}");
                    continue;
                }
                let Ok((_, deck)) = std::fs::read(&f).map_err(anyhow::Error::from).and_then(iceoff_power::Power::open) else { continue };
                let all: Vec<usize> = (0..deck.pages.len().min(60)).collect();
                let from = std::time::Instant::now();
                let made = w.update(cx, |_, window, _| leaf::draft(&deck, &all, name.clone(), window)).ok().and_then(|d| d.write().ok());
                eprintln!("{name}: {} pages, {:?}", all.len(), from.elapsed());
                if let Some(m) = made {
                    let _ = std::fs::write(to.join(format!("{name}.pdf")), m);
                }
            }
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}
