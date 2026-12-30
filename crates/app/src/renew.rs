//! Only one iceoff runs at a time, and that one hears of new ones and brings them here when the person says so.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{App, Context, Entity, Global, Task, prelude::*};
use iceoff_settle::{Asked, Door, Home, Manager, News, Turn, knock, log};

use crate::{shelf, words};

/// How far bringing a new one here is.
pub enum Stage {
    Quiet,
    /// There is a new one.
    There,
    /// It is on its way, and how much of it is here.
    Coming(f32),
    /// It takes the place of this one. Nothing can be written meanwhile, so that nothing is lost.
    Swapping,
    /// It is not here, and why.
    Failed(String),
}

type Guest = (Asked, SyncSender<Result<(), String>>);

pub struct Renew {
    pub stage: Stage,
    news: Option<News>,
    door: Option<Door>,
    /// The new one has opened its windows.
    arrived: bool,
    _turn: Option<Turn>,
    _tasks: Vec<Task<()>>,
}

struct The(Entity<Renew>);

impl Global for The {}

pub fn the(cx: &App) -> Entity<Renew> {
    cx.global::<The>().0.clone()
}

/// How long the new one may take until its windows are there.
const PATIENCE: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

pub fn begin(turn: Option<Turn>, cx: &mut App) {
    let (send, heard) = unbounded::<Guest>();
    let door = open_door(send);
    let entity = cx.new(|cx| {
        let tasks = vec![Renew::listen(heard, cx), Renew::look(cx)];
        Renew { arrived: false, door, news: None, stage: Stage::Quiet, _tasks: tasks, _turn: turn }
    });
    cx.set_global(The(entity));
}

fn open_door(send: UnboundedSender<Guest>) -> Option<Door> {
    let asked = move |what: Asked| {
        let (tell, told) = std::sync::mpsc::sync_channel(1);
        send.unbounded_send((what, tell)).map_err(|_| "closing".to_owned())?;
        told.recv_timeout(Duration::from_secs(15)).map_err(|_| "it does not answer".to_owned())?
    };
    Door::open(asked).inspect_err(|e| log(format!("Others cannot be heard: {e}"))).ok()
}

/// Nobody needs to knock any more.
pub fn close(cx: &App) {
    if let Some(door) = &the(cx).read(cx).door {
        door.close();
    }
}

/// Once another has gone, this one is the one that runs.
pub fn take_turn(cx: &mut App) {
    let turn = cx.background_spawn(async { Turn::after() });
    the(cx).update(cx, |_, cx| {
        cx.spawn(async move |this, cx| {
            let turn = turn.await;
            let _ = this.update(cx, |r, _| r._turn = Some(turn));
            cx.background_spawn(async { iceoff_settle::sweep() }).await;
        })
        .detach();
    });
}

impl Renew {
    /// Does what other iceoffs ask for.
    fn listen(mut heard: UnboundedReceiver<Guest>, cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            while let Some((what, tell)) = heard.next().await {
                match what {
                    Asked::Open(paths) => {
                        let _ = tell.send(Ok(()));
                        cx.update(|cx| {
                            cx.activate(true);
                            if paths.is_empty() { shelf::come_back(cx) } else { paths.iter().for_each(|p| shelf::open(p, cx)) }
                        });
                    }
                    Asked::Leave => {
                        let kept = cx.update(shelf::settle);
                        let goes = kept.is_ok();
                        let _ = tell.send(kept);
                        if goes {
                            log("Another iceoff asked this one to leave. Everything is written.");
                            // What it was told has to get there first.
                            cx.background_executor().timer(Duration::from_millis(200)).await;
                            cx.update(shelf::leave);
                        }
                    }
                    Asked::Arrived => {
                        let _ = tell.send(Ok(()));
                        let _ = this.update(cx, |r, _| r.arrived = true);
                    }
                }
            }
        })
    }

    /// Looks now and then whether there is a new one.
    fn look(cx: &Context<Self>) -> Task<()> {
        let (Some(own), Home::Here | Home::Managed(Manager::Deb)) = (iceoff_settle::build(), iceoff_settle::home()) else {
            return Task::ready(());
        };
        cx.spawn(async move |this, cx| {
            // First the person's documents, then this.
            cx.background_executor().timer(Duration::from_secs(4)).await;
            loop {
                match cx.background_spawn(async move { iceoff_settle::news(own) }).await {
                    Ok(None) => {}
                    Ok(Some(news)) => {
                        let _ = this.update(cx, |r, cx| {
                            if matches!(r.stage, Stage::Quiet | Stage::There) {
                                if r.news.as_ref().is_none_or(|n| n.build != news.build) {
                                    log(format!("There is a new iceoff, build {}.", news.build));
                                }
                                (r.news, r.stage) = (Some(news), Stage::There);
                                cx.notify();
                            }
                        });
                    }
                    // Many computers are not on the internet. Nobody has to be told.
                    Err(e) => log(format!("Whether there is a new iceoff is not known: {e:#}")),
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
    }

    /// What is new, as whoever made it tells people.
    pub fn told(&self) -> &[String] {
        self.news.as_ref().map_or(&[], |n| n.told(words::is_chinese()))
    }

    pub fn is_still(&self) -> bool {
        matches!(self.stage, Stage::Swapping)
    }

    /// Brings the new one here and lets it take over.
    pub fn go(&mut self, cx: &mut Context<Self>) {
        let Some(news) = self.news.clone().filter(|_| matches!(self.stage, Stage::There | Stage::Failed(_))) else { return };
        self.stage = Stage::Coming(0.);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = Self::bring(&this, news, cx).await;
            let _ = this.update(cx, |r, cx| {
                if let Err(e) = done {
                    r.stage = Stage::Failed(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    async fn bring(this: &gpui::WeakEntity<Self>, news: News, cx: &mut gpui::AsyncApp) -> Result<(), String> {
        let here = Arc::new(AtomicU32::new(0));
        let got = here.clone();
        let fetching = cx.background_spawn(async move { iceoff_settle::fetch(&news, |part| got.store((part * 1000.) as u32, Ordering::Relaxed)) });
        let shown = this
            .update(cx, |_, cx| {
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_millis(120)).await;
                        let part = here.load(Ordering::Relaxed) as f32 / 1000.;
                        let _ = this.update(cx, |r, cx| {
                            r.stage = Stage::Coming(part);
                            cx.notify();
                        });
                    }
                })
            })
            .map_err(|_| String::new())?;
        let file = fetching.await;
        drop(shown);
        let file = file.map_err(|e| {
            log(format!("Not downloaded: {e:#}"));
            format!("{}\n{e:#}", words::not_fetched())
        })?;
        // From here on the documents rest, as they are written now.
        cx.update(|cx| {
            shelf::settle(cx)?;
            let _ = this.update(cx, |r, cx| {
                r.stage = Stage::Swapping;
                cx.notify();
            });
            Ok::<_, String>(())
        })?;
        cx.background_executor().timer(Duration::from_millis(120)).await;
        let swap = cx.background_spawn(async move { iceoff_settle::put_new(&file) }).await.map_err(|e| format!("{e:#}"))?;
        let (mut args, address) = cx.update(|cx| {
            let paths: Vec<PathBuf> = shelf::open_paths(cx);
            (paths.into_iter().map(PathBuf::into_os_string).collect::<Vec<OsString>>(), this.read_with(cx, |r, _| r.door.as_ref().map(Door::address)))
        });
        let address = address.ok().flatten().unwrap_or_default();
        args.splice(0..0, ["--after".into(), address.into()]);
        let started = cx.background_spawn(async move { iceoff_settle::start(&args) }).await;
        let failed = match started {
            Ok(mut child) => {
                let since = Instant::now();
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    if this.read_with(cx, |r, _| r.arrived).unwrap_or(false) {
                        log("The new one runs. This one goes.");
                        cx.update(shelf::leave);
                        return Ok(());
                    }
                    if let Some(end) = child.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
                        break format!("it closed by itself ({end})");
                    }
                    if since.elapsed() > PATIENCE {
                        if let Some(c) = &mut child {
                            let _ = c.kill();
                            let _ = c.wait();
                        }
                        break "it does not open".into();
                    }
                }
            }
            Err(e) => format!("{e:#}"),
        };
        log(format!("The new one does not work here: {failed}"));
        if let Some(swap) = swap {
            cx.background_spawn(async move { swap.back() }).await;
        }
        Err(format!("{}\n{failed}", words::new_one_fails()))
    }
}

/// Whoever comes after another says that its windows are open.
pub fn arrived(address: String, cx: &App) {
    cx.background_spawn(async move {
        if knock(&Asked::Arrived, Some(&address)).is_none() {
            log("The one before does not answer any more.");
        }
    })
    .detach();
}
