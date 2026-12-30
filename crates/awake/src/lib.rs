//! Keeps the screen on while something is shown on it: nobody touches the computer while they talk, and it must not go dark meanwhile.

/// As long as this is there, the screen stays on.
pub struct Awake(#[allow(dead_code, reason = "it is only held")] Option<Hold>);

/// If the computer does not allow it, all goes on, and the screen may go dark.
#[must_use]
pub fn stay_awake() -> Awake {
    Awake(hold())
}

#[cfg(windows)]
struct Hold;

#[cfg(windows)]
#[allow(unsafe_code)]
fn say(on: bool) -> bool {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    let what = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: it takes one number, and holds for the thread that asks. Whoever holds this stays on the window's thread.
    unsafe { SetThreadExecutionState(what) }.0 != 0
}

#[cfg(windows)]
fn hold() -> Option<Hold> {
    say(true).then_some(Hold)
}

#[cfg(windows)]
impl Drop for Hold {
    fn drop(&mut self) {
        say(false);
    }
}

#[cfg(target_os = "macos")]
struct Hold(std::process::Child);

/// The Mac's own program for this ends with whoever it was started for, also if that one breaks.
#[cfg(target_os = "macos")]
fn hold() -> Option<Hold> {
    use std::process::Stdio;
    let mut c = std::process::Command::new("/usr/bin/caffeinate");
    c.args(["-d", "-i", "-w", &std::process::id().to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.spawn().ok().map(Hold)
}

#[cfg(target_os = "macos")]
impl Drop for Hold {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Whoever is asked forgets it as soon as nobody is on the line any more.
#[cfg(not(any(windows, target_os = "macos")))]
struct Hold(#[allow(dead_code, reason = "it is only held")] std::sync::mpsc::Sender<()>);

#[cfg(not(any(windows, target_os = "macos")))]
fn hold() -> Option<Hold> {
    let (line, goes) = std::sync::mpsc::channel();
    // It may take a while to answer, and nobody is to wait for that.
    let ask = move || {
        let Ok(c) = zbus::blocking::Connection::session() else { return };
        let to = "org.freedesktop.ScreenSaver";
        let _ = c.call_method(Some(to), "/org/freedesktop/ScreenSaver", Some(to), "Inhibit", &("iceoff", "a presentation is shown"));
        let _ = goes.recv();
    };
    std::thread::Builder::new().name("awake".into()).spawn(ask).ok()?;
    Some(Hold(line))
}

#[cfg(test)]
mod tests {
    #[test]
    fn asking_never_stops_anything() {
        drop(super::stay_awake());
    }
}
