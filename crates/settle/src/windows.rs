//! On Windows: one program in the person's own folder of programs. No administrator is needed, and nothing is changed for others.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, bail};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellLink};
use windows::core::{HSTRING, Interface};
use windows_registry::CURRENT_USER;

use super::{Manager, Step, again, gone};

pub const NAME: &str = "iceoff.exe";
/// Windows keeps the windows of a program together by this.
const ID: &str = "ai.iceoff.iceoff";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\iceoff";
const PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\iceoff.exe";
const NO_WINDOW: u32 = 0x0800_0000;

pub fn place() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Programs").join("iceoff")
}

pub fn whole(exe: &Path) -> Option<PathBuf> {
    Some(exe.to_owned())
}

pub fn managed(own: &Path) -> Option<Manager> {
    own.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps")).then_some(Manager::Store)
}

pub fn is_other_place(_: &Path) -> bool {
    false
}

pub fn build_of(_: &Path) -> Option<u64> {
    CURRENT_USER.open(REMOVE).ok()?.get_string("Build").ok()?.parse().ok()
}

pub fn copy(own: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(to.parent().context("no folder")?)?;
    again(|| gone(to))?;
    // Read and written, not copied: a copy would bring along the mark that it is from the internet, and Windows would warn each time.
    let all = fs::read(own)?;
    let mut out = again(|| fs::File::create(to)).with_context(|| format!("{} cannot be written", to.display()))?;
    out.write_all(&all).context("there may be no room left on the disk")?;
    out.sync_all()?;
    Ok(to.to_owned())
}

pub fn unpack(file: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    copy(file, to)
}

fn shortcut() -> PathBuf {
    let programs = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(r"Microsoft\Windows\Start Menu\Programs");
    programs.join("iceoff.lnk")
}

#[allow(unsafe_code)]
fn make_shortcut(program: &Path) -> anyhow::Result<()> {
    let to = shortcut();
    fs::create_dir_all(to.parent().context("no folder")?)?;
    // SAFETY: plain calls of Windows' own object for shortcuts; every string lives until the call returns.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        link.SetWorkingDirectory(&HSTRING::from(program.parent().unwrap_or(program)))?;
        link.SetIconLocation(&HSTRING::from(program), 0)?;
        let store: IPropertyStore = link.cast()?;
        store.SetValue(&PKEY_AppUserModel_ID as *const PROPERTYKEY, &PROPVARIANT::from(ID))?;
        store.Commit()?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(to.as_path()), true)?;
    }
    Ok(())
}

#[allow(unsafe_code)]
fn told() {
    // SAFETY: a notice without any data.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

pub fn list(program: &Path, tell: &mut dyn FnMut(Step)) -> anyhow::Result<()> {
    make_shortcut(program).context("the entry in the Start menu could not be made")?;
    let path = program.display().to_string();
    let k = CURRENT_USER.create(REMOVE)?;
    k.set_string("DisplayName", "iceoff")?;
    k.set_string("DisplayIcon", format!("{path},0"))?;
    k.set_string("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    k.set_string("Publisher", "iceoff")?;
    k.set_string("URLInfoAbout", env!("CARGO_PKG_REPOSITORY"))?;
    k.set_string("InstallLocation", program.parent().unwrap_or(program).display().to_string())?;
    k.set_string("UninstallString", format!("\"{path}\" --remove"))?;
    k.set_string("QuietUninstallString", format!("\"{path}\" --remove --quiet"))?;
    k.set_string("Build", crate::build().unwrap_or(0).to_string())?;
    k.set_u32("NoModify", 1)?;
    k.set_u32("NoRepair", 1)?;
    k.set_u32("EstimatedSize", (program.metadata().map_or(0, |m| m.len()) / 1024) as u32)?;
    CURRENT_USER.create(PATHS)?.set_string("", &path)?;
    tell(Step::Listed);
    let kind = |id: &str, name: &str| -> windows_registry::Result<()> {
        let k = CURRENT_USER.create(format!(r"Software\Classes\{id}"))?;
        k.set_string("", name)?;
        k.create("DefaultIcon")?.set_string("", format!("{path},0"))?;
        k.create(r"shell\open\command")?.set_string("", format!("\"{path}\" \"%1\""))?;
        k.create("Application")?.set_string("ApplicationName", "iceoff")
    };
    kind("iceoff.document", "iceoff")?;
    kind("iceoff.word", "Word")?;
    let own = CURRENT_USER.create(r"Software\Classes\.iceoff")?;
    own.set_string("", "iceoff.document")?;
    own.create("OpenWithProgids")?.set_string("iceoff.document", "")?;
    // Word files keep the program they open with; iceoff is one of those that can be chosen.
    CURRENT_USER.create(r"Software\Classes\.docx\OpenWithProgids")?.set_string("iceoff.word", "")?;
    told();
    tell(Step::Files);
    Ok(())
}

pub fn unlist() -> anyhow::Result<()> {
    gone(&shortcut())?;
    for k in [REMOVE, PATHS, r"Software\Classes\iceoff.document", r"Software\Classes\iceoff.word", r"Software\Classes\.iceoff"] {
        let _ = CURRENT_USER.remove_tree(k);
    }
    if let Ok(k) = CURRENT_USER.options().read().write().open(r"Software\Classes\.docx\OpenWithProgids") {
        let _ = k.remove_value("iceoff.word");
    }
    told();
    Ok(())
}

pub fn take_away(program: &Path) -> anyhow::Result<()> {
    let folder = program.parent().context("no folder")?;
    if gone(folder).is_ok() {
        return Ok(());
    }
    // A program that runs cannot delete itself, but it can be moved out of the way. Windows' own command line deletes it once it has gone.
    let temp = std::env::temp_dir();
    let out = temp.join(format!("iceoff-removed-{}.exe", std::process::id()));
    again(|| fs::rename(program, &out)).with_context(|| format!("{} is held on to", program.display()))?;
    again(|| gone(folder)).with_context(|| format!("{} cannot be deleted", folder.display()))?;
    let name = out.file_name().unwrap_or_default().display().to_string();
    // Without its own brackets, `if` would take the waiting along, and all turns would be over in a moment.
    let line = format!("/d /c for /l %i in (1,1,900) do (del /f /q {name} 2>nul & (if not exist {name} exit) & ping -n 3 127.0.0.1 >nul)");
    Command::new("cmd.exe").raw_arg(line).current_dir(temp).creation_flags(NO_WINDOW).stdin(Stdio::null()).spawn()?;
    Ok(())
}

pub fn by_manager(_: &Path) -> anyhow::Result<()> {
    bail!("Microsoft's Store keeps this one new")
}

pub fn start(program: &Path, args: &[OsString]) -> anyhow::Result<Option<Child>> {
    Command::new(program).args(args).current_dir(dirs::home_dir().unwrap_or_else(std::env::temp_dir)).spawn().map(Some).context("it does not start")
}
