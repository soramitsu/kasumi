"""km_edit.py TREE: measurement-only edits of a private Kasumi copy.
Adds the generated late entry, a key type that uses it (LateId) and run modes, so that ONE binary holds the shipped form,
the late form and the Rust reference. The timing loop is unchanged. MODES (environment, default 0) lists the pairs to time:
0 shipped Makoto / Rust, 4 late Makoto / Rust, 3 Rust / Rust, 2 shipped / shipped, 5 late Makoto / shipped Makoto."""
import pathlib, sys
Q = pathlib.Path(sys.argv[1]) / "crates/kasumi-query"
def edit(name, *pairs):
    p = Q / name; s = p.read_text()
    for old, new in pairs:
        assert s.count(old) == 1, (name, s.count(old), old)
        s = s.replace(old, new)
    p.write_text(s)
late = '''#[inline(always)]
#[allow(dead_code)]
pub fn lazy_ordering_makoto_6kasumi_5words_pair(v0: u64, v2: u64, tails: Option<impl FnOnce() -> (u64, u64)>) -> ::core::cmp::Ordering {
    let order = v0.cmp(&v2);
    let Some(tails) = tails else { return order; };
    if order.is_ne() { return order; }
    let (v1, v3) = tails();
    v1.cmp(&v3)
}
'''
old = "    let right = if tied { v3 } else { v2 };\n    left.cmp(&right)\n}\n"
if "lazy_ordering_" not in (Q / "makoto/words/inline.rs").read_text():
    edit("makoto/words/inline.rs", (old, old + late))
edit("src/group_counts/classify/words.rs", ("// The caller has checked equal widths in 8..=16.", '''#[cfg(all(test, feature = "makoto-counts"))]
#[inline]
pub(super) fn late_window(left: u64, tail: u64, bytes: &[u8]) -> Ordering {
    let right = u64::from_be_bytes(*bytes.first_chunk().unwrap());
    let end = || u64::from_be_bytes(*bytes.last_chunk().unwrap());
    let tails = (bytes.len() != 8).then_some(|| (tail, end()));
    inline::lazy_ordering_makoto_6kasumi_5words_pair(left, right, tails)
}

// The caller has checked equal widths in 8..=16.'''))
edit("src/group_counts/classify.rs", ("        Lookup::Inspect | Lookup::Short => {\n", '''        #[cfg(all(test, feature = "makoto-counts"))]
        Lookup::Inspect | Lookup::Short if !RUST && crate::paired_bench::CountLate.use_rust() => {
            count_remaining(ids, postings, residual, counts, cancellation, LateId::new)?;
        }
        Lookup::Inspect | Lookup::Short => {
'''), ('''        Some(crate::paired_bench::CountShort) => return contains_with::<false, true>(posting, id),
''', '''        Some(crate::paired_bench::CountShort) => return contains_with::<false, true>(posting, id),
        Some(crate::paired_bench::CountLate) => {
            return if let Posting::Many(keys) = posting
                && let Some(key) = LateId::new(id)
            {
                keys.contains(&key)
            } else {
                posting.contains(id)
            };
        }
'''), ("/// Resident postings can share the same immutable ID allocation.", '''#[cfg(all(test, feature = "makoto-counts"))]
struct LateId<'a>(ShortId<'a, false>);
#[cfg(all(test, feature = "makoto-counts"))]
impl<'a> LateId<'a> {
    fn new(text: &'a str) -> Option<Self> {
        ShortId::new(text).map(Self)
    }
}
#[cfg(all(test, feature = "makoto-counts"))]
impl equivalent::Equivalent<Arc<str>> for LateId<'_> {
    fn equivalent(&self, key: &Arc<str>) -> bool {
        self.0.equivalent(key)
    }
}
#[cfg(all(test, feature = "makoto-counts"))]
impl equivalent::Comparable<Arc<str>> for LateId<'_> {
    #[inline]
    fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering {
        let bytes = key.as_bytes();
        if !eligibility::exact::<false>(bytes.len(), self.0.text.len()) {
            return self.0.text.cmp(key);
        }
        words::late_window(self.0.first, self.0.last, bytes)
    }
}

/// Resident postings can share the same immutable ID allocation.'''))
edit("src/group_counts/classify/word_queries.rs",
     ("use super::{FixedTiny, PrefixId, ShortId, TinyId};", "use super::{FixedTiny, LateId, PrefixId, ShortId, TinyId};"),
     ("        ($makoto:expr, $rust:expr) => {{\n", "        ($makoto:expr, $rust:expr) => { measure!(\"\", $makoto, $rust) };\n        ($kind:expr, $makoto:expr, $rust:expr) => {{\n"),
     ('&format!("word_lookup_{name}")', '&format!("word_lookup_{}{name}", $kind)'),
     ("        _ => measure!(ShortId::<false>::new, ShortId::<true>::new),\n", '''        _ => {
            measure!(ShortId::<false>::new, ShortId::<true>::new);
            measure!("late_", LateId::new, ShortId::<true>::new);
            measure!("same_", ShortId::<true>::new, ShortId::<true>::new);
        }
'''))
edit("src/group_counts/classify/key_bench.rs", ('''            ShortId::<false>::new,
            ShortId::<true>::new,
        );
''', '''            ShortId::<false>::new,
            ShortId::<true>::new,
        );
        let samples = keys(low, high, mismatch);
        check(&format!("late_{label}"), &samples, timed, LateId::new, ShortId::<true>::new);
        check(&format!("same_{label}"), &samples, timed, ShortId::<true>::new, ShortId::<true>::new);
'''))
edit("src/paired_bench.rs", ("        CountPrimaryResident,\n    }\n", "        CountPrimaryResident,\n        CountLate,\n    }\n"),
     ("            let _guard = Restore(RUST.replace(rust.then_some(self)));\n", '''            // The choice is a run-time value in both timed closures.
            let chosen = match (super::MODE.load(std::sync::atomic::Ordering::Relaxed), rust) {
                (0 | 4, true) | (3, _) => Some(self),
                (4 | 5, false) => Some(Component::CountLate),
                _ => None,
            };
            let _guard = Restore(RUST.replace(chosen));
'''),
     ("fn thread_ns() -> u64 {", '''static MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

unsafe extern "C" {
    fn pthread_cpu_number_np(cpu: *mut usize) -> i32;
}
// Apple M2 Ultra: logical CPUs 0-3 and 12-15 are efficiency cores.
#[inline(never)]
fn core() -> char {
    let mut n = 0;
    // SAFETY: n is writable for the call.
    assert_eq!(unsafe { pthread_cpu_number_np(&mut n) }, 0);
    if n % 12 < 4 { 'E' } else { 'P' }
}

fn thread_ns() -> u64 {'''),
     ("    cpu: f64,\n    wall: f64,\n}", "    cpu: f64,\n    wall: f64,\n    core: char,\n}"),
     ("    let start = Instant::now();\n    let cpu = thread_ns();\n    for _ in 0..repeats {", "    let kind = core();\n    let start = Instant::now();\n    let cpu = thread_ns();\n    for _ in 0..repeats {"),
     ("        wall: wall.as_secs_f64() * 1e9 / n,\n    }\n}\n\npub(crate) fn compare<", "        wall: wall.as_secs_f64() * 1e9 / n,\n        core: if core() == kind { kind } else { 'x' },\n    }\n}\n\npub(crate) fn compare<"),
     ("    assert!(!cases.is_empty() && repeats > 0);\n    for (index, case) in cases.iter().enumerate() {\n        assert_eq!(makoto(case), rust(case), \"{name} sample {index}\");\n    }\n",
      '''    assert!(!cases.is_empty() && repeats > 0);
    let modes = std::env::var("MODES").unwrap_or("0".into());
    for mode in modes.split(',') {
        MODE.store(mode.parse().unwrap(), std::sync::atomic::Ordering::Relaxed);
        compare_mode(&format!("{name}@{mode}"), cases, repeats, &makoto, &rust);
    }
    MODE.store(0, std::sync::atomic::Ordering::Relaxed);
}

fn compare_mode<T, U: Debug + PartialEq>(
    name: &str,
    cases: &[T],
    repeats: usize,
    makoto: &impl Fn(&T) -> U,
    rust: &impl Fn(&T) -> U,
) {
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(makoto(case), rust(case), "{name} sample {index}");
    }
'''),
     ("            (time(cases, repeats, &makoto), time(cases, repeats, &rust))", "            (time(cases, repeats, makoto), time(cases, repeats, rust))"),
     ("            let r = time(cases, repeats, &rust);\n            (time(cases, repeats, &makoto), r)", "            let r = time(cases, repeats, rust);\n            (time(cases, repeats, makoto), r)"),
     ("        median(|(m, r)| r.wall / m.wall)\n    );\n", '''        median(|(m, r)| r.wall / m.wall)
    );
    for core in ['P', 'E'] {
        let on: Vec<_> = pairs.iter().filter(|(m, r)| m.core == core && r.core == core).collect();
        if on.is_empty() {
            continue;
        }
        let mid = |f: fn(&(Timing, Timing)) -> f64| {
            let mut v: Vec<_> = on.iter().map(|p| f(p)).collect();
            v.sort_unstable_by(f64::total_cmp);
            (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
        };
        println!(
            "CORE {name} core={core} pairs={} cpu_makoto_ns={:.3} cpu_rust_ns={:.3} cpu_ratio={:.3}",
            on.len(),
            mid(|(m, _)| m.cpu),
            mid(|(_, r)| r.cpu),
            mid(|(m, r)| r.cpu / m.cpu)
        );
    }
'''))
