//! A different probe schedule can give identical totals while reading more
//! documents. Check the exact sequence of loans before timing resident queries.
use super::{
    Aggregation, FORCE, Filter, Fixture, FixtureQueries, Force, Limits, PATH, Path,
    QueryCancellation, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, Result, json,
    pending_document_mut, query_memory,
};
use crate::{
    CollectionRecords, DocumentSource, Header, ReadResult, Record, SourceIdentity,
    paired_bench::{CountSchedule, CountSeed, Counts},
};
use kasumi_types::CollectionDefinition;
use std::{cell::RefCell, convert::Infallible};

pub(super) struct Trace<'a> {
    pub(super) resident: ResidentSource<'a>,
    pub(super) reads: RefCell<Vec<usize>>,
}

impl CollectionRecords for Trace<'_> {
    type Failure = Infallible;

    fn identity(&self) -> SourceIdentity<'_> {
        self.resident.identity()
    }

    fn definition(&self) -> &CollectionDefinition {
        self.resident.definition()
    }

    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.resident.visit_records(lend)
    }
}

impl DocumentSource for Trace<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.resident.indexes()
    }

    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.reads.borrow_mut().push(id.parse().unwrap());
        self.resident.with_record(id, version, cancellation, lend)
    }

    fn header_after<T>(
        &self,
        after: Option<&str>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.resident.header_after(after, cancellation, lend)
    }
}

// The postings interleave in document order. Spell out the seed slots
// independently of the code that decides when to probe.
fn seeds(buckets: usize, slots: &[usize]) -> Vec<usize> {
    (0..buckets)
        .flat_map(|bucket| slots.iter().map(move |slot| slot * buckets + bucket))
        .collect()
}

fn run(timed: bool) {
    let mut data = Fixture::new(true);
    let query = QueryRequest::new("orders")
        .filter(Filter::new().gte("/bucket", 0).lt("/bucket", 32))
        .group_by(["/tag"])
        .aggregate("rows", Aggregation::count());
    let limits = Limits {
        max_query_candidates: 256,
        max_query_groups: 32,
        ..Limits::default()
    };

    // At each posting boundary two misses precede a seed with no tail.
    // Only the first posting can probe its first ID. All later ones skip
    // opportunity three, then hit at four and reset.
    let mut boundary = seeds(16, &[0, 1, 13, 14, 15]);
    boundary.remove(1);
    // Eight sampled seeds precede the global ID merge, which must skip them.
    let mut fallback: Vec<_> = (0..8).map(|slot| slot * 16).collect();
    fallback.extend((0usize..256).filter(|id| !id.is_multiple_of(16) || *id >= 128));

    for (name, tags, expected) in [
        // The third ID could start a long run, but probing resumes at four.
        (
            "gap",
            b"abcccccccccccccc".as_slice(),
            seeds(16, &[0, 1, 2, 3]),
        ),
        // The last possible hit before the eight-seed fallback.
        (
            "eighth",
            b"abcdefghhhhhhhhh",
            seeds(16, &[0, 1, 2, 3, 4, 5, 6, 7]),
        ),
        (
            "reset",
            b"aabbccddeeffgghh",
            seeds(16, &[0, 2, 4, 6, 8, 10, 12, 14]),
        ),
        ("boundary", b"aaaaaaaaaaaaabcd", boundary),
        ("long", &[b'a'; 64], seeds(4, &[0])),
        ("fallback", b"abcdefghijklmnop", fallback),
    ] {
        let buckets = 256 / tags.len();
        let docs = &mut data.rows.get_mut("orders").unwrap().documents;
        let mut totals = [0usize; 32];
        for i in 0..256 {
            let bucket = i % buckets;
            let tag = (2 * bucket + usize::from(tags[i / buckets] - b'a')) % 32;
            totals[tag] += 1;
            let doc = pending_document_mut(docs.get_mut(&format!("{i:04}")).unwrap());
            doc.body = json!({"bucket":bucket});
            match tag {
                0 => {}
                1 => doc.body["tag"] = json!(null),
                _ => doc.body["tag"] = json!(format!("g{tag:02}")),
            }
        }
        data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
        let source = Trace {
            resident: ResidentSource {
                collection: &data.rows["orders"],
                indexes: &data.indexes,
            },
            reads: RefCell::default(),
        };
        let execute =
            |q: &QueryRequest, cap: &Limits| data.indexes.execute_fixture(&data.rows, q, cap);
        PATH.set(Path::Other);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query, &limits);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(PATH.get(), Path::Other);
        let counts: Vec<_> = totals
            .into_iter()
            .filter(|&n| n != 0)
            .map(|n| json!(n))
            .collect();
        assert!(
            oracle
                .aggregates
                .iter()
                .map(|row| &row["values"]["rows"])
                .eq(&counts),
            "{name}"
        );
        let tight = Limits {
            max_query_groups: counts.len() - 1,
            ..limits.clone()
        };
        let route = if name == "fallback" {
            Path::Bins { ranked: false }
        } else {
            Path::Runs
        };
        for (component, rust) in [
            (Counts, false),
            (CountSchedule, true),
            (CountSeed, true),
            (Counts, true),
        ] {
            component.with_rust(rust, || {
                PATH.set(Path::Other);
                let result = data
                    .indexes
                    .execute_with_cancellation(
                        &source,
                        &query,
                        &limits,
                        &QueryCancellation::default(),
                        &mut query_memory(),
                    )
                    .unwrap();
                assert_eq!(result, oracle, "{name}");
                assert_eq!(PATH.get(), route, "{name}");
                assert_eq!(source.reads.take(), expected, "{name}");
                assert_eq!(
                    execute(&query, &tight).unwrap_err().message,
                    "query group budget exceeded",
                    "{name}",
                );

                PATH.set(Path::Other);
                let mut memory = query_memory();
                let error = data
                    .indexes
                    .execute_with_cancellation(
                        &source.resident,
                        &query,
                        &limits,
                        &QueryCancellation::after_checks(128),
                        &mut memory,
                    )
                    .map_err(ReadFailure::into_query_error)
                    .unwrap_err();
                assert_ne!(PATH.get(), Path::Other, "{name}");
                assert_eq!(error.message, "query work cancelled");
                assert_eq!(memory.live_bytes(), 0);
            });
        }
        if timed {
            for (component, scope) in [
                (CountSchedule, "only_query"),
                (CountSeed, "seed_query"),
                (Counts, "query"),
            ] {
                component.compare(
                    &format!("schedule_{scope}_{name}"),
                    std::slice::from_ref(&query),
                    4,
                    |q| execute(q, &limits).unwrap(),
                );
            }
        }
    }
}

#[test]
fn probe_schedule_preserves_reads_counts_and_limits() {
    run(false);
}

#[test]
#[ignore = "paired release-mode probe scheduling and seed accounting in ordered queries"]
fn bench_makoto_schedule_queries() {
    run(true);
}
