//! Compare the byte decisions and the complete walk over resolved sort keys.
use super::{GroupSort, inline, makoto, rust};
use crate::{
    group_counts::CountRank,
    groups::GroupOrder,
    paired_bench::{Counts, compare},
};
use kasumi_types::Limits;

// Both exports are total for byte arguments. Regeneration checks their ABI.
unsafe extern "C" {
    safe fn makoto_6kasumi_9direction_lead(kind: u8, descending: u8) -> u8;
    safe fn makoto_6kasumi_9direction_tie(kind: u8, descending: u8) -> u8;
}

fn lead(kind: u8, desc: u8) -> u8 {
    match (kind, desc) {
        (2, 1) => 2,
        (2, _) => 1,
        _ => 0,
    }
}

fn tie(kind: u8, desc: u8) -> u8 {
    match (kind, desc) {
        (2, _) => 0,
        (1, 1) => 2,
        _ => 1,
    }
}

#[test]
fn direction_exports_agree_on_all_byte_inputs() {
    for k in u8::MIN..=u8::MAX {
        for d in u8::MIN..=u8::MAX {
            assert_eq!(inline::makoto_6kasumi_9direction_lead(k, d), lead(k, d));
            assert_eq!(makoto_6kasumi_9direction_lead(k, d), lead(k, d));
            assert_eq!(inline::makoto_6kasumi_9direction_tie(k, d), tie(k, d));
            assert_eq!(makoto_6kasumi_9direction_tie(k, d), tie(k, d));
        }
    }
}

#[test]
fn direction_walk_preserves_repeated_aliases_and_conflicting_groups() {
    use GroupSort::{Group, Value};
    let alphabet = [
        (Group(0), false),
        (Group(0), true),
        (Value(0), false),
        (Value(0), true),
        (Value(1), false),
        (Value(1), true),
    ];
    let mut keys = Vec::new();
    for len in 0..=6 {
        for mut code in 0..alphabet.len().pow(len) {
            keys.clear();
            for _ in 0..len {
                keys.push(alphabet[code % alphabet.len()]);
                code /= alphabet.len();
            }
            assert_eq!(makoto(&keys), rust(&keys), "{keys:?}");
        }
    }
}

#[test]
fn direction_rank_requires_a_limit_and_room_for_all_groups() {
    let mut order = GroupOrder {
        keys: vec![(GroupSort::Value(0), false), (GroupSort::Group(0), true)],
        layout: vec![(0, false)],
        slot: vec![0],
        limit: None,
    };
    for budget in [7, 8, usize::MAX] {
        let limits = Limits {
            max_query_groups: budget,
            ..Limits::default()
        };
        for limit in [None, Some(1), Some(4), Some(5), Some(usize::MAX)] {
            order.limit = limit;
            // After sampling, five groups may remain with an overall bound of eight.
            let expected = limit
                .filter(|&k| k < 5 && 8 <= budget)
                .map(|k| (k, false, true));
            for use_rust in [false, true] {
                let rank =
                    Counts.with_rust(use_rust, || CountRank::from_order(&order, 5, 8, &limits));
                assert_eq!(
                    rank.map(|r| (r.limit, r.descending, r.reverse_ties)),
                    expected
                );
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode count eligibility, tie direction and resolved keys"]
fn bench_makoto_direction_kernels() {
    for (shape, kind) in [("end", 0), ("group", 1), ("alias", 2), ("mixed", 3)] {
        let inputs: Vec<_> = (0..4096usize)
            .map(|i| {
                let bits = (i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61) as u8;
                let k = if kind == 3 {
                    [0, 1, 2, 2][usize::from(bits / 2)]
                } else {
                    kind
                };
                (k, if k == 0 { 0 } else { bits & 1 })
            })
            .collect();
        compare(
            &format!("direction_lead_{shape}"),
            &inputs,
            32,
            |&(k, d)| inline::makoto_6kasumi_9direction_lead(k, d),
            |&(k, d)| lead(k, d),
        );
        compare(
            &format!("direction_c_lead_{shape}"),
            &inputs,
            32,
            |&(k, d)| makoto_6kasumi_9direction_lead(k, d),
            |&(k, d)| lead(k, d),
        );
        compare(
            &format!("direction_tie_{shape}"),
            &inputs,
            32,
            |&(k, d)| inline::makoto_6kasumi_9direction_tie(k, d),
            |&(k, d)| tie(k, d),
        );
        compare(
            &format!("direction_c_tie_{shape}"),
            &inputs,
            32,
            |&(k, d)| makoto_6kasumi_9direction_tie(k, d),
            |&(k, d)| tie(k, d),
        );
    }

    use GroupSort::{Group, Value};
    let high = (Value(0), true);
    let low = (Value(1), false);
    let forward = (Group(0), false);
    let reverse = (Group(0), true);
    let mut long = [high, low].repeat(16);
    long.push(reverse);
    let orders = [
        ("empty", vec![]),
        ("group_first", vec![forward, high]),
        ("default", vec![high]),
        ("reverse", vec![low, reverse]),
        ("aliases", vec![low, high, low]),
        ("conflict", vec![high, low, forward, reverse]),
        ("long", long),
    ];
    let measure = |name: &str, inputs: &[&[(GroupSort, bool)]]| {
        compare(
            &format!("direction_keys_{name}"),
            inputs,
            32,
            |keys| makoto(keys),
            |keys| rust(keys),
        );
    };
    for (name, keys) in &orders {
        measure(name, &vec![keys.as_slice(); 1024]);
    }
    let mixed: Vec<_> = (0..1024usize)
        .map(|i| {
            let index = i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61;
            orders[index % orders.len()].1.as_slice()
        })
        .collect();
    measure("mixed", &mixed);
}
