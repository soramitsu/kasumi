use super::*;
use crate::{
    BlockCodec,
    live_levels::{WriterFilter, filter::POINT_HASHES, get, node_reads, write_pieces},
    live_merge::Delta,
    read::DIRECTORY_OPENS,
};
use std::cell::Cell;

impl ReadCache {
    fn get(&mut self, levels: &[Level], key: &[u8]) -> io::Result<Option<Option<&[u8]>>> {
        self.lookup_with_probe(levels, &mut PointProbe::new(key))
    }
}

fn level(data: &Delta, piece_target: usize) -> Level {
    let mut file = tempfile::tempfile().unwrap();
    let root = write_pieces(
        &mut file,
        data,
        &mut [],
        false,
        piece_target,
        BlockCodec::Lz4,
        &mut Default::default(),
    )
    .unwrap();
    Level::open(file, root, false).unwrap()
}

#[test]
fn cache_table_admission_and_rejection_boundaries() {
    let cold: Delta = (0..256u16)
        .map(|n| (n.to_be_bytes().to_vec(), Some(vec![1])))
        .collect();
    let levels = [
        level(&Delta::from([(b"warm".to_vec(), Some(vec![2]))]), 1),
        level(&cold, 1),
    ];
    for (budget, admitted) in [(MIN_BUDGET - 1, false), (MIN_BUDGET, true)] {
        let mut cache = ReadCache::new(budget, levels.len());
        assert_eq!(
            cache.get(&levels, b"warm").unwrap(),
            admitted.then_some(Some(&[2][..]))
        );
        if !admitted {
            assert_eq!(cache.charged(), 0);
        }
    }
    // One warm piece, then a cold level of singleton pieces. Include the
    // outer array and both key copies in the two exact final tables.
    let tables = levels.len() * size_of::<Option<Vec<Piece>>>()
        + size_of::<Piece>()
        + 2 * b"warm".len()
        + cold.len() * (size_of::<Piece>() + 2 * size_of::<u16>());
    for (budget, admitted) in [(2 * tables - 1, false), (2 * tables, true)] {
        let mut cache = ReadCache::new(budget, levels.len());
        assert_eq!(cache.get(&levels, b"warm").unwrap(), Some(Some(&[2][..])));
        assert!(cache.blocks > 0 && cache.directories > 0);
        assert_eq!(
            cache.get(&levels, &0u16.to_be_bytes()).unwrap(),
            admitted.then_some(Some(&[1][..]))
        );
        if admitted {
            assert_eq!(cache.tables, tables);
            // Even one more outer entry would exceed half the budget.
            cache.replace_prefix(0, 3);
            assert_eq!(cache.charged(), 3 * size_of::<Option<Vec<Piece>>>());
            assert!(cache.levels.iter().all(Option::is_none));
        } else {
            assert_eq!(cache.charged(), 0);
            assert!(cache.writer.is_none() && cache.scratch.capacity() == 0);
            let before = node_reads();
            assert_eq!(cache.get(&levels, b"warm").unwrap(), None);
            assert_eq!(node_reads(), before);
            // A disabled cache gets another chance at publication.
            cache.replace_prefix(1, 2);
            assert_eq!(
                cache.get(&levels, b"warm").unwrap(),
                Some(Some(&[2][..]))
            );
        }
    }

    // Long boundary keys make a directory exceed 16 KiB with few rows.
    let data: Delta = (0..6u8)
        .map(|n| (vec![n; 4000], Some(vec![n; 30_000])))
        .collect();
    let levels = [level(&data, usize::MAX)];
    let parsed = &levels[0].loaded.as_ref().unwrap().rows;
    let directory = size_of::<Directory>() + parsed.index_heap_bytes() + 6 * size_of::<u32>();
    for (budget, admitted) in [(4 * directory - 1, false), (4 * directory, true)] {
        let mut cache = ReadCache::new(budget, levels.len());
        assert!(cache.load_table(0, &levels[0]).unwrap());
        let before = DIRECTORY_OPENS.with(Cell::get);
        for _ in 0..2 {
            assert_eq!(
                cache.load_directory(&levels[0], 0, 0, Run::Rows).unwrap(),
                admitted
            );
        }
        assert_eq!(DIRECTORY_OPENS.with(Cell::get), before + 1);
        if admitted {
            assert_eq!(cache.directories, directory);
        } else {
            cache.reset(1);
            assert!(cache.load_table(0, &levels[0]).unwrap());
            assert!(!cache.load_directory(&levels[0], 0, 0, Run::Rows).unwrap());
            assert_eq!(DIRECTORY_OPENS.with(Cell::get), before + 2);
        }
    }

    // Empty slots retain their backing allocations after blocks are evicted.
    // Force that pressure independently of the platform's slot size: with
    // nothing else evictable, directory admission releases the empty arrays
    // and the directory fits on the first request.
    let budget = 4 * directory;
    let mut cache = ReadCache::new(budget, 1);
    assert!(cache.load_table(0, &levels[0]).unwrap());
    let capacity =
        (budget - cache.tables - directory / 2) / (size_of::<Option<Slot>>() + size_of::<u32>());
    cache.slots = Vec::with_capacity(capacity);
    cache.free = Vec::with_capacity(capacity);
    assert!(cache.charged() + directory > budget);
    let before = DIRECTORY_OPENS.with(Cell::get);
    assert!(cache.load_directory(&levels[0], 0, 0, Run::Rows).unwrap());
    assert_eq!(DIRECTORY_OPENS.with(Cell::get), before + 1);
    assert_eq!((cache.slots.capacity(), cache.free.capacity()), (0, 0));
    assert_eq!(cache.directories, directory);
    assert!(cache.charged() <= budget);
}

fn block_reads() -> usize {
    crate::read::BLOCK_READS.with(Cell::get)
}

#[test]
fn prefix_replacement_preserves_slots_clocks_and_charges() {
    let one = |key: u8, value| level(&Delta::from([(vec![key], value)]), usize::MAX);
    let mut levels = vec![one(b'z', Some(vec![9]))];
    let mut cache = ReadCache::new(MIN_BUDGET, 1);
    let outer = size_of::<Option<Vec<Piece>>>();
    assert_eq!(
        cache.get(&levels, b"z").unwrap(),
        Some(Some(&[9][..]))
    );
    let base = (cache.tables, cache.directories, cache.blocks);
    let charged = cache.charged();

    // Fill the other three slots with a row, its tombstone and a newer row.
    levels.insert(0, one(b'b', None));
    cache.replace_prefix(0, 2);
    assert_eq!(cache.get(&levels, b"b").unwrap(), Some(None));
    levels.insert(0, one(b'a', Some(vec![1])));
    cache.replace_prefix(0, 3);
    assert_eq!(
        cache.get(&levels, b"a").unwrap(),
        Some(Some(&[1][..]))
    );
    assert_eq!(cache.slots.len(), 4);
    let before = block_reads();
    assert_eq!(cache.get(&levels, b"b").unwrap(), Some(None));
    assert_eq!(block_reads(), before);

    // Retire both younger levels. The third outer entry remains allocated.
    cache.hand = 2;
    cache.index_hand = (2, 0);
    levels.splice(..2, [one(b'b', Some(vec![2]))]);
    cache.replace_prefix(2, 2);
    assert_eq!((cache.hand, cache.index_hand), (2, (1, 0)));
    assert_eq!(
        (cache.tables - 2 * outer, cache.directories, cache.blocks),
        base
    );
    assert_eq!(cache.charged(), charged + 2 * outer);
    assert_eq!(cache.free.len(), 3);
    let before = block_reads();
    assert_eq!(
        cache.get(&levels, b"z").unwrap(),
        Some(Some(&[9][..]))
    );
    assert_eq!(block_reads(), before);
    assert_eq!(
        cache.get(&levels, b"b").unwrap(),
        Some(Some(&[2][..]))
    );
    assert_eq!(block_reads(), before + 1);
    assert_eq!(cache.slots.len(), 4);

    // The hand pointing into a retired level starts at the new level.
    // Sweeping the retained slot must clear the relocated backpointer.
    cache.index_hand = (0, 1);
    levels[0] = one(b'a', Some(vec![3]));
    cache.replace_prefix(1, 2);
    assert_eq!(cache.index_hand, (0, 0));
    cache.evict_block();
    assert_eq!(cache.blocks, 0);
    let before = block_reads();
    assert_eq!(
        cache.get(&levels, b"z").unwrap(),
        Some(Some(&[9][..]))
    );
    assert_eq!(block_reads(), before + 1);
    cache.evict_block();
    assert!(cache.release_directory(None));
    assert_eq!((cache.directories, cache.blocks), (0, 0));
    cache.free.sort_unstable();
    assert_eq!(cache.free, [0, 1, 2, 3]);
    cache.replace_prefix(2, 1);
    assert_eq!(cache.charged(), outer);
}

#[test]
fn a_merge_install_keeps_only_the_older_levels_warm() {
    let one = |key: u8, value: u8| level(&Delta::from([(vec![key], Some(vec![value]))]), usize::MAX);
    let mut levels: Vec<_> = (0..5u8).map(|n| one(b'a' + n, n)).collect();
    let mut cache = ReadCache::new(MIN_BUDGET, levels.len());
    for n in 0..5u8 {
        assert_eq!(cache.get(&levels, &[b'a' + n]).unwrap(), Some(Some(&[n][..])));
    }
    let tables = cache.tables;
    // Two inputs become one run below two newer levels, which the next
    // publication retires. Only the oldest level stays warm throughout.
    cache.index_hand = (4, 0);
    levels.splice(2..4, [one(b'c', 7)]);
    cache.replace_prefix(4, levels.len());
    assert_eq!(cache.index_hand, (3, 0));
    levels.splice(..2, [one(b'a', 8)]);
    cache.replace_prefix(2, levels.len());
    assert_eq!(cache.index_hand, (2, 0));
    assert!(cache.tables < tables);
    assert_eq!(cache.free.len() + 1, cache.slots.len());
    for (key, value, read) in [(b'e', 4, 0), (b'c', 7, 1), (b'a', 8, 1)] {
        let before = block_reads();
        assert_eq!(cache.get(&levels, &[key]).unwrap(), Some(Some(&[value][..])));
        assert_eq!(block_reads() - before, read);
    }
    assert_eq!(cache.get(&levels, b"b").unwrap(), Some(None));
}

#[test]
fn blocks_leave_before_directories_and_reused_slots_keep_tombstones_distinct() {
    let data = Delta::from([(b"a".to_vec(), None), (b"b".to_vec(), Some(vec![]))]);
    let levels = [level(&data, usize::MAX)];
    let mut cache = ReadCache::new(MIN_BUDGET, 1);
    assert_eq!(cache.get(&levels, b"a").unwrap(), Some(None));
    assert_eq!(cache.slots.len(), 2);

    // Both the row and tombstone blocks can leave while their piece is in use.
    let directories = cache.directories;
    let need = cache.budget - cache.charged() + cache.blocks + 1;
    assert!(!cache.make_room(need, Some((0, 0))));
    assert_eq!(cache.blocks, 0);
    assert_eq!(cache.free.len(), 2);
    assert_eq!(cache.directories, directories);
    assert!(cache.make_room(need, None));
    assert_eq!(cache.directories, 0);

    assert_eq!(cache.get(&levels, b"b").unwrap(), Some(Some(&[][..])));
    assert_eq!(cache.get(&levels, b"a").unwrap(), Some(None));
    assert_eq!(cache.slots.len(), 2);
    assert!(cache.free.is_empty());
}

#[test]
fn compressible_block_near_a_quarter_of_the_budget_is_kept() {
    // One ordinary block of about 30 KiB that compresses well: its chunks
    // fit a quarter of a 128 KiB budget although its decoded rows do not.
    let data: Delta = (0..30u8)
        .map(|n| (vec![b'k', n], Some(vec![n; 1000])))
        .collect();
    let levels = [level(&data, usize::MAX)];
    let mut cache = ReadCache::new(128 << 10, levels.len());
    let before = block_reads();
    assert_eq!(
        cache.get(&levels, b"k\x07").unwrap(),
        Some(Some(&[7; 1000][..]))
    );
    assert_eq!(block_reads(), before + 1);
    assert!(cache.blocks > 0, "the block was not kept");
    assert!(cache.charged() <= 128 << 10);
    for n in [7u8, 0, 29, 15] {
        assert_eq!(
            cache.get(&levels, &[b'k', n]).unwrap(),
            Some(Some(&vec![n; 1000][..]))
        );
    }
    assert_eq!(cache.get(&levels, b"k\xff").unwrap(), Some(None));
    assert_eq!(block_reads(), before + 1, "a kept block was read again");
}

#[test]
fn a_block_larger_than_the_working_buffers_bypasses_the_cache() {
    // A single row well above the working-buffer size must not be decoded
    // into, or retained by, the optional cache, whatever its budget.
    let big = vec![9u8; 4 * WORKING_BYTES];
    let data: Delta = [
        (b"a".to_vec(), Some(vec![1])),
        (b"big".to_vec(), Some(big.clone())),
    ]
    .into_iter()
    .collect();
    let mut levels = [level(&data, usize::MAX)];
    let mut filter = WriterFilter::for_merge(&mut [], 0);
    for key in data.keys() {
        filter.insert(key);
    }
    levels[0].writer_filter = filter;
    let mut cache = ReadCache::new(64 << 20, levels.len());
    // The ordinary reader answers it: the cache reports no decision.
    assert_eq!(cache.get(&levels, b"big").unwrap(), None);
    assert_eq!(cache.blocks, 0);
    let charged = cache.charged();
    let delta = Delta::new();
    for _ in 0..3 {
        let before = POINT_HASHES.with(Cell::get);
        assert_eq!(
            get(&mut levels, &delta, &mut cache, b"big").unwrap(),
            Some(big.as_slice())
        );
        assert_eq!(POINT_HASHES.with(Cell::get) - before, 1);
    }
    assert_eq!(
        cache.charged(),
        charged,
        "an oversized block changed the charge"
    );
    assert_eq!(cache.blocks, 0);
    for buffer in [&cache.scratch, &cache.temp] {
        assert!(
            buffer.capacity() <= WORKING_BYTES,
            "working buffer grew to {}",
            buffer.capacity()
        );
    }
}

#[test]
fn a_full_slot_table_reuses_one_slot_and_keeps_the_other_hot_blocks() {
    // About eight ordinary blocks of incompressible rows, so each cached block
    // is charged close to its stored size.
    let mut state = 0x9e37_79b9_u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let data: Delta = (0..256u32)
        .map(|n| {
            let value: Vec<u8> = (0..1000).map(|_| next() as u8).collect();
            (format!("row-{n:04}").into_bytes(), Some(value))
        })
        .collect();
    let levels = [level(&data, usize::MAX)];
    let value = |key: &[u8]| data[key].as_deref().unwrap().to_vec();

    // With room to spare, find five keys in five different blocks and what
    // each of those blocks is charged.
    let mut cache = ReadCache::new(8 << 20, levels.len());
    let mut found: Vec<(Vec<u8>, usize)> = Vec::new();
    for key in data.keys() {
        let (before, charged) = (block_reads(), cache.blocks);
        cache.get(&levels, key).unwrap();
        if block_reads() == before {
            continue;
        }
        found.push((key.clone(), cache.blocks - charged));
        if found.len() == 5 {
            break;
        }
    }
    assert_eq!(found.len(), 5);
    // The largest block arrives last. The clock will take the first of the
    // other four.
    let largest = (0..5).max_by_key(|&i| found[i].1).unwrap();
    let (last_key, fifth) = found.remove(largest);
    let evicted = found[0].1;
    let mut keys: Vec<Vec<u8>> = found.into_iter().map(|(key, _)| key).collect();
    keys.push(last_key);
    let mut cache = ReadCache::new(8 << 20, levels.len());
    for key in &keys[..4] {
        cache.get(&levels, key).unwrap();
    }
    let after_four = cache.charged();
    assert_eq!(
        cache.slots.len(),
        cache.slots.capacity(),
        "four blocks fill the first table"
    );

    // After one eviction there is room for the fifth block, but not for the
    // fifth block and a larger slot table as well: charging the growth after
    // a successful sweep would evict a second block and grow the table.
    let growth = 4 * (size_of::<Option<Slot>>() + size_of::<u32>());
    let budget = after_four - evicted + fifth + growth / 2;
    assert!(
        budget < after_four + fifth,
        "the fifth block needs an eviction"
    );
    assert!(budget >= after_four, "the first four fit");
    assert!(
        fifth <= budget / LARGEST_SHARE && budget >= MIN_BUDGET,
        "fixture keeps the block"
    );
    let mut cache = ReadCache::new(budget, levels.len());
    for key in &keys[..4] {
        assert_eq!(
            cache.get(&levels, key).unwrap(),
            Some(Some(&value(key)[..]))
        );
    }
    assert_eq!(cache.charged(), after_four);
    let capacity = cache.slots.capacity();

    let before = block_reads();
    assert_eq!(
        cache.get(&levels, &keys[4]).unwrap(),
        Some(Some(&value(&keys[4])[..]))
    );
    assert_eq!(block_reads(), before + 1);
    assert_eq!(
        cache.slots.capacity(),
        capacity,
        "the slot table did not grow"
    );
    assert_eq!(
        cache.slots.iter().filter(|slot| slot.is_some()).count(),
        4,
        "one block left"
    );
    assert!(cache.charged() <= budget);
    // The clock took the first block; the other three and the newcomer stay.
    for key in keys[1..].iter() {
        assert_eq!(
            cache.get(&levels, key).unwrap(),
            Some(Some(&value(key)[..]))
        );
    }
    assert_eq!(
        block_reads(),
        before + 1,
        "a block that stayed was read again"
    );
    // The evicted block is read again and returns its own rows.
    assert_eq!(
        cache.get(&levels, &keys[0]).unwrap(),
        Some(Some(&value(&keys[0])[..]))
    );
    assert_eq!(block_reads(), before + 2);
}
