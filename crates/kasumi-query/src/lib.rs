//! Immutable indexes and bounded, exact queries for one published tenant generation.
//!
//! `execute` returns the complete bounded result, in stable order. The engine owns
//! snapshot pagination and fills in the generation revision. `select` keeps the
//! selected members' nesting; absent values are omitted. Aggregate queries return
//! only `{ "group": {...}, "values": { alias: value } }` entries. Numeric results
//! keep the field's declared type (exact numbers, or decimal strings for decimal
//! fields). `count` is a JSON integer; missing/null inputs are ignored, except
//! `count` of `*` counts rows.

#[cfg(feature = "learned-scan")]
mod learned;
#[cfg(all(test, feature = "learned-scan"))]
mod learned_bench;
mod logical_ids;
#[cfg(all(
    test,
    any(
        feature = "learned-scan",
        feature = "makoto-tuples",
        feature = "makoto-decimal",
        feature = "makoto-exact",
        feature = "makoto-rank",
        feature = "makoto-counts",
        feature = "makoto-topk",
        feature = "makoto-predicate",
        feature = "makoto-joint"
    )
))]
mod paired_bench;
use logical_ids::LogicalIds;
#[doc(hidden)]
pub use logical_ids::{PrimaryIdPages, ordered_union};
use structured::posting::primary;
mod index_input;
pub use index_input::{CollectionRecords, DocumentChanges, DocumentDelta, IndexUpdate};
mod document_source;
pub use document_source::{
    DocumentSource, Header, ReadFailure, ReadResult, Record, RecordKind, SourceIdentity,
};
mod cancellation;
pub use cancellation::QueryCancellation;
mod workspace;
pub use workspace::{QueryMemory, QueryWorkspace, query_workspace_estimate};
mod allocation;
pub use allocation::{
    change_event_clone_bytes, change_feed_page_workspace_bytes, document_clone_bytes,
    document_parts_clone_bytes, query_response_clone_bytes, vec_bytes,
};
mod ordered_tuple;
pub use ordered_tuple::{
    MAX_ORDERED_TUPLE_BYTES, ORDERED_TUPLE_WINDOW, OrderedTupleWindow, RankedCompound, RankedOwner,
    ordered_record_tuple, ranked_record_digest,
};
mod page;
use page::PageWriter;
pub use page::{PageBound, copy_page, copy_page_from_source, copy_page_with_reader};
mod exact;
mod field_postings;
mod group_counts;
mod groups;
mod joint_counts;
mod rank;
mod resident_aggregates;
mod resident_order;
mod scalar;
pub use field_postings::{FieldPostingRow, FieldPredicate, FieldValue};
mod search;
pub use search::{
    BuiltTextShard, MAX_SHARD_BYTES, MAX_SHARD_DOCUMENTS, TextShard, TextShardLayout, TextShardSet,
    TextShardWriter, merge_text_shards, search_shards as search_text_shards,
};
mod seek;
mod select;
mod structured;
pub use structured::unique_conflict;
mod structured_rows;
pub use seek::SeekPage;
pub use structured_rows::{StructuredField, StructuredPostings, StructuredRow};
#[cfg(feature = "makoto-topk")]
mod topk;
mod validation;

pub use validation::{check_unique, unique_index_key, validate_collection, validate_document};

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::{Arc, Weak};

use bigdecimal::{BigDecimal, Signed, Zero, num_bigint::BigInt};
use kasumi_types::*;
use serde_json::{Map, Value};

use exact::Exact;
use groups::{Directed, GroupOrder, GroupSort};
use scalar::{Scalar, exhausted, invalid, numeric_value, scalar};
use search::TextSnapshot;
use select::Selection;
use structured::{IdSet, Structured};

/// Shared across deltas and projections with the two digests computed at
/// construction. A weak owner lets the original schema drop and prevents
/// address reuse. Even a sole strong owner must detach before mutation.
#[derive(Debug)]
struct IndexedValidator {
    compiled: Arc<jsonschema::Validator>,
    definition: Weak<CollectionDefinition>,
}

impl IndexedValidator {
    fn matches(&self, definition: &CollectionDefinition) -> bool {
        self.definition
            .upgrade()
            .is_some_and(|owner| std::ptr::eq(owner.as_ref(), definition))
    }
}

impl std::ops::Deref for IndexedValidator {
    type Target = jsonschema::Validator;

    fn deref(&self) -> &Self::Target {
        &self.compiled
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CollectionBuild {
    /// A standalone adapter keeps the checked digest path.
    Standalone,
    /// Installed row roots can also supply the logical IDs.
    Installed,
    /// Catalog actions can bind the definition but must build their own IDs.
    Rebuild,
}

enum DefinitionSource<'a> {
    Shared(&'a Arc<CollectionDefinition>),
    Borrowed(&'a CollectionDefinition),
}

// SnapshotIndexBuilder supplies the original Arc directly.
impl<'a> From<&'a Arc<CollectionDefinition>> for DefinitionSource<'a> {
    fn from(definition: &'a Arc<CollectionDefinition>) -> Self {
        Self::Shared(definition)
    }
}

#[derive(Debug, Clone)]
struct CollectionIndexes {
    #[cfg(feature = "learned-scan")]
    learned: learned::Learner,
    validator: Arc<IndexedValidator>,
    schema_sha256: [u8; 32],
    definition_sha256: [u8; 32],
    structured: Structured,
    logical_ids: Option<LogicalIds>,
    text: Option<Arc<TextSnapshot>>,
}

impl CollectionIndexes {
    fn empty<'a>(source: impl Into<DefinitionSource<'a>>) -> Result<Self> {
        let (definition, owner) = match source.into() {
            DefinitionSource::Shared(arc) => (arc.as_ref(), Arc::downgrade(arc)),
            DefinitionSource::Borrowed(value) => (value, Weak::new()),
        };
        let (validator, schema_sha256) = validation::validate_definition_and_compile(definition)?;
        Ok(Self {
            #[cfg(feature = "learned-scan")]
            learned: learned::Learner::new(definition),
            validator: Arc::new(IndexedValidator {
                compiled: validator,
                definition: owner,
            }),
            schema_sha256,
            definition_sha256: index_input::definition_sha256(definition)?,
            structured: Structured::empty(definition),
            logical_ids: None,
            text: None,
        })
    }

    /// Only the original collection owners can prove that both encrypted document
    /// descriptors and archived references survived a definition replacement.
    /// The candidate still validates every body through its bound source.
    fn revalidate<R: CollectionRecords>(
        &self,
        previous: &CollectionState,
        source: &index_input::CheckedRecords<'_, R>,
    ) -> ReadResult<Option<Self>, R::Failure> {
        let definition = source.definition();
        let Some(current) = source.identity().collection_state() else {
            return Ok(None);
        };
        if !std::ptr::eq(current.definition.as_ref(), definition)
            || previous.definition.indexes != definition.indexes
            || !previous.documents.ptr_eq(&current.documents)
            || !previous
                .archived_documents
                .ptr_eq(&current.archived_documents)
            || self.definition_sha256 != index_input::definition_sha256(&previous.definition)?
        {
            return Ok(None);
        }
        let (validator, schema_sha256) = validation::validate_definition_and_compile(definition)?;
        source.visit_records(|_, record| {
            if let Record::Live(document) = record {
                validation::validate_document_with_validator(
                    definition,
                    &document.body,
                    &validator,
                )?;
            }
            Ok(())
        })?;
        Ok(Some(Self {
            #[cfg(feature = "learned-scan")]
            learned: self.learned.clone(),
            validator: Arc::new(IndexedValidator {
                compiled: validator,
                definition: Arc::downgrade(&current.definition),
            }),
            schema_sha256,
            definition_sha256: index_input::definition_sha256(definition)?,
            structured: self.structured.clone(),
            logical_ids: self.logical_ids.clone(),
            text: None,
        }))
    }

    fn prepare<R: CollectionRecords>(
        source: &index_input::CheckedRecords<'_, R>,
        build: CollectionBuild,
    ) -> ReadResult<Self, R::Failure> {
        // A named source may lend a separate, even different, definition.
        // Only bind the exact allocation we validate and digest.
        let rows = source.identity().collection_state();
        let definition = source.definition();
        let input = if build != CollectionBuild::Standalone
            && let Some(rows) = rows
            && std::ptr::eq(rows.definition.as_ref(), definition)
        {
            DefinitionSource::Shared(&rows.definition)
        } else {
            DefinitionSource::Borrowed(definition)
        };
        let mut indexes = Self::empty(input)?;
        if build == CollectionBuild::Installed
            && indexes.structured.fields.is_empty()
            && let Some(rows) = rows
        {
            if !std::ptr::eq(rows.definition.as_ref(), definition) {
                return Err(
                    Error::new(ErrorCode::Corruption, "installed row definition differs").into(),
                );
            }
            let mut expected = ordered_union(rows.documents.keys(), rows.archived_documents.keys());
            source.visit_records(|id, record| {
                #[cfg(feature = "learned-scan")]
                indexes.learned.observe(id, record);
                if expected.next().map(String::as_str) != Some(id) {
                    return Err(Error::new(
                        ErrorCode::Corruption,
                        "installed document ID differs",
                    ));
                }
                if let Record::Live(document) = record {
                    validation::validate_document_with_validator(
                        source.definition(),
                        &document.body,
                        &indexes.validator,
                    )?;
                }
                Ok(())
            })?;
            if expected.next().is_some() {
                return Err(
                    Error::new(ErrorCode::Corruption, "installed document ID is missing").into(),
                );
            }
            indexes.logical_ids = Some(LogicalIds::rows(rows));
        } else {
            indexes.structured.build(
                source,
                &indexes.validator,
                #[cfg(feature = "learned-scan")]
                &mut indexes.learned,
            )?;
        }
        Ok(indexes)
    }
}

mod snapshot_indexes;
pub use snapshot_indexes::SnapshotIndexBuilder;

/// Where a generation's text indexes live.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextResidency {
    /// A private RAM Tantivy index per text collection, rebuilt or advanced
    /// with every index update.
    #[default]
    Resident,
    /// Bounded persisted shards owned by the storage engine. No resident text
    /// index is built or maintained; a search borrows the exact generation's
    /// shards through [`DocumentSource::with_text_shards`].
    Directory,
}

/// Publish only after all structured and text indexes have finished construction.
#[derive(Debug, Default)]
pub struct QueryIndexes {
    collections: BTreeMap<String, Arc<CollectionIndexes>>,
    text_residency: TextResidency,
    seek_projection: Option<seek::Projection>,
    structured_layout: std::sync::OnceLock<[u8; 32]>,
}

/// One collection definition's compiled document schema. Without its exact
/// installed owner, resolution encodes and hashes the whole schema. Resolve
/// once per collection when checking a batch of documents.
#[derive(Clone)]
pub struct SchemaValidator {
    collection: String,
    validator: Arc<jsonschema::Validator>,
}

impl SchemaValidator {
    /// Compile a collection definition for checking documents before its indexes exist.
    pub fn compile(definition: &CollectionDefinition) -> Result<Self> {
        let (validator, _) = validation::validate_definition_and_compile(definition)?;
        Ok(Self {
            collection: definition.name.clone(),
            validator,
        })
    }

    /// `definition` must be the one this validator was resolved for: its schema
    /// is checked first, then its index and text constraints.
    pub fn validate_document(&self, definition: &CollectionDefinition, body: &Value) -> Result<()> {
        if definition.name != self.collection {
            return Err(Error::new(
                ErrorCode::Corruption,
                "schema validator belongs to another collection",
            ));
        }
        validation::validate_document_with_validator(definition, body, &self.validator)
    }
}

impl QueryIndexes {
    /// Share the requested collection's planner and its original layout identity.
    /// A worker reading one collection need not pin indexes for other collections.
    pub fn for_query_collection(&self, collection: &str) -> Option<Self> {
        let indexes = self.collections.get(collection)?;
        Some(Self {
            collections: BTreeMap::from([(collection.to_owned(), Arc::clone(indexes))]),
            text_residency: self.text_residency,
            seek_projection: None,
            structured_layout: std::sync::OnceLock::from(self.structured_layout_sha256()),
        })
    }

    /// Reuse this generation's validator only for the exact compiled schema.
    /// A missing collection or changed schema takes the fully checked compiler
    /// path. Index and text constraints always use the supplied definition.
    pub fn schema_validator(&self, definition: &CollectionDefinition) -> Result<SchemaValidator> {
        let indexes = self.collections.get(&definition.name);
        let validator = if let Some(indexes) = indexes
            && indexes.validator.matches(definition)
        {
            indexes.validator.compiled.clone()
        } else {
            let schema = validation::DigestedSchema::new(&definition.schema)?;
            match indexes {
                Some(indexes) if indexes.schema_sha256 == schema.sha256 => {
                    indexes.validator.compiled.clone()
                }
                _ => validation::compile_digested(&schema)?,
            }
        };
        Ok(SchemaValidator {
            collection: definition.name.clone(),
            validator,
        })
    }

    /// One document. Resolve `schema_validator` once to check several.
    pub fn validate_document(&self, definition: &CollectionDefinition, body: &Value) -> Result<()> {
        self.schema_validator(definition)?
            .validate_document(definition, body)
    }

    /// Stream the two disjoint ID sets for every indexed field. The field
    /// ordinal follows the same sorted path map used by the planner. An empty
    /// array or explicit null has a present posting; a missing path has one
    /// absent posting. No document body is opened during publication.
    pub fn visit_field_presence<E>(
        &self,
        mut emit: impl FnMut(&str, usize, bool, &str) -> std::result::Result<(), E>,
    ) -> std::result::Result<(), E> {
        for (name, indexes) in &self.collections {
            for (field, index) in indexes.structured.fields.values().enumerate() {
                if let Some(absent) = index.entries.get(&Scalar::Missing) {
                    for id in absent {
                        emit(name, field, false, id)?;
                    }
                }
                for id in &index.present {
                    emit(name, field, true, id)?;
                }
            }
        }
        Ok(())
    }

    /// Plan bounded candidates using maintained structured indexes without
    /// reading document bodies. Explicit scans are resolved by the service.
    pub fn indexed_candidate_ids<S: DocumentSource + ?Sized, W: QueryWorkspace>(
        &self,
        source: &S,
        request: &QueryRequest,
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> ReadResult<Vec<String>, S::Failure> {
        memory.scope(|memory| {
            self.indexed_candidate_ids_in(source, request, limits, cancellation, memory)
        })
    }

    fn indexed_candidate_ids_in<S: DocumentSource + ?Sized, W: QueryWorkspace>(
        &self,
        source: &S,
        request: &QueryRequest,
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> ReadResult<(Vec<String>, u64), S::Failure> {
        cancellation.check()?;
        document_source::check_source(source, self, &request.collection)?;
        let source = &document_source::BoundSource::new(source);
        validate_name(&request.collection)?;
        let filter = structured::plan(&request.filter)?;
        let indexes = self
            .collections
            .get(&request.collection)
            .ok_or_else(|| Error::new(ErrorCode::Unavailable, "collection index not ready"))?;
        if request.search.is_some() {
            return Err(Error::new(
                ErrorCode::IndexRequired,
                "cold text queries require a supported archive text index",
            )
            .into());
        }
        // Recursive planner trees and typed predicate validation retain a
        // provisional allowance. The returned Vec and ID clones are separately
        // admitted below, while the planner result still exists.
        memory.reserve(workspace::product(
            workspace::bytes(limits.max_query_candidates)?,
            128,
        )?)?;
        indexes.structured.validate(&filter, false)?;
        if matches!(filter, structured::Node::All) {
            let baseline = memory.live_bytes();
            let policy = primary::Policy::current();
            let cap = limits.max_query_candidates;
            let mut ids = Vec::<String>::new();
            let mut slots = 0usize;
            let mut append = |id: &str| {
                cancellation.check()?;
                #[cfg(all(test, feature = "makoto-counts"))]
                primary::observe(primary::LIST);
                match policy.append(&ids, id, slots, cap) {
                    primary::Step::Unordered => return Err(primary::unordered()),
                    primary::Step::Full => return Err(primary::full()),
                    primary::Step::Grow => {
                        #[cfg(all(test, feature = "makoto-counts"))]
                        primary::observe(primary::GROW);
                        let next = policy.grow(slots, cap);
                        // A reallocating result may briefly own both buffers.
                        memory.reserve(allocation::vec_bytes::<String>(next)?)?;
                        ids.reserve_exact(next - slots);
                        memory.release(allocation::vec_bytes::<String>(slots)?)?;
                        slots = next;
                    }
                    primary::Step::Append => {}
                }
                memory.reserve(allocation::string_clone_bytes(id)?)?;
                ids.push(id.to_owned());
                Ok(())
            };
            let visit = if let Some(logical) = &indexes.logical_ids {
                logical.visit_selected(source, cancellation, &mut append)?;
                primary::Visit::Complete
            } else {
                let available = source.visit_primary_ids(cancellation, append)?;
                #[cfg(all(test, feature = "makoto-counts"))]
                primary::observe(primary::FINISH);
                policy.finish(available, !ids.is_empty())
            };
            match visit {
                primary::Visit::Complete => return Ok((ids, memory.live_bytes() - baseline)),
                primary::Visit::Partial => return Err(primary::partial().into()),
                primary::Visit::Declined => {}
            }
        }
        let candidates = match indexes.structured.stored_posting(
            source,
            &filter,
            limits.max_query_candidates,
            cancellation,
            memory,
        )? {
            Some(ids) => ids,
            None => indexes.fallback_candidates(
                source,
                &filter,
                None,
                false,
                false,
                limits.max_query_candidates,
                cancellation,
                memory,
            )?,
        };
        let mut retained = allocation::vec_bytes::<String>(candidates.len())?;
        memory.reserve(retained)?;
        let mut ids = Vec::with_capacity(candidates.len());
        let iterator_bytes = workspace::imbl_iterator_bytes()?;
        memory.reserve(iterator_bytes)?;
        for id in &candidates {
            cancellation.check()?;
            let bytes = allocation::string_clone_bytes(id)?;
            memory.reserve(bytes)?;
            ids.push(id.as_ref().to_owned());
            retained = allocation::add(retained, bytes)?;
        }
        memory.release(iterator_bytes)?;
        Ok((ids, retained))
    }
    /// Bounded ID-order continuation over an existing generation's maintained
    /// primary ID index. The caller supplies authorization and snapshot fences.
    pub fn document_ids_after(
        &self,
        collection: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<String>> {
        use std::ops::Bound;
        if limit == 0 || limit > 1001 {
            return Err(invalid("ID page limit outside bounds"));
        }
        let indexes = self
            .collections
            .get(collection)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "collection index not found"))?;
        if let Some(ids) = &indexes.logical_ids {
            return ids.page(after, limit);
        }
        let start = after.map_or(Bound::Unbounded, Bound::Excluded);
        Ok(indexes
            .structured
            .ids
            .range::<_, str>((start, Bound::Unbounded))
            .take(limit)
            .map(|id| id.as_ref().to_owned())
            .collect())
    }
    pub fn build<R: CollectionRecords>(
        sources: impl IntoIterator<Item = R>,
    ) -> ReadResult<Self, R::Failure> {
        Self::build_with_residency(sources, TextResidency::Resident)
    }

    /// Where this generation's text indexes live.
    pub fn text_residency(&self) -> TextResidency {
        self.text_residency
    }

    /// [`Self::build`] whose text indexes live as `residency` says. A
    /// directory build validates every definition and body but builds no
    /// resident text index.
    pub fn build_with_residency<R: CollectionRecords>(
        sources: impl IntoIterator<Item = R>,
        residency: TextResidency,
    ) -> ReadResult<Self, R::Failure> {
        Self::prepare_sources(sources, residency, CollectionBuild::Standalone)
    }

    /// Build an installed generation from the canonical collection owners.
    /// Standalone inputs with independent IDs keep the normal build path.
    #[doc(hidden)]
    pub fn build_installed_with_residency<R: CollectionRecords>(
        sources: impl IntoIterator<Item = R>,
        residency: TextResidency,
    ) -> ReadResult<Self, R::Failure> {
        Self::prepare_sources(sources, residency, CollectionBuild::Installed)
    }

    fn prepare_sources<R: CollectionRecords>(
        sources: impl IntoIterator<Item = R>,
        residency: TextResidency,
        build: CollectionBuild,
    ) -> ReadResult<Self, R::Failure> {
        let sources: Vec<_> = sources.into_iter().collect();
        let mut prepared = Vec::with_capacity(sources.len());
        let mut names = BTreeSet::new();
        // Complete every deterministic and private construction pass before
        // allocating/materializing any text index.
        for source in &sources {
            let source = index_input::CheckedRecords::new(source)?;
            let name = source.definition().name.clone();
            if !names.insert(name.clone()) {
                return Err(invalid("duplicate index collection source").into());
            }
            let indexes = CollectionIndexes::prepare(&source, build)?;
            prepared.push((name, source, indexes));
        }
        let mut collections = BTreeMap::new();
        for (name, source, mut indexes) in prepared {
            if residency == TextResidency::Resident {
                indexes.text = TextSnapshot::build(&source)?.map(Arc::new);
            }
            collections.insert(name, Arc::new(indexes));
        }
        Ok(Self {
            collections,
            text_residency: residency,
            seek_projection: None,
            structured_layout: Default::default(),
        })
    }

    /// Explicit catalog actions. Omitted collections retain their captured
    /// indexes; a changed definition requires Rebuild or Replace. No missing-delta fallback
    /// can hide an incomplete mutation journal.
    pub fn update<'a, R, D>(
        &self,
        actions: impl IntoIterator<Item = IndexUpdate<'a, R, D>>,
    ) -> ReadResult<Self, R::Failure>
    where
        R: CollectionRecords,
        D: DocumentChanges<Failure = R::Failure>,
    {
        self.update_with_residency(actions, self.text_residency)
    }

    /// [`Self::update`] producing indexes whose text lives as `residency`
    /// says. Resident text can move to a directory, which drops every resident
    /// text index; a directory generation cannot return to resident text.
    pub fn update_with_residency<'a, R, D>(
        &self,
        actions: impl IntoIterator<Item = IndexUpdate<'a, R, D>>,
        residency: TextResidency,
    ) -> ReadResult<Self, R::Failure>
    where
        R: CollectionRecords,
        D: DocumentChanges<Failure = R::Failure>,
    {
        if self.seek_projection.is_some() {
            return Err(invalid("read-only seek projection cannot be updated").into());
        }
        if self.text_residency == TextResidency::Directory && residency == TextResidency::Resident {
            return Err(Error::new(
                ErrorCode::Corruption,
                "directory text indexes cannot return to resident text",
            )
            .into());
        }
        let resident = residency == TextResidency::Resident;
        let actions: Vec<_> = actions.into_iter().collect();
        let mut collections = self.collections.clone();
        if !resident {
            for indexes in collections.values_mut() {
                if indexes.text.is_some() {
                    let mut moved = CollectionIndexes::clone(indexes);
                    moved.text = None;
                    *indexes = Arc::new(moved);
                }
            }
        }
        let mut names = BTreeSet::new();
        let mut prepared = Vec::new();
        let mut claim_name = |name: &str| -> Result<String> {
            validate_name(name)?;
            let name = name.to_owned();
            if !names.insert(name.clone()) {
                return Err(invalid("duplicate index update collection"));
            }
            Ok(name)
        };
        for action in &actions {
            match action {
                IndexUpdate::Remove(name) => {
                    let name = claim_name(name)?;
                    if collections.remove(&name).is_none() {
                        return Err(invalid("removed index collection absent").into());
                    }
                }
                IndexUpdate::Unchanged(name) => {
                    let name = claim_name(name)?;
                    if !collections.contains_key(&name) {
                        return Err(invalid("unchanged index collection absent").into());
                    }
                }
                IndexUpdate::Rebuild(source) | IndexUpdate::Replace { source, .. } => {
                    let source = index_input::CheckedRecords::new(source)?;
                    let name = claim_name(&source.definition().name)?;
                    let shared = match (action, collections.get(&name)) {
                        (IndexUpdate::Replace { previous, .. }, Some(prior)) => {
                            prior.revalidate(previous, &source)?
                        }
                        _ => None,
                    };
                    let indexes = match shared {
                        Some(indexes) => indexes,
                        None => CollectionIndexes::prepare(&source, CollectionBuild::Rebuild)?,
                    };
                    prepared.push(PreparedIndexCollection {
                        name,
                        indexes,
                        input: PreparedIndexInput::Rebuild(source),
                    });
                }
                IndexUpdate::Delta(source) => {
                    let source = index_input::CheckedChanges::new(source)?;
                    let name = claim_name(&source.new_definition().name)?;
                    let previous = self.delta_indexes(&source)?;
                    #[cfg(feature = "learned-scan")]
                    let mut learned = previous.learned.clone();
                    source.visit_changes(|delta| {
                        #[cfg(feature = "learned-scan")]
                        learned.update(delta);
                        if let Some(Record::Live(document)) = delta.new {
                            validation::validate_document_with_validator(
                                source.new_definition(),
                                &document.body,
                                &previous.validator,
                            )?;
                        }
                        Ok(())
                    })?;
                    let (structured, logical_ids) = match (
                        &previous.logical_ids,
                        source.new_identity().collection_state(),
                    ) {
                        (None, _) => (previous.structured.update(&source)?, None),
                        (Some(_), Some(collection)) => {
                            // Keep the complete checked delta replay without constructing
                            // another ID set. The typed collection already owns every key.
                            source.visit_changes(|_| Ok(()))?;
                            (
                                previous.structured.clone(),
                                Some(LogicalIds::rows(collection)),
                            )
                        }
                        (Some(ids), None) => {
                            // A standalone adapter can update this index without lending
                            // canonical row roots. Restore its normal resident ID owner.
                            let mut resident = previous.structured.clone();
                            ids.visit(|id| {
                                resident.ids.insert(Arc::from(id));
                                Ok(())
                            })?;
                            (resident.update(&source)?, None)
                        }
                    };
                    let text_changed = match &previous.text {
                        Some(text) if resident => text.fields_changed(&source)?,
                        _ => false,
                    };
                    let indexes = CollectionIndexes {
                        #[cfg(feature = "learned-scan")]
                        learned,
                        // A delta can lend equal definitions from distinct
                        // allocations. Keep only the originally proven owner.
                        validator: previous.validator.clone(),
                        schema_sha256: previous.schema_sha256,
                        definition_sha256: previous.definition_sha256,
                        structured,
                        logical_ids,
                        text: if resident {
                            previous.text.clone()
                        } else {
                            None
                        },
                    };
                    prepared.push(PreparedIndexCollection {
                        name,
                        indexes,
                        input: PreparedIndexInput::Delta {
                            source,
                            text_changed,
                        },
                    });
                }
            }
        }
        // From the first shared text update onward, any failure is an outer
        // application failure. The caller must fence, never publish a rejection.
        for PreparedIndexCollection {
            name,
            mut indexes,
            input,
        } in prepared
        {
            match input {
                PreparedIndexInput::Rebuild(source) => {
                    if resident {
                        indexes.text = TextSnapshot::build(&source)?.map(Arc::new);
                    }
                }
                PreparedIndexInput::Delta {
                    source,
                    text_changed,
                } => {
                    if text_changed {
                        indexes.text = Some(Arc::new(
                            indexes
                                .text
                                .as_ref()
                                .expect("changed text has prior reader")
                                .update(&source)?,
                        ));
                    }
                }
            }
            collections.insert(name, Arc::new(indexes));
        }
        Ok(Self {
            collections,
            text_residency: residency,
            seek_projection: None,
            structured_layout: Default::default(),
        })
    }

    fn delta_indexes<D: DocumentChanges + ?Sized>(
        &self,
        source: &D,
    ) -> Result<&Arc<CollectionIndexes>> {
        if !std::ptr::eq(self, source.indexes()) {
            return Err(Error::new(
                ErrorCode::Corruption,
                "index delta prior owner differs",
            ));
        }
        let definition = source.old_definition();
        let indexes = self.collections.get(&definition.name).ok_or_else(|| {
            Error::new(ErrorCode::Corruption, "index delta prior collection absent")
        })?;
        let bound = source
            .old_identity()
            .collection_state()
            .is_some_and(|rows| {
                std::ptr::eq(rows.definition.as_ref(), definition)
                    && indexes.validator.matches(definition)
            });
        if !bound && indexes.definition_sha256 != index_input::definition_sha256(definition)? {
            return Err(Error::new(
                ErrorCode::Corruption,
                "index delta prior definition differs",
            ));
        }
        Ok(indexes)
    }

    pub fn validate_unique_changes<D: DocumentChanges>(
        &self,
        sources: impl IntoIterator<Item = D>,
    ) -> ReadResult<(), D::Failure> {
        if self.seek_projection.is_some() {
            return Err(invalid("read-only seek projection cannot validate writes").into());
        }
        for source in sources {
            let source = index_input::CheckedChanges::new(&source)?;
            self.delta_indexes(&source)?
                .structured
                .validate_unique_changes(&source)?;
        }
        Ok(())
    }

    /// Every matching row, in order, without a cursor: the complete result must
    /// fit in `max_cursor_bytes`. The source must bind these indexes and
    /// records to one retained view. Cursors belong to the tenant engine.
    pub fn execute<S: DocumentSource + ?Sized, W: QueryWorkspace>(
        &self,
        source: &S,
        request: &QueryRequest,
        limits: &Limits,
        memory: &mut QueryMemory<W>,
    ) -> ReadResult<QueryResponse, S::Failure> {
        self.execute_with_cancellation(
            source,
            request,
            limits,
            &QueryCancellation::default(),
            memory,
        )
    }

    pub fn execute_with_cancellation<S: DocumentSource + ?Sized, W: QueryWorkspace>(
        &self,
        source: &S,
        request: &QueryRequest,
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> ReadResult<QueryResponse, S::Failure> {
        let bound = PageBound {
            rows: usize::MAX,
            bytes: limits.max_cursor_bytes,
        };
        let (response, ()) = self.execute_page(
            source,
            request,
            limits,
            bound,
            cancellation,
            memory,
            |remaining, _| {
                if remaining.len() != 0 {
                    return Err(exhausted(
                        "query result exceeds max_cursor_bytes; narrow the filter or select fewer fields",
                    ));
                }
                Ok(((), 0))
            },
        )?;
        Ok(response)
    }

    /// Evaluate a query but copy only the rows of its first page, at most
    /// `bound`. `retain` then receives the rows after that page in result
    /// order, typically to keep them for a cursor, and returns what it kept
    /// with the bytes it admitted in `memory` for that. Only the first page's
    /// documents are copied. A single scalar index can supply the order
    /// directly. When ordering reads document keys instead, it also copies
    /// rows on that same read if every candidate fits in the page.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_page<S: DocumentSource + ?Sized, W: QueryWorkspace, T>(
        &self,
        source: &S,
        request: &QueryRequest,
        limits: &Limits,
        bound: PageBound,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
        retain: impl FnOnce(RemainingRows<'_>, &mut QueryMemory<W>) -> Result<(T, u64)>,
    ) -> ReadResult<(QueryResponse, T), S::Failure> {
        memory.scope(|memory| {
            self.execute_in(source, request, limits, bound, cancellation, memory, retain)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_in<S: DocumentSource + ?Sized, W: QueryWorkspace, T>(
        &self,
        source: &S,
        request: &QueryRequest,
        limits: &Limits,
        bound: PageBound,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
        retain: impl FnOnce(RemainingRows<'_>, &mut QueryMemory<W>) -> Result<(T, u64)>,
    ) -> ReadResult<((QueryResponse, T), u64), S::Failure> {
        cancellation.check()?;
        document_source::check_source(source, self, &request.collection)?;
        let source = &document_source::BoundSource::new(source);
        validate_name(&request.collection)?;
        if request.cursor.is_some() {
            return Err(invalid("cursor continuation requires the tenant engine").into());
        }
        if request.paging == kasumi_types::Paging::Seek {
            return Err(invalid("seek paging requires the seek page evaluator").into());
        }
        check_shape(request, limits)?;
        let indexes = self
            .collections
            .get(&request.collection)
            .ok_or_else(|| Error::new(ErrorCode::Unavailable, "collection index is not ready"))?;
        let structured = &indexes.structured;
        let filter = structured::plan(&request.filter)?;
        let selection = (!request.select.is_empty())
            .then(|| Selection::new(&request.select, "select"))
            .transpose()?;
        Selection::validate_groups(&request.group_by)?;
        // Recursive planner/group/search work remains provisional. The concrete
        // metadata, selected rows and output copies below have separate claims.
        memory.reserve(query_workspace_estimate(limits, request)?)?;
        structured.validate(&filter, request.allow_scan)?;
        memory.reserve(structured.prepared_bytes(&filter)?)?;
        let scalar_kind = |path: &str| -> Result<Option<ScalarType>> {
            let kind = structured.field_kind(path, request.allow_scan)?;
            if matches!(
                kind,
                Some(ScalarType::StringArray | ScalarType::NumberArray)
            ) {
                return Err(invalid("sorting and grouping require scalar fields"));
            }
            Ok(kind)
        };
        memory.reserve(allocation::add(
            allocation::add(
                allocation::vec_bytes::<Option<ScalarType>>(request.sort.len())?,
                allocation::vec_bytes::<Option<ScalarType>>(request.group_by.len())?,
            )?,
            allocation::vec_bytes::<Option<ScalarType>>(request.aggregate.len())?,
        )?)?;
        let group_order = request
            .is_aggregate()
            .then(|| GroupOrder::new(request))
            .transpose()?;
        let sort_kinds = if group_order.is_some() {
            Vec::new()
        } else {
            request
                .sort
                .iter()
                .map(|sort| scalar_kind(&sort.field))
                .collect::<Result<Vec<_>>>()?
        };
        let group_kinds = request
            .group_by
            .iter()
            .map(|field| scalar_kind(field))
            .collect::<Result<Vec<_>>>()?;
        let mut aggregate_kinds = Vec::with_capacity(request.aggregate.len());
        for (alias, aggregate) in &request.aggregate {
            validate_name(alias)?;
            // Counting a field tests only its presence, so array fields count
            // too. Arithmetic rejects them with the numeric check below.
            let kind = aggregate
                .field
                .as_deref()
                .map(|path| structured.field_kind(path, request.allow_scan))
                .transpose()?
                .flatten();
            match aggregate.function {
                AggregateFunction::Count => {
                    if aggregate.scale.is_some() {
                        return Err(invalid("count does not accept a scale").into());
                    }
                }
                AggregateFunction::Avg => {
                    if !aggregate
                        .scale
                        .is_some_and(|scale| (0..=1000).contains(&scale))
                    {
                        return Err(
                            invalid("avg requires an explicit scale between 0 and 1000").into()
                        );
                    }
                }
                _ if aggregate.scale.is_some() => {
                    return Err(invalid("only avg accepts a scale").into());
                }
                _ => {}
            }
            if aggregate.function != AggregateFunction::Count {
                if aggregate.field.is_none() {
                    return Err(invalid("numeric aggregate requires a field").into());
                }
                if !matches!(kind, None | Some(ScalarType::Number | ScalarType::Decimal)) {
                    return Err(
                        invalid("sum/min/max/avg require a numeric or decimal field").into(),
                    );
                }
            }
            aggregate_kinds.push(kind);
        }

        let scores = match &request.search {
            None => None,
            Some(search) => Some(match &indexes.text {
                Some(text) => text.search(search, limits.max_query_candidates, cancellation)?,
                None if self.text_residency == TextResidency::Directory
                    && source
                        .definition()
                        .indexes
                        .iter()
                        .any(|index| index.text.is_some()) =>
                {
                    source
                        .with_text_shards_until(cancellation, |shards| {
                            search::search_shards(
                                shards,
                                search,
                                limits.max_query_candidates,
                                cancellation,
                            )
                        })?
                        .ok_or_else(|| {
                            Error::new(
                                ErrorCode::Unavailable,
                                "persisted text directory is not current at this generation",
                            )
                        })?
                }
                None => {
                    return Err(Error::new(
                        ErrorCode::IndexRequired,
                        "collection has no text index",
                    )
                    .into());
                }
            }),
        };
        let text_ids = scores
            .as_ref()
            .map(|scores| -> Result<IdSet> {
                let mut ids = IdSet::new();
                for id in scores.keys() {
                    cancellation.check()?;
                    ids.insert(
                        structured
                            .ids
                            .get(id.as_str())
                            .cloned()
                            .unwrap_or_else(|| Arc::from(id.as_str())),
                    );
                }
                Ok(ids)
            })
            .transpose()?;
        let disk_ids = if text_ids.is_none() {
            structured.stored_posting(
                source,
                &filter,
                limits.max_query_candidates,
                cancellation,
                memory,
            )?
        } else {
            None
        };
        // Only a filter evaluated over the complete resident collection can
        // replay its own postings as the exact stream of matching IDs.
        let resident_filter =
            (text_ids.is_none() && disk_ids.is_none() && indexes.logical_ids.is_none())
                .then_some(&filter);
        #[cfg(test)]
        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());
        let candidate_ids = |memory: &mut QueryMemory<W>| match disk_ids {
            Some(ids) => Ok(ids),
            None => indexes.fallback_candidates(
                source,
                &filter,
                text_ids.as_ref(),
                request.allow_scan,
                true,
                limits.max_query_candidates,
                cancellation,
                memory,
            ),
        };
        if let Some(order) = group_order {
            let aggregates: Vec<_> = request.aggregate.values().collect();
            let groups = collect_groups(
                source,
                request,
                &order,
                structured,
                candidate_ids,
                workspace::candidate_storage(limits)?,
                resident_filter,
                &aggregates,
                &group_kinds,
                &aggregate_kinds,
                limits,
                cancellation,
                memory,
            )?;
            let (response, retained) = finish_groups(
                groups,
                request,
                &order,
                &aggregates,
                &group_kinds,
                &aggregate_kinds,
                limits,
                cancellation,
                memory,
            )?;
            let (kept, kept_bytes) = retain(RemainingRows::empty(), memory)?;
            return Ok(((response, kept), allocation::add(retained, kept_bytes)?));
        }

        let candidates = candidate_ids(memory)?;
        let mut page = PageWriter::new(selection.as_ref(), bound, candidates.len(), memory)?;
        let iterator_bytes = workspace::imbl_iterator_bytes()?;
        memory.reserve(iterator_bytes)?;
        let (kept, kept_bytes) = if request.sort.is_empty() && scores.is_none() {
            // Candidate IDs are already in result order: copy the first page
            // and pass the rest on without reading them.
            let mut ids = candidates.iter().peekable();
            let mut copied = 0;
            while let Some(id) = ids.peek() {
                cancellation.check()?;
                if page.is_full()
                    || !document_source::with_live(source, id, None, cancellation, |document| {
                        page.push(document, None, memory)
                    })?
                {
                    break;
                }
                ids.next();
                copied += 1;
            }
            let remaining = RemainingRows {
                rows: Remaining::Candidates(ids),
                len: candidates.len() - copied,
            };
            retain(remaining, memory)?
        } else {
            // When every candidate's row fits in the page, each is copied while
            // its sort keys are read, so no document is loaded a second time.
            let copy = (!request.sort.is_empty() && candidates.len() <= bound.rows)
                .then_some((selection.as_ref(), bound.bytes));
<<<<<<< HEAD
            // For a partial page, a complete scalar index can order the
            // cursor too. Keep the document loans for archivable collections
            // so an unhydrated row beyond this page still fails the query.
            let (ordered, ordered_bytes, copies) = if candidates.len() > bound.rows
                && matches!(resident_filter, Some(structured::Node::All))
                && self.seek_projection.is_none()
                && candidates.ptr_eq(&structured.ids)
                && let [sort] = request.sort.as_slice()
                && let Some(field) = structured.fields.get(&sort.field)
                && source.definition().retention_class == CollectionRetentionClass::Operational
                && let Some((rows, bytes)) = resident_order::rows(
                    field,
                    sort.direction,
                    candidates.len(),
                    cancellation,
                    memory,
                )? {
                (rows, bytes, None)
            } else {
                order(
                    source,
                    request,
                    &candidates,
                    scores.as_ref(),
                    &sort_kinds,
                    copy,
                    cancellation,
                    memory,
                )?
            };
=======
            let (ordered, ordered_bytes, copies) = order(
                source,
                request,
                structured,
                &candidates,
                scores.as_ref(),
                &sort_kinds,
                copy,
                cancellation,
                memory,
            )?;
>>>>>>> origin/master
            let (mut copies, mut unused) =
                copies.map_or((Vec::new(), 0), |copies| (copies.rows, copies.admitted));
            let mut copied = 0;
            for row in &ordered {
                cancellation.check()?;
                if page.is_full() {
                    break;
                }
                // Kept copies are in candidate order, one for each candidate.
                let copy = copies
                    .get_mut(row.position)
                    .filter(|(id, copied, _)| *id == row.id && copied.is_some());
                let pushed = match copy {
                    Some((_, row, bytes)) => {
                        let taken = page.push_owned(row, *bytes)?;
                        if taken {
                            // The page now holds this copy and its admission.
                            unused -= *bytes;
                        }
                        taken
                    }
                    None => document_source::with_live(
                        source,
                        row.id,
                        None,
                        cancellation,
                        |document| page.push(document, row.score, memory),
                    )?,
                };
                if !pushed {
                    break;
                }
                copied += 1;
            }
            // Copies the page did not take die here, before anything is
            // retained, with their admission and the vector's.
            drop(copies);
            memory.release(unused)?;
            let remaining = RemainingRows {
                rows: Remaining::Ordered(ordered[copied..].iter()),
                len: ordered.len() - copied,
            };
            let kept = retain(remaining, memory)?;
            drop(ordered);
            memory.release(ordered_bytes)?;
            kept
        };
        memory.release(iterator_bytes)?;
        drop(candidates);
        let (rows, retained) = page.finish();
        let response = QueryResponse {
            revision: 0,
            rows,
            aggregates: Vec::new(),
            cursor: None,
        };
        cancellation.check()?;
        Ok(((response, kept), allocation::add(retained, kept_bytes)?))
    }
}

/// A row copied during ordering: its ID, the copy until a page takes it, and
/// the bytes admitted for that copy.
type CopiedRow<'a> = (&'a str, Option<QueryRow>, u64);

/// Every candidate's row, copied while its sort keys are read, for a query
/// whose candidates all fit in one page. The copies are optional and all or
/// nothing: they are given up, and the page loads its rows as it does without
/// them, as soon as they would not all fit in the page's bytes or a
/// reservation is refused while they are held.
struct RowCopies<'a> {
    selection: Option<&'a Selection>,
    budget: usize,
    encoded: usize,
    rows: Vec<CopiedRow<'a>>,
    /// Admitted for the vector and for every copy in it.
    admitted: u64,
}

/// Give up every copy with its admission.
fn abandon_copies<W: QueryWorkspace>(
    copies: &mut Option<RowCopies<'_>>,
    memory: &mut QueryMemory<W>,
) -> Result<()> {
    match copies.take() {
        Some(held) => {
            let admitted = held.admitted;
            drop(held);
            memory.release(admitted)
        }
        None => Ok(()),
    }
}

/// Run a step the query cannot do without. Row copies are optional, so when
/// the step is refused for want of memory while they are held, they are given
/// up and the step runs once more. A refused step leaves `memory` as it was.
fn required<W: QueryWorkspace, T>(
    memory: &mut QueryMemory<W>,
    copies: &mut Option<RowCopies<'_>>,
    mut step: impl FnMut(&mut QueryMemory<W>) -> Result<T>,
) -> Result<T> {
    match step(memory) {
        Err(refused) if refused.code == ErrorCode::ResourceExhausted && copies.is_some() => {
            abandon_copies(copies, memory)?;
            step(memory)
        }
        other => other,
    }
}

/// A validated scalar field partitions the collection, including missing
/// and null. Only reverse the values: ties always keep ascending ID order.
/// The caller admits the result vector and both tree cursors.
fn posting_order<'a>(
    field: &'a structured::FieldIndex,
    direction: Direction,
    candidates: &IdSet,
    whole: bool,
    cancellation: &QueryCancellation,
) -> Result<Vec<OrderedRow<'a>>> {
    let mut ordered = Vec::with_capacity(candidates.len());
    let mut entries = field.entries.iter();
    while let Some((_, posting)) = if direction == Direction::Desc {
        entries.next_back()
    } else {
        entries.next()
    } {
        for id in posting {
            cancellation.check()?;
            if whole || candidates.contains(id) {
                if ordered.len() == candidates.len() {
                    return Err(Error::new(
                        ErrorCode::Corruption,
                        "excess ordered posting IDs",
                    ));
                }
                ordered.push(OrderedRow {
                    id,
                    score: None,
                    keys: Box::default(),
                    position: 0, // No row copies to locate.
                });
            }
        }
    }
    if ordered.len() != candidates.len() {
        return Err(Error::new(
            ErrorCode::Corruption,
            "missing ordered posting IDs",
        ));
    }
    Ok(ordered)
}

/// Result order for sorted and ranked queries. When no index supplies the
/// order, read each candidate's sort keys. Bodies are copied later unless
/// `copy` (the page's selection and byte bound) lets every row be copied on
/// the same loan. Returns the ordered rows, their admitted bytes, which stay
/// live, and the copies if they were all kept.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn order<'a, S: DocumentSource + ?Sized, W: QueryWorkspace>(
    source: &S,
    request: &QueryRequest,
    structured: &'a Structured,
    candidates: &'a IdSet,
    scores: Option<&BTreeMap<String, f32>>,
    sort_kinds: &[Option<ScalarType>],
    copy: Option<(Option<&'a Selection>, usize)>,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<(Vec<OrderedRow<'a>>, u64, Option<RowCopies<'a>>), S::Failure> {
    let ordered_bytes = allocation::vec_bytes::<OrderedRow<'_>>(candidates.len())?;
    memory.reserve(ordered_bytes)?;
    // As for broad grouped counts, bound the scan to eight posting IDs per
    // candidate. More selective queries sort just their own document keys.
    if let [sort] = request.sort.as_slice()
        && scores.is_none()
        && !candidates.is_empty()
        && candidates.len() <= structured.ids.len()
        && structured.ids.len() <= candidates.len().saturating_mul(8)
        && let Some(field) = structured.fields.get(&sort.field)
    {
        // The caller admitted one tree cursor. Reserve a second for the
        // nested posting or fall back to the one-cursor document plan.
        let extra = workspace::imbl_iterator_bytes()?;
        match memory.reserve(extra) {
            Ok(()) => {
                let ordered = posting_order(
                    field,
                    sort.direction,
                    candidates,
                    candidates.ptr_eq(&structured.ids),
                    cancellation,
                )?;
                memory.release(extra)?;
                return Ok((ordered, ordered_bytes, None));
            }
            Err(error) if error.code == ErrorCode::ResourceExhausted => cancellation.check()?,
            Err(error) => return Err(error.into()),
        }
    }
    let mut ordered = Vec::with_capacity(candidates.len());
    // The copies' vector is as optional as the copies.
    let mut copies = match copy {
        Some((selection, budget)) => {
            let admitted = allocation::vec_bytes::<CopiedRow<'_>>(candidates.len())?;
            memory.reserve(admitted).ok().map(|()| RowCopies {
                selection,
                budget,
                encoded: 0,
                rows: Vec::with_capacity(candidates.len()),
                admitted,
            })
        }
        None => None,
    };
    let mut keys_bytes = 0u64;
    let mut has_numeric_sort_key = false;
    for (position, id) in candidates.iter().enumerate() {
        cancellation.check()?;
        let score = scores.and_then(|scores| scores.get(id.as_ref())).copied();
        let keys = if request.sort.is_empty() {
            Box::default()
        } else {
            document_source::with_live(source, id, None, cancellation, |document| {
                let mut bytes = allocation::vec_bytes::<Scalar>(request.sort.len())?;
                required(memory, &mut copies, |memory| memory.reserve(bytes))?;
                let mut keys = Vec::with_capacity(request.sort.len());
                for (sort, kind) in request.sort.iter().zip(sort_kinds) {
                    let (key, key_bytes) = required(memory, &mut copies, |memory| {
                        scalar::query_scalar(
                            allocation::pointer(&document.body, &sort.field),
                            *kind,
                            memory,
                        )
                    })?;
                    has_numeric_sort_key |= matches!(key, Scalar::Number(_));
                    bytes = allocation::add(bytes, key_bytes)?;
                    keys.push(key);
                }
                keys_bytes = allocation::add(keys_bytes, bytes)?;
                if let Some(held) = copies.as_mut() {
                    let row = BorrowedRow {
                        document,
                        selection: held.selection,
                        score,
                    };
                    // Anything that stops this copy stops them all.
                    let copy = page::encoded_len(&row)
                        .and_then(|encoded| Ok((encoded, row.clone_bytes()?)))
                        .ok()
                        .filter(|(encoded, clone)| {
                            held.encoded = held.encoded.saturating_add(*encoded).saturating_add(1);
                            held.encoded <= held.budget && memory.reserve(*clone).is_ok()
                        });
                    match copy {
                        Some((_, clone)) => {
                            held.rows.push((id.as_ref(), Some(row.into_owned()), clone));
                            held.admitted = allocation::add(held.admitted, clone)?;
                        }
                        None => abandon_copies(&mut copies, memory)?,
                    }
                }
                // Built at its exact capacity, so boxing does not reallocate.
                Ok(keys.into_boxed_slice())
            })?
        };
        ordered.push(OrderedRow {
            id,
            score,
            keys,
            position,
        });
    }
    let decimal_scratch = if has_numeric_sort_key {
        scalar::PROVISIONAL_DECIMAL_SCRATCH_BYTES
    } else {
        0
    };
    required(memory, &mut copies, |memory| {
        memory.reserve(decimal_scratch)
    })?;
    cancellation::sort(&mut ordered, cancellation, |left, right| {
        for ((a, b), order) in left.keys.iter().zip(&right.keys).zip(&request.sort) {
            let ordering = a.cmp(b);
            let ordering = if order.direction == Direction::Desc {
                ordering.reverse()
            } else {
                ordering
            };
            if !ordering.is_eq() {
                return ordering;
            }
        }
        // Explicit field sorting takes precedence. Search defaults to rank.
        if request.sort.is_empty() {
            return rank::query_compare(left.score, left.id, right.score, right.id);
        }
        left.id.cmp(right.id)
    })?;
    memory.release(decimal_scratch)?;
    // Keys are only needed to sort; the rows keep IDs borrowed from candidates.
    for row in &mut ordered {
        drop(std::mem::take(&mut row.keys));
    }
    memory.release(keys_bytes)?;
    Ok((ordered, ordered_bytes, copies))
}

struct OrderedRow<'a> {
    id: &'a str,
    score: Option<f32>,
    keys: Box<[Scalar]>,
    /// Where `id` is among the candidates, so that a row copied while its
    /// keys were read is found without a search.
    position: usize,
}

// Each candidate's row is admitted at this size: the position takes the
// space that boxing the keys gave up.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<OrderedRow<'static>>() == 48);

/// The rows after a page, in result order: each item is a document ID and its
/// search score. Borrowed from the candidates or index, so nothing is copied
/// until the caller decides what to keep.
pub struct RemainingRows<'a> {
    rows: Remaining<'a>,
    len: usize,
}
enum Remaining<'a> {
    Candidates(
        std::iter::Peekable<imbl::ordset::Iter<'a, Arc<str>, imbl::shared_ptr::DefaultSharedPtr>>,
    ),
    Ordered(std::slice::Iter<'a, OrderedRow<'a>>),
}
impl RemainingRows<'_> {
    fn empty() -> Self {
        Self {
            rows: Remaining::Ordered([].iter()),
            len: 0,
        }
    }
}
impl<'a> Iterator for RemainingRows<'a> {
    type Item = (&'a str, Option<f32>);
    fn next(&mut self) -> Option<Self::Item> {
        let row = match &mut self.rows {
            Remaining::Candidates(ids) => ids.next().map(|id| (id.as_ref(), None)),
            Remaining::Ordered(rows) => rows.next().map(|row| (row.id, row.score)),
        };
        self.len = self.len.saturating_sub(usize::from(row.is_some()));
        row
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl ExactSizeIterator for RemainingRows<'_> {}

fn check_shape(request: &QueryRequest, limits: &Limits) -> Result<()> {
    if request.sort.len() > 8
        || request.select.len() > 64
        || request.aggregate.len() > 16
        || request.group_by.len() > 8
    {
        return Err(invalid(
            "query exceeds its sort (8), select (64), aggregate (16) or group_by (8) limit",
        ));
    }
    if request.is_aggregate() {
        if !request.select.is_empty() {
            return Err(invalid(
                "aggregate queries return groups, not rows; remove select",
            ));
        }
    } else if !request.group_by.is_empty() {
        return Err(invalid("group_by requires an aggregate"));
    }
    // Rows per page, or the groups an aggregate query returns at most: every
    // group when an aggregate query sets no limit.
    if request
        .result_limit()
        .is_some_and(|limit| limit == 0 || limit > limits.max_page_size)
    {
        return Err(invalid(format!(
            "limit must be between 1 and {}",
            limits.max_page_size
        )));
    }
    if let Some(search) = &request.search
        && search.distance.is_some()
        && search.mode != TextMode::Fuzzy
    {
        return Err(invalid("distance applies only to fuzzy search"));
    }
    Ok(())
}

/// Aggregate queries return only their groups: no row is copied, and counts
/// of matching documents do not read document bodies at all, nor do counts
/// grouped by one indexed field when its postings are cheaper to intersect
/// ([`group_counts`]). `sort` orders the returned entries and `limit` keeps
/// the first of them ([`groups`]).
#[allow(clippy::too_many_arguments)]
fn collect_groups<S: DocumentSource + ?Sized, W: QueryWorkspace>(
    source: &S,
    request: &QueryRequest,
    order: &GroupOrder,
    structured: &Structured,
    candidate_ids: impl FnOnce(&mut QueryMemory<W>) -> ReadResult<IdSet, S::Failure>,
    prepaid_candidate_bytes: u64,
    resident_filter: Option<&structured::Node<'_>>,
    aggregates: &[&Aggregation],
    group_kinds: &[Option<ScalarType>],
    aggregate_kinds: &[Option<ScalarType>],
    limits: &Limits,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<group_counts::Groups, S::Failure> {
    // The map holds groups in their result order when only group fields are
    // sorted, and a limit then bounds the groups kept while reading. Otherwise
    // it holds them in ascending group key order, the order of their ties.
    let by_key = order.by_key();
    let mut admission = GroupAdmission {
        // A group-ordered limit holds only the groups it can still return.
        keep: order.limit.filter(|_| by_key),
        // Only unbounded queries return every key. With a limit even a group
        // currently in first place may later fall outside the response.
        check_returned: order.limit.is_none(),
        returned: 0,
    };
    let initial_groups = || -> Result<group_counts::Groups> {
        let mut groups = BTreeMap::new();
        if request.group_by.is_empty() {
            if limits.max_query_groups == 0 {
                return Err(exhausted("query group budget exceeded"));
            }
            groups.insert(Vec::new(), Accumulator::group(aggregates));
        }
        Ok(groups)
    };
    let counts_rows = aggregates.iter().all(|aggregate| {
        aggregate.function == AggregateFunction::Count && aggregate.field.is_none()
    });
    let fixed_group = match (resident_filter, request.group_by.as_slice()) {
        (Some(filter), [path]) if counts_rows && group_kinds[0].is_some() => {
            filter.fixed_value(path)
        }
        _ => None,
    };
    let range = match resident_filter {
        Some(filter) if counts_rows => structured.count_range(filter, &request.group_by)?,
        _ => None,
    };
    if let Some(range) = &range
        && !request.group_by.is_empty()
    {
        let (matched, values) = range.cardinality(limits.max_query_candidates, cancellation)?;
        return Ok(group_counts::collect_known(
            || range.entries(),
            |_, posting| posting.len(),
            matched,
            values,
            admission,
            order,
            aggregates,
            limits,
            cancellation,
            memory,
        )?);
    }
    if counts_rows && (request.group_by.is_empty() || fixed_group.is_some()) {
        let count = match range {
            Some(range) => range.row_count(limits.max_query_candidates, cancellation)?,
            None => candidate_ids(memory)?.len(),
        };
        let matched = u64::try_from(count).map_err(|_| exhausted("count overflow"))?;
        let mut groups = initial_groups()?;
        if let Some(value) = fixed_group
            && matched != 0
        {
            let key = vec![Directed {
                value: scalar(Some(value), group_kinds[0])?,
                descending: order.layout[0].1,
            }];
            admission.admit(&mut groups, key, aggregates, limits, memory)?;
        }
        for accumulator in groups.values_mut().flatten() {
            *accumulator = Accumulator::Count(matched);
        }
        return Ok(groups);
    }
    let selected = match resident_filter {
        Some(filter) if counts_rows => group_counts::selected_counts(
            structured,
            filter,
            request,
            limits.max_query_candidates,
            cancellation,
            memory,
        )?,
        _ => None,
    };
    let deferred = match selected {
        Some(group_counts::SelectedCounts::Ready(counts)) => {
            return Ok(counts.collect(
                admission,
                order,
                aggregates,
                limits,
                cancellation,
                memory,
            )?);
        }
        Some(group_counts::SelectedCounts::AfterPostingPlan(counts)) => Some(counts),
        None => None,
    };
    if let Some(
        filter @ structured::Node::Leaf {
            test: structured::Test::Range { .. },
            ..
        },
    ) = resident_filter
        && admission.keep.is_none()
        && let Some(field) = group_counts::count_field(structured, request)
        && field.entries.len() > group_counts::MAX_CLASSIFIED_VALUES
        && let Some((matched, postings)) = structured.sparse_run_postings(
            filter,
            limits.max_query_candidates,
            cancellation,
            memory,
        )?
    {
        if matched >= 1024
            && let Some(counts) = group_counts::range_hash_counts(
                request,
                field,
                &postings,
                matched,
                structured.ids.len(),
                cancellation,
                memory,
            )?
        {
            return Ok(counts.collect(
                admission,
                order,
                aggregates,
                limits,
                cancellation,
                memory,
            )?);
        }
        if group_counts::prefer_sparse_runs(
            field,
            matched,
            structured.ids.len(),
            cancellation,
            memory,
        )? {
            let iterator = workspace::imbl_iterator_bytes()?;
            memory.reserve(iterator)?;
            let page = postings.clone();
            let groups = group_counts::collect_runs(
                source,
                field,
                &request.group_by[0],
                postings,
                matched,
                |memory| {
                    if let Some(ids) = group_counts::OrderedRunIds::from_page(
                        page,
                        matched,
                        prepaid_candidate_bytes,
                        cancellation,
                    )? {
                        return Ok(ids);
                    }
                    candidate_ids(memory).map(group_counts::OrderedRunIds::Set)
                },
                order,
                aggregates,
                limits,
                &mut admission,
                cancellation,
                memory,
            )?;
            memory.release(iterator)?;
            return Ok(groups);
        }
    }
    let ids = candidate_ids(memory)?;
    let candidates = &ids;
    let mut groups = initial_groups()?;
    if let Some(counts) = group_counts::plan(
        structured,
        request,
        candidates,
        resident_filter.is_some(),
        cancellation,
        memory,
    )? {
        if let Some(known) = deferred {
            counts.release(memory)?;
            return Ok(known.collect(
                admission,
                order,
                aggregates,
                limits,
                cancellation,
                memory,
            )?);
        }
        groups = counts.collect(
            admission,
            order,
            aggregates,
            candidates,
            limits,
            cancellation,
            memory,
        )?;
    } else if let Some(filter) = resident_filter
        && admission.keep.is_none()
        && let Some(field) = group_counts::count_field(structured, request)
        && let Some(postings) =
            structured.group_postings(filter, candidates.len(), cancellation, memory)?
    {
        let iterator = workspace::imbl_iterator_bytes()?;
        memory.reserve(iterator)?;
        groups = group_counts::collect_runs(
            source,
            field,
            &request.group_by[0],
            postings,
            candidates.len(),
            |_| Ok(group_counts::OrderedRunIds::Set(candidates.clone())),
            order,
            aggregates,
            limits,
            &mut admission,
            cancellation,
            memory,
        )?;
        memory.release(iterator)?;
    } else {
        let iterator_bytes = workspace::imbl_iterator_bytes()?;
        memory.reserve(iterator_bytes)?;
        // Reuse the admitted iterator for one field dictionary at a time.
        if request.group_by.is_empty()
            && matches!(resident_filter, Some(structured::Node::All))
            // History records still require the normal hydration checks.
            && source.definition().retention_class == CollectionRetentionClass::Operational
            && !candidates.is_empty()
            && candidates.ptr_eq(&structured.ids)
            && resident_aggregates::collect(structured, aggregates, &mut groups, cancellation)?
        {
            memory.release(iterator_bytes)?;
            return Ok(groups);
        }
        for id in candidates {
            cancellation.check()?;
            document_source::with_live(source, id, None, cancellation, |document| {
                let key = order
                    .layout
                    .iter()
                    .map(|&(position, descending)| {
                        let value = scalar(
                            allocation::pointer(&document.body, &request.group_by[position]),
                            group_kinds[position],
                        )?;
                        Ok(Directed { value, descending })
                    })
                    .collect::<Result<Vec<_>>>()?;
                let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)?
                else {
                    // The document's group can no longer be returned, so it
                    // adds nothing. A numeric input that no declared index
                    // has checked must still be a number, as without a limit.
                    for (aggregate, kind) in aggregates.iter().zip(aggregate_kinds) {
                        if aggregate.function != AggregateFunction::Count && kind.is_none() {
                            Exact::input(
                                aggregate
                                    .field
                                    .as_deref()
                                    .and_then(|path| allocation::pointer(&document.body, path)),
                                None,
                            )?;
                        }
                    }
                    return Ok(());
                };
                for ((accumulator, aggregate), kind) in
                    values.iter_mut().zip(aggregates).zip(aggregate_kinds)
                {
                    accumulator.add(
                        aggregate,
                        aggregate
                            .field
                            .as_deref()
                            .and_then(|path| allocation::pointer(&document.body, path)),
                        *kind,
                    )?;
                }
                Ok(())
            })?;
        }
        memory.release(iterator_bytes)?;
    }
    Ok(groups)
}

/// Rank and encode the selected groups under the response byte budget.
#[allow(clippy::too_many_arguments)]
fn finish_groups<W: QueryWorkspace>(
    groups: group_counts::Groups,
    request: &QueryRequest,
    order: &GroupOrder,
    aggregates: &[&Aggregation],
    group_kinds: &[Option<ScalarType>],
    aggregate_kinds: &[Option<ScalarType>],
    limits: &Limits,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<(QueryResponse, u64)> {
    let mut output = Vec::with_capacity(order.limit.unwrap_or(usize::MAX).min(groups.len()));
    // The whole response stays within the byte limit, as a row page does:
    // the envelope at the largest revision, then the groups it returns.
    let envelope = page::envelope_bytes()?;
    if envelope > limits.max_result_bytes {
        return Err(exhausted("query result byte budget exceeded"));
    }
    let mut budget = ResultBudget::new(limits.max_result_bytes);
    budget.bytes = envelope;
    // For a flat grouped count, only the scalar and count digits vary.
    // Charge the escaped names directly even when the filter selects one group.
    let flat_count = match (request.group_by.as_slice(), aggregates) {
        ([path], [aggregate])
            if !groups.is_empty()
                && aggregate.function == AggregateFunction::Count
                && !path[1..].contains(['/', '~']) =>
        {
            let name = &path[1..];
            let alias = request.aggregate.keys().next().expect("one count");
            let member = page::encoded_len(&name)? + 1;
            // Both inner objects include braces. The count member adds its colon.
            let fixed = br#"{"group":{},"values":{}}"#.len() + page::encoded_len(alias)? + 1;
            Some((name, alias, member, fixed))
        }
        _ => None,
    };
    let mut emit = |mut key: Vec<Directed>, mut accumulators: Vec<Accumulator>| -> Result<()> {
        cancellation.check()?;
        let mut group = Map::new();
        let mut values = Map::new();
        let comma = usize::from(!output.is_empty());
        if let Some((name, alias, member, fixed)) = flat_count {
            let part = group_value(key.pop().expect("one group field").value, group_kinds[0])?;
            let Some(Accumulator::Count(count)) = accumulators.pop() else {
                unreachable!("one count accumulator");
            };
            let number = serde_json::Number::from(count);
            let member = if part.is_some() { member } else { 0 };
            let bytes = fixed + comma + member + number.as_str().len();
            budget.bytes = budget.bytes.saturating_add(bytes);
            if budget.bytes > budget.max {
                return Err(exhausted("query result byte budget exceeded"));
            }
            if let Some(value) = part {
                budget.account(&value)?;
                group.insert(name.to_owned(), value);
            }
            values.insert(alias.clone(), Value::Number(number));
        } else {
            for (position, (path, kind)) in request.group_by.iter().zip(group_kinds).enumerate() {
                let part = std::mem::replace(&mut key[order.slot[position]].value, Scalar::Missing);
                if let Some(value) = group_value(part, *kind)? {
                    Selection::insert(&mut group, path, value)?;
                }
            }
            for (((alias, aggregate), accumulator), kind) in request
                .aggregate
                .iter()
                .zip(accumulators)
                .zip(aggregate_kinds)
            {
                values.insert(alias.clone(), accumulator.finish(aggregate, *kind)?);
            }
            // The group and values maps supply their own braces. Only the outer
            // keys, punctuation, and the separator between entries are fixed.
            let framing = br#"{"group":,"values":}"#.len() + comma;
            budget.bytes = budget.bytes.saturating_add(framing);
            budget.account(&group)?;
            budget.account(&values)?;
        }
        let mut entry = Map::new();
        entry.insert("group".into(), Value::Object(group));
        entry.insert("values".into(), Value::Object(values));
        output.push(Value::Object(entry));
        Ok(())
    };
    if order.by_key() || groups.len() <= 1 {
        for (key, accumulators) in groups.into_iter().take(order.limit.unwrap_or(usize::MAX)) {
            emit(key, accumulators)?;
        }
    } else {
        let (mut entries, chosen, admitted) =
            rank_groups(groups, aggregates, order, cancellation, memory)?;
        for &index in &chosen {
            let (key, accumulators) = std::mem::take(&mut entries[index]);
            emit(key, accumulators)?;
        }
        drop((entries, chosen));
        memory.release(admitted)?;
    }
    let retained = if output.is_empty() {
        0
    } else {
        let array_bytes = budget.bytes - (envelope - 2);
        workspace::product(workspace::bytes(array_bytes)?, 3)?
    };
    cancellation.check()?;
    Ok((
        QueryResponse {
            revision: 0,
            rows: Vec::new(),
            aggregates: output,
            cursor: None,
        },
        retained,
    ))
}

/// Admission of new groups into an aggregate query's map: a group-ordered
/// limit's eviction, the group budget, the response bytes of returned keys
/// and their memory. Groups read from documents and groups counted from
/// postings pass the same checks.
struct GroupAdmission {
    /// Groups a group-ordered limit keeps while reading.
    keep: Option<usize>,
    /// Charge each new key's strings to the response: only an unbounded query
    /// returns every group it holds.
    check_returned: bool,
    returned: usize,
}

impl GroupAdmission {
    /// Whether a group-ordered limit holds all the groups it can return.
    fn full(&self, groups: &BTreeMap<Vec<Directed>, Vec<Accumulator>>) -> bool {
        self.keep.is_some_and(|keep| groups.len() >= keep)
    }

    /// The accumulators of `key`'s group, admitting a new group, or `None`
    /// when a full map ranks `key` after all of its groups.
    fn admit<'g, W: QueryWorkspace>(
        &mut self,
        groups: &'g mut BTreeMap<Vec<Directed>, Vec<Accumulator>>,
        key: Vec<Directed>,
        aggregates: &[&Aggregation],
        limits: &Limits,
        memory: &mut QueryMemory<W>,
    ) -> Result<Option<&'g mut Vec<Accumulator>>> {
        if !groups.contains_key(&key) {
            // A full map takes a new group only in place of its worst,
            // which then can never rank among the kept groups again.
            let worst = match groups.last_key_value() {
                Some((worst, _)) if self.full(groups) => {
                    if key > *worst {
                        return Ok(None);
                    }
                    Some(group_key_bytes(worst, worst.capacity())?)
                }
                _ => None,
            };
            if worst.is_none() && groups.len() >= limits.max_query_groups {
                return Err(exhausted("query group budget exceeded"));
            }
            let (bytes, strings) = group_key_bytes(&key, key.capacity())?;
            if self.check_returned {
                self.returned = self.returned.saturating_add(strings);
                if self.returned > limits.max_result_bytes {
                    return Err(exhausted("query result byte budget exceeded"));
                }
            }
            memory.reserve(bytes)?;
            if let Some((bytes, _)) = worst {
                drop(groups.pop_last());
                memory.release(bytes)?;
            }
        }
        Ok(Some(
            groups
                .entry(key)
                .or_insert_with(|| Accumulator::group(aggregates)),
        ))
    }
}

/// A group's key, in its map layout, and its accumulators.
type GroupEntry = (Vec<Directed>, Vec<Accumulator>);

/// Order groups by aggregate values: every group in ascending key order, the
/// positions of those it returns in result order, and the bytes admitted for
/// both vectors and the averages. Only averages that are sort keys are
/// computed for every group; the other values are compared where they
/// accumulated, and the groups that are not returned are never finished.
fn rank_groups<W: QueryWorkspace>(
    groups: BTreeMap<Vec<Directed>, Vec<Accumulator>>,
    aggregates: &[&Aggregation],
    order: &GroupOrder,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<(Vec<GroupEntry>, Vec<usize>, u64)> {
    let count = groups.len();
    // Averages compare as returned, rounded at their scale; each is computed
    // once per group.
    let mut averaged: Vec<usize> = Vec::new();
    for (key, _) in &order.keys {
        if let GroupSort::Value(index) = *key
            && aggregates[index].function == AggregateFunction::Avg
            && !averaged.contains(&index)
        {
            averaged.push(index);
        }
    }
    let averages_len = count
        .checked_mul(averaged.len())
        .ok_or_else(|| exhausted("query group budget exceeded"))?;
    let mut admitted = allocation::add(
        allocation::add(
            allocation::vec_bytes::<GroupEntry>(count)?,
            allocation::vec_bytes::<usize>(count)?,
        )?,
        allocation::vec_bytes::<Option<BigDecimal>>(averages_len)?,
    )?;
    // Scale alignment during decimal comparisons can allocate as well as
    // rounding an average. Keep scratch admitted through the sort.
    let scratch = scalar::PROVISIONAL_DECIMAL_SCRATCH_BYTES;
    memory.reserve(allocation::add(admitted, scratch)?)?;
    let mut entries: Vec<GroupEntry> = Vec::with_capacity(count);
    for entry in groups {
        cancellation.check()?;
        entries.push(entry);
    }
    let mut averages: Vec<Option<BigDecimal>> = Vec::with_capacity(averages_len);
    for (_, accumulators) in &entries {
        cancellation.check()?;
        for &index in &averaged {
            let scale = aggregates[index].scale.expect("validated average scale");
            // An average keeps one digit per place of its scale: admit its
            // coefficient before computing it.
            let bytes = accumulators[index].average_bytes(scale);
            memory.reserve(bytes)?;
            admitted = allocation::add(admitted, bytes)?;
            averages.push(accumulators[index].average(scale));
        }
    }
    #[cfg(feature = "makoto-topk")]
    if let Some(chosen) = topk::rank(&entries, aggregates, order, cancellation)? {
        drop(averages);
        memory.release(scratch)?;
        return Ok((entries, chosen, admitted));
    }
    let mut chosen: Vec<usize> = Vec::with_capacity(count);
    for position in 0..count {
        cancellation.check()?;
        chosen.push(position);
    }
    let returned = order.limit.unwrap_or(count).min(count);
    cancellation::smallest(&mut chosen, returned, cancellation, |&left, &right| {
        for &(key, descending) in &order.keys {
            let ordering = match key {
                GroupSort::Group(position) => {
                    let slot = order.slot[position];
                    entries[left].0[slot]
                        .value
                        .cmp(&entries[right].0[slot].value)
                }
                GroupSort::Value(index) => {
                    let (a, b) = (&entries[left].1[index], &entries[right].1[index]);
                    match aggregates[index].function {
                        AggregateFunction::Count
                        | AggregateFunction::Sum
                        | AggregateFunction::Min
                        | AggregateFunction::Max => a.compare(b),
                        AggregateFunction::Avg => {
                            let column = averaged
                                .iter()
                                .position(|averaged| *averaged == index)
                                .expect("every averaged sort key is computed");
                            let at = |group: usize| &averages[group * averaged.len() + column];
                            at(left).cmp(at(right))
                        }
                    }
                }
            };
            let ordering = if descending {
                ordering.reverse()
            } else {
                ordering
            };
            if !ordering.is_eq() {
                return ordering;
            }
        }
        // Positions follow ascending group key order.
        left.cmp(&right)
    })?;
    chosen.truncate(returned);
    drop(averages);
    memory.release(scratch)?;
    Ok((entries, chosen, admitted))
}

struct PreparedIndexCollection<'a, R: CollectionRecords, D: DocumentChanges> {
    name: String,
    indexes: CollectionIndexes,
    input: PreparedIndexInput<'a, R, D>,
}
enum PreparedIndexInput<'a, R: CollectionRecords, D: DocumentChanges> {
    Rebuild(index_input::CheckedRecords<'a, R>),
    Delta {
        source: index_input::CheckedChanges<'a, D>,
        text_changed: bool,
    },
}

/// Serializes borrowed values for exact capacity checks before any body clone.
struct BorrowedRow<'a> {
    document: &'a Document,
    selection: Option<&'a Selection>,
    score: Option<f32>,
}
impl serde::Serialize for BorrowedRow<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut row = serializer.serialize_struct("QueryRow", 4)?;
        row.serialize_field("id", &self.document.id)?;
        row.serialize_field("version", &self.document.version)?;
        match self.selection {
            Some(selection) => row.serialize_field("body", &selection.view(&self.document.body))?,
            None => row.serialize_field("body", &self.document.body)?,
        }
        row.serialize_field("score", &self.score)?;
        row.end()
    }
}
impl BorrowedRow<'_> {
    fn clone_bytes(&self) -> Result<u64> {
        let body = match self.selection {
            Some(selection) => selection.clone_bytes(&self.document.body)?,
            None => allocation::json_clone_bytes(&self.document.body)?,
        };
        allocation::add(allocation::string_clone_bytes(&self.document.id)?, body)
    }

    fn into_owned(self) -> QueryRow {
        QueryRow {
            id: self.document.id.clone(),
            version: self.document.version,
            body: match self.selection {
                Some(selection) => selection.project(&self.document.body),
                None => self.document.body.clone(),
            },
            score: self.score,
        }
    }
}

/// What one aggregate keeps for one group: a count; the count and exact sum
/// of its numeric inputs, for sum and avg; or its extreme input so far, for
/// min and max. Each aggregate updates only what it returns, and short inputs
/// never allocate ([`exact`]).
#[derive(Clone, Debug)]
enum Accumulator {
    Count(u64),
    Sum { count: u64, sum: Exact },
    Extreme(Option<Exact>),
}

// The workspace estimate allows 96 bytes for each aggregate of a group.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Accumulator>() <= 96);

impl Accumulator {
    /// A new group's accumulators, one for each aggregate in order.
    fn group(aggregates: &[&Aggregation]) -> Vec<Self> {
        aggregates
            .iter()
            .map(|aggregate| match aggregate.function {
                AggregateFunction::Count => Self::Count(0),
                AggregateFunction::Sum | AggregateFunction::Avg => Self::Sum {
                    count: 0,
                    sum: Exact::default(),
                },
                AggregateFunction::Min | AggregateFunction::Max => Self::Extreme(None),
            })
            .collect()
    }

    fn add(
        &mut self,
        aggregate: &Aggregation,
        value: Option<&Value>,
        kind: Option<ScalarType>,
    ) -> Result<()> {
        if let Self::Count(count) = self {
            if aggregate.field.is_none() || value.is_some_and(|value| !value.is_null()) {
                *count += 1;
            }
            return Ok(());
        }
        let Some(input) = Exact::input(value, kind)? else {
            return Ok(());
        };
        match self {
            Self::Sum { count, sum } => {
                *count += 1;
                sum.add(&input);
            }
            Self::Extreme(extreme) => {
                let better = extreme.as_ref().is_none_or(|current| {
                    if aggregate.function == AggregateFunction::Min {
                        input < *current
                    } else {
                        input > *current
                    }
                });
                if better {
                    *extreme = Some(input);
                }
            }
            Self::Count(_) => {}
        }
        Ok(())
    }

    /// Order by the value a count, sum, min or max returns; an absent min or
    /// max (null) comes first. Averages are rounded before they compare, see
    /// [`Self::average`]. Every group keeps the same kind for one aggregate.
    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (Self::Count(left), Self::Count(right)) => left.cmp(right),
            (Self::Sum { sum: left, .. }, Self::Sum { sum: right, .. }) => left.cmp(right),
            (Self::Extreme(left), Self::Extreme(right)) => left.cmp(right),
            _ => std::cmp::Ordering::Equal,
        }
    }

    /// The half-even average at `scale` places, or `None` without input.
    fn average(&self, scale: i64) -> Option<BigDecimal> {
        match self {
            Self::Sum { count, sum } => sum.average(*count, scale),
            _ => None,
        }
    }

    /// Heap bytes that [`Self::average`] at `scale` places retains at most.
    fn average_bytes(&self, scale: i64) -> u64 {
        match self {
            Self::Sum { sum, .. } => sum.average_bytes(scale),
            _ => 0,
        }
    }

    /// Results keep the field's declared type: decimal fields produce decimal
    /// strings and number fields exact JSON numbers. Counts are integers.
    fn finish(self, aggregate: &Aggregation, kind: Option<ScalarType>) -> Result<Value> {
        let value = |number: &Exact| numeric_value(&number.decimal(), kind);
        Ok(match self {
            Self::Count(count) => Value::from(count),
            Self::Sum { .. } if aggregate.function == AggregateFunction::Avg => {
                match self.average(aggregate.scale.expect("validated average scale")) {
                    Some(average) => numeric_value(&average, kind)?,
                    None => Value::Null,
                }
            }
            Self::Sum { sum, .. } => value(&sum)?,
            Self::Extreme(extreme) => extreme
                .as_ref()
                .map(value)
                .transpose()?
                .unwrap_or(Value::Null),
        })
    }
}

/// Integer quotient/remainder avoids the decimal library's default precision and
/// double rounding. This remains exact for large integers and scale=1000.
fn exact_average(sum: &BigDecimal, count: u64, scale: i64) -> BigDecimal {
    let (mut numerator, input_scale) = sum.as_bigint_and_exponent();
    let mut denominator = BigInt::from(count);
    let shift = scale - input_scale;
    if shift >= 0 {
        numerator *= BigInt::from(10).pow(shift as u32);
    } else {
        denominator *= BigInt::from(10).pow((-shift) as u32);
    }
    let mut quotient = &numerator / &denominator;
    let remainder = &numerator % &denominator;
    let doubled = remainder.abs() * 2;
    if doubled > denominator || (doubled == denominator && !(&quotient % 2u8).is_zero()) {
        quotient += if numerator.is_negative() { -1 } else { 1 };
    }
    BigDecimal::new(quotient, scale)
}

/// Backing retained by a new group's key of `capacity` slots, and the response
/// bytes its strings take at the least: each is returned as a quoted string.
fn group_key_bytes(key: &[Directed], capacity: usize) -> Result<(u64, usize)> {
    let mut bytes = allocation::vec_bytes::<Directed>(capacity)?;
    let mut returned = 0usize;
    for part in key {
        match &part.value {
            Scalar::String(text) => {
                bytes = allocation::add(bytes, allocation::string_clone_bytes(text)?)?;
                returned = returned.saturating_add(text.len()).saturating_add(2);
            }
            // Decimal ownership remains provisional, as for sort keys.
            Scalar::Number(_) => {
                bytes = allocation::add(bytes, scalar::PROVISIONAL_DECIMAL_KEY_BYTES)?;
            }
            Scalar::Missing | Scalar::Null | Scalar::Boolean(_) | Scalar::UpperBound => {}
        }
    }
    Ok((bytes, returned))
}

fn group_value(key: Scalar, kind: Option<ScalarType>) -> Result<Option<Value>> {
    Ok(match key {
        Scalar::Missing => None,
        Scalar::Null => Some(Value::Null),
        Scalar::Boolean(value) => Some(Value::Bool(value)),
        Scalar::String(value) => Some(Value::String(value.into_string())),
        Scalar::UpperBound => return Err(invalid("internal bound cannot be a stored value")),
        Scalar::Number(value) => Some(numeric_value(&value, kind)?),
    })
}

/// Count serialization bytes without allocating a second document/result buffer.
struct ResultBudget {
    bytes: usize,
    max: usize,
}
impl ResultBudget {
    fn new(max: usize) -> Self {
        Self { bytes: 0, max }
    }
    fn account(&mut self, value: &impl serde::Serialize) -> Result<()> {
        serde_json::to_writer(self, value)
            .map_err(|_| exhausted("query result byte budget exceeded"))
    }
}
impl io::Write for ResultBudget {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.bytes = self.bytes.saturating_add(buffer.len());
        if self.bytes > self.max {
            return Err(io::Error::other("result budget exceeded"));
        }
        Ok(buffer.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod document_source_tests;
#[cfg(test)]
mod source_test_utils;

#[cfg(test)]
mod index_input_tests;

#[cfg(test)]
mod definition_identity_tests;

#[cfg(test)]
mod bench_tests;
