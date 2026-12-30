//! Hands a PDF to a printer. A Mac and Linux both print by CUPS, which takes a PDF as it is; on Windows its pages are drawn.

#[cfg(unix)]
mod cups;
#[cfg(windows)]
#[expect(unsafe_code, reason = "Windows' own functions")]
mod gdi;

#[cfg(unix)]
use cups as here;
#[cfg(windows)]
use gdi as here;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Printer {
    /// What the computer calls it.
    pub id: String,
    /// What the person calls it.
    pub name: String,
    /// Whether it can print on both sides of the paper.
    pub both_sides: bool,
}

#[derive(Clone, Debug)]
pub struct Job {
    pub printer: String,
    pub title: String,
    pub copies: u16,
    pub both_sides: bool,
}

/// The printers there are, the one that is used most often first. It may take a moment.
pub fn printers() -> Vec<Printer> {
    let (mut all, first) = here::printers();
    all.sort_by_key(|p| (first.as_ref() != Some(&p.id), p.name.to_lowercase()));
    all
}

/// Hands it over. The printer goes on by itself afterwards.
pub fn print(pdf: &[u8], job: &Job) -> anyhow::Result<()> {
    here::print(pdf, job)
}
