//! Long operations that report progress and can be cancelled.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rayon::{ThreadPool, ThreadPoolBuilder};
use tauri::State;
use tauri::ipc::Channel;

use crate::state::App;

pub struct Jobs {
    running: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    /// Long work has threads of its own, so that searching and opening files stay quick meanwhile.
    pool: ThreadPool,
}

impl Default for Jobs {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(1, |cores| cores.get().div_ceil(2));
        let pool = ThreadPoolBuilder::new().num_threads(threads).build();
        Self { running: Mutex::default(), pool: pool.expect("cannot start worker threads") }
    }
}

pub struct Job<'a> {
    jobs: &'a Jobs,
    id: u32,
    cancelled: Arc<AtomicBool>,
    progress: Channel<u64>,
    done: AtomicU64,
    reported: Mutex<Instant>,
}

impl Jobs {
    /// Runs long work on the threads set aside for it.
    pub fn run<T: Send>(&self, work: impl FnOnce() -> T + Send) -> T {
        self.pool.install(work)
    }

    /// `id` is chosen by the page, so it can cancel before the first answer arrives.
    pub fn start(&self, id: u32, progress: Channel<u64>) -> Job<'_> {
        let cancelled = Arc::new(AtomicBool::new(false));
        self.running.lock().unwrap().insert(id, cancelled.clone());
        Job {
            jobs: self,
            id,
            cancelled,
            progress,
            done: AtomicU64::new(0),
            reported: Mutex::new(Instant::now()),
        }
    }
}

impl Job<'_> {
    /// Counts `bytes` as done; returns `false` once the job is cancelled.
    pub fn advance(&self, bytes: u64) -> bool {
        const INTERVAL: Duration = Duration::from_millis(50);
        let done = self.done.fetch_add(bytes, Relaxed) + bytes;
        if let Ok(mut reported) = self.reported.try_lock()
            && reported.elapsed() >= INTERVAL
        {
            *reported = Instant::now();
            // The page may be gone; the job still finishes or is cancelled on its own.
            let _ = self.progress.send(done);
        }
        !self.cancelled.load(Relaxed)
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        self.jobs.running.lock().unwrap().remove(&self.id);
    }
}

#[tauri::command]
pub fn cancel(app: State<App>, job: u32) {
    if let Some(cancelled) = app.jobs.running.lock().unwrap().get(&job) {
        cancelled.store(true, Relaxed);
    }
}
