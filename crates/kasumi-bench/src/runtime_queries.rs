//! An opt-in end-to-end check of complete aggregate and first-page requests.
//! Setup, request construction and answer checks are outside the timer. The
//! Database API includes authorization, worker scheduling and cursor pinning.
use super::*;
use kasumi_bench::corpus_load::{self, BATCH_DOCUMENTS, LoadBatch, LoadBounds, LoadTarget};

struct QueryFixture<'a>(&'a Database);

impl LoadTarget for QueryFixture<'_> {
    async fn send(&self, batch: MutationBatch) -> kasumi_types::Result<WriteReceipt> {
        self.0.mutate(context(0), batch).await
    }

    async fn lookup(&self, key: &str) -> kasumi_types::Result<Option<MutationReceipt>> {
        self.0.operation_receipt(&context(0), key).await
    }

    async fn observe(&self, id: &str) -> kasumi_types::Result<Option<(u64, String)>> {
        let Some(document) = self.0.get(&context(0), "docs", id).await? else {
            return Ok(None);
        };
        let (digest, _) = staged_digest(&CanonicalJsonValue(&document.body))?;
        Ok(Some((document.version, digest)))
    }
}

// Include query workers. Run this test alone, since all threads in the process
// (including any background maintenance) contribute to these CPU samples.
fn cpu_micros() -> u64 {
    let usage = process_usage().expect("process usage");
    let micros = |t: libc::timeval| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64;
    micros(usage.ru_utime) + micros(usage.ru_stime)
}

#[cfg(feature = "load-trace")]
#[derive(Default, Serialize)]
struct LoadSteps {
    originals: u64,
    original_ns: u64,
    uncertain_sends: u64,
    resends: u64,
    resend_ns: u64,
    lookups: u64,
    lookup_ns: u64,
    backoff_ns: u64,
    verified_documents: usize,
    verification_ns: u64,
}

#[cfg(feature = "load-trace")]
impl LoadSteps {
    fn add(&mut self, record: &corpus_load::BatchRecord) {
        for (index, step) in record.steps.iter().enumerate() {
            match step.action {
                "send" => {
                    if index == 0 {
                        self.originals += 1;
                        self.original_ns += step.elapsed_ns;
                    } else {
                        self.resends += 1;
                        self.resend_ns += step.elapsed_ns;
                    }
                    self.uncertain_sends += u64::from(step.outcome == "uncertain");
                }
                "lookup" => {
                    self.lookups += 1;
                    self.lookup_ns += step.elapsed_ns;
                }
                "backoff" => self.backoff_ns += step.elapsed_ns,
                _ => {}
            }
        }
        self.verified_documents += record.effects.as_ref().map_or(0, Vec::len);
        self.verification_ns += record.effects_elapsed_ns;
    }
}

const PAGE: usize = 16;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "release timing on a disposable encrypted database"]
async fn embedded_query_latency() -> BenchmarkResult<()> {
    let documents = std::env::var("KASUMI_BENCH_QUERY_ROWS")
        .map_or(Ok(1024), |n| n.parse::<usize>())
        .context("invalid query fixture size")?;
    let samples = std::env::var("KASUMI_BENCH_QUERY_SAMPLES")
        .map_or(Ok(11), |n| n.parse::<usize>())
        .context("invalid query sample count")?;
    assert!((64..=Limits::default().max_query_candidates).contains(&documents));
    assert!((1..=11).contains(&samples) && samples % 2 == 1);
    let dir = tempfile::tempdir()?;
    let physical = BenchmarkStorage::open(dir.path(), 1)?;
    let databases = Databases::open(&physical, 1, documents, samples, false, None, true).await?;
    let result = run_queries(&physical, &databases, documents, samples).await;
    if let Err(error) = &result {
        // Shutdown may itself return a retained failure. Report both causes.
        eprintln!("benchmark operation failed with {error:#}");
    }
    databases.close().await?;
    result.map_err(BenchmarkFailure::from)
}

async fn run_queries(
    physical: &BenchmarkStorage,
    databases: &Databases,
    documents: usize,
    samples: usize,
) -> Result<()> {
    let db = databases.leader(0).await?;
    // Resolve uncertain setup writes using the same receipt, digest and
    // effect checks as the installed benchmark. Timed queries never retry.
    let bounds = LoadBounds {
        attempts: 6,
        budget_milliseconds: 60_000,
        initial_backoff_milliseconds: 100,
        maximum_backoff_milliseconds: 1_000,
        maximum_affected_batches: documents.div_ceil(BATCH_DOCUMENTS) as u64,
    };
    bounds.validate()?;
    let identity = context(0);
    let scope = MutationReceiptScope {
        tenant: identity.tenant,
        principal: identity.principal,
        incarnation: db.engine().generation()?.incarnation().to_owned(),
    };
    #[cfg(feature = "load-trace")]
    let (storage_start, cpu_start, mut steps) = (
        kasumi_store::test_utils::sync_trace_snapshot(),
        cpu_micros(),
        LoadSteps::default(),
    );
    let load = tokio::time::Instant::now();
    eprintln!("loading rows={documents} samples={samples}");
    db.administer(context(0), Operation::CreateCollection(definition(false)))
        .await?;
    for (sequence, start) in (0..documents).step_by(BATCH_DOCUMENTS).enumerate() {
        let loaded = (start + BATCH_DOCUMENTS).min(documents);
        let batch = LoadBatch::new(
            sequence as u64,
            &(start..loaded).collect::<Vec<_>>(),
            1,
            format!("load-{start}"),
            scope.clone(),
        )?;
        let record = corpus_load::load_batch(&QueryFixture(&db), &batch, &bounds, load).await;
        #[cfg(feature = "load-trace")]
        steps.add(&record);
        if record.resolution != corpus_load::FIRST_ATTEMPT {
            eprintln!(
                "batch at {start} resolution={} steps={:?}",
                record.resolution, record.steps
            );
        }
        ensure!(
            record.settled(),
            "unresolved fixture batch at {start}, failure={:?}",
            record.failure
        );
        if loaded.is_multiple_of(4096) || loaded == documents {
            eprintln!(
                "loaded={loaded} elapsed_s={:.3}",
                load.elapsed().as_secs_f64()
            );
        }
    }
    #[cfg(feature = "load-trace")]
    {
        let elapsed_us = load.elapsed().as_micros();
        let cpu_us = cpu_micros() - cpu_start;
        let mut storage = kasumi_store::test_utils::sync_trace_snapshot();
        for (name, count) in &mut storage {
            *count -= storage_start[name];
        }
        let trace = json!({
            "rows": documents, "elapsed_us": elapsed_us, "cpu_us": cpu_us,
            "steps": steps, "storage": storage,
        });
        eprintln!("load_trace={trace}");
    }
    let mut ids: Vec<_> = (0..documents).map(|id| id.to_string()).collect();
    ids.sort();
    let descending: Vec<_> = (0..documents)
        .rev()
        .take(PAGE)
        .map(|id| id.to_string())
        .collect();
    let rows = QueryRequest::new("docs").select(["/ordinal"]).limit(PAGE);
    let summary = QueryRequest::new("docs")
        .aggregate("present", Aggregation::count_of("/ordinal"))
        .aggregate("first", Aggregation::min("/ordinal"))
        .aggregate("last", Aggregation::max("/ordinal"));
    let only = std::env::var("KASUMI_BENCH_QUERY_CASE").ok();
    let mut ran = false;
    for (label, request, expected) in [
        (
            "indexed_equality",
            rows.clone().filter(Filter::new().eq("/ordinal", 42)),
            vec!["42".into()],
        ),
        ("indexed_summary", summary, Vec::new()),
        ("snapshot_first_page", rows.clone(), ids[..PAGE].to_vec()),
        (
            "descending_first_page",
            rows.sort_desc("/ordinal"),
            descending,
        ),
    ] {
        if only.as_deref().is_some_and(|case| case != label) {
            continue;
        }
        ran = true;
        let reserved = || {
            physical.admissions[0]
                .snapshot()
                .resident_reserved_bytes_by_origin
                .ordinary_operation
        };
        let before = reserved();
        let loads = databases.resources.lock().await.nodes[0]
            .get()
            .cache_stats()?
            .loads;
        eprintln!("starting {label} rows={documents} page={PAGE}");
        let mut elapsed = Vec::with_capacity(samples);
        let mut cpu = Vec::with_capacity(samples);
        // One warmup per query. All first pages retain fewer cursors in
        // total than the default limit and database close releases them.
        for round in 0..=samples {
            let identity = context(0);
            let request = request.clone();
            let initial_cpu = cpu_micros();
            let start = Instant::now();
            let response = db.query(&identity, request).await;
            let micros = start.elapsed().as_secs_f64() * 1e6;
            let used = cpu_micros() - initial_cpu;
            let response = response.map_err(|error| {
                anyhow::anyhow!(
                    "{label} round={round} elapsed_us={micros:.2} cpu_us={used} failed with {error}, admission {:?}",
                    physical.admissions[0].snapshot()
                )
            })?;
            if round != 0 {
                elapsed.push(micros);
                cpu.push(used);
            }
            assert_eq!(response.cursor.is_some(), expected.len() == PAGE);
            assert_eq!(response.rows.len(), expected.len());
            for (row, id) in response.rows.iter().zip(&expected) {
                assert_eq!(&row.id, id);
                assert_eq!(row.body, json!({"ordinal": id.parse::<usize>().unwrap()}));
            }
            if expected.is_empty() {
                assert_eq!(
                    response.aggregates,
                    [json!({
                        "group": {}, "values": {"present":documents, "first":0, "last":documents-1}
                    })]
                );
            }
            drop(response);
            eprintln!(
                "{label} round={round} elapsed_us={micros:.2} cpu_us={used} ordinary_bytes={}",
                reserved()
            );
        }
        let retained = i128::from(reserved()) - i128::from(before);
        let native_reads = databases.resources.lock().await.nodes[0]
            .get()
            .cache_stats()?
            .loads
            - loads;
        elapsed.sort_by(f64::total_cmp);
        cpu.sort_unstable();
        eprintln!(
            "{label} median_us={:.2} cpu_median_us={} samples_us={elapsed:.2?} cpu_us={cpu:?} ordinary_delta_bytes={retained} native_loads={native_reads}",
            elapsed[samples / 2],
            cpu[samples / 2]
        );
    }
    ensure!(ran, "unknown query case {only:?}");
    Ok(())
}
