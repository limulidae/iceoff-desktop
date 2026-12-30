//! On Linux: a program in the person's own folder, or one that came as a package.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, bail, ensure};

use super::{Manager, Step, gone, log, run};

pub const NAME: &str = "iceoff";
const ID: &str = "ai.iceoff.iceoff";
const ENTRY: &str = include_str!("../../../pack/linux/ai.iceoff.iceoff.desktop");
const KINDS: &str = include_str!("../../../pack/linux/ai.iceoff.iceoff.xml");
const ICON: &[u8] = include_bytes!("../../../assets/logo/iceoff.svg");

fn data() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir)
}

pub fn place() -> PathBuf {
    data().join("iceoff").join("program")
}

pub fn whole(exe: &Path) -> Option<PathBuf> {
    Some(exe.to_owned())
}

pub fn managed(own: &Path) -> Option<Manager> {
    (own.starts_with("/usr") || own.starts_with("/opt")).then_some(Manager::Deb)
}

pub fn is_other_place(_: &Path) -> bool {
    false
}

fn note(program: &Path) -> PathBuf {
    program.with_file_name("build")
}

pub fn build_of(program: &Path) -> Option<u64> {
    fs::read_to_string(note(program)).ok()?.trim().parse().ok()
}

fn runs(program: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(program, fs::Permissions::from_mode(0o755))
}

pub fn copy(own: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(to.parent().context("no folder")?)?;
    gone(to)?;
    fs::copy(own, to).with_context(|| format!("{} cannot be written", to.display()))?;
    runs(to)?;
    Ok(to.to_owned())
}

/// What is downloaded is packed, so that it stays a program.
pub fn unpack(file: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    let folder = file.with_extension("open");
    gone(&folder)?;
    fs::create_dir_all(&folder)?;
    run("tar", &[OsStr::new("-xzf"), file.as_os_str(), OsStr::new("-C"), folder.as_os_str()])?;
    let program = folder.join("iceoff").join(NAME);
    ensure!(program.is_file(), "there is no iceoff in {}", file.display());
    copy(&program, to)
}

/// The entry among the programs. One that put itself there can also be taken away from there.
fn entry(quoted: &str) -> String {
    let own = ENTRY.replace("Exec=iceoff", &format!("Exec=\"{quoted}\""));
    format!("{own}Actions=remove;\n\n[Desktop Action remove]\nName=Remove iceoff\nName[zh_TW]=移除 iceoff\nExec=\"{quoted}\" --remove\n")
}

pub fn list(program: &Path, tell: &mut dyn FnMut(Step)) -> anyhow::Result<()> {
    if let Some(b) = crate::build() {
        fs::write(note(program), b.to_string())?;
    }
    let bin = dirs::executable_dir().unwrap_or_else(|| data().join("../bin"));
    let link = bin.join(NAME);
    fs::create_dir_all(&bin)?;
    if link.is_symlink() || !link.exists() {
        gone(&link)?;
        std::os::unix::fs::symlink(program, &link)?;
    }
    let icons = data().join("icons/hicolor/scalable/apps");
    fs::create_dir_all(&icons)?;
    fs::write(icons.join(format!("{ID}.svg")), ICON)?;
    let programs = data().join("applications");
    fs::create_dir_all(&programs)?;
    // A name with a space or a quotation mark in it is written in quotation marks, as the rules for these files have it.
    let quoted =
        program.to_string_lossy().replace('\\', "\\\\\\\\").replace('"', "\\\\\"").replace('$', "\\\\$").replace('`', "\\\\`").replace('%', "%%");
    fs::write(programs.join(format!("{ID}.desktop")), entry(&quoted))?;
    tell(Step::Listed);
    let kinds = data().join("mime");
    fs::create_dir_all(kinds.join("packages"))?;
    fs::write(kinds.join("packages").join(format!("{ID}.xml")), KINDS)?;
    refresh();
    tell(Step::Files);
    Ok(())
}

/// Desktops that keep lists of their own are told to look again. Those that have none do not need it.
fn refresh() {
    let _ = run("update-mime-database", &[data().join("mime").as_os_str()]);
    let _ = run("update-desktop-database", &[data().join("applications").as_os_str()]);
    let _ = run(
        "gtk-update-icon-cache",
        &["-q", "-t", "-f"].map(OsStr::new).into_iter().chain([data().join("icons/hicolor").as_os_str()]).collect::<Vec<_>>(),
    );
}

pub fn unlist() -> anyhow::Result<()> {
    if let Some(m) = std::env::current_exe().ok().and_then(|e| managed(&e)) {
        bail!("it came as a package ({m:?}) and is removed where it was installed");
    }
    if let Some(link) = dirs::executable_dir().map(|b| b.join(NAME)).filter(|l| l.is_symlink()) {
        gone(&link)?;
    }
    gone(&data().join("icons/hicolor/scalable/apps").join(format!("{ID}.svg")))?;
    gone(&data().join("applications").join(format!("{ID}.desktop")))?;
    gone(&data().join("mime/packages").join(format!("{ID}.xml")))?;
    refresh();
    Ok(())
}

pub fn take_away(program: &Path) -> anyhow::Result<()> {
    gone(program.parent().context("no folder")?)?;
    Ok(())
}

pub fn by_manager(file: &Path) -> anyhow::Result<()> {
    // The system asks for the password itself, in a window of its own.
    log("Asking the system to install the package.");
    let out = Command::new("pkexec").args(["apt-get", "install", "-y", "--allow-downgrades"]).arg(file).stdin(Stdio::null()).output();
    let out = out.context("the system has no way to ask for the password (pkexec)")?;
    let said = String::from_utf8_lossy(&out.stderr);
    match out.status.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => bail!("the password was not given"),
        _ => bail!("apt-get: {}", said.lines().rev().find(|l| l.starts_with("E:")).unwrap_or_else(|| said.trim())),
    }
}

pub fn start(program: &Path, args: &[OsString]) -> anyhow::Result<Option<Child>> {
    Command::new(program).args(args).stdin(Stdio::null()).spawn().map(Some).context("it does not start")
}
