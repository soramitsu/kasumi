//! Differential checks and separate timings for the ABI and the host projection.
use super::{QueryRequest, complete, inline, ranked, selective, within};
use crate::paired_bench::compare;

// SAFETY: Each regenerated C function takes only by-value unsigned integers.
unsafe extern "C" {
    safe fn makoto_6kasumi_7request_ranks(limited: u8, head: u64) -> u8;
    safe fn makoto_6kasumi_7request_complete(n: u64, universe: u64) -> u8;
    safe fn makoto_6kasumi_7request_within(cost: u64, budget: u64) -> u8;
    safe fn makoto_6kasumi_7request_selective(n: u64, universe: u64, ranked: u8) -> u8;
}

const PREFIX: u64 = u64::from_be_bytes(*b"/values/");

#[test]
fn first_key_uses_exactly_eight_bytes_and_limit_presence() {
    let base = QueryRequest::new("orders");
    let check = |request: QueryRequest| {
        for q in [request.clone(), request.clone().limit(0), request.limit(3)] {
            assert_eq!(ranked::<false>(&q), ranked::<true>(&q), "{q:?}");
        }
    };
    check(base.clone());
    for field in [
        "",
        "雪",
        "/values",
        "/values/",
        "/values/雪",
        "/Values/n",
        "/group/n",
    ] {
        check(base.clone().sort_desc(field).sort_asc("/values/n"));
    }
    for position in 0..8 {
        for byte in 0..=u8::MAX {
            let mut head = *b"/values/";
            head[position] = byte;
            if let Ok(field) = std::str::from_utf8(&head) {
                check(base.clone().sort_asc(field));
            }
            for limited in [0, 1, 2, 255] {
                let tag = u8::from(limited == 0 || head == *b"/values/");
                let word = u64::from_be_bytes(head);
                assert_eq!(inline::makoto_6kasumi_7request_ranks(limited, word), tag);
                assert_eq!(makoto_6kasumi_7request_ranks(limited, word), tag);
            }
        }
    }
}

#[test]
fn request_gates_preserve_full_word_boundaries() {
    let words =
        || (0..=128usize).chain([1 << 32, (1 << 63) - 1, 1 << 63, usize::MAX - 1, usize::MAX]);
    for n in words() {
        for u in words() {
            let (x, y) = (n as u64, u as u64);
            let full = complete::<true>(n, u);
            let fits = within::<true>(n, u);
            assert_eq!(complete::<false>(n, u), full);
            assert_eq!(within::<false>(n, u), fits);
            assert_eq!(makoto_6kasumi_7request_complete(x, y), full as u8);
            assert_eq!(inline::makoto_6kasumi_7request_complete(x, y), full as u8);
            assert_eq!(makoto_6kasumi_7request_within(x, y), fits as u8);
            assert_eq!(inline::makoto_6kasumi_7request_within(x, y), fits as u8);
            for rank in [0, 1, 2, 255] {
                let ok = selective::<true>(n, u, rank == 1);
                assert_eq!(selective::<false>(n, u, rank == 1), ok);
                assert_eq!(makoto_6kasumi_7request_selective(x, y, rank), ok as u8);
                assert_eq!(
                    inline::makoto_6kasumi_7request_selective(x, y, rank),
                    ok as u8
                );
            }
        }
    }
}

fn kind(n: usize) -> usize {
    n.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62
}

#[test]
#[ignore = "paired release-mode request decisions"]
fn bench_makoto_request_kernels() {
    let base = QueryRequest::new("orders");
    let page = base.clone().limit(3);
    let group = page.clone().sort_desc("/group/region");
    let requests = [
        ("unlimited", base.sort_asc("/group/region")),
        ("none", page.clone()),
        ("short", page.clone().sort_desc("/values")),
        ("group", group.clone()),
        ("value", page.sort_desc("/values/rows")),
        ("second", group.sort_asc("/values/rows")),
    ];
    for (name, q) in requests {
        compare(
            &format!("request_keys_{name}"),
            &vec![q; 256],
            128,
            ranked::<false>,
            ranked::<true>,
        );
    }
    for shape in ["unlimited", "group", "value", "mixed"] {
        let inputs: Vec<_> = (1..=4096)
            .map(|i| {
                let group = u64::from_be_bytes(*b"/group/r");
                let options = [(0u8, group), (1, group), (1, PREFIX), (1, 0)];
                options[match shape {
                    "unlimited" => 0,
                    "group" => 1,
                    "value" => 2,
                    _ => kind(i),
                }]
            })
            .collect();
        let rust = |&(limited, head): &(u8, u64)| limited == 0 || head == PREFIX;
        compare(
            &format!("request_ranks_{shape}"),
            &inputs,
            32,
            |&(limited, head)| inline::makoto_6kasumi_7request_ranks(limited, head) == 1,
            rust,
        );
        compare(
            &format!("request_c_ranks_{shape}"),
            &inputs,
            32,
            |&(limited, head)| makoto_6kasumi_7request_ranks(limited, head) == 1,
            rust,
        );
    }
    for shape in ["zero", "whole", "partial", "mixed"] {
        let inputs: Vec<_> = (4..4100)
            .map(|u| {
                let n = match shape {
                    "zero" => 0,
                    "whole" => u,
                    "partial" => u - 1,
                    _ => [0, u, u / 2, 1][kind(u)],
                };
                (n, u)
            })
            .collect();
        let rust = |&(n, u): &_| complete::<true>(n, u);
        compare(
            &format!("request_complete_{shape}"),
            &inputs,
            32,
            |&(n, u)| complete::<false>(n, u),
            rust,
        );
        compare(
            &format!("request_c_complete_{shape}"),
            &inputs,
            32,
            |&(n, u)| makoto_6kasumi_7request_complete(n as u64, u as u64) == 1,
            rust,
        );
    }
    for shape in ["equal", "over", "mixed"] {
        let inputs: Vec<_> = (1..=4096)
            .map(|u| {
                let cost = match shape {
                    "equal" => u,
                    "over" => u + 1,
                    _ => [u - 1, u, u + 1, u + 2][kind(u)],
                };
                (cost, u)
            })
            .collect();
        let rust = |&(n, u): &_| within::<true>(n, u);
        compare(
            &format!("request_within_{shape}"),
            &inputs,
            32,
            |&(n, u)| within::<false>(n, u),
            rust,
        );
        compare(
            &format!("request_c_within_{shape}"),
            &inputs,
            32,
            |&(n, u)| makoto_6kasumi_7request_within(n as u64, u as u64) == 1,
            rust,
        );
    }
    for shape in ["half", "over", "unranked", "mixed"] {
        let inputs: Vec<_> = (4..4100)
            .map(|u| {
                let half = u / 2;
                let (n, rank) = match shape {
                    "half" => (half, true),
                    "over" => (half + 1, true),
                    "unranked" => (half, false),
                    _ => [(half, true), (half + 1, true), (half - 1, true), (1, false)][kind(u)],
                };
                (n, u, rank)
            })
            .collect();
        let rust = |&(n, u, r): &_| selective::<true>(n, u, r);
        compare(
            &format!("request_selective_{shape}"),
            &inputs,
            32,
            |&(n, u, r)| selective::<false>(n, u, r),
            rust,
        );
        compare(
            &format!("request_c_selective_{shape}"),
            &inputs,
            32,
            |&(n, u, r)| makoto_6kasumi_7request_selective(n as u64, u as u64, r as u8) == 1,
            rust,
        );
    }
}
