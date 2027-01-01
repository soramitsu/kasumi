//! A synchronous, single-owner Node-API binding for the live Kasumi engine.
#![cfg(unix)]

use kasumi_frozen_run::{
    Durability, LIVE_GROUP_MAX_BATCHES, LIVE_GROUP_MAX_BYTES, LiveDb, LiveOptions, MAX_KEY,
    MAX_SYNC_INTERVAL, MAX_VALUE, MAX_WAL_BATCH_BYTES, MAX_WAL_BATCH_OPS, ReadOnlyLiveDb,
    ReadOnlyOptions, Recovery, WalOp,
};
use napi::bindgen_prelude::{Array, BigInt, BufferSlice, FromNapiValue, JsObjectValue, Object};
use napi::{Env, Error, JsValue, Result, Status, Unknown, ValueType};
use napi_derive::napi;
use std::cell::{RefCell, RefMut};
use std::io;
use std::ops::Bound;
use std::rc::Rc;
use std::time::Duration;

/// A reused page buffer keeps at most this much capacity between calls.
const RETAINED_PAGE_BYTES: usize = 4 << 20;
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
const MAX_RANGE_ROWS: usize = 4096;
mod packed;
use packed::MAX_RANGE_BYTES;
mod fast;
mod replay;
use replay::ReplayGroup;

fn invalid(message: impl Into<String>) -> Error {
    Error::new(Status::InvalidArg, message.into())
}

fn storage(context: &str, error: io::Error) -> Error {
    Error::from_reason(format!("Kasumi {context}: {error}"))
}

// SharedArrayBuffer can be mutated by another JS worker during a synchronous call.
// Read the actual typed-array backing store, not the overridable JS "buffer" property.
fn validate_private_buffer(value: Unknown<'_>) -> Result<()> {
    if !value.is_buffer()? {
        return Err(invalid("Kasumi expects a Buffer"));
    }
    let raw = value.value();
    let mut backing = std::ptr::null_mut();
    let mut private = false;
    // All handles belong to this call's environment and both output pointers live until return.
    napi::check_status!(unsafe {
        napi::sys::napi_get_typedarray_info(
            raw.env,
            raw.value,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut backing,
            std::ptr::null_mut(),
        )
    })?;
    napi::check_status!(unsafe { napi::sys::napi_is_arraybuffer(raw.env, backing, &mut private) })?;
    if !private {
        return Err(invalid(
            "Kasumi requires a Buffer with private ArrayBuffer backing",
        ));
    }
    Ok(())
}

fn private_buffer(value: Unknown<'_>) -> Result<BufferSlice<'_>> {
    validate_private_buffer(value)?;
    BufferSlice::from_unknown(value)
}

fn key_within_limit(key: &[u8]) -> Result<()> {
    if key.len() > MAX_KEY {
        return Err(invalid("key exceeds the Kasumi byte limit"));
    }
    Ok(())
}

fn bound_from(key: Option<&[u8]>, inclusive: bool) -> Bound<&[u8]> {
    match key {
        Some(key) if inclusive => Bound::Included(key),
        Some(key) => Bound::Excluded(key),
        None => Bound::Unbounded,
    }
}

fn optional_key(options: &Object<'_>, field: &str) -> Result<Option<Vec<u8>>> {
    let Some(key) = options.get_named_property::<Option<Unknown<'_>>>(field)? else {
        return Ok(None);
    };
    let key = private_buffer(key)?;
    key_within_limit(&key)?;
    Ok(Some(key.to_vec()))
}

// One exact-sized allocation per mutation. The split is absent for a
// deletion and at the end of the bytes for a put of an empty value.
struct BatchInputs(Vec<(Vec<u8>, Option<usize>)>);

impl BatchInputs {
    fn decode(operations: Array<'_>, ops_left: &mut usize, bytes_left: &mut usize) -> Result<Self> {
        let count = operations.len() as usize;
        if count > *ops_left {
            return Err(invalid("too many operations in a Kasumi batch"));
        }
        *ops_left -= count;
        let mut owned = Vec::with_capacity(count);
        let mut key_buffer = [0u8; MAX_KEY];
        for i in 0..operations.len() {
            let item: Object<'_> = operations
                .get(i)?
                .ok_or_else(|| invalid("missing Kasumi batch operation"))?;
            let input = private_buffer(item.get_c_named_property(c"key")?)?;
            key_within_limit(&input)?;
            if input.len() > *bytes_left {
                return Err(invalid("Kasumi batch exceeds the byte limit"));
            }
            *bytes_left -= input.len();
            // A later JS property getter may detach or mutate earlier inputs.
            // Snapshot the key before even checking for a value on a proxy.
            let key = &mut key_buffer[..input.len()];
            key.copy_from_slice(&input);
            if item.has_c_named_property(c"value")? {
                let value = private_buffer(item.get_c_named_property(c"value")?)?;
                if value.len() > MAX_VALUE || value.len() > *bytes_left {
                    return Err(invalid("Kasumi value or batch exceeds the byte limit"));
                }
                *bytes_left -= value.len();
                let mut bytes = Vec::with_capacity(key.len() + value.len());
                bytes.extend_from_slice(key);
                bytes.extend_from_slice(&value);
                owned.push((bytes, Some(key.len())));
            } else {
                owned.push((key.to_vec(), None));
            }
        }
        Ok(Self(owned))
    }

    fn ops(&self) -> Vec<WalOp<'_>> {
        self.0
            .iter()
            .map(|(bytes, split)| match split {
                Some(at) => {
                    let (key, value) = bytes.split_at(*at);
                    WalOp::Put(key, value)
                }
                None => WalOp::Delete(bytes),
            })
            .collect()
    }
}

/// A range call's options, read before anything borrows the handle: reading
/// them can run JavaScript getters.
struct RangeRequest {
    limit: usize,
    start: Option<Vec<u8>>,
    end: Option<Vec<u8>>,
    start_exclusive: bool,
    end_inclusive: bool,
    reverse: bool,
}

impl RangeRequest {
    fn parse(options: &Object<'_>) -> Result<Self> {
        let limit: f64 = options.get_named_property("limit")?;
        if !limit.is_finite()
            || limit.trunc() != limit
            || !(0.0..=MAX_RANGE_ROWS as f64).contains(&limit)
        {
            return Err(invalid(format!(
                "limit must be an integer between 0 and {MAX_RANGE_ROWS}"
            )));
        }
        let start = optional_key(options, "start")?;
        let end = optional_key(options, "end")?;
        let start_exclusive: Option<bool> = options.get_named_property("startExclusive")?;
        let end_inclusive: Option<bool> = options.get_named_property("endInclusive")?;
        let reverse: Option<bool> = options.get_named_property("reverse")?;
        Ok(Self {
            limit: limit as usize,
            start,
            end,
            start_exclusive: start_exclusive.unwrap_or(false),
            end_inclusive: end_inclusive.unwrap_or(false),
            reverse: reverse.unwrap_or(false),
        })
    }
}

/// The reads both handle kinds serve, so that their argument validation,
/// limits, bounds and directions cannot drift apart.
trait Reader {
    fn value(&mut self, key: &[u8]) -> io::Result<Option<&[u8]>>;
    fn scan(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        reverse: bool,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize>;
}

macro_rules! reader {
    ($handle:ty) => {
        impl Reader for $handle {
            fn value(&mut self, key: &[u8]) -> io::Result<Option<&[u8]>> {
                self.get_ref(key)
            }
            fn scan(
                &mut self,
                lower: Bound<&[u8]>,
                upper: Bound<&[u8]>,
                limit: usize,
                reverse: bool,
                emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
            ) -> io::Result<usize> {
                if reverse {
                    self.visit_reverse(lower, upper, limit, emit)
                } else {
                    self.visit_forward(lower, upper, limit, emit)
                }
            }
        }
    };
}
reader!(LiveDb);
reader!(ReadOnlyLiveDb);

/// One open handle, or none after close. Calls are synchronous; a call that
/// re-enters the same handle from a JavaScript getter is refused as busy.
///
/// Every Buffer a read returns is a copy that V8 owns, so the garbage
/// collector frees it as soon as it is unreachable. A Buffer that wrapped
/// native memory would be freed only by a finalizer that Node runs after the
/// event loop turns, and a long synchronous scan would hold every page.
struct Slot<T> {
    db: RefCell<Option<T>>,
    /// Rows of the current range call, reused across calls.
    page: RefCell<Vec<u8>>,
}

impl<T> Slot<T> {
    fn new(db: T) -> Self {
        Self {
            db: RefCell::new(Some(db)),
            page: RefCell::new(Vec::new()),
        }
    }

    fn inner(&self) -> Result<RefMut<'_, T>> {
        let handle = self
            .db
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi database is busy"))?;
        RefMut::filter_map(handle, |slot| slot.as_mut())
            .map_err(|_| Error::from_reason("Kasumi database is closed"))
    }

    /// Take the handle for close and release its scan scratch. A reentrant
    /// close during page construction must leave both in place.
    fn take(&self) -> Result<Option<T>> {
        let mut page = self
            .page
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi database is busy"))?;
        let mut db = self
            .db
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi database is busy"))?;
        *page = Vec::new();
        Ok(db.take())
    }
}

impl<T: Reader> Slot<T> {
    fn read_value<'db>(db: &'db mut T, key: BufferSlice<'_>) -> Result<Option<&'db [u8]>> {
        key_within_limit(&key)?;
        db.value(&key).map_err(|e| storage("get", e))
    }

    fn get<'a>(&self, env: &Env, key: Unknown<'a>) -> Result<Option<BufferSlice<'a>>> {
        let mut db = self.inner()?;
        Self::read_value(&mut db, private_buffer(key)?)?
            .map(|bytes| BufferSlice::copy_from(env, bytes))
            .transpose()
    }

    fn get_into(&self, key: Unknown<'_>, destination: Unknown<'_>) -> Result<Option<u32>> {
        validate_private_buffer(destination)?;
        // Finish borrowing the key before touching the destination. JS may pass overlapping views.
        let mut db = self.inner()?;
        let Some(value) = Self::read_value(&mut db, private_buffer(key)?)? else {
            return Ok(None);
        };
        let mut destination = BufferSlice::from_unknown(destination)?;
        if value.len() <= destination.len() {
            destination[..value.len()].copy_from_slice(value);
        }
        Ok(Some(value.len() as u32))
    }

    fn visit_range(
        &self,
        request: &RangeRequest,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> Result<usize> {
        let lower = bound_from(request.start.as_deref(), !request.start_exclusive);
        let upper = bound_from(request.end.as_deref(), request.end_inclusive);
        self.inner()?
            .scan(lower, upper, request.limit, request.reverse, emit)
            .map_err(|e| storage("range", e))
    }

    /// Collect a range into the reused page buffer and hand it to `finish`,
    /// then release the buffer's excess capacity.
    fn with_page<R>(
        &self,
        request: &RangeRequest,
        mut append: impl FnMut(&mut Vec<u8>, &[u8], &[u8]) -> io::Result<()>,
        finish: impl FnOnce(&[u8]) -> Result<R>,
    ) -> Result<R> {
        let mut page = self
            .page
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi database is busy"))?;
        page.clear();
        let visited = self.visit_range(request, |key, value| append(&mut page, key, value));
        let result = visited.and_then(|_| finish(&page));
        page.clear();
        if page.capacity() > RETAINED_PAGE_BYTES {
            *page = Vec::new();
        }
        result
    }

    fn range<'a>(&self, env: &Env, request: &RangeRequest) -> Result<Array<'a>> {
        let mut bytes = 0;
        let append = |page: &mut Vec<u8>, key: &[u8], value: &[u8]| -> io::Result<()> {
            bytes += key.len() + value.len();
            if bytes > MAX_RANGE_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "range exceeds 64 MiB; reduce limit or narrow key bounds",
                ));
            }
            page.try_reserve(8 + key.len() + value.len())
                .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
            for field in [key, value] {
                page.extend_from_slice(&(field.len() as u32).to_be_bytes());
                page.extend_from_slice(field);
            }
            Ok(())
        };
        self.with_page(request, append, |page| {
            let mut rows = Vec::new();
            for (key, value) in packed::rows(page) {
                let mut row = Object::new(env)?;
                row.set_named_property("key", &BufferSlice::copy_from(env, key)?)?;
                row.set_named_property("value", &BufferSlice::copy_from(env, value)?)?;
                rows.push(row);
            }
            Array::from_vec(env, rows)
        })
    }

    fn range_packed<'a>(&self, env: &Env, request: &RangeRequest) -> Result<BufferSlice<'a>> {
        self.with_page(request, packed::append_row, |page| {
            BufferSlice::copy_from(env, page)
        })
    }
}

/// The writer options object: `durability` is "commit" (the default) or
/// "interval", `syncIntervalMs` sets the background sync interval (default 1000),
/// `recovery` is "strict" (the default) or "valid-prefix", and `cacheBytes`
/// is the point-read cache budget (default 0).
fn live_options(options: Option<Unknown<'_>>) -> Result<LiveOptions> {
    let Some(options) = options else {
        return Ok(LiveOptions::default());
    };
    if options.get_type()? != ValueType::Object {
        return Err(invalid("writer options must be an object"));
    }
    // The type was checked above.
    let options = unsafe { options.cast::<Object<'_>>() }?;
    let durability: Option<String> = options.get_named_property("durability")?;
    let interval: Option<f64> = options.get_named_property("syncIntervalMs")?;
    let durability = match (durability.as_deref(), interval) {
        (None | Some("commit"), None) => Durability::Commit,
        (Some("interval"), interval) => {
            let ms = interval.unwrap_or(1000.0);
            if !ms.is_finite()
                || ms.fract() != 0.0
                || !(1.0..=MAX_SYNC_INTERVAL.as_millis() as f64).contains(&ms)
            {
                return Err(invalid(
                    "syncIntervalMs must be an integer from 1 through 600000",
                ));
            }
            Durability::Interval(Duration::from_millis(ms as u64))
        }
        (None | Some("commit"), Some(_)) => {
            return Err(invalid("syncIntervalMs requires durability \"interval\""));
        }
        (Some(_), _) => {
            return Err(invalid("durability must be \"commit\" or \"interval\""));
        }
    };
    let recovery = match options
        .get_named_property::<Option<String>>("recovery")?
        .as_deref()
    {
        None | Some("strict") => Recovery::Strict,
        Some("valid-prefix") => Recovery::ValidPrefix,
        Some(_) => return Err(invalid("recovery must be \"strict\" or \"valid-prefix\"")),
    };
    Ok(LiveOptions {
        durability,
        recovery,
        cache_bytes: cache_bytes(&options)?,
    })
}

/// A `cacheBytes` option: absent is 0.
fn cache_bytes(options: &Object<'_>) -> Result<usize> {
    match options.get_named_property::<Option<f64>>("cacheBytes")? {
        None => Ok(0),
        Some(bytes)
            if bytes.is_finite()
                && bytes.fract() == 0.0
                && (0.0..=MAX_SAFE_INTEGER).contains(&bytes) =>
        {
            usize::try_from(bytes as u64)
                .map_err(|_| invalid("cacheBytes exceeds this platform's limit"))
        }
        Some(_) => Err(invalid(
            "cacheBytes must be a non-negative integer byte count",
        )),
    }
}

/// Synchronous operations can be run on the indexer's dedicated worker thread.
#[napi]
#[repr(C)]
pub struct LiveDatabase {
    /// [`fast::OWNER`]: first, so that a direct method can tell an instance
    /// this binary created from one another copy of the addon created.
    owner: usize,
    db: Rc<Slot<LiveDb>>,
}

impl LiveDatabase {
    fn inner(&self) -> Result<RefMut<'_, LiveDb>> {
        self.db.inner()
    }
}

#[napi]
impl LiveDatabase {
    /// `block_codec` is "lz4" (the default) or "zstd". It is persisted with
    /// the database, like the write buffer. `options` choose this handle's
    /// durability, as for `open`.
    #[napi(factory)]
    pub fn create(
        path: String,
        write_buffer_bytes: Option<f64>,
        block_codec: Option<String>,
        #[napi(
            ts_arg_type = "{ durability?: 'commit' | 'interval', syncIntervalMs?: number, recovery?: 'strict' | 'valid-prefix', cacheBytes?: number }"
        )]
        options: Option<Unknown<'_>>,
    ) -> Result<Self> {
        let options = live_options(options)?;
        let budget =
            write_buffer_bytes.unwrap_or(kasumi_frozen_run::LIVE_DEFAULT_BUFFER_BYTES as f64);
        if !budget.is_finite() || budget.fract() != 0.0 || budget < 0.0 {
            return Err(invalid("write buffer must be an integer byte count"));
        }
        let codec = match block_codec.as_deref() {
            None | Some("lz4") => kasumi_frozen_run::BlockCodec::Lz4,
            Some("zstd") => kasumi_frozen_run::BlockCodec::Zstd,
            Some(_) => return Err(invalid("block codec must be \"lz4\" or \"zstd\"")),
        };
        Ok(Self {
            owner: fast::owner(),
            db: Rc::new(Slot::new(
                LiveDb::create_with_options(path, budget as u64, codec, options)
                    .map_err(|e| storage("create", e))?,
            )),
        })
    }

    /// The codec this database was created with: "lz4" or "zstd".
    #[napi]
    pub fn block_codec(&self) -> Result<String> {
        Ok(match self.inner()?.block_codec() {
            kasumi_frozen_run::BlockCodec::Lz4 => "lz4",
            kasumi_frozen_run::BlockCodec::Zstd => "zstd",
        }
        .into())
    }

    /// With `{ durability: "interval", syncIntervalMs }`, a commit returns
    /// once its WAL frame is written. The worker syncs on the requested
    /// interval. An in-progress sync can delay the next one. A successful
    /// `sync()` makes all acknowledged commits durable.
    /// `{ recovery: "valid-prefix" }` keeps the longest valid prefix of a WAL
    /// that a power loss left damaged, which a default open refuses.
    /// `{ cacheBytes }` gives point reads a cache that can retain unchanged
    /// levels across flushes. A full merge clears it.
    #[napi(factory)]
    pub fn open(
        path: String,
        #[napi(
            ts_arg_type = "{ durability?: 'commit' | 'interval', syncIntervalMs?: number, recovery?: 'strict' | 'valid-prefix', cacheBytes?: number }"
        )]
        options: Option<Unknown<'_>>,
    ) -> Result<Self> {
        let options = live_options(options)?;
        Ok(Self {
            owner: fast::owner(),
            db: Rc::new(Slot::new(
                LiveDb::open_with(path, options).map_err(|e| storage("open", e))?,
            )),
        })
    }

    /// Make every acknowledged commit durable now and return the last
    /// sequence. A failure fences the handle until it is reopened.
    #[napi]
    pub fn sync(&self) -> Result<BigInt> {
        self.inner()?
            .sync()
            .map(BigInt::from)
            .map_err(|e| storage("sync", e))
    }

    /// Every commit through this sequence is durable against power loss.
    #[napi]
    pub fn durable_sequence(&self) -> Result<BigInt> {
        Ok(self.inner()?.durable_sequence().into())
    }

    /// Return the full 64-bit sequence without converting through a JavaScript number.
    #[napi]
    pub fn sequence(&self) -> Result<BigInt> {
        Ok(self.inner()?.sequence().into())
    }

    /// Submit one ordered batch. A present Buffer value is a put; omission is a delete.
    #[napi]
    pub fn commit(&self, operations: Array<'_>) -> Result<BigInt> {
        let mut ops_left = MAX_WAL_BATCH_OPS;
        let mut bytes_left = MAX_WAL_BATCH_BYTES;
        let owned = BatchInputs::decode(operations, &mut ops_left, &mut bytes_left)?;
        self.inner()?
            .commit(&owned.ops())
            .map(BigInt::from)
            .map_err(|e| storage("commit", e))
    }

    /// Stage dependent blocks in a private view. Only commit acknowledges them.
    #[napi]
    pub fn begin_replay(&self) -> Result<ReplayGroup> {
        ReplayGroup::begin(&self.db)
    }

    /// Group already available independent batches behind one WAL synchronization.
    #[napi]
    pub fn commit_group(&self, batches: Array<'_>) -> Result<Vec<BigInt>> {
        let count = batches.len() as usize;
        if count > LIVE_GROUP_MAX_BATCHES {
            return Err(invalid("too many batches in live group"));
        }
        let mut ops_left = MAX_WAL_BATCH_OPS;
        let mut bytes_left = if count > 1 {
            LIVE_GROUP_MAX_BYTES as usize
        } else {
            MAX_WAL_BATCH_BYTES
        };
        let mut owned = Vec::with_capacity(count);
        for i in 0..batches.len() {
            let batch = batches
                .get(i)?
                .ok_or_else(|| invalid("missing Kasumi group batch"))?;
            owned.push(BatchInputs::decode(batch, &mut ops_left, &mut bytes_left)?);
        }
        let ops: Vec<_> = owned.iter().map(BatchInputs::ops).collect();
        let slices: Vec<_> = ops.iter().map(Vec::as_slice).collect();
        self.inner()?
            .commit_group(&slices)
            .map(|sequences| sequences.into_iter().map(BigInt::from).collect())
            .map_err(|e| storage("commitGroup", e))
    }

    #[napi]
    pub fn get<'a>(
        &self,
        env: Env,
        #[napi(ts_arg_type = "Buffer")] key: Unknown<'a>,
    ) -> Result<Option<BufferSlice<'a>>> {
        self.db.get(&env, key)
    }

    /// Copy a present value into caller-owned storage when it fits.
    /// Return its complete byte length, or null for a missing key. A short destination is unchanged.
    #[napi]
    pub fn get_into(
        &self,
        #[napi(ts_arg_type = "Buffer")] key: Unknown<'_>,
        #[napi(ts_arg_type = "Buffer")] destination: Unknown<'_>,
    ) -> Result<Option<u32>> {
        self.db.get_into(key, destination)
    }

    /// Bounds always describe ascending key space, including during reverse scans.
    #[napi(ts_return_type = "Array<{ key: Buffer; value: Buffer }>")]
    pub fn range<'a>(&self, env: Env, options: Object<'_>) -> Result<Array<'a>> {
        self.db.range(&env, &RangeRequest::parse(&options)?)
    }

    /// Return a bounded page of length-prefixed binary keys and values in one Buffer.
    /// Each field starts with its four-byte unsigned big-endian length.
    #[napi]
    pub fn range_packed<'a>(&self, env: Env, options: Object<'a>) -> Result<BufferSlice<'a>> {
        self.db.range_packed(&env, &RangeRequest::parse(&options)?)
    }

    /// Prepare immutable automatic carries off the JavaScript thread.
    #[napi]
    pub fn enable_background_merges(&self) -> Result<()> {
        self.inner()?
            .enable_background_merges()
            .map_err(|e| storage("enable background merges", e))
    }

    #[napi]
    pub fn checkpoint(&self) -> Result<()> {
        self.inner()?
            .checkpoint()
            .map_err(|e| storage("checkpoint", e))
    }

    /// Make every acknowledged commit durable, then drop the exclusive
    /// directory lock. The handle closes even when that fails, or when an
    /// earlier failure fenced it, and the error is returned. Repeated closes
    /// are harmless.
    #[napi]
    pub fn close(&self) -> Result<()> {
        if let Some(mut db) = self.db.take()? {
            db.sync().map_err(|e| storage("close", e))?;
        }
        Ok(())
    }
}

/// The commit sequences a read-only handle's directory can be opened as of.
#[napi(object, object_from_js = false, js_name = "SequenceBounds")]
pub struct JsSequenceBounds {
    /// The sequence the immutable levels hold: the lowest readable.
    pub checkpoint: BigInt,
    /// The last complete WAL frame: the highest readable.
    pub last: BigInt,
}

fn read_only_options(options: Option<Unknown<'_>>) -> Result<ReadOnlyOptions> {
    // `undefined` and `null` arrive as None and select the defaults.
    let Some(options) = options else {
        return Ok(ReadOnlyOptions::default());
    };
    if options.get_type()? != ValueType::Object {
        return Err(invalid("read-only options must be an object"));
    }
    // The type was checked above.
    let options = unsafe { options.cast::<Object<'_>>() }?;
    let through_sequence =
        match options.get_named_property::<Option<Unknown<'_>>>("throughSequence")? {
            None => None,
            Some(value) => {
                if value.get_type()? != ValueType::BigInt {
                    return Err(invalid("throughSequence must be a bigint"));
                }
                // The type was checked above.
                let (negative, sequence, lossless) = unsafe { value.cast::<BigInt>() }?.get_u64();
                if negative || !lossless {
                    return Err(invalid(
                        "throughSequence must be a bigint from 0 through 2^64 - 1",
                    ));
                }
                Some(sequence)
            }
        };
    let allow_incomplete_tail: Option<bool> = options.get_named_property("allowIncompleteTail")?;
    Ok(ReadOnlyOptions {
        through_sequence,
        allow_incomplete_tail: allow_incomplete_tail.unwrap_or(false),
        cache_bytes: cache_bytes(&options)?,
    })
}

/// A view of a stopped database, or of a copy of a running one, that never
/// writes. It shares the directory lock with other readers and excludes a
/// writer. Reads behave exactly as `LiveDatabase` reads do.
#[napi]
#[repr(C)]
pub struct ReadOnlyLiveDatabase {
    /// As for [`LiveDatabase`].
    owner: usize,
    db: Slot<ReadOnlyLiveDb>,
}

#[napi]
impl ReadOnlyLiveDatabase {
    /// `throughSequence` (bigint) exposes the state after that commit;
    /// `allowIncompleteTail` accepts a WAL that ends inside a frame and reads
    /// the complete frames before it; `cacheBytes` keeps that many bytes of
    /// decoded blocks for repeated reads.
    #[napi(factory)]
    pub fn open(
        path: String,
        #[napi(
            ts_arg_type = "{ throughSequence?: bigint, allowIncompleteTail?: boolean, cacheBytes?: number }"
        )]
        options: Option<Unknown<'_>>,
    ) -> Result<Self> {
        let options = read_only_options(options)?;
        Ok(Self {
            owner: fast::owner(),
            db: Slot::new(
                ReadOnlyLiveDb::open_with(path, options).map_err(|e| storage("open", e))?,
            ),
        })
    }

    /// The sequence this view holds, as a JavaScript `bigint`.
    #[napi]
    pub fn sequence(&self) -> Result<BigInt> {
        Ok(self.db.inner()?.sequence().into())
    }

    /// The sequences this directory can be opened as of.
    #[napi]
    pub fn sequence_bounds(&self) -> Result<JsSequenceBounds> {
        let bounds = self.db.inner()?.sequence_bounds();
        Ok(JsSequenceBounds {
            checkpoint: bounds.checkpoint.into(),
            last: bounds.last.into(),
        })
    }

    #[napi]
    pub fn get<'a>(
        &self,
        env: Env,
        #[napi(ts_arg_type = "Buffer")] key: Unknown<'a>,
    ) -> Result<Option<BufferSlice<'a>>> {
        self.db.get(&env, key)
    }

    /// Copy a present value into caller-owned storage when it fits.
    /// Return its complete byte length, or null for a missing key. A short destination is unchanged.
    #[napi]
    pub fn get_into(
        &self,
        #[napi(ts_arg_type = "Buffer")] key: Unknown<'_>,
        #[napi(ts_arg_type = "Buffer")] destination: Unknown<'_>,
    ) -> Result<Option<u32>> {
        self.db.get_into(key, destination)
    }

    /// Bounds always describe ascending key space, including during reverse scans.
    #[napi(ts_return_type = "Array<{ key: Buffer; value: Buffer }>")]
    pub fn range<'a>(&self, env: Env, options: Object<'_>) -> Result<Array<'a>> {
        self.db.range(&env, &RangeRequest::parse(&options)?)
    }

    /// Return a bounded page of length-prefixed binary keys and values in one Buffer.
    #[napi]
    pub fn range_packed<'a>(&self, env: Env, options: Object<'a>) -> Result<BufferSlice<'a>> {
        self.db.range_packed(&env, &RangeRequest::parse(&options)?)
    }

    /// Drop the shared directory lock. Repeated closes are harmless.
    #[napi]
    pub fn close(&self) -> Result<()> {
        self.db.take().map(drop)
    }
}
