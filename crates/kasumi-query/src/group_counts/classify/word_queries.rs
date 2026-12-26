//! Measure the classifier in complete resident queries. Keep the same
//! selected documents and groups while varying the ID comparison path.
use super::super::{
    FORCE, Filtered, Force, Lookup, classify, lookup, makoto::query_bench::fixture_by_id, plan,
};
use super::{FixedTiny, PrefixId, ShortId, TinyId};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::{Counts, compare},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, query_memory},
    structured::{IdSet, Posting},
};
use equivalent::Comparable;
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::json;
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Shape {
    Tiny3,
    Fixed7,
    Short8,
    Overlap9,
    Overlap15,
    Pair16,
    Mixed15,
    PrefixTie,
}

impl Shape {
    fn id(self, i: usize) -> String {
        // Every block of 64 short keys shares the first eight bytes.
        // The extrema across all blocks differ in byte zero, so the
        // classifier has to compare both words when the first ties.
        let (block, slot) = (i / 64, i % 64);
        match self {
            Self::Tiny3 => char::from_u32(0x4000 + i as u32).unwrap().to_string(),
            Self::Fixed7 => format!("東{i:04}"),
            Self::Short8 => format!("東{i:05}"),
            Self::Overlap9 => format!("{block:02}東京{}", char::from(b'0' + slot as u8)),
            Self::Pair16 => format!("{block:02}東京{slot:08}"),
            Self::Mixed15 if slot == 0 && block > 0 => format!("{block:02}東京"),
            Self::Mixed15 if slot % 16 == 5 => format!("{block:02}東京{slot:07}é"),
            Self::Overlap15 | Self::Mixed15 => format!("{block:02}東京{slot:07}"),
            // The common prefix permits skipping eight bytes. The next
            // word ties inside a block and requires full string order.
            Self::PrefixTie => format!("東京ID{block:02}東京{slot:03}"),
        }
    }
}

// Use the same prepared key type as the classification tail. The fallback
// for a key outside the encoding's width range is a plain string lookup.
fn probe<K: Comparable<Arc<str>>>(posting: &IdSet, id: &str, key: &Option<K>) -> bool {
    match key {
        Some(key) => posting.contains(key),
        None => posting.contains(id),
    }
}

fn lookups(name: &str, shape: Shape, posting: &IdSet, timed: bool) {
    // A predictor learns the branches of a short sequence that repeats. It then
    // decides the time, and equal code differed by up to half.
    let mut seed = 1_u64;
    let ids: Vec<_> = (0..32768)
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let i = (seed >> 52) as usize;
            (i, shape.id(i))
        })
        .collect();
    macro_rules! measure {
        ($makoto:expr, $rust:expr) => {{
            let samples: Vec<_> = ids
                .iter()
                .map(|(i, id)| {
                    let m = $makoto(id);
                    let r = $rust(id);
                    assert_eq!(probe(posting, id, &m), i % 4 == 0);
                    assert_eq!(probe(posting, id, &r), i % 4 == 0);
                    (id.as_str(), m, r)
                })
                .collect();
            if timed {
                compare(
                    &format!("word_lookup_{name}"),
                    &samples,
                    1,
                    |(id, m, _)| probe(posting, id, m),
                    |(id, _, r)| probe(posting, id, r),
                );
            }
        }};
    }
    match shape {
        Shape::Tiny3 => measure!(TinyId::<false>::new, TinyId::<true>::new),
        Shape::Fixed7 => measure!(FixedTiny::<7, false>::new, FixedTiny::<7, true>::new),
        Shape::PrefixTie => measure!(|s| PrefixId::<false>::new(s, 8), |s| PrefixId::<true>::new(
            s, 8
        )),
        _ => measure!(ShortId::<false>::new, ShortId::<true>::new),
    }
}

fn run(timed: bool) {
    let request = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/rows");
    let limits = Limits::default();
    for (name, shape) in [
        ("tiny3", Shape::Tiny3),
        ("fixed7", Shape::Fixed7),
        ("short8", Shape::Short8),
        ("overlap9", Shape::Overlap9),
        ("overlap15", Shape::Overlap15),
        ("pair16", Shape::Pair16),
        ("mixed15", Shape::Mixed15),
        ("prefix_tie", Shape::PrefixTie),
    ] {
        // Larger 8-byte batches already use SuffixId at offset zero.
        // Stay below the threshold to exercise ShortId in the actual query.
        let selected: usize = if matches!(shape, Shape::Short8) {
            62
        } else {
            158
        };
        let bins = [0, 1, 2, 3].map(|i| (selected - i).div_ceil(4));
        let rows = fixture_by_id(Some((4, selected)), |i| shape.id(i));
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        assert_eq!(tree.ids.len(), 4096);
        let Posting::Many(ids) =
            &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("expected a resident posting")
        };
        assert_eq!(ids.len(), selected);
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        let postings: Vec<_> = tree.fields["/region"]
            .entries
            .values()
            .enumerate()
            .map(|(i, posting)| (posting, i))
            .collect();
        let offset = classify::shared_interval_offset(lo, hi, &postings);
        assert_eq!(
            offset,
            match shape {
                Shape::Short8 => Some(0),
                Shape::PrefixTie => Some(8),
                _ => None,
            }
        );
        let field = &tree.fields["/region"];
        let Posting::Many(missing) = &field.entries[&Scalar::Missing] else {
            panic!("expected missing-value posting")
        };
        assert_eq!(missing.len(), 1024);
        lookups(name, shape, missing, timed);
        let cancel = QueryCancellation::default();
        let count = |set: &IdSet| {
            classify::counts(
                field,
                set,
                Some(tree.ids.len()),
                &cancel,
                &mut query_memory(),
            )
            .unwrap()
        };
        let expected = match shape {
            Shape::Tiny3 => Lookup::Tiny,
            Shape::Fixed7 => Lookup::FixedTiny,
            Shape::Short8 => {
                assert!(tree.ids.iter().all(|id| id.len() == 8));
                Lookup::Short
            }
            _ => {
                let start = offset.unwrap_or(0);
                let a = shape.id(1);
                let b = shape.id(2);
                assert_eq!(
                    &a.as_bytes()[start..start + 8],
                    &b.as_bytes()[start..start + 8]
                );
                assert_ne!(a, b);
                Lookup::Inspect
            }
        };
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&request);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(
            oracle.aggregates,
            [
                json!({"group":{}, "values":{"rows":bins[0]}}),
                json!({"group":{"region":null}, "values":{"rows":bins[1]}}),
                json!({"group":{"region":"g02"}, "values":{"rows":bins[2]}}),
                json!({"group":{"region":"g03"}, "values":{"rows":bins[3]}}),
            ]
        );
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                // Interleaved regions let the initial cursor consume at
                // most one candidate. Both possible starts use this path.
                for first in ids.iter().take(2) {
                    assert_eq!(lookup(first.len(), lo.len(), hi.len(), selected), expected);
                }
                let mut memory = query_memory();
                let counts = plan(
                    tree,
                    &request,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap()
                .expect("posting plan");
                let Filtered::ByValue(actual) = &counts.filtered else {
                    panic!("expected classification for {name}")
                };
                assert_eq!(&actual[..4], &bins);
                assert_eq!(count(ids), *actual);
                counts.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                assert_eq!(execute(&request).unwrap(), oracle, "{name}");
            });
        }
        if timed {
            Counts.compare(
                &format!("word_classify_{name}"),
                std::slice::from_ref(ids),
                4,
                |set| count(set),
            );
            Counts.compare(
                &format!("word_query_{name}"),
                std::slice::from_ref(&request),
                4,
                |q| execute(q).unwrap(),
            );
        }
    }
}

#[test]
fn word_classification_matches_document_reads() {
    run(false);
}

#[test]
#[ignore = "paired release-mode classified grouped-count queries"]
fn bench_makoto_word_queries() {
    run(true);
}
