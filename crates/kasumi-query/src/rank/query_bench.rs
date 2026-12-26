//! Resident BM25 search, ranking and result copying. Build the text index
//! for each score distribution outside the timed batches.
use super::rust_compare;
use crate::{
    QueryIndexes,
    paired_bench::{Ranking, compare},
    source_test_utils::{FixtureQueries, pending},
};
use kasumi_types::{
    Analyzer, CollectionDefinition, CollectionRetentionClass, CollectionState, CollectionWriteMode,
    Document, IndexDefinition, IndexField, Limits, QueryRequest, ScalarType, TextIndex, TextSearch,
};
use serde_json::json;
use std::collections::BTreeMap;

const HITS: usize = 512;

fn text(i: usize, many_ties: bool) -> String {
    // Permute the three term frequencies independently of ID order. In the
    // sparse-tie case duplicate one frequency triple in each block of 64.
    let n = (i * 365 + 37) % HITS;
    let (red, oak, elm) = match i {
        0..512 if many_ties => (1 + n % 8, 4, 4),
        0..512 => (
            1 + n % 8 + usize::from(n.is_multiple_of(64)),
            1 + n / 8 % 8,
            1 + n / 64,
        ),
        // Nonmatches give the three terms different document frequencies.
        512..768 => (1, 1, 0),
        768..896 => (1, 0, 0),
        _ => (0, 0, 0),
    };
    // Keep all field lengths and returned document body sizes fixed.
    "red ".repeat(red)
        + &"oak ".repeat(oak)
        + &"elm ".repeat(elm)
        + &"fir ".repeat(24 - red - oak - elm)
}

fn fixture(many_ties: bool) -> BTreeMap<String, CollectionState> {
    let definition = CollectionDefinition {
        name: "notes".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}),
        strict_read_audit: false,
        indexes: vec![IndexDefinition {
            name: "text".into(),
            fields: vec![IndexField {
                path: "/text".into(),
                kind: ScalarType::String,
            }],
            unique: false,
            text: Some(TextIndex {
                analyzer: Analyzer::UnicodeV1,
            }),
        }],
    };
    let documents = (0..1024)
        .map(|i| {
            let id = format!("note-{i:04}");
            let doc = pending(Document {
                id: id.clone(),
                version: 1,
                body: json!({"text": text(i, many_ties)}),
            });
            (id, doc)
        })
        .collect();
    let collection = CollectionState {
        definition: definition.into(),
        documents,
        data_epoch: 1,
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    BTreeMap::from([("notes".into(), collection)])
}

fn run(timed: bool) {
    // No explicit sort. The query must rank all hits by score, then ID.
    let request = QueryRequest::new("notes")
        .search(TextSearch::new("text", "red oak elm"))
        .limit(HITS);
    let limits = Limits::default();
    for (name, many_ties) in [
        ("rank_query_few_ties", false),
        ("rank_query_many_ties", true),
    ] {
        let rows = fixture(many_ties);
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let execute = |rust, q: &QueryRequest| {
            Ranking.with_rust(rust, || indexes.execute_fixture(&rows, q, &limits).unwrap())
        };
        let response = execute(false, &request);
        assert_eq!(response, execute(true, &request), "{name}");
        let hits = response.rows;
        assert_eq!(hits.len(), HITS);
        assert!(
            hits.iter()
                .all(|r| r.score.is_some_and(|s| s.is_finite() && s > 0.0))
        );
        let mut ties = 0;
        for pair in hits.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            assert!(rust_compare(a.score, &a.id, b.score, &b.id).is_lt());
            ties += usize::from(a.score == b.score);
        }
        if many_ties {
            assert_eq!(ties, HITS - 8);
        } else {
            assert!((8..=24).contains(&ties), "unexpected score ties: {ties}");
        }
        if !timed {
            continue;
        }
        println!("RANK {name} hits={HITS} adjacent_score_ties={ties}");
        compare(
            name,
            std::slice::from_ref(&request),
            1,
            |q| execute(false, q),
            |q| execute(true, q),
        );
    }
}

#[test]
fn ranked_queries_preserve_scores_and_tie_order() {
    run(false);
}

#[test]
#[ignore = "paired release-mode ranked full-text query benchmark"]
fn bench_makoto_query_rank() {
    run(true);
}
