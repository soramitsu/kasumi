//! Independent check of milestone 55. This file is compiled into two copies of
//! kasumi-kv, one with `makoto-directory` and one without. It reaches the
//! private directory code and returns plain values, so that a driver can run
//! both copies in one process and compare them.
use super::*;
use crate::cache::{CacheConfig, NativeCache};
use crate::cache_admission::{CacheMemoryLease, CacheMemoryQuote, CacheMemoryReservation};
use crate::core::{AdmissionError, OwnerFailed};
use crate::page_cache::CachedDirectoryBackend;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering as Atomic};

pub const MAKOTO: bool = cfg!(feature = "makoto-directory");

pub type RawKey<'a> = (&'a str, Option<&'a [u8]>);
/// batch or birth sequence, then segment, offset, length and checksum of a row
pub type RawValue = (u64, Option<(u64, u64, u32, u32)>);
pub type RawRef = (u64, u64, [u8; 32]);

fn key<'a>(raw: RawKey<'a>) -> DirectoryKey<'a> {
    DirectoryKey { table: raw.0, row: raw.1 }
}
fn value(raw: RawValue) -> DirectoryValue {
    match raw.1 {
        None => DirectoryValue::Table { birth_seq: raw.0 },
        Some((segment_id, offset, len, crc)) => DirectoryValue::Row {
            batch_seq: raw.0,
            value: ValueLocation { segment_id, offset, len, crc },
        },
    }
}
fn text(error: CoreError) -> String {
    format!("{error:?}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Root {
    pub group: [u8; 16],
    pub generation: u64,
    pub page: Option<RawRef>,
    pub height: u8,
    pub entries: u64,
}
impl Root {
    fn inner(self) -> DirectoryRoot {
        DirectoryRoot {
            group_id: self.group,
            generation: self.generation,
            page: self.page.map(|(arena_id, page_index, sha256)| DirectoryPageRef {
                arena_id,
                page_index,
                sha256,
            }),
            height: self.height,
            entries: self.entries,
        }
    }
    fn outer(root: DirectoryRoot) -> Self {
        Self {
            group: root.group_id,
            generation: root.generation,
            page: root.page.map(|page| (page.arena_id, page.page_index, page.sha256)),
            height: root.height,
            entries: root.entries,
        }
    }
}

/// A page that this copy of the crate accepted.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    bytes: &'a [u8],
    info: PageInfo,
}

/// level, count, used, entries, generation, last and the three quartiles
pub type Fields = [u64; 9];

pub fn validate(bytes: &[u8], group: [u8; 16], generation: u64) -> Result<Page<'_>, String> {
    let root = DirectoryRoot { group_id: group, generation, page: None, height: 0, entries: 0 };
    let reference = DirectoryPageRef { arena_id: 1, page_index: 0, sha256: [0; 32] };
    validate_checked_page(bytes, root, reference, PageCheck::Digest)
        .map(|info| Page { bytes, info })
        .map_err(text)
}

impl Page<'_> {
    pub fn fields(&self) -> Fields {
        let i = &self.info;
        [
            u64::from(i.level),
            i.count as u64,
            i.used as u64,
            i.entries,
            i.generation,
            u64::from(i.last),
            u64::from(i.quartiles[0]),
            u64::from(i.quartiles[1]),
            u64::from(i.quartiles[2]),
        ]
    }

    /// The search as `get_in` and `with_previous_leaf` perform it.
    pub fn floor(&self, raw: RawKey<'_>, exclusive: bool) -> Option<(usize, usize, bool)> {
        let sought = key(raw);
        #[cfg(feature = "makoto-directory")]
        return makoto::floor(self.bytes, &self.info, sought, exclusive)
            .expect("Makoto calls a validated page damaged")
            .map(|found| (found.index, found.at, found.equal));
        #[cfg(not(feature = "makoto-directory"))]
        {
            let mut last = None;
            let (indices, mut at) = self.info.floor_window(self.bytes, sought, exclusive).unwrap();
            for index in indices {
                let (entry, end) = page_entry(self.bytes, at, self.info.used).unwrap();
                if entry.key > sought || (exclusive && entry.key == sought) {
                    break;
                }
                last = Some((index, at, entry.key == sought));
                at = end;
            }
            last
        }
    }

    pub fn floor_child(&self, raw: RawKey<'_>) -> Result<(usize, usize), String> {
        super::floor_child(self.bytes, self.info, key(raw)).map_err(text)
    }

    pub fn nth(&self, index: usize) -> Result<usize, String> {
        self.info.entry_offset(self.bytes, index).map_err(text)
    }

    /// The walk of `at_ordinal` on a branch.
    pub fn pick(&self, ordinal: u64) -> Option<(usize, usize, u64)> {
        let mut rest = ordinal;
        #[cfg(feature = "makoto-directory")]
        return makoto::pick(self.bytes, &mut rest).map(|(index, at)| (index, at, rest));
        #[cfg(not(feature = "makoto-directory"))]
        {
            let mut at = HEADER_BYTES;
            for index in 0..self.info.count {
                let (entry, end) = page_entry(self.bytes, at, self.info.used).unwrap();
                let count = le_u64(&entry.value[PAGE_REF_BYTES..]);
                if rest < count {
                    return Some((index, at, rest));
                }
                rest -= count;
                at = end;
            }
            None
        }
    }

    pub fn preceding(&self, index: usize) -> Option<u64> {
        #[cfg(feature = "makoto-directory")]
        return makoto::preceding(self.bytes, index);
        #[cfg(not(feature = "makoto-directory"))]
        {
            if index > self.info.count {
                return None;
            }
            let (mut at, mut sum) = (HEADER_BYTES, 0u64);
            for _ in 0..index {
                let (entry, end) = page_entry(self.bytes, at, self.info.used).unwrap();
                sum = sum.checked_add(le_u64(&entry.value[PAGE_REF_BYTES..]))?;
                at = end;
            }
            Some(sum)
        }
    }

    /// `Bounds::check` with the encoded keys of the parent.
    pub fn range(&self, lower: &[u8], upper: &[u8], shape: [u64; 3]) -> Result<(), String> {
        let mut bounds = Bounds {
            lower: [0; MAX_ENCODED_KEY],
            lower_len: lower.len(),
            upper: [0; MAX_ENCODED_KEY],
            upper_len: upper.len(),
            entries: self.info.entries.wrapping_add(shape[0]),
            level: self.info.level.wrapping_add(shape[1] as u8),
            generation: self.info.generation.wrapping_sub(shape[2]),
        };
        bounds.lower[..lower.len()].copy_from_slice(lower);
        bounds.upper[..upper.len()].copy_from_slice(upper);
        bounds.check(self.bytes, self.info).map_err(text)
    }

    /// `Bounds::child_at` through `child`, which finds the entry by index.
    pub fn child(&self, index: usize) -> Result<(RawRef, Vec<u8>, Vec<u8>, u64), String> {
        let root = DirectoryRoot {
            group_id: [0; 16],
            generation: self.info.generation,
            page: None,
            height: 9,
            entries: 0,
        };
        let mut bounds = Bounds::root(root);
        let page = bounds.child(self.bytes, self.info, index).map_err(text)?;
        Ok((
            (page.arena_id, page.page_index, page.sha256),
            bounds.lower[..bounds.lower_len].to_vec(),
            bounds.upper[..bounds.upper_len].to_vec(),
            bounds.entries,
        ))
    }
}

/// The generated C without the binding. Every slice descriptor is built here.
#[cfg(feature = "makoto-directory")]
pub mod raw {
    #[repr(C)]
    pub struct Slice {
        data: *const u8,
        len: u64,
    }
    pub fn of(bytes: &[u8]) -> Slice {
        Slice { data: bytes.as_ptr(), len: bytes.len() as u64 }
    }
    #[allow(clashing_extern_declarations)]
    unsafe extern "C" {
        fn makoto_6kasumi_9directory_validate(p: *const Slice, g: *const [u8; 16], c: u64) -> u64;
        fn makoto_6kasumi_9directory_floor(
            p: *const Slice,
            s: u64,
            t: *const Slice,
            r: *const Slice,
            k: u8,
            e: u8,
        ) -> u64;
        fn makoto_6kasumi_9directory_nth(p: *const Slice, s: u64, i: u64) -> u64;
        fn makoto_6kasumi_9directory_pick(p: *const Slice, o: *mut u64) -> u64;
        fn makoto_6kasumi_9directory_preceding(p: *const Slice, i: u64) -> u64;
        fn makoto_6kasumi_9directory_within(
            p: *const Slice,
            s: u64,
            l: *const Slice,
            u: *const Slice,
        ) -> u64;
    }
    pub fn validate(page: &[u8], group: &[u8; 16], ceiling: u64) -> u64 {
        unsafe { makoto_6kasumi_9directory_validate(&of(page), group, ceiling) }
    }
    pub fn floor(page: &[u8], sampled: u64, table: &[u8], row: &[u8], kind: u8, ex: bool) -> u64 {
        unsafe {
            makoto_6kasumi_9directory_floor(
                &of(page),
                sampled,
                &of(table),
                &of(row),
                kind,
                u8::from(ex),
            )
        }
    }
    pub fn nth(page: &[u8], sampled: u64, index: u64) -> u64 {
        unsafe { makoto_6kasumi_9directory_nth(&of(page), sampled, index) }
    }
    pub fn pick(page: &[u8], ordinal: u64) -> (u64, u64) {
        let mut rest = ordinal;
        let place = unsafe { makoto_6kasumi_9directory_pick(&of(page), &mut rest) };
        (place, rest)
    }
    pub fn preceding(page: &[u8], index: u64) -> u64 {
        unsafe { makoto_6kasumi_9directory_preceding(&of(page), index) }
    }
    pub fn within(page: &[u8], sampled: u64, lower: &[u8], upper: &[u8]) -> u64 {
        unsafe { makoto_6kasumi_9directory_within(&of(page), sampled, &of(lower), &of(upper)) }
    }
}

// ---------------------------------------------------------------------------
// Whole reads and edits over pages in memory, with every admission recorded.

#[derive(Default)]
struct Arena(Mutex<Vec<Vec<u8>>>);
impl DirectoryBackend for Arena {
    fn read_page(&self, reference: DirectoryPageRef, out: &mut [u8]) -> Result<(), CoreError> {
        let pages = self.0.lock().unwrap();
        let page = pages
            .get(reference.page_index as usize)
            .ok_or(CoreError::new(crate::CoreErrorCause::Corrupt("probe page is missing")))?;
        out.copy_from_slice(page);
        Ok(())
    }
    fn append_page(&self, bytes: &[u8]) -> Result<DirectoryPageRef, CoreError> {
        let mut pages = self.0.lock().unwrap();
        pages.push(bytes.to_vec());
        Ok(DirectoryPageRef {
            arena_id: 1,
            page_index: pages.len() as u64 - 1,
            sha256: page_digest(bytes),
        })
    }
    fn sync_pages(&self) -> Result<(), CoreError> {
        Ok(())
    }
}

struct Memory;
impl CacheMemoryReservation for Memory {
    fn try_grow(&mut self, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn retain_charge(&mut self, _: u64) {}
}

/// Records each admission call. The call that brings `left` to zero fails.
struct Owner {
    log: Mutex<Vec<(u8, u64)>>,
    left: AtomicI64,
}
impl Owner {
    fn step(&self, kind: u8, bytes: u64) -> bool {
        self.log.lock().unwrap().push((kind, bytes));
        self.left.fetch_sub(1, Atomic::Relaxed) == 1
    }
}
impl StorageAdmission for Owner {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        if self.step(1, 0) { Err(OwnerFailed) } else { Ok(()) }
    }
    fn check_owner_live(&self) -> Result<(), OwnerFailed> {
        if self.step(2, 0) { Err(OwnerFailed) } else { Ok(()) }
    }
    fn reserve_workspace(
        &self,
        bytes: u64,
    ) -> Result<Box<dyn crate::core::ResidentLease>, AdmissionError> {
        if self.step(3, bytes) {
            Err(AdmissionError::CapacityDenied)
        } else {
            Ok(Box::new(()))
        }
    }
    fn quote_cache_memory(&self, bytes: u64) -> Result<CacheMemoryQuote, AdmissionError> {
        CacheMemoryQuote::new(bytes, 64).ok_or(AdmissionError::CapacityDenied)
    }
    fn reserve_cache_memory(
        self: Arc<Self>,
        bytes: u64,
    ) -> Result<CacheMemoryLease, AdmissionError> {
        Ok(CacheMemoryLease::new(self.quote_cache_memory(bytes)?, Memory))
    }
    fn reserve_growth(&self, _: u64, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn settle_growth(&self, _: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn owner_failed(&self) {}
}

pub enum Op<'a> {
    Get(RawKey<'a>),
    GetWorkspace(RawKey<'a>),
    Next(RawKey<'a>, bool),
    Previous(RawKey<'a>, bool),
    AtOrdinal(u64),
    OrdinalAfter(RawKey<'a>),
    Leaf(RawKey<'a>, bool),
    Reverse(RawKey<'a>, bool, usize),
    Walk,
    Warm(u64),
    Set(RawKey<'a>, u64, Option<RawValue>),
    Batch(u64, Vec<(RawKey<'a>, Option<RawValue>)>),
}

pub struct Store {
    arena: Arc<Arena>,
    owner: Arc<Owner>,
    admission: Arc<dyn StorageAdmission>,
    cached: Option<CachedDirectoryBackend<Arc<Arena>>>,
    pub root: Root,
}

impl Store {
    pub fn new(group: [u8; 16], cached: bool) -> Self {
        let owner = Arc::new(Owner { log: Mutex::default(), left: AtomicI64::new(-1) });
        let admission: Arc<dyn StorageAdmission> = owner.clone();
        let arena = Arc::new(Arena::default());
        let cached = cached.then(|| {
            let cache =
                NativeCache::new(CacheConfig { byte_limit: 1 << 26 }, admission.clone());
            CachedDirectoryBackend::with_shared_cache(
                arena.clone(),
                admission.clone(),
                group,
                Arc::new(Mutex::new(cache)),
            )
        });
        let root = Root { group, generation: 0, page: None, height: 0, entries: 0 };
        Self { arena, owner, admission, cached, root }
    }

    pub fn append(&self, bytes: &[u8]) -> RawRef {
        let page = self.arena.append_page(bytes).unwrap();
        (page.arena_id, page.page_index, page.sha256)
    }

    pub fn pages(&self) -> Vec<[u8; 32]> {
        self.arena.0.lock().unwrap().iter().map(|page| page_digest(page)).collect()
    }

    /// The next `calls`-th admission call fails. A negative number never does.
    pub fn fail(&self, calls: i64) {
        self.owner.left.store(calls, Atomic::Relaxed);
    }

    pub fn log(&self) -> Vec<(u8, u64)> {
        std::mem::take(&mut self.owner.log.lock().unwrap())
    }

    pub fn run(&mut self, op: &Op<'_>) -> String {
        let root = self.root.inner();
        let admission = self.admission.clone();
        let backend: &dyn DirectoryBackend = match &self.cached {
            Some(cached) => cached,
            None => &*self.arena,
        };
        let reader = DirectoryReader::new(backend, admission.clone());
        let record = |record: Option<DirectoryRecord>| {
            record.map(|record| (format!("{:?}", record.key()), format!("{:?}", record.value)))
        };
        let result = (|| -> Result<(String, Option<DirectoryRoot>), CoreError> {
            Ok((
                match op {
                    Op::Get(raw) => format!("{:?}", reader.get(root, key(*raw))?),
                    Op::GetWorkspace(raw) => {
                        let mut workspace = DirectoryReadWorkspace::new(&admission)?;
                        let first = reader.get_with_workspace(root, key(*raw), &mut workspace)?;
                        let again = reader.get_with_workspace(root, key(*raw), &mut workspace)?;
                        format!("{first:?} {again:?}")
                    }
                    Op::Next(raw, exclusive) => {
                        format!("{:?}", record(reader.next(root, key(*raw), *exclusive)?))
                    }
                    Op::Previous(raw, exclusive) => {
                        format!("{:?}", record(reader.previous(root, key(*raw), *exclusive)?))
                    }
                    Op::AtOrdinal(ordinal) => {
                        format!("{:?}", record(reader.at_ordinal(root, *ordinal)?))
                    }
                    Op::OrdinalAfter(raw) => {
                        format!("{:?}", reader.ordinal_after(root, key(*raw))?)
                    }
                    Op::Leaf(raw, exclusive) => match reader.leaf_after(root, key(*raw), *exclusive)? {
                        None => "no leaf".to_owned(),
                        Some(leaf) => {
                            let owned = record(Some(leaf.owned_record(leaf.first_index())?));
                            format!(
                                "{} {} {:?} {owned:?} {:?}",
                                leaf.len(),
                                leaf.first_index(),
                                leaf.reference(),
                                leaf.records().collect::<Vec<_>>()
                            )
                        }
                    },
                    Op::Reverse(raw, exclusive, steps) => {
                        let mut cursor = ReverseLeafCursor::new(&admission)?;
                        let mut out = Vec::new();
                        for _ in 0..*steps {
                            match cursor.next(&reader, root, key(*raw), *exclusive)? {
                                Some(entry) => out.push(format!("{entry:?}")),
                                None => break,
                            }
                        }
                        format!("{out:?}")
                    }
                    Op::Walk => {
                        let mut walker = DirectoryWalker::new(root, admission.clone())?;
                        let mut out = Vec::new();
                        let pages = std::cell::RefCell::new(&mut out);
                        // The exact progress type is private to tests; count calls.
                        for _ in 0..4 {
                            walker.step(
                                backend,
                                4096,
                                |page| {
                                    pages.borrow_mut().push(format!("{page:?}"));
                                    Ok(())
                                },
                                |location| {
                                    pages.borrow_mut().push(format!("{location:?}"));
                                    Ok(())
                                },
                            )?;
                        }
                        format!("{out:?}")
                    }
                    Op::Warm(generation) => {
                        reader.warm_generation(root, *generation, AppendFloor::NONE)?;
                        "warm".to_owned()
                    }
                    Op::Set(raw, generation, v) => {
                        let mut workspace = DirectoryWriteWorkspace::for_edits(admission.clone())?;
                        let mut mutator = DirectoryMutator::new(backend, &mut workspace)?;
                        let next = mutator.set(root, *generation, key(*raw), v.map(value))?;
                        let next = mutator.finish(next)?;
                        return Ok((format!("{next:?}"), Some(next)));
                    }
                    Op::Batch(generation, edits) => {
                        let mut workspace = DirectoryWriteWorkspace::for_edits(admission.clone())?;
                        let mut mutator = DirectoryMutator::new(backend, &mut workspace)?;
                        let edits: Vec<_> = edits
                            .iter()
                            .map(|(raw, v)| DirectoryEdit { key: key(*raw), value: v.map(value) })
                            .collect();
                        match mutator.try_set_leaf_batch(root, *generation, &edits)? {
                            None => "no batch".to_owned(),
                            Some((next, consumed)) => {
                                let next = mutator.finish(next)?;
                                return Ok((format!("{consumed} {next:?}"), Some(next)));
                            }
                        }
                    }
                },
                None,
            ))
        })();
        match result {
            Ok((out, next)) => {
                if let Some(next) = next {
                    self.root = Root::outer(next);
                }
                out
            }
            Err(error) => text(error),
        }
    }
}
