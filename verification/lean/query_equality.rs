//! Run with `python3 verification/lean/query_equality.py` from the checkout.
//! This records current behavior while the query guide and MCP schema disagree
//! about equality to whole objects and arrays.
use kasumi_query::*;
use kasumi_types::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

// Reuse the query crate's resident document source and workspace. The fixture
// calls the public QueryIndexes::execute_with_cancellation implementation.
#[allow(dead_code)]
#[path = "../../crates/kasumi-query/src/source_test_utils.rs"]
mod source_test_utils;
use source_test_utils::{FixtureQueries, pending};

// The fixture's optional update helper uses the crate's private error
// constructor. Its execution path for this read-only example uses only build and query.
fn invalid(message: &str) -> Error {
    Error::new(ErrorCode::InvalidArgument, message)
}

fn main() {
    let definition: CollectionDefinition = serde_json::from_value(json!({
        "name": "docs", "write_mode": "mutable", "retention_class": "operational",
        "schema": {"type": "object"}, "indexes": []
    }))
    .unwrap();
    let doc = Document {
        id: "row".into(),
        version: 1,
        body: json!({"o": {"n": 1}, "a": [1, 2], "n": 1.25}),
    };
    let collection = CollectionState {
        definition: definition.into(),
        data_epoch: 1,
        documents: [(doc.id.clone(), pending(doc))].into_iter().collect(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    let collections = BTreeMap::from([("docs".into(), collection)]);
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let query = |filter: &str| {
        let json = format!(r#"{{"collection":"docs","allow_scan":true,"filter":{filter}}}"#);
        let request = serde_json::from_str::<QueryRequest>(&json)
            .expect("the public request decoder accepts explicit equality");
        indexes.execute_fixture(&collections, &request, &Limits::default())
    };

    for filter in [r#"{"/n":{"eq":1.25}}"#, r#"{"/n":{"eq":1.250}}"#] {
        let matched = query(filter).unwrap();
        assert_eq!(matched.rows.len(), 1, "{filter}");
        assert_eq!(matched.rows[0].id, "row", "{filter}");
    }
    assert!(query(r#"{"/n":{"eq":1.26}}"#).unwrap().rows.is_empty());

    for filter in [r#"{"/o":{"eq":{"n":1}}}"#, r#"{"/a":{"eq":[1,2]}}"#] {
        let error = query(filter).expect_err("container equality currently rejects at execution");
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{filter}");
        assert_eq!(
            error.message, "value does not match the declared scalar type",
            "{filter}"
        );
    }
    println!(
        "Numeric equality matched and missed as expected. Object and array equality decoded and returned INVALID_ARGUMENT."
    );
}
