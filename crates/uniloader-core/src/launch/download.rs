//! Parallel file fetching for libraries and assets.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, RwLock};

use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct Job {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

impl Job {
    fn satisfied(&self) -> bool {
        match std::fs::metadata(&self.dest) {
            Ok(m) => self.size.map(|s| s == m.len()).unwrap_or(true),
            Err(_) => false,
        }
    }
}

static THREADS: AtomicUsize = AtomicUsize::new(10);

/// (our game root, other launchers' roots with the same layout)
static MIRRORS: RwLock<Option<(PathBuf, Vec<PathBuf>)>> = RwLock::new(None);

/// How many files to download at once.
pub fn set_concurrency(n: usize) {
    THREADS.store(n.clamp(1, 32), Ordering::Relaxed);
}

/// Before downloading a file under `game_root`, look for the same relative
/// path under each of `mirrors` (e.g. the Modrinth App's `meta` folder or
/// `.minecraft`) and copy it instead. Hashes are still checked.
pub fn set_mirrors(game_root: PathBuf, mirrors: Vec<PathBuf>) {
    *MIRRORS.write().unwrap() = Some((game_root, mirrors));
}

/// Other launchers' game folders registered with [`set_mirrors`].
pub fn mirrors() -> Vec<PathBuf> {
    MIRRORS.read().unwrap().as_ref().map(|(_, m)| m.clone()).unwrap_or_default()
}

fn copy_from_mirror(job: &Job) -> bool {
    let guard = MIRRORS.read().unwrap();
    let Some((root, mirrors)) = guard.as_ref() else { return false };
    let Ok(rel) = job.dest.strip_prefix(root) else { return false };
    for m in mirrors {
        let src = m.join(rel);
        let Ok(meta) = std::fs::metadata(&src) else { continue };
        if job.size.is_some_and(|s| s != meta.len()) {
            continue;
        }
        if let Some(want) = &job.sha1 {
            match crate::http::sha1_file(&src) {
                Ok(h) if h.eq_ignore_ascii_case(want) => {}
                _ => continue,
            }
        }
        if let Some(parent) = job.dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::copy(&src, &job.dest).is_ok() {
            return true;
        }
    }
    false
}

/// Fetch everything missing, several at a time. Calls `progress(done, total)`.
pub fn fetch_all(jobs: Vec<Job>, progress: &(dyn Fn(usize, usize) + Sync)) -> Result<()> {
    let todo: Vec<Job> = jobs.into_iter().filter(|j| !j.satisfied()).collect();
    let total = todo.len();
    if total == 0 {
        return Ok(());
    }
    let queue = Mutex::new(todo);
    let done = AtomicUsize::new(0);
    let first_err: Mutex<Option<Error>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..THREADS.load(Ordering::Relaxed) {
            s.spawn(|| loop {
                if first_err.lock().unwrap().is_some() {
                    return;
                }
                let Some(job) = queue.lock().unwrap().pop() else { return };
                let mut result = Ok(());
                for _attempt in 0..if copy_from_mirror(&job) { 0 } else { 3 } {
                    result = crate::http::download(&job.url, &job.dest, job.sha1.as_deref());
                    if result.is_ok() {
                        break;
                    }
                }
                if let Err(e) = result {
                    first_err.lock().unwrap().get_or_insert(Error::Other(format!("{}: {e}", job.url)));
                    return;
                }
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(25) || n == total {
                    progress(n, total);
                }
            });
        }
    });
    match first_err.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
