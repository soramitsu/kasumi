//! Exercise real paired publications and the query worker's bounded reader.
#![allow(
    clippy::result_large_err,
    reason = "The native fixture retains each original failure and its custody."
)]

use super::completion_tests::{OrdinaryFixture, definition};
use crate::document_source::{BYPASS_TEXT_PAGES, DocumentReads};
use crate::test_fixture_failure::FixtureResult;
use anyhow::Result;
use kasumi_query::{DocumentSource, QueryCancellation, QueryMemory, ReadFailure, TextResidency};
use kasumi_store::ordered_pages::{self, PageCache, PageCacheStats, TreeReader, TreeRoot};
use kasumi_types::{
    Aggregation, Analyzer, ErrorCode, IndexDefinition, IndexField, MutationBatch, Operation,
    QueryRequest, QueryResponse, ScalarType, TextIndex, TextSearch, WriteReceipt,
};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn publish(fixture: &OrdinaryFixture, operation: Operation) -> Result<()> {
    let reply = fixture.apply(&fixture.input(operation)?, || {})?;
    serde_json::from_slice::<kasumi_types::Result<WriteReceipt>>(&reply.data)??;
    Ok(())
}

async fn indexed(rows: usize) -> FixtureResult<OrdinaryFixture> {
    let fixture = OrdinaryFixture::new().await?;
    let mut docs = definition();
    docs.indexes.push(IndexDefinition {
        name: "text".into(),
        fields: vec![IndexField {
            path: "/title".into(),
            kind: ScalarType::String,
        }],
        unique: false,
        text: Some(TextIndex {
            analyzer: Analyzer::UnicodeV1,
        }),
    });
    publish(&fixture, Operation::CreateCollection(docs))?;
    for start in (0..rows).step_by(256) {
        let mut batch = MutationBatch::with_key(format!("seed-{start}"));
        for i in start..rows.min(start + 256) {
            let topic = if i % 2 == 0 { "shipping" } else { "inventory" };
            batch = batch.insert(
                "docs",
                format!("doc-{i:05}"),
                json!({"title": format!("Monthly {topic} report for warehouse {}", i % 97)}),
            );
        }
        publish(&fixture, Operation::Mutate(batch))?;
    }
    assert_eq!(
        fixture.engine.generation()?.indexes.text_residency(),
        TextResidency::Directory
    );
    Ok(fixture)
}

fn pages<'a>(fixture: &OrdinaryFixture, reads: &'a DocumentReads) -> &'a PageCache {
    let store = fixture.fixture.stores.application();
    reads
        .shared()
        .expect("selected reader")
        .selected()
        .directory_pages(store.plaintext_memory_owner())
}

// Separate scheduling delays from work on the synchronous query thread.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn thread_cpu() -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is writable for the duration of the call.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(status, 0);
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn thread_cpu() -> Duration {
    Duration::ZERO
}

// Time the query evaluator. Each run takes a fresh shared view and the same
// workspace grant. The reference disables only the two text reader caches.
fn count(
    fixture: &OrdinaryFixture,
    generation: &Arc<crate::Generation>,
    term: &str,
    expected: usize,
    cached: bool,
) -> Result<([Duration; 2], PageCacheStats)> {
    let admission = &fixture.fixture.storage.admission;
    let request = QueryRequest::new("docs")
        .search(TextSearch::new("text", term))
        .aggregate("matches", Aggregation::count());
    let mut memory = QueryMemory::empty(admission.reserve(0, None)?);
    let reads = DocumentReads::new(generation, Instant::now() + Duration::from_secs(120))?;
    let source = reads.source("docs")?;
    let native_cache = || {
        admission
            .snapshot()
            .resident_reserved_bytes_by_origin
            .native_cache
    };
    let before = native_cache();
    let previous = BYPASS_TEXT_PAGES.replace(!cached);
    let cpu = thread_cpu();
    let start = Instant::now();
    let result = generation
        .indexes
        .execute(&source, &request, generation.limits(), &mut memory);
    let elapsed = [start.elapsed(), thread_cpu() - cpu];
    BYPASS_TEXT_PAGES.set(previous);
    let stats = pages(fixture, &reads).stats();
    let during = native_cache();
    reads.finish()?;
    assert_eq!(native_cache(), before);
    assert_eq!(
        result.map_err(crate::index_source::into_anyhow)?,
        QueryResponse {
            revision: 0,
            rows: vec![],
            aggregates: vec![json!({"group": {}, "values": {"matches": expected}})],
            cursor: None,
        }
    );
    if stats.leased != 0 {
        let quote = fixture
            .fixture
            .stores
            .application()
            .plaintext_memory_owner()
            .quote_cache_memory(stats.leased)?;
        assert_eq!(during - before, quote.charged_bytes());
        assert!(stats.charged > 0 && stats.charged <= stats.leased && stats.leased <= stats.budget);
    } else {
        assert_eq!(during, before);
    }
    if !cached {
        assert_eq!((stats.hits, stats.misses, stats.leased), (0, 0, 0));
    }
    Ok((elapsed, stats))
}

#[tokio::test]
async fn persisted_counts_keep_selected_versions_and_fall_back_on_refusal() -> FixtureResult<()> {
    let fixture = indexed(12).await?;
    let old = fixture.engine.generation()?;
    publish(
        &fixture,
        Operation::Mutate(
            MutationBatch::with_key("edit")
                .upsert("docs", "doc-00000", json!({"title":"replaced"}))
                .delete("docs", "doc-00001"),
        ),
    )?;
    let latest = fixture.engine.generation()?;
    for (generation, expected) in [(&old, 12), (&latest, 10)] {
        count(&fixture, generation, "report", expected, false)?;
        let (_, stats) = count(&fixture, generation, "report", expected, true)?;
        assert!(
            stats.hits >= expected as u64 && stats.charged > 0,
            "{stats:?}"
        );
    }
    // Occupy the remaining optional credit. Three mandatory work reserves
    // stay available for the query, including the uncached page workspace.
    let admission = &fixture.fixture.storage.admission;
    let total = fixture.fixture.budget;
    let (work, _) = admission.policy().cache_work_headroom(total);
    let pressure =
        admission.reserve_resident(total - 3 * work - admission.snapshot().reserved_bytes)?;
    let (_, stats) = count(&fixture, &latest, "report", 10, true)?;
    assert!(stats.refusals > 0, "{stats:?}");
    assert_eq!((stats.hits, stats.charged, stats.leased), (0, 0, 0));
    drop((pressure, latest, old));
    fixture.close().await
}

#[tokio::test]
async fn cached_versions_still_check_selection_cancellation_and_deadline() -> FixtureResult<()> {
    let fixture = indexed(3).await?;
    let generation = fixture.engine.generation()?;
    let reads = DocumentReads::new(&generation, Instant::now() + Duration::from_secs(60))?;
    let cache = pages(&fixture, &reads);
    let token = QueryCancellation::default();
    let version = generation.state.collections["docs"].documents["doc-00000"].version();
    let result = reads
        .source("docs")?
        .with_text_shards_until(&token, |shards| {
            let text = cache.stats();
            assert!(text.misses > 0 && text.charged > 0, "{text:?}");
            assert!(shards.current("doc-00000", version)?);
            let both = cache.stats();
            assert!(
                both.misses > text.misses,
                "first primary lookup missed no pages"
            );
            assert!(shards.current("doc-00000", version)?);
            assert!(cache.stats().hits >= both.hits + 2);
            assert!(!shards.current("doc-00000", version - 1)?);
            let limited = kasumi_query::search_text_shards(
                shards,
                &TextSearch::new("text", "report"),
                1,
                &token,
            )
            .unwrap_err();
            assert_eq!(limited.code, ErrorCode::ResourceExhausted);
            assert_eq!(limited.message, "text candidate budget exceeded");
            token.cancel();
            shards.current("doc-00000", version)
        });
    assert!(
        matches!(result, Err(ReadFailure::Query(e)) if e.code == ErrorCode::ResourceExhausted
        && e.message == "query work cancelled")
    );
    publish(
        &fixture,
        Operation::Mutate(MutationBatch::with_key("delete").delete("docs", "doc-00000")),
    )?;
    let next = fixture.engine.generation()?;
    let foreign = next.application_selection.get().unwrap().with_text_records(
        Some(reads.shared().unwrap().selected()),
        &next.state,
        |_, _, _, _| Ok(()),
    );
    assert!(
        foreign
            .unwrap_err()
            .to_string()
            .contains("different native roots")
    );
    let before = cache.stats();
    let expired = DocumentReads::from_shared(&generation, Instant::now(), reads.into_shared());
    let result = expired
        .source("docs")?
        .with_text_shards(|_| -> kasumi_types::Result<()> {
            panic!("expired read reached the shards")
        });
    assert!(
        matches!(result, Err(ReadFailure::Query(e)) if e.message == "document read deadline exceeded")
    );
    assert_eq!(pages(&fixture, &expired).stats(), before);
    expired.finish()?;
    drop((next, generation));
    fixture.close().await
}

#[tokio::test]
async fn cached_text_hit_cannot_outlive_key_access() -> FixtureResult<()> {
    let fixture = indexed(1).await?;
    let generation = fixture.engine.generation()?;
    let reads = DocumentReads::new(&generation, Instant::now() + Duration::from_secs(60))?;
    let version = generation.state.collections["docs"].documents["doc-00000"].version();
    let result = reads.source("docs")?.with_text_shards(|shards| {
        assert!(shards.current("doc-00000", version)?);
        assert!(pages(&fixture, &reads).stats().charged > 0);
        fixture.fixture.stores.application().seal();
        shards.current("doc-00000", version)
    });
    let Err(ReadFailure::Source(error)) = result else {
        panic!("expected original access failure, got {result:?}");
    };
    assert!(
        error
            .0
            .root_cause()
            .to_string()
            .contains("tenant is sealed")
    );
    reads.finish()?;
    drop(generation);
    fixture.close().await
}

// The service rejects new archive placements on text-indexed collections.
// Exercise both persisted archive representations directly on real pages.
#[tokio::test]
async fn cached_primary_excludes_archived_and_hydrated_text_rows() -> FixtureResult<()> {
    use crate::application_records::{current_text_row, primary_header, visit_primary};
    use kasumi_query::RecordKind;
    let fixture = indexed(3).await?;
    {
        let generation = fixture.engine.generation()?;
        let mut state = generation.state.clone();
        let collection = state.collections.get_mut("docs").unwrap();
        let version = collection.documents["doc-00000"].version();
        for id in ["doc-00000", "doc-00001"] {
            collection.archived_documents.insert(
                id.into(),
                Arc::new(kasumi_types::ArchivedDocument {
                    version,
                    archive_id: "archive".into(),
                    chunk_index: 0,
                    document_sha256: "00".repeat(32),
                    document_bytes: 0,
                    indexed_fields: Default::default(),
                }),
            );
        }
        collection.documents.remove("doc-00001");
        let store = fixture.fixture.stores.application();
        let memory = store.plaintext_memory_owner();
        let stage = kasumi_store::NamespaceStage::begin_generation(store, "test.text.primary")?;
        let root = ordered_pages::stage_tree(&stage, TreeRoot::new_tree().tree, |builder| {
            visit_primary(&state, generation.document_resolver(), memory, |k, v| {
                builder.push(k, v)
            })
        })?;
        let reads = DocumentReads::new(&generation, Instant::now() + Duration::from_secs(60))?;
        let pages = reads.shared().unwrap().selected().directory_pages(memory);
        let tree = TreeReader::new(store.as_ref(), stage.namespace(), root, Some(pages))?;
        for (id, kind, expected) in [
            ("doc-00000", RecordKind::Live, false),
            ("doc-00001", RecordKind::Archived, false),
            ("doc-00002", RecordKind::Live, true),
        ] {
            assert_eq!(
                primary_header(&tree, "docs", id, state.revision)?,
                Some((version, kind))
            );
            let hits = pages.stats().hits;
            assert_eq!(
                current_text_row(&tree, "docs", id, version, state.revision)?,
                expected
            );
            assert!(pages.stats().hits > hits);
        }
        drop(tree);
        reads.finish()?;
    }
    fixture.close().await
}

/// cargo test --release -p kasumi-engine --lib benchmark_persisted_text_counts -- --ignored --nocapture
// Keep the store's lease renewal tasks running during the synchronous counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "opt-in release comparison of persisted text counts"]
async fn benchmark_persisted_text_counts() -> FixtureResult<()> {
    const ROWS: usize = 4096;
    const ROUNDS: usize = 9;
    let fixture = indexed(ROWS).await?;
    let generation = fixture.engine.generation()?;
    for (term, expected) in [("report", ROWS), ("shipping", ROWS / 2)] {
        // Warm the same index and native file data before alternating order.
        for cached in [false, true] {
            count(&fixture, &generation, term, expected, cached)?;
        }
        let mut samples = [Vec::new(), Vec::new()];
        let mut stats = PageCacheStats::default();
        for round in 0..ROUNDS {
            for cached in [round % 2 == 0, round % 2 != 0] {
                let (elapsed, observed) = count(&fixture, &generation, term, expected, cached)?;
                samples[usize::from(cached)].push(elapsed);
                if cached {
                    assert!(
                        observed.hits >= expected as u64 && observed.charged > 0,
                        "{observed:?}"
                    );
                    stats = observed;
                }
            }
        }
        for (index, clock) in ["wall", "thread_cpu"].into_iter().enumerate() {
            let times = samples.each_ref().map(|observations| {
                let mut times = observations
                    .iter()
                    .map(|pair| pair[index])
                    .collect::<Vec<_>>();
                times.sort_unstable();
                times
            });
            let [baseline, cached] = times.each_ref().map(|times| times[ROUNDS / 2]);
            if !cached.is_zero() {
                eprintln!(
                    "persisted text count rows={ROWS} term={term} matches={expected} rounds={ROUNDS} {clock} median baseline={baseline:?} cached={cached:?} speedup={:.2}x {stats:?} samples={times:?}",
                    baseline.as_secs_f64() / cached.as_secs_f64(),
                );
            }
        }
    }
    drop(generation);
    fixture.close().await
}
