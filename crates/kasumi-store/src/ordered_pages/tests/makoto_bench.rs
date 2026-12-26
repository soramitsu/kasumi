//! Time the generated page decoder against the Rust decoder in one process.
//! benchmarks/makoto-port/pages.md describes the cases and the commands.
use super::*;
use crate::ordered_pages::makoto_tests::{TREE, child, inline, overflow, page};
use crate::paired_bench::{compare, with_rust};
use std::time::Instant;

type Sample = (Vec<u8>, PageRef);

/// Pages of one shape. Keys are strictly increasing decimal numbers of eight
/// digits after a common prefix.
fn pages(
    entries: usize,
    prefix: usize,
    mut entry: impl FnMut(usize, &[u8]) -> Vec<u8>,
    level: u8,
) -> Vec<Sample> {
    (0..64)
        .map(|number| {
            let entries: Vec<_> = (0..entries)
                .map(|i| {
                    let mut key = vec![b'p'; prefix];
                    let id = number * 1_000_003 + i * (1 + number % 9);
                    key.extend_from_slice(format!("{id:08}").as_bytes());
                    entry(number + i, &key)
                })
                .collect();
            page(level, &entries)
        })
        .collect()
}

fn leaves(entries: usize, prefix: usize, value: usize) -> Vec<Sample> {
    pages(entries, prefix, |_, key| inline(key, value), 0)
}
fn branches(entries: usize, prefix: usize) -> Vec<Sample> {
    pages(entries, prefix, |i, key| child(key, 1 + i as u64, 100), 1)
}

/// Realistic variety: value lengths and kinds change from entry to entry and
/// the number of entries and the prefix change from page to page.
fn mixed_leaves() -> Vec<Sample> {
    let mut rng = Rng(0x6d69786564);
    (0..64)
        .map(|_| {
            let (count, prefix) = (20 + rng.below(100), rng.below(40) as usize);
            let entries: Vec<_> = (0..count)
                .map(|i| {
                    let mut key = vec![b'p'; prefix];
                    key.extend_from_slice(format!("{:06}", i * 37).as_bytes());
                    key.extend((0..rng.below(9)).map(|_| b'x'));
                    match rng.below(10) {
                        0 => overflow(&key, 4_000 + rng.below(90_000)),
                        _ => inline(&key, rng.below(200) as usize),
                    }
                })
                .collect();
            page(0, &entries)
        })
        .collect()
}

fn shapes() -> Vec<(&'static str, Vec<Sample>)> {
    vec![
        ("leaf1", leaves(1, 12, 100)),
        ("leaf8", leaves(8, 12, 100)),
        ("leaf32", leaves(32, 12, 100)),
        ("leaf128_p0", leaves(128, 0, 40)),
        ("leaf128_p12", leaves(128, 12, 40)),
        ("leaf128_p28", leaves(128, 28, 40)),
        ("leaf128_p60", leaves(128, 60, 40)),
        ("leaf64_p200", leaves(64, 200, 40)),
        ("leaf24_p1016", leaves(24, 1016, 40)),
        ("leaf15_v2048", leaves(15, 12, 2048)),
        (
            "leaf_overflow",
            pages(128, 12, |_, key| overflow(key, 4096), 0),
        ),
        ("leaf_mixed", mixed_leaves()),
        ("branch2", branches(2, 12)),
        ("branch128_p12", branches(128, 12)),
        ("branch128_p28", branches(128, 28)),
        ("branch128_p120", branches(128, 120)),
    ]
}

/// Repeat until one batch takes about three milliseconds.
fn repeats<T, U>(cases: &[T], run: impl Fn(&T) -> U) -> usize {
    let start = Instant::now();
    for _ in 0..4 {
        for case in cases {
            std::hint::black_box(run(case));
        }
    }
    (12_000_000 / start.elapsed().as_nanos().max(1) as usize).clamp(1, 20_000)
}

fn parsers(name: &str, cases: &[Sample]) {
    let rust = |(bytes, expected): &Sample| Page::offsets(bytes, &TREE, expected).ok();
    let makoto = |(bytes, expected): &Sample| makoto::parse(bytes, &TREE, expected).ok();
    let repeats = repeats(cases, rust);
    compare(&format!("page_parse/{name}"), cases, repeats, makoto, rust);
}

fn decoders(name: &str, cases: &[Sample]) {
    let run = |use_rust: bool, (bytes, expected): &Sample| {
        with_rust(use_rust, || Page::decode(bytes, &TREE, expected))
            .ok()
            .map(|page| (page.offsets, page.count))
    };
    let repeats = repeats(cases, |case| run(true, case));
    compare(
        &format!("page_decode/{name}"),
        cases,
        repeats,
        |case| run(false, case),
        |case| run(true, case),
    );
}

/// The structural decoder alone. The SHA-256 check and the copy are excluded.
#[test]
#[ignore = "benchmark"]
fn bench_page_parse() {
    for (name, cases) in shapes() {
        parsers(name, &cases);
    }
}

/// The complete decoder. A cache miss pays all of it.
#[test]
#[ignore = "benchmark"]
fn bench_page_decode() {
    for (name, cases) in shapes() {
        decoders(name, &cases);
    }
}

/// Pages of every shape in turn, then pages refused at a chosen entry. The
/// refused pages carry their own hash, so only the structure is at fault.
#[test]
#[ignore = "benchmark"]
fn bench_page_workloads() {
    let shapes = shapes();
    let every: Vec<_> = (0..64)
        .flat_map(|i| shapes.iter().map(move |(_, cases)| cases[i].clone()))
        .collect();
    parsers("all_shapes", &every);
    decoders("all_shapes", &every);
    for (at, name) in [(0, "first"), (64, "middle"), (127, "last")] {
        for (kind, base) in [("tag", leaves(128, 12, 40)), ("key", leaves(128, 12, 40))] {
            let refused: Vec<_> = base
                .into_iter()
                .map(|(mut bytes, mut expected)| {
                    let entry = HEADER_BYTES + at * (2 + 20 + 5 + 40);
                    match kind {
                        "tag" => bytes[entry + 22] = 2,
                        // The key length exceeds its bound.
                        _ => bytes[entry] = 0xff,
                    }
                    expected.sha256 = Sha256::digest(&bytes).into();
                    let error = Page::offsets(&bytes, &TREE, &expected).unwrap_err();
                    let message = match kind {
                        "tag" => "invalid ordered value tag",
                        _ => "ordered page key exceeds bound",
                    };
                    assert_eq!(error.to_string(), message);
                    (bytes, expected)
                })
                .collect();
            parsers(&format!("refused_{kind}_{name}"), &refused);
            decoders(&format!("refused_{kind}_{name}"), &refused);
        }
    }
}

/// Reads through a tree without a page cache. Every page visited is a miss
/// that reads a row and decodes it.
fn reads(name: &str, reader: &TreeReader<'_>) {
    let mut rng = Rng(77);
    let points: Vec<_> = (0..256).map(|_| key(rng.below(ENTRIES))).collect();
    let point = |rust: bool, key: &Vec<u8>| {
        with_rust(rust, || {
            reader
                .with_value(key, MAX_VALUE_BYTES, |value| Ok(value.map(<[u8]>::len)))
                .unwrap()
        })
    };
    compare(
        &format!("{name}/point"),
        &points,
        repeats(&points, |key| point(true, key)),
        |key| point(false, key),
        |key| point(true, key),
    );
    for limit in [100, 5_000] {
        let starts: Vec<_> = points.iter().take(16).cloned().collect();
        let scan = |rust: bool, start: &Vec<u8>| {
            with_rust(rust, || {
                let start = Bound::Included(start.as_slice());
                let (rows, _) = reader.page(start, Direction::Forward, limit).unwrap();
                (rows.len(), rows.last().map(|row| row.0.clone()))
            })
        };
        compare(
            &format!("{name}/scan{limit}"),
            &starts,
            repeats(&starts, |start| scan(true, start)),
            |start| scan(false, start),
            |start| scan(true, start),
        );
    }
}

const ENTRIES: u64 = 20_000;

fn rows(tree: [u8; 16], memory: Arc<dyn NodeDiskMemoryAdmission>) -> (TreeRoot, Vec<WriteOp>) {
    let mut rng = Rng(41);
    let mut rows = Vec::new();
    let mut emit = |key: &[u8], value: &[u8]| -> Result<()> {
        rows.push(WriteOp::put(SPACE, key, value));
        Ok(())
    };
    let mut builder = BulkBuilder::new(tree, memory, &mut emit).unwrap();
    for n in 0..ENTRIES {
        let value = vec![n as u8; 20 + rng.below(200) as usize];
        builder.push(&key(n), &value).unwrap();
    }
    let root = builder.finish().unwrap();
    (root, rows)
}

/// The tree over rows in memory: hashing, decoding and searching only.
#[test]
#[ignore = "benchmark"]
fn bench_memory_tree() {
    let source = MemorySource::new();
    let (root, rows) = rows(TreeRoot::new_tree().tree, source.memory());
    source.apply(&rows);
    let reader = TreeReader::new(&source, SPACE, root, None).unwrap();
    reads("tree_memory", &reader);
}

/// The tree in an encrypted tenant store, read through a pinned view.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "benchmark"]
async fn bench_store_tree() -> Result<()> {
    let (_directory, scratch) = scratch();
    let stores = pair(FaultBackend::new(), scratch, true).await;
    let store = stores.application();
    let (root, rows) = rows(
        TreeRoot::new_tree().tree,
        PageSource::memory(store.as_ref()),
    );
    for (position, batch) in rows.chunks(64).enumerate() {
        stores.write_batch(
            batch,
            &[WriteOp::put(
                "position",
                b"applied",
                (position as u64).to_be_bytes(),
            )],
        )?;
    }
    let view = store.read_view()?;
    let reader = TreeReader::new(&view, SPACE, root, None)?;
    reads("tree_store", &reader);
    drop(reader);
    view.close()
}
