//! Compare the generated scalar and byte-slice exports, then the entire
//! interval decision over real posting endpoints.
use super::super::{IdSet, Posting, shared_interval_offset_with};
use super::{bound, common, enough, inline, required, reserve};
use crate::paired_bench::compare;
use std::sync::Arc;

#[repr(C)]
struct Bytes {
    data: *const u8,
    len: u64,
}

// SAFETY: The scalar exports are total. The slice call is wrapped below.
unsafe extern "C" {
    safe fn makoto_6kasumi_6offset_reserve(width: u64) -> u64;
    safe fn makoto_6kasumi_6offset_required(shared: u64) -> u64;
    safe fn makoto_6kasumi_6offset_bound(shared: u64, width: u64) -> u64;
    safe fn makoto_6kasumi_6offset_enough(shared: u64, required: u64) -> u8;
    fn makoto_6kasumi_6offset_common(a: *const Bytes, b: *const Bytes) -> u64;
}

fn c_common(a: &[u8], b: &[u8]) -> usize {
    let bytes = |s: &[u8]| Bytes {
        data: s.as_ptr(),
        len: s.len() as u64,
    };
    // SAFETY: Both descriptors and their immutable backing slices remain
    // live throughout the synchronous call, which only reads those ranges.
    unsafe { makoto_6kasumi_6offset_common(&bytes(a), &bytes(b)) as usize }
}

#[test]
fn offset_exports_handle_short_widths_and_full_unsigned_range() {
    let widths =
        || (0usize..=32).chain([1 << 32, usize::MAX / 2, 1 << 63, usize::MAX - 1, usize::MAX]);
    for x in widths() {
        let a = x as u64;
        let raw = a.checked_sub(8).unwrap_or(u64::MAX);
        assert_eq!(inline::makoto_6kasumi_6offset_reserve(a), raw);
        assert_eq!(makoto_6kasumi_6offset_reserve(a), raw);
        assert_eq!(reserve::<false>(x), x.checked_sub(8));
        assert_eq!(reserve::<true>(x), x.checked_sub(8));
        assert_eq!(inline::makoto_6kasumi_6offset_required(a), a.min(8));
        assert_eq!(makoto_6kasumi_6offset_required(a), a.min(8));
        assert_eq!(required::<false>(x), x.min(8));
        assert_eq!(required::<true>(x), x.min(8));
        for y in widths() {
            let b = y as u64;
            assert_eq!(inline::makoto_6kasumi_6offset_bound(a, b), a.min(b));
            assert_eq!(makoto_6kasumi_6offset_bound(a, b), a.min(b));
            assert_eq!(bound::<false>(x, y), x.min(y));
            assert_eq!(bound::<true>(x, y), x.min(y));
            assert_eq!(
                inline::makoto_6kasumi_6offset_enough(a, b),
                u8::from(a >= b)
            );
            assert_eq!(makoto_6kasumi_6offset_enough(a, b), u8::from(a >= b));
            assert_eq!(enough::<false>(x, y), x >= y);
            assert_eq!(enough::<true>(x, y), x >= y);
        }
    }
}

#[test]
fn offset_common_stops_on_either_length_or_the_first_different_byte() {
    let check = |a: &[u8], b: &[u8], expected: usize| {
        assert_eq!(inline::makoto_6kasumi_6offset_common(a, b), expected);
        assert_eq!(c_common(a, b), expected);
        assert_eq!(common::<false>(a, b), expected);
        assert_eq!(common::<true>(a, b), expected);
        for cap in [
            0,
            expected.saturating_sub(1),
            expected,
            expected + 1,
            usize::MAX,
        ] {
            let want = cap.min(expected);
            assert_eq!(
                inline::bounded_makoto_6kasumi_6offset_common(a, b, cap),
                want
            );
            assert_eq!(super::bounded::<false>(a, b, cap), want);
            assert_eq!(super::bounded::<true>(a, b, cap.min(a.len())), want);
        }
    };
    check("è".as_bytes(), "é".as_bytes(), 1);
    let bytes: Vec<_> = (0..1025).map(|i| (i * 73) as u8).collect();
    for n in (0..=65).chain([127, 128, 129, 255, 256, 257, 1024]) {
        // Deliberately unaligned, independently owned bytes, including NUL
        // and invalid UTF-8. Move the first mismatch through every position.
        let a = &bytes[1..=n];
        let mut other = vec![0; n + 3];
        let b = &mut other[3..];
        b.copy_from_slice(a);
        check(a, b, n);
        for i in 0..n {
            check(&a[..i], b, i);
            check(a, &b[..i], i);
            b[i] ^= 0x80;
            check(a, b, i);
            b[i] ^= 0x80;
        }
    }
}

type Interval<'a> = (&'a Arc<str>, &'a Arc<str>, &'a [(&'a Posting, usize)]);

fn interval<const RUST: bool>(&(lo, hi, postings): &Interval<'_>) -> Option<usize> {
    shared_interval_offset_with::<RUST>(lo, hi, postings)
}

fn intervals(timed: bool) {
    let check = |name: &str, lo: &str, hi: &str, groups: &[Posting], expected| {
        let endpoints: Vec<_> = groups.iter().enumerate().map(|(i, p)| (p, i)).collect();
        let first = Arc::<str>::from(lo);
        let last = Arc::<str>::from(hi);
        let input = (&first, &last, endpoints.as_slice());
        assert_eq!(interval::<false>(&input), expected, "{name}");
        assert_eq!(interval::<true>(&input), expected, "{name}");
        if timed {
            compare(
                &format!("offset_interval_{name}"),
                &[input],
                8192,
                interval::<false>,
                interval::<true>,
            );
        }
    };
    let one = |s: &str| Posting::One(Arc::from(s));
    let groups = |prefix: &str| {
        (0..4)
            .map(|g| {
                Posting::Many(
                    (g..1024)
                        .step_by(4)
                        .map(|i| Arc::<str>::from(format!("{prefix}{i:08}")))
                        .collect(),
                )
            })
            .collect::<Vec<_>>()
    };
    let lo = "tenant01abcd00000000";
    let hi = "tenant01abcd00001023";
    check("short", "1234567", hi, &[], None);
    check("eight", "12345678", hi, &[one("a")], Some(0));
    check("empty", lo, hi, &[Posting::Many(IdSet::new())], Some(12));
    check("single", lo, hi, &[one("tenant01ab")], Some(10));
    let mut postings = groups("tenant01abcd");
    check("many", lo, hi, &postings, Some(12));
    postings.push(one("tenant01zzzz00000000"));
    check("threshold", lo, hi, &postings, Some(8));
    postings.push(one("tenant02zzzz00000000"));
    check("below", lo, hi, &postings, None);
    check(
        "utf8",
        "tenant01è00000000",
        "tenant01é00000000",
        &[one("tenant01ê")],
        Some(9),
    );
    let domain = "x".repeat(256);
    check(
        "long",
        &format!("{domain}00000000"),
        &format!("{domain}00001023"),
        &groups(&domain),
        Some(256),
    );
}

#[test]
fn offset_intervals_use_all_endpoints_and_skip_empty_postings() {
    intervals(false);
}

// Fixed runs and an eight-way deterministic mixture use the same kernels.
fn sweep<T: Copy>(names: &[&str], pool: [T; 8], n: usize, mut run: impl FnMut(&str, &[T])) {
    for (i, &name) in names.iter().enumerate() {
        run(name, &vec![pool[i]; n]);
    }
    let mixed: Vec<_> = (0..n)
        .map(|i| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        .collect();
    run("mixed", &mixed);
}

#[test]
#[ignore = "paired release-mode offset decisions, C controls and posting intervals"]
fn bench_makoto_offset_kernels() {
    macro_rules! measure {
        ($op:literal, $name:expr, $cases:expr, $repeats:expr, $m:expr, $c:expr, $r:expr) => {{
            compare(
                &format!("offset_{}_{}", $op, $name),
                $cases,
                $repeats,
                $m,
                $r,
            );
            compare(
                &format!("offset_c_{}_{}", $op, $name),
                $cases,
                $repeats,
                $c,
                $r,
            );
        }};
    }
    sweep(
        &["short", "threshold", "long"],
        [7usize, 8, 256, 0, 1, 9, 16, usize::MAX],
        4096,
        |name, cases| {
            measure!(
                "reserve",
                name,
                cases,
                32,
                |&x| reserve::<false>(x),
                |&x| {
                    let n = makoto_6kasumi_6offset_reserve(x as u64);
                    (n != u64::MAX).then_some(n as usize)
                },
                |&x| reserve::<true>(x)
            );
            measure!(
                "required",
                name,
                cases,
                32,
                |&x| required::<false>(x),
                |&x| makoto_6kasumi_6offset_required(x as u64) as usize,
                |&x| required::<true>(x)
            );
        },
    );
    sweep(
        &["below", "equal", "above"],
        [
            (7usize, 8usize),
            (8, 8),
            (9, 8),
            (0, 0),
            (0, 4),
            (3, 2),
            (255, 256),
            (usize::MAX, 1),
        ],
        4096,
        |name, cases| {
            measure!(
                "bound",
                name,
                cases,
                32,
                |&(x, y)| bound::<false>(x, y),
                |&(x, y)| makoto_6kasumi_6offset_bound(x as u64, y as u64) as usize,
                |&(x, y)| bound::<true>(x, y)
            );
            measure!(
                "enough",
                name,
                cases,
                32,
                |&(x, y)| enough::<false>(x, y),
                |&(x, y)| makoto_6kasumi_6offset_enough(x as u64, y as u64) == 1,
                |&(x, y)| enough::<true>(x, y)
            );
        },
    );
    let a = [b'x'; 256];
    let mut b = a;
    b[255] = b'y';
    let pairs: [(&[u8], &[u8]); 8] = [
        (b"", b""),
        (b"tenant0", b"tenant01"),
        (b"00000000", b"10000000"),
        (b"tenant01a", b"tenant01b"),
        (&a[..32], &b[..32]),
        (&a, &b),
        ("tenant01è".as_bytes(), "tenant01é".as_bytes()),
        (b"\xFF\x00\x01", b"\xFF\x00"),
    ];
    sweep(
        &[
            "empty",
            "unequal",
            "first",
            "threshold",
            "equal",
            "long",
            "utf8",
        ],
        pairs,
        1024,
        |name, cases| {
            measure!(
                "common",
                name,
                cases,
                16,
                |&(x, y)| common::<false>(x, y),
                |&(x, y)| c_common(x, y),
                |&(x, y)| common::<true>(x, y)
            );
        },
    );
    intervals(true);
}

// Include both sides of each word boundary, a long input and differing
// lengths. The last run also varies whether the first bytes match.
#[test]
#[ignore = "paired release-mode first-byte comparisons"]
fn bench_makoto_first_mismatches() {
    let a = [0u8; 256];
    let mut b = a;
    b[0] = 0xff;
    let mut late = a;
    late[15] = 1;
    let widths = [
        (1, 1),
        (4, 4),
        (7, 7),
        (8, 8),
        (9, 9),
        (16, 16),
        (256, 256),
        (17, 255),
    ];
    let pairs = widths.map(|(n, m)| (&a[..n], &b[..m]));
    let measure = |name: &str, cases: &[(&[u8], &[u8])]| {
        compare(
            &format!("first_{name}"),
            cases,
            16,
            |&(x, y)| common::<false>(x, y),
            |&(x, y)| common::<true>(x, y),
        );
    };
    sweep(
        &[
            "one", "four", "seven", "eight", "nine", "sixteen", "long", "unequal",
        ],
        pairs,
        1024,
        measure,
    );
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let varied: Vec<_> = (0..1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let (x, y) = pairs[state as usize & 7];
            (
                x,
                if state >> 63 == 0 {
                    y
                } else {
                    &late[..y.len()]
                },
            )
        })
        .collect();
    measure("varied", &varied);
}

// Independently owned, unaligned slices exercise both sides of every
// word boundary. The shorter operand ends before any unequal byte.
#[test]
#[ignore = "paired release-mode bounded equality and empty prefix scans"]
fn bench_makoto_equal_ranges() {
    let a = [0x81; 257];
    let b = [0x81; 259];
    let a = &a[1..];
    let b = &b[3..];
    let lengths = [0, 1, 3, 4, 7, 8, 12, 15, 16, 17, 31, 32, 33, 64, 128, 256];
    let measure = |name: &str, cases: &[(&[u8], &[u8])]| {
        compare(
            &format!("equal_{name}"),
            cases,
            16,
            |&(x, y)| common::<false>(x, y),
            |&(x, y)| common::<true>(x, y),
        );
    };
    for n in lengths {
        let cases = vec![(&a[..n], &b[..n]); 1024];
        measure(&format!("len{n}"), &cases);
    }
    for (name, pair) in [("left", (&a[..0], b)), ("right", (a, &b[..0]))] {
        let cases = vec![pair; 1024];
        measure(name, &cases);
    }
    let inputs: Vec<_> = (0usize..1024)
        .map(|i| lengths[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 60])
        .collect();
    let mixed: Vec<_> = inputs.iter().map(|&n| (&a[..n], &b[..n])).collect();
    measure("mixed", &mixed);
    let partial: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            if i % 2 == 0 {
                (&a[..n], b)
            } else {
                (a, &b[..n])
            }
        })
        .collect();
    measure("partial", &partial);
}

#[test]
#[ignore = "paired release-mode prefix scans around word boundaries"]
fn bench_makoto_medium_ranges() {
    let a = [0x81; 66];
    let mut b = [0x81; 68];
    for n in [31, 32, 33, 34, 39, 40, 41, 47, 48, 49, 63, 64] {
        let x = &a[1..][..n];
        let y = &mut b[3..][..n];
        for (case, at) in [("equal", n), ("middle", 16), ("last", n - 1)] {
            if at < n {
                y[at] ^= 0x80;
            }
            assert_eq!(common::<false>(x, y), at);
            compare(
                &format!("medium_{case}_{n}"),
                &vec![(x, &*y); 1024],
                16,
                |&(x, y)| common::<false>(x, y),
                |&(x, y)| common::<true>(x, y),
            );
            if at < n {
                y[at] ^= 0x80;
            }
        }
    }
}
