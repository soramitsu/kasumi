//! Lookups and single comparisons of kasumi-query's ShortId outside the crate: the same imbl set, the unmodified
//! generated inline.rs and the project's harness. One const generic selects how the second word reaches the order.
mod paired_bench;
#[allow(dead_code)] mod w { include!("words_inline.rs"); }
#[allow(dead_code)] mod e { include!("eligibility_inline.rs"); }
use paired_bench::compare;
use std::{cmp::Ordering, sync::Arc};
type IdSet = imbl::OrdSet<Arc<str>>;
struct ShortId<'a, const V: u8> { text: &'a str, first: u64, last: u64 }
impl<'a, const V: u8> ShortId<'a, V> {
    fn new(text: &'a str) -> Option<Self> {
        let b = text.as_bytes();
        (8..=16).contains(&b.len()).then(|| Self { text, first: u64::from_be_bytes(*b.first_chunk().unwrap()), last: u64::from_be_bytes(*b.last_chunk().unwrap()) })
    }
}
const RUST: u8 = 0; const EAGER: u8 = 1; const ALL: u8 = 2; const RUST2: u8 = 3; const OPT: u8 = 4; const BRANCH: u8 = 5;
/// The whole option is read on a tie.
#[inline(always)]
fn lazy_all(v0: u64, v2: u64, tails: impl FnOnce() -> Option<(u64, u64)>) -> Ordering {
    match v0.cmp(&v2) {
        Ordering::Equal => match tails() { Some((v1, v3)) => v1.cmp(&v3), None => Ordering::Equal },
        order => order,
    }
}
/// Today's signature with a branch in the body.
#[inline(always)]
fn branch(v0: u64, v2: u64, tails: Option<(u64, u64)>) -> Ordering {
    let Some((v1, v3)) = tails else { return v0.cmp(&v2); };
    match v0.cmp(&v2) { Ordering::Equal => v1.cmp(&v3), order => order }
}
impl<const V: u8> equivalent::Equivalent<Arc<str>> for ShortId<'_, V> { fn equivalent(&self, key: &Arc<str>) -> bool { self.text == key.as_ref() } }
impl<const V: u8> equivalent::Comparable<Arc<str>> for ShortId<'_, V> {
    #[inline]
    fn compare(&self, key: &Arc<str>) -> Ordering {
        let bytes = key.as_bytes();
        let same = if V == RUST || V == RUST2 { bytes.len() == self.text.len() } else { e::predicate_makoto_6kasumi_11eligibility_exact(bytes.len() as u64, self.text.len() as u64) };
        if !same { return self.text.cmp(key); }
        let (left, tail) = (self.first, self.last);
        let right = u64::from_be_bytes(*bytes.first_chunk().unwrap());
        let end = || u64::from_be_bytes(*bytes.last_chunk().unwrap());
        match V {
            EAGER => w::ordering_makoto_6kasumi_5words_pair(left, right, (bytes.len() != 8).then(|| (tail, end()))),
            ALL => lazy_all(left, right, || (bytes.len() != 8).then(|| (tail, end()))),
            OPT => w::lazy_ordering_makoto_6kasumi_5words_pair(left, right, (bytes.len() != 8).then_some(|| (tail, end()))),
            BRANCH => branch(left, right, (bytes.len() != 8).then(|| (tail, end()))),
            _ => left.cmp(&right).then_with(|| tail.cmp(&end())),
        }
    }
}
fn probe<const V: u8>(set: &IdSet, id: &str, key: &Option<ShortId<'_, V>>) -> bool { match key { Some(k) => set.contains(k), None => set.contains(id) } }
fn order<const V: u8>(key: &Arc<str>, probe: &Option<ShortId<'_, V>>) -> Ordering { equivalent::Comparable::compare(probe.as_ref().unwrap(), key) }

macro_rules! all { ($name:expr, $wanted:expr, $samples:expr, $repeats:expr, |$s:ident, $p:tt| $call:expr) => {
    for v in $wanted { match v {
        "eager" => compare(&format!("{} eager/rust", $name), $samples, $repeats, |$s| { let $p = &$s.3; $call }, |$s| { let $p = &$s.2; $call }),
        "all" => compare(&format!("{} all/rust", $name), $samples, $repeats, |$s| { let $p = &$s.4; $call }, |$s| { let $p = &$s.2; $call }),
        "opt" => compare(&format!("{} opt/rust", $name), $samples, $repeats, |$s| { let $p = &$s.5; $call }, |$s| { let $p = &$s.2; $call }),
        "branch" => compare(&format!("{} branch/rust", $name), $samples, $repeats, |$s| { let $p = &$s.6; $call }, |$s| { let $p = &$s.2; $call }),
        "rust2" => compare(&format!("{} rust2/rust", $name), $samples, $repeats, |$s| { let $p = &$s.7; $call }, |$s| { let $p = &$s.2; $call }),
        _ => panic!("{v}"),
    } }
} }
fn rng(state: &mut u64) -> usize { *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (*state >> 33) as usize }

fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default();
    let wanted: Vec<String> = std::env::args().nth(2).unwrap_or("eager,all,opt,branch,rust2".into()).split(',').map(Into::into).collect();
    let wanted = || wanted.iter().map(String::as_str);
    let shape = |name: &str, i: usize| { let (block, slot) = (i / 64, i % 64); match name {
        "short8" => format!("東{i:05}"),
        "overlap9" => format!("{block:02}東京{}", char::from(b'0' + slot as u8)),
        "overlap15" => format!("{block:02}東京{slot:07}"),
        "pair16" => format!("{block:02}東京{slot:08}"),
        "mixed15" if slot == 0 && block > 0 => format!("{block:02}東京"),
        "mixed15" if slot % 16 == 5 => format!("{block:02}東京{slot:07}é"),
        "mixed15" => format!("{block:02}東京{slot:07}"),
        // tieN: N of the 1,024 stored IDs share each first word. One stored ID in four probes.
        _ => { let n: usize = name.strip_prefix("tie").unwrap().parse().unwrap(); format!("{:08}{:07}", i / (4 * n), i % (4 * n)) } } };
    for name in ["short8", "overlap9", "overlap15", "pair16", "mixed15", "tie1", "tie4", "tie32", "tie128", "tie1024", "varied"] {
        if !name.contains(&filter) { continue; }
        // varied: the sizes of the groups with one first word are 1 to 512, so the level where ties begin is irregular.
        let mut state = 17; let (mut group, mut left) = (0, 0);
        let all: Vec<String> = (0..4096).map(|i| if name == "varied" {
            if left == 0 { group += 1; left = 1 << (rng(&mut state) % 10); } left -= 1; format!("{group:08}{i:07}") } else { shape(name, i) }).collect();
        let set: IdSet = all.iter().step_by(4).map(|s| Arc::<str>::from(s.as_str())).collect();
        assert_eq!(set.len(), 1024);
        // lookup: 1,024 scattered probes, replayed (the project's kernel). long: 32,768 random probes, too many to learn.
        // sorted: the first 158 IDs in order, as a complete query probes them. sorted_long: every ID in order.
        let mut state = 23;
        let orders: [(&str, usize, Vec<usize>); 7] = [
            ("lookup", 4, (0..1024).map(|i| i * 4051 % 4096).collect()),
            ("long", 1, (0..32768).map(|_| (rng(&mut state) >> 7) as usize % 4096).collect()),
            ("sorted", 24, (0..158).collect()),
            // Two controls for the start of the replayed run.
            ("sorted_mid", 24, (1896..2054).collect()),
            ("sorted_end", 24, (3700..3858).collect()),
            ("sorted_long", 1, (0..4096).collect()),
            // The same runs of 158 neighbours as `sorted`, but 128 of them with random starts instead of one replayed.
            ("fresh", 1, (0..128).flat_map(|_| { let a = (rng(&mut state) >> 7) as usize % (4096 - 158); a..a + 158 }).collect()),
        ];
        for (order, repeats, order_ids) in orders {
        if std::env::var("ORDERS").is_ok_and(|o| !o.split(',').any(|x| x == order)) { continue; }
        let ids: Vec<(usize, &String)> = order_ids.into_iter().map(|i| (i, &all[i])).collect();
        let unused: Arc<str> = "".into();
        let samples: Vec<_> = ids.iter().enumerate().map(|(i, &(_, id))| {
            let s = (id.as_str(), &unused, ShortId::<RUST>::new(id), ShortId::<EAGER>::new(id), ShortId::<ALL>::new(id), ShortId::<OPT>::new(id), ShortId::<BRANCH>::new(id), ShortId::<RUST2>::new(id));
            for hit in [probe(&set, id, &s.2), probe(&set, id, &s.3), probe(&set, id, &s.4), probe(&set, id, &s.5), probe(&set, id, &s.6), probe(&set, id, &s.7)] { assert_eq!(hit, ids[i].0 % 4 == 0); }
            s }).collect();
        all!(format!("{order}_{name}"), wanted(), &samples, repeats, |s, k| probe(&set, s.0, k));
        }
    }
    // One comparison against an owned key per sample. The first words tie in `tie` percent of the samples, in random order.
    for tie in [0, 5, 20, 50, 100] {
        let name = format!("single_{tie}");
        if !name.contains(&filter) { continue; }
        let mut state = 99;
        let pairs: Vec<(String, Arc<str>)> = (0..16384).map(|_| { let r = rng(&mut state);
            let (a, b) = (rng(&mut state) % 100_000_000, rng(&mut state) % 100_000_000); let (c, d) = (rng(&mut state) % 10_000_000, rng(&mut state) % 10_000_000);
            (format!("{a:08}{c:07}"), format!("{:08}{d:07}", if r % 100 < tie { a } else { b }).into()) }).collect();
        let samples: Vec<_> = pairs.iter().map(|(id, key)| (id.as_str(), key, ShortId::<RUST>::new(id), ShortId::<EAGER>::new(id), ShortId::<ALL>::new(id), ShortId::<OPT>::new(id), ShortId::<BRANCH>::new(id), ShortId::<RUST2>::new(id))).collect();
        all!(name, wanted(), &samples, 8, |s, k| order(s.1, k));
    }
    // Four words that are values already, as in the project's word_pair kernels. Nothing is saved by reading late.
    for tie in [0, 5, 20, 50, 100] {
        let name = format!("values_{tie}");
        if !name.contains(&filter) { continue; }
        let mut state = 5; let mut word = || (rng(&mut state) as u64) << 33 ^ rng(&mut state) as u64;
        let cases: Vec<(u64, u64, u64, u64)> = (0..16384).map(|_| { let (a, b, c, d, r) = (word(), word(), word(), word(), word()); (a, b, if (r >> 20) % 100 < tie { a } else { c }, d) }).collect();
        let rust = |&(a, b, c, d): &(u64, u64, u64, u64)| a.cmp(&c).then_with(|| b.cmp(&d));
        for v in wanted() { match v {
            "eager" => compare(&format!("{name} eager/rust"), &cases, 8, |&(a, b, c, d)| w::ordering_makoto_6kasumi_5words_pair(a, c, Some((b, d))), rust),
            "opt" => compare(&format!("{name} opt/rust"), &cases, 8, |&(a, b, c, d)| w::lazy_ordering_makoto_6kasumi_5words_pair(a, c, Some(|| (b, d))), rust),
            "rust2" => compare(&format!("{name} rust2/rust"), &cases, 8, |&(a, b, c, d): &(u64, u64, u64, u64)| a.cmp(&c).then_with(|| b.cmp(&d)), rust),
            _ => {}
        } }
    }
}
