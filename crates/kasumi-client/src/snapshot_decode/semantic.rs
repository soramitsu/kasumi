use super::resources::{Call, exhausted, invalid};
use crate::ClientError;
use kasumi_types::{DocumentKey, ReadSnapshotRequest, ReadTimeBounds, SnapshotLease};
use serde::{
    Deserialize,
    de::{DeserializeSeed, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fmt,
};

pub(crate) enum Expected {
    Open {
        ttl_ms: u64,
    },
    Read {
        points: Vec<DocumentKey>,
        queries: Vec<QueryBound>,
        lease: Option<SnapshotLease>,
        time_bounds: Option<ReadTimeBounds>,
    },
    Scan {
        lease: SnapshotLease,
        collection: String,
        after: Option<String>,
        limit: usize,
    },
}
pub(crate) struct QueryBound {
    collection: String,
    row_limit: usize,
    group_limit: Option<usize>,
    /// The query sets no limit, so `group_limit` is this client's `max_rows`
    /// budget rather than a bound the server has to keep.
    groups_by_budget: bool,
}
impl Expected {
    pub(super) fn read(request: &ReadSnapshotRequest, call: &Call) -> Result<Self, ClientError> {
        if request
            .documents
            .len()
            .checked_add(request.queries.len())
            .ok_or_else(exhausted)?
            > call.limits.max_rows
            || request.queries.iter().any(|query| {
                // As in ordinary queries, a zero limit is the server's to refuse.
                query.cursor.is_some()
                    || query
                        .result_limit()
                        .is_some_and(|limit| limit > call.limits.max_rows)
            })
        {
            return Err(exhausted());
        }
        if request.documents.iter().collect::<BTreeSet<_>>().len() != request.documents.len() {
            return Err(invalid("duplicate requested snapshot point"));
        }
        if request
            .time_bounds
            .as_ref()
            .is_some_and(|bounds| bounds.not_before_ms > bounds.not_after_ms)
        {
            return Err(invalid("snapshot time bounds are inverted"));
        }
        Ok(Self::Read {
            points: request.documents.clone(),
            queries: request
                .queries
                .iter()
                .map(|query| QueryBound {
                    collection: query.collection.clone(),
                    // Aggregate queries return groups and never rows.
                    row_limit: if query.is_aggregate() {
                        0
                    } else {
                        query.page_size()
                    },
                    group_limit: query
                        .is_aggregate()
                        .then(|| query.limit.unwrap_or(call.limits.max_rows)),
                    groups_by_budget: query.is_aggregate() && query.limit.is_none(),
                })
                .collect(),
            lease: None,
            time_bounds: request.time_bounds.clone(),
        })
    }
    #[cfg(test)]
    pub(super) fn validate(&self, bytes: &[u8], call: &Call) -> Result<(), ClientError> {
        self.inspect(bytes, call).map(drop)
    }

    // The token pass has already admitted these immutable bytes. Retain the
    // checked headers and borrow their bodies until *every* header passes.
    fn inspect<'a>(&self, bytes: &'a [u8], call: &Call) -> Result<Checked<'a>, ClientError> {
        let checked = match self {
            Self::Open { ttl_ms } => {
                let lease: SnapshotLease = serde_json::from_slice(bytes)?;
                if lease.ttl_ms == 0
                    || lease.ttl_ms != *ttl_ms
                    || !canonical_non_nil(&lease.lease_id)
                    || !expected_incarnation(&lease.incarnation, call)
                {
                    return Err(invalid("invalid snapshot lease response"));
                }
                Checked::Lease(lease)
            }
            Self::Read {
                points,
                queries,
                lease,
                time_bounds,
            } => {
                let outer: ReadOuter<'_> = serde_json::from_slice(bytes)?;
                match (time_bounds, outer.trusted_leader_time_ms) {
                    (None, None) => {}
                    (Some(bounds), Some(now))
                        if bounds.not_before_ms <= bounds.not_after_ms
                            && now >= bounds.not_before_ms
                            && now <= bounds.not_after_ms => {}
                    _ => {
                        return Err(invalid(
                            "snapshot trusted leader time differs from requested bounds",
                        ));
                    }
                }
                if !expected_incarnation(&outer.incarnation, call) {
                    return Err(invalid("invalid snapshot incarnation"));
                }
                if let Some(lease) = lease
                    && (outer.revision != lease.revision
                        || outer.incarnation != lease.incarnation
                        || outer.policy_epoch != lease.policy_epoch
                        || outer.schema_epoch != lease.schema_epoch)
                {
                    return Err(invalid("snapshot page changed its original generation"));
                }
                let documents = array(outer.documents, points.len())?;
                if documents.len() != points.len() {
                    return Err(invalid("snapshot response point count differs"));
                }
                // All point headers are checked before any document Value exists.
                let mut checked_points = Vec::with_capacity(documents.len());
                for (raw, expected) in documents.into_iter().zip(points) {
                    call.check()?;
                    let point: Point<'_> = serde_json::from_str(raw.get())?;
                    if &point.key != expected {
                        return Err(invalid("snapshot response contains a different point"));
                    }
                    if let Some(document) = &point.document
                        && (document.id != expected.id
                            || document.version == 0
                            || document.version > outer.revision)
                    {
                        return Err(invalid("snapshot point body identity differs"));
                    }
                    checked_points.push(point);
                }
                let results = array(outer.queries, queries.len())?;
                if results.len() != queries.len() {
                    return Err(invalid("snapshot query count differs"));
                }
                let epochs: BTreeMap<String, u64> =
                    serde_json::from_str(outer.collection_epochs.get())?;
                let expected_collections: BTreeSet<_> =
                    queries.iter().map(|query| &query.collection).collect();
                if epochs.values().any(|epoch| *epoch > outer.revision)
                    || epochs.keys().collect::<BTreeSet<_>>() != expected_collections
                {
                    return Err(invalid("snapshot collection epochs differ"));
                }
                let mut checked_queries = Vec::with_capacity(results.len());
                for (raw, expected) in results.into_iter().zip(queries) {
                    call.check()?;
                    let query: Query<'_> = serde_json::from_str(raw.get())?;
                    if query.revision != outer.revision || query.cursor.is_some() {
                        return Err(invalid(
                            "snapshot query is incomplete or from another generation",
                        ));
                    }
                    let data_epoch = epochs
                        .get(&expected.collection)
                        .copied()
                        .ok_or_else(|| invalid("snapshot query collection epoch is missing"))?;
                    let rows = array(query.rows, expected.row_limit)?;
                    // More groups than an explicit limit is an invalid reply;
                    // more than this client's budget is that budget's refusal,
                    // as in ordinary query decoding.
                    let aggregates = array_or(
                        query.aggregates,
                        expected.group_limit.unwrap_or(call.limits.max_rows),
                        expected.groups_by_budget.then_some(exhausted),
                    )?;
                    if expected.group_limit.is_none() && !aggregates.is_empty() {
                        return Err(invalid("unexpected snapshot aggregates"));
                    }
                    let mut checked_rows = Vec::with_capacity(rows.len());
                    for raw in rows {
                        call.check()?;
                        checked_rows.push(serde_json::from_str::<Row<'_>>(raw.get())?);
                    }
                    let mut ids = BTreeSet::new();
                    for row in &checked_rows {
                        if row.id.is_empty()
                            || row.version == 0
                            || row.version > outer.revision
                            || row.version > data_epoch
                            || !ids.insert(&row.id)
                        {
                            return Err(invalid("invalid or duplicate snapshot query row"));
                        }
                    }
                    checked_queries.push(CheckedQuery {
                        rows: checked_rows,
                        aggregates,
                    });
                }
                Checked::Read {
                    outer,
                    epochs,
                    points: checked_points,
                    queries: checked_queries,
                }
            }
            Self::Scan {
                lease,
                collection,
                after,
                limit,
            } => {
                let outer: ScanOuter<'_> = serde_json::from_slice(bytes)?;
                if !same_lease(&outer.snapshot, lease)
                    || !expected_incarnation(&outer.snapshot.incarnation, call)
                    || outer.data_epoch > lease.revision
                    || &outer.collection != collection
                {
                    return Err(invalid("snapshot scan changed its original scope"));
                }
                let rows = array(outer.documents, *limit)?;
                let mut documents = Vec::with_capacity(rows.len());
                for raw in rows {
                    call.check()?;
                    let document: Document<'_> = serde_json::from_str(raw.get())?;
                    let previous = documents
                        .last()
                        .map(|doc: &Document<'_>| doc.id.as_str())
                        .or(after.as_deref())
                        .unwrap_or("");
                    if document.version == 0
                        || document.version > outer.data_epoch
                        || document.id.as_str() <= previous
                    {
                        return Err(invalid("snapshot scan IDs are not strictly increasing"));
                    }
                    documents.push(document);
                }
                if let Some(next) = &outer.next_after_id
                    && documents.last().map(|doc| &doc.id) != Some(next)
                {
                    return Err(invalid(
                        "snapshot scan continuation is not its last returned ID",
                    ));
                }
                Checked::Scan { outer, documents }
            }
        };
        call.check()?;
        Ok(checked)
    }
}

struct CheckedQuery<'a> {
    rows: Vec<Row<'a>>,
    aggregates: Vec<&'a RawValue>,
}

enum Checked<'a> {
    Lease(SnapshotLease),
    Read {
        outer: ReadOuter<'a>,
        epochs: BTreeMap<String, u64>,
        points: Vec<Point<'a>>,
        queries: Vec<CheckedQuery<'a>>,
    },
    Scan {
        outer: ScanOuter<'a>,
        documents: Vec<Document<'a>>,
    },
}

pub(crate) enum Decoded {
    Lease(SnapshotLease),
    Read(kasumi_types::SnapshotReadResponse),
    Scan(kasumi_types::SnapshotScanPage),
}
impl Expected {
    pub(super) fn decode(&self, bytes: &[u8], call: &Call) -> Result<Decoded, ClientError> {
        match self.inspect(bytes, call)? {
            Checked::Lease(lease) => Ok(Decoded::Lease(lease)),
            Checked::Read {
                outer,
                epochs,
                points,
                queries,
            } => {
                let mut documents = Vec::with_capacity(points.len());
                for point in points {
                    call.check()?;
                    documents.push(kasumi_types::SnapshotDocument {
                        key: point.key,
                        document: point
                            .document
                            .map(|doc| decode_document(doc, call))
                            .transpose()?,
                    });
                }
                let mut results = Vec::with_capacity(queries.len());
                for query in queries {
                    let mut rows = Vec::with_capacity(query.rows.len());
                    for row in query.rows {
                        call.check()?;
                        rows.push(kasumi_types::QueryRow {
                            id: row.id,
                            version: row.version,
                            body: super::tokens::literal(row.body.get().as_bytes(), call)?,
                            score: row.score,
                        });
                    }
                    let mut aggregates = Vec::with_capacity(query.aggregates.len());
                    for raw in query.aggregates {
                        aggregates.push(super::tokens::literal(raw.get().as_bytes(), call)?);
                    }
                    results.push(kasumi_types::QueryResponse {
                        revision: outer.revision,
                        rows,
                        aggregates,
                        cursor: None,
                    });
                }
                Ok(Decoded::Read(kasumi_types::SnapshotReadResponse {
                    revision: outer.revision,
                    incarnation: outer.incarnation,
                    policy_epoch: outer.policy_epoch,
                    schema_epoch: outer.schema_epoch,
                    collection_epochs: epochs,
                    trusted_leader_time_ms: outer.trusted_leader_time_ms,
                    documents,
                    queries: results,
                }))
            }
            Checked::Scan {
                outer,
                documents: checked,
            } => {
                let mut documents = Vec::with_capacity(checked.len());
                for document in checked {
                    call.check()?;
                    documents.push(decode_document(document, call)?);
                }
                Ok(Decoded::Scan(kasumi_types::SnapshotScanPage {
                    snapshot: outer.snapshot,
                    collection: outer.collection,
                    data_epoch: outer.data_epoch,
                    documents,
                    next_after_id: outer.next_after_id,
                }))
            }
        }
    }
}
fn decode_document(
    document: Document<'_>,
    call: &Call,
) -> Result<kasumi_types::Document, ClientError> {
    Ok(kasumi_types::Document {
        id: document.id,
        version: document.version,
        body: super::tokens::literal(document.body.get().as_bytes(), call)?,
    })
}

fn canonical_non_nil(text: &str) -> bool {
    uuid::Uuid::parse_str(text).is_ok_and(|id| !id.is_nil() && id.to_string() == text)
}
fn expected_incarnation(text: &str, call: &Call) -> bool {
    canonical_non_nil(text) && uuid::Uuid::parse_str(text).ok() == call.expected_incarnation
}
fn same_lease(left: &SnapshotLease, right: &SnapshotLease) -> bool {
    left.lease_id == right.lease_id
        && left.revision == right.revision
        && left.incarnation == right.incarnation
        && left.policy_epoch == right.policy_epoch
        && left.schema_epoch == right.schema_epoch
        && left.ttl_ms == right.ttl_ms
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadOuter<'a> {
    revision: u64,
    incarnation: String,
    policy_epoch: u64,
    schema_epoch: u64,
    #[serde(deserialize_with = "kasumi_types::require_explicit_option")]
    trusted_leader_time_ms: Option<u64>,
    #[serde(borrow)]
    collection_epochs: &'a RawValue,
    #[serde(borrow)]
    documents: &'a RawValue,
    #[serde(borrow)]
    queries: &'a RawValue,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point<'a> {
    key: DocumentKey,
    #[serde(borrow)]
    document: Option<Document<'a>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<'a> {
    id: String,
    version: u64,
    #[serde(borrow)]
    body: &'a RawValue,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<'a> {
    id: String,
    version: u64,
    #[serde(borrow)]
    body: &'a RawValue,
    score: Option<f32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query<'a> {
    revision: u64,
    #[serde(borrow)]
    rows: &'a RawValue,
    #[serde(borrow)]
    aggregates: &'a RawValue,
    cursor: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanOuter<'a> {
    snapshot: SnapshotLease,
    collection: String,
    data_epoch: u64,
    #[serde(borrow)]
    documents: &'a RawValue,
    next_after_id: Option<String>,
}

// Check the bound before next_element invokes a row's Deserialize implementation.
fn array(raw: &RawValue, maximum: usize) -> Result<Vec<&RawValue>, ClientError> {
    array_or(raw, maximum, None)
}

/// [`array`], except that an array longer than `maximum` returns `excess()`
/// instead of the malformed-reply error.
fn array_or(
    raw: &RawValue,
    maximum: usize,
    excess: Option<fn() -> ClientError>,
) -> Result<Vec<&RawValue>, ClientError> {
    struct Array<'c>(usize, &'c Cell<bool>);
    struct Element<'c>(bool, &'c Cell<bool>);
    impl<'de> DeserializeSeed<'de> for Element<'_> {
        type Value = &'de RawValue;
        fn deserialize<D: serde::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            if !self.0 {
                self.1.set(true);
                return Err(serde::de::Error::custom(
                    "snapshot array exceeds expected count",
                ));
            }
            Deserialize::deserialize(deserializer)
        }
    }
    impl<'de> Visitor<'de> for Array<'_> {
        type Value = Vec<&'de RawValue>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a bounded snapshot array")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            while let Some(value) =
                sequence.next_element_seed(Element(result.len() < self.0, self.1))?
            {
                result.push(value);
            }
            Ok(result)
        }
    }
    let exceeded = Cell::new(false);
    let mut decoder = serde_json::Deserializer::from_str(raw.get());
    let result = serde::Deserializer::deserialize_seq(&mut decoder, Array(maximum, &exceeded));
    if let (Err(_), Some(excess)) = (&result, excess)
        && exceeded.get()
    {
        return Err(excess());
    }
    let result = result?;
    decoder.end()?;
    Ok(result)
}
