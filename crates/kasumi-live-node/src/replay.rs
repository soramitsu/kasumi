//! A staged group shares the parent handle, never its uncommitted view.
//! No database borrow survives a JavaScript call between stages.
use super::*;
use kasumi_frozen_run::ReplayGroup as Staged;

struct Session {
    writer: Rc<Slot<LiveDb>>,
    staged: Staged,
}

struct View<'a> {
    writer: &'a mut LiveDb,
    staged: &'a Staged,
}

impl Reader for View<'_> {
    fn value(&mut self, key: &[u8]) -> io::Result<Option<&[u8]>> {
        self.staged.get_ref(self.writer, key)
    }

    fn scan(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        reverse: bool,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        self.staged
            .visit(self.writer, lower, upper, limit, reverse, emit)
    }
}

/// Private read-your-writes view, ending at commit or abort.
#[napi]
pub struct ReplayGroup {
    session: RefCell<Option<Session>>,
}

impl ReplayGroup {
    pub(super) fn begin(writer: &Rc<Slot<LiveDb>>) -> Result<Self> {
        let staged = writer
            .inner()?
            .begin_replay()
            .map_err(|e| storage("beginReplay", e))?;
        Ok(Self {
            session: RefCell::new(Some(Session {
                writer: writer.clone(),
                staged,
            })),
        })
    }

    fn borrow(&self) -> Result<RefMut<'_, Option<Session>>> {
        self.session
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi replay group is busy"))
    }

    fn with_batch<T>(
        &self,
        operations: Array<'_>,
        mut ops_left: usize,
        mut bytes_left: usize,
        action: impl FnOnce(&mut Staged, &LiveDb, &[WalOp<'_>]) -> io::Result<T>,
    ) -> Result<T> {
        // A mutation getter must not be able to commit a partial group.
        let mut guard = self.borrow()?;
        let session = guard.as_mut().ok_or_else(closed)?;
        let owned = BatchInputs::decode(operations, &mut ops_left, &mut bytes_left)?;
        let writer = session.writer.inner()?;
        action(&mut session.staged, &writer, &owned.ops()).map_err(|e| storage("stage", e))
    }

    // Use exactly the same validation, buffer copies and page limits as
    // normal reads. The temporary slot borrows the writer for this call.
    fn read<R>(&self, action: impl FnOnce(&Slot<View<'_>>) -> Result<R>) -> Result<R> {
        let guard = self.borrow()?;
        let session = guard.as_ref().ok_or_else(closed)?;
        let mut writer = session.writer.inner()?;
        let slot = Slot::new(View {
            writer: &mut writer,
            staged: &session.staged,
        });
        action(&slot)
    }
}

fn closed() -> Error {
    Error::from_reason("Kasumi replay group is closed")
}

#[napi]
impl ReplayGroup {
    /// Snapshot one ordered block, without writing or acknowledging it.
    #[napi]
    pub fn stage(&self, operations: Array<'_>) -> Result<()> {
        let limit = LIVE_GROUP_MAX_BYTES as usize;
        self.with_batch(operations, limit / 256, limit, Staged::stage)
    }

    /// Return false if this valid batch does not fit. Invalid batches still throw.
    #[napi]
    pub fn try_stage(&self, operations: Array<'_>) -> Result<bool> {
        self.with_batch(
            operations,
            MAX_WAL_BATCH_OPS,
            MAX_WAL_BATCH_BYTES,
            Staged::try_stage,
        )
    }

    #[napi]
    pub fn get<'a>(
        &self,
        env: Env,
        #[napi(ts_arg_type = "Buffer")] key: Unknown<'a>,
    ) -> Result<Option<BufferSlice<'a>>> {
        self.read(|slot| slot.get(&env, key))
    }

    #[napi]
    pub fn get_into(
        &self,
        #[napi(ts_arg_type = "Buffer")] key: Unknown<'_>,
        #[napi(ts_arg_type = "Buffer")] destination: Unknown<'_>,
    ) -> Result<Option<u32>> {
        self.read(|slot| slot.get_into(key, destination))
    }

    #[napi(ts_return_type = "Array<{ key: Buffer; value: Buffer }>")]
    pub fn range<'a>(&self, env: Env, options: Object<'_>) -> Result<Array<'a>> {
        self.read(|slot| slot.range(&env, &RangeRequest::parse(&options)?))
    }

    #[napi]
    pub fn range_packed<'a>(&self, env: Env, options: Object<'_>) -> Result<BufferSlice<'a>> {
        self.read(|slot| slot.range_packed(&env, &RangeRequest::parse(&options)?))
    }

    /// Consume the group even if the outcome of a write is uncertain.
    #[napi]
    pub fn commit(&self) -> Result<Vec<BigInt>> {
        let session = self.borrow()?.take().ok_or_else(closed)?;
        let mut writer = session.writer.inner()?;
        session
            .staged
            .commit(&mut writer)
            .map(|seq| seq.into_iter().map(BigInt::from).collect())
            .map_err(|e| storage("replay commit", e))
    }

    #[napi]
    pub fn abort(&self) -> Result<()> {
        self.borrow()?.take();
        Ok(())
    }
}
