//! Prepare one carry of immutable levels concurrently. Only the foreground
//! writer publishes it, together with a normal flush and a new bound WAL.
use super::{BULK_TIER, Delta, Entry, Level, LiveDb, Reach, invalid, live_levels, sync_to};
use std::{fs::File, io, thread};

// Two tiers absorb three intervening flushes while the worker builds the
// upper run. The fourth flush may need to wait; there is never a backlog.
pub(super) const CARRY: usize = 2;

struct Output {
    entry: Entry,
    file: File,
}

pub(super) struct Pending {
    inputs: Vec<Entry>,
    output: String,
    worker: Option<thread::JoinHandle<io::Result<Output>>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        // Keep the directory lock until the worker stops. Opening reclaims
        // any unpublished run, including one left by a process crash.
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Pending {
    fn finish(mut self) -> io::Result<Output> {
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("live merge worker panicked"))?
    }
}

impl LiveDb {
    /// Prepare large automatic carries on a single background thread. This
    /// handle still synchronizes every WAL commit before acknowledgement.
    /// The setting is per handle and does not change the stored format.
    pub fn enable_background_merges(&mut self) -> io::Result<()> {
        self.check()?;
        if self.syncer.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "background merges require per-commit durability",
            ));
        }
        self.prepare_merge()?;
        self.background_merges = true;
        Ok(())
    }

    pub(super) fn prepare_merge(&mut self) -> io::Result<()> {
        if self.merge.is_some() {
            return Ok(());
        }
        let inputs: Vec<_> = self
            .head
            .entries
            .iter()
            .skip_while(|e| usize::from(e.tier) < CARRY)
            .zip(CARRY..)
            .take_while(|(e, tier)| usize::from(e.tier) == *tier)
            .map(|(e, _)| e.clone())
            .collect();
        let target = CARRY + inputs.len();
        if inputs.len() < 2 || target >= usize::from(BULK_TIER) {
            return Ok(());
        }
        let mut entry = Entry {
            tier: target as u8,
            sequence: inputs[0].sequence,
            root: [0; 32],
        };
        let output = entry.name(&self.head.id);
        let codec = self.head.codec;
        let sources = inputs
            .iter()
            .map(|e| {
                self.files
                    .read(&e.name(&self.head.id))
                    .map(|file| (file, e.root))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let mut file = self.files.fresh(&output)?;
        let worker = thread::Builder::new()
            .name("kasumi-carry".to_owned())
            .spawn(move || {
                let mut levels = sources
                    .into_iter()
                    .map(|(f, root)| Level::open(f, root, false))
                    .collect::<io::Result<Vec<_>>>()?;
                // A deeper untouched level may still hold a deleted value.
                entry.root = live_levels::write_level(
                    &mut file,
                    &Delta::new(),
                    &mut levels,
                    false,
                    codec,
                    &mut live_levels::WriterFilter::default(),
                )?;
                sync_to(&file, Reach::Durable)?;
                Ok(Output { entry, file })
            });
        match worker {
            Ok(worker) => {
                self.merge = Some(Pending {
                    inputs,
                    output,
                    worker: Some(worker),
                });
                Ok(())
            }
            Err(e) => {
                self.files.remove(&output)?;
                Err(e)
            }
        }
    }

    pub(super) fn discard_merge(&mut self) -> io::Result<()> {
        if let Some(pending) = self.merge.take() {
            let name = pending.output.clone();
            drop(pending.finish()?);
            self.files.remove(&name)?;
        }
        Ok(())
    }

    /// Called only with the writer fenced and every lower tier occupied.
    /// Replace the inputs in memory. The next publication keeps the new run
    /// and retires its inputs *after* the manifest is durable. The unchanged
    /// first entry still identifies the original WAL until that publication.
    pub(super) fn install_merge(&mut self) -> io::Result<Vec<String>> {
        let Some(pending) = self.merge.take() else {
            return Ok(Vec::new());
        };
        let end = CARRY + pending.inputs.len();
        if self.head.entries.get(CARRY..end) != Some(pending.inputs.as_slice())
            || self
                .head
                .entries
                .get(end)
                .is_some_and(|e| usize::from(e.tier) <= end)
        {
            return Err(invalid("live merge inputs changed"));
        }
        let Output { file, entry } = pending.finish()?;
        let bytes = file.metadata()?.len();
        let mut level = Level::open(file, entry.root, false)?;
        if self.head.entries[end..].iter().all(|e| e.tier == BULK_TIER) {
            level.retain_deep_indexes();
        }
        let retired = self
            .head
            .entries
            .splice(CARRY..end, [entry])
            .map(|e| e.name(&self.head.id))
            .collect();
        self.levels.splice(CARRY..end, [level]);
        // The following publication retires the levels above this run, so
        // only the older levels are worth keeping warm.
        self.cache.replace_prefix(end, self.levels.len());
        self.file_syncs = self.file_syncs.saturating_add(1);
        self.level_bytes_written = self.level_bytes_written.saturating_add(bytes);
        self.largest_flush_bytes = self.largest_flush_bytes.max(bytes);
        Ok(retired)
    }
}
