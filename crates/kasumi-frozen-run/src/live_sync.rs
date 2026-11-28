//! Interval durability: a commit returns once its frame is written to the
//! WAL, and a background thread makes it durable within the interval. A
//! failed synchronization fences the writer, as a failed per-commit one does.
use crate::live_wal::{Reach, sync_to};
use std::{
    fs::File,
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// The longest interval accepted: a bound that a caller can still reason about.
pub const MAX_SYNC_INTERVAL: Duration = Duration::from_secs(600);

struct State {
    /// The current WAL generation, as a descriptor of its own.
    file: Arc<File>,
    /// Counts recorded writes; `synced` is the count a completed
    /// synchronization covered. Anything recorded is durable once they meet.
    writes: u64,
    synced: u64,
    /// The newest sequence written.
    written: u64,
    /// When the oldest write no synchronization has started on was recorded.
    since: Option<Instant>,
    /// Every sequence through this one is durable.
    durable: u64,
    failed: Option<(io::ErrorKind, String)>,
    syncs: u64,
    stop: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    interval: Duration,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Synchronize what the state names, without holding the lock while the
    /// device works, and record the outcome.
    fn sync(&self, mut state: MutexGuard<'_, State>) -> io::Result<u64> {
        let (file, writes, written) = (state.file.clone(), state.writes, state.written);
        state.since = None;
        drop(state);
        let result = sync_to(&file, Reach::Durable);
        let mut state = self.lock();
        match result {
            Ok(()) => {
                state.syncs += 1;
                state.synced = state.synced.max(writes);
                state.durable = state.durable.max(written);
                Ok(state.durable)
            }
            Err(error) => {
                state.failed = Some((error.kind(), error.to_string()));
                Err(error)
            }
        }
    }

    fn run(&self) {
        let mut state = self.lock();
        loop {
            while state.since.is_none() && !state.stop {
                state = self
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.stop {
                return;
            }
            let deadline = state.since.unwrap() + self.interval;
            loop {
                let now = Instant::now();
                if state.stop || state.since.is_none() || now >= deadline {
                    break;
                }
                state = self
                    .wake
                    .wait_timeout(state, deadline - now)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            if state.stop {
                return;
            }
            if state.since.is_some() {
                // The owner sees a failure at its next operation.
                let _ = self.sync(state);
                state = self.lock();
            }
        }
    }
}

pub(crate) struct Syncer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Syncer {
    /// Start synchronizing `file`, whose frames through `durable` are durable.
    pub(crate) fn start(interval: Duration, file: File, durable: u64) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                file: Arc::new(file),
                writes: 0,
                synced: 0,
                written: durable,
                since: None,
                durable,
                failed: None,
                syncs: 0,
                stop: false,
            }),
            wake: Condvar::new(),
            interval,
        });
        let worker = shared.clone();
        let thread = std::thread::Builder::new()
            .name("kasumi-wal-sync".into())
            .spawn(move || worker.run())?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// The error of a failed background synchronization, if one failed.
    pub(crate) fn check(&self) -> io::Result<()> {
        match &self.shared.lock().failed {
            Some((kind, message)) => Err(io::Error::new(
                *kind,
                format!("background WAL synchronization failed: {message}"),
            )),
            None => Ok(()),
        }
    }

    /// Record that frames through `sequence` were written to the current
    /// file, or that a level and manifest published through it were
    /// synchronized only in order: either becomes durable within the interval.
    pub(crate) fn wrote(&self, sequence: u64) {
        let mut state = self.shared.lock();
        state.writes += 1;
        state.written = sequence;
        if state.since.is_none() {
            state.since = Some(Instant::now());
            self.shared.wake.notify_one();
        }
    }

    /// Follow a new WAL generation.
    pub(crate) fn rotate(&self, file: File) {
        self.shared.lock().file = Arc::new(file);
    }

    /// Make every write recorded so far durable now, even one that a
    /// background synchronization in progress covers, and return the
    /// sequence through which every commit is durable.
    pub(crate) fn sync(&self) -> io::Result<u64> {
        self.check()?;
        let state = self.shared.lock();
        if state.synced == state.writes {
            return Ok(state.durable);
        }
        self.shared.sync(state)
    }

    pub(crate) fn interval(&self) -> Duration {
        self.shared.interval
    }

    /// Every sequence through this one is durable.
    pub(crate) fn durable(&self) -> u64 {
        self.shared.lock().durable
    }

    /// Successful synchronizations made so far.
    pub(crate) fn syncs(&self) -> u64 {
        self.shared.lock().syncs
    }
}

impl Drop for Syncer {
    /// Stop the thread, then make what is left durable if nothing failed.
    /// Call [`Syncer::sync`] first to learn whether that succeeded.
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.wake.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = self.sync();
    }
}
