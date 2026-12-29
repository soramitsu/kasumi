//! Independent benchmark of milestone 55. Six builds of kasumi-kv run in one
//! process: off and off2 are the crate without `makoto-directory`, on and on2 the
//! crate with it (on2 has its own copy of the C), l1 and l2 improved Rust without it.
//! Every round times all six on the same inputs, which no earlier round used, in an
//! order that rotates and reverses. An untimed pass reads the pages first, so that
//! no variant finds them in a better cache than another.
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::hint::black_box;

const VARIANTS: usize = 6;
const NAMES: [&str; VARIANTS] = ["off", "on", "off2", "on2", "l1", "l2"];
const WARM: usize = 6;
const ROUNDS: usize = 36;
const GROUP: [u8; 16] = [91; 16];
const GENERATION: u64 = 5000;

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 32) as usize * n) >> 32
    }
}
type Key = (String, Option<Vec<u8>>);

// ---- timing -------------------------------------------------------------
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Usage { instructions: u64, cycles: u64, user: u64, system: u64, energy: u64 }
fn usage() -> [Usage; 2] {
    #[derive(Default)]
    #[repr(C)]
    struct Counts { types: u16, reserved: [u16; 3], usage: [Usage; 2] }
    let mut counts = Counts::default();
    let size = size_of::<Counts>() as libc::c_int;
    let mut thread = 0;
    let written = unsafe {
        libc::pthread_threadid_np(0, &mut thread);
        libc::proc_pidinfo(libc::getpid(), 34, thread, (&raw mut counts).cast(), size)
    };
    assert!(written == size && counts.types == 2);
    counts.usage
}
fn thread_ns() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
#[derive(Clone, Copy)]
struct Timing { ns: f64, cycles: f64, instructions: f64, fast: bool }

/// One batch. The operation is a call through a pointer for every variant, so all
/// of them share this loop; the call costs each side the same one or two ns.
#[inline(never)]
fn time<C>(cases: &[C], run: &dyn Fn(&C) -> u64) -> (Timing, u64) {
    let before = usage();
    let start = thread_ns();
    let mut sum = 0u64;
    for case in cases {
        sum = sum.rotate_left(1) ^ black_box(run(black_box(case)));
    }
    let ns = thread_ns() - start;
    let after = usage();
    let n = cases.len() as f64;
    let spent = |i: usize| (after[i].user + after[i].system - before[i].user - before[i].system) as f64;
    let (p, e) = (spent(0), spent(1));
    let both = |f: fn(&Usage) -> u64| (0..2).map(|i| f(&after[i]) - f(&before[i])).sum::<u64>() as f64 / n;
    (Timing { ns: ns as f64 / n, cycles: both(|u| u.cycles), instructions: both(|u| u.instructions), fast: e <= 0.01 * (p + e) }, sum)
}
fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() { return f64::NAN; }
    v.sort_unstable_by(f64::total_cmp);
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
}

fn measure<C>(name: &str, cases: &[C], rounds: usize, touch: &dyn Fn(&C) -> u64, runs: [&dyn Fn(&C) -> u64; VARIANTS]) {
    let train = std::env::var_os("TRAIN").is_some();
    let size = cases.len() / rounds;
    assert!(size > 0);
    let mut kept: Vec<[Timing; VARIANTS]> = Vec::new();
    for round in 0..WARM + ROUNDS {
        let part = &cases[round % rounds * size..][..size];
        let mut row = [None; VARIANTS];
        let mut sums = [0; VARIANTS];
        for step in 0..VARIANTS {
            let turn = if round / VARIANTS % 2 == 0 { step } else { VARIANTS - 1 - step };
            let v = (turn + round) % VARIANTS;
            if train { black_box(time(part, runs[v])); }
            black_box(part.iter().map(touch).fold(0, u64::wrapping_add));
            let (timing, sum) = time(part, runs[v]);
            row[v] = Some(timing);
            sums[v] = sum;
        }
        assert!(sums.iter().all(|s| *s == sums[0]), "{name}: the variants disagree in round {round}: {sums:?}");
        if round >= WARM { kept.push(row.map(Option::unwrap)); }
    }
    let on_fast = |a: usize, b: usize| kept.iter().filter(move |r| r[a].fast && r[b].fast);
    let ratio = |a: usize, b: usize| median(on_fast(a, b).map(|r| r[a].ns / r[b].ns).collect());
    let cycles = |a: usize, b: usize| median(on_fast(a, b).map(|r| r[a].cycles / r[b].cycles).collect());
    let ns = |v: usize| median(kept.iter().filter(|r| r[v].fast).map(|r| r[v].ns).collect());
    let ins = |v: usize| median(kept.iter().filter(|r| r[v].fast).map(|r| r[v].instructions).collect());
    println!(
        "CASE {name} n={size} rounds={} fast={} rust_ns={:.1} makoto_ns={:.1} ratio={:.3} cycle_ratio={:.3} rust_control={:.3} makoto_control={:.3} l1_ns={:.1} l1_ratio={:.3} l2_ns={:.1} l2_ratio={:.3} rust_ins={:.0} makoto_ins={:.0}",
        kept.len(), on_fast(0, 1).count(), ns(0), ns(1), ratio(0, 1), cycles(0, 1), ratio(2, 0), ratio(3, 1), ns(4), ratio(4, 1), ns(5), ratio(5, 1), ins(0), ins(1),
    );
}

// ---- pages --------------------------------------------------------------
fn encode(key: &Key) -> Vec<u8> {
    let row = key.1.as_deref().unwrap_or_default();
    let mut out = (key.0.len() as u16).to_le_bytes().to_vec();
    out.extend((row.len() as u16).to_le_bytes());
    out.push(key.1.is_some() as u8);
    out.extend(key.0.as_bytes());
    out.extend(row);
    out
}
fn leaf_value(random: &mut Random, row: bool) -> Vec<u8> {
    let mut out = (1 + random.next() % GENERATION).to_le_bytes().to_vec();
    if row {
        out.extend((1 + random.next() % 500).to_le_bytes());
        out.extend((116 + random.next() % 50_000_000).to_le_bytes());
        out.extend((random.below(5000) as u32).to_le_bytes());
        out.extend((random.next() as u32).to_le_bytes());
    } else {
        out.resize(32, 0);
    }
    out
}
/// index, digest, entries
type Child = (u64, [u8; 32], u64);
fn fill_page(random: &mut Random, keys: &[Key], level: u8, children: &[Child], limit: usize) -> (Vec<u8>, usize, u64) {
    let mut page = vec![0u8; 64];
    let (mut count, mut entries) = (0usize, 0u64);
    for (i, key) in keys.iter().enumerate() {
        let encoded = encode(key);
        let value = if level == 0 {
            leaf_value(random, key.1.is_some())
        } else {
            let (index, digest, below) = children[i];
            let mut v = 1u64.to_le_bytes().to_vec();
            v.extend(index.to_le_bytes());
            v.extend(digest);
            v.extend(below.to_le_bytes());
            v
        };
        if page.len() + encoded.len() + value.len() > limit { break; }
        page.extend(encoded);
        page.extend(value);
        entries += if level == 0 { 1 } else { children[i].2 };
        count += 1;
    }
    let used = page.len();
    page.resize(16384, 0);
    page[..16].copy_from_slice(b"KASUMI-KVDIR0002");
    page[16..20].copy_from_slice(&2u32.to_le_bytes());
    page[20..36].copy_from_slice(&GROUP);
    page[36..44].copy_from_slice(&GENERATION.to_le_bytes());
    page[44] = level;
    page[46..48].copy_from_slice(&(count as u16).to_le_bytes());
    page[48..52].copy_from_slice(&(used as u32).to_le_bytes());
    page[52..60].copy_from_slice(&entries.to_le_bytes());
    (page, count, entries)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind { Counter, Uuid, Path, ManyTables, LongTable }
fn key_set(random: &mut Random, kind: Kind, count: usize) -> Vec<Key> {
    let mut set: BTreeSet<Key> = BTreeSet::new();
    let mut n = random.next() >> 30;
    const WORDS: [&str; 12] = ["account", "asset", "block", "config", "event", "invoice", "ledger", "member", "order", "policy", "session", "transfer"];
    while set.len() < count {
        match kind {
            Kind::Counter => {
                n += 1 + random.next() % 5;
                set.insert(("events".into(), Some(n.to_be_bytes().to_vec())));
            }
            Kind::Uuid => {
                let mut id = random.next().to_be_bytes().to_vec();
                id.extend(random.next().to_be_bytes());
                set.insert(("documents".into(), Some(id)));
            }
            Kind::Path => {
                let mut path = String::new();
                for _ in 0..2 + random.below(3) {
                    path.push_str(WORDS[random.below(WORDS.len())]);
                    path.push('/');
                }
                path.push_str(&format!("{:06}", random.below(1_000_000)));
                set.insert(("objects".into(), Some(path.into_bytes())));
            }
            Kind::ManyTables => {
                let table = format!("tenant_{:05}_{}", random.below(count / 6 + 1), WORDS[random.below(3)]);
                set.insert((table.clone(), None));
                for _ in 0..random.below(4) {
                    set.insert((table.clone(), Some((random.next() as u32).to_be_bytes().to_vec())));
                }
            }
            Kind::LongTable => {
                n += 1 + random.next() % 5;
                set.insert(("__kasumi_index:インデックス/objects/by-owner-and-expiry/v2".into(), Some(n.to_be_bytes().to_vec())));
            }
        }
    }
    set.into_iter().collect()
}
fn between(random: &mut Random, key: &Key) -> Key {
    let mut key = key.clone();
    match &mut key.1 {
        None => key.1 = Some(vec![random.next() as u8]),
        Some(row) => row.push(random.next() as u8),
    }
    key
}

struct Set { pages: Vec<(&'static [u8], [u8; 16], u64, Vec<u8>, Vec<u8>)>, keys: Vec<Vec<Key>> }
fn page_set(random: &mut Random, kind: Kind, branch: bool, limit: usize, count: usize) -> Set {
    let mut set = Set { pages: vec![], keys: vec![] };
    for _ in 0..count {
        let mut keys = key_set(random, kind, 420);
        keys.drain(..random.below(60));
        let children: Vec<Child> = keys.iter().map(|_| (random.next() >> 40, std::array::from_fn(|_| random.next() as u8), 50 + random.next() % 300)).collect();
        // Real pages are not all equally full.
        let limit = limit - random.below(limit / 4);
        let (page, n, _) = fill_page(random, &keys, branch as u8, &children, limit);
        let upper = encode(&keys[n]);
        keys.truncate(n);
        set.pages.push((Box::leak(page.into_boxed_slice()), GROUP, GENERATION, encode(&keys[0]), upper));
        set.keys.push(keys);
    }
    set
}

fn touch_page(page: &[u8]) -> u64 {
    page.chunks_exact(64).map(|c| u64::from(c[0])).sum()
}

fn operations(only: &str, seed: u64) {
    let shapes = [
        ("leaf-counter", Kind::Counter, false, 16384),
        ("leaf-uuid", Kind::Uuid, false, 16384),
        ("leaf-path", Kind::Path, false, 16384),
        ("leaf-tables", Kind::ManyTables, false, 16384),
        ("leaf-longtable", Kind::LongTable, false, 16384),
        ("leaf-small", Kind::Uuid, false, 900),
        ("branch-counter", Kind::Counter, true, 16384),
        ("branch-path", Kind::Path, true, 16384),
        ("branch-tables", Kind::ManyTables, true, 16384),
        ("branch-small", Kind::Path, true, 900),
    ];
    for (i, (shape, kind, branch, limit)) in shapes.into_iter().enumerate() {
        let mut random = Random(0x55_0000 + seed * 1000 + i as u64);
        let set = page_set(&mut random, kind, branch, limit, 256);
        println!("SHAPE {shape} mean_entries={}", set.keys.iter().map(Vec::len).sum::<usize>() / set.keys.len());
        let off = kasumi_kv_off::m55bench::Pages::new(&set.pages);
        let on = kasumi_kv_on::m55bench::Pages::new(&set.pages);
        let off2 = kasumi_kv_off2::m55bench::Pages::new(&set.pages);
        let on2 = kasumi_kv_on2::m55bench::Pages::new(&set.pages);
        let l1 = kasumi_kv_l1::m55bench::Pages::new(&set.pages);
        let l2 = kasumi_kv_l2::m55bench::Pages::new(&set.pages);
        macro_rules! six {
            ($name:expr, $cases:expr, $rounds:expr, $touch:expr, |$p:ident, $c:ident| $body:expr) => {{
                let name = format!("{}/{shape}", $name);
                if only.is_empty() || name.contains(only) {
                    measure(&name, $cases, $rounds, &$touch, [
                        &|$c| { let $p = &off; $body }, &|$c| { let $p = &on; $body }, &|$c| { let $p = &off2; $body },
                        &|$c| { let $p = &on2; $body }, &|$c| { let $p = &l1; $body }, &|$c| { let $p = &l2; $body },
                    ]);
                }
            }};
        }
        let all: Vec<usize> = (0..set.pages.len()).collect();
        // Four parts of 64 pages: a page returns after 24 other batches.
        six!("validate", &all, 4, |&i: &usize| touch_page(set.pages[i].0), |p, i| p.validate(*i));
        let total = 1024 * (WARM + ROUNDS);
        for (label, hit) in [("hit", true), ("miss", false)] {
            let cases: Vec<(usize, Key)> = (0..total).map(|_| {
                let page = random.below(set.pages.len());
                let key = &set.keys[page][random.below(set.keys[page].len())];
                (page, if hit { key.clone() } else { between(&mut random, &key.clone()) })
            }).collect();
            let touch = |c: &(usize, Key)| touch_page(set.pages[c.0].0) + c.1.1.as_ref().map_or(0, |r| u64::from(r[0]));
            six!(format!("floor-{label}"), &cases, WARM + ROUNDS, touch, |p, c| p.floor(c.0, (&c.1.0, c.1.1.as_deref())));
            if branch && !hit {
                six!("child", &cases, WARM + ROUNDS, touch, |p, c| p.child(c.0, (&c.1.0, c.1.1.as_deref())));
            }
        }
        let ranks: Vec<(usize, usize)> = (0..total * 2).map(|_| {
            let page = random.below(set.pages.len());
            (page, random.below(set.keys[page].len()))
        }).collect();
        six!("nth", &ranks, WARM + ROUNDS, |c: &(usize, usize)| touch_page(set.pages[c.0].0), |p, c| p.nth(c.0, c.1));
        let order: Vec<usize> = (0..total * 2).map(|_| random.below(set.pages.len())).collect();
        six!("range", &order, WARM + ROUNDS, |&c: &usize| touch_page(set.pages[c].0), |p, c| p.range(*c));
    }
}

fn build(random: &mut Random, keys: &[Key]) -> (Vec<Vec<u8>>, ([u8; 16], u64, (u64, [u8; 32]), u8, u64)) {
    let mut pages: Vec<Vec<u8>> = vec![];
    let mut names = keys.to_vec();
    let mut children: Vec<Child> = vec![];
    let mut level = 0u8;
    loop {
        let (mut above, mut next) = (vec![], vec![]);
        let mut from = 0;
        while from < names.len() {
            let limit = 16384 * (55 + random.below(45)) / 100;
            let below = if level == 0 { &[][..] } else { &children[from..] };
            let (page, n, entries) = fill_page(random, &names[from..], level, below, limit);
            above.push(names[from].clone());
            next.push((pages.len() as u64, Sha256::digest(&page).into(), entries));
            pages.push(page);
            from += n;
        }
        level += 1;
        if let [(index, digest, entries)] = next[..] {
            return (pages, (GROUP, GENERATION, (index, digest), level, entries));
        }
        names = above;
        children = next;
    }
}

fn reads(only: &str, seed: u64) {
    for (i, (shape, kind, count)) in [
        ("counter-300k", Kind::Counter, 300_000),
        ("path-100k", Kind::Path, 100_000),
        ("tables-60k", Kind::ManyTables, 60_000),
        ("uuid-3k", Kind::Uuid, 3_000),
    ].into_iter().enumerate() {
        let mut random = Random(0x77_0000 + seed * 1000 + i as u64);
        let keys = key_set(&mut random, kind, count);
        let (pages, root) = build(&mut random, &keys);
        println!("TREE {shape} entries={} height={} pages={}", root.4, root.3, pages.len());
        let off = kasumi_kv_off::m55bench::Tree::new(&pages, root);
        let on = kasumi_kv_on::m55bench::Tree::new(&pages, root);
        let off2 = kasumi_kv_off2::m55bench::Tree::new(&pages, root);
        let on2 = kasumi_kv_on2::m55bench::Tree::new(&pages, root);
        let l1 = kasumi_kv_l1::m55bench::Tree::new(&pages, root);
        let l2 = kasumi_kv_l2::m55bench::Tree::new(&pages, root);
        macro_rules! six {
            ($name:expr, $cases:expr, |$p:ident, $c:ident| $body:expr) => {{
                let name = format!("{}/{shape}", $name);
                if only.is_empty() || name.contains(only) {
                    let rounds = WARM + ROUNDS;
                    measure(&name, $cases, rounds, &|_| 0, [
                        &|$c| { let $p = &off; $body }, &|$c| { let $p = &on; $body }, &|$c| { let $p = &off2; $body },
                        &|$c| { let $p = &on2; $body }, &|$c| { let $p = &l1; $body }, &|$c| { let $p = &l2; $body },
                    ]);
                }
            }};
        }
        // Every page of every variant is resident before the first batch.
        for key in keys.iter().step_by(8) {
            let raw = (key.0.as_str(), key.1.as_deref());
            black_box((off.get(raw), on.get(raw), off2.get(raw), on2.get(raw), l1.get(raw), l2.get(raw)));
        }
        let mut probes = |n: usize, hit: bool| -> Vec<Key> {
            (0..n * (WARM + ROUNDS)).map(|_| {
                let key = keys[random.below(keys.len())].clone();
                if hit { key } else { between(&mut random, &key) }
            }).collect()
        };
        let (hits, misses) = (probes(512, true), probes(512, false));
        let (cold, long, edits) = (probes(24, true), probes(16, false), probes(48, true));
        let edits: Vec<Key> = edits.into_iter().map(|mut k| { k.1.get_or_insert_with(|| vec![1]); k }).collect();
        six!("get-hit", &hits, |p, c| p.get((&c.0, c.1.as_deref())));
        six!("get-miss", &misses, |p, c| p.get((&c.0, c.1.as_deref())));
        six!("get-uncached", &cold, |p, c| p.get_uncached((&c.0, c.1.as_deref())));
        six!("next", &misses, |p, c| p.next((&c.0, c.1.as_deref())));
        six!("previous", &misses, |p, c| p.previous((&c.0, c.1.as_deref())));
        six!("ordinal-after", &misses, |p, c| p.ordinal_after((&c.0, c.1.as_deref())));
        six!("leaf-after", &misses[..128 * (WARM + ROUNDS)], |p, c| p.leaf_after((&c.0, c.1.as_deref())));
        six!("descend-100", &long, |p, c| p.descend((&c.0, c.1.as_deref())));
        let mut random = Random(seed + 99);
        let ordinals: Vec<u64> = (0..512 * (WARM + ROUNDS)).map(|_| random.next() % root.4).collect();
        six!("at-ordinal", &ordinals, |p, c| p.at_ordinal(*c));
        six!("edit", &edits, |p, c| { let r = p.edit((&c.0, c.1.as_deref())); p.trim(); r });
    }
}

fn main() {
    let status = unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
    assert_eq!(status, 0);
    let mut args = std::env::args().skip(1);
    let group = args.next().unwrap();
    let seed: u64 = args.next().unwrap().parse().unwrap();
    let only = args.next().unwrap_or_default();
    println!("RUN {group} seed={seed} variants={}", NAMES.join(","));
    match group.as_str() {
        "operations" => operations(&only, seed),
        "reads" => reads(&only, seed),
        _ => panic!("operations or reads"),
    }
}
