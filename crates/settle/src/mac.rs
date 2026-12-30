//! On a Mac: a bundle in Applications, that of the computer or, where the person may not write there, their own.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;

use anyhow::{Context, ensure};

use super::{Manager, Step, gone, log, run};

pub const NAME: &str = "iceoff.app";

fn is_writable(folder: &Path) -> bool {
    let probe = folder.join(format!(".iceoff-{}", std::process::id()));
    fs::write(&probe, "").is_ok_and(|()| fs::remove_file(&probe).is_ok())
}

fn others() -> [PathBuf; 2] {
    [PathBuf::from("/Applications"), dirs::home_dir().unwrap_or_default().join("Applications")]
}

pub fn place() -> PathBuf {
    let [all, own] = others();
    // Where one is already, there it is kept new.
    match () {
        () if all.join(NAME).exists() && is_writable(&all) => all,
        () if own.join(NAME).exists() => own,
        () if is_writable(&all) => all,
        () => own,
    }
}

pub fn whole(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_owned)
}

pub fn managed(_: &Path) -> Option<Manager> {
    None
}

/// Whoever put it into a folder within Applications wants it there.
pub fn is_other_place(own: &Path) -> bool {
    others().iter().any(|a| own.starts_with(a))
}

pub fn build_of(bundle: &Path) -> Option<u64> {
    let list = bundle.join("Contents/Info.plist");
    run(
        "/usr/bin/plutil",
        &["-extract", "CFBundleVersion", "raw", "-o", "-"].map(OsStr::new).into_iter().chain([list.as_os_str()]).collect::<Vec<_>>(),
    )
    .ok()?
    .trim()
    .parse()
    .ok()
}

pub fn copy(own: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(to.parent().context("no folder")?)?;
    gone(to)?;
    run("/usr/bin/ditto", &[own.as_os_str(), to.as_os_str()])?;
    // The person has said yes to opening it; it is not asked about again in its new place.
    let _ = run("/usr/bin/xattr", &[OsStr::new("-d"), OsStr::new("-r"), OsStr::new("com.apple.quarantine"), to.as_os_str()]);
    run("/usr/bin/codesign", &[OsStr::new("--verify"), OsStr::new("--deep"), OsStr::new("--strict"), to.as_os_str()])
        .context("the copy is not whole")?;
    Ok(to.to_owned())
}

/// Who has signed a bundle. Nothing for one that is signed by nobody in particular.
fn team(bundle: &Path) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/codesign").args(["-dv"]).arg(bundle).output().ok()?;
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    said.lines().find_map(|l| l.strip_prefix("TeamIdentifier=")).filter(|t| *t != "not set").map(str::to_owned)
}

pub fn unpack(file: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    let at = file.with_extension("open");
    let _ = run("/usr/bin/hdiutil", &[OsStr::new("detach"), OsStr::new("-force"), at.as_os_str()]);
    gone(&at)?;
    fs::create_dir_all(&at)?;
    run(
        "/usr/bin/hdiutil",
        &["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]
            .map(OsStr::new)
            .into_iter()
            .chain([at.as_os_str(), file.as_os_str()])
            .collect::<Vec<_>>(),
    )?;
    let done = (|| {
        let bundle = at.join(NAME);
        ensure!(bundle.is_dir(), "there is no iceoff in {}", file.display());
        // A new one has to come from whoever this one came from.
        let own = std::env::current_exe().ok().and_then(|e| team(&whole(&e)?));
        ensure!(own.is_none() || own == team(&bundle), "it is not signed by whom this one is signed by");
        copy(&bundle, to)
    })();
    if let Err(e) = run("/usr/bin/hdiutil", &[OsStr::new("detach"), OsStr::new("-force"), at.as_os_str()]) {
        log(format!("The disk image stays open: {e:#}"));
    }
    done
}

/// Everything a Mac wants to know is in the bundle; it only has to look.
pub fn list(bundle: &Path, tell: &mut dyn FnMut(Step)) -> anyhow::Result<()> {
    const REGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    let _ = run(REGISTER, &[OsStr::new("-f"), bundle.as_os_str()]);
    tell(Step::Listed);
    tell(Step::Files);
    Ok(())
}

pub fn unlist() -> anyhow::Result<()> {
    Ok(())
}

pub fn take_away(bundle: &Path) -> anyhow::Result<()> {
    gone(bundle).with_context(|| format!("{} cannot be deleted", bundle.display()))
}

pub fn by_manager(_: &Path) -> anyhow::Result<()> {
    unreachable!("nothing on a Mac says that it manages iceoff")
}

pub fn start(bundle: &Path, args: &[OsString]) -> anyhow::Result<Option<Child>> {
    let head = ["-n", "-a"].map(OsStr::new).into_iter().chain([bundle.as_os_str(), OsStr::new("--args")]);
    run("/usr/bin/open", &head.chain(args.iter().map(OsString::as_os_str)).collect::<Vec<_>>())?;
    Ok(None)
}
