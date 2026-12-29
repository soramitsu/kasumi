//! Independent check of milestone 55: timed operations. The same file is compiled
//! into every copy of kasumi-kv. Nothing here is chosen at run time, so each copy
//! runs exactly the code that a build with or without the feature has.
use super::*;
use crate::cache::{CacheConfig, NativeCache};
use crate::cache_admission::{CacheMemoryLease, CacheMemoryQuote, CacheMemoryReservation};
use crate::core::{AdmissionError, OwnerFailed};
use crate::page_cache::CachedDirectoryBackend;
use std::cell::RefCell;
use std::sync::Mutex;

pub type RawKey<'a> = (&'a str, Option<&'a [u8]>);
fn key<'a>(raw: RawKey<'a>) -> DirectoryKey<'a> {
    DirectoryKey { table: raw.0, row: raw.1 }
}

struct Item {
    bytes: &'static [u8],
    info: PageInfo,
    root: DirectoryRoot,
    range: Bounds,
}
pub struct Pages {
    items: Vec<Item>,
    scratch: RefCell<Bounds>,
}
/// page, group, generation, encoded lower and upper key of the parent
pub type RawPage = (&'static [u8], [u8; 16], u64, Vec<u8>, Vec<u8>);

const REFERENCE: DirectoryPageRef = DirectoryPageRef { arena_id: 1, page_index: 0, sha256: [0; 32] };

impl Pages {
    pub fn new(pages: &[RawPage]) -> Self {
        makoto::REFERENCE.store(true, std::sync::atomic::Ordering::Relaxed);
        let items: Vec<_> = pages
            .iter()
            .map(|(bytes, group_id, generation, lower, upper)| {
                let root = DirectoryRoot {
                    group_id: *group_id,
                    generation: *generation,
                    page: None,
                    height: 40,
                    entries: 0,
                };
                let Ok(info) = validate_checked_page(bytes, root, REFERENCE, PageCheck::Digest)
                else {
                    panic!("a benchmark page is invalid")
                };
                let mut range = Bounds::root(root);
                range.level = info.level;
                range.entries = info.entries;
                range.generation = info.generation;
                range.lower_len = lower.len();
                range.lower[..lower.len()].copy_from_slice(lower);
                range.upper_len = upper.len();
                range.upper[..upper.len()].copy_from_slice(upper);
                Item { bytes, info, root, range }
            })
            .collect();
        let scratch = RefCell::new(Bounds::root(items[0].root));
        Self { items, scratch }
    }

    #[inline(never)]
    pub fn validate(&self, page: usize) -> u64 {
        let item = &self.items[page];
        match validate_checked_page(item.bytes, item.root, REFERENCE, PageCheck::Digest) {
            Ok(info) => u64::from(info.last) ^ u64::from(info.quartiles[1]) << 32,
            Err(_) => 0,
        }
    }

    /// The search of `get_in` and `with_previous_leaf` on one page.
    #[inline(never)]
    pub fn floor(&self, page: usize, raw: RawKey<'_>) -> u64 {
        let item = &self.items[page];
        let sought = key(raw);
        #[cfg(feature = "makoto-directory")]
        {
            if let Some(found) = makoto::floor(item.bytes, &item.info, sought, false) {
                return found.map_or(0, |f| (f.at + (f.index << 16) + (usize::from(f.equal) << 32)) as u64);
            }
        }
        {
            let mut selected = 0;
            let (indices, mut at) = item.info.floor_window(item.bytes, sought, false).unwrap();
            for index in indices {
                let (entry, end) = page_entry(item.bytes, at, item.info.used).unwrap();
                match entry.key.cmp(&sought) {
                    Ordering::Greater => break,
                    Ordering::Equal => return (at + (index << 16) + (1 << 32)) as u64,
                    Ordering::Less => selected = (at + (index << 16)) as u64,
                }
                at = end;
            }
            selected
        }
    }

    /// The step of a descent of `next`: `floor_child` and `child_at`.
    #[inline(never)]
    pub fn child(&self, page: usize, raw: RawKey<'_>) -> u64 {
        let item = &self.items[page];
        let (index, at) = floor_child(item.bytes, item.info, key(raw)).ok().unwrap();
        let mut bounds = self.scratch.borrow_mut();
        bounds.child_at(item.bytes, item.info, index, at).ok().unwrap().page_index
    }

    #[inline(never)]
    pub fn nth(&self, page: usize, index: usize) -> u64 {
        let item = &self.items[page];
        item.info.entry_offset(item.bytes, index).ok().unwrap() as u64
    }

    #[inline(never)]
    pub fn range(&self, page: usize) -> u64 {
        let item = &self.items[page];
        u64::from(item.range.check(item.bytes, item.info).is_ok())
    }
}

#[derive(Default)]
struct Arena(Mutex<Vec<Arc<Vec<u8>>>>);
impl DirectoryBackend for Arena {
    fn read_page(&self, reference: DirectoryPageRef, out: &mut [u8]) -> Result<(), CoreError> {
        let page = self.0.lock().unwrap()[reference.page_index as usize].clone();
        out.copy_from_slice(&page);
        Ok(())
    }
    fn append_page(&self, bytes: &[u8]) -> Result<DirectoryPageRef, CoreError> {
        let mut pages = self.0.lock().unwrap();
        pages.push(Arc::new(bytes.to_vec()));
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
struct Owner;
impl StorageAdmission for Owner {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn reserve_workspace(
        &self,
        _: u64,
    ) -> Result<Box<dyn crate::core::ResidentLease>, AdmissionError> {
        Ok(Box::new(()))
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

/// (group, generation, page index and digest of the root page, height, entries)
pub type RawRoot = ([u8; 16], u64, (u64, [u8; 32]), u8, u64);

pub struct Tree {
    arena: Arc<Arena>,
    warm: CachedDirectoryBackend<Arc<Arena>>,
    admission: Arc<dyn StorageAdmission>,
    root: DirectoryRoot,
    workspace: RefCell<DirectoryReadWorkspace>,
    base: usize,
}
fn fold(value: Option<DirectoryValue>) -> u64 {
    match value {
        None => 1,
        Some(DirectoryValue::Table { birth_seq }) => birth_seq << 8,
        Some(DirectoryValue::Row { batch_seq, value }) => {
            batch_seq ^ value.offset << 20 ^ u64::from(value.crc) << 7
        }
    }
}
impl Tree {
    pub fn new(pages: &[Vec<u8>], root: RawRoot) -> Self {
        makoto::REFERENCE.store(true, std::sync::atomic::Ordering::Relaxed);
        let admission: Arc<dyn StorageAdmission> = Arc::new(Owner);
        let arena = Arc::new(Arena::default());
        *arena.0.lock().unwrap() = pages.iter().cloned().map(Arc::new).collect();
        let (group, generation, (page_index, sha256), height, entries) = root;
        let cache = NativeCache::new(CacheConfig { byte_limit: 1 << 30 }, admission.clone());
        let warm = CachedDirectoryBackend::with_shared_cache(
            arena.clone(),
            admission.clone(),
            group,
            Arc::new(Mutex::new(cache)),
        );
        let Ok(workspace) = DirectoryReadWorkspace::new(&admission) else { panic!() };
        Self {
            arena,
            warm,
            admission,
            root: DirectoryRoot {
                group_id: group,
                generation,
                page: Some(DirectoryPageRef { arena_id: 1, page_index, sha256 }),
                height,
                entries,
            },
            workspace: RefCell::new(workspace),
            base: pages.len(),
        }
    }
    fn reader(&self) -> DirectoryReader<'_> {
        DirectoryReader::new(&self.warm, self.admission.clone())
    }
    #[inline(never)]
    pub fn get(&self, raw: RawKey<'_>) -> u64 {
        let mut workspace = self.workspace.borrow_mut();
        fold(self.reader().get_with_workspace(self.root, key(raw), &mut workspace).ok().unwrap())
    }
    /// Reads every page from the arena: digest, validation and search.
    #[inline(never)]
    pub fn get_uncached(&self, raw: RawKey<'_>) -> u64 {
        let reader = DirectoryReader::new(&*self.arena, self.admission.clone());
        let mut workspace = self.workspace.borrow_mut();
        fold(reader.get_with_workspace(self.root, key(raw), &mut workspace).ok().unwrap())
    }
    #[inline(never)]
    pub fn next(&self, raw: RawKey<'_>) -> u64 {
        fold(self.reader().next(self.root, key(raw), true).ok().unwrap().map(|r| r.value))
    }
    #[inline(never)]
    pub fn previous(&self, raw: RawKey<'_>) -> u64 {
        fold(self.reader().previous(self.root, key(raw), true).ok().unwrap().map(|r| r.value))
    }
    #[inline(never)]
    pub fn at_ordinal(&self, ordinal: u64) -> u64 {
        fold(self.reader().at_ordinal(self.root, ordinal).ok().unwrap().map(|r| r.value))
    }
    #[inline(never)]
    pub fn ordinal_after(&self, raw: RawKey<'_>) -> u64 {
        self.reader().ordinal_after(self.root, key(raw)).ok().unwrap()
    }
    #[inline(never)]
    pub fn leaf_after(&self, raw: RawKey<'_>) -> u64 {
        match self.reader().leaf_after(self.root, key(raw), true).ok().unwrap() {
            None => 0,
            Some(leaf) => leaf.len() as u64 ^ (leaf.first_index() as u64) << 32,
        }
    }
    #[inline(never)]
    pub fn descend(&self, raw: RawKey<'_>) -> u64 {
        let reader = self.reader();
        let mut cursor = ReverseLeafCursor::new(&self.admission).ok().unwrap();
        let mut last = 0;
        for _ in 0..100 {
            match cursor.next(&reader, self.root, key(raw), true).ok().unwrap() {
                Some((_, value)) => last = fold(Some(value)),
                None => break,
            }
        }
        last
    }
    /// One edit, whose pages are dropped afterwards.
    #[inline(never)]
    pub fn edit(&self, raw: RawKey<'_>) -> u64 {
        let mut workspace = DirectoryWriteWorkspace::for_edits(self.admission.clone()).ok().unwrap();
        let mut mutator = DirectoryMutator::new(&self.warm, &mut workspace).ok().unwrap();
        let value = DirectoryValue::Row {
            batch_seq: self.root.generation + 1,
            value: ValueLocation { segment_id: 1, offset: 200, len: 10, crc: 5 },
        };
        let next = mutator
            .set(self.root, self.root.generation + 1, key(raw), Some(value))
            .ok()
            .unwrap();
        let root = mutator.finish(next).ok().unwrap();
        root.page.unwrap().sha256[0].into()
    }
    /// Outside the timed region.
    pub fn trim(&self) {
        self.arena.0.lock().unwrap().truncate(self.base);
    }
}
