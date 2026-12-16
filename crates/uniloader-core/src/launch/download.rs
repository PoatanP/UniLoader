//! Parallel file fetching for libraries and assets.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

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

/// Fetch everything missing, 8 at a time. Calls `progress(done, total)`.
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
        for _ in 0..8 {
            s.spawn(|| loop {
                if first_err.lock().unwrap().is_some() {
                    return;
                }
                let Some(job) = queue.lock().unwrap().pop() else { return };
                let mut result = Ok(());
                for _attempt in 0..3 {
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
