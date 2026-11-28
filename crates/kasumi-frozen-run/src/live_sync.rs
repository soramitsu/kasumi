//! Interval durability: a commit returns once its frame is written to the
//! WAL. The interval schedules a background sync of pending writes. Writes
//! arriving during a sync may have to wait for the next one to start.
//! A failed synchronization fences the writer, as a failed
//! per-commit one does, and nothing counts as durable after it: one
//! synchronization runs at a time, so a later one cannot succeed on data
//! whose write-back an earlier one reported lost.
use crate::live_wal::sync_durable;
use std::{
    fs::File,
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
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
    syncs: u64,
    stop: bool,
    #[cfg(test)]
    next_sync: Option<TestSync>,
}

#[cfg(test)]
type TestSync = Box<dyn FnOnce(&File) -> io::Result<()> + Send>;

struct Shared {
    state: Mutex<State>,
    /// Set under the state lock, by a failed synchronization or by a
    /// foreground failure that fenced the writer. Acknowledgments can check
    /// it without taking that lock.
    failed: OnceLock<(io::ErrorKind, String)>,
    wake: Condvar,
    interval: Duration,
    /// Held for the whole of each synchronization, before `state`.
    turn: Mutex<()>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Make every write recorded so far durable, waiting for a
    /// synchronization already running, and return the sequence through
    /// which every commit is durable. The state lock is not held while the
    /// device works.
    fn sync(&self) -> io::Result<u64> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.lock();
        self.check()?;
        if state.synced == state.writes {
            return Ok(state.durable);
        }
        let (file, writes, written) = (state.file.clone(), state.writes, state.written);
        state.since = None;
        #[cfg(test)]
        let next_sync = state.next_sync.take();
        drop(state);
        #[cfg(test)]
        let result = match next_sync {
            Some(sync) => sync(&file),
            None => sync_durable(&file),
        };
        #[cfg(not(test))]
        let result = sync_durable(&file);
        let mut state = self.lock();
        match result {
            // A foreground failure recorded while the device worked fenced
            // the writer: this synchronization no longer counts.
            Ok(()) if self.failed.get().is_some() => self.check().map(|()| state.durable),
            Ok(()) => {
                state.syncs += 1;
                state.synced = writes;
                state.durable = written;
                Ok(written)
            }
            Err(error) => {
                let _ = self.failed.set((error.kind(), error.to_string()));
                Err(error)
            }
        }
    }

    fn run(&self) {
        let mut state = self.lock();
        loop {
            // After a failure nothing more is attempted.
            while (state.since.is_none() || self.failed.get().is_some()) && !state.stop {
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
                drop(state);
                // The owner sees a failure at its next operation.
                let _ = self.sync();
                state = self.lock();
            }
        }
    }

    fn check(&self) -> io::Result<()> {
        match self.failed.get() {
            Some((kind, message)) => Err(io::Error::new(
                *kind,
                format!("WAL synchronization failed: {message}"),
            )),
            None => Ok(()),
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
                syncs: 0,
                stop: false,
                #[cfg(test)]
                next_sync: None,
            }),
            failed: OnceLock::new(),
            wake: Condvar::new(),
            interval,
            turn: Mutex::new(()),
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

    /// The error of a failed synchronization, if one failed.
    pub(crate) fn check(&self) -> io::Result<()> {
        self.shared.check()
    }

    /// Record a foreground failure that fenced the writer, such as a failed
    /// level or directory synchronization: nothing more counts as durable,
    /// and no further synchronization is attempted.
    pub(crate) fn fail(&self, error: &io::Error) {
        // Under the state lock, so a synchronization finishing now either
        // published before this or sees it before publishing.
        let _state = self.shared.lock();
        let _ = self.shared.failed.set((error.kind(), error.to_string()));
    }

    /// Record that frames through `sequence` were written to the current
    /// file, or that a level and manifest published through it were
    /// synchronized only in order. Schedule a sync to cover these writes.
    pub(crate) fn wrote(&self, sequence: u64) {
        let mut state = self.shared.lock();
        state.writes += 1;
        state.written = sequence;
        if state.since.is_none() {
            state.since = Some(Instant::now());
            self.shared.wake.notify_one();
        }
        #[cfg(test)]
        {
            drop(state);
            race_tests::after_write();
        }
    }

    /// Follow a new WAL generation.
    pub(crate) fn rotate(&self, file: File) {
        self.shared.lock().file = Arc::new(file);
    }

    /// Make every write recorded so far durable now, after any background
    /// synchronization in progress, and return the sequence through which
    /// every commit is durable.
    pub(crate) fn sync(&self) -> io::Result<u64> {
        self.shared.sync()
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

#[cfg(test)]
#[path = "live_sync_race_tests.rs"]
mod race_tests;
