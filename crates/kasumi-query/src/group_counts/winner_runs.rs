//! Whole-prefix probes over real postings, before the collector builds its page.
use super::{CountRank, FieldIndex, IdSet, Posting, QueryCancellation, Scalar, ScalarType};
use crate::paired_bench::{Counts, compare};

fn field(lengths: &[usize], peak: usize) -> FieldIndex {
    let mut present = IdSet::new();
    let mut equal_pairs = 0;
    let entries = lengths
        .iter()
        .enumerate()
        .map(|(key, &len)| {
            assert!((1..=peak).contains(&len));
            let ids: IdSet = (0..len).map(|i| format!("{key:04}-{i}")).collect();
            present.extend(ids.iter().cloned());
            equal_pairs += (len * (len - 1) / 2) as u128;
            (
                Scalar::String(format!("{key:04}").into()),
                Posting::from_set(&ids),
            )
        })
        .collect();
    assert_eq!(present.len(), lengths.iter().sum::<usize>());
    FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len: peak,
        equal_pairs,
        entries,
        present,
    }
}

// Rank every posting in tie order. If the last requested winner is at the
// certified extreme, its position gives the shortest sufficient prefix.
fn oracle(field: &FieldIndex, rank: CountRank, cap: usize) -> (Option<usize>, usize) {
    let mut lengths: Vec<_> = field.entries.values().map(Posting::len).collect();
    if lengths.iter().all(|&n| n == lengths[0]) {
        return (Some(rank.limit), 0);
    }
    if rank.limit > cap {
        return (None, 0);
    }
    if rank.reverse_ties {
        lengths.reverse();
    }
    let mut ranked: Vec<_> = lengths.into_iter().enumerate().collect();
    ranked.sort_by_key(|&(_, n)| if rank.descending { usize::MAX - n } else { n });
    let (offset, n) = ranked[rank.limit - 1];
    // Every nonuniform fixture includes both a singleton and a triple.
    // A stale upper bound of four cannot certify even a real maximum.
    let target = if rank.descending {
        field.max_posting_len
    } else {
        1
    };
    let prefix = (n == target && offset < cap).then_some(offset + 1);
    (prefix, prefix.unwrap_or(cap))
}

fn probe(name: &str, field: &FieldIndex, rank: CountRank, cap: usize, timed: bool) {
    let rows = field.present.len();
    let (prefix, visits) = oracle(field, rank, cap);
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let token = QueryCancellation::after_checks(visits);
            assert_eq!(
                rank.whole_prefix(field, rows, &token).unwrap(),
                prefix,
                "{name}"
            );
            assert!(token.check().is_err(), "{name}");
            if visits > 0 {
                let cancelled = QueryCancellation::after_checks(visits - 1);
                let err = rank.whole_prefix(field, rows, &cancelled).unwrap_err();
                assert_eq!(err.message, "query work cancelled", "{name}");
            }
        });
    }
    if timed {
        let cancel = QueryCancellation::default();
        let measure = |&(index, order): &(&FieldIndex, CountRank), rust| {
            Counts.with_rust(rust, || order.whole_prefix(index, rows, &cancel).unwrap())
        };
        let repeats = match visits {
            0 => 4096,
            1..=4 => 256,
            _ => 128,
        };
        compare(
            &format!("winner_run_{name}"),
            &[(field, rank)],
            repeats,
            |input| measure(input, false),
            |input| measure(input, true),
        );
    }
}

fn run(timed: bool) {
    let rank = |limit, descending, reverse_ties| CountRank {
        limit,
        descending,
        reverse_ties,
    };
    // The first four keys admit three winners, with a fourth just outside
    // the probe. Use opposite ends of the dictionary for the two orders.
    let mut small = [2; 128];
    let uniform = field(&small, 4);
    small[64] = 3;
    small[65] = 1;
    let none = field(&small, 3);
    small[..5].copy_from_slice(&[3, 3, 1, 3, 3]);
    small[123..].copy_from_slice(&[1, 1, 3, 1, 1]);
    let short = field(&small, 3);
    let stale = field(&small, 4);
    for (name, index, order) in [
        ("uniform", &uniform, rank(5, true, false)),
        ("scan", &short, rank(5, true, false)),
        ("first", &short, rank(1, true, false)),
        ("repeat", &short, rank(2, true, false)),
        ("last", &short, rank(3, true, false)),
        ("beyond", &short, rank(4, true, false)),
        ("reverse_last", &short, rank(3, false, true)),
        ("reverse_beyond", &short, rank(4, false, true)),
        ("none", &none, rank(1, true, false)),
        ("stale", &stale, rank(1, true, false)),
    ] {
        probe(name, index, order, 4, timed);
    }

    // The raw allowance is 65. The absolute cap excludes the third hit
    // at key 65, in either tie direction.
    const N: usize = 65 * 32;
    let mut large = [2; N];
    for position in [1, 64, 65] {
        large[position - 1] = 1;
        large[N - position] = 3;
    }
    let long = field(&large, 3);
    large[..64].fill(3);
    let all = field(&large, 3);
    for (name, index, order) in [
        ("cap_last", &long, rank(2, false, false)),
        ("cap_beyond", &long, rank(3, false, false)),
        ("cap_reverse", &long, rank(2, true, true)),
        ("cap_reverse_miss", &long, rank(3, true, true)),
        ("cap_gate", &all, rank(65, true, false)),
        ("cap_all", &all, rank(64, true, false)),
    ] {
        probe(name, index, order, 64, timed);
    }
}

#[test]
fn prefix_winners_match_full_ranking_and_stop_at_exact_probe_positions() {
    run(false);
}

#[test]
#[ignore = "paired release-mode whole-prefix winner probes"]
fn bench_makoto_winner_runs() {
    run(true);
}
