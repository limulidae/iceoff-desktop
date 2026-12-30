//! One iceoff at a time. The one that runs keeps a door open on this computer alone; another that is started knocks, says what it was asked
//! for, and leaves. Who has not read the word that is written in the person's own folder is not let in.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;
use std::{fs, thread};

use serde::{Deserialize, Serialize};

use crate::log::own_folder;

/// What another iceoff asks of the one that runs.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum Asked {
    /// To show these documents, or only itself.
    Open(Vec<PathBuf>),
    /// To write everything down and leave, because a new one takes its place or it is removed.
    Leave,
    /// The new one has its windows open. The old one may go.
    Arrived,
}

#[derive(Deserialize, Serialize)]
struct Note {
    port: u16,
    word: String,
}

fn note() -> PathBuf {
    own_folder().join("running.json")
}

/// Held by the one iceoff that runs, for as long as it runs.
pub struct Turn {
    _file: Option<fs::File>,
}

fn turn() -> std::io::Result<fs::File> {
    let _ = fs::create_dir_all(own_folder());
    fs::OpenOptions::new().create(true).truncate(false).write(true).open(own_folder().join("running.lock"))
}

/// Whether an iceoff runs now.
pub fn is_running() -> bool {
    turn().is_ok_and(|f| matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)))
}

impl Turn {
    /// The one that is first gets its turn. The others have it do what they were asked for, and get none. Several that are started in the
    /// same moment, as for several documents, sort this out between them.
    pub fn take(what: &Asked) -> Option<Self> {
        let Ok(file) = turn() else { return Some(Self { _file: None }) };
        for _ in 0..100 {
            match file.try_lock() {
                Ok(()) => return Some(Self { _file: Some(file) }),
                Err(fs::TryLockError::Error(_)) => break,
                Err(fs::TryLockError::WouldBlock) if knock(what, None).is_some() => return None,
                Err(fs::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(100)),
            }
        }
        // The one that runs does not answer. Two are better than none.
        Some(Self { _file: None })
    }

    /// The turn of the one that comes after another: as soon as that has gone.
    pub fn after() -> Self {
        Self { _file: turn().ok().filter(|f| f.lock().is_ok()) }
    }
}

pub struct Door {
    port: u16,
    word: String,
}

impl Door {
    /// Opens the door. `asked` is called for whoever knocks, and what it answers is told them: nothing, or why it cannot be done.
    pub fn open(asked: impl Fn(Asked) -> Result<(), String> + Send + 'static) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let mut word = [0; 24];
        getrandom::fill(&mut word).map_err(std::io::Error::other)?;
        let word: String = word.iter().map(|b| format!("{b:02x}")).collect();
        let made = Self { port: listener.local_addr()?.port(), word };
        made.write()?;
        let word = made.word.clone();
        thread::spawn(move || {
            for guest in listener.incoming().flatten() {
                let _ = guest.set_read_timeout(Some(Duration::from_secs(3)));
                let Some(what) = heard(&guest, &word) else { continue };
                let said = serde_json::to_string(&asked(what)).unwrap_or_default();
                let _ = (&guest).write_all((said + "\n").as_bytes());
            }
        });
        Ok(made)
    }

    fn write(&self) -> std::io::Result<()> {
        let _ = fs::create_dir_all(own_folder());
        // Written beside and moved, so that nobody reads half of it.
        let new = own_folder().join(format!("running-{}.tmp", self.port));
        let mut open = fs::OpenOptions::new();
        open.create(true).write(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        open.open(&new)?.write_all(&serde_json::to_vec(&Note { port: self.port, word: self.word.clone() })?)?;
        fs::rename(new, note())
    }

    /// How the one that comes after finds this one again, once the note tells of itself.
    pub fn address(&self) -> String {
        format!("{}:{}", self.port, self.word)
    }

    pub fn close(&self) {
        if read_note().is_some_and(|n| n.word == self.word) {
            let _ = fs::remove_file(note());
        }
    }
}

fn heard(guest: &TcpStream, word: &str) -> Option<Asked> {
    let mut lines = BufReader::new(guest.take(1 << 20)).lines();
    if lines.next()?.ok()? != word {
        return None;
    }
    serde_json::from_str(&lines.next()?.ok()?).ok()
}

fn read_note() -> Option<Note> {
    serde_json::from_slice(&fs::read(note()).ok()?).ok()
}

/// Asks the iceoff that runs, or the one at an address. Nothing if there is none; else what it answered.
pub fn knock(what: &Asked, at: Option<&str>) -> Option<Result<(), String>> {
    let Note { port, word } = match at {
        Some(a) => a.split_once(':').and_then(|(p, w)| Some(Note { port: p.parse().ok()?, word: w.to_owned() }))?,
        None => read_note()?,
    };
    #[cfg(windows)]
    let_forward();
    let mut there = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(1)).ok()?;
    let _ = there.set_read_timeout(Some(Duration::from_secs(20)));
    there.write_all(format!("{word}\n{}\n", serde_json::to_string(what).ok()?).as_bytes()).ok()?;
    let mut said = String::new();
    BufReader::new(&there).read_line(&mut said).ok()?;
    serde_json::from_str(&said).ok()
}

/// Windows lets a program put its window in front only if the one that was just started allows it.
#[cfg(windows)]
#[allow(unsafe_code)]
fn let_forward() {
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: a number is all it takes.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn who_knows_the_word_is_heard() {
        let own = tempfile::tempdir().unwrap();
        crate::place::tests::in_folder(own.path(), || {
            assert_eq!(knock(&Asked::Leave, None), None);
            let heard = Arc::new(Mutex::new(vec![]));
            let all = heard.clone();
            let door = Door::open(move |what| {
                all.lock().unwrap().push(what.clone());
                if what == Asked::Leave { Err("報告 is not written".into()) } else { Ok(()) }
            })
            .unwrap();
            let open = Asked::Open(vec!["/a/合約.iceoff".into()]);
            assert_eq!(knock(&open, None), Some(Ok(())));
            assert_eq!(knock(&Asked::Leave, Some(&door.address())), Some(Err("報告 is not written".into())));
            assert_eq!(knock(&Asked::Arrived, Some(&format!("{}:0000", door.port))), None);
            assert_eq!(*heard.lock().unwrap(), [open, Asked::Leave]);
            door.close();
            let first = Turn::take(&Asked::Leave).unwrap();
            assert!(first._file.is_some() && is_running());
            drop(first);
            assert!(!is_running());
            assert_eq!(knock(&Asked::Leave, None), None);
        });
    }
}
