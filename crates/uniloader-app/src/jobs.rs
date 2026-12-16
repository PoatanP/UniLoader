//! Background work. Every network or disk-heavy action runs on a worker
//! thread and reports back over a channel, so the UI never freezes.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui;
use uniloader_core::catalog::{InstallReport, SearchResult, Update};
use uniloader_core::instance::Instance;

pub enum Msg {
    Progress(String),
    Done(Outcome),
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
    Adopted {
        dirs: Vec<PathBuf>,
        errors: Vec<String>,
    },
    Updates {
        dir: PathBuf,
        updates: Vec<Update>,
    },
    Info(String),
    Error(String),
}

pub struct Jobs {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub running: usize,
    pub status: Option<String>,
}

impl Jobs {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            running: 0,
            status: None,
        }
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
        let reporter = Reporter {
            tx: self.tx.clone(),
            ctx: ctx.clone(),
        };
        std::thread::spawn(move || {
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&reporter)))
                .unwrap_or_else(|_| {
                    Outcome::Error("Something went wrong (internal error).".into())
                });
            let _ = reporter.tx.send(Msg::Done(out));
            reporter.ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Vec<Outcome> {
        let mut out = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Progress(s) => self.status = Some(s),
                Msg::Done(o) => {
                    self.running = self.running.saturating_sub(1);
                    if self.running == 0 {
                        self.status = None;
                    }
                    out.push(o);
                }
            }
        }
        out
    }
}

pub struct Reporter {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Reporter {
    pub fn progress(&self, s: impl Into<String>) {
        let _ = self.tx.send(Msg::Progress(s.into()));
        self.ctx.request_repaint();
    }
}
