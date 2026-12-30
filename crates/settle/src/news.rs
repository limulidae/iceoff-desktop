//! Whether there is a newer iceoff, and bringing it here. Asked for is one small file that is the same for everybody.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, bail, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::log::{log, own_folder};

const FROM: &str = "https://github.com/limulidae/iceoff-desktop/releases/latest/download/";
/// No iceoff is larger than that.
const MOST: u64 = 600 << 20;

#[derive(Clone, Debug, Deserialize)]
pub struct File {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct News {
    pub build: u64,
    #[serde(default)]
    pub version: String,
    /// What is new, for people, by language.
    #[serde(default)]
    pub notes: BTreeMap<String, Vec<String>>,
    pub files: BTreeMap<String, File>,
}

impl News {
    /// The file for this computer.
    pub fn file(&self) -> Option<&File> {
        self.files.get(&kind())
    }

    pub fn told(&self, chinese: bool) -> &[String] {
        let of = |l: &str| self.notes.get(l).filter(|n| !n.is_empty());
        (if chinese { of("zh-TW") } else { None }).or_else(|| of("en")).map_or(&[], Vec::as_slice)
    }
}

/// Which of the files this iceoff came from.
fn kind() -> String {
    let chip = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    match std::env::consts::OS {
        "macos" => "mac".into(),
        "windows" => format!("windows-{chip}"),
        _ if matches!(crate::home(), crate::Home::Managed(_)) => format!("linux-{chip}-deb"),
        _ => format!("linux-{chip}"),
    }
}

fn from() -> String {
    // Tests have a place of their own, on this computer alone.
    std::env::var("ICEOFF_FROM").ok().filter(|f| f.starts_with("http://127.0.0.1:")).unwrap_or_else(|| FROM.to_owned())
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let by = if cfg!(any(windows, target_os = "macos")) { TlsProvider::NativeTls } else { TlsProvider::Rustls };
    let tls = TlsConfig::builder().provider(by).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).timeout_connect(Some(Duration::from_secs(15))).user_agent("iceoff").build().into()
}

/// Asks whether there is a newer one. Nothing is said of this computer or its person.
pub fn news(own: u64) -> anyhow::Result<Option<News>> {
    let answer = agent().get(from() + "latest.json").call();
    let mut answer = match answer {
        // Nothing was given out yet.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        a => a?,
    };
    let text = answer.body_mut().with_config().limit(1 << 20).read_to_string()?;
    let news: News = serde_json::from_str(&text).context("the list of what is new cannot be read")?;
    Ok(Some(news).filter(|n| n.build > own && n.file().is_some()))
}

/// Brings the new one here and makes sure that it is the one that was meant. `tell` hears how much of it is here.
pub fn fetch(news: &News, mut tell: impl FnMut(f32)) -> anyhow::Result<PathBuf> {
    let file = news.file().context("there is none for this computer")?;
    ensure!(file.size > 0 && file.size < MOST, "it says it is {} bytes long", file.size);
    // A name from outside is never a path.
    ensure!(!file.name.contains(['/', '\\', ':']) && !file.name.starts_with('.'), "it has a name that no file should have");
    let folder = own_folder().join("new");
    fs::create_dir_all(&folder)?;
    let to = folder.join(&file.name);
    let is_whole = |sum: &[u8]| sum.iter().map(|b| format!("{b:02x}")).collect::<String>() == file.sha256.to_lowercase();
    if fs::read(&to).is_ok_and(|had| is_whole(&Sha256::digest(&had))) {
        log("The new one is here already.");
        tell(1.);
        return Ok(to);
    }
    log(format!("Downloading {} ({} bytes) from {}", file.name, file.size, from()));
    let answer = agent().get(from() + &file.name).call()?;
    let mut body = answer.into_body().into_reader().take(file.size + 1);
    let part = folder.join(format!("{}.part", file.name));
    let mut out = fs::File::create(&part)?;
    let (mut sum, mut here, mut room) = (Sha256::new(), 0_u64, vec![0; 1 << 17]);
    loop {
        let n = body.read(&mut room).context("the connection broke")?;
        if n == 0 {
            break;
        }
        sum.update(&room[..n]);
        out.write_all(&room[..n]).context("there may be no room left on the disk")?;
        here += n as u64;
        tell(here as f32 / file.size as f32);
    }
    out.sync_all()?;
    drop(out);
    if here != file.size || !is_whole(&sum.finalize()) {
        let _ = fs::remove_file(&part);
        bail!("what came is not what was meant: {here} of {} bytes", file.size);
    }
    fs::rename(&part, &to)?;
    log("It is here, and whole.");
    Ok(to)
}
