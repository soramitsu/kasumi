//! Keep authenticated manifest pages and encrypted chunk digests if the image
//! cannot fit. A blocking reader requests one object from the original async
//! verifier at a time. No detached task or borrowed authority escapes the call.
use super::*;
use anyhow::{Context, ensure};
use kasumi_store::{EncryptedSpool, SnapshotImage, SnapshotReplay};
use std::cell::Cell;
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

// Only scope the future that dispatches a synchronous image reader. The
// provider itself must keep using the ordinary pool for filesystem I/O.
#[derive(Clone)]
pub(super) struct Driver {
    cancellation: Option<kasumi_query::QueryCancellation>,
}

tokio::task_local! {
    pub(super) static DRIVER: Driver;
}

#[derive(Debug)]
struct DriverStopped;
impl std::fmt::Display for DriverStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("backup replay driver stopped")
    }
}
impl std::error::Error for DriverStopped {}

impl Driver {
    pub(super) fn stopped(&self, error: &impl WorkerFailure) -> bool {
        error.original().is_some_and(|e| e.is::<DriverStopped>())
            || (self.cancellation.as_ref().is_some_and(|c| c.is_cancelled())
                && error.matches_stop(&crate::service::cancelled_error()))
    }
}

/// Recover only a failure carried by this read. A concurrent unrelated
/// storage failure or a typed scratch owner must remain untouched.
pub(super) fn recover<E: WorkerFailure>(error: E) -> E {
    let original = error
        .original()
        .and_then(crate::state::snapshot_encoding_failure::replay_failure);
    original.map_or(error, E::from)
}

thread_local! {
    static IN_WORKER: Cell<bool> = const { Cell::new(false) };
}

/// Never wait on the async executor that must supply the requested chunk.
pub(super) fn worker<T>(body: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            IN_WORKER.set(self.0);
        }
    }
    let _reset = Reset(IN_WORKER.replace(true));
    body()
}

// Drop the previous plaintext before fetching. Allow two bounded
// wire buffers for the provider, one plaintext (including its digest
// prefix), eight page extents for page decoding and scratch buffers,
// and the independent reader stack. EncryptedBackup separately admits
// the parsed ciphertext, catalog and associated data on this node.
pub(crate) const REPLAY_BYTES: usize = 2 * (CHUNK_BYTES + OBJECT_OVERHEAD)
    + CHUNK_BYTES
    + 4096
    + 8 * PAGE_BYTES
    + kasumi_serving::INDEPENDENT_WORKER_STACK_BYTES;

type Plaintext = Zeroizing<Vec<u8>>;
struct Request {
    chunk: BackupChunk,
    revision: u64,
    reply: oneshot::Sender<anyhow::Result<Plaintext>>,
}

impl Request {
    async fn fetch(&self, reader: &impl BackupReader) -> anyhow::Result<Plaintext> {
        reader.check_access().await?;
        let chunk = &self.chunk;
        let contents = reader
            .object(
                chunk.object_id,
                chunk.plaintext_bytes,
                Some(&chunk.ciphertext_sha256),
                false,
            )
            .await?;
        ensure!(
            contents.revision == self.revision && contents.snapshot.len() == chunk.plaintext_bytes,
            "replayed backup chunk differs"
        );
        reader.check_access().await?;
        // SnapshotReplay compares the plaintext with its authenticated
        // first-pass digest on the dedicated reader before exposing bytes.
        Ok(contents.snapshot)
    }
}

#[derive(Default)]
pub(crate) struct Replay(Option<mpsc::Receiver<Request>>);

impl Replay {
    pub(crate) async fn drive<T>(
        &mut self,
        reader: &impl BackupReader,
        deadline: VerificationDeadline,
        job: impl Future<Output = T>,
    ) -> T {
        let Some(requests) = &mut self.0 else {
            return job.await;
        };
        let job = DRIVER.scope(
            Driver {
                cancellation: reader.cancellation(),
            },
            job,
        );
        tokio::pin!(job);
        loop {
            tokio::select! {
                biased;
                result = &mut job => return result,
                request = requests.recv() => {
                    let Some(request) = request else {
                        return job.await;
                    };
                    let result = deadline.run(request.fetch(reader)).await.and_then(|r| r);
                    let _ = request.reply.send(result);
                }
            }
        }
    }
}

pub(super) enum Resident {
    File(Box<EncryptedSpool>),
    Replay(Box<Remote>),
}

pub(super) struct Remote {
    digests: SnapshotReplay,
    sender: mpsc::Sender<Request>,
    // Covers one cached chunk, another bounded object/decryption and the
    // encrypted page and digest readers in addition to semantic workspace.
    credit: Reservation,
    token: Option<kasumi_query::QueryCancellation>,
    registration: Option<Arc<VerificationWork>>,
    deadline: VerificationDeadline,
    page_count: u64,
    revision: u64,
}

impl Resident {
    pub(super) fn prepare(
        reader: &impl BackupReader,
        admission: &Arc<NodeAdmission>,
        manifest: &FullBackupManifest,
        deadline: VerificationDeadline,
    ) -> anyhow::Result<(Self, Replay)> {
        let disk = reader.scratch_disk();
        let length = manifest.resident_bytes;
        // A detached restore may overlap the input, a relocated or genesis
        // image and both document tables. Avoid consuming all the scratch
        // space on a single copy when the streaming path can fit instead.
        if EncryptedSpool::fits_copies(disk, length, 4)? {
            let mut spool = EncryptedSpool::new(disk, length)?;
            spool.reserve(length)?;
            return Ok((Self::File(Box::new(spool)), Replay::default()));
        }
        let token = reader.cancellation();
        let credit = admission.reserve_waiting(REPLAY_BYTES as u64, token.clone())?;
        let digests = SnapshotReplay::new(disk, length, CHUNK_BYTES)?;
        let (sender, rx) = mpsc::channel(1);
        Ok((
            Self::Replay(Box::new(Remote {
                digests,
                sender,
                credit,
                token,
                registration: reader.work_registration(),
                deadline,
                page_count: manifest.page_count,
                revision: manifest.revision,
            })),
            Replay(Some(rx)),
        ))
    }

    pub(super) fn push(
        &mut self,
        bytes: &[u8],
        mut inspect: impl FnMut(&[u8]) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        for block in bytes.chunks(64 << 10) {
            inspect(block)?;
            if let Self::File(spool) = self {
                spool.write_all(block)?;
            }
        }
        if let Self::Replay(remote) = self {
            remote.digests.push(bytes)?;
        }
        Ok(())
    }

    pub(super) fn freeze(self, mut pages: EncryptedSpool) -> anyhow::Result<SnapshotImage> {
        let remote = match self {
            Self::File(spool) => return SnapshotImage::freeze(*spool),
            Self::Replay(remote) => *remote,
        };
        let Remote {
            digests,
            sender,
            credit,
            token,
            registration,
            deadline,
            page_count,
            revision,
        } = remote;
        digests.finish(
            move |ordinal| {
                ensure!(
                    IN_WORKER.get(),
                    "backup replay outside a verification worker"
                );
                let index = ordinal / PAGE_CHUNKS as u64;
                let slot = (ordinal % PAGE_CHUNKS as u64) as usize;
                let offset = page_count
                    .checked_sub(index + 1)
                    .context("backup replay page out of range")?;
                let page = read_page(&mut pages, offset)?;
                ensure!(page.index == index, "replayed backup page order differs");
                let chunk = page
                    .chunks
                    .get(slot)
                    .context("replayed backup chunk missing")?
                    .clone();
                let (reply, received) = oneshot::channel();
                sender
                    .try_send(Request {
                        chunk,
                        revision,
                        reply,
                    })
                    .map_err(|error| match error {
                        mpsc::error::TrySendError::Closed(_) => anyhow::Error::new(DriverStopped),
                        mpsc::error::TrySendError::Full(_) => {
                            anyhow::anyhow!("concurrent backup replay requests")
                        }
                    })?;
                received.blocking_recv().map_err(|_| DriverStopped)?
            },
            move || {
                let _retained = &credit;
                deadline.check()?;
                if let Some(token) = &token {
                    token.check()?;
                }
                if let Some(work) = &registration {
                    work.check()?;
                }
                Ok(())
            },
        )
    }
}

pub(super) fn read_page(pages: &mut EncryptedSpool, offset: u64) -> anyhow::Result<BackupPage> {
    let stride = (PAGE_BYTES + 8) as u64;
    pages.seek(SeekFrom::Start(
        offset
            .checked_mul(stride)
            .context("backup page position overflow")?,
    ))?;
    let mut length = [0; 8];
    pages.read_exact(&mut length)?;
    let size = usize::try_from(u64::from_be_bytes(length))?;
    ensure!(size <= PAGE_BYTES, "staged backup page corrupt");
    let mut bytes = Zeroizing::new(vec![0; size]);
    pages.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Only the replay cursor needs async I/O. The original in-memory and local
/// cursors retain their synchronous fast path.
pub(super) enum Archives<'a> {
    Local(Box<dyn Iterator<Item = anyhow::Result<crate::snapshot_codec::Record>> + Send + 'a>),
    Remote(Option<crate::snapshot_index::RecordCursor>),
}

impl<'a> Archives<'a> {
    pub(super) fn new(state: &'a VerifiedState) -> anyhow::Result<Self> {
        if let VerifiedState::Indexed(indexed) = state
            && indexed.image().is_replay()
        {
            return Ok(Self::Remote(Some(indexed.index().cursor(11, None)?)));
        }
        Ok(Self::Local(state.records(11, None)?))
    }

    pub(super) async fn next(
        &mut self,
        deadline: VerificationDeadline,
        reservation: &Arc<Reservation>,
        registration: &Option<Arc<VerificationWork>>,
    ) -> anyhow::Result<Option<crate::snapshot_codec::Record>> {
        match self {
            Self::Local(iter) => iter.next().transpose(),
            Self::Remote(slot) => {
                let mut cursor = slot.take().context("backup replay cursor lost")?;
                let (cursor, record) = deadline
                    .blocking(
                        reservation.clone(),
                        registration.clone(),
                        move || -> anyhow::Result<_> {
                            let record = cursor.next().transpose()?;
                            Ok((cursor, record))
                        },
                    )
                    .await?;
                *slot = Some(cursor);
                Ok(record)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genesis_range_keeps_driver_stop_separate_from_provider_failure() {
        let scratch = crate::codec_fixture::ScratchScope::new(
            kasumi_store::test_utils::TestDiskMemory::new(64 << 20, 256),
        )
        .unwrap();
        let disk = &scratch.disk;
        let driver = Driver { cancellation: None };
        for stop in [true, false] {
            let mut replay = SnapshotReplay::new(disk, 2, 1).unwrap();
            replay.push(b"a").unwrap();
            replay.push(b"b").unwrap();
            let image = replay
                .finish(
                    move |index| {
                        if index == 0 {
                            return Ok(Zeroizing::new(vec![b'a']));
                        }
                        if stop {
                            Err(DriverStopped.into())
                        } else {
                            Err(Error::new(ErrorCode::Sealed, "replay authority expired").into())
                        }
                    },
                    || Ok(()),
                )
                .unwrap();
            let mut writer = kasumi_store::SnapshotAssembly::new(disk, 2).unwrap();
            let failure = writer
                .append_range(&image, 0, 2, &mut |_| Ok(()))
                .context("transferring verified genesis documents")
                .unwrap_err();
            let failure = crate::state::snapshot_encoding_failure::genesis_error(failure)
                .into_scratch_failure();
            assert_eq!(driver.stopped(&failure), stop);
            if !stop {
                assert!(
                    failure
                        .matches_stop(&Error::new(ErrorCode::Sealed, "replay authority expired"))
                );
            }
            assert!(writer.finish().is_err());
            assert!(image.close().is_err());
        }
        assert_eq!(disk.snapshot().live_files, 0);
    }
}
