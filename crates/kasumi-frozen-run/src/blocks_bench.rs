//! Paired benchmarks of the block functions for `benches/blocks.rs`. Without
//! `makoto-blocks` both halves of a pair run Rust, which gives the times of an
//! ordinary build.
use super::*;
use crate::paired_bench::compare;
use std::{
    cell::RefCell,
    collections::{BTreeMap, btree_map::Entry},
};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// The keys and values of a block.
#[derive(Clone, Copy)]
enum Rows {
    /// Documents of `examples/live-bench.rs`: a collection, a random ID and a
    /// value of 100 to 1,500 bytes.
    Documents,
    /// Index entries of the same example: about 40 bytes, a random time and ID
    /// behind a shared collection, and a value of up to 16 bytes.
    Entries,
    /// Both, as at the border of the two in one block.
    Mixed,
    /// Consecutive 8-byte numbers with a 4-byte value.
    Counter,
    /// 16 random bytes and an 8-byte value.
    Identifier,
    /// Numbers of two bytes without a value, the most rows a block can hold.
    Tiny,
    /// Between 40 and 80 random letters and up to 40 bytes of value.
    Text,
    /// 200 shared bytes, 16 random ones and a 16-byte value.
    Shared,
    /// Keys of 1,040 bytes that differ in the last 16.
    Deep,
    /// Three values of 9,000 bytes.
    Large,
    /// One key of another kind, then keys with 8 equal bytes and a number. All
    /// heads but few are equal.
    Border,
}

const COLLECTIONS: [&str; 5] = [
    "accounts",
    "assets",
    "historyElements",
    "networkSnapshots",
    "poolXYKs",
];

fn row(kind: Rows, common: &[u8], i: usize, random: &mut Random) -> (Vec<u8>, Vec<u8>) {
    let id = |random: &mut Random| {
        let n = random.next();
        format!("{:08x}{:05}", n as u32, n >> 32 & 0xffff)
    };
    match kind {
        Rows::Documents => {
            let name = COLLECTIONS[usize::from(common[0]) % 5];
            let key = format!("d\0{name}\0{}", id(random)).into_bytes();
            let len = 100 + random.below(1400);
            (key, random.bytes(len))
        }
        Rows::Entries => {
            let name = COLLECTIONS[usize::from(common[0]) % 5];
            let mut key = format!("x\0{name}\0timestamp\0").into_bytes();
            let time = 1_700_000_000_000 + random.next() % 100_000_000;
            key.extend(time.to_be_bytes());
            key.extend(format!("\0{}", id(random)).bytes());
            let len = random.below(17);
            (key, random.bytes(len))
        }
        Rows::Mixed if i.is_multiple_of(4) => row(Rows::Documents, common, i, random),
        Rows::Mixed => row(Rows::Entries, common, i, random),
        Rows::Counter => {
            let base = u64::from_le_bytes(common[..8].try_into().unwrap()) >> 20;
            ((base + i as u64).to_be_bytes().to_vec(), random.bytes(4))
        }
        Rows::Identifier => (random.bytes(16), random.bytes(8)),
        Rows::Tiny => ((i as u16).to_be_bytes().to_vec(), Vec::new()),
        Rows::Text => {
            let len = 40 + random.below(41);
            let key = (0..len).map(|_| b'a' + random.below(26) as u8).collect();
            let len = random.below(41);
            (key, random.bytes(len))
        }
        Rows::Shared => (
            [&common[..200], &random.bytes(16)].concat(),
            random.bytes(16),
        ),
        Rows::Deep => ([common, &random.bytes(16)].concat(), random.bytes(16)),
        Rows::Large => (random.bytes(16), random.bytes(9000)),
        Rows::Border if i == 0 => (vec![0], random.bytes(4)),
        Rows::Border => {
            let key = [&[1], &common[..8], &(i as u32).to_be_bytes()].concat();
            (key, random.bytes(4))
        }
    }
}

/// A block of canonical rows, its keys and its prefix-coded form.
struct Sample {
    keys: Vec<Vec<u8>>,
    bytes: Vec<u8>,
    prefixed: Vec<u8>,
}

impl Sample {
    fn first(&self) -> &[u8] {
        &self.keys[0]
    }

    fn last(&self) -> &[u8] {
        self.keys.last().unwrap()
    }
}

/// Canonical rows of at most `fill` bytes.
fn sample(kind: Rows, fill: usize, random: &mut Random) -> Sample {
    let common = random.bytes(1024);
    let mut rows = BTreeMap::new();
    let mut size = 0;
    for i in 0.. {
        let (key, value) = row(kind, &common, i, random);
        let len = ROW_HEADER + key.len() + value.len();
        if size + len > fill {
            break;
        }
        if let Entry::Vacant(entry) = rows.entry(key) {
            entry.insert(value);
            size += len;
        }
    }
    let mut bytes = Vec::with_capacity(size);
    for (key, value) in &rows {
        bytes.extend((key.len() as u16).to_le_bytes());
        bytes.extend((value.len() as u32).to_le_bytes());
        bytes.extend(key);
        bytes.extend(value);
    }
    let mut prefixed = Vec::new();
    prefix::encode_into(&bytes, &mut prefixed).unwrap();
    Sample {
        keys: rows.into_keys().collect(),
        bytes,
        prefixed,
    }
}

fn choose(rust: bool) {
    #[cfg(feature = "makoto-blocks")]
    blocks::REFERENCE.store(rust, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "makoto-blocks"))]
    let _ = rust;
}

fn decoded(sample: &Sample) -> RefCell<Decoded> {
    let mut decoded = Decoded::default();
    decoded.bytes.clone_from(&sample.bytes);
    Decoded::index_plain(
        &sample.bytes,
        sample.first(),
        sample.last(),
        &mut decoded.offsets,
    )
    .unwrap();
    RefCell::new(decoded)
}

/// A key in the block, or one between its first and last key.
fn probe(sample: &Sample, hit: bool, random: &mut Random) -> Vec<u8> {
    let keys = &sample.keys;
    if hit || keys.len() == 1 {
        return keys[random.below(keys.len())].clone();
    }
    loop {
        let mut key = keys[random.below(keys.len() - 1)].clone();
        let last = key.len() - 1;
        if random.below(2) == 0 {
            key.push(random.next() as u8);
        } else {
            key[last] = key[last].wrapping_add(1);
        }
        if *sample.first() < *key && *key < *sample.last() && keys.binary_search(&key).is_err() {
            return key;
        }
    }
}

/// Run every case whose name contains `only`.
pub fn run(only: &str) {
    use Rows::*;
    let shapes = [
        ("documents", Documents, BLOCK_TARGET),
        ("entries", Entries, BLOCK_TARGET),
        ("mixed", Mixed, BLOCK_TARGET),
        ("counter", Counter, BLOCK_TARGET),
        ("identifier", Identifier, BLOCK_TARGET),
        ("tiny", Tiny, BLOCK_TARGET),
        ("text", Text, BLOCK_TARGET),
        ("shared", Shared, BLOCK_TARGET),
        ("deep", Deep, BLOCK_TARGET),
        ("large", Large, BLOCK_TARGET),
        ("border", Border, BLOCK_TARGET),
        ("few", Entries, 400),
        ("one", Entries, 80),
    ];
    for (seed, (shape, kind, fill)) in shapes.into_iter().enumerate() {
        let wanted = |name: &str| only.is_empty() || name.contains(only);
        let operations = ["encode", "decode", "index", "heads", "find"];
        if !operations.iter().any(|op| {
            ["", "/", "-hit/", "-miss/", "-first/"]
                .iter()
                .any(|part| wanted(&format!("{op}{part}{shape}")))
        }) {
            continue;
        }
        let mut random = Random(0x6b61_7375 + seed as u64);
        // About a megabyte for each half of the inputs, at most 8,192 blocks.
        let count = 2 * (BLOCK_TARGET * 32 / fill).min(4096);
        let samples: Vec<_> = (0..count)
            .map(|_| sample(kind, fill, &mut random))
            .collect();
        let mean = |size: fn(&Sample) -> usize| samples.iter().map(size).sum::<usize>() / count;
        println!(
            "SHAPE {shape} blocks={count} mean_rows={} mean_bytes={} mean_prefixed={}",
            mean(|sample| sample.keys.len()),
            mean(|sample| sample.bytes.len()),
            mean(|sample| sample.prefixed.len()),
        );
        operations_on(shape, &samples, &wanted, &mut random);
    }
}

fn operations_on(
    shape: &str,
    samples: &[Sample],
    wanted: &dyn Fn(&str) -> bool,
    random: &mut Random,
) {
    let name = format!("encode/{shape}");
    if wanted(&name) {
        let encoded = RefCell::new(Vec::new());
        compare(&name, samples, 1, choose, |sample| {
            let mut encoded = encoded.borrow_mut();
            blocks::encode_into(&sample.bytes, &mut encoded).unwrap();
            encoded.len()
        });
    }
    let name = format!("decode/{shape}");
    if wanted(&name) {
        let buffers = RefCell::new((Vec::new(), Vec::new()));
        compare(&name, samples, 1, choose, |sample| {
            let (rows, offsets) = &mut *buffers.borrow_mut();
            let (first, last) = (sample.first(), sample.last());
            let raw = sample.bytes.len();
            blocks::decode_into(&sample.prefixed, raw, first, last, rows, offsets).unwrap();
            offsets.len()
        });
    }
    let name = format!("index/{shape}");
    if wanted(&name) {
        let offsets = RefCell::new(Vec::new());
        compare(&name, samples, 1, choose, |sample| {
            let mut offsets = offsets.borrow_mut();
            offsets.clear();
            Decoded::index_plain(&sample.bytes, sample.first(), sample.last(), &mut offsets)
                .unwrap();
            offsets.len()
        });
    }
    // A block with fewer rows is searched without heads.
    let indexed = samples.iter().all(|s| s.keys.len() >= 2 * HEAD_STRIDE);
    let name = format!("heads/{shape}");
    if indexed && wanted(&name) {
        let blocks: Vec<_> = samples.iter().map(decoded).collect();
        compare(&name, &blocks, 4, choose, |block| {
            let mut block = block.borrow_mut();
            block.build_heads();
            (block.shared, block.heads.len())
        });
    }
    if samples.iter().any(|s| s.keys.len() == 1) {
        return;
    }
    const PROBES: usize = 16 << 10;
    let half = samples.len() / 2;
    let blocks: Vec<_> = samples.iter().map(decoded).collect();
    for (label, hit, first) in [
        ("hit", true, false),
        ("miss", false, false),
        ("first", true, true),
    ] {
        let name = format!("find-{label}/{shape}");
        if !wanted(&name) || first && !indexed {
            continue;
        }
        // Each half of the probes reads its own half of the blocks.
        let probes: Vec<_> = (0..2 * PROBES)
            .map(|i| {
                let at = i / PROBES * half + random.below(half);
                (at, probe(&samples[at], hit, random))
            })
            .collect();
        for block in &blocks {
            let block = &mut *block.borrow_mut();
            block.point_reads = 0;
            block.heads = Box::default();
            block.shared = 0;
            if !first && indexed {
                block.point_reads = INDEX_AFTER_READS;
                block.build_heads();
            }
        }
        compare(&name, &probes, 1, choose, |(at, key)| {
            let mut block = blocks[*at].borrow_mut();
            if first {
                block.point_reads = 0;
            }
            block.find(key)
        });
    }
}
