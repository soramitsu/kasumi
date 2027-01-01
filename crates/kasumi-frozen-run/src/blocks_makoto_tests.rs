// Differential tests of `makoto/blocks`. Each call of the binding compares its
// result with the Rust reference (see `blocks_makoto_shadow.rs`).
use super::*;
use std::collections::{BTreeMap, BTreeSet};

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

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    /// Few distinct bytes give long shared prefixes and keys that extend others.
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let alphabet = [0, 1, 127, 128, 255, self.next() as u8];
        let varied = self.one_in(3);
        (0..len)
            .map(|_| {
                if varied {
                    self.next() as u8
                } else {
                    alphabet[self.below(6)]
                }
            })
            .collect()
    }
}

/// Runs of the randomized tests. `KASUMI_MAKOTO_BLOCKS` sets a longer campaign.
fn blocks_to_try(default: usize) -> usize {
    std::env::var("KASUMI_MAKOTO_BLOCKS").map_or(default, |n| n.parse().unwrap())
}

type Row = (Vec<u8>, Vec<u8>);

fn plain(rows: &[Row]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (key, value) in rows {
        bytes.extend((key.len() as u16).to_le_bytes());
        bytes.extend((value.len() as u32).to_le_bytes());
        bytes.extend(key);
        bytes.extend(value);
    }
    bytes
}

fn shared(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// The coded form of the rows, where each key copies what `copied` says, given
/// the number of bytes that it could copy.
fn coded(rows: &[Row], mut copied: impl FnMut(usize) -> usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut previous: &[u8] = &[];
    for (key, value) in rows {
        let copied = copied(shared(previous, key));
        bytes.extend((copied as u16).to_le_bytes());
        bytes.extend(((key.len() - copied) as u16).to_le_bytes());
        bytes.extend((value.len() as u32).to_le_bytes());
        bytes.extend(&key[copied..]);
        bytes.extend(value);
        previous = key;
    }
    bytes
}

/// Strictly ordered rows of at most `BLOCK_TARGET` bytes.
fn random_rows(random: &mut Random) -> Vec<Row> {
    let target = [1, 2, 7, 8, 15, 16, 17, 40, 200, 6000][random.below(10)];
    let mut width = [2, 8, 17, 40, 70, 300][random.below(6)];
    let mut most = [0, 1, 9, 65, 700][random.below(5)];
    let mut len = [0, 3, 8, 30, 64, 260][random.below(6)];
    if target == 6000 && random.one_in(3) {
        (width, most, len) = (1, 0, 0);
    }
    let common = random.bytes(len);
    let mut rows = BTreeMap::new();
    let mut size = 0;
    for _ in 0..target {
        let mut key = if random.one_in(12) {
            Vec::new()
        } else {
            common.clone()
        };
        let len = if random.one_in(400) {
            MAX_KEY - key.len()
        } else {
            random.below(width + 1)
        };
        key.extend(random.bytes(len));
        if target == 6000 {
            // Enough distinct keys to fill the block with short rows.
            key.extend((random.next() as u16).to_be_bytes());
            key.truncate(MAX_KEY);
        }
        let len = if random.one_in(400) {
            9000
        } else {
            random.below(most + 1)
        };
        let value = random.bytes(len);
        size += ROW_HEADER + key.len() + value.len();
        if size > BLOCK_TARGET {
            break;
        }
        rows.insert(key, value);
    }
    rows.into_iter().collect()
}

/// Keys of the block, keys next to them, and others.
fn probes(rows: &[Row], random: &mut Random) -> Vec<Vec<u8>> {
    let mut probes: Vec<_> = rows
        .iter()
        .step_by(1 + rows.len() / 40)
        .map(|r| r.0.clone())
        .collect();
    for _ in 0..24 {
        let mut key = rows[random.below(rows.len())].0.clone();
        match random.below(5) {
            0 => drop(key.pop()),
            1 => key.push(0),
            2 | 3 if !key.is_empty() => {
                let i = random.below(key.len());
                key[i] = [key[i].wrapping_add(1), random.next() as u8][random.below(2)];
            }
            _ => {
                let len = random.below(20);
                key = random.bytes(len);
            }
        }
        probes.push(key);
    }
    probes
}

/// Reads of a decoded block with and without the heads.
fn search(bytes: &[u8], offsets: &[u16], rows: &[Row], random: &mut Random) {
    let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
    let mut block = Decoded {
        bytes: bytes.to_vec(),
        offsets: offsets.to_vec(),
        ..Decoded::default()
    };
    for (i, key) in probes(rows, random).iter().enumerate() {
        if i == 12 {
            block.point_reads = INDEX_AFTER_READS;
            block.build_heads();
        }
        // The directory routes no other key into the block.
        if first <= key && key <= last {
            let found = block.find(key);
            if rows.len() > 1 {
                assert_eq!(
                    found.is_some(),
                    rows.binary_search_by(|row| row.0.cmp(key)).is_ok()
                );
            }
            if let Some(at) = found.filter(|_| rows.len() > 1) {
                assert_eq!(block.row(at).0, key);
            }
        }
    }
}

fn message(result: io::Result<()>) -> String {
    result.map_or_else(|error| error.to_string(), |()| "accepted".to_owned())
}

#[test]
fn random_blocks_round_trip_like_the_reference() {
    shadow::CALLS.set([0; 5]);
    let mut random = Random(0x626c_6f63);
    let (mut most, mut largest) = (0, 0);
    for _ in 0..blocks_to_try(3_000) {
        let rows = random_rows(&mut random);
        let (first, last) = (&rows[0].0[..], &rows[rows.len() - 1].0[..]);
        let bytes = plain(&rows);
        let mut encoded = Vec::new();
        blocks::encode_into(&bytes, &mut encoded).unwrap();
        assert!(encoded == coded(&rows, |common| common));
        let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
        blocks::decode_into(
            &encoded,
            bytes.len(),
            first,
            last,
            &mut decoded,
            &mut offsets,
        )
        .unwrap();
        assert!(decoded == bytes);
        // A writer can copy less than it could.
        let shorter = coded(&rows, |common| random.below(common + 1));
        blocks::decode_into(
            &shorter,
            bytes.len(),
            first,
            last,
            &mut decoded,
            &mut offsets,
        )
        .unwrap();
        assert!(decoded == bytes);
        let mut starts = Vec::new();
        Decoded::index_plain(&bytes, first, last, &mut starts).unwrap();
        assert_eq!(starts, offsets);
        search(&bytes, &offsets, &rows, &mut random);
        // Makoto answers for every accepted block instead of leaving it to Rust.
        let (shared, heads) = blocks::heads(&bytes, &offsets).unwrap();
        for (heads, shared) in [(&[][..], 0), (&heads[..], shared)] {
            assert!(blocks::find(&bytes, &offsets, heads, shared, last).is_some());
        }
        most = most.max(rows.len());
        largest = largest.max(bytes.len());
    }
    assert!(
        most > 1500 && largest > BLOCK_TARGET - 100,
        "{most} {largest}"
    );
    let calls = shadow::CALLS.get();
    println!("compared calls {calls:?}");
    let blocks = blocks_to_try(3_000) as u64;
    assert_eq!(calls[..3], [blocks, 2 * blocks, blocks]);
}

/// Changes one length, one key byte or the end of the block. `at` holds the
/// start of each row, `coded` says which header the rows have.
fn corrupt(bytes: &mut Vec<u8>, at: &[usize], coded: bool, random: &mut Random) {
    if bytes.is_empty() {
        return;
    }
    let row = at[random.below(at.len())].min(bytes.len() - 1);
    let set = |bytes: &mut Vec<u8>, at: usize, value: &[u8]| {
        if let Some(field) = bytes.get_mut(at..at + value.len()) {
            field.copy_from_slice(value);
        }
    };
    let short = [0, 1, 2, 60, 4095, 4096, 4097, 0xffff, random.next() as u16][random.below(9)];
    let long = [
        0,
        1,
        MAX_VALUE as u32,
        MAX_VALUE as u32 + 1,
        u32::MAX,
        random.below(400) as u32,
        random.next() as u32,
    ][random.below(7)];
    match random.below(9) {
        0 => set(bytes, row, &short.to_le_bytes()),
        1 if coded => set(bytes, row + 2, &short.to_le_bytes()),
        1 | 2 => set(bytes, row + if coded { 4 } else { 2 }, &long.to_le_bytes()),
        3 => {
            let i = random.below(bytes.len());
            bytes[i] ^= 1 << random.below(8);
        }
        4 => {
            // One more or one less than a length that was right.
            let i = row + 2 * random.below(2 + usize::from(coded));
            if let Some(byte) = bytes.get_mut(i) {
                *byte = [byte.wrapping_add(1), byte.wrapping_sub(1)][random.below(2)];
            }
        }
        5 => bytes.truncate(random.below(bytes.len() + 1)),
        6 => {
            let len = 1 + random.below(12);
            let more = random.bytes(len);
            bytes.extend(more);
        }
        7 => {
            // Repeat a row, so that two keys are equal.
            let next = at
                .iter()
                .find(|&&next| next > row)
                .map_or(bytes.len(), |&next| next);
            let copy = bytes[row..next.min(bytes.len())].to_vec();
            let next = next.min(bytes.len());
            bytes.splice(next..next, copy);
        }
        _ => {
            let from = random.below(bytes.len());
            for i in from..bytes.len().min(from + 1 + random.below(8)) {
                bytes[i] = random.next() as u8;
            }
        }
    }
}

/// A key like `key`, mostly the same.
fn boundary(key: &[u8], random: &mut Random) -> Vec<u8> {
    let mut key = key.to_vec();
    match random.below(24) {
        0 => key.push(0),
        1 => drop(key.pop()),
        2 if !key.is_empty() => {
            let i = random.below(key.len());
            key[i] ^= 1;
        }
        3 => key.clear(),
        _ => {}
    }
    key
}

#[test]
fn damaged_blocks_fail_like_the_reference() {
    shadow::CALLS.set([0; 5]);
    let mut random = Random(0x6261_6462);
    let mut messages = [const { BTreeMap::new() }; 3];
    for _ in 0..blocks_to_try(3_000) {
        let rows = random_rows(&mut random);
        let original = plain(&rows);
        let mut starts = Vec::new();
        Decoded::index_plain(&original, &rows[0].0, &rows[rows.len() - 1].0, &mut starts).unwrap();
        let starts: Vec<_> = starts.into_iter().map(usize::from).collect();
        let copied = coded(&rows, |common| common);
        let coded_starts: Vec<_> = (0..rows.len())
            .map(|i| coded(&rows[..i], |common| common).len())
            .take(40)
            .collect();
        for _ in 0..16 {
            let mut bytes = original.clone();
            let mut input = copied.clone();
            for _ in 0..random.below(3) {
                corrupt(&mut bytes, &starts, false, &mut random);
                corrupt(&mut input, &coded_starts, true, &mut random);
            }
            let first = boundary(&rows[0].0, &mut random);
            let last = boundary(&rows[rows.len() - 1].0, &mut random);
            // The slices end where their allocations do.
            bytes.shrink_to_fit();
            input.shrink_to_fit();
            let raw = match random.below(8) {
                0 => original.len() - 1,
                1 => (original.len() + 1).min(BLOCK_TARGET),
                2 => random.below(BLOCK_TARGET + 1),
                _ => original.len(),
            };
            let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
            let results = [
                blocks::encode_into(&bytes, &mut Vec::new()),
                blocks::decode_into(&input, raw, &first, &last, &mut decoded, &mut offsets),
                Decoded::index_plain(&bytes, &first, &last, &mut Vec::new()),
            ];
            for (messages, result) in messages.iter_mut().zip(results) {
                *messages.entry(message(result)).or_insert(0u64) += 1;
            }
        }
    }
    println!("outcomes {messages:#?}");
    let calls = shadow::CALLS.get();
    println!("compared calls {calls:?}");
    // Rust answered for none of them, damaged or not.
    let blocks = blocks_to_try(3_000) as u64;
    assert_eq!(calls, [16 * blocks, 16 * blocks, 17 * blocks, 0, 0]);
    // Accepted blocks and every message of the reference.
    assert_eq!(messages.map(|messages| messages.len()), [3, 7, 6]);
}

/// The first of two faults decides the message, at every pair of places.
#[test]
fn the_first_of_two_faults_names_the_error() {
    let rows: Vec<Row> = (0..6u8).map(|i| (vec![b'k', i, i], vec![i; 3])).collect();
    let (first, last) = (&rows[0].0, &rows[5].0);
    let raw = plain(&rows).len();
    let faults = |row: usize| -> Vec<(usize, Vec<u8>)> {
        let at = coded(&rows[..row], |common| common).len();
        let mut faults = vec![
            (at, 9u16.to_le_bytes().to_vec()),
            (at, 0u16.to_le_bytes().to_vec()),
            (at + 2, 4097u16.to_le_bytes().to_vec()),
            (at + 4, (MAX_VALUE as u32 + 1).to_le_bytes().to_vec()),
            (at + 4, (MAX_VALUE as u32).to_le_bytes().to_vec()),
            (at + 4, 30u32.to_le_bytes().to_vec()),
            (at + 4, 2u32.to_le_bytes().to_vec()),
        ];
        faults.push((at + 8, vec![0]));
        faults
    };
    let mut messages = BTreeSet::new();
    for a in 0..6 {
        for b in 0..6 {
            for (at, value) in faults(a) {
                for (also, other) in faults(b) {
                    for raw in [raw - 20, raw, raw + 20] {
                        let mut input = coded(&rows, |common| common);
                        input[also..also + other.len()].copy_from_slice(&other);
                        input[at..at + value.len()].copy_from_slice(&value);
                        let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
                        messages.insert(message(blocks::decode_into(
                            &input,
                            raw,
                            first,
                            last,
                            &mut decoded,
                            &mut offsets,
                        )));
                    }
                }
            }
        }
    }
    assert!(messages.len() >= 5, "{messages:?}");
}

#[test]
fn every_cut_of_a_block_fails_like_the_reference() {
    let mut random = Random(0x6375_7473);
    for _ in 0..12 {
        let mut rows = random_rows(&mut random);
        while plain(&rows).len() > 700 && rows.len() > 1 {
            rows.truncate(rows.len() / 2);
        }
        let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
        let bytes = plain(&rows);
        let input = coded(&rows, |common| common);
        for cut in 0..=bytes.len().min(2_000) {
            let bytes = bytes[..cut].to_vec();
            let _ = blocks::encode_into(&bytes, &mut Vec::new());
            let _ = Decoded::index_plain(&bytes, first, last, &mut Vec::new());
        }
        for cut in 0..=input.len().min(2_000) {
            let input = input[..cut].to_vec();
            let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
            let _ =
                blocks::decode_into(&input, bytes.len(), first, last, &mut decoded, &mut offsets);
        }
    }
}

/// Every length around the wide moves and the comparisons in words, with the
/// block ending at the row or behind another one.
#[test]
fn every_short_length_of_copies_and_prefixes() {
    let mut random = Random(0x6c65_6e73);
    let bytes: Vec<u8> = (0..400).map(|_| random.next() as u8).collect();
    for common in 0..=80 {
        for tail in [1, 2, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 90] {
            for value in [0, 1, 14, 15, 16, 17, 47, 48, 49, 63, 64, 65] {
                let mut low = bytes[..common + tail].to_vec();
                let mut high = low.clone();
                low[common] = 3;
                high[common] = 4;
                let mut rows = vec![
                    (low, bytes[..value].to_vec()),
                    (high, bytes[..value].to_vec()),
                ];
                if value % 2 == 1 {
                    rows.push((vec![255; 3], bytes[..200].to_vec()));
                }
                let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
                let raw = plain(&rows);
                let mut encoded = Vec::new();
                blocks::encode_into(&raw, &mut encoded).unwrap();
                encoded.shrink_to_fit();
                let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
                blocks::decode_into(&encoded, raw.len(), first, last, &mut decoded, &mut offsets)
                    .unwrap();
                assert!(decoded == raw);
                Decoded::index_plain(&raw, first, last, &mut Vec::new()).unwrap();
            }
        }
    }
}

/// The largest keys and blocks, and one byte more.
#[test]
fn boundary_sizes_match_the_reference() {
    let index = |rows: &[Row]| {
        let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
        message(Decoded::index_plain(
            &plain(rows),
            first,
            last,
            &mut Vec::new(),
        ))
    };
    let round = |rows: &[Row]| {
        let raw = plain(rows);
        let mut encoded = Vec::new();
        blocks::encode_into(&raw, &mut encoded)?;
        let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
        let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
        blocks::decode_into(&encoded, raw.len(), first, last, &mut decoded, &mut offsets)?;
        assert!(decoded == raw);
        assert_eq!(offsets.len(), rows.len());
        io::Result::Ok(())
    };
    // The lengths of keys, with the longest prefixes that a row can copy.
    for (len, outcome) in [
        (MAX_KEY - 1, "accepted"),
        (MAX_KEY, "accepted"),
        (MAX_KEY + 1, "sorted-run row exceeds limits"),
    ] {
        let key = |end| [&vec![7; len - 1][..], &[end]].concat();
        let rows: Vec<Row> = (1..=7).map(|end| (key(end), vec![end])).collect();
        assert_eq!(index(&rows), outcome);
        assert_eq!(message(round(&rows)), outcome);
        assert_eq!(index(&[(Vec::new(), Vec::new()), rows[0].clone()]), outcome);
    }
    // One row and two rows that fill the block, and the empty key and value.
    round(&[(Vec::new(), Vec::new())]).unwrap();
    assert_eq!(index(&[(Vec::new(), Vec::new())]), "accepted");
    round(&[(vec![1], vec![2; BLOCK_TARGET - ROW_HEADER - 1])]).unwrap();
    round(&[
        (vec![1], vec![2; BLOCK_TARGET - 20]),
        (vec![2; 6], vec![0; 1]),
    ])
    .unwrap();
    // The most rows of a block.
    let rows: Vec<Row> = (0..4096u16)
        .map(|i| (i.to_be_bytes().to_vec(), Vec::new()))
        .collect();
    assert_eq!(plain(&rows).len(), BLOCK_TARGET);
    round(&rows).unwrap();
    assert_eq!(index(&rows), "accepted");
    let mut offsets = Vec::new();
    Decoded::index_plain(&plain(&rows), &rows[0].0, &rows[4095].0, &mut offsets).unwrap();
    search(&plain(&rows), &offsets, &rows, &mut Random(5));
    // An oversized block holds one row of any size.
    for len in [BLOCK_TARGET, 65_535, 65_536, 1 << 20, MAX_VALUE] {
        let row = (vec![5; 40], vec![1; len]);
        assert_eq!(index(std::slice::from_ref(&row)), "accepted");
        blocks::encode_into(&plain(std::slice::from_ref(&row)), &mut Vec::new()).unwrap();
        let more = "oversized sorted-run block must contain one row";
        assert_eq!(index(&[row.clone(), (vec![6], vec![])]), more);
        assert_eq!(index(&[row, (vec![4], vec![])]), more);
    }
    let huge = plain(&[(vec![5; 40], vec![1; MAX_VALUE + 1])]);
    let result = Decoded::index_plain(&huge, &[5; 40], &[5; 40], &mut Vec::new());
    assert_eq!(message(result), "sorted-run row exceeds limits");
    // Nothing at all.
    assert_eq!(
        message(Decoded::index_plain(&[], &[], &[], &mut Vec::new())),
        "sorted-run last boundary differs"
    );
    blocks::encode_into(&[], &mut vec![1]).unwrap();
    for (raw, outcome) in [
        (0, "sorted-run last boundary differs"),
        (1, "sorted-run prefix expanded length differs"),
    ] {
        let result = blocks::decode_into(&[], raw, &[], &[], &mut vec![1], &mut vec![1]);
        assert_eq!(message(result), outcome);
    }
}

/// Blocks behind the limits of the Makoto functions run the reference.
#[test]
fn larger_inputs_than_the_functions_accept_run_the_reference() {
    // More coded bytes than 64 MiB cannot come from a directory.
    let row = |byte| (vec![byte], vec![0; MAX_VALUE]);
    let rows = plain(&[row(1), row(2), row(3)]);
    let mut encoded = Vec::new();
    blocks::encode_into(&rows, &mut encoded).unwrap();
    assert_eq!(encoded.len(), rows.len() + 6);
    let result = Decoded::index_plain(&rows, &[1], &[3], &mut Vec::new());
    assert_eq!(
        message(result),
        "oversized sorted-run block must contain one row"
    );
}

/// All pairs of short keys, with every legal number of copied bytes.
#[test]
fn all_pairs_of_short_keys_decode_like_the_reference() {
    let mut keys = vec![Vec::new()];
    for len in 1..=3u32 {
        for i in 0..3usize.pow(len) {
            keys.push(
                (0..len)
                    .map(|d| [0, 1, 255][i / 3usize.pow(d) % 3])
                    .collect(),
            );
        }
    }
    shadow::CALLS.set([0; 5]);
    for low in &keys {
        for high in &keys {
            let rows = [(low.clone(), vec![9]), (high.clone(), vec![8, 7])];
            let raw = plain(&rows);
            let ordered = low < high;
            assert_eq!(
                Decoded::index_plain(&raw, low, high, &mut Vec::new()).is_ok(),
                ordered
            );
            for copied in 0..=shared(low, high) {
                let mut first = true;
                let input = coded(&rows, |_| {
                    if std::mem::take(&mut first) {
                        0
                    } else {
                        copied
                    }
                });
                let (mut decoded, mut offsets) = (Vec::new(), Vec::new());
                let result =
                    blocks::decode_into(&input, raw.len(), low, high, &mut decoded, &mut offsets);
                assert_eq!(result.is_ok(), ordered);
                assert!(!ordered || decoded == raw);
            }
        }
    }
    println!("compared calls {:?}", shadow::CALLS.get());
}

/// A search that never sees such a block in production must still stay in the
/// slices that it receives and answer only with a row that has the key.
#[test]
fn searches_of_damaged_blocks_stay_in_bounds() {
    shadow::DAMAGED.set(true);
    let mut random = Random(0x6f6f_6273);
    let mut answers = [0u64; 3];
    for _ in 0..blocks_to_try(3_000) {
        let rows = random_rows(&mut random);
        let mut bytes = plain(&rows);
        let mut offsets = Vec::new();
        Decoded::index_plain(&bytes, &rows[0].0, &rows[rows.len() - 1].0, &mut offsets).unwrap();
        let starts: Vec<_> = offsets.iter().map(|&at| usize::from(at)).collect();
        for _ in 0..random.below(4) {
            corrupt(&mut bytes, &starts, false, &mut random);
        }
        for _ in 0..random.below(3) {
            let i = random.below(offsets.len());
            offsets[i] = random.next() as u16;
        }
        offsets.truncate(random.below(4 * offsets.len()));
        bytes.shrink_to_fit();
        offsets.shrink_to_fit();
        let (common, heads) = match blocks::heads(&bytes, &offsets) {
            Some(built) => built,
            None => {
                let len = random.below(offsets.len() + 3);
                (
                    random.below(9) as u16,
                    (0..len).map(|_| random.next() as u32).collect(),
                )
            }
        };
        for key in probes(&rows, &mut random) {
            for (heads, common) in [(&heads[..], common), (&[], 0)] {
                match blocks::find(&bytes, &offsets, heads, common, &key) {
                    Some(Some(at)) => {
                        answers[0] += 1;
                        assert!(offsets.contains(&at));
                        let at = usize::from(at);
                        let len =
                            usize::from(u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()));
                        let held = &bytes[at + ROW_HEADER..at + ROW_HEADER + len];
                        assert_eq!(held[usize::from(common)..], key[usize::from(common)..]);
                    }
                    Some(None) => answers[1] += 1,
                    None => answers[2] += 1,
                }
            }
        }
    }
    shadow::DAMAGED.set(false);
    println!("found, absent, damaged {answers:?}");
    assert!(answers.iter().all(|&n| n > 0), "{answers:?}");
}
