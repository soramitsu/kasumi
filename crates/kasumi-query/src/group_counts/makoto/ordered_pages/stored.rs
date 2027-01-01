//! Replay exported field dictionaries through the selected-source API.
//! Check pages against a scan and time counts without loading document bodies.
use super::{
    Aggregation, ErrorCode, Filter, Fixture, FixtureQueries, Limits, QueryCancellation,
    QueryIndexes, QueryRequest, ReadFailure, ResidentSource, Result, candidate::fixture, json,
    query_memory,
};
use crate::{
    CollectionRecords, DocumentSource, FieldPostingRow, FieldPredicate, FieldValue, Header,
    ReadResult, Record, SourceIdentity,
    paired_bench::{Component, CountStoredAdopt, CountStoredLimit, CountStoredStop, Counts},
    structured::posting::stored::take_stored,
};
use kasumi_types::CollectionDefinition;
use std::{
    cell::{Cell, RefCell},
    convert::Infallible,
    ops::Bound,
    sync::Arc,
};

struct Entry {
    tag: u8,
    key: Vec<u8>,
    ids: Vec<String>,
}

// Copy the durable representation before timing. The source resolves
// equality against the encoded keys independently of resident index lookups.
fn directory(indexes: &QueryIndexes) -> Vec<Vec<Entry>> {
    let mut fields = Vec::new();
    indexes
        .visit_field_values(|collection, field, row| {
            assert_eq!(collection, "orders");
            match row {
                FieldPostingRow::Count(n) => {
                    assert_eq!(field, fields.len());
                    fields.push(Vec::with_capacity(n));
                }
                FieldPostingRow::Value { ordinal, value } => {
                    assert_eq!(ordinal, fields[field].len());
                    fields[field].push(Entry {
                        tag: value.tag,
                        key: value.bytes.into_owned(),
                        ids: Vec::new(),
                    });
                }
                FieldPostingRow::Id { ordinal, id } => {
                    fields[field][ordinal].ids.push(id.to_owned())
                }
            }
            Ok::<_, Infallible>(())
        })
        .unwrap();
    fields
}

#[derive(Debug, PartialEq)]
pub(super) enum Visit {
    Rows(usize),
    Range(usize),
    List(usize),
    Unsupported,
}

#[derive(Default)]
struct Trace {
    visits: RefCell<Vec<Visit>>,
    reads: Cell<usize>,
    // Fault injection after the specified posting, even if the leaf
    // restriction discarded every ID the source supplied.
    decline_after: Cell<usize>,
}

struct Source<'a> {
    rows: ResidentSource<'a>,
    fields: &'a [Vec<Entry>],
    trace: Option<&'a Trace>,
}

impl CollectionRecords for Source<'_> {
    type Failure = Infallible;

    fn identity(&self) -> SourceIdentity<'_> {
        self.rows.identity()
    }

    fn definition(&self) -> &CollectionDefinition {
        self.rows.definition()
    }

    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.rows.visit_records(lend)
    }
}

impl DocumentSource for Source<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.rows.indexes()
    }

    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        if let Some(trace) = self.trace {
            trace.reads.set(trace.reads.get() + 1);
        }
        self.rows.with_record(id, version, cancellation, lend)
    }

    fn header_after<T>(
        &self,
        after: Option<&str>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.rows.header_after(after, cancellation, lend)
    }

    fn visit_field_posting(
        &self,
        field: usize,
        predicate: FieldPredicate<'_>,
        cancellation: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        let entries = &self.fields[field];
        let find = |value, kind| -> Result<_> {
            let key = FieldValue::predicate(value, kind)?;
            Ok(entries.binary_search_by(|entry| {
                (entry.tag, entry.key.as_slice()).cmp(&(key.tag, key.bytes.as_ref()))
            }))
        };
        let mut emit = |ids: &[String], visit: fn(usize) -> Visit| -> Result<()> {
            if let Some(trace) = self.trace {
                trace.visits.borrow_mut().push(visit(ids.len()));
            }
            for id in ids {
                cancellation.check()?;
                lend(id)?;
            }
            Ok(())
        };
        match predicate {
            FieldPredicate::Equals { value, kind } => {
                let ids = find(value, kind)?.map_or(&[][..], |i| entries[i].ids.as_slice());
                emit(ids, Visit::Rows)?;
            }
            FieldPredicate::Range { lower, upper, kind } => {
                let bound = |value, after| -> Result<_> {
                    Ok(match find(value, kind)? {
                        Ok(i) => i + usize::from(after),
                        Err(i) => i,
                    })
                };
                let start = match lower {
                    Bound::Included(v) => bound(v, false)?,
                    Bound::Excluded(v) => bound(v, true)?,
                    Bound::Unbounded => entries.partition_point(|entry| entry.tag <= 1),
                };
                let end = match upper {
                    Bound::Included(v) => bound(v, true)?,
                    Bound::Excluded(v) => bound(v, false)?,
                    Bound::Unbounded => entries.len(),
                };
                for entry in &entries[start.min(end)..end] {
                    emit(&entry.ids, Visit::Range)?;
                }
            }
            FieldPredicate::In { values, kind } => {
                // Like the durable source, visit each matching dictionary
                // rank once, in value order regardless of operand order.
                let mut ranks = [0usize; kasumi_types::MAX_FILTER_IN_VALUES];
                let mut n = 0;
                for value in values {
                    if let Ok(i) = find(value, kind)? {
                        ranks[n] = i;
                        n += 1;
                    }
                }
                ranks[..n].sort_unstable();
                for (i, &rank) in ranks[..n].iter().enumerate() {
                    if i == 0 || rank != ranks[i - 1] {
                        emit(&entries[rank].ids, Visit::List)?;
                    }
                }
            }
            FieldPredicate::Exists(_) => {
                if let Some(trace) = self.trace {
                    trace.visits.borrow_mut().push(Visit::Unsupported);
                }
                return Ok(false);
            }
        }
        Ok(!self.trace.is_some_and(|trace| {
            let at = trace.decline_after.get();
            at != 0 && at == trace.visits.borrow().len()
        }))
    }
}

fn queries(timed: bool) {
    use Visit::{Rows, Unsupported};
    const STOP: u8 = 1;
    const ADOPT: u8 = 2;
    const LIMIT: u8 = 4;
    const UNION: u8 = ADOPT | LIMIT;
    const ALL: u8 = STOP | UNION;

    let bucket = |i: usize| Filter::new().eq("/bucket", i);
    let tag = |name: &str| Filter::new().contains("/tags", name);
    let unavailable = || Filter::new().exists("/serial");
    // For a one-short cap, check both the reached decisions and the exact
    // number of source visits before the error terminates the walk.
    // Posting sizes refer to the complete source before applying restrictions.
    let cases = [
        (
            "survive",
            tag("left").and(tag("right")),
            24,
            16,
            STOP,
            (0, 1),
            vec![Rows(24), Rows(24)],
        ),
        // Stop after the second posting, before discovering the missing layout.
        (
            "halt",
            bucket(0).and(bucket(1)).and(unavailable()),
            4,
            0,
            STOP,
            (0, 1),
            vec![Rows(4), Rows(12)],
        ),
        (
            "restrict",
            tag("even").and(bucket(1)),
            12,
            6,
            STOP,
            (0, 1),
            vec![Rows(12), Rows(32)],
        ),
        (
            "leading",
            Filter::or([bucket(5), bucket(6), bucket(0)]),
            4,
            4,
            ADOPT,
            (ADOPT, 3),
            vec![Rows(0), Rows(0), Rows(4)],
        ),
        (
            "shared",
            Filter::or([bucket(1), bucket(1)]),
            12,
            12,
            ADOPT,
            (0, 1),
            vec![Rows(12), Rows(12)],
        ),
        // Drop the partial union and replay the whole filter on resident indexes.
        (
            "fallback",
            Filter::or([bucket(0), unavailable()]),
            64,
            64,
            ADOPT,
            (ADOPT, 2),
            vec![Rows(4), Unsupported],
        ),
        (
            "grow",
            Filter::or([bucket(0), bucket(1)]),
            16,
            16,
            UNION,
            (UNION, 2),
            vec![Rows(4), Rows(12)],
        ),
        // The final posting is entirely redundant, even at the exact cap.
        (
            "overlap",
            Filter::or([tag("left"), tag("right"), tag("right")]),
            32,
            32,
            UNION,
            (UNION, 2),
            vec![Rows(24), Rows(24), Rows(24)],
        ),
        (
            "all",
            Filter::or((0..5).map(bucket)),
            64,
            64,
            UNION,
            (UNION, 5),
            vec![Rows(4), Rows(12), Rows(16), Rows(16), Rows(16)],
        ),
        // The last posting contributes only eight IDs inside the restriction.
        (
            "subset",
            tag("left").and(Filter::or([bucket(0), bucket(1), bucket(2)])),
            24,
            24,
            ALL,
            (0, 1),
            vec![Rows(24), Rows(4), Rows(12), Rows(16)],
        ),
        (
            "nested",
            Filter::or([bucket(1).and(tag("even")), bucket(2)]),
            22,
            22,
            ALL,
            (ALL, 3),
            vec![Rows(12), Rows(32), Rows(16)],
        ),
        (
            "first",
            Filter::or([bucket(0), bucket(1)]).and(tag("even")),
            16,
            8,
            ALL,
            (UNION, 2),
            vec![Rows(4), Rows(12), Rows(32)],
        ),
    ];
    run(
        fixture(),
        "stored",
        cases,
        &[
            (CountStoredStop, "stop_query", STOP),
            (CountStoredAdopt, "adopt_query", ADOPT),
            (CountStoredLimit, "limit_query", LIMIT),
        ],
        take_stored,
        timed,
    );
}

// Label, filter, exact cap, match count, reached decisions, one-short
// failure (decisions and posting count), and expected source trace.
type Case = (
    &'static str,
    Filter,
    usize,
    usize,
    u8,
    (u8, usize),
    Vec<Visit>,
);

pub(super) fn run(
    data: Fixture,
    prefix: &str,
    cases: impl IntoIterator<Item = Case>,
    controls: &[(Component, &str, u8)],
    take: fn() -> u8,
    timed: bool,
) {
    let fields = directory(&data.indexes);
    let source = |trace| Source {
        rows: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        fields: &fields,
        trace,
    };
    let trace = Trace::default();
    let checked = source(Some(&trace));
    let measured = source(None);

    let mut rows = data.rows.clone();
    Arc::make_mut(&mut rows.get_mut("orders").unwrap().definition)
        .indexes
        .clear();
    let build = || QueryIndexes::build_fixture(&rows).unwrap();
    #[cfg(feature = "learned-scan")]
    let scan = QueryIndexes::without_learning_for_test(build);
    #[cfg(not(feature = "learned-scan"))]
    let scan = build();
    let oracle = |q: QueryRequest| {
        scan.execute_fixture(&rows, &q.allow_scan(), &Limits::default())
            .unwrap()
    };

    for (label, filter, cap, matches, mask, (failed, visited), visits) in cases {
        let page = QueryRequest::new("orders").filter(filter);
        let count = page.clone().aggregate("rows", Aggregation::count());
        let expected_page = oracle(page.clone());
        let expected_count = oracle(count.clone());
        assert_eq!(expected_page.rows.len(), matches, "{label}");
        assert_eq!(
            expected_count.aggregates,
            [json!({"group": {}, "values": {"rows": matches}})],
            "{label}"
        );
        let limits = Limits {
            max_query_candidates: cap,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: cap.saturating_sub(1),
            ..limits.clone()
        };
        for (component, scope, bit) in controls.iter().copied().chain([(Counts, "query", mask)]) {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let run = |q: &QueryRequest, limits: &Limits, memory: &mut _| {
                        data.indexes
                            .execute(&checked, q, limits, memory)
                            .map_err(ReadFailure::into_query_error)
                    };
                    let _ = take();
                    for (q, expected) in [(&page, &expected_page), (&count, &expected_count)] {
                        let result = run(q, &limits, &mut query_memory()).unwrap();
                        assert_eq!(&result, expected, "{scope} {label}");
                        assert_eq!(take(), mask, "{scope} {label}");
                        assert_eq!(trace.visits.take(), visits, "{scope} {label}");
                        assert_eq!(trace.reads.take(), expected.rows.len(), "{scope} {label}");

                        if prefix == "leaf"
                            && matches!(
                                visits.last(),
                                Some(Visit::Rows(1..) | Visit::List(1..) | Visit::Range(1..))
                            )
                        {
                            trace.decline_after.set(visits.len());
                            let mut memory = query_memory();
                            let error = run(q, &limits, &mut memory).unwrap_err();
                            trace.decline_after.set(0);
                            assert_eq!(error.code, ErrorCode::Corruption);
                            assert_eq!(error.message, "partial field postings");
                            assert_eq!(take(), mask, "{scope} {label} partial");
                            assert_eq!(trace.visits.take(), visits);
                            assert_eq!(trace.reads.take(), 0);
                            assert_eq!(memory.live_bytes(), 0);
                        }

                        if cap == 0 {
                            continue;
                        }
                        let mut memory = query_memory();
                        let error = run(q, &tight, &mut memory).unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query candidate budget exceeded");
                        assert_eq!(take(), failed, "{scope} {label} short");
                        assert_eq!(
                            trace.visits.take(),
                            visits[..visited],
                            "{scope} {label} short"
                        );
                        assert_eq!(trace.reads.take(), 0);
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                let execute = |q: &QueryRequest| {
                    data.indexes
                        .execute(&measured, q, &limits, &mut query_memory())
                        .unwrap()
                };
                component.compare(
                    &format!("{prefix}_{scope}_{label}"),
                    std::slice::from_ref(&count),
                    32,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn stored_queries_match_scans_and_release_failed_candidates() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode stored postings in complete count queries"]
fn bench_makoto_stored_queries() {
    queries(true);
}
