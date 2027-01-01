//! Resident, complete-result queries with the same documents and query on all
//! paths. Run with --release --features learned-scan and --ignored --nocapture.
use super::*;
use crate::source_test_utils::{
    FixtureQueries, ResidentSource, pending, pending_document_mut, query_memory,
};
use serde_json::json;
use std::{cell::Cell, convert::Infallible, time::Instant};

const ROWS: usize = 100_000;
const PLANS: [&str; 3] = ["scan", "learned", "index"];

fn random(seed: &mut u32) -> usize {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 4) as usize
}

// Arrival rate changes on day 51. A draw from 100 assigns 20 slots to a one-day
// delay and 5 to two days. Shuffling preserves the same exact day frequencies.
fn days() -> Vec<u32> {
    let mut days = Vec::with_capacity(ROWS);
    let mut seed = 726;
    for day in 1u32..=100 {
        let rate = if day <= 50 { 600 } else { 1400 };
        for _ in 0..rate + ((day - 1) % 5) * 65 - 130 {
            let delay = match random(&mut seed) % 100 {
                0..=4 => 2,
                5..=24 => 1,
                _ => 0,
            };
            days.push(day.saturating_sub(delay).max(1));
        }
    }
    assert_eq!(days.len(), ROWS);
    days
}

fn records(days: &[u32]) -> CollectionState {
    CollectionState {
        definition: Arc::new(CollectionDefinition {
            name: "events".into(),
            retention_class: CollectionRetentionClass::Operational,
            write_mode: CollectionWriteMode::Mutable,
            schema: json!({"type":"object"}),
            strict_read_audit: false,
            indexes: Vec::new(),
        }),
        data_epoch: 1,
        documents: days
            .iter()
            .enumerate()
            .map(|(i, day)| {
                let id = format!("evt-{i:05}");
                let doc = pending(Document {
                    id: id.clone(),
                    version: 1,
                    body: json!({"day": day}),
                });
                (id, doc)
            })
            .collect(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    }
}

// A loan counts each access, including a second visit to copy a result row.
struct Counted<'a> {
    source: ResidentSource<'a>,
    loans: Cell<usize>,
}

impl CollectionRecords for Counted<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.source.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.source.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.source.visit_records(lend)
    }
}

impl DocumentSource for Counted<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.source.indexes
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.loans.set(self.loans.get() + 1);
        self.source.with_record(id, version, cancellation, lend)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.source.header_after(after, cancellation, lend)
    }
}

struct Plan {
    rows: BTreeMap<String, CollectionState>,
    indexes: QueryIndexes,
}

impl Plan {
    // Maintain the actual generation on the late write, rather than refitting.
    fn prepare(label: &str, plan: &str, mut state: CollectionState, prior: Option<&Self>) -> Self {
        if plan == "index" {
            Arc::make_mut(&mut state.definition)
                .indexes
                .push(IndexDefinition {
                    name: "day".into(),
                    fields: vec![IndexField {
                        path: "/day".into(),
                        kind: ScalarType::Number,
                    }],
                    unique: false,
                    text: None,
                });
        }
        let rows = BTreeMap::from([("events".into(), state)]);
        let changed = BTreeMap::from([("events".into(), BTreeSet::from(["evt-99999".into()]))]);
        let prepare = || match prior {
            Some(old) => old.indexes.update_fixture(&old.rows, &rows, &changed),
            None => QueryIndexes::build_fixture(&rows),
        };
        let start = Instant::now();
        let indexes = if plan == "scan" {
            QueryIndexes::without_learning_for_test(prepare)
        } else {
            prepare()
        }
        .unwrap();
        let elapsed = start.elapsed().as_secs_f64() * 1e6;
        let operation = if prior.is_some() { "delta" } else { "build" };
        let model = indexes.learned_bytes_for_test("events");
        if plan == "scan" {
            assert_eq!(model, 0);
        }
        // Logical payload of posting handles alone. Excludes tree allocation,
        // value keys, the primary directory and shared strings. Not process RSS.
        let postings: usize = indexes.collections["events"]
            .structured
            .fields
            .values()
            .flat_map(|field| field.entries.values())
            .map(structured::Posting::len)
            .sum();
        let handles = postings * size_of::<Arc<str>>();
        println!(
            "SETUP {label} {plan} {operation}_us={elapsed:.3} model_bytes={model} posting_ids={postings} handle_bytes={handles}"
        );
        Self { rows, indexes }
    }
}

fn plans(name: &str, state: CollectionState, prior: Option<&[Plan; 3]>) -> [Plan; 3] {
    std::array::from_fn(|i| Plan::prepare(name, PLANS[i], state.clone(), prior.map(|p| &p[i])))
}

#[derive(Default)]
struct Samples {
    nanos: Vec<u128>,
    loans: usize,
    peak_bytes: u64,
    matches: usize,
}

impl Samples {
    fn report(mut self, label: &str, shape: &str, plan: &str) {
        self.nanos.sort_unstable();
        let n = self.nanos.len();
        let percentile = |p: usize| self.nanos[(p * n).div_ceil(100) - 1] as f64 / 1000.0;
        println!(
            "QUERY {label} {shape} {plan} n={n} p50_us={:.3} p95_us={:.3} mean_loans={:.1} mean_rows={:.1} workspace_peak_bytes={}",
            percentile(50),
            percentile(95),
            self.loans as f64 / n as f64,
            self.matches as f64 / n as f64,
            self.peak_bytes
        );
    }
}

fn measure(name: &str, plans: &[Plan; 3], shape: &str, filter: impl Fn(u32) -> Filter) {
    let limits = Limits::default();
    let mut samples: [Samples; 3] = Default::default();
    // Every plan runs first, second and last equally often, on the same inputs.
    let orders = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [0, 2, 1],
        [2, 1, 0],
        [1, 0, 2],
    ];
    let starts = [1, 73, 25, 51, 98, 50, 8, 90];
    for i in 0..26 {
        let day = starts[i % starts.len()];
        let query = QueryRequest::new("events").filter(filter(day)).allow_scan();
        let mut expected = None;
        for p in orders[i % orders.len()] {
            let source = Counted {
                source: ResidentSource {
                    collection: &plans[p].rows["events"],
                    indexes: &plans[p].indexes,
                },
                loans: Cell::new(0),
            };
            let mut memory = query_memory();
            let start = Instant::now();
            let response = source
                .indexes()
                .execute(&source, &query, &limits, &mut memory)
                .unwrap();
            let elapsed = start.elapsed();
            let rows = response.rows.len();
            let loans = source.loans.get();
            if p == 0 {
                assert_eq!(loans, ROWS + rows);
            } else if p == 2 {
                assert_eq!(loans, rows);
            }
            if let Some(reference) = &expected {
                assert!(
                    reference == &response,
                    "{name} {shape} day {day} {}",
                    PLANS[p]
                );
            } else {
                expected = Some(response);
            }
            if i >= 2 {
                samples[p].nanos.push(elapsed.as_nanos());
                samples[p].loans += loans;
                samples[p].matches += rows;
                samples[p].peak_bytes = samples[p].peak_bytes.max(memory.peak_bytes());
            }
        }
    }
    if name == "ordered" && shape == "eq" {
        assert!(
            samples[1].loans < samples[0].loans,
            "learned path failed to prune"
        );
    }
    for (sample, plan) in samples.into_iter().zip(PLANS) {
        sample.report(name, shape, plan);
    }
}

fn run(name: &str, plans: &[Plan; 3]) {
    measure(name, plans, "eq", |d| Filter::new().eq("/day", d));
    measure(name, plans, "range", |d| {
        Filter::new().gte("/day", d).lt("/day", d + 3)
    });
    measure(name, plans, "miss", |d| Filter::new().eq("/day", 100 + d));
}

#[test]
#[ignore = "resident release-mode benchmark"]
fn bench_learned_search() {
    let mut events = days();
    let base = plans("ordered", records(&events), None);
    run("ordered", &base);

    let mut late = base[0].rows["events"].clone();
    late.data_epoch += 1;
    let changed = pending_document_mut(late.documents.get_mut("evt-99999").unwrap());
    changed.version += 1;
    changed.body = json!({"day":1});
    run("late", &plans("late", late, Some(&base)));
    drop(base);

    let mut seed = 1983;
    for i in (1..ROWS).rev() {
        events.swap(i, random(&mut seed) % (i + 1));
    }
    run("shuffled", &plans("shuffled", records(&events), None));
}

// Keep the JSON path and record size comparable, but give each document a
// different numeric key. This stresses compaction and point lookup precision.
#[test]
#[ignore = "resident release-mode benchmark for distinct keys"]
fn bench_distinct_keys() {
    let keys: Vec<_> = (0..ROWS as u32).collect();
    let plans = plans("distinct", records(&keys), None);
    measure("distinct", &plans, "eq", |d| {
        Filter::new().eq("/day", d * 1_000)
    });
    measure("distinct", &plans, "range128", |d| {
        let start = d * 1_000;
        Filter::new().gte("/day", start).lt("/day", start + 128)
    });
}
