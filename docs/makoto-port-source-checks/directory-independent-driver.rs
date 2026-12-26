//! Differential check of the directory pages (milestone 55), written by the
//! independent checker. `off` is kasumi-kv without the feature, `on` is
//! kasumi-kv with it, `raw` is the generated C called without the binding, and
//! `oracle` is the checker's own reading of the format.
mod oracle;
use kasumi_kv_off::m55probe as off;
use kasumi_kv_on::m55probe as on;
use on::raw;
use std::collections::BTreeMap;

pub const GROUP: [u8; 16] = *b"\x00group\xffsixteen!!";
const SIZE: usize = 16384;

/// One of some values. The values may use the generator too.
macro_rules! one {
    ($random:ident, [$($value:expr),* $(,)?]) => {{
        let from = [$($value),*];
        from[$random.below(from.len())]
    }};
}

pub struct Random(u64);
impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

pub type Key = (String, Option<Vec<u8>>);
pub fn view(key: &Key) -> (&str, Option<&[u8]>) {
    (&key.0, key.1.as_deref())
}
pub fn encode(key: &Key) -> Vec<u8> {
    let row = key.1.as_deref().unwrap_or_default();
    let mut out = (key.0.len() as u16).to_le_bytes().to_vec();
    out.extend((row.len() as u16).to_le_bytes());
    out.push(u8::from(key.1.is_some()));
    out.extend(key.0.as_bytes());
    out.extend(row);
    out
}

/// Mismatches by phase, with the first few printed.
#[derive(Default)]
struct Report {
    counts: BTreeMap<String, u64>,
    bad: BTreeMap<String, u64>,
}
impl Report {
    fn count(&mut self, what: &str, n: u64) {
        *self.counts.entry(what.to_owned()).or_default() += n;
    }
    fn check<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, a: T, b: T, detail: impl Fn() -> String) {
        *self.counts.entry(what.to_owned()).or_default() += 1;
        if a != b {
            let bad = self.bad.entry(what.to_owned()).or_default();
            *bad += 1;
            if *bad <= 3 {
                let short = |v: &T| format!("{v:?}").chars().take(300).collect::<String>();
                println!("MISMATCH {what}: {} | {} | {}", short(&a), short(&b), detail());
            }
        }
    }
}

const MESSAGES: [&str; 16] = [
    "", "directory page digest differs", "directory page header is invalid",
    "directory page bounds are invalid", "directory key header is truncated",
    "directory key is invalid", "directory table name is not UTF-8",
    "directory value exceeds page", "directory page keys are not strictly ordered",
    "directory table value is noncanonical", "value location is out of bounds",
    "directory version exceeds its page", "directory page reference is invalid",
    "directory child is empty", "directory entry count overflows",
    "directory page totals differ",
];
fn status_of(error: &str) -> u64 {
    MESSAGES.iter().skip(1).position(|m| error.contains(&format!("Corrupt(\"{m}\")"))).map_or(99, |i| i as u64 + 1)
}

fn table(random: &mut Random) -> String {
    match random.below(12) {
        0 => "a".into(),
        1 => "ab".into(),
        2 => "orders".into(),
        3 => "ordersx".into(),
        4 => "tabelle-ü".into(),
        5 => "日本語".into(),
        6 => "x\u{10ffff}y".into(),
        7 => "\0".into(),
        8 => "\u{7f}\u{80}\u{7ff}\u{800}\u{d7ff}\u{e000}\u{ffff}\u{10000}".into(),
        9 => "t".repeat(1 + random.below(40)),
        10 => format!("shared-prefix-of-a-table-name-{}", random.below(3)),
        _ => (0..1 + random.below(20)).map(|_| one!(random, ['a', 'b', 'é', '√'])).collect(),
    }
}
fn row(random: &mut Random, style: usize) -> Vec<u8> {
    match style {
        0 => (0..random.below(4)).map(|_| one!(random, [0u8, 1, 0x7f, 0x80, 0xff])).collect(),
        1 => (random.next() % 5000).to_be_bytes().to_vec(),
        2 => (0..16).map(|_| random.next() as u8).collect(),
        3 => {
            // Shared prefixes around the block sizes of the compiled loops.
            let n = one!(random, [7usize, 8, 9, 15, 16, 17, 24, 31, 32, 33, 40, 63, 64, 65]);
            let mut row = vec![0x55; n];
            row.extend((0..random.below(10)).map(|_| random.next() as u8 & 3));
            if random.chance(3) {
                let at = random.below(row.len());
                row[at] ^= 1 << random.below(8);
            }
            row
        }
        4 => vec![0xff; random.below(300)],
        _ => {
            let n = one!(random, [100usize, 1000, 4000, 4095, 4096]);
            let mut row = vec![7; n - random.below(3)];
            let at = random.below(row.len());
            row[at] = random.next() as u8;
            row
        }
    }
}

pub struct Built {
    pub bytes: Vec<u8>,
    pub keys: Vec<Key>,
    pub at: Vec<usize>,
    pub counts: Vec<u64>,
    pub level: u8,
    pub generation: u64,
    pub used: usize,
}

/// Write the header for `count` entries that end at `used`.
pub fn header(bytes: &mut [u8], generation: u64, level: u8, count: usize, used: usize, entries: u64) {
    bytes[..16].copy_from_slice(b"KASUMI-KVDIR0002");
    bytes[16..20].copy_from_slice(&2u32.to_le_bytes());
    bytes[20..36].copy_from_slice(&GROUP);
    bytes[36..44].copy_from_slice(&generation.to_le_bytes());
    bytes[44] = level;
    bytes[45] = 0;
    bytes[46..48].copy_from_slice(&(count as u16).to_le_bytes());
    bytes[48..52].copy_from_slice(&(used as u32).to_le_bytes());
    bytes[52..60].copy_from_slice(&entries.to_le_bytes());
}

fn leaf_value(random: &mut Random, row: bool, generation: u64) -> Vec<u8> {
    let version = one!(random, [1, generation, 1 + random.next() % generation]);
    let mut out = version.max(1).min(generation).to_le_bytes().to_vec();
    if row {
        let len = one!(random, [0u32, 1, 40 << 20, random.next() as u32 % (40 << 20)]);
        let most = (64u64 << 20) - u64::from(len);
        let offset = one!(random, [116, most, 116 + random.next() % (most - 115)]);
        out.extend((one!(random, [1, u64::MAX, random.next() | 1])).to_le_bytes());
        out.extend(offset.to_le_bytes());
        out.extend(len.to_le_bytes());
        out.extend((random.next() as u32).to_le_bytes());
    } else {
        out.extend([0; 24]);
    }
    out
}

fn build(random: &mut Random) -> Built {
    let leaf = random.chance(2);
    let level = if leaf { 0 } else { one!(random, [1u8, 1, 2, 47]) };
    let width = if leaf { 32 } else { 56 };
    let generation = one!(random, [1u64, 2, 1000, u64::MAX, u64::MAX - 1]);
    let aim = one!(random, [1usize, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 18, 19, 20, 33, 64, 100, 200, 500, 500, 500]);
    let style = one!(random, [0usize, 1, 1, 2, 2, 3, 3, 3, 4, 5, 9]);
    let names = if random.chance(3) { 60 } else { 3 };
    let tables: Vec<String> = (0..1 + random.below(names)).map(|_| table(random)).collect();
    let mut set = std::collections::BTreeSet::new();
    let mut bytes_left = SIZE - 64;
    for _ in 0..aim * 3 {
        if set.len() == aim {
            break;
        }
        let name = if random.chance(200) { "m".repeat(one!(random, [1023usize, 1024])) } else { random.pick(&tables).clone() };
        let key: Key = if random.chance(12) {
            (name, None)
        } else {
            let style = if style == 9 { random.below(6) } else { style };
            (name, Some(row(random, style)))
        };
        let need = 5 + key.0.len() + key.1.as_ref().map_or(0, Vec::len) + width;
        if need <= bytes_left && !set.contains(&key) {
            bytes_left -= need;
            set.insert(key);
        }
    }
    let mut keys: Vec<Key> = set.into_iter().collect();
    // Fill some pages to the last byte with a longer final row.
    if random.chance(4) && let Some((_, Some(row))) = keys.last_mut() {
        let more = bytes_left.min(4096 - row.len());
        row.extend(vec![0xfe; more]);
        bytes_left -= more;
    }
    let _ = bytes_left;
    let mut bytes = vec![0; SIZE];
    let (mut at, mut starts, mut counts) = (64, Vec::new(), Vec::new());
    let huge = random.chance(6);
    let mut left = u64::MAX;
    for (i, key) in keys.iter().enumerate() {
        let encoded = encode(key);
        starts.push(at);
        bytes[at..at + encoded.len()].copy_from_slice(&encoded);
        at += encoded.len();
        let value = if leaf {
            counts.push(1);
            leaf_value(random, key.1.is_some(), generation)
        } else {
            let after = (keys.len() - i - 1) as u64;
            let count = if huge && after == 0 { left } else if huge { 1 + random.next() % ((left - after) / 2) } else { 1 + random.next() % 300 };
            left -= count;
            counts.push(count);
            let mut value = (one!(random, [1, u64::MAX - 1, 5])).to_le_bytes().to_vec();
            value.extend((one!(random, [0, u64::MAX - 1, 7])).to_le_bytes());
            value.extend((0..32).map(|_| random.next() as u8));
            value.extend(count.to_le_bytes());
            value
        };
        bytes[at..at + width].copy_from_slice(&value);
        at += width;
    }
    header(&mut bytes, generation, level, keys.len(), at, counts.iter().sum());
    Built { bytes, keys, at: starts, counts, level, generation, used: at }
}

/// Keys around the stored ones.
fn probes(random: &mut Random, page: &Built, most: usize) -> Vec<Key> {
    let mut out: Vec<Key> = vec![
        ("\0".into(), None),
        ("a".into(), Some(vec![])),
        ("\u{10ffff}".repeat(200), Some(vec![0xff; 4096])),
        ("zz".into(), None),
    ];
    let n = page.keys.len();
    let step = (n / most.max(1)).max(1);
    let from = random.below(step);
    let mut chosen: Vec<usize> = (from..n).step_by(step).collect();
    chosen.extend([0, n - 1, n / 4, n / 2, 3 * n / 4, (n / 4).saturating_sub(1), (n / 2).saturating_sub(1), (3 * n / 4).saturating_sub(1)]);
    for i in chosen {
        let key = page.keys[i].clone();
        out.push((key.0.clone(), None));
        out.push((format!("{}\0", key.0), None));
        if let Some(row) = &key.1 {
            let mut above = row.clone();
            above.push(0);
            if above.len() <= 4096 {
                out.push((key.0.clone(), Some(above)));
            }
            let mut below = row.clone();
            match below.pop() {
                Some(b) if b > 0 => {
                    below.push(b - 1);
                    out.push((key.0.clone(), Some(below.clone())));
                    below.push(0xff);
                    if below.len() <= 4096 {
                        out.push((key.0.clone(), Some(below)));
                    }
                }
                Some(_) => out.push((key.0.clone(), Some(below))),
                None => {}
            }
            let mut flipped = row.clone();
            if !flipped.is_empty() {
                let at = random.below(flipped.len());
                flipped[at] ^= 1 << random.below(8);
                out.push((key.0.clone(), Some(flipped)));
            }
        }
        out.push(key);
    }
    for _ in 0..4 {
        let style = random.below(6);
        out.push((table(random), Some(row(random, style))));
    }
    out
}

/// An exact heap copy, so that a sanitizer sees any read outside of it.
fn exact(bytes: &[u8]) -> Box<[u8]> {
    bytes.to_vec().into_boxed_slice()
}

fn samples(f: &off::Fields) -> u64 {
    f[5] | f[6] << 16 | f[7] << 32 | f[8] << 48
}

/// All validators on one page of 16,384 bytes. Returns the common status.
fn validators(report: &mut Report, bytes: &[u8], group: [u8; 16], ceiling: u64, what: &str) -> u64 {
    let page = exact(bytes);
    let a = off::validate(&page, group, ceiling).map(|p| p.fields());
    let b = on::validate(&page, group, ceiling).map(|p| p.fields());
    let c = raw::validate(&page, &group, ceiling);
    let d = oracle::validate(&page, &group, ceiling);
    let rust = match &a {
        Ok(f) => samples(f),
        Err(e) => status_of(e),
    };
    report.check(&format!("{what}: feature off = feature on"), &a, &b, || format!("status {rust}"));
    report.check(&format!("{what}: Rust = C alone"), rust, c, String::new);
    report.check(&format!("{what}: Rust = own oracle"), rust, d, String::new);
    let status = if rust < 64 { rust } else { 0 };
    report.count(&format!("{what}: status {status:02}"), 1);
    status
}

fn searches(report: &mut Report, random: &mut Random, page: &Built, most: usize) {
    let bytes = exact(&page.bytes);
    let a = off::validate(&bytes, GROUP, page.generation).expect("off rejects a valid page");
    let Ok(b) = on::validate(&bytes, GROUP, page.generation) else {
        report.check("valid page accepted by feature on", 0, 1, String::new);
        return;
    };
    let sampled = samples(&a.fields());
    let n = page.keys.len();
    for probe in probes(random, page, most) {
        let row = exact(probe.1.as_deref().unwrap_or_default());
        let name = exact(probe.0.as_bytes());
        for exclusive in [false, true] {
            let below = page.keys.partition_point(|k| if exclusive { *k < probe } else { *k <= probe });
            let model = below.checked_sub(1).map(|i| (i, page.at[i], page.keys[i] == probe));
            let rust = a.floor(view(&probe), exclusive);
            report.check("floor: linear model = Rust", model, rust, || format!("{probe:?}"));
            report.check("floor: Rust = feature on", rust, b.floor(view(&probe), exclusive), || format!("{probe:?} {exclusive}"));
            let place = raw::floor(&bytes, sampled, &name, &row, u8::from(probe.1.is_some()), exclusive);
            let want = rust.map_or(0, |(i, at, e)| at as u64 + ((i as u64) << 16) + (u64::from(e) << 32));
            report.check("floor: Rust = C alone", want, place, || format!("{probe:?} {exclusive}"));
        }
        report.check("floor_child: off = on", a.floor_child(view(&probe)), b.floor_child(view(&probe)), || format!("{probe:?}"));
    }
    for index in (0..n + 3).chain([65535, 65536, u32::MAX as usize, 1 << 32, usize::MAX]) {
        let rust = a.nth(index);
        report.check("nth: off = on", &rust, &b.nth(index), || format!("{index} of {n}"));
        report.check("nth: model = Rust", page.at.get(index).copied(), rust.as_ref().ok().copied(), || format!("{index} of {n}"));
        let c = raw::nth(&bytes, sampled, index as u64);
        report.check("nth: Rust = C alone", rust.map_or(0, |at| at as u64), c, || format!("{index} of {n}"));
        if index < n + 2 && page.level != 0 {
            report.check("child: off = on", a.child(index), b.child(index), || format!("{index} of {n}"));
        }
    }
    if page.level != 0 {
        let mut ordinals = vec![0, u64::MAX, u64::MAX - 1];
        let mut sum = 0u64;
        for &count in &page.counts {
            ordinals.extend([sum, sum.wrapping_add(1), sum.wrapping_sub(1), sum + random.next() % count]);
            sum = sum.wrapping_add(count);
        }
        ordinals.extend([sum, sum.wrapping_sub(1), sum.wrapping_add(1)]);
        for ordinal in ordinals {
            let rust = a.pick(ordinal);
            report.check("pick: off = on", rust, b.pick(ordinal), || format!("{ordinal}"));
            let (place, rest) = raw::pick(&bytes, ordinal);
            report.check("pick: Rust = C alone", rust, (place >= 64).then_some((((place >> 16) as usize), (place & 0xffff) as usize, rest)), || format!("{ordinal}"));
            report.check("pick: C = oracle", (place, rest), oracle::View::of(&bytes).unwrap().pick(ordinal), || format!("{ordinal}"));
        }
        for index in (0..=n + 2).chain([65535, 65536, usize::MAX]) {
            let rust = a.preceding(index);
            // The sum of every child can be 2^64 - 1, which the C cannot return.
            let full = index == n && rust == Some(u64::MAX);
            if full {
                report.count("preceding: whole sum 2^64 - 1 (never asked)", 1);
                report.check("preceding: whole sum 2^64 - 1 gives failure", b.preceding(index), None, String::new);
                continue;
            }
            report.check("preceding: off = on", rust, b.preceding(index), || format!("{index} of {n}"));
            report.check("preceding: Rust = C alone", rust.unwrap_or(u64::MAX), raw::preceding(&bytes, index as u64), || format!("{index} of {n}"));
        }
    }
    // The comparison with the parent's keys.
    let first = &page.keys[0];
    let last = page.keys.last().unwrap();
    let mut keys: Vec<Option<Key>> = vec![None, Some(first.clone()), Some(last.clone())];
    for key in [first, last] {
        for change in 0..5 {
            let mut key = key.clone();
            match change {
                0 => key.1.get_or_insert_default().push(0),
                1 => key.1 = None,
                2 => { key.0.push('\0'); }
                3 => { if let Some(row) = &mut key.1 { row.pop(); } }
                _ => { if let Some(row) = &mut key.1 && !row.is_empty() { let at = random.below(row.len()); row[at] ^= 1 << random.below(8); } }
            }
            if key.0.len() <= 1024 && key.1.as_ref().is_none_or(|r| r.len() <= 4096) {
                keys.push(Some(key));
            }
        }
    }
    for lower in &keys {
        for upper in &keys {
            let lower = exact(&lower.as_ref().map_or(Vec::new(), encode));
            let upper = exact(&upper.as_ref().map_or(Vec::new(), encode));
            for shape in [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]] {
                if shape != [0, 0, 0] && !random.chance(20) {
                    continue;
                }
                let rust = a.range(&lower, &upper, shape);
                report.check("range: off = on", &rust, &b.range(&lower, &upper, shape), || format!("{lower:?} {upper:?}"));
                if shape == [0, 0, 0] {
                    let want = match &rust {
                        Ok(()) => 0,
                        Err(e) if e.contains("minimum differs") => 16,
                        Err(e) if e.contains("exceeds parent range") => 17,
                        Err(_) => 1,
                    };
                    report.check("range: Rust = C alone", want, raw::within(&bytes, sampled, &lower, &upper), || format!("{lower:?} {upper:?}"));
                }
            }
        }
    }
}

/// Damage a page. The kinds follow the corruption tests and the status codes.
fn damage(random: &mut Random, page: &Built, bytes: &mut Vec<u8>, group: &mut [u8; 16], ceiling: &mut u64) -> &'static str {
    let n = page.keys.len();
    let i = random.below(n);
    let at = page.at[i];
    let table_len = page.keys[i].0.len();
    let end = at + encode(&page.keys[i]).len();
    let next = page.at.get(i + 1).copied().unwrap_or(page.used);
    let put = |bytes: &mut Vec<u8>, at: usize, value: &[u8]| bytes[at..at + value.len()].copy_from_slice(value);
    match random.below(34) {
        0 => { let at = random.below(64); bytes[at] ^= 1 << random.below(8); "header bit" }
        1 => { let at = random.below(SIZE); bytes[at] = random.next() as u8; "any byte" }
        2 => { let at = 64 + random.below(page.used - 64); bytes[at] ^= 1 << random.below(8); "used bit" }
        3 => { for _ in 0..2 + random.below(8) { let at = random.below(page.used); bytes[at] = random.next() as u8; } "several bytes" }
        4 => { if page.used < SIZE { let at = one!(random, [page.used, SIZE - 1, page.used + random.below(SIZE - page.used)]); bytes[at] = 1 << random.below(8); } "tail byte" }
        5 => { let used = page.used as u32; put(bytes, 48, &(one!(random, [used + 1, used - 1, 63, 64, 65, 16384, 16385, 0, u32::MAX, next as u32, at as u32, end as u32])).to_le_bytes()); "used size" }
        6 => { let count = n as u16; put(bytes, 46, &(one!(random, [count + 1, count.wrapping_sub(1), 0, u16::MAX, count * 2])).to_le_bytes()); "count" }
        7 => { let held = oracle::word(bytes, 52); put(bytes, 52, &(one!(random, [held.wrapping_add(1), held.wrapping_sub(1), 0, u64::MAX])).to_le_bytes()); "entries" }
        8 => { bytes[44] = one!(random, [0u8, 1, 47, 48, 49, 128, 255]); "level" }
        9 => { put(bytes, 36, &(one!(random, [0, 1, page.generation.wrapping_add(1), page.generation - 1, u64::MAX])).to_le_bytes()); "generation" }
        10 => { *ceiling = one!(random, [0, page.generation.wrapping_sub(1), page.generation.saturating_add(1)]); "ceiling" }
        11 => { group[random.below(16)] ^= 1 << random.below(8); "group" }
        12 => { put(bytes, at, &(one!(random, [0u16, 1025, 1024, table_len as u16 + 1, table_len as u16 - 1, u16::MAX])).to_le_bytes()); "table length" }
        13 => { let m = page.keys[i].1.as_ref().map_or(0, Vec::len) as u16; put(bytes, at + 2, &(one!(random, [m + 1, m.wrapping_sub(1), 4096, 4097, u16::MAX])).to_le_bytes()); "row length" }
        14 => { bytes[at + 4] = one!(random, [0u8, 1, 2, 255]); "kind" }
        15 => { let t = at + 5 + random.below(table_len); bytes[t] = one!(random, [0x80u8, 0xbf, 0xc0, 0xc1, 0xc2, 0xe0, 0xed, 0xf0, 0xf4, 0xf5, 0xff]); "table byte" }
        16 => { if i > 0 { let prior = page.at[i - 1]; let k = encode(&page.keys[i - 1]); if at - prior == next - at { let (a, b) = (bytes[prior..at].to_vec(), bytes[at..next].to_vec()); put(bytes, prior, &b); put(bytes, at, &a); let _ = k; } } "swapped entries" }
        17 => { if i > 0 && at - page.at[i - 1] == next - at { let a = bytes[page.at[i - 1]..at].to_vec(); put(bytes, at, &a); } "duplicate entry" }
        18 => { let v = random.below(next - end); bytes[end + v] ^= 1 << random.below(8); "value bit" }
        19 if page.level == 0 => { put(bytes, end, &(one!(random, [0, page.generation, page.generation.wrapping_add(1), u64::MAX])).to_le_bytes()); "version" }
        20 if page.level == 0 => { put(bytes, end + 8, &0u64.to_le_bytes()); "segment 0" }
        21 if page.level == 0 => { put(bytes, end + 16, &(one!(random, [115u64, 116, 0, (64 << 20) + 1, 64 << 20, u64::MAX])).to_le_bytes()); "offset" }
        22 if page.level == 0 => { put(bytes, end + 24, &(one!(random, [(40u32 << 20) + 1, 40 << 20, u32::MAX])).to_le_bytes()); "length" }
        23 if page.level == 0 => { let len = random.next() as u32 % (40 << 20); let edge = (64 << 20) - u64::from(len) + random.next() % 2; put(bytes, end + 16, &edge.to_le_bytes()); put(bytes, end + 24, &len.to_le_bytes()); "offset plus length" }
        19..=20 => { put(bytes, end, &(one!(random, [0, u64::MAX, 1])).to_le_bytes()); "arena" }
        21 => { put(bytes, end + 8, &u64::MAX.to_le_bytes()); "page index" }
        22 => { put(bytes, end + 48, &0u64.to_le_bytes()); "empty child" }
        23 => { put(bytes, end + 48, &(one!(random, [u64::MAX, u64::MAX / 2, 1 << 63])).to_le_bytes()); let mut total = 0u64; for (j, &start) in page.at.iter().enumerate() { let stop = page.at.get(j + 1).copied().unwrap_or(page.used); total = total.wrapping_add(oracle::word(bytes, stop - 8)); let _ = start; } put(bytes, 52, &total.to_le_bytes()); "count overflow" }
        24 => { // Drop the last entry but keep a consistent header, then cut inside it.
            let last = page.at[n - 1]; let used = last + random.below(page.used - last); for b in &mut bytes[used..] { *b = 0; } put(bytes, 48, &(used as u32).to_le_bytes()); "cut in the last entry" }
        25 => { let from = page.at[i]; for b in &mut bytes[from..] { *b = 0; } put(bytes, 48, &(from as u32).to_le_bytes()); put(bytes, 46, &(i as u16).to_le_bytes()); put(bytes, 52, &page.counts[..i].iter().sum::<u64>().to_le_bytes()); "fewer entries" }
        26 => { put(bytes, one!(random, [45, 60, 61, 62, 63]), &[1]); "reserved" }
        27 => { put(bytes, 16, &(one!(random, [1u32, 3, 0, 1 << 31 | 2])).to_le_bytes()); "format version" }
        28 => { let t = page.keys[i].0.len(); if t >= 2 { let s = one!(random, [&[0xc0u8, 0x80][..], &[0xc3, 0x28], &[0xe2, 0x82], &[0xed, 0xa0], &[0xf4, 0x90]]); put(bytes, at + 5 + t - 2, s); } "UTF-8 at the end" }
        29 => { let e = end; if next - e >= 32 { for b in &mut bytes[e + 8..e + 32] { *b = 0; } } "zero value rest" }
        30 => { let a = random.below(page.used); let b = random.below(page.used); let len = random.below(64); let copy: Vec<u8> = bytes[a..(a + len).min(page.used)].to_vec(); let stop = (b + copy.len()).min(page.used); let m = stop - b; put(bytes, b, &copy[..m].to_vec()); "moved bytes" }
        31 => { bytes.fill(random.next() as u8 & 1); "constant" }
        32 => { for b in bytes[64..].iter_mut() { *b = random.next() as u8; } "random body" }
        _ => { let row = &page.keys[i].1; if let Some(r) = row && !r.is_empty() { let at = end - r.len() + random.below(r.len()); bytes[at] = bytes[at].wrapping_add(if random.chance(2) { 1 } else { 255 }); } "row byte" }
    }
}

/// The C alone on any bytes against the specification read by the checker.
fn damaged_searches(report: &mut Report, random: &mut Random, bytes: &[u8], sampled: u64, probes: &[Key]) {
    let page = exact(bytes);
    let view = oracle::View::of(&page);
    let mut words = vec![sampled, 0, u64::MAX, random.next()];
    words.push(sampled ^ (1 << random.below(64)));
    let sampled = *random.pick(&words);
    for _ in 0..3 {
        let probe = random.pick(probes);
        let kind = if random.chance(30) { random.next() as u8 } else { u8::from(probe.1.is_some()) };
        let (name, row) = (exact(probe.0.as_bytes()), exact(probe.1.as_deref().unwrap_or_default()));
        for ex in [false, true] {
            let want = view.as_ref().map_or(1, |v| v.floor(sampled, &name, &row, kind, ex));
            report.check("damaged floor: C = oracle", want, raw::floor(&page, sampled, &name, &row, kind, ex), || format!("{sampled:x} {probe:?} {kind}"));
        }
        let index = one!(random, [random.next() % 500, 0, 65535, u64::MAX, random.next() % 20]);
        report.check("damaged nth: C = oracle", view.as_ref().map_or(1, |v| v.nth(sampled, index)), raw::nth(&page, sampled, index), || format!("{sampled:x} {index}"));
        report.check("damaged preceding: C = oracle", view.as_ref().map_or(u64::MAX, |v| v.preceding(index)), raw::preceding(&page, index), || format!("{index}"));
        let ordinal = one!(random, [random.next() % 10000, u64::MAX, random.next()]);
        report.check("damaged pick: C = oracle", view.as_ref().map_or((1, ordinal), |v| v.pick(ordinal)), raw::pick(&page, ordinal), || format!("{ordinal}"));
        let mut lower = encode(random.pick(probes));
        let mut upper = encode(random.pick(probes));
        match random.below(6) {
            0 => lower.clear(),
            1 => upper.clear(),
            2 => { lower.pop(); }
            3 => { upper.push(0); }
            4 => { let at = random.below(5); upper[at] ^= 1 << random.below(8); }
            _ => {}
        }
        if page.len() >= 64 && random.chance(2) {
            let n = (oracle::key(&page, 64).3 - 64).min(page.len() - 64);
            lower = page[64..64 + n].to_vec();
        }
        let (lower, upper) = (exact(&lower), exact(&upper));
        report.check("damaged within: C = oracle", view.as_ref().map_or(1, |v| v.within(sampled, &lower, &upper)), raw::within(&page, sampled, &lower, &upper), || format!("{sampled:x} {lower:?} {upper:?}"));
    }
}

fn single(table: &[u8], kind: u8, row: &[u8], value: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; SIZE];
    let mut entry = (table.len() as u16).to_le_bytes().to_vec();
    entry.extend((row.len() as u16).to_le_bytes());
    entry.push(kind);
    entry.extend(table);
    entry.extend(row);
    entry.extend(value);
    let used = 64 + entry.len();
    bytes[64..used].copy_from_slice(&entry);
    header(&mut bytes, 9, 0, 1, used, 1);
    bytes
}

fn utf8(report: &mut Report, full: bool) {
    let mut value = 1u64.to_le_bytes().to_vec();
    value.extend([0; 24]);
    let mut run = |report: &mut Report, name: &[u8]| {
        let bytes = single(name, 0, &[], &value);
        validators(report, &bytes, GROUP, 9, "UTF-8");
    };
    for a in 0..=255u8 {
        run(report, &[a]);
        if full {
            for b in 0..=255u8 {
                run(report, &[a, b]);
            }
        }
    }
    let edges = [0u8, 0x41, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0, 0xc1, 0xc2, 0xdf, 0xe0, 0xe1, 0xec, 0xed, 0xee, 0xef, 0xf0, 0xf1, 0xf3, 0xf4, 0xf5, 0xff];
    let leads = [0x41u8, 0xc2, 0xdf, 0xe0, 0xe1, 0xec, 0xed, 0xee, 0xef, 0xf0, 0xf1, 0xf3, 0xf4, 0xf5];
    for a in leads {
        for b in edges {
            for c in edges {
                run(report, &[a, b, c]);
                if full && a >= 0xf0 {
                    for d in edges {
                        run(report, &[a, b, c, d]);
                        run(report, &[0x61, a, b, c, d]);
                    }
                }
            }
        }
    }
}

/// Every value of the header fields at and around its limits, and pages of
/// other lengths, which only the C sees.
fn lengths(report: &mut Report, random: &mut Random, rounds: usize) {
    for _ in 0..rounds {
        let page = build(random);
        let probes = probes(random, &page, 3);
        let mut long = page.bytes.clone();
        long.extend(vec![0; 5000]);
        let mut cuts = vec![0, 1, 43, 44, 45, 46, 48, 51, 52, 59, 60, 63, 64, 65, 68, 69, page.used, page.used - 1, page.used + 1, SIZE - 1, SIZE, SIZE + 1, SIZE + 4096];
        cuts.extend((0..4).map(|_| random.below(SIZE)));
        let sampled = off::validate(&page.bytes, GROUP, page.generation).map(|p| samples(&p.fields())).unwrap();
        for cut in cuts {
            let bytes = exact(&long[..cut]);
            let want = oracle::validate(&bytes, &GROUP, page.generation);
            let got = raw::validate(&bytes, &GROUP, page.generation);
            report.check("other lengths: C = oracle", want, got, || format!("{cut} of {}", page.used));
            report.count(&format!("other lengths: status {:02}", if got < 64 { got } else { 0 }), 1);
            if cut != SIZE {
                let a = off::validate(&bytes, GROUP, page.generation).map(|p| p.fields());
                let b = on::validate(&bytes, GROUP, page.generation).map(|p| p.fields());
                report.check("other lengths: off = on", a, b, || format!("{cut}"));
            }
            damaged_searches(report, random, &bytes, sampled, &probes);
        }
        let probe = random.pick(&probes).clone();
        let giant = exact(&vec![b'a'; 16385]);
        let row = exact(probe.1.as_deref().unwrap_or_default());
        report.check("oversized key: C", 1, raw::floor(&page.bytes, sampled, &giant, &row, 1, false), String::new);
        report.check("oversized key: C", 1, raw::floor(&page.bytes, sampled, &row, &giant, 1, false), String::new);
        report.check("oversized key: C", 1, raw::within(&page.bytes, sampled, &giant, &[]), String::new);
        report.check("oversized key: C", 1, raw::within(&page.bytes, sampled, &[], &giant), String::new);
    }
}

fn pages(report: &mut Report, random: &mut Random, rounds: usize, damages: usize, most: usize) {
    for _ in 0..rounds {
        let page = build(random);
        let status = validators(report, &page.bytes, GROUP, page.generation, "valid pages");
        report.check("valid pages: accepted", status, 0, || format!("{} keys", page.keys.len()));
        if status != 0 {
            continue;
        }
        report.count("valid pages: entries", page.keys.len() as u64);
        searches(report, random, &page, most);
        let sampled = off::validate(&page.bytes, GROUP, page.generation).map(|p| samples(&p.fields())).unwrap();
        let probes = probes(random, &page, 4);
        for _ in 0..damages {
            let (mut bytes, mut group, mut ceiling) = (page.bytes.clone(), GROUP, page.generation);
            let kind = damage(random, &page, &mut bytes, &mut group, &mut ceiling);
            report.count(&format!("damage: {kind}"), 1);
            validators(report, &bytes, group, ceiling, "damaged pages");
            damaged_searches(report, random, &bytes, sampled, &probes);
        }
    }
}

// ---------------------------------------------------------------------------
// Whole trees: reads and edits through the public reader and mutator.

type Row = (Key, (u64, Option<(u64, u64, u32, u32)>));

fn page_of(random: &mut Random, keys: &[(Key, Vec<u8>, u64)], level: u8, generation: u64, fill: usize) -> (Vec<u8>, usize, u64) {
    let _ = random;
    let mut bytes = vec![0; SIZE];
    let (mut at, mut count, mut entries) = (64, 0, 0);
    for (key, value, below) in keys {
        let encoded = encode(key);
        if at + encoded.len() + value.len() > SIZE || (count > usize::from(level > 0) && at + encoded.len() + value.len() > fill) {
            break;
        }
        bytes[at..at + encoded.len()].copy_from_slice(&encoded);
        at += encoded.len();
        bytes[at..at + value.len()].copy_from_slice(value);
        at += value.len();
        count += 1;
        entries += below;
    }
    header(&mut bytes, generation, level, count, at, entries);
    (bytes, count, entries)
}

struct Pair {
    a: off::Store,
    b: on::Store,
}
impl Pair {
    fn new(cached: bool) -> Self {
        Self { a: off::Store::new(GROUP, cached), b: on::Store::new(GROUP, cached) }
    }
    fn append(&self, bytes: &[u8]) -> (u64, u64, [u8; 32]) {
        let a = self.a.append(bytes);
        assert_eq!(a, self.b.append(bytes));
        a
    }
    fn root(&mut self, page: (u64, u64, [u8; 32]), height: u8, entries: u64, generation: u64) {
        self.a.root = off::Root { group: GROUP, generation, page: Some(page), height, entries };
        self.b.root = on::Root { group: GROUP, generation, page: Some(page), height, entries };
    }
}

/// Builds the tree. `spoil` may change each page before its digest is taken.
fn tree(random: &mut Random, pair: &mut Pair, rows: &[Row], generation: u64, fill: usize, spoil: usize) -> usize {
    let mut level = 0u8;
    let mut nodes: Vec<(Key, Vec<u8>, u64)> = rows.iter().map(|(key, value)| {
        let mut out = value.0.to_le_bytes().to_vec();
        match value.1 {
            None => out.extend([0; 24]),
            Some((segment, offset, len, crc)) => {
                out.extend(segment.to_le_bytes());
                out.extend(offset.to_le_bytes());
                out.extend(len.to_le_bytes());
                out.extend(crc.to_le_bytes());
            }
        }
        (key.clone(), out, 1)
    }).collect();
    let mut spoiled = 0;
    loop {
        let mut above = Vec::new();
        let mut from = 0;
        while from < nodes.len() {
            let (mut bytes, count, entries) = page_of(random, &nodes[from..], level, generation, fill);
            let first = nodes[from].0.clone();
            let mut claimed = first.clone();
            let mut below = entries;
            if spoil > 0 && random.chance(spoil) {
                spoiled += 1;
                match random.below(6) {
                    0 => { let at = random.below(64); bytes[at] ^= 1 << random.below(8); }
                    1 => { let at = 64 + random.below(oracle::quad(&bytes, 48) as usize - 64); bytes[at] ^= 1 << random.below(8); }
                    2 => claimed.1.get_or_insert_default().push(0),
                    3 => below += 1,
                    4 => { let at = random.below(SIZE); bytes[at] ^= 1 << random.below(8); }
                    _ => { let at = 64 + random.below(5); bytes[at] ^= 1; }
                }
            }
            let page = pair.append(&bytes);
            let mut value = page.0.to_le_bytes().to_vec();
            value.extend(page.1.to_le_bytes());
            value.extend(page.2);
            value.extend(below.to_le_bytes());
            above.push((claimed, value, below));
            if from == 0 && count == nodes.len() {
                pair.root(page, level + 1, below, generation);
                return spoiled;
            }
            from += count;
        }
        nodes = above;
        level += 1;
        assert!(level < 40);
    }
}

fn trees(report: &mut Report, random: &mut Random, rounds: usize, ops: usize) {
    for round in 0..rounds {
        let generation = 1000;
        let style = one!(random, [0usize, 1, 2, 3, 3, 5]);
        let count = one!(random, [1usize, 3, 20, 200, 1500, 4000]) / if style == 5 { 20 } else { 1 } + 1;
        let names: Vec<String> = (0..1 + random.below(4)).map(|_| table(random)).collect();
        let mut map: BTreeMap<Key, (u64, Option<(u64, u64, u32, u32)>)> = BTreeMap::new();
        for name in &names {
            map.insert((name.clone(), None), (1 + random.next() % generation, None));
        }
        for _ in 0..count {
            let key = (random.pick(&names).clone(), Some(row(random, style)));
            map.insert(key, (1 + random.next() % generation, Some((1 + random.next() % 9, 116 + random.next() % 5000, random.next() as u32 % 9999, random.next() as u32))));
        }
        let rows: Vec<Row> = map.iter().map(|(k, v)| (k.clone(), *v)).collect();
        let spoil = if round % 3 == 0 { one!(random, [2usize, 5, 30]) } else { 0 };
        let cached = random.chance(2);
        let mut pair = Pair::new(cached);
        let fill = one!(random, [SIZE, SIZE * 7 / 10, 3000, 1200, 700]);
        let spoiled = tree(random, &mut pair, &rows, generation, fill, spoil);
        report.count(if spoiled > 0 { "trees: damaged" } else { "trees: sound" }, 1);
        report.count(if cached { "trees: with page cache" } else { "trees: without page cache" }, 1);
        report.count(&format!("trees: height {}", pair.a.root.height), 1);
        let total = pair.a.root.entries;
        pair.a.log();
        pair.b.log();
        let mut edited = false;
        for _ in 0..ops {
            let mut probe = random.pick(&rows).0.clone();
            match random.below(6) {
                0 => probe.1.get_or_insert_default().push(0),
                1 => { if let Some(r) = &mut probe.1 { r.pop(); } }
                2 => probe = (table(random), Some(row(random, style))),
                3 => { if let Some(r) = &mut probe.1 && !r.is_empty() { let at = random.below(r.len()); r[at] ^= 1 << random.below(8); } }
                _ => {}
            }
            if random.chance(40) { probe.1 = Some(vec![1; 4097]); }
            if random.chance(40) { probe.0.clear(); }
            let ex = random.chance(2);
            let ordinal = one!(random, [0, total - 1, total, random.next() % total, random.next() % total, random.next() % total]);
            let v = if probe.1.is_some() { (1 + random.next() % (generation + 3), Some((random.next() % 3 + 1, 116 + random.next() % 99, 5, 6))) } else { (1 + random.next() % generation, None) };
            let kinds = if random.chance(3) { 13 } else { 11 };
            let kind = random.below(kinds);
            let mut edits: Vec<Row> = (0..2 + random.below(15)).map(|_| {
                let mut key = random.pick(&rows).0.clone();
                if random.chance(2) { key.1.get_or_insert_default().push(random.next() as u8); }
                let value = if key.1.is_some() { (generation, Some((3, 200, 7, 8))) } else { (generation, None) };
                (key, value)
            }).collect();
            // Batches must be sorted, near each other and without repeats.
            if random.chance(2) {
                let from = random.below(rows.len());
                edits = rows[from..(from + 2 + random.below(14)).min(rows.len())].iter().map(|(k, _)| {
                    let mut k = k.clone();
                    if random.chance(3) { k.1.get_or_insert_default().push(1); }
                    let value = if k.1.is_some() { (generation, Some((4, 300, 7, 8))) } else { (generation, None) };
                    (k, value)
                }).collect();
            }
            edits.sort();
            edits.dedup_by(|a, b| a.0 == b.0);
            let deletes = random.next();
            macro_rules! op { ($side:ident) => {{
                let k = view(&probe);
                match kind {
                    0 => $side::Op::Get(k),
                    1 => $side::Op::GetWorkspace(k),
                    2 | 3 => $side::Op::Next(k, ex),
                    4 | 5 => $side::Op::Previous(k, ex),
                    6 => $side::Op::AtOrdinal(ordinal),
                    7 => $side::Op::OrdinalAfter(k),
                    8 => $side::Op::Leaf(k, ex),
                    9 => $side::Op::Reverse(k, ex, 40),
                    10 => if deletes % 5 == 0 { if deletes % 2 == 0 { $side::Op::Walk } else { $side::Op::Warm(deletes % 1001) } } else { $side::Op::Get(k) },
                    11 => $side::Op::Set(k, generation, (deletes % 3 != 0).then_some(v)),
                    _ => $side::Op::Batch(generation, edits.iter().enumerate().map(|(i, (k, v))| (view(k), (deletes >> i & 3 != 0).then_some(*v))).collect()),
                }
            }}}
            const NAMES: [&str; 13] = ["get", "get", "next", "next", "previous", "previous", "at_ordinal", "ordinal_after", "leaf_after", "reverse cursor", "walk, warm, get", "set", "batch"];
            let name = NAMES[kind];
            let fail = if random.chance(5) { 1 + random.below(25) as i64 } else { -1 };
            pair.a.fail(fail);
            pair.b.fail(fail);
            let a = pair.a.run(&op!(off));
            let b = pair.b.run(&op!(on));
            pair.a.fail(-1);
            pair.b.fail(-1);
            let outcome = if a.starts_with("CoreError") { "error" } else { "result" };
            report.count(&format!("tree {name}: {outcome}s"), 1);
            if a.starts_with("CoreError") {
                let short: String = a.split("cause: ").nth(1).unwrap_or(&a).chars().take(70).collect();
                report.count(&format!("tree error {short}"), 1);
            }
            let detail = || format!("{name} {probe:?} ordinal {ordinal} height {} cached {cached} fail {fail}", 0);
            report.check("tree: results off = on", &a, &b, detail);
            report.check("tree: admission calls off = on", pair.a.log(), pair.b.log(), detail);
            if kind >= 11 {
                report.check("tree: appended pages off = on", pair.a.pages(), pair.b.pages(), detail);
                // Keep the damaged or edited root on both sides in step.
            }
            // Reads against the model, on trees that nothing changed.
            edited |= kind >= 11;
            if spoiled == 0 && fail < 0 && !edited && (1..=1024).contains(&probe.0.len()) && probe.1.as_ref().is_none_or(|r| r.len() <= 4096) {
                let show = |i: Option<usize>| i.and_then(|i| rows.get(i)).map(|(k, _)| format!("{k:?}"));
                let low = rows.partition_point(|(k, _)| *k < probe);
                let high = rows.partition_point(|(k, _)| *k <= probe);
                let shown = |text: &str| -> Option<String> {
                    (text != "None").then(|| text.to_owned())
                };
                let want = match kind {
                    2 | 3 => Some(show(Some(if ex { high } else { low }))),
                    4 | 5 => Some(show(if ex { low } else { high }.checked_sub(1))),
                    6 => Some(show(Some(ordinal as usize))),
                    7 => { report.check("tree: ordinal_after = model", b.clone(), high.to_string(), detail); None }
                    0 | 1 => { report.check("tree: get finds as model", b.starts_with("Some"), high > low, detail); None }
                    _ => None,
                };
                if let Some(want) = want {
                    let got = shown(&b);
                    // The probe prints `DirectoryKey { table: .., row: .. }`.
                    let expected = want.as_ref().map(|_| {
                        let i = match kind { 2 | 3 => if ex { high } else { low }, 4 | 5 => (if ex { low } else { high }) - 1, _ => ordinal as usize };
                        let (k, _) = &rows[i];
                        format!("DirectoryKey {{ table: {:?}, row: {:?} }}", k.0, k.1)
                    });
                    let same = match (&got, &expected) {
                        (None, None) => true,
                        (Some(got), Some(expected)) => got.contains(&format!("{expected:?}")[1..format!("{expected:?}").len() - 1]),
                        _ => false,
                    };
                    report.check("tree: next, previous, at_ordinal = model", same, true, || format!("{got:?} {expected:?}"));
                }
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().map_or(1, |a| a.parse().unwrap());
    let scale: usize = args.next().map_or(1, |a| a.parse().unwrap());
    let full = args.next().is_some_and(|a| a == "full");
    assert!(!off::MAKOTO && on::MAKOTO);
    let mut report = Report::default();
    let mut random = Random(seed.wrapping_mul(0x1234_5678_9abc_def1));
    utf8(&mut report, full);
    pages(&mut report, &mut random, 40 * scale, 60, 25);
    lengths(&mut report, &mut random, 8 * scale);
    trees(&mut report, &mut random, 40 * scale, 60);
    for (what, n) in &report.counts {
        println!("COUNT {what}: {n}");
    }
    let bad: u64 = report.bad.values().sum();
    for (what, n) in &report.bad {
        println!("BAD {what}: {n}");
    }
    let compared: u64 = report.counts.iter().filter(|(k, _)| k.contains(" = ") || k.contains("oversized") || k.contains("as model") || k.contains("accepted")).map(|(_, n)| n).sum();
    println!("SEED {seed} comparisons {compared} mismatches {bad}");
    std::process::exit(i32::from(bad != 0));
}
