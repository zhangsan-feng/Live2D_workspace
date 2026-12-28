//! Parallel bounded material loader per viewport, with batch atomic publish,
//! generation invalidation, on-demand wakeup, and no render-thread waits.
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
};

struct Shared<T> {
    generation: u64,
    closed: bool,
    failed: bool,
    queue: VecDeque<(u64, PathBuf)>,
    in_flight: usize,
    staging: Vec<(PathBuf, T)>,
    ready: Vec<(PathBuf, T)>,
}

pub(super) struct Stream<T> {
    state: Arc<(Mutex<Shared<T>>, Condvar)>,
}

impl<T: Send + 'static> Stream<T> {
    pub fn new(
        load: impl Fn(PathBuf) -> T + Send + Sync + 'static,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> std::io::Result<Self> {
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get().clamp(2, 4));
        Self::with_workers(workers, load, wake)
    }

    pub fn with_workers(
        workers: usize,
        load: impl Fn(PathBuf) -> T + Send + Sync + 'static,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> std::io::Result<Self> {
        let workers = workers.max(1);
        let state = Arc::new((
            Mutex::new(Shared {
                generation: 0,
                closed: false,
                failed: false,
                queue: VecDeque::new(),
                in_flight: 0,
                staging: Vec::new(),
                ready: Vec::new(),
            }),
            Condvar::new(),
        ));
        let load = Arc::new(load);
        for index in 0..workers {
            let worker_state = Arc::clone(&state);
            let worker_load = Arc::clone(&load);
            let worker_wake = Arc::clone(&wake);
            if let Err(err) = std::thread::Builder::new()
                .name(format!("avatar-3d-material-{index}"))
                .spawn(move || worker_loop(worker_state, worker_load, worker_wake))
            {
                let (lock, cvar) = &*state;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                guard.closed = true;
                cvar.notify_all();
                return Err(err);
            }
        }
        Ok(Self { state })
    }

    pub fn invalidate(&mut self) {
        let (lock, _) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.generation = guard.generation.wrapping_add(1);
        guard.queue.clear();
        guard.in_flight = 0;
        guard.staging.clear();
        guard.ready.clear();
    }

    pub fn enqueue(&mut self, paths: Vec<PathBuf>) -> Result<(), ()> {
        if paths.is_empty() {
            return Ok(());
        }
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if guard.failed || guard.closed {
            return Err(());
        }
        let generation = guard.generation;
        guard.in_flight += paths.len();
        for path in paths {
            guard.queue.push_back((generation, path));
        }
        cvar.notify_all();
        Ok(())
    }

    pub fn drain(&mut self) -> Result<Vec<(PathBuf, T)>, ()> {
        let (lock, _) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if guard.failed {
            return Err(());
        }
        Ok(std::mem::take(&mut guard.ready))
    }
}

impl<T> Drop for Stream<T> {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.closed = true;
        guard.queue.clear();
        guard.staging.clear();
        guard.ready.clear();
        cvar.notify_all();
    }
}

fn worker_loop<T: Send + 'static>(
    state: Arc<(Mutex<Shared<T>>, Condvar)>,
    load: Arc<dyn Fn(PathBuf) -> T + Send + Sync>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let (lock, cvar) = &*state;
    loop {
        let (job_gen, path) = {
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if guard.closed || guard.failed {
                    return;
                }
                if let Some(job) = guard.queue.pop_front() {
                    if job.0 != guard.generation {
                        continue;
                    }
                    break job;
                }
                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
        };
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load(path.clone())));
        let mut should_wake = false;
        {
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            match result {
                Ok(value) => {
                    if job_gen == guard.generation && !guard.closed && !guard.failed {
                        guard.staging.push((path, value));
                        guard.in_flight = guard.in_flight.saturating_sub(1);
                        if guard.in_flight == 0 {
                            let mut finished = std::mem::take(&mut guard.staging);
                            guard.ready.append(&mut finished);
                            should_wake = true;
                        }
                    }
                }
                Err(_) => {
                    guard.failed = true;
                    guard.queue.clear();
                    guard.in_flight = 0;
                    guard.staging.clear();
                    guard.ready.clear();
                    cvar.notify_all();
                    should_wake = true;
                }
            }
        }
        if should_wake {
            wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn stalled_loader_does_not_block_or_publish_stale_results() {
        let (entered, started) = mpsc::channel();
        let (resume_old, gate_old) = mpsc::channel();
        let gate_old = Mutex::new(gate_old);
        let (wake, frames) = mpsc::channel();
        let mut stream = Stream::with_workers(
            2,
            move |path| {
                let _ = entered.send((path.clone(), std::thread::current().id()));
                if path == PathBuf::from("old") {
                    gate_old
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                }
                path
            },
            Arc::new(move || {
                let _ = wake.send(());
            }),
        )
        .unwrap();
        let timeout = Duration::from_secs(5);
        stream.enqueue(vec!["old".into()]).unwrap();
        let (first_path, worker_tid) = started.recv_timeout(timeout).unwrap();
        assert_eq!(first_path, PathBuf::from("old"));
        assert_ne!(worker_tid, std::thread::current().id());
        assert!(stream.drain().unwrap().is_empty());

        stream.invalidate();
        stream.enqueue(vec!["new".into()]).unwrap();
        frames.recv_timeout(timeout).unwrap();
        let results = stream.drain().unwrap();
        assert_eq!(results, vec![(PathBuf::from("new"), PathBuf::from("new"))]);

        resume_old.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        assert!(stream.drain().unwrap().is_empty());
        assert!(frames.try_recv().is_err());
    }

    #[test]
    fn batch_publishes_all_items_with_single_wake() {
        let (wake, frames) = mpsc::channel();
        let mut stream = Stream::with_workers(
            4,
            |path| path,
            Arc::new(move || {
                let _ = wake.send(());
            }),
        )
        .unwrap();
        let paths: Vec<PathBuf> = (0..6).map(|i| PathBuf::from(format!("tex-{i}.png"))).collect();
        stream.enqueue(paths.clone()).unwrap();
        frames.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut results: Vec<PathBuf> = stream.drain().unwrap().into_iter().map(|(p, _)| p).collect();
        results.sort();
        assert_eq!(results, paths);
        assert!(frames.try_recv().is_err());
    }
}
