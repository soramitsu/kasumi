mod disk_cursor {
    use super::*;
    use std::time::Instant;

    #[test]
    fn inline_keys_charge_only_external_ids_and_preserve_score_bits() {
        #[cfg(target_pointer_width = "64")]
        assert!(std::mem::size_of::<PinnedRow>() <= 32);
        let at_limit = format!("{}界", "a".repeat(INLINE_CURSOR_ID_BYTES - 3));
        let longer = format!("{at_limit}b");
        let scored = f32::from_bits(0x8000_0000);
        for (id, score, external) in [
            ("", None, false),
            ("a\0界", None, false),
            (at_limit.as_str(), None, false),
            (longer.as_str(), None, true),
            ("s", Some(scored), true),
            (longer.as_str(), Some(0.25), true),
        ] {
            let expected = if external { id.len() as u64 + 32 } else { 0 };
            let mut charged = None;
            let row = PinnedRow::new(id, score, u64::MAX, |bytes| {
                charged = Some(bytes);
                Ok(())
            })
            .unwrap();
            assert_eq!(charged, Some(expected));
            assert_eq!(row.id(), id);
            assert_eq!(row.version, u64::MAX);
            assert_eq!(row.score().map(f32::to_bits), score.map(f32::to_bits));
            assert_eq!(matches!(row.key, PinnedKey::Inline { .. }), !external);
            let denied = PinnedRow::new(id, score, 7, |_| Err(cursor_budget_exceeded()));
            assert_eq!(denied.unwrap_err().code, ErrorCode::ResourceExhausted);
        }
    }

    async fn populated(count: usize) -> CredentialFixture {
        let fixture = CredentialFixture::new().await;
        for start in (0..count).step_by(256) {
            let batch = (start..count.min(start + 256)).fold(MutationBatch::new(), |batch, n| {
                batch.upsert("docs", format!("id-{n:05}"), json!({"n": n}))
            });
            fixture
                .db
                .mutate(fixture.context.clone(), batch)
                .await
                .unwrap();
        }
        // Authenticate the selected primary before measuring a projected worker.
        fixture
            .db
            .get(&fixture.context, "docs", "id-00000")
            .await
            .unwrap()
            .unwrap();
        assert!(
            fixture
                .db
                .engine()
                .generation()
                .unwrap()
                .cursor_primary()
                .is_some()
        );
        fixture
    }

    #[tokio::test]
    async fn snapshot_keeps_the_original_versions_after_edits() {
        let fixture = populated(6).await;
        let db = &fixture.db;
        let mut request = QueryRequest::new("docs").limit(3).select(["/n"]);
        let first = db.query(&fixture.context, request.clone()).await.unwrap();
        let revision = first.revision;
        let version = first.rows[0].version;
        let token = first.cursor.clone().unwrap();
        {
            let cursors = db.cursors.lock().unwrap();
            let rows = &cursors[&token].rows;
            assert!(matches!(rows.source, Some(CursorDocuments::Disk(_))));
            assert_eq!(rows.rows.len(), 3);
        }
        drop(first);
        db.mutate(
            fixture.context.clone(),
            MutationBatch::new()
                .upsert("docs", "id-00003", json!({"n": 30}))
                .delete("docs", "id-00004")
                .upsert("docs", "id-00004a", json!({"n": 40})),
        )
        .await
        .unwrap();
        request.cursor = Some(token);
        let last = db.query(&fixture.context, request).await.unwrap();
        assert_eq!(last.revision, revision);
        assert!(last.cursor.is_none());
        assert_eq!(last.rows.len(), 3);
        for (n, row) in (3..6).zip(&last.rows) {
            assert_eq!(row.id, format!("id-{n:05}"));
            assert_eq!(row.version, version);
            assert_eq!(row.body, json!({"n": n}));
            assert_eq!(row.score, None);
        }
        drop(last);
        fixture.close().await;
    }

    #[tokio::test]
    async fn byte_limited_pages_resume_at_the_first_unserved_id() {
        let fixture = populated(9).await;
        let db = &fixture.db;
        let mut limits = db.engine().generation().unwrap().state.limits.clone();
        limits.max_result_bytes = 256;
        db.administer(fixture.context.clone(), Operation::SetLimits(limits))
            .await
            .unwrap();
        let mut request = QueryRequest::new("docs").limit(9);
        let mut next = 0;
        loop {
            let page = db.query(&fixture.context, request.clone()).await.unwrap();
            assert!(!page.rows.is_empty() && page.rows.len() < request.page_size());
            for row in &page.rows {
                assert_eq!(row.id, format!("id-{next:05}"));
                next += 1;
            }
            let Some(token) = &page.cursor else { break };
            assert!(next < 9);
            if request.cursor.is_none() {
                let cursors = db.cursors.lock().unwrap();
                let pinned = &cursors[token].rows;
                assert!(matches!(pinned.source, Some(CursorDocuments::Disk(_))));
                assert_eq!(pinned.rows.len(), 9 - next);
            }
            request.cursor = Some(token.clone());
        }
        assert_eq!(next, 9);
        fixture.close().await;
    }

    struct Sample {
        page: QueryResponse,
        pins: PinnedRows,
        memory: QueryMemory<Reservation>,
        pin_time: Duration,
        page_time: Duration,
        pin_page_visits: u64,
    }

    // Time the worker's first page and the pin_rows subset independently.
    // Both runs plan and execute the same unfiltered request. Only pin_rows
    // sees the extra, always-true condition that forces the old point loop.
    fn first_page(fixture: &CredentialFixture, points: bool, budget: usize) -> Result<Sample> {
        first_page_for(fixture, QueryRequest::new("docs").limit(16), points, budget)
    }

    fn first_page_for(
        fixture: &CredentialFixture,
        request: QueryRequest,
        points: bool,
        budget: usize,
    ) -> Result<Sample> {
        let mut pin_request = request.clone();
        if points {
            pin_request.filter.and.push(Filter::new());
            assert!(!pin_request.filter.is_all());
        }
        let generation = fixture.db.engine().generation()?;
        let token = QueryCancellation::default();
        let workspace = query_workspace(&generation.state.limits, &request)?;
        let mut memory = QueryMemory::empty(
            fixture
                .db
                .admission()
                .reserve(workspace, Some(token.clone()))?,
        );
        memory.reserve(query_input_workspace(&request, 3)?)?;
        let mut pin_time = Duration::ZERO;
        let mut pin_page_visits = 0;
        let start = Instant::now();
        let worker = Arc::new(
            generation
                .query_worker_view(&request, |bytes| {
                    memory.reserve(bytes)?;
                    Ok(true)
                })
                .unwrap()
                .expect("verified primary projection"),
        );
        let limits = &worker.state.limits;
        let (page, pins) = with_document_reads(&worker, read_deadline(), |reads| {
            worker
                .indexes
                .execute_page(
                    &reads.source("docs")?,
                    &request,
                    limits,
                    kasumi_query::PageBound {
                        rows: request.page_size(),
                        bytes: limits.max_result_bytes,
                    },
                    &token,
                    &mut memory,
                    |remaining, memory| {
                        let cache = reads
                            .shared()
                            .unwrap()
                            .selected()
                            .directory_pages(fixture.db.store.plaintext_memory_owner());
                        let before = cache.stats();
                        let pin_start = Instant::now();
                        let result = pin_rows(
                            remaining,
                            &worker,
                            &pin_request,
                            reads,
                            budget,
                            &token,
                            memory,
                        );
                        pin_time = pin_start.elapsed();
                        let after = cache.stats();
                        pin_page_visits = after.hits - before.hits + (after.misses - before.misses);
                        result
                    },
                )
                .map_err(source_read_error)
        })?;
        let page_time = start.elapsed();
        assert!(matches!(pins.source, Some(CursorDocuments::Disk(_))));
        Ok(Sample {
            page,
            pins,
            memory,
            pin_time,
            page_time,
            pin_page_visits,
        })
    }

    fn compare(points: &Sample, scan: &Sample) {
        compare_pins(points, scan);
        assert_eq!(points.memory.peak_bytes(), scan.memory.peak_bytes());
    }

    fn compare_pins(points: &Sample, scan: &Sample) {
        assert_eq!(points.page, scan.page);
        assert_eq!(points.pins.bytes, scan.pins.bytes);
        assert_eq!(points.memory.live_bytes(), scan.memory.live_bytes());
        assert!(scan.pin_page_visits < points.pin_page_visits);
        assert_eq!(
            points.pins.source.as_ref().unwrap().revision(),
            scan.pins.source.as_ref().unwrap().revision()
        );
        assert!(
            points
                .pins
                .rows
                .iter()
                .zip(&scan.pins.rows)
                .all(|(a, b)| a.id() == b.id() && a.version == b.version && a.score() == b.score())
        );
        assert_eq!(points.pins.rows.len(), scan.pins.rows.len());
    }

    #[tokio::test]
    async fn sorted_cursor_orders_mixed_key_lengths_and_admits_long_ids() {
        let fixture = populated(1).await;
        let long = "a".repeat(INLINE_CURSOR_ID_BYTES + 1);
        fixture
            .db
            .mutate(
                fixture.context.clone(),
                MutationBatch::new()
                    .upsert("docs", "z", json!({"n": 1}))
                    .upsert("docs", &long, json!({"n": 2}))
                    .upsert("docs", "m", json!({"n": 3})),
            )
            .await
            .unwrap();
        fixture
            .db
            .get(&fixture.context, "docs", "m")
            .await
            .unwrap()
            .unwrap();
        let run = |budget| {
            first_page_for(
                &fixture,
                QueryRequest::new("docs")
                    .limit(1)
                    .sort_desc("/n")
                    .allow_scan(),
                false,
                budget,
            )
        };
        let sample = run(Limits::default().max_cursor_bytes).unwrap();
        assert_eq!(sample.page.rows[0].id, "m");
        let ids: Vec<_> = sample.pins.rows.iter().map(PinnedRow::id).collect();
        assert_eq!(ids, [long.as_str(), "z", "id-00000"]);
        let bytes = sample.pins.bytes;
        drop(sample);
        drop(run(bytes).unwrap());
        assert_eq!(
            run(bytes - 1).err().unwrap().message,
            cursor_budget_exceeded().message
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn multi_leaf_tail_has_identical_rows_and_exact_cursor_budget() {
        let fixture = populated(300).await;
        let points = first_page(&fixture, true, Limits::default().max_cursor_bytes).unwrap();
        let bytes = points.pins.bytes;
        let scan = first_page(&fixture, false, bytes).unwrap();
        assert_eq!(scan.pins.rows.len(), 284);
        compare(&points, &scan);
        drop((points, scan));
        for reference in [true, false] {
            let error = first_page(&fixture, reference, bytes - 1).err().unwrap();
            assert_eq!(error.code, ErrorCode::ResourceExhausted);
            assert_eq!(error.message, cursor_budget_exceeded().message);
        }
        // This collection has no secondary index. The order comes from the
        // ordinary sorter and spans two distinct mutation revisions.
        let sorted = QueryRequest::new("docs")
            .limit(16)
            .sort_desc("/n")
            .allow_scan();
        let run = |points, budget| first_page_for(&fixture, sorted.clone(), points, budget);
        let points = run(true, bytes).unwrap();
        let scan = run(false, bytes).unwrap();
        compare_pins(&points, &scan);
        let scratch = kasumi_query::vec_bytes::<&mut PinnedRow>(284).unwrap();
        assert!(scan.memory.peak_bytes() <= points.memory.peak_bytes() + scratch);
        assert_eq!(scan.pins.rows.len(), 284);
        assert_ne!(scan.pins.rows[0].version, scan.pins.rows[283].version);
        for (row, n) in scan.pins.rows.iter().zip((0..284).rev()) {
            assert_eq!(row.id(), format!("id-{n:05}"));
        }
        drop((points, scan));
        let error = run(false, bytes - 1).err().unwrap();
        assert_eq!(error.message, cursor_budget_exceeded().message);
        fixture.close().await;
    }

    // cargo test --release -p kasumi-engine --lib disk_cursor::benchmark -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "opt-in disk cursor comparison"]
    async fn benchmark() {
        const ROWS: usize = 4096;
        const PAIRS: usize = 21;
        let fixture = populated(ROWS).await;
        let run =
            |points| first_page(&fixture, points, Limits::default().max_cursor_bytes).unwrap();
        let mut times = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for i in 0..=PAIRS {
            let (points, scan) = if i % 2 == 0 {
                (run(true), run(false))
            } else {
                let scan = run(false);
                (run(true), scan)
            };
            compare(&points, &scan);
            assert_eq!(scan.page.rows.len(), 16);
            assert_eq!(scan.pins.rows.len(), ROWS - 16);
            if i == 0 {
                eprintln!(
                    "warmup rows={ROWS} page=16 pinned={} bytes={} pairs={PAIRS} pin page visits (hits + misses) points={} scan={}",
                    scan.pins.rows.len(),
                    scan.pins.bytes,
                    points.pin_page_visits,
                    scan.pin_page_visits
                );
                continue;
            }
            for (samples, time) in times.iter_mut().zip([
                points.pin_time,
                scan.pin_time,
                points.page_time,
                scan.page_time,
            ]) {
                samples.push(time);
            }
        }
        for (label, mut samples) in ["point pin", "scan pin", "point page", "scan page"]
            .into_iter()
            .zip(times)
        {
            samples.sort_unstable();
            eprintln!(
                "{label}: median={:?} p10={:?} p90={:?}",
                samples[PAIRS / 2],
                samples[PAIRS / 10],
                samples[PAIRS * 9 / 10]
            );
        }
        fixture.close().await;
    }

    #[tokio::test]
    async fn exact_tail_rejects_gaps_and_missing_rows_but_sparse_results_use_points() {
        let fixture = populated(8).await;
        {
            let generation = fixture.db.engine().generation().unwrap();
            let mut memory = QueryMemory::empty(fixture.db.admission().reserve(0, None).unwrap());
            let (source, _) =
                CursorDocuments::capture(&generation, "docs", u64::MAX, &mut memory).unwrap();
            assert!(matches!(source, CursorDocuments::Disk(_)));
            let reads = DocumentReads::new(&generation, read_deadline()).unwrap();
            let request = QueryRequest::new("docs");
            let token = QueryCancellation::default();
            let sorted = request.clone().sort_desc("/n").limit(4);
            let disk = source.sorted_tail(&generation, &sorted, 4).unwrap();
            assert!(source.sorted_tail(&generation, &sorted, 3).is_none());
            let sparse = sorted.clone().filter(Filter::new().eq("/n", 1));
            assert!(source.sorted_tail(&generation, &sparse, 4).is_none());
            let staged = |ids: [usize; 4]| {
                ids.map(|n| {
                    PinnedRow::new(&format!("id-{n:05}"), None, u64::MAX, |_| Ok(())).unwrap()
                })
            };
            let live = memory.live_bytes();
            let mut rows = staged([7, 1, 5, 3]);
            disk.fill_versions(&mut rows, 4, &reads, &token, &mut memory)
                .unwrap();
            assert_eq!(memory.live_bytes(), live);
            for (row, n) in rows.iter().zip([7, 1, 5, 3]) {
                let id = format!("id-{n:05}");
                assert_eq!(row.id(), id);
                assert_eq!(
                    row.version,
                    generation.state.collections["docs"].documents[&id].version()
                );
            }
            for (ids, gaps) in [([7, 1, 5, 3], 3), ([0, 1, 1, 3], 4), ([0, 1, 2, 8], 4)] {
                let error = disk
                    .fill_versions(&mut staged(ids), gaps, &reads, &token, &mut memory)
                    .unwrap_err();
                assert_eq!(error.code, ErrorCode::Unavailable);
                assert_eq!(memory.live_bytes(), live);
            }
            struct DenyScratch(usize);
            impl kasumi_query::QueryWorkspace for DenyScratch {
                fn ensure_peak(&mut self, _: u64) -> Result<()> {
                    self.0 += 1;
                    Err(Error::new(ErrorCode::ResourceExhausted, "test budget"))
                }
            }
            let mut denied = QueryMemory::empty(DenyScratch(0));
            let mut fallback = staged([7, 1, 5, 3]);
            disk.fill_versions(&mut fallback, 4, &reads, &token, &mut denied)
                .unwrap();
            assert_eq!(denied.workspace().0, 1);
            assert_eq!(denied.live_bytes(), 0);
            for (expected, row) in rows.iter().zip(fallback) {
                assert_eq!(expected.id(), row.id());
                assert_eq!(expected.version, row.version);
            }
            for ids in [
                ["id-00001", "id-00007"],  // unrelated rows intervene
                ["id-00001a", "id-00002"], // missing first
                ["id-00007", "id-00008"],  // early EOF
            ] {
                let error = source
                    .visit_versions(
                        &request,
                        ids.into_iter().map(|id| (id, None)),
                        &reads,
                        &token,
                        |_, _, _, _| Ok(()),
                    )
                    .unwrap_err();
                assert_eq!(error.code, ErrorCode::Unavailable);
            }
            for sparse in [
                request.clone().filter(Filter::new().eq("/n", 1)),
                request.clone().sort_desc("/n"),
                request.clone().search(TextSearch::new("text", "needle")),
                request.clone().paging(Paging::Seek),
            ] {
                let mut pinned = Vec::new();
                let scored = [("id-00007", Some(1.0)), ("id-00001", Some(0.5))];
                source
                    .visit_versions(
                        &sparse,
                        scored.into_iter(),
                        &reads,
                        &token,
                        |id, score, version, bytes| {
                            assert_eq!(bytes, 0);
                            assert_eq!(
                                version,
                                generation.state.collections["docs"].documents[id].version()
                            );
                            pinned.push((id.to_owned(), score));
                            Ok(())
                        },
                    )
                    .unwrap();
                assert_eq!(pinned, scored.map(|(id, score)| (id.to_owned(), score)));
            }
            let ids = [("id-00002", None), ("id-00003", None), ("id-00004", None)];
            let mut seen = 0;
            let error = source
                .visit_versions(&request, ids.into_iter(), &reads, &token, |_, _, _, _| {
                    seen += 1;
                    token.cancel();
                    Ok(())
                })
                .unwrap_err();
            assert_eq!(seen, 1);
            assert_eq!(error.message, "query work cancelled");
            let error = disk
                .fill_versions(&mut rows, 4, &reads, &token, &mut memory)
                .unwrap_err();
            assert_eq!(error.message, "query work cancelled");
            reads.finish().unwrap();
            let expired = DocumentReads::new(&generation, Instant::now()).unwrap();
            let error = source
                .visit_versions(
                    &request,
                    ids.into_iter(),
                    &expired,
                    &QueryCancellation::default(),
                    |_, _, _, _| panic!("expired row lent"),
                )
                .unwrap_err();
            assert_eq!(error.message, DocumentReads::deadline_error().message);
            let error = disk
                .fill_versions(
                    &mut rows,
                    4,
                    &expired,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap_err();
            assert_eq!(error.message, DocumentReads::deadline_error().message);
            expired.finish().unwrap();
        }
        fixture.close().await;
    }

    #[tokio::test]
    async fn archived_headers_cannot_be_pinned_as_live() {
        let fixture = CredentialFixture::new().await;
        let (destination, archive) = archive_flight_fixture(&fixture).await;
        destination.hold_first.store(false, Ordering::SeqCst);
        fixture
            .db
            .archive_history(fixture.context.clone(), archive)
            .await
            .unwrap();
        {
            let generation = fixture.db.engine().generation().unwrap();
            assert_eq!(
                generation.state.collections["history"]
                    .archived_documents
                    .len(),
                3
            );
            generation
                .application_selection
                .get()
                .unwrap()
                .with_serving_primary(None, &generation.state, |_, _, _| Ok(()))
                .unwrap()
                .unwrap();
            let mut memory = QueryMemory::empty(fixture.db.admission().reserve(0, None).unwrap());
            let (source, _) =
                CursorDocuments::capture(&generation, "history", u64::MAX, &mut memory).unwrap();
            assert!(matches!(source, CursorDocuments::Disk(_)));
            let reads = DocumentReads::new(&generation, read_deadline()).unwrap();
            let sorted = QueryRequest::new("history").limit(1).sort_desc("/n");
            assert!(source.sorted_tail(&generation, &sorted, 2).is_none());
            let CursorDocuments::Disk(disk) = &source else {
                unreachable!()
            };
            let mut rows = ["h2", "h1"].map(|id| PinnedRow::new(id, None, 0, |_| Ok(())).unwrap());
            let error = disk
                .fill_versions(
                    &mut rows,
                    1,
                    &reads,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::Unavailable);
            let error = source
                .visit_versions(
                    &QueryRequest::new("history"),
                    [("h1", None), ("h2", None)].into_iter(),
                    &reads,
                    &QueryCancellation::default(),
                    |_, _, _, _| panic!("archived row lent"),
                )
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::Unavailable);
            assert_eq!(
                error.message,
                "selected archived content requires bounded hydration"
            );
            reads.finish().unwrap();
        }
        fixture.close().await;
    }
}
