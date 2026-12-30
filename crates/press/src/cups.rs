//! By the commands every Mac has, and every Linux that knows a printer.

use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, ensure};

use crate::{Job, Printer};

fn asked(program: &str, with: &[&str]) -> Option<String> {
    // Its answers are told apart by their words, so they have to come in the one language that is always there.
    let answer = Command::new(program).args(with).env("LC_ALL", "C").stdin(Stdio::null()).output().ok()?;
    answer.status.success().then(|| String::from_utf8_lossy(&answer.stdout).into_owned())
}

pub fn printers() -> (Vec<Printer>, Option<String>) {
    // -e lists also those that are only in the same network. Older ones do not know it.
    let ids = asked("lpstat", &["-e"])
        .or_else(|| Some(asked("lpstat", &["-a"])?.lines().filter_map(|l| Some(l.split_once(' ')?.0.to_owned() + "\n")).collect()));
    let ids: Vec<String> = ids.unwrap_or_default().lines().map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect();
    let first = asked("lpstat", &["-d"]).and_then(|a| Some(a.split_once(": ")?.1.trim().to_owned()));
    // Each is asked on its own; one that does not answer keeps nobody waiting for the others.
    let all = std::thread::scope(|s| {
        let asked: Vec<_> = ids.iter().map(|id| s.spawn(move || about(id))).collect();
        asked.into_iter().filter_map(|a| a.join().ok()).collect()
    });
    (all, first)
}

fn about(id: &str) -> Printer {
    let options = asked("lpoptions", &["-p", id, "-l"]).unwrap_or_default();
    let said = asked("lpstat", &["-l", "-p", id]).unwrap_or_default();
    Printer { both_sides: has_both_sides(&options), id: id.to_owned(), name: name(&said).unwrap_or_else(|| id.replace('_', " ")) }
}

fn has_both_sides(options: &str) -> bool {
    options
        .lines()
        .filter(|l| ["Duplex", "sides", "EFDuplex"].iter().any(|n| l.starts_with(&format!("{n}/")) || l.starts_with(&format!("{n}:"))))
        .any(|l| l.contains("DuplexNoTumble") || l.contains("two-sided-long-edge") || l.contains("LongEdge") || l.contains("True"))
}

fn name(said: &str) -> Option<String> {
    let name = said.lines().find_map(|l| l.trim().strip_prefix("Description:"))?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

pub fn print(pdf: &[u8], job: &Job) -> anyhow::Result<()> {
    let mut lp = Command::new("lp");
    lp.args(["-d", &job.printer, "-n", &job.copies.to_string(), "-t", &job.title, "-o", "document-format=application/pdf"]);
    lp.args(["-o", if job.both_sides { "sides=two-sided-long-edge" } else { "sides=one-sided" }, "-"]);
    let mut lp = lp.env("LC_ALL", "C").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().context("there is no lp")?;
    // Left here, the pipe is closed, and with that the document is whole.
    let given = lp.stdin.take().context("lp does not listen")?.write_all(pdf);
    let answer = lp.wait_with_output()?;
    ensure!(answer.status.success(), "{}", String::from_utf8_lossy(&answer.stderr).trim());
    Ok(given?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_printer_can_do_is_read() {
        assert!(has_both_sides("PageSize/Media Size: *A4 Letter\nDuplex/2-Sided Printing: *None DuplexNoTumble DuplexTumble\n"));
        assert!(!has_both_sides("PageSize/Media Size: *A4 Letter\nInputSlot/Tray: *Auto DuplexNoTumble\n"));
        assert_eq!(
            name("printer x is idle.\n\tForm mounted:\n\tDescription: Office, 2nd floor\n\tAlerts: none\n").as_deref(),
            Some("Office, 2nd floor")
        );
        assert_eq!(name("printer x is idle.\n\tDescription: \n"), None);
    }

    /// Only where a printer that writes files is set up: ICEOFF_PRINT_TO names it.
    #[test]
    fn a_page_goes_out() {
        let Ok(printer) = std::env::var("ICEOFF_PRINT_TO") else { return };
        assert!(crate::printers().iter().any(|p| p.id == printer));
        let job = Job { both_sides: false, copies: 1, printer, title: "iceoff".into() };
        crate::print(include_bytes!("../page.pdf"), &job).unwrap();
    }
}
