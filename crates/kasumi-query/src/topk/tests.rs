//! Compare the kernels with `BinaryHeap`, `cancellation::smallest` and
//! `rank_groups`, for every budget and at every cancellation check.
use super::*;
use crate::cancellation::checks_left;
use crate::groups::{Directed, GroupOrder};
use crate::paired_bench::TopK;
use crate::{QueryMemory, QueryWorkspace, Scalar, rank_groups};
use kasumi_types::QueryRequest;
use std::collections::{BTreeMap, BinaryHeap};

/// A generator with a fixed seed (SplitMix64).
pub(crate) struct Random(pub(crate) u64);

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Counts that stress a selection: equal, rising, falling, few values, many
/// values, one outlier, long runs and a saw.
pub(crate) fn counts(shape: usize, n: usize, random: &mut Random) -> Vec<usize> {
    let outlier = random.below(n.max(1));
    (0..n)
        .map(|i| match shape {
            0 => 3,
            1 => i + 1,
            2 => n - i,
            3 => 1 + random.below(3),
            4 => 1 + random.below(4 * n),
            5 => 2 + usize::from(i == outlier),
            6 => 1 + i / 5 % 4,
            _ => 1 + i * 7 % 11,
        })
        .collect()
}
pub(crate) const SHAPES: usize = 8;

/// Records every request for more memory and refuses those above a limit.
pub(crate) struct Ledger {
    pub(crate) limit: u64,
    pub(crate) calls: Vec<u64>,
}

impl QueryWorkspace for Ledger {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        self.calls.push(bytes);
        if bytes > self.limit {
            return Err(crate::scalar::exhausted("fixture ledger refused"));
        }
        Ok(())
    }
}

/// What a caller can see of an operation: the result or the error, and the
/// memory it holds, held and asked for.
pub(crate) type Seen<T> = (std::result::Result<T, String>, u64, u64, Vec<u64>);

pub(crate) fn seen<T>(
    limit: u64,
    checks: Option<usize>,
    run: impl FnOnce(&QueryCancellation, &mut QueryMemory<Ledger>) -> Result<T>,
) -> Seen<T> {
    let token = checks.map_or_else(Default::default, QueryCancellation::after_checks);
    let calls = Vec::new();
    let mut memory = QueryMemory::empty(Ledger { limit, calls });
    let result = run(&token, &mut memory).map_err(|e| format!("{:?} {}", e.code, e.message));
    let calls = memory.workspace().calls.clone();
    (result, memory.live_bytes(), memory.peak_bytes(), calls)
}

/// Both implementations agree when `run` is cancelled at each of its checks,
/// refused each of its reservations, or neither. Returns the checks made.
pub(crate) fn agree<T: std::fmt::Debug + PartialEq>(
    label: &dyn std::fmt::Debug,
    run: impl Fn(&QueryCancellation, &mut QueryMemory<Ledger>) -> Result<T>,
) -> usize {
    let both = |limit, checks| {
        let [rust, makoto] =
            [true, false].map(|rust| TopK.with_rust(rust, || seen(limit, checks, &run)));
        assert_eq!(makoto, rust, "{label:?} limit {limit} checks {checks:?}");
        rust
    };
    let plain = both(u64::MAX, None);
    for &bytes in &plain.3 {
        let _ = both(bytes - 1, None);
    }
    // The first allowance that suffices is the number of checks.
    let mut checks = 0;
    loop {
        let limited = both(u64::MAX, Some(checks));
        if limited
            .0
            .as_ref()
            .err()
            .is_none_or(|e| !e.ends_with("query work cancelled"))
        {
            assert_eq!(limited, plain, "{label:?}");
            return checks;
        }
        checks += 1;
    }
}

fn drained(words: &mut [u64], rest: u64, budget: u64) -> (u64, u64) {
    let len = words.len() as u64;
    let mut state = Drain {
        build: len / 2,
        end: len,
        rest,
    };
    let (mut steps, mut calls) = (0, 0);
    loop {
        let spent = drain(&mut (&mut *words).into(), &mut state, budget);
        if spent == 0 {
            return (steps, calls);
        }
        // A call finishes the sift in hand, at most two comparisons a level.
        assert!(spent < budget + 2 * u64::from(u64::BITS - len.leading_zeros()) + 1);
        steps += spent;
        calls += 1;
    }
}

#[test]
fn a_sort_resumes_after_every_budget() {
    let mut random = Random(56);
    let mut runs = 0;
    for n in (0..=24).chain([63, 64, 65, 200]) {
        for shape in 0..SHAPES {
            let words: Vec<u64> = counts(shape, n, &mut random)
                .iter()
                .enumerate()
                .map(|(i, &count)| (count as u64) << 32 | i as u64)
                .collect();
            for rest in [0, 1, n / 2, n.saturating_sub(1), n, n + 1] {
                let mut whole = words.clone();
                let (steps, calls) = drained(&mut whole, rest as u64, u64::from(u32::MAX));
                assert!(calls <= 2);
                // The tail is sorted and nothing in front of it is greater.
                let kept = rest.min(n).max(usize::from(n > 0));
                assert!(whole[kept..].is_sorted());
                let front = whole[..kept].iter().max();
                assert!(whole.get(kept).is_none_or(|next| front <= Some(next)));
                let mut all = whole.clone();
                all.sort_unstable();
                let mut expected = words.clone();
                expected.sort_unstable();
                assert_eq!(all, expected);
                for budget in (1..=8).chain([13, 64, steps.max(1), steps + 1]) {
                    let mut parts = words.clone();
                    assert_eq!(drained(&mut parts, rest as u64, budget).0, steps);
                    assert_eq!(parts, whole, "n {n} rest {rest} budget {budget}");
                    runs += 1;
                }
            }
        }
    }
    assert_eq!(runs, 29 * SHAPES * 6 * 12);
}

#[test]
fn a_sort_spends_the_checks_of_the_reference() {
    let mut random = Random(5601);
    for n in 0..80usize {
        for shape in 0..SHAPES {
            let counts = counts(shape, n, &mut random);
            for returned in [0, 1, n / 3, n.saturating_sub(1), n] {
                let returned = returned.min(n);
                let token = QueryCancellation::after_checks(usize::MAX);
                let mut positions: Vec<usize> = (0..n).collect();
                let order = |a: &usize, b: &usize| (counts[*a], a).cmp(&(counts[*b], b));
                crate::cancellation::smallest(&mut positions, returned, &token, order).unwrap();
                let left = checks_left(&token).expect("a limited token");
                let checks = usize::MAX - left;
                let partial = returned < n;
                let flip = if partial { u64::MAX } else { 0 };
                let mut words: Vec<u64> = (0..n)
                    .map(|i| ((counts[i] as u64) << 32 | i as u64) ^ flip)
                    .collect();
                let rest = if partial { n - returned } else { 1 };
                let (steps, _) = drained(&mut words, rest as u64, 16);
                // One check before the sort and one after it.
                assert_eq!(steps as usize + 2, checks, "n {n} returned {returned}");
                if partial {
                    words.reverse();
                }
                let sorted: Vec<usize> = words
                    .iter()
                    .map(|word| (word ^ flip) as u32 as usize)
                    .collect();
                assert_eq!(sorted[..returned], positions[..returned]);
            }
        }
    }
}

/// The selection with `BinaryHeap`, as `whole_lowest` and `top_counts` do it.
fn selected(counts: &[usize], limit: usize, descending: bool) -> Vec<(usize, usize)> {
    let mut heap = BinaryHeap::new();
    for (place, &count) in counts.iter().enumerate() {
        let key = if descending { !count } else { count };
        if heap.len() < limit {
            heap.push((key, place));
        } else if let Some(mut worst) = heap.peek_mut()
            && key < worst.0
        {
            *worst = (key, place);
        }
    }
    let count = |key: usize| if descending { !key } else { key };
    heap.into_iter()
        .map(|(key, place)| (count(key), place))
        .collect()
}

/// `offer` on buffers that are written already.
fn offered(heap: &mut [u64], offers: &[u64], notes: &mut [u32], scan: &mut Scan) -> u8 {
    fn lent<T>(slice: &mut [T]) -> &mut [MaybeUninit<T>] {
        // SAFETY: The types have the same layout, and the kernel only writes
        // complete numbers.
        unsafe { &mut *(slice as *mut [T] as *mut [MaybeUninit<T>]) }
    }
    offer(lent(heap), offers, lent(notes), scan).0
}

#[test]
fn a_selection_keeps_the_array_order_of_the_standard_heap() {
    let mut random = Random(5602);
    for n in 1..60usize {
        for shape in 0..SHAPES {
            let counts = counts(shape, n, &mut random);
            let total: usize = counts.iter().sum();
            for (limit, descending) in [1, 2, 3, 7, n, n + 1]
                .into_iter()
                .flat_map(|limit| [(limit, false), (limit, true)])
            {
                let offers: Vec<u64> = (0..n)
                    .map(|place| (counts[place] as u64) << 32 | place as u64)
                    .collect();
                for batch in [1, 2, 5, n] {
                    // Whatever the buffers hold must not matter.
                    let mut heap: Vec<u64> = (0..limit).map(|_| random.next()).collect();
                    let mut winners = vec![usize::MAX; limit];
                    let mut notes: Vec<u32> = (0..batch).map(|_| random.next() as u32).collect();
                    let mut scan = Scan {
                        limit: limit as u64,
                        descending: descending.into(),
                        left: total as u64,
                        ..Scan::default()
                    };
                    for chunk in offers.chunks(batch) {
                        scan.used = 0;
                        let code = offered(&mut heap, chunk, &mut notes, &mut scan);
                        for note in &notes[..scan.placed as usize] {
                            winners[(note & 0xffff) as usize] =
                                chunk[(note >> 16) as usize] as u32 as usize;
                        }
                        assert!(code <= 1, "code {code}");
                        if code == 1 {
                            break;
                        }
                    }
                    let page: Vec<_> = heap[..scan.len as usize]
                        .iter()
                        .map(|word| {
                            let place = winners[(word & 0xffff) as usize];
                            assert_eq!(place as u64, word >> 16 & 0xf_ffff);
                            (counts[place], place)
                        })
                        .collect();
                    let expected = selected(&counts, limit, descending);
                    assert_eq!(page, expected, "{counts:?} limit {limit} batch {batch}");
                }
            }
        }
    }
}

#[test]
fn invalid_states_have_no_effect() {
    let states = [
        (0, 0, 1, 4),
        (65_537, 0, 1, 4),
        (2, 3, 1, 4),
        (4, 3, 1, 4),
        (1, 0, 1, 4),
        (2, 0, 5, 4),
        (2, 0, 1, 3),
    ];
    for (limit, len, used, notes) in states {
        let (mut heap, offers) = ([7, 8], [1 << 32; 4]);
        let mut notes = vec![9; notes];
        let before = notes.clone();
        let mut scan = Scan {
            limit,
            len,
            used,
            left: 9,
            ..Scan::default()
        };
        assert_eq!(offered(&mut heap, &offers, &mut notes, &mut scan), 4);
        assert_eq!(
            (scan.limit, scan.len, scan.used, scan.left),
            (limit, len, used, 9)
        );
        assert_eq!((heap, notes), ([7, 8], before));
    }
    for (count, place, code) in [(1 << 28, 0, 5), (1, 1 << 20, 5), (10, 0, 3)] {
        for full in [false, true] {
            let mut heap = [if full { 11 << 36 } else { 0 }];
            let mut scan = Scan {
                limit: 1,
                len: full.into(),
                left: if code == 3 { 9 } else { u64::MAX },
                ..Scan::default()
            };
            let offers = [count << 32 | place];
            assert_eq!(offered(&mut heap, &offers, &mut [0], &mut scan), code);
            assert_eq!((scan.used, scan.placed), (0, 0));
        }
    }
    for (build, end, budget) in [(0, 4, 1), (2, 3, 1), (1, 3, 0), (1, 3, 1 << 33)] {
        let mut words = [1, 2, 3];
        let mut state = Drain {
            build,
            end,
            rest: 0,
        };
        let spent = drain(&mut (&mut words[..]).into(), &mut state, budget);
        assert_eq!((spent, words), (0, [1, 2, 3]));
        assert_eq!((state.build, state.end), (build, end));
    }
}

/// Groups of one or two fields with a count, another count and a sum.
pub(crate) fn groups(counts: &[usize], fields: usize) -> BTreeMap<Vec<Directed>, Vec<Accumulator>> {
    let directed = |value: usize| Directed {
        value: Scalar::String(format!("{value:05}").into()),
        descending: false,
    };
    counts
        .iter()
        .enumerate()
        .map(|(i, &count)| {
            let key = match fields {
                1 => vec![directed(i)],
                _ => vec![directed(i / 3), directed(i % 3)],
            };
            let values = vec![
                Accumulator::Count(count as u64),
                Accumulator::Count((count % 3) as u64),
            ];
            (key, values)
        })
        .collect()
}

pub(crate) fn request(fields: usize, sort: &[&str], limit: Option<usize>) -> QueryRequest {
    let group_by = ["/a", "/b"][..fields].to_vec();
    let mut request = serde_json::json!({
        "collection": "docs",
        "group_by": group_by,
        "aggregate": {"n": {"count": "*"}, "m": {"count": "/x"}},
        "sort": sort,
    });
    if let Some(limit) = limit {
        request["limit"] = limit.into();
    }
    serde_json::from_value(request).unwrap()
}

#[test]
fn ranked_groups_agree_at_every_check() {
    let mut random = Random(5603);
    let (mut checks, mut cases) = (0, 0);
    for (fields, sort, ported) in [
        (1, &["/values/n"][..], true),
        (1, &["-/values/n"], true),
        (1, &["/values/m"], true),
        (1, &["-/values/n", "-/group/a"], true),
        (1, &["/values/n", "-/group/a"], true),
        (1, &["/values/n", "/group/a", "/values/m"], true),
        (1, &["-/values/n", "/values/m"], false),
        (1, &["/group/a"], false),
        (2, &["-/values/n"], true),
        (2, &["/values/n", "-/group/a"], false),
    ] {
        for n in [0, 1, 2, 3, 8, 21, 40] {
            for shape in 0..SHAPES {
                let counts = counts(shape, n, &mut random);
                for limit in [None, Some(1), Some(2), Some(5), Some(n.max(1)), Some(n + 3)] {
                    let request = request(fields, sort, limit);
                    let order = GroupOrder::new(&request).unwrap();
                    let aggregates: Vec<_> = request.aggregate.values().collect();
                    let index = |name: &str| request.aggregate.keys().position(|key| key == name);
                    let mut map = groups(&counts, fields);
                    if index("n") > index("m") {
                        map.values_mut().for_each(|values| values.reverse());
                    }
                    let entries: Vec<_> = map.clone().into_iter().collect();
                    let token = QueryCancellation::default();
                    let chosen = rank(&entries, &aggregates, &order, &token).unwrap();
                    assert_eq!(chosen.is_some(), ported && n > 0, "{sort:?}");
                    let label = (fields, sort, limit, &counts);
                    checks += agree(&label, |token, memory| {
                        rank_groups(map.clone(), &aggregates, &order, token, memory)
                            .map(|(entries, chosen, admitted)| (entries.len(), chosen, admitted))
                    });
                    cases += 1;
                }
            }
        }
    }
    println!("{cases} orders with {checks} checks");
}

#[test]
fn counts_that_do_not_fit_stay_with_the_reference() {
    let request = request(1, &["-/values/n"], Some(2));
    let order = GroupOrder::new(&request).unwrap();
    let aggregates: Vec<_> = request.aggregate.values().collect();
    let index = request.aggregate.keys().position(|key| key == "n").unwrap();
    let token = QueryCancellation::default();
    for (count, fits) in [
        (u64::from(u32::MAX), true),
        (1 << 32, false),
        (u64::MAX, false),
    ] {
        let mut map = groups(&[4, 5, 6], 1);
        for (i, values) in map.values_mut().enumerate() {
            values[index] = Accumulator::Count(if i == 1 { count } else { 6 });
        }
        let entries: Vec<_> = map.clone().into_iter().collect();
        let chosen = rank(&entries, &aggregates, &order, &token).unwrap();
        assert_eq!(chosen, fits.then(|| vec![1, 0]));
        agree(&count, |token, memory| {
            rank_groups(map.clone(), &aggregates, &order, token, memory).map(|ranked| ranked.1)
        });
    }
}

/// A sort makes at most 1,024 steps and one sift between two checks.
#[test]
fn a_sort_checks_after_a_bounded_number_of_steps() {
    let mut random = Random(5609);
    let n = 1 << 16;
    let mut words: Vec<_> = (0..n).map(|_| random.next()).collect();
    let mut state = Drain {
        build: n / 2,
        end: n,
        rest: 1,
    };
    let mut calls = 0;
    loop {
        let steps = drain(&mut words.as_mut_slice().into(), &mut state, BUDGET);
        if steps == 0 {
            break;
        }
        assert!(steps <= 1_024 + 2 * 16, "{steps}");
        calls += 1;
    }
    assert!(calls > 500);
    assert!(words.is_sorted());
}
