//! AnyOwl, the program on the person's own computer through which their AI is reached. It speaks plain HTTP on this computer only, so this
//! is all there is to it: no other computer is ever called from here.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;

/// Where a person gets AnyOwl for their computer.
pub fn get_it() -> &'static str {
    match std::env::consts::OS {
        "windows" => "https://github.com/limulidae/AnyOwl/releases/latest/download/AnyOwl-x64.msi",
        "macos" => "https://github.com/limulidae/AnyOwl/releases/latest/download/AnyOwl-Mac.zip",
        _ => "https://github.com/limulidae/AnyOwl/blob/main/INSTALL.md#linux",
    }
}

/// What happens to a question.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// AnyOwl is not there. It is looked for again every few seconds.
    Missing,
    /// The person is asked in their browser whether iceoff may; the page shows these four signs too.
    Asking {
        check: String,
        open: Option<String>,
    },
    /// The AI has begun, and what it is called.
    Begun(String),
    /// All of the answer there is so far.
    Text(String),
    Done(String),
    Failed(Trouble),
}

/// Why it did not work, as far as the person can do something about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The person said no in the browser.
    Refused,
    /// No AI is set up or signed in.
    NoAi,
    /// The plan's or the day's limit is reached.
    UsedUp,
    Paused,
    TooLong,
    TookTooLong,
    /// Stopped by the person.
    Stopped,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub why: Why,
    /// What AnyOwl says about it, in English.
    pub said: String,
}

impl Trouble {
    fn new(why: Why, said: impl Into<String>) -> Self {
        Self { said: said.into(), why }
    }

    fn of(event: &Value) -> Self {
        let of = |k: &str| event[k].as_str().unwrap_or_default();
        let why = match of("code") {
            "refused" => Why::Refused,
            "no_ai" | "not_signed_in" | "ai_too_old" | "ai_too_new" | "cannot" => Why::NoAi,
            "limit_used_up" | "daily_limit" | "share_used_up" | "share_unknown" => Why::UsedUp,
            "paused" => Why::Paused,
            "too_long" => Why::TooLong,
            "took_too_long" => Why::TookTooLong,
            "stopped" => Why::Stopped,
            _ => Why::Other,
        };
        Self::new(why, format!("{} {}", of("message"), of("fix")).trim())
    }
}

#[derive(Deserialize)]
struct Daemon {
    port: u16,
    secret: String,
}

fn home() -> Option<PathBuf> {
    let own = || std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(".anyowl"));
    std::env::var_os("ANYOWL_HOME").map(PathBuf::from).or_else(own)
}

fn random() -> String {
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The answer to a request: its number, and what is still to be read of it.
struct Reply {
    code: u16,
    body: Box<dyn BufRead>,
}

/// The parts a body is sent in when its length is not known before.
struct Chunks<R> {
    from: R,
    left: usize,
    done: bool,
}

impl<R: BufRead> Read for Chunks<R> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if self.left == 0 && !self.done {
            let mut line = String::new();
            self.from.read_line(&mut line)?;
            if line.trim().is_empty() {
                line.clear();
                self.from.read_line(&mut line)?;
            }
            self.left = usize::from_str_radix(line.trim().split(';').next().unwrap_or_default(), 16).unwrap_or(0);
            self.done = self.left == 0;
        }
        if self.done {
            return Ok(0);
        }
        let most = self.left.min(into.len());
        let got = self.from.read(&mut into[..most])?;
        self.left -= got;
        if got == 0 {
            self.done = true;
        }
        Ok(got)
    }
}

/// One request to this computer. The longest wait for a sign of life is `wait`.
fn call(port: u16, method: &str, path: &str, token: Option<&str>, body: Option<&Value>, wait: Duration) -> std::io::Result<Reply> {
    let to = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(2))?;
    to.set_read_timeout(Some(wait))?;
    to.set_nodelay(true)?;
    let body = body.map(Value::to_string).unwrap_or_default();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(t) = token {
        head.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if !body.is_empty() {
        head.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
    }
    (&to).write_all(format!("{head}\r\n{body}").as_bytes())?;
    let mut from = BufReader::new(to);
    let mut line = String::new();
    from.read_line(&mut line)?;
    let code = line.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let (mut long, mut parts) = (None, false);
    loop {
        line.clear();
        if from.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(n) = lower.strip_prefix("content-length:") {
            long = n.trim().parse::<u64>().ok();
        }
        parts |= lower.starts_with("transfer-encoding:") && lower.contains("chunked");
    }
    let body: Box<dyn BufRead> = match long {
        _ if parts => Box::new(BufReader::new(Chunks { done: false, from, left: 0 })),
        Some(n) => Box::new(from.take(n)),
        None => Box::new(from),
    };
    Ok(Reply { body, code })
}

fn value(mut r: Reply) -> Value {
    let mut text = String::new();
    let _ = r.body.read_to_string(&mut text);
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

/// A question on its way, which can be stopped.
#[derive(Clone)]
pub struct Owl {
    /// Where the token is kept that says iceoff is allowed.
    token: PathBuf,
    app: String,
    about: String,
    stopped: Arc<AtomicBool>,
}

const SOON: Duration = Duration::from_secs(5);

impl Owl {
    pub fn new(token: PathBuf, app: &str, about: &str) -> Self {
        Self { about: about.into(), app: app.into(), stopped: Arc::default(), token }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// The port of the person's own AnyOwl, which proves that it is: another program could stand there and wait for the token.
    fn find() -> Option<u16> {
        let file = std::fs::read_to_string(home()?.join("daemon.json")).ok()?;
        let d: Daemon = serde_json::from_str(&file).ok()?;
        let prove = random();
        let said = value(call(d.port, "GET", &format!("/v1?prove={prove}"), None, None, SOON).ok()?);
        let mut mac = Hmac::<Sha256>::new_from_slice(d.secret.as_bytes()).ok()?;
        mac.update(prove.as_bytes());
        let proof: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
        (said["proof"].as_str() == Some(&proof)).then_some(d.port)
    }

    fn keep(&self, token: &str) -> std::io::Result<()> {
        if let Some(folder) = self.token.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut open = std::fs::OpenOptions::new();
        open.create(true).truncate(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        open.open(&self.token)?.write_all(token.as_bytes())
    }

    /// Asks the person, in their browser, whether iceoff may use their AI.
    fn connect(&self, port: u16, tell: &mut dyn FnMut(Event)) -> Result<String, Trouble> {
        let broken = |e: std::io::Error| Trouble::new(Why::Other, e.to_string());
        let body = json!({ "app": self.app, "about": self.about });
        let asked = value(call(port, "POST", "/v1/connect", None, Some(&body), SOON).map_err(broken)?);
        let Some(id) = asked["id"].as_str().filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))) else {
            return Err(Trouble::of(&asked));
        };
        let open = (asked["opened"] != true).then(|| format!("http://127.0.0.1:{port}/"));
        tell(Event::Asking { check: asked["check"].as_str().unwrap_or_default().into(), open });
        loop {
            if self.is_stopped() {
                return Err(Trouble::new(Why::Stopped, ""));
            }
            let said = value(call(port, "GET", &format!("/v1/connect/{id}?wait=2"), None, None, Duration::from_secs(10)).map_err(broken)?);
            match said["status"].as_str() {
                Some("waiting") => {}
                Some("yes") => {
                    let token = said["token"].as_str().unwrap_or_default().to_owned();
                    self.keep(&token).map_err(broken)?;
                    return Ok(token);
                }
                Some("no") => return Err(Trouble::new(Why::Refused, "")),
                _ => return Err(Trouble::of(&said)),
            }
        }
    }

    /// Asks, and tells everything that happens, to the end. It waits for AnyOwl to be there and for the person to allow it, so it can take
    /// long: it is not for the thread the window is drawn on.
    pub fn ask(&self, system: &str, text: &str, title: &str, mut tell: impl FnMut(Event)) {
        // The whole of the question is looked at: what is asked about, and the wish.
        let strict = crate::script::is_strict(text, title);
        let mend = |t: String| if strict { crate::script::mended(t) } else { t };
        let mut hear = |e| tell(if let Event::Text(t) = e { Event::Text(mend(t)) } else { e });
        let end = match self.go(system, text, title, &mut hear) {
            Ok(text) => Event::Done(mend(text)),
            Err(_) if self.is_stopped() => Event::Failed(Trouble::new(Why::Stopped, "")),
            Err(t) => Event::Failed(t),
        };
        tell(end);
    }

    fn go(&self, system: &str, text: &str, title: &str, tell: &mut dyn FnMut(Event)) -> Result<String, Trouble> {
        let mut missed = false;
        let port = loop {
            if let Some(port) = Self::find() {
                break port;
            }
            if !std::mem::replace(&mut missed, true) {
                tell(Event::Missing);
            }
            for _ in 0..10 {
                if self.is_stopped() {
                    return Err(Trouble::new(Why::Stopped, ""));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        };
        let mut token = std::fs::read_to_string(&self.token).map(|t| t.trim().to_owned()).ok().filter(|t| !t.is_empty());
        // A token that no longer counts is asked for once more.
        for _ in 0..2 {
            let own = match token.take() {
                Some(t) => t,
                None => self.connect(port, tell)?,
            };
            match self.answer(port, &own, (system, text, title), tell) {
                Err(None) => {
                    let _ = std::fs::remove_file(&self.token);
                }
                Err(Some(t)) => return Err(t),
                Ok(text) => return Ok(text),
            }
        }
        Err(Trouble::new(Why::Refused, ""))
    }

    /// One question, once iceoff is allowed. No trouble named means that it is not, after all.
    fn answer(&self, port: u16, token: &str, asked: (&str, &str, &str), tell: &mut dyn FnMut(Event)) -> Result<String, Option<Trouble>> {
        let id = random();
        let broken = |e: std::io::Error| Some(Trouble::new(Why::Other, e.to_string()));
        let body = json!({ "id": id, "stream": true, "system": asked.0, "text": asked.1, "title": asked.2 });
        // Whoever stops it stops it at once, also while nothing comes.
        let over = Arc::new(AtomicBool::new(false));
        let (stopped, done, path, own) = (self.stopped.clone(), over.clone(), format!("/v1/ask/{id}"), token.to_owned());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                if stopped.load(Ordering::Relaxed) {
                    let _ = call(port, "DELETE", &path, Some(&own), None, Duration::from_secs(20));
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let said = (|| {
            let reply = call(port, "POST", "/v1/ask", Some(token), Some(&body), Duration::from_secs(20 * 60)).map_err(broken)?;
            if reply.code != 200 {
                let e = value(reply);
                return Err(if e["code"] == "not_linked" { None } else { Some(Trouble::of(&e)) });
            }
            let mut text = String::new();
            for line in reply.body.lines() {
                let event: Value = serde_json::from_str(&line.map_err(broken)?).unwrap_or(Value::Null);
                match event["type"].as_str() {
                    Some("start") => tell(Event::Begun(event["name"].as_str().unwrap_or_default().into())),
                    Some("text") => {
                        text.push_str(event["text"].as_str().unwrap_or_default());
                        tell(Event::Text(text.clone()));
                    }
                    Some("done") => return Ok(event["text"].as_str().unwrap_or(&text).to_owned()),
                    Some("error") => return Err(Some(Trouble::of(&event))),
                    _ => {}
                }
            }
            Err(Some(Trouble::new(Why::Other, "The answer broke off.")))
        })();
        over.store(true, Ordering::Relaxed);
        said
    }
}
