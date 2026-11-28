//! A synchronous, single-owner Node-API binding for the live Kasumi engine.
#![cfg(unix)]

use kasumi_frozen_run::{
    LIVE_GROUP_MAX_BATCHES, LIVE_GROUP_MAX_BYTES, LiveDb, MAX_KEY, MAX_VALUE, MAX_WAL_BATCH_BYTES,
    MAX_WAL_BATCH_OPS, ReadOnlyLiveDb, ReadOnlyOptions, WalOp,
};
use napi::bindgen_prelude::{
    Array, BigInt, Buffer, BufferSlice, FromNapiValue, JsObjectValue, Object,
};
use napi::{Env, Error, JsValue, Result, Status, Unknown, ValueType};
use napi_derive::napi;
use std::cell::{RefCell, RefMut};
use std::io;
use std::ops::Bound;

const SMALL_READ_BYTES: usize = 4096;
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
const MAX_RANGE_ROWS: usize = 4096;
mod packed;
use packed::MAX_RANGE_BYTES;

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

#[napi(object, object_from_js = false)]
pub struct RangeRow {
    pub key: Buffer,
    pub value: Buffer,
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

struct BatchInputs(Vec<(Vec<u8>, Option<Vec<u8>>)>);

impl BatchInputs {
    fn decode(operations: Array<'_>, ops_left: &mut usize, bytes_left: &mut usize) -> Result<Self> {
        let count = operations.len() as usize;
        if count > *ops_left {
            return Err(invalid("too many operations in a Kasumi batch"));
        }
        *ops_left -= count;
        let mut owned = Vec::with_capacity(count);
        for i in 0..operations.len() {
            let item: Object<'_> = operations
                .get(i)?
                .ok_or_else(|| invalid("missing Kasumi batch operation"))?;
            let key = private_buffer(item.get_named_property("key")?)?;
            key_within_limit(&key)?;
            if key.len() > *bytes_left {
                return Err(invalid("Kasumi batch exceeds the byte limit"));
            }
            *bytes_left -= key.len();
            // A later JS property getter may detach or mutate earlier inputs.
            // Snapshot each slice before reading another user-controlled property.
            let key = key.to_vec();
            let value = if item.has_named_property("value")? {
                let value = private_buffer(item.get_named_property("value")?)?;
                if value.len() > MAX_VALUE || value.len() > *bytes_left {
                    return Err(invalid("Kasumi value or batch exceeds the byte limit"));
                }
                *bytes_left -= value.len();
                Some(value.to_vec())
            } else {
                None
            };
            owned.push((key, value));
        }
        Ok(Self(owned))
    }

    fn ops(&self) -> Vec<WalOp<'_>> {
        self.0
            .iter()
            .map(|(key, value)| match value {
                Some(value) => WalOp::Put(key, value),
                None => WalOp::Delete(key),
            })
            .collect()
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
struct Slot<T>(RefCell<Option<T>>);

impl<T> Slot<T> {
    fn new(db: T) -> Self {
        Self(RefCell::new(Some(db)))
    }

    fn inner(&self) -> Result<RefMut<'_, T>> {
        let handle = self
            .0
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi database is busy"))?;
        RefMut::filter_map(handle, |slot| slot.as_mut())
            .map_err(|_| Error::from_reason("Kasumi database is closed"))
    }

    /// Drop the handle and its directory lock. Repeated closes are harmless.
    fn close(&self) -> Result<()> {
        self.0
            .try_borrow_mut()
            .map_err(|_| Error::from_reason("Kasumi database is busy"))?
            .take();
        Ok(())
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
            .map(|bytes| {
                if bytes.len() <= SMALL_READ_BYTES {
                    BufferSlice::copy_from(env, bytes)
                } else {
                    BufferSlice::from_data(env, bytes.to_vec())
                }
            })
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
        options: &Object<'_>,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> Result<usize> {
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
        let lower = bound_from(start.as_deref(), !start_exclusive.unwrap_or(false));
        let upper = bound_from(end.as_deref(), end_inclusive.unwrap_or(false));
        // Read every option, which may run JavaScript getters, before borrowing.
        self.inner()?
            .scan(lower, upper, limit as usize, reverse.unwrap_or(false), emit)
            .map_err(|e| storage("range", e))
    }

    fn range(&self, options: &Object<'_>) -> Result<Vec<RangeRow>> {
        let mut rows = Vec::new();
        let mut bytes = 0;
        let emit = |key: &[u8], value: &[u8]| -> io::Result<()> {
            bytes += key.len() + value.len();
            if bytes > MAX_RANGE_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "range exceeds 64 MiB; reduce limit or narrow key bounds",
                ));
            }
            rows.push(RangeRow {
                key: key.to_vec().into(),
                value: value.to_vec().into(),
            });
            Ok(())
        };
        self.visit_range(options, emit)?;
        Ok(rows)
    }

    fn range_packed<'a>(&self, env: &Env, options: &Object<'a>) -> Result<BufferSlice<'a>> {
        let mut page = Vec::new();
        self.visit_range(options, |key, value| {
            packed::append_row(&mut page, key, value)
        })?;
        // A custom allocator can give reserve_exact more capacity than requested. Only the
        // visible bytes should be retained if that excess would cross the page limit.
        if page.capacity() > MAX_RANGE_BYTES {
            page = page.into_boxed_slice().into_vec();
        }
        BufferSlice::from_data(env, page)
    }
}

/// Synchronous operations can be run on the indexer's dedicated worker thread.
#[napi]
pub struct LiveDatabase {
    db: Slot<LiveDb>,
}

impl LiveDatabase {
    fn inner(&self) -> Result<RefMut<'_, LiveDb>> {
        self.db.inner()
    }
}

#[napi]
impl LiveDatabase {
    /// `block_codec` is "lz4" (the default) or "zstd". It is persisted with
    /// the database, like the write buffer.
    #[napi(factory)]
    pub fn create(
        path: String,
        write_buffer_bytes: Option<f64>,
        block_codec: Option<String>,
    ) -> Result<Self> {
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
            db: Slot::new(
                LiveDb::create_with_codec(path, budget as u64, codec)
                    .map_err(|e| storage("create", e))?,
            ),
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

    #[napi(factory)]
    pub fn open(path: String) -> Result<Self> {
        Ok(Self {
            db: Slot::new(LiveDb::open(path).map_err(|e| storage("open", e))?),
        })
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
    #[napi]
    pub fn range(&self, options: Object<'_>) -> Result<Vec<RangeRow>> {
        self.db.range(&options)
    }

    /// Return a bounded page of length-prefixed binary keys and values in one Buffer.
    /// Each field starts with its four-byte unsigned big-endian length.
    #[napi]
    pub fn range_packed<'a>(&self, env: Env, options: Object<'a>) -> Result<BufferSlice<'a>> {
        self.db.range_packed(&env, &options)
    }

    #[napi]
    pub fn checkpoint(&self) -> Result<()> {
        self.inner()?
            .checkpoint()
            .map_err(|e| storage("checkpoint", e))
    }

    /// Drop the exclusive directory lock. Repeated closes are harmless.
    #[napi]
    pub fn close(&self) -> Result<()> {
        self.db.close()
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
    let cache_bytes = match options.get_named_property::<Option<f64>>("cacheBytes")? {
        None => 0,
        Some(bytes)
            if bytes.is_finite()
                && bytes.fract() == 0.0
                && (0.0..=MAX_SAFE_INTEGER).contains(&bytes) =>
        {
            bytes as usize
        }
        Some(_) => {
            return Err(invalid(
                "cacheBytes must be a non-negative integer byte count",
            ));
        }
    };
    Ok(ReadOnlyOptions {
        through_sequence,
        allow_incomplete_tail: allow_incomplete_tail.unwrap_or(false),
        cache_bytes,
    })
}

/// A view of a stopped database, or of a copy of a running one, that never
/// writes. It shares the directory lock with other readers and excludes a
/// writer. Reads behave exactly as `LiveDatabase` reads do.
#[napi]
pub struct ReadOnlyLiveDatabase {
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
    #[napi]
    pub fn range(&self, options: Object<'_>) -> Result<Vec<RangeRow>> {
        self.db.range(&options)
    }

    /// Return a bounded page of length-prefixed binary keys and values in one Buffer.
    #[napi]
    pub fn range_packed<'a>(&self, env: Env, options: Object<'a>) -> Result<BufferSlice<'a>> {
        self.db.range_packed(&env, &options)
    }

    /// Drop the shared directory lock. Repeated closes are harmless.
    #[napi]
    pub fn close(&self) -> Result<()> {
        self.db.close()
    }
}
