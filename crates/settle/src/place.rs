//! The one place where iceoff is on a computer, and putting it there.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, bail, ensure};

use crate::door::{Asked, is_running, knock};
use crate::log::{log, own_folder};

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

/// Where this iceoff runs from.
#[derive(Clone, Debug, PartialEq)]
pub enum Home {
    /// Made on this computer by whoever works on it.
    Loose,
    /// In its place.
    Here,
    /// Where it was downloaded to, for one. Its place is somewhere else.
    Elsewhere,
    /// Put there by the system's own programs, which also have to put a new one there.
    Managed(Manager),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manager {
    Deb,
    /// Microsoft's Store keeps it new by itself.
    Store,
}

/// What was done, for the person to see.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Another iceoff that was open has written everything down and is closed.
    Closed,
    /// The program is in its place.
    Placed,
    /// It can be found where programs are started from.
    Listed,
    /// Its own documents, and Word's, can be opened with it.
    Files,
}

/// iceoff's place: the program, or on a Mac its bundle.
pub fn here() -> PathBuf {
    match std::env::var_os("ICEOFF_PLACE") {
        Some(p) => PathBuf::from(p).join(system::NAME),
        None => system::place().join(system::NAME),
    }
}

/// What runs now: the program, or on a Mac the bundle it is in. Found out once, since a program that is exchanged while it runs is no
/// longer where it was started from.
fn own() -> Option<PathBuf> {
    static OWN: OnceLock<Option<PathBuf>> = OnceLock::new();
    OWN.get_or_init(|| system::whole(&std::env::current_exe().and_then(fs::canonicalize).ok()?)).clone()
}

fn is_same(a: &Path, b: &Path) -> bool {
    a == b || fs::canonicalize(a).ok().zip(fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b)
}

pub fn home() -> Home {
    let Some(own) = own().filter(|_| crate::build().is_some()) else { return Home::Loose };
    if let Some(m) = system::managed(&own) {
        return Home::Managed(m);
    }
    if is_same(&own, &here()) || system::is_other_place(&own) { Home::Here } else { Home::Elsewhere }
}

/// The build that is in its place now, if there is one.
fn there() -> Option<u64> {
    if !here().exists() {
        return None;
    }
    Some(system::build_of(&here()).unwrap_or(0))
}

/// Whether what is in its place is older than this one. Nothing if there is none.
pub fn is_older_there() -> Option<bool> {
    Some(there()? < crate::build().unwrap_or(0))
}

/// What another program holds on to for a moment, one that looks for viruses for example, is let go of soon.
fn again<T>(mut what: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut left = 20;
    loop {
        match what() {
            Err(e) if left > 0 && e.kind() != std::io::ErrorKind::NotFound => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            done => return done,
        }
    }
}

fn gone(p: &Path) -> std::io::Result<()> {
    match if p.is_dir() && !p.is_symlink() { fs::remove_dir_all(p) } else { fs::remove_file(p) } {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// `iceoff.exe` as `iceoff.old.exe`, beside it.
fn beside(of: &Path, what: &str) -> PathBuf {
    let stem = of.file_stem().unwrap_or_default().to_string_lossy();
    let end = of.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let dot = if cfg!(target_os = "macos") { "." } else { "" };
    of.with_file_name(format!("{dot}{stem}.{what}{end}"))
}

/// A new iceoff in the place of the old one, which is still there beside it.
#[derive(Debug)]
pub struct Swap {
    here: PathBuf,
    old: Option<PathBuf>,
}

impl Swap {
    /// Puts what is ready beside its place into it.
    fn make(ready: &Path, here: &Path) -> anyhow::Result<Self> {
        let mut old = None;
        if here.exists() {
            let mut to = beside(here, "old");
            if again_soon(&to).is_err() {
                // One that still runs cannot be deleted, but it does not have to be in the way.
                to = beside(here, &format!("old-{}", std::process::id()));
            }
            again(|| fs::rename(here, &to)).with_context(|| format!("{} is held on to by another program", here.display()))?;
            old = Some(to);
        }
        let made = Self { here: here.to_owned(), old };
        if let Err(e) = again(|| fs::rename(ready, here)) {
            log(format!("The new one could not be put into its place: {e}"));
            made.back();
            return Err(e).with_context(|| format!("{} cannot be written", here.display()));
        }
        Ok(made)
    }

    /// The old one is back in its place, as if nothing had happened.
    pub fn back(&self) {
        let Some(old) = &self.old else {
            let _ = gone(&self.here);
            return;
        };
        let failed = beside(&self.here, "failed");
        let _ = gone(&failed);
        if self.here.exists() {
            let _ = again(|| fs::rename(&self.here, &failed));
        }
        match again(|| fs::rename(old, &self.here)) {
            Ok(()) => log("The old one is back in its place."),
            Err(e) => log(format!("The old one could not be put back: {e}. It is here: {}", old.display())),
        }
        let _ = gone(&failed);
    }
}

fn again_soon(p: &Path) -> std::io::Result<()> {
    gone(p).or_else(|_| {
        std::thread::sleep(Duration::from_millis(400));
        gone(p)
    })
}

/// Takes away what an update has left behind. Called once the new one runs.
pub fn sweep() {
    let here = here();
    let Some(folder) = here.parent().filter(|_| home() == Home::Here) else { return };
    let stem = beside(&here, "").file_stem().map(|s| s.to_string_lossy().trim_end_matches('.').to_owned()).unwrap_or_default();
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if ["old", "new", "failed"].iter().any(|w| name.starts_with(&format!("{stem}.{w}"))) {
            let _ = again(|| gone(&e.path()));
        }
    }
    let _ = gone(&own_folder().join("new"));
}

/// Has the iceoff that runs write everything down and leave. It says so if it cannot.
fn alone(tell: &mut dyn FnMut(Step)) -> anyhow::Result<()> {
    match knock(&Asked::Leave, None) {
        None => return Ok(()),
        Some(Err(why)) => bail!("{why}"),
        Some(Ok(())) => {}
    }
    // It is gone when nobody answers any more.
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(250));
        if !is_running() {
            log("The one that was open has closed.");
            tell(Step::Closed);
            return Ok(());
        }
    }
    bail!("the iceoff that is open does not close")
}

/// Puts this iceoff into its place, and tells of each step.
pub fn install(mut tell: impl FnMut(Step)) -> anyhow::Result<PathBuf> {
    let here = here();
    let done = (|| {
        let own = own().context("this program cannot be found")?;
        log(format!("Installing build {} from {} to {}", crate::build().unwrap_or(0), own.display(), here.display()));
        alone(&mut tell)?;
        let ready = system::copy(&own, &beside(&here, "new"))?;
        let swap = Swap::make(&ready, &here)?;
        tell(Step::Placed);
        if let Err(e) = system::list(&here, &mut tell) {
            swap.back();
            return Err(e);
        }
        if let Some(old) = &swap.old {
            let _ = again_soon(old);
        }
        Ok(())
    })();
    match done {
        Ok(()) => log("Installed."),
        Err(ref e) => log(format!("Not installed: {e:#}")),
    }
    done.map(|()| here)
}

/// Puts a downloaded one into the place of this one, which still runs.
pub fn put_new(file: &Path) -> anyhow::Result<Option<Swap>> {
    let done = (|| match home() {
        Home::Managed(Manager::Deb) => system::by_manager(file).map(|()| None),
        Home::Managed(Manager::Store) | Home::Loose => bail!("this iceoff is not kept new by itself"),
        Home::Here | Home::Elsewhere => {
            let here = here();
            let ready = system::unpack(file, &beside(&here, "new"))?;
            let swap = Swap::make(&ready, &here)?;
            // Shortcuts and kinds of files may be others in the new one; it sees to them itself when it starts.
            Ok(Some(swap))
        }
    })();
    match &done {
        Ok(_) => log("The new one is in its place."),
        Err(e) => log(format!("Not updated: {e:#}")),
    }
    done
}

/// After an update the new one makes shortcuts and kinds of files its own.
pub fn settle_in() {
    if home() == Home::Here
        && let Err(e) = system::list(&here(), &mut |_| {})
    {
        log(format!("The shortcuts could not be renewed: {e:#}"));
    }
}

/// Starts the iceoff in its place. A Mac starts it itself, and says nothing of how it fares.
pub fn start(args: &[OsString]) -> anyhow::Result<Option<Child>> {
    let what = if matches!(home(), Home::Managed(_)) { own().context("this program cannot be found")? } else { here() };
    log(format!("Starting {}", what.display()));
    system::start(&what, args)
}

/// Takes iceoff off this computer. Documents stay where they are.
pub fn remove() -> anyhow::Result<()> {
    let done = (|| {
        log(format!("Removing {}", here().display()));
        alone(&mut |_| {})?;
        system::unlist()?;
        system::take_away(&here())
    })();
    match &done {
        Ok(()) => log("Removed. The documents are where they were."),
        Err(e) => log(format!("Not removed: {e:#}")),
    }
    done
}

/// Runs a program of the system, and says what it said if it did not do it.
#[allow(dead_code)]
fn run(name: &str, args: &[&std::ffi::OsStr]) -> anyhow::Result<String> {
    let out = Command::new(name).args(args).output().with_context(|| format!("{name} cannot be started"))?;
    let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    ensure!(out.status.success(), "{name}: {}", if said.is_empty() { out.status.to_string() } else { said });
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use super::*;

    static ONE: Mutex<()> = Mutex::new(());

    /// Tests that need a folder of iceoff's own take turns.
    pub fn in_folder(folder: &Path, what: impl FnOnce()) {
        let _turn = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        temp_env(folder, what);
    }

    #[allow(unsafe_code)]
    fn temp_env(folder: &Path, what: impl FnOnce()) {
        // SAFETY: only tests that hold the lock read or write these.
        unsafe { std::env::set_var("ICEOFF_OWN", folder.join("own")) };
        what();
        // SAFETY: as above.
        unsafe { std::env::remove_var("ICEOFF_OWN") };
    }

    #[test]
    fn a_new_one_takes_the_place_and_gives_it_back() {
        let f = tempfile::tempdir().unwrap();
        in_folder(f.path(), || {
            let here = f.path().join("iceoff.exe");
            let ready = beside(&here, "new");
            fs::write(&ready, "one").unwrap();
            let first = Swap::make(&ready, &here).unwrap();
            assert_eq!(fs::read(&here).unwrap(), b"one");
            assert!(first.old.is_none() && !ready.exists());
            fs::write(&ready, "two").unwrap();
            let second = Swap::make(&ready, &here).unwrap();
            assert_eq!(fs::read(&here).unwrap(), b"two");
            second.back();
            assert_eq!(fs::read(&here).unwrap(), b"one");
            // Nothing is left lying about, and one that cannot be put there changes nothing.
            assert!(Swap::make(&ready, &here).is_err());
            assert_eq!(fs::read(&here).unwrap(), b"one");
            let left: Vec<_> = fs::read_dir(f.path()).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n != "own").collect();
            assert_eq!(left, ["iceoff.exe"]);
        });
    }
}
