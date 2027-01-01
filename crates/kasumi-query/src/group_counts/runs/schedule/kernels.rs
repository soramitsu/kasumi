//! Compare the three scalar decisions without posting or document access.
use super::{Schedule, inline};
use crate::paired_bench::compare;

// SAFETY: The exports use only fixed-width integers and are total, including
// the modular seed increment at the unrepresentable posting length.
unsafe extern "C" {
    safe fn makoto_6kasumi_8schedule_probe(opportunity: u64) -> u8;
    safe fn makoto_6kasumi_8schedule_advance(opportunity: u64, run: u64) -> u64;
    safe fn makoto_6kasumi_8schedule_seed(tail: u64) -> u64;
}

fn state<const RUST: bool>(opportunity: usize) -> Schedule {
    Schedule {
        opportunity,
        rust_schedule: RUST,
        rust_seed: RUST,
    }
}

#[test]
fn powers_neighbours_and_counter_limits_match_rust_and_c() {
    let boundaries = (0..usize::BITS).flat_map(|bit| {
        let power = 1usize << bit;
        [power - 1, power, power + 1]
    });
    for n in (0..=65535)
        .chain(boundaries)
        .chain([usize::MAX - 1, usize::MAX])
    {
        let reference = state::<true>(n);
        let generated = state::<false>(n);
        let word = n as u64;
        assert_eq!(generated.probe(), reference.probe());
        assert_eq!(
            makoto_6kasumi_8schedule_probe(word),
            u8::from(reference.probe())
        );
        for run in [0, 1, 2, 257, u64::MAX] {
            assert_eq!(generated.advance(run), reference.advance(run));
            assert_eq!(
                makoto_6kasumi_8schedule_advance(word, run),
                reference.advance(run) as u64
            );
        }
        if word < u64::MAX {
            assert_eq!(generated.seed(word), reference.seed(word));
            assert_eq!(makoto_6kasumi_8schedule_seed(word), reference.seed(word));
        }
    }
    // The raw export defines this value. A posting with a consumed seed
    // cannot supply a tail of this size to the host method.
    assert_eq!(inline::makoto_6kasumi_8schedule_seed(u64::MAX), 0);
    assert_eq!(makoto_6kasumi_8schedule_seed(u64::MAX), 0);
}

#[test]
#[ignore = "paired release-mode probe, advance and seed decisions"]
fn bench_makoto_schedule_steps() {
    let pool = [
        (1usize, 1u64),
        (2, 2),
        (3, 1),
        (4, 257),
        (7, 1),
        (1 << 63, u64::MAX),
        (usize::MAX - 1, 3),
        (usize::MAX, 1),
    ];
    // The same four distributions measure each entry with and without a
    // native call. A run already includes one seed, so its tail is run - 1.
    for (name, fixed) in [
        ("miss", Some(2)),
        ("hit", Some(3)),
        ("limit", Some(7)),
        ("mixed", None),
    ] {
        let inputs: Vec<_> = (0usize..4096)
            .map(|i| pool[fixed.unwrap_or_else(|| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61)])
            .collect();
        let opportunities: Vec<_> = inputs.iter().map(|&(n, _)| n).collect();
        let tails: Vec<_> = inputs
            .iter()
            .map(|&(_, run)| {
                if name == "limit" {
                    u64::MAX - 1
                } else {
                    run - 1
                }
            })
            .collect();
        let probe = |&n: &usize| state::<true>(n).probe();
        let advance = |&(n, run): &(usize, u64)| state::<true>(n).advance(run);
        let seed = |&n: &u64| state::<true>(1).seed(n);
        compare(
            &format!("schedule_probe_{name}"),
            &opportunities,
            32,
            |&n| state::<false>(n).probe(),
            probe,
        );
        compare(
            &format!("schedule_advance_{name}"),
            &inputs,
            32,
            |&(n, run)| state::<false>(n).advance(run),
            advance,
        );
        compare(
            &format!("schedule_seed_{name}"),
            &tails,
            32,
            |&n| state::<false>(1).seed(n),
            seed,
        );
        compare(
            &format!("schedule_c_probe_{name}"),
            &opportunities,
            32,
            |&n| makoto_6kasumi_8schedule_probe(n as u64) != 0,
            probe,
        );
        compare(
            &format!("schedule_c_advance_{name}"),
            &inputs,
            32,
            |&(n, run)| makoto_6kasumi_8schedule_advance(n as u64, run) as usize,
            advance,
        );
        compare(
            &format!("schedule_c_seed_{name}"),
            &tails,
            32,
            |&n| makoto_6kasumi_8schedule_seed(n),
            seed,
        );
    }
}
