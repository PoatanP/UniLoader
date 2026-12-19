//! Background work. Every network or disk-heavy action runs on a worker
//! thread and reports back over a channel, so the UI never freezes.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use egui;
use uniloader_core::catalog::{InstallReport, SearchResult, Update};
use uniloader_core::instance::Instance;
use uniloader_core::launch::auth::{Account, DeviceCode};

pub enum Msg {
    Progress(String),
    Done(Box<Outcome>, bool),
}

pub enum Outcome {
    Search {
        result: SearchResult,
        append: bool,
    },
    /// Instance changed or created; the app reloads it and selects it.
    Instance {
        inst: Instance,
        report: InstallReport,
        note: Option<String>,
    },
    Refreshed(Instance),
    /// Background work with nothing to show.
    Nothing,
    /// Popular modpacks for the Home page.
    HomePacks(Vec<uniloader_core::catalog::Hit>),
    Versions(Vec<String>),
    /// Instances copied into UniLoader: (original folder, UniLoader's copy).
    Adopted {
        dirs: Vec<(PathBuf, PathBuf)>,
        errors: Vec<String>,
    },
    Updates {
        dir: PathBuf,
        updates: Vec<Update>,
    },
    DeviceCode(DeviceCode),
    SignedIn(Account),
    Launched {
        name: String,
        dir: PathBuf,
    },
    GameExited {
        name: String,
        dir: PathBuf,
        code: Option<i32>,
        log: PathBuf,
    },
    /// Modrinth category tags (with SVG icons).
    Categories(Vec<uniloader_core::modrinth::api::CategoryTag>),
    /// Java installs found on this PC; `for_major` is the row that asked.
    JavaFound {
        found: Vec<uniloader_core::launch::java::JavaInstall>,
        for_major: Option<u32>,
    },
    JavaInstalled {
        major: u32,
        path: PathBuf,
    },
    /// Instances found in the Modrinth App.
    ModrinthProfiles(Vec<uniloader_core::modrinth::app_import::AppProfile>),
    /// Disk use: (icon cache, game files) in bytes.
    Sizes(u64, u64),
    Info(String),
    Error(String),
}

pub struct Jobs {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub running: usize,
    pub status: Option<String>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self::new()
    }
}

impl Jobs {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, running: 0, status: None }
    }

    pub fn busy(&self) -> bool {
        self.running > 0
    }

    pub fn spawn<F>(&mut self, ctx: &egui::Context, label: &str, f: F)
    where
        F: FnOnce(&Reporter) -> Outcome + Send + 'static,
    {
        self.running += 1;
        self.status = Some(label.to_string());
        self.start(ctx, true, f);
    }

    /// Background work that doesn't block the UI or show a spinner
    /// (waiting for sign-in, watching a running game).
    pub fn spawn_quiet<F>(&mut self, ctx: &egui::Context, f: F)
    where
        F: FnOnce(&Reporter) -> Outcome + Send + 'static,
    {
        self.start(ctx, false, f);
    }

    fn start<F>(&mut self, ctx: &egui::Context, counted: bool, f: F)
    where
        F: FnOnce(&Reporter) -> Outcome + Send + 'static,
    {
        let reporter = Reporter { tx: self.tx.clone(), ctx: ctx.clone(), counted };
        std::thread::spawn(move || {
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&reporter)))
                .unwrap_or_else(|_| Outcome::Error("Something went wrong (internal error).".into()));
            let _ = reporter.tx.send(Msg::Done(Box::new(out), counted));
            reporter.ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Vec<Outcome> {
        let mut out = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Progress(s) => self.status = Some(s),
                Msg::Done(o, counted) => {
                    if counted {
                        self.running = self.running.saturating_sub(1);
                        if self.running == 0 {
                            self.status = None;
                        }
                    }
                    out.push(*o);
                }
            }
        }
        out
    }
}

pub struct Reporter {
    tx: Sender<Msg>,
    ctx: egui::Context,
    counted: bool,
}

impl Reporter {
    pub fn progress(&self, s: impl Into<String>) {
        if self.counted {
            let _ = self.tx.send(Msg::Progress(s.into()));
            self.ctx.request_repaint();
        }
    }

    /// Send an extra result before the job finishes (e.g. "game started",
    /// then later "game exited").
    pub fn send(&self, o: Outcome) {
        let _ = self.tx.send(Msg::Done(Box::new(o), false));
        self.ctx.request_repaint();
    }
}

/// A handle that can deliver one result after the job itself has finished.
pub struct Later {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Later {
    pub fn send(self, o: Outcome) {
        let _ = self.tx.send(Msg::Done(Box::new(o), false));
        self.ctx.request_repaint();
    }
}

impl Reporter {
    pub fn later(&self) -> Later {
        Later { tx: self.tx.clone(), ctx: self.ctx.clone() }
    }
}
