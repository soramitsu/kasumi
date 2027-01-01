use crate::scalar::{
    IndexString, Scalar, exhausted, indexed_values, invalid, scalar, validate_pointer,
};
use crate::{
    CollectionRecords, DocumentChanges, DocumentSource, QueryCancellation, ReadResult, Record,
    document_source,
};
use imbl::{OrdMap, OrdSet};
use kasumi_types::*;
use posting::leaf;
use posting::primary;
use posting::stored;
use serde_json::Value;
use sparse::card;
use sparse::conjunct;
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Bound, RangeBounds};
use std::sync::Arc;

pub(crate) type IdSet = OrdSet<Arc<str>>;
/// Every compound index of one document can retain the same immutable ID.
pub(crate) type TupleMap = OrdMap<Vec<Scalar>, Arc<str>>;

/// The documents indexed under one distinct scalar, in ID order.
///
/// A persistent set allocates a whole sixteen-slot leaf even for one ID, so a
/// high-cardinality field would retain that leaf for nearly every document of
/// the applying generation and of every generation reopened from disk. A sole
/// owner therefore stays inline and shares the collection's ID allocation. A
/// posting with two or more documents keeps its persistent set, so roots stay
/// shared with presence, the collection IDs and earlier generations.
///
/// Canonical form: `One` exactly when the posting has one document. Postings
/// are never empty while they are stored in a field.
#[derive(Debug, Clone)]
pub(crate) enum Posting {
    One(Arc<str>),
    Many(IdSet),
}

impl Posting {
    /// Share `ids` when it has more than one document.
    pub(crate) fn from_set(ids: &IdSet) -> Self {
        match ids.get_min() {
            Some(id) if ids.len() == 1 => Self::One(Arc::clone(id)),
            _ => Self::Many(ids.clone()),
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(ids) => ids.len(),
        }
    }

    pub(crate) fn contains(&self, id: &str) -> bool {
        match self {
            Self::One(owner) => owner.as_ref() == id,
            Self::Many(ids) => ids.contains(id),
        }
    }

    pub(crate) fn get_min(&self) -> Option<&Arc<str>> {
        match self {
            Self::One(owner) => Some(owner),
            Self::Many(ids) => ids.get_min(),
        }
    }

    pub(crate) fn iter(&self) -> PostingIter<'_> {
        match self {
            Self::One(owner) => PostingIter::One(std::iter::once(owner)),
            Self::Many(ids) => PostingIter::Many(ids.iter()),
        }
    }

    /// Both name the same immutable owner allocation or persistent root.
    #[cfg(test)]
    pub(crate) fn ptr_eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::One(a), Self::One(b)) => Arc::ptr_eq(a, b),
            (Self::Many(a), Self::Many(b)) => a.ptr_eq(b),
            _ => false,
        }
    }
}

impl PartialEq for Posting {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::One(a), Self::One(b)) => a == b,
            (Self::Many(a), Self::Many(b)) => a == b,
            _ => self.len() == other.len() && self.iter().eq(other.iter()),
        }
    }
}

pub(crate) enum PostingIter<'a> {
    One(std::iter::Once<&'a Arc<str>>),
    Many(<&'a IdSet as IntoIterator>::IntoIter),
}

impl<'a> Iterator for PostingIter<'a> {
    type Item = &'a Arc<str>;
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::One(owner) => owner.next(),
            Self::Many(ids) => ids.next(),
        }
    }
}

impl<'a> IntoIterator for &'a Posting {
    type Item = &'a Arc<str>;
    type IntoIter = PostingIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Borrow one page of disjoint filter postings at a time. A range cursor
/// is dropped before an ID iterator opens, so grouping needs one iterator
/// reservation regardless of the number of selected values.
const POSTINGS_PER_PAGE: usize = 128;

#[derive(Clone)]
#[allow(clippy::large_enum_variant)] // Keep the admitted page on the stack.
pub(crate) enum GroupPostings<'a> {
    Single(Option<&'a Posting>),
    Page(PostingPage<'a>),
}

#[derive(Clone)]
pub(crate) struct PostingPage<'a> {
    page: std::array::IntoIter<Option<&'a Posting>, POSTINGS_PER_PAGE>,
    // Resume strictly after a checked dictionary key, up to the last match.
    tail: Option<(&'a FieldIndex, &'a Scalar, &'a Scalar)>,
}

impl<'a> PostingPage<'a> {
    #[inline(never)]
    fn refill(&mut self) -> Option<&'a Posting> {
        let (field, after, last) = self.tail.take()?;
        let mut page = [None; POSTINGS_PER_PAGE];
        let bounds = (Bound::Excluded(after), Bound::Included(last));
        let policy = posting::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        let (mut slots, mut comparisons) = (0, 0);
        for (i, (key, posting)) in field
            .entries
            .range::<_, Scalar>(bounds)
            .take(page.len())
            .enumerate()
        {
            page[i] = Some(posting);
            #[cfg(all(test, feature = "makoto-counts"))]
            {
                slots += 1;
            }
            if policy.full(i, page.len()) {
                #[cfg(all(test, feature = "makoto-counts"))]
                {
                    comparisons += 1;
                }
                if policy.resume(key.cmp(last)) {
                    self.tail = Some((field, key, last));
                }
            }
        }
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_refill(slots, comparisons, self.tail.is_some());
        self.page = page.into_iter();
        self.page.next().flatten()
    }
}

impl<'a> Iterator for GroupPostings<'a> {
    type Item = &'a Posting;
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Single(posting) => posting.take(),
            Self::Page(page) => page.page.next().unwrap_or_else(|| page.refill()),
        }
    }
}

/// Sharing lasts only for the current document. Correlated fields can grow
/// or shrink the same immutable ID root even when their scalar keys differ.
struct DocumentPostings<'a> {
    id: &'a Arc<str>,
    singleton: Option<Posting>,
    insertions: Vec<(IdSet, IdSet)>,
    removals: Vec<(IdSet, IdSet)>,
    // Inline sole owners that gained this document, and their shared sets.
    promotions: Vec<(Arc<str>, IdSet)>,
    limit: usize,
}

impl<'a> DocumentPostings<'a> {
    fn new(id: &'a Arc<str>, fields: usize) -> Self {
        Self {
            id,
            singleton: None,
            insertions: Vec::new(),
            removals: Vec::new(),
            promotions: Vec::new(),
            // A wide array may visit many values. Bound the old/new roots
            // kept beyond the immediate edit, independently of array length.
            limit: if fields > 1 { fields.min(16) } else { 0 },
        }
    }

    fn singleton(&mut self) -> Posting {
        self.singleton
            .get_or_insert_with(|| Posting::One(Arc::clone(self.id)))
            .clone()
    }

    fn change_set(&mut self, ids: &mut IdSet, insert: bool) {
        let changes = if insert {
            &mut self.insertions
        } else {
            &mut self.removals
        };
        if let Some((_, next)) = changes.iter().find(|(old, _)| old.ptr_eq(ids)) {
            *ids = next.clone();
            return;
        }
        let old = (changes.len() < self.limit).then(|| ids.clone());
        if insert {
            ids.insert(Arc::clone(self.id));
        } else {
            ids.remove(self.id.as_ref());
        }
        if let Some(old) = old {
            changes.push((old, ids.clone()));
        }
    }

    /// Add or remove this document, keeping the posting canonical. Callers
    /// delete a posting whose sole owner is this document instead.
    fn change(&mut self, posting: &mut Posting, insert: bool) {
        match posting {
            Posting::Many(ids) => {
                self.change_set(ids, insert);
                if ids.len() == 1 {
                    *posting = Posting::from_set(ids);
                }
            }
            Posting::One(owner) if insert && owner.as_ref() != self.id.as_ref() => {
                if let Some((_, next)) = self
                    .promotions
                    .iter()
                    .find(|(old, _)| Arc::ptr_eq(old, owner))
                {
                    *posting = Posting::Many(next.clone());
                    return;
                }
                let mut ids = IdSet::unit(Arc::clone(owner));
                ids.insert(Arc::clone(self.id));
                if self.promotions.len() < self.limit {
                    self.promotions.push((Arc::clone(owner), ids.clone()));
                }
                *posting = Posting::Many(ids);
            }
            Posting::One(_) => {}
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct FieldIndex {
    pub kind: ScalarType,
    pub(crate) share_strings: bool,
    /// Upper bound for every posting length. Removing IDs may leave it high.
    pub(crate) max_posting_len: usize,
    /// Number of unordered document pairs with the same scalar value.
    pub(crate) equal_pairs: u128,
    pub entries: OrdMap<Scalar, Posting>,
    pub present: IdSet,
}

mod bounds;
pub(crate) mod posting;
#[cfg(feature = "makoto-predicate")]
mod predicate;
pub(crate) mod sparse;
pub(crate) use bounds::pairs as posting_pairs;

impl FieldIndex {
    /// For a full scalar partition with D values and N rows, the other
    /// D-1 groups hold at most (D-1) * max rows. If the peak is stale,
    /// the minimum possible pair count still certifies a balanced partition:
    /// moving a row from a larger group to a smaller one strictly reduces
    /// the number of equal pairs whenever their sizes differ by at least two.
    pub(crate) fn whole_count_bounds(&self, rows: usize) -> std::ops::RangeInclusive<usize> {
        bounds::whole(
            rows,
            self.entries.len(),
            self.max_posting_len,
            self.equal_pairs,
        )
    }

    fn scalar_postings(&self) -> bool {
        !matches!(self.kind, ScalarType::StringArray | ScalarType::NumberArray)
    }

    fn share_complete_posting(&mut self, ids: &IdSet) {
        if self.entries.len() != 1 {
            return;
        }
        let (_, posting) = self.entries.get_min().expect("single field posting");
        match posting {
            Posting::Many(posting) if posting.len() == ids.len() && !posting.ptr_eq(ids) => {}
            _ => return,
        }
        self.set_only_posting(ids);
    }

    // Every non-missing scalar posting is a subset of field presence, including
    // array fields. Equal cardinality proves equality without a document walk.
    // Check at most two entries, covering one value and the missing posting.
    fn share_sparse_presence(&mut self, present: usize) -> bool {
        if self.entries.len() <= 2 {
            for (key, posting) in &self.entries {
                if *key != Scalar::Missing && posting.len() == present {
                    match posting {
                        Posting::Many(ids) => self.present = ids.clone(),
                        // A one-document presence has no root to share; keep
                        // an existing equal set rather than allocating another.
                        Posting::One(owner) => {
                            if self.present.len() != 1 || !self.present.contains(owner) {
                                self.present = IdSet::unit(Arc::clone(owner));
                            }
                        }
                    }
                    return true;
                }
            }
        }
        false
    }

    fn set_only_posting(&mut self, ids: &IdSet) {
        debug_assert_eq!(self.entries.len(), 1);
        // All postings are subsets of the collection IDs. Move the sole
        // scalar out of this private root, including an oversized string.
        let (key, _) = std::mem::take(&mut self.entries)
            .into_iter()
            .next()
            .expect("single field posting");
        self.entries = OrdMap::unit(key, Posting::from_set(ids));
        self.max_posting_len = ids.len();
        if self.scalar_postings() {
            self.equal_pairs = posting_pairs(ids.len());
        }
    }

    fn insert(&mut self, key: Scalar, row: &mut DocumentPostings<'_>) {
        let scalar = self.scalar_postings();
        let posting = if !self.share_strings {
            match self.entries.entry(key) {
                imbl::ordmap::Entry::Occupied(entry) => entry.into_mut(),
                imbl::ordmap::Entry::Vacant(entry) => {
                    entry.insert(row.singleton());
                    return;
                }
            }
        } else if let Some(posting) = self.entries.get_mut(&key) {
            posting
        } else {
            // Preserve the stored field key when other indexes share its string.
            let key = match key {
                Scalar::String(IndexString::Owned(text)) => {
                    Scalar::String(IndexString::Shared(text.into()))
                }
                key => key,
            };
            self.entries.insert(key, row.singleton());
            return;
        };
        let before = posting.len();
        row.change(posting, true);
        let after = posting.len();
        self.max_posting_len = self.max_posting_len.max(after);
        if scalar && after > before {
            self.equal_pairs += before as u128;
        }
    }
}

struct BuildingField {
    complete_presence: bool,
    uniform_posting: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Structured {
    pub(crate) joint: Option<crate::joint_counts::Table>,
    pub fields: BTreeMap<String, FieldIndex>,
    pub ids: IdSet,
    pub(crate) unique: BTreeMap<String, UniqueIndex>,
}

#[derive(Debug, Clone)]
pub(crate) struct UniqueIndex {
    pub(crate) fields: Vec<IndexField>,
    // A one-field generation uses its already selected scalar posting tree
    // for both uniqueness and ordered seek.
    pub(crate) entries: Option<TupleMap>,
    // Only keys longer than a native page key live here. A mixed index can
    // walk the published directory and merge these exceptions in tuple order.
    pub(crate) overflow: TupleMap,
}

pub(crate) fn record_value<'a>(record: Record<'a>, path: &str) -> Option<&'a Value> {
    match record {
        Record::Live(document) => document.body.pointer(path),
        Record::Archived(document) => document.indexed_fields.get(path),
    }
}
pub(crate) fn unique_tuple(
    fields: &[IndexField],
    record: Record<'_>,
) -> Result<Option<Vec<Scalar>>> {
    let key = fields
        .iter()
        .map(|field| scalar(record_value(record, &field.path), Some(field.kind)))
        .collect::<Result<Vec<_>>>()?;
    Ok((!key.contains(&Scalar::Missing)).then_some(key))
}

impl UniqueIndex {
    fn same_fields(&self, old: Record<'_>, new: Record<'_>) -> bool {
        self.fields
            .iter()
            .all(|field| record_value(old, &field.path) == record_value(new, &field.path))
    }

    fn key(&self, record: Record<'_>) -> Result<Option<Vec<Scalar>>> {
        unique_tuple(&self.fields, record)
    }
    fn owned_entries(&mut self, key: &[Scalar]) -> &mut TupleMap {
        if self.fields.len() > 1 && crate::ordered_tuple::encode(key).is_none() {
            &mut self.overflow
        } else {
            self.entries.as_mut().expect("private unique tuple tree")
        }
    }

    fn share_components(&self, key: &mut [Scalar], fields: &BTreeMap<String, FieldIndex>) {
        for (part, field) in key.iter_mut().zip(&self.fields) {
            if let Scalar::String(_) = part
                && let Some((stored @ Scalar::String(IndexString::Shared(_)), _)) =
                    fields[&field.path].entries.get_key_value(part)
            {
                *part = stored.clone();
            }
        }
    }

    fn insert_tuple(
        &mut self,
        name: &str,
        owner: impl FnOnce() -> Arc<str>,
        record: Record<'_>,
        fields: &BTreeMap<String, FieldIndex>,
    ) -> Result<()> {
        if let Some(mut key) = self.key(record)? {
            if self.fields.len() > 1 {
                self.share_components(&mut key, fields);
            }
            if self.owned_entries(&key).insert(key, owner()).is_some() {
                return Err(unique_conflict(name));
            }
        }
        Ok(())
    }

    /// The earlier unique pass sees the predecessor's field roots. Bind newly
    /// introduced strings to the candidate's final postings before publication.
    fn bind_new_components(
        &mut self,
        id: &str,
        record: Record<'_>,
        fields: &BTreeMap<String, FieldIndex>,
    ) -> Result<()> {
        if self.fields.len() < 2 {
            return Ok(());
        }
        let Some(mut key) = self.key(record)? else {
            return Ok(());
        };
        self.share_components(&mut key, fields);
        let entries = self.owned_entries(&key);
        let (previous, owner) = entries.get_key_value(&key).ok_or_else(old_owner_mismatch)?;
        if owner.as_ref() != id {
            return Err(old_owner_mismatch());
        }
        let needs_binding =
            previous
                .iter()
                .zip(&key)
                .any(|(prior, selected)| match (prior, selected) {
                    (
                        Scalar::String(IndexString::Shared(a)),
                        Scalar::String(IndexString::Shared(b)),
                    ) => !std::sync::Arc::ptr_eq(a, b),
                    (
                        Scalar::String(IndexString::Owned(_)),
                        Scalar::String(IndexString::Shared(_)),
                    ) => true,
                    _ => false,
                });
        if needs_binding {
            let owner = entries.remove(&key).expect("validated unique owner");
            entries.insert(key, owner);
        }
        Ok(())
    }
}

/// The deterministic rejection shared by resident and durable uniqueness owners.
pub fn unique_conflict(name: &str) -> Error {
    Error::new(
        ErrorCode::Conflict,
        format!("unique index {name} conflicts"),
    )
}

// New constraints, field postings and the collection share one immutable ID.
// A replacement can reuse its predecessor's allocation across both generations.
fn logical_owner(ids: &mut IdSet, id: &str, insert: bool) -> Arc<str> {
    if let Some(owner) = ids.get(id) {
        return Arc::clone(owner);
    }
    let owner: Arc<str> = id.into();
    if insert {
        ids.insert(Arc::clone(&owner));
    }
    owner
}

fn old_owner_mismatch() -> Error {
    Error::new(
        ErrorCode::Corruption,
        "old unique mapping differs from delta",
    )
}

impl Structured {
    /// Only an unrestricted count or a count grouped by this same field
    /// can use the posting lengths directly.
    pub(crate) fn count_range(
        &self,
        node: &Node<'_>,
        groups: &[String],
    ) -> Result<Option<ScalarRange<'_>>> {
        let Node::Leaf {
            path,
            test: Test::Range { lower, upper },
        } = node
        else {
            return Ok(None);
        };
        if !groups.is_empty() && !matches!(groups, [group] if group == path) {
            return Ok(None);
        }
        let Some(field) = self.fields.get(*path) else {
            return Ok(None);
        };
        // A seek projection can retain postings after releasing its ID root.
        if self.ids.is_empty()
            || matches!(
                field.kind,
                ScalarType::StringArray | ScalarType::NumberArray
            )
        {
            return Ok(None);
        }
        ScalarRange::new(field, *lower, *upper).map(Some)
    }

    /// Certify the selected scalar postings before borrowing any documents.
    /// Retain the first page and the dictionary keys needed to resume it.
    pub(crate) fn sparse_run_postings<'a, W: crate::QueryWorkspace>(
        &'a self,
        filter: &Node<'_>,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> Result<Option<(usize, GroupPostings<'a>)>> {
        let Some(range) = self.count_range(filter, &[])? else {
            return Ok(None);
        };
        let repeated =
            posting::Policy::current().repeated(range.field.entries.len(), self.ids.len());
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_sparse(repeated);
        if !repeated {
            return Ok(None);
        }
        memory.scope(|memory| {
            if let Err(error) = memory.reserve(crate::workspace::imbl_iterator_bytes()?) {
                cancellation.check()?;
                return if error.code == kasumi_types::ErrorCode::ResourceExhausted {
                    Ok((None, 0))
                } else {
                    Err(error)
                };
            }
            let Some((lower, upper)) = range.bounds.as_ref() else {
                return Ok((None, 0));
            };
            // Seek only the lower endpoint first. The next distinct key proves
            // whether a short interval is complete, including fractional keys.
            // For larger intervals, resume a bounded walk after this prefix.
            let prefix = {
                let mut entries = range
                    .field
                    .entries
                    .range::<_, Scalar>((lower.as_ref(), Bound::Unbounded))
                    .take_while(|(key, _)| (Bound::Unbounded, upper.as_ref()).contains(key))
                    .fuse();
                std::array::from_fn::<_, 4, _>(|_| entries.next())
            };
            let policy = sparse::Policy::current();
            let cutoff = policy.cutoff(self.ids.len());
            if prefix[1].is_none() {
                let Some((_, posting)) = prefix[0] else {
                    return Ok((None, 0));
                };
                cancellation.check()?;
                let rows = posting.len();
                check_size(rows, cap)?;
                let accepted = policy.single(rows, cutoff);
                #[cfg(all(test, feature = "makoto-counts"))]
                sparse::observe(rows, 1, accepted);
                let single = accepted.then_some((rows, GroupPostings::Single(Some(posting))));
                return Ok((single, 0));
            }
            let mut page = [None; POSTINGS_PER_PAGE];
            let mut rows = 0;
            let mut values = 0;
            let mut sparse = |posting: &Posting| -> Result<bool> {
                cancellation.check()?;
                rows += posting.len();
                check_size(rows, cap)?;
                values += 1;
                let below = policy.below(rows, cutoff);
                #[cfg(all(test, feature = "makoto-counts"))]
                if !below {
                    sparse::observe(rows, values, false);
                }
                Ok(below)
            };
            let tail = prefix.last().copied().flatten().map(|(last, _)| {
                range
                    .field
                    .entries
                    .range::<_, Scalar>((Bound::Excluded(last), upper.as_ref()))
            });
            let mut entries = prefix
                .into_iter()
                .flatten()
                .chain(tail.into_iter().flatten());
            let mut after = None;
            for (slot, (key, posting)) in page.iter_mut().zip(&mut entries) {
                if !sparse(posting)? {
                    return Ok((None, 0));
                }
                *slot = Some(posting);
                after = Some(key);
            }
            let mut last = None;
            for (key, posting) in entries {
                if !sparse(posting)? {
                    return Ok((None, 0));
                }
                last = Some(key);
            }
            let accepted = policy.multiple(values, rows);
            #[cfg(all(test, feature = "makoto-counts"))]
            sparse::observe(rows, values, accepted);
            if !accepted {
                return Ok((None, 0));
            }
            Ok((
                Some((
                    rows,
                    GroupPostings::Page(PostingPage {
                        page: page.into_iter(),
                        tail: after
                            .zip(last)
                            .map(|(after, last)| (range.field, after, last)),
                    }),
                )),
                0,
            ))
        })
    }

    /// When the normal resident AND plan would probe a larger posting from
    /// a scalar range, probe it directly from the range's disjoint postings.
    /// Only the surviving range owners need to enter the candidate set.
    fn intersect_range_posting(
        &self,
        first: &Node<'_>,
        second: &Node<'_>,
        cap: usize,
        cancellation: &QueryCancellation,
    ) -> Result<Option<IdSet>> {
        let (
            Node::Leaf {
                test: Test::Range { .. },
                ..
            },
            Node::Leaf { path, test },
        ) = (first, second)
        else {
            return Ok(None);
        };
        if !matches!(test, Test::Eq(_) | Test::Contains(_) | Test::Exists(false)) {
            return Ok(None);
        }
        let Some(field) = self.fields.get(*path) else {
            return Ok(None);
        };
        let Some(range) = self.count_range(first, &[])? else {
            return Ok(None);
        };
        // Charge every match of the first conjunct before consulting the
        // second, including when the intersection will be empty.
        let (matches, _) = range.cardinality(cap, cancellation)?;
        let mut result = IdSet::new();
        let policy = posting::Policy::current();
        if policy.nonempty(matches) {
            let key = match test {
                Test::Eq(value) | Test::Contains(value) => scalar(Some(value), Some(field.kind))?,
                Test::Exists(false) => Scalar::Missing,
                _ => unreachable!("checked single-posting predicate"),
            };
            if let Some(other) = field.entries.get(&key) {
                // At a tie or when smaller, the other posting supplies its
                // own Arc owners. A sorted merge can also beat repeated probes.
                if policy.smaller(other.len(), matches) {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_probe(posting::Probe::SmallerOrEqual);
                    return Ok(None);
                }
                if crate::group_counts::intersect(matches, other.len()).0
                    == crate::group_counts::Intersect::Merge
                {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_probe(posting::Probe::Merge);
                    return Ok(None);
                }
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_probe(posting::Probe::Scan);
                for (_, posting) in range.entries() {
                    for id in posting {
                        cancellation.check()?;
                        if other.contains(id) {
                            result.insert(id.clone());
                        }
                    }
                }
            } else {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_probe(posting::Probe::Absent);
            }
        } else {
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_probe(posting::Probe::Empty);
        }
        Ok(Some(result))
    }

    /// Recover the filter's value order when repeated values can save record
    /// reads during grouping. The caller has already applied this single leaf
    /// to the complete resident universe and checked the candidate budget.
    pub(crate) fn group_postings<'a, W: crate::QueryWorkspace>(
        &'a self,
        node: &Node<'_>,
        matches: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> Result<Option<GroupPostings<'a>>> {
        let Node::Leaf { path, test } = node else {
            return Ok(None);
        };
        let Some(field) = self.fields.get(*path) else {
            return Ok(None);
        };
        let policy = posting::Policy::current();
        let universe = self.ids.len();
        let eligible = policy.bounded(matches, universe)
            && policy.repeated(field.entries.len(), universe)
            && policy.scalar(field.kind);
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_group(eligible);
        if !eligible {
            return Ok(None);
        }
        let mut postings = [None; POSTINGS_PER_PAGE];
        let mut tail = None;
        match test {
            Test::Eq(value) => {
                let key = scalar(Some(value), Some(field.kind))?;
                return Ok(field
                    .entries
                    .get(&key)
                    .filter(|p| {
                        let rows = p.len();
                        let equal = policy.equal(rows, matches);
                        #[cfg(all(test, feature = "makoto-counts"))]
                        posting::observe_coverage(posting::Coverage::Equal(rows, equal));
                        equal
                    })
                    .map(|posting| GroupPostings::Single(Some(posting))));
            }
            Test::Range { lower, upper } => {
                let range = index_range(*lower, *upper, Some(field.kind))?;
                if empty_range(&range) {
                    return Ok(None);
                }
                let covered = memory.scope(|memory| -> Result<_> {
                    memory.reserve(crate::workspace::imbl_iterator_bytes()?)?;
                    let mut rows = 0;
                    let mut count = 0;
                    let mut after_page = None;
                    let mut last = None;
                    for (key, posting) in field.entries.range(range) {
                        cancellation.check()?;
                        if matches!(key, Scalar::Missing | Scalar::Null) {
                            continue;
                        }
                        count += 1;
                        // A singleton contributes no following ID to probe.
                        if policy.too_many(count, matches) {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            posting::observe_coverage(posting::Coverage::Cutoff(count));
                            return Ok((false, 0));
                        }
                        if let Some(slot) = postings.get_mut(count - 1) {
                            *slot = Some(posting);
                            after_page = Some(key);
                        } else {
                            last = Some(key);
                        }
                        rows += posting.len();
                    }
                    tail = after_page.zip(last).map(|(after, end)| (field, after, end));
                    let covered = policy.covered(rows, matches);
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_coverage(posting::Coverage::Final(count, rows, covered));
                    Ok((covered, 0))
                })?;
                if !covered {
                    return Ok(None);
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(GroupPostings::Page(PostingPage {
            page: postings.into_iter(),
            tail,
        })))
    }

    pub fn update<D: DocumentChanges + ?Sized>(&self, changes: &D) -> ReadResult<Self, D::Failure> {
        let mut next = self.clone();
        next.unique = self.unique_delta(changes, |id, is_new| {
            logical_owner(&mut next.ids, id, is_new)
        })?;
        let mut changed_rows = 0;
        changes.visit_changes(|delta| {
            let previous = delta.old;
            let current = delta.new;
            let id = delta.id;
            if previous.is_none() && current.is_none() {
                return Ok(());
            }
            let owner = if current.is_none() {
                next.ids.remove(id).unwrap_or_else(|| Arc::from(id))
            } else {
                logical_owner(&mut next.ids, id, previous.is_none())
            };
            let mut changed_shared_text = false;
            changed_rows += 1;
            let (row_pos, col_pos) = next
                .joint
                .as_ref()
                .map_or((usize::MAX, usize::MAX), crate::joint_counts::positions);
            let mut axes = [(None, None); 2];
            let mut changed_joint = previous.is_none() || current.is_none();
            let mut postings = DocumentPostings::new(&owner, next.fields.len());
            for (position, (path, index)) in next.fields.iter_mut().enumerate() {
                let old_value = previous.and_then(|record| record_value(record, path));
                let new_value = current.and_then(|record| record_value(record, path));
                if position == row_pos {
                    axes[0] = (old_value, new_value);
                }
                if position == col_pos {
                    axes[1] = (old_value, new_value);
                }
                if previous.is_some() && current.is_some() && old_value == new_value {
                    continue;
                }
                changed_joint |= position == row_pos || position == col_pos;
                match (old_value.is_some(), new_value.is_some()) {
                    (false, true) => {
                        postings.change_set(&mut index.present, true);
                    }
                    (true, false) => {
                        postings.change_set(&mut index.present, false);
                    }
                    _ => {}
                }
                if previous.is_some() {
                    let scalar = index.scalar_postings();
                    for key in indexed_values(old_value, index.kind)? {
                        if let imbl::ordmap::Entry::Occupied(mut entry) = index.entries.entry(key) {
                            if entry.get().len() == 1 && entry.get().contains(id) {
                                postings.singleton.get_or_insert(entry.remove());
                            } else {
                                let before = entry.get().len();
                                postings.change(entry.get_mut(), false);
                                let after = entry.get().len();
                                if scalar && after < before {
                                    index.equal_pairs -= after as u128;
                                }
                            }
                        }
                    }
                }
                if current.is_some() {
                    for key in indexed_values(new_value, index.kind)? {
                        changed_shared_text |=
                            index.share_strings && matches!(key, Scalar::String(_));
                        index.insert(key, &mut postings);
                    }
                }
            }
            if changed_joint && next.joint.is_some() {
                crate::joint_counts::update(
                    &mut next.joint,
                    previous.map(|_| (axes[0].0, axes[1].0)),
                    current.map(|_| (axes[0].1, axes[1].1)),
                )?;
            }
            if changed_shared_text && let Some(record) = current {
                for index in next.unique.values_mut() {
                    index.bind_new_components(id, record, &next.fields)?;
                }
            }
            Ok(())
        })?;
        // Presence is a subset of this collection's IDs. A sparse field
        // can become complete when its last missing document is deleted.
        for (field, previous) in next.fields.values_mut().zip(self.fields.values()) {
            let postings_changed = !field.entries.ptr_eq(&previous.entries);
            if field.present.len() == next.ids.len() {
                field.present = next.ids.clone();
            } else if postings_changed || !field.present.ptr_eq(&previous.present) {
                field.share_sparse_presence(field.present.len());
            }
            if postings_changed {
                field.share_complete_posting(&next.ids);
            }
        }
        crate::joint_counts::bind(&mut next.joint, &next.fields);
        if next.joint.is_none()
            && crate::joint_counts::should_build(self.ids.len(), next.ids.len(), changed_rows)
        {
            next.joint = crate::joint_counts::build(&next);
        }
        Ok(next)
    }
    fn unique_delta<D: DocumentChanges + ?Sized>(
        &self,
        changes: &D,
        mut document_owner: impl FnMut(&str, bool) -> Arc<str>,
    ) -> ReadResult<BTreeMap<String, UniqueIndex>, D::Failure> {
        let mut unique = self.unique.clone();
        if unique.is_empty() {
            // No constraint consumes these bodies. Schema/ID/field updates
            // retain their checked passes; avoid two otherwise empty replays.
            return Ok(unique);
        }
        // One-field constraints borrow the field tree's COW root. Only
        // changed paths enter this validation pass, and no duplicate
        // dictionary survives in the resulting generation.
        let mut singles: BTreeMap<_, _> = unique
            .iter()
            .filter(|(_, index)| index.entries.is_none())
            .map(|(name, index)| {
                (
                    name.clone(),
                    self.fields[&index.fields[0].path].entries.clone(),
                )
            })
            .collect();
        // Remove every old mapping across the batch before inserting any new one.
        changes.visit_changes(|delta| {
            if let Some(old) = delta.old {
                for (name, index) in &mut unique {
                    if let Some(mut key) = index.key(old)? {
                        // Always verify the old owner, including a payload-only edit.
                        let unchanged = delta.new.is_some_and(|new| index.same_fields(old, new));
                        if index.entries.is_some() {
                            let entries = index.owned_entries(&key);
                            if entries
                                .get(&key)
                                .is_none_or(|owner| owner.as_ref() != delta.id)
                            {
                                return Err(old_owner_mismatch());
                            }
                            if !unchanged {
                                entries.remove(&key);
                            }
                        } else {
                            let scalar = key.pop().expect("one-field unique key");
                            let entries = singles.get_mut(name).expect("shared unique posting");
                            let ids = entries.get(&scalar).ok_or_else(old_owner_mismatch)?;
                            if ids.len() != 1 || !ids.contains(delta.id) {
                                return Err(old_owner_mismatch());
                            }
                            if !unchanged {
                                entries.remove(&scalar);
                            }
                        }
                    }
                }
            }
            Ok(())
        })?;
        changes.visit_changes(|delta| {
            if let Some(new) = delta.new {
                let owner = LazyCell::new(|| document_owner(delta.id, delta.old.is_none()));
                for (name, index) in &mut unique {
                    if delta.old.is_some_and(|old| index.same_fields(old, new)) {
                        continue;
                    }
                    if index.entries.is_some() {
                        index.insert_tuple(name, || Arc::clone(&owner), new, &self.fields)?;
                    } else if let Some(mut key) = index.key(new)? {
                        let entries = singles.get_mut(name).expect("shared unique posting");
                        let scalar = key.pop().expect("one-field unique key");
                        if entries.contains_key(&scalar) {
                            return Err(unique_conflict(name));
                        }
                        // Only occupied/vacant is consulted after all removals.
                        entries.insert(scalar, Posting::Many(IdSet::new()));
                    }
                }
            }
            Ok(())
        })?;
        Ok(unique)
    }
    pub fn validate_unique_changes<D: DocumentChanges + ?Sized>(
        &self,
        changes: &D,
    ) -> ReadResult<(), D::Failure> {
        self.unique_delta(changes, |id, _| {
            self.ids.get(id).cloned().unwrap_or_else(|| Arc::from(id))
        })
        .map(|_| ())
    }

    fn empty_unique(definition: &CollectionDefinition) -> BTreeMap<String, UniqueIndex> {
        definition
            .indexes
            .iter()
            .filter(|index| index.unique)
            .map(|index| {
                (
                    index.name.clone(),
                    UniqueIndex {
                        fields: index.fields.clone(),
                        overflow: OrdMap::new(),
                        entries: (index.fields.len() != 1).then(OrdMap::new),
                    },
                )
            })
            .collect()
    }
    pub(crate) fn empty(definition: &CollectionDefinition) -> Self {
        let mut fields = BTreeMap::new();
        for index in &definition.indexes {
            for field in &index.fields {
                let entry = fields
                    .entry(field.path.clone())
                    .or_insert_with(|| FieldIndex {
                        kind: field.kind,
                        share_strings: false,
                        max_posting_len: 1,
                        equal_pairs: 0,
                        entries: OrdMap::new(),
                        present: IdSet::new(),
                    });
                entry.share_strings |=
                    index.unique && index.fields.len() > 1 && field.kind == ScalarType::String;
            }
        }
        Self {
            ids: IdSet::new(),
            unique: Self::empty_unique(definition),
            joint: None,
            fields,
        }
    }

    pub fn build<R: CollectionRecords + ?Sized>(
        &mut self,
        source: &R,
        validator: &jsonschema::Validator,
        #[cfg(feature = "learned-scan")] learned: &mut crate::learned::Learner,
    ) -> ReadResult<(), R::Failure> {
        let definition = source.definition();
        let mut index_failure = None;
        // A one-field unique validator reads posting counts during insertion.
        // Other fields can defer their first posting until a second value or
        // an empty array appears. Field order stays fixed throughout the build.
        let mut building = {
            let singles: BTreeSet<_> = self
                .unique
                .values()
                .filter(|index| index.entries.is_none())
                .map(|index| &index.fields[0].path)
                .collect();
            self.fields
                .keys()
                .map(|path| BuildingField {
                    complete_presence: true,
                    uniform_posting: !singles.contains(path),
                })
                .collect::<Vec<_>>()
        };
        source.visit_records(|id, record| {
            #[cfg(feature = "learned-scan")]
            learned.observe(id, record);
            if let Record::Live(document) = record {
                crate::validation::validate_document_with_validator(
                    definition,
                    &document.body,
                    validator,
                )?;
            }
            // A later schema or source failure has always taken precedence
            // over a conflict in these unpublished roots. Keep checking rows
            // under their original loan even after the first index failure.
            if index_failure.is_none() {
                index_failure = self.insert_record(id, record, &mut building).err();
            }
            Ok(())
        })?;
        if let Some(error) = index_failure {
            return Err(error.into());
        }
        for (field, state) in self.fields.values_mut().zip(building) {
            if state.complete_presence {
                field.present = self.ids.clone();
            }
            if state.uniform_posting && !field.entries.is_empty() {
                field.set_only_posting(&self.ids);
            } else {
                field.share_complete_posting(&self.ids);
            }
        }
        self.joint = crate::joint_counts::build(self);
        Ok(())
    }

    fn insert_record(
        &mut self,
        id: &str,
        record: Record<'_>,
        building: &mut [BuildingField],
    ) -> Result<()> {
        let owner: Arc<str> = id.into();
        let mut postings = DocumentPostings::new(&owner, self.fields.len());
        for ((path, index), state) in self.fields.iter_mut().zip(building) {
            let value = record_value(record, path);
            if state.complete_presence && value.is_none() {
                index.present = self.ids.clone();
                state.complete_presence = false;
            }
            let keys = indexed_values(value, index.kind)?;
            if state.uniform_posting {
                if let [key] = keys.as_slice()
                    && index.entries.contains_key(key)
                {
                    continue;
                }
                if keys.len() != 1 || !index.entries.is_empty() {
                    state.uniform_posting = false;
                    if !index.entries.is_empty() {
                        index.set_only_posting(&self.ids);
                    }
                }
            }
            for key in keys {
                index.insert(key, &mut postings);
            }
            if !state.complete_presence
                && value.is_some()
                && !index.share_sparse_presence(index.present.len() + 1)
            {
                postings.change_set(&mut index.present, true);
            }
        }
        self.ids.insert(Arc::clone(&owner));
        for (name, index) in &mut self.unique {
            if index.entries.is_some() {
                index.insert_tuple(name, || Arc::clone(&owner), record, &self.fields)?;
            } else if let Some(mut key) = index.key(record)? {
                let scalar = key.pop().expect("one-field unique key");
                if self.fields[&index.fields[0].path].entries[&scalar].len() != 1 {
                    return Err(unique_conflict(name));
                }
            }
        }
        Ok(())
    }

    pub fn field_kind(&self, path: &str, allow_scan: bool) -> Result<Option<ScalarType>> {
        validate_pointer(path)?;
        match self.fields.get(path) {
            Some(index) => Ok(Some(index.kind)),
            None if allow_scan => Ok(None),
            None => Err(Error::new(
                ErrorCode::IndexRequired,
                format!("declare an index for {path} or explicitly allow_scan"),
            )),
        }
    }
}

pub(crate) fn check_size(size: usize, limit: usize) -> Result<()> {
    if size > limit {
        Err(exhausted("query candidate budget exceeded"))
    } else {
        Ok(())
    }
}

const MAX_FILTER_DEPTH: usize = 16;
const MAX_FILTER_NODES: usize = 256;
/// Index entries a range estimate may visit before it is ranked as broad.
const RANGE_ESTIMATE_BUDGET: usize = 4096;

/// A filter normalized to one node per test. A field's bounds form a single
/// range, so `{"gte": a, "lt": b}` is one ordered index walk.
#[derive(Debug)]
pub(crate) enum Node<'a> {
    All,
    Leaf { path: &'a str, test: Test<'a> },
    And(Vec<Node<'a>>),
    Or(Vec<Node<'a>>),
    Not(Box<Node<'a>>),
}

impl<'a> Node<'a> {
    /// Equality on a conjunct fixes this field for every surviving document.
    pub(crate) fn fixed_value(&self, field: &str) -> Option<&'a Value> {
        match self {
            Self::Leaf {
                path,
                test: Test::Eq(value),
            } if *path == field => Some(value),
            Self::And(children) => children.iter().find_map(|child| child.fixed_value(field)),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) enum Test<'a> {
    Eq(&'a Value),
    In(&'a [Value]),
    Range {
        lower: Bound<&'a Value>,
        upper: Bound<&'a Value>,
    },
    Exists(bool),
    Contains(&'a Value),
}

/// Shape checks and normalization, independent of indexes and documents, so
/// empty collections and short-circuiting cannot accept malformed filters.
pub(crate) fn plan(filter: &Filter) -> Result<Node<'_>> {
    plan_filter(filter, 0, &mut 0)
}

fn count(nodes: &mut usize) -> Result<()> {
    *nodes += 1;
    if *nodes > MAX_FILTER_NODES {
        return Err(invalid("filter exceeds 256 conditions"));
    }
    Ok(())
}

fn plan_filter<'a>(filter: &'a Filter, depth: usize, nodes: &mut usize) -> Result<Node<'a>> {
    if depth > MAX_FILTER_DEPTH {
        return Err(invalid("filter exceeds 16 nesting levels"));
    }
    let mut children = Vec::new();
    for (path, condition) in &filter.fields {
        validate_pointer(path)?;
        plan_condition(path, condition, nodes, &mut children)?;
    }
    for nested in &filter.and {
        count(nodes)?;
        children.push(plan_filter(nested, depth + 1, nodes)?);
    }
    if !filter.or.is_empty() {
        count(nodes)?;
        let alternatives = filter
            .or
            .iter()
            .map(|alternative| plan_filter(alternative, depth + 1, nodes))
            .collect::<Result<_>>()?;
        children.push(Node::Or(alternatives));
    }
    if let Some(negated) = &filter.not {
        count(nodes)?;
        children.push(Node::Not(Box::new(plan_filter(negated, depth + 1, nodes)?)));
    }
    Ok(match children.len() {
        0 => Node::All,
        1 => children.pop().expect("one child"),
        _ => Node::And(children),
    })
}

fn plan_condition<'a>(
    path: &'a str,
    condition: &'a Condition,
    nodes: &mut usize,
    out: &mut Vec<Node<'a>>,
) -> Result<()> {
    if condition.is_empty() {
        return Err(invalid(format!("{path}: empty field condition")));
    }
    if condition.gt.is_some() && condition.gte.is_some() {
        return Err(invalid(format!("{path}: use either gt or gte")));
    }
    if condition.lt.is_some() && condition.lte.is_some() {
        return Err(invalid(format!("{path}: use either lt or lte")));
    }
    let leaf = |test| Node::Leaf { path, test };
    let mut push = |node| -> Result<()> {
        count(nodes)?;
        out.push(node);
        Ok(())
    };
    if let Some(value) = &condition.eq {
        push(leaf(Test::Eq(value)))?;
    }
    if let Some(value) = &condition.ne {
        push(Node::Not(Box::new(leaf(Test::Eq(value)))))?;
    }
    let lower = match (&condition.gt, &condition.gte) {
        (Some(value), _) => Bound::Excluded(value),
        (_, Some(value)) => Bound::Included(value),
        _ => Bound::Unbounded,
    };
    let upper = match (&condition.lt, &condition.lte) {
        (Some(value), _) => Bound::Excluded(value),
        (_, Some(value)) => Bound::Included(value),
        _ => Bound::Unbounded,
    };
    if !matches!((lower, upper), (Bound::Unbounded, Bound::Unbounded)) {
        push(leaf(Test::Range { lower, upper }))?;
    }
    for (values, negated) in [(&condition.r#in, false), (&condition.nin, true)] {
        if let Some(values) = values {
            if values.len() > MAX_FILTER_IN_VALUES {
                return Err(invalid("in/nin are limited to 256 values"));
            }
            let node = leaf(Test::In(values));
            push(if negated {
                Node::Not(Box::new(node))
            } else {
                node
            })?;
        }
    }
    if let Some(exists) = condition.exists {
        push(leaf(Test::Exists(exists)))?;
    }
    if let Some(value) = &condition.contains {
        push(leaf(Test::Contains(value)))?;
    }
    Ok(())
}

fn bound_value<'a>(bound: &Bound<&'a Value>) -> Option<&'a Value> {
    match bound {
        Bound::Included(value) | Bound::Excluded(value) => Some(value),
        Bound::Unbounded => None,
    }
}

fn scalar_bound(bound: Bound<&Value>, kind: Option<ScalarType>) -> Result<Bound<Scalar>> {
    Ok(match bound {
        Bound::Included(value) => Bound::Included(scalar(Some(value), kind)?),
        Bound::Excluded(value) => Bound::Excluded(scalar(Some(value), kind)?),
        Bound::Unbounded => Bound::Unbounded,
    })
}

/// Index range for a validated test. Absent and null entries sort first and
/// never satisfy a range, so an open lower bound starts after them.
fn index_range(
    lower: Bound<&Value>,
    upper: Bound<&Value>,
    kind: Option<ScalarType>,
) -> Result<(Bound<Scalar>, Bound<Scalar>)> {
    let lower = match scalar_bound(lower, kind)? {
        Bound::Unbounded => Bound::Excluded(Scalar::Null),
        bound => bound,
    };
    Ok((lower, scalar_bound(upper, kind)?))
}

fn empty_range(range: &(Bound<Scalar>, Bound<Scalar>)) -> bool {
    use Bound::{Excluded, Included};
    match range {
        (Included(lower), Included(upper)) => lower > upper,
        (Included(lower) | Excluded(lower), Included(upper) | Excluded(upper)) => lower >= upper,
        _ => false,
    }
}

fn validate_test(path: &str, test: &Test<'_>, kind: Option<ScalarType>) -> Result<()> {
    let array = matches!(
        kind,
        Some(ScalarType::StringArray | ScalarType::NumberArray)
    );
    let array_error = || {
        invalid(format!(
            "{path} is an array field; use contains to match its elements"
        ))
    };
    match test {
        Test::Exists(_) => Ok(()),
        Test::Contains(value) => {
            if kind.is_some() && !array {
                return Err(invalid(format!("{path}: contains requires an array field")));
            }
            if value.is_null() {
                return Err(invalid("array membership requires a non-null scalar"));
            }
            scalar(Some(value), kind).map(drop)
        }
        Test::Eq(value) => {
            if array && !value.is_null() {
                return Err(array_error());
            }
            scalar(Some(value), kind).map(drop)
        }
        Test::In(values) => {
            if array {
                return Err(array_error());
            }
            values
                .iter()
                .try_for_each(|value| scalar(Some(value), kind).map(drop))
        }
        Test::Range { lower, upper } => {
            if array {
                return Err(array_error());
            }
            let mut first: Option<Scalar> = None;
            for value in [bound_value(lower), bound_value(upper)]
                .into_iter()
                .flatten()
            {
                let key = scalar(Some(value), kind)?;
                if key == Scalar::Null {
                    return Err(invalid("ordered comparison requires a non-null scalar"));
                }
                if let Some(first) = &first
                    && std::mem::discriminant(first) != std::mem::discriminant(&key)
                {
                    return Err(invalid(format!("{path}: range bounds must have one type")));
                }
                first = Some(key);
            }
            Ok(())
        }
    }
}

/// Unindexed values that cannot be compared never match a scanned leaf.
fn scanned_scalar(value: Option<&Value>, kind: Option<ScalarType>) -> Option<Scalar> {
    scalar(value, kind).ok()
}

/// Constants belong to the plan, so decimal parsing and string allocation
/// happen once per leaf rather than once per visited document.
#[derive(Debug)]
enum PreparedTest {
    Eq(Scalar),
    In(BTreeSet<Scalar>),
    Range {
        lower: Bound<Scalar>,
        upper: Bound<Scalar>,
    },
    Exists(bool),
    Contains(Scalar),
}
impl PreparedTest {
    fn new(test: &Test<'_>, kind: Option<ScalarType>) -> Result<Self> {
        #[cfg(test)]
        PREPARED_LEAVES.with(|count| count.set(count.get() + 1));
        Ok(match test {
            Test::Eq(value) => Self::Eq(scalar(Some(value), kind)?),
            Test::Contains(value) => Self::Contains(scalar(Some(value), kind)?),
            Test::In(values) => Self::In(
                values
                    .iter()
                    .map(|v| scalar(Some(v), kind))
                    .collect::<Result<_>>()?,
            ),
            Test::Range { lower, upper } => Self::Range {
                lower: scalar_bound(*lower, kind)?,
                upper: scalar_bound(*upper, kind)?,
            },
            Test::Exists(value) => Self::Exists(*value),
        })
    }
    fn evaluate(
        &self,
        actual: Option<&Value>,
        kind: Option<ScalarType>,
        cancellation: &QueryCancellation,
    ) -> Result<bool> {
        cancellation.check()?;
        if let Self::Exists(exists) = self {
            return Ok(actual.is_some() == *exists);
        }
        if let Self::Contains(expected) = self {
            let Some(Value::Array(elements)) = actual else {
                return Ok(false);
            };
            for element in elements {
                cancellation.check()?;
                if scanned_scalar(Some(element), kind).as_ref() == Some(expected) {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        if actual.is_none() {
            return Ok(false);
        }
        let Some(actual) = scanned_scalar(actual, kind) else {
            return Ok(false);
        };
        Ok(match self {
            Self::Eq(expected) => actual == *expected,
            Self::In(expected) => expected.contains(&actual),
            Self::Range { lower, upper } => {
                if matches!(actual, Scalar::Missing | Scalar::Null) {
                    return Ok(false);
                }
                for bound in [lower, upper] {
                    if let Bound::Included(key) | Bound::Excluded(key) = bound
                        && std::mem::discriminant(key) != std::mem::discriminant(&actual)
                    {
                        return Ok(false);
                    }
                }
                (lower.as_ref(), upper.as_ref()).contains(&actual)
            }
            Self::Exists(_) | Self::Contains(_) => unreachable!("handled above"),
        })
    }
}
#[cfg(test)]
thread_local! { static PREPARED_LEAVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[cfg(test)]
pub(crate) fn prepared_leaves_for_test() -> usize {
    PREPARED_LEAVES.with(|count| count.get())
}

/// A subtree containing only scanned fields can borrow each body once even
/// when several OR/NOT leaves inspect it. Indexed conjuncts still narrow the
/// input before this plan runs, retaining the existing candidate budget.
enum Scan<'a> {
    All,
    Leaf(&'a str, PreparedTest),
    And(Vec<Self>),
    Or(Vec<Self>),
    Not(Box<Self>),
}
impl<'a> Scan<'a> {
    fn prepare(node: &Node<'a>, fields: &BTreeMap<String, FieldIndex>) -> Result<Option<Self>> {
        Ok(match node {
            Node::All => Some(Self::All),
            Node::Leaf { path, test } if !fields.contains_key(*path) => {
                Some(Self::Leaf(path, PreparedTest::new(test, None)?))
            }
            Node::Leaf { .. } => None,
            Node::Not(child) => {
                Self::prepare(child, fields)?.map(|child| Self::Not(Box::new(child)))
            }
            Node::And(children) | Node::Or(children) => {
                let mut prepared = Vec::with_capacity(children.len());
                for child in children {
                    let Some(child) = Self::prepare(child, fields)? else {
                        return Ok(None);
                    };
                    prepared.push(child);
                }
                Some(if matches!(node, Node::And(_)) {
                    Self::And(prepared)
                } else {
                    Self::Or(prepared)
                })
            }
        })
    }
    fn has_leaf(&self) -> bool {
        match self {
            Self::All => false,
            Self::Leaf(..) => true,
            Self::Not(child) => child.has_leaf(),
            Self::And(children) | Self::Or(children) => children.iter().any(Self::has_leaf),
        }
    }
    fn evaluate(&self, document: &Value, cancellation: &QueryCancellation) -> Result<bool> {
        cancellation.check()?;
        match self {
            Self::All => Ok(true),
            Self::Leaf(path, test) => test.evaluate(
                crate::allocation::pointer(document, path),
                None,
                cancellation,
            ),
            Self::Not(child) => Ok(!child.evaluate(document, cancellation)?),
            Self::And(children) => {
                for child in children {
                    if !child.evaluate(document, cancellation)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Self::Or(children) => {
                for child in children {
                    if child.evaluate(document, cancellation)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}

impl Structured {
    /// Extra owned constants and plan nodes retained by prepared scans. This
    /// is admitted before preparing them; decimal internals keep the existing
    /// explicit provisional allowance used by sorted query scalars.
    pub(crate) fn prepared_bytes(&self, node: &Node<'_>) -> Result<u64> {
        use crate::allocation::{add, object_entry_bytes, string_clone_bytes, vec_bytes};
        let value_bytes = |value: &Value, kind: Option<ScalarType>| -> Result<u64> {
            match value {
                Value::Number(_) => Ok(crate::scalar::PROVISIONAL_DECIMAL_KEY_BYTES),
                Value::String(_) if kind == Some(ScalarType::Decimal) => {
                    Ok(crate::scalar::PROVISIONAL_DECIMAL_KEY_BYTES)
                }
                Value::String(text) => string_clone_bytes(text),
                _ => Ok(0),
            }
        };
        match node {
            Node::All => Ok(0),
            Node::And(children) | Node::Or(children) => {
                let mut bytes = vec_bytes::<Scan<'_>>(children.len())?;
                for child in children {
                    bytes = add(bytes, self.prepared_bytes(child)?)?;
                }
                Ok(bytes)
            }
            Node::Not(child) => add(vec_bytes::<Scan<'_>>(1)?, self.prepared_bytes(child)?),
            Node::Leaf { path, test } => {
                let kind = self.fields.get(*path).map(|index| index.kind);
                if kind.is_some() && !matches!(test, Test::Range { .. }) {
                    return Ok(0);
                }
                let bytes = match test {
                    Test::Eq(value) | Test::Contains(value) => value_bytes(value, kind)?,
                    Test::In(values) => {
                        let mut bytes = 0;
                        for value in *values {
                            // One complete BTree node per value bounds unused
                            // slots as in the JSON object allocation policy.
                            bytes = add(
                                bytes,
                                add(object_entry_bytes()?, value_bytes(value, kind)?)?,
                            )?;
                        }
                        bytes
                    }
                    Test::Range { lower, upper } => {
                        let mut bytes = 0;
                        for value in [bound_value(lower), bound_value(upper)]
                            .into_iter()
                            .flatten()
                        {
                            bytes = add(bytes, value_bytes(value, kind)?)?;
                        }
                        bytes
                    }
                    Test::Exists(_) => 0,
                };
                add(bytes, crate::scalar::PROVISIONAL_DECIMAL_SCRATCH_BYTES)
            }
        }
    }

    /// Type-check every leaf against declared indexes before any evaluation.
    pub(crate) fn validate(&self, node: &Node<'_>, allow_scan: bool) -> Result<()> {
        match node {
            Node::All => Ok(()),
            Node::And(children) | Node::Or(children) => children
                .iter()
                .try_for_each(|child| self.validate(child, allow_scan)),
            Node::Not(child) => self.validate(child, allow_scan),
            Node::Leaf { path, test } => {
                validate_test(path, test, self.field_kind(path, allow_scan)?)
            }
        }
    }

    /// Upper bound on matching IDs, read from index cardinalities without
    /// touching documents. `None` means the node needs document scans or a
    /// complement over its input; such nodes are evaluated last.
    fn estimate(
        &self,
        node: &Node<'_>,
        universe: usize,
        budget: usize,
        resident_universe: bool,
    ) -> Result<Option<usize>> {
        Ok(match node {
            Node::All => Some(universe),
            // A complement depends on its input, except that of every document.
            Node::Not(child) => matches!(**child, Node::All).then_some(0),
            Node::And(children) => {
                let policy = card::Policy::current();
                let mut best = None;
                for child in children {
                    if let Some(estimate) =
                        self.estimate(child, universe, budget, resident_universe)?
                    {
                        best = Some(best.map_or(estimate, |prior| {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            card::observe(card::MIN);
                            policy.minimum(prior, estimate)
                        }));
                    }
                }
                best
            }
            Node::Or(children) => {
                let policy = card::Policy::current();
                let mut total = 0usize;
                for child in children {
                    match self.estimate(child, universe, budget, resident_universe)? {
                        Some(estimate) => {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            card::observe(card::SUM);
                            total = policy.sum(total, estimate);
                        }
                        None => return Ok(None),
                    }
                }
                // Even after reaching the universe a later child can be unknown or fail.
                #[cfg(all(test, feature = "makoto-counts"))]
                card::observe(card::CAP);
                Some(policy.cap(total, universe))
            }
            Node::Leaf { path, test } => {
                let Some(index) = self.fields.get(*path) else {
                    return Ok(None);
                };
                let kind = Some(index.kind);
                let ids = |value: &Value| -> Result<usize> {
                    Ok(index
                        .entries
                        .get(&scalar(Some(value), kind)?)
                        .map_or(0, Posting::len))
                };
                Some(match test {
                    Test::Eq(value) | Test::Contains(value) => ids(value)?,
                    Test::In(values) => {
                        let policy = card::Policy::current();
                        values.iter().try_fold(0usize, |total, value| {
                            ids(value).map(|count| {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                card::observe(card::LIST);
                                policy.list(total, count)
                            })
                        })?
                    }
                    Test::Exists(wanted) => {
                        let policy = card::Policy::current();
                        #[cfg(all(test, feature = "makoto-counts"))]
                        card::observe(card::ROUTE);
                        match policy.route(*wanted, resident_universe) {
                            0 => index.present.len(),
                            1 => {
                                let count =
                                    index.entries.get(&Scalar::Missing).map_or(0, Posting::len);
                                #[cfg(all(test, feature = "makoto-counts"))]
                                card::observe(card::MISSING);
                                policy.missing(count, universe)
                            }
                            _ => {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                card::observe(card::ABSENT);
                                policy.absent(universe, index.present.len())
                            }
                        }
                    }
                    Test::Range { lower, upper } => {
                        let range = index_range(*lower, *upper, kind)?;
                        if empty_range(&range) {
                            return Ok(Some(0));
                        }
                        let policy = sparse::estimate::Policy::current();
                        let limit = policy.limit(budget);
                        #[cfg(all(test, feature = "makoto-counts"))]
                        let mut reached = 1;
                        let mut total = 0usize;
                        for (visited, (_, ids)) in index.entries.range(range).enumerate() {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            {
                                reached = 7;
                            }
                            total = policy.add(total, ids.len());
                            if policy.stop(total, visited, limit) {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                sparse::estimate::observe(15);
                                return Ok(Some(policy.broad(universe, total)));
                            }
                        }
                        #[cfg(all(test, feature = "makoto-counts"))]
                        sparse::estimate::observe(reached);
                        total
                    }
                })
            }
        })
    }

    /// Conjuncts run from the most selective indexed test to scans and
    /// complements, each over the survivors of the previous ones.
    fn conjunct_order(
        &self,
        children: &[Node<'_>],
        universe: usize,
        resident_universe: bool,
    ) -> Result<Vec<usize>> {
        let policy = conjunct::Policy::current();
        let mut ranked = Vec::with_capacity(children.len());
        let mut budget = universe;
        // Exact posting sizes first, so range walks stop at the best of them.
        let range = |node: &Node<'_>| {
            matches!(
                node,
                Node::Leaf {
                    test: Test::Range { .. },
                    ..
                }
            )
        };
        for pass in [false, true] {
            for (position, child) in children.iter().enumerate() {
                #[cfg(all(test, feature = "makoto-counts"))]
                conjunct::observe(conjunct::PASS);
                if !policy.pass(range(child), pass) {
                    continue;
                }
                let estimate = self.estimate(child, universe, budget, resident_universe)?;
                if let Some(estimate) = estimate {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    conjunct::observe(conjunct::BUDGET);
                    budget = policy.budget(budget, estimate);
                }
                ranked.push((estimate.is_none(), estimate.unwrap_or(usize::MAX), position));
            }
        }
        ranked.sort_unstable_by(|&a, &b| {
            #[cfg(all(test, feature = "makoto-counts"))]
            conjunct::observe(conjunct::COMPARE);
            policy.compare(a, b)
        });
        Ok(ranked
            .into_iter()
            .map(|(_, _, position)| position)
            .collect())
    }

    /// Evaluate supported boolean filters from the same selected generation.
    /// Each conjunction streams its later postings through the surviving IDs.
    /// A source without the complete layout returns control to the normal planner.
    pub(crate) fn stored_posting<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
        &self,
        source: &S,
        node: &Node<'_>,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> ReadResult<Option<IdSet>, S::Failure> {
        self.stored_candidates(source, node, None, cap, cancellation, memory)
    }

    #[allow(clippy::too_many_arguments)]
    fn stored_candidates<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
        &self,
        source: &S,
        node: &Node<'_>,
        restrict: Option<&IdSet>,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> ReadResult<Option<IdSet>, S::Failure> {
        cancellation.check()?;
        memory.scope(|memory| {
            let baseline = memory.live_bytes();
            let result = match node {
                Node::And(children) if !children.is_empty() => {
                    let policy = stored::Policy::current();
                    let mut survivors = None;
                    let mut survivor_bytes = 0;
                    for i in
                        self.conjunct_order(children, restrict.unwrap_or(&self.ids).len(), false)?
                    {
                        let before = memory.live_bytes();
                        let input = survivors.as_ref().or(restrict);
                        let Some(next) = self.stored_candidates(
                            source,
                            &children[i],
                            input,
                            cap,
                            cancellation,
                            memory,
                        )?
                        else {
                            return Ok((None, 0));
                        };
                        let next_bytes = memory.live_bytes() - before;
                        survivors = Some(next);
                        memory.release(survivor_bytes)?;
                        survivor_bytes = next_bytes;
                        #[cfg(all(test, feature = "makoto-counts"))]
                        stored::observe(stored::STOP);
                        if survivors.as_ref().is_some_and(|ids| policy.stop(ids.len())) {
                            break;
                        }
                    }
                    survivors
                }
                Node::Or(children) if !children.is_empty() => {
                    let policy = stored::Policy::current();
                    let mut union = IdSet::new();
                    for child in children {
                        let before = memory.live_bytes();
                        let Some(posting) = self.stored_candidates(
                            source,
                            child,
                            restrict,
                            cap,
                            cancellation,
                            memory,
                        )?
                        else {
                            return Ok((None, 0));
                        };
                        let posting_bytes = memory.live_bytes() - before;
                        #[cfg(all(test, feature = "makoto-counts"))]
                        stored::observe(stored::ADOPT);
                        if policy.adopt(union.len()) {
                            union = posting;
                            continue;
                        }
                        for id in &posting {
                            cancellation.check()?;
                            if !union.contains(id) {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                stored::observe(stored::LIMIT);
                                if !policy.fits(union.len(), cap) {
                                    return Err(exhausted("query candidate budget exceeded").into());
                                }
                                reserve_posting_id(memory, id)?;
                                union.insert(id.clone());
                            }
                        }
                        drop(posting);
                        memory.release(posting_bytes)?;
                    }
                    Some(union)
                }
                Node::Leaf { .. } => {
                    self.stored_leaf(source, node, restrict, cap, cancellation, memory)?
                }
                _ => None,
            };
            let retained = if result.is_some() {
                memory.live_bytes() - baseline
            } else {
                0
            };
            Ok((result, retained))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn stored_leaf<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
        &self,
        source: &S,
        node: &Node<'_>,
        restrict: Option<&IdSet>,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> ReadResult<Option<IdSet>, S::Failure> {
        let Node::Leaf { path, test } = node else {
            return Ok(None);
        };
        let Some((field, (_, index))) = self
            .fields
            .iter()
            .enumerate()
            .find(|(_, (key, _))| key.as_str() == *path)
        else {
            return Ok(None);
        };
        let predicate = match test {
            Test::Exists(present) => crate::FieldPredicate::Exists(*present),
            Test::Eq(value) | Test::Contains(value) => crate::FieldPredicate::Equals {
                value,
                kind: index.kind,
            },
            Test::Range { lower, upper } => crate::FieldPredicate::Range {
                lower: *lower,
                upper: *upper,
                kind: index.kind,
            },
            Test::In(values) => crate::FieldPredicate::In {
                values,
                kind: index.kind,
            },
        };
        let policy = leaf::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        leaf::observe(leaf::MODE);
        let ordered_by_value = policy.by_value(predicate);
        let mut ids = IdSet::new();
        let mut visited = false;
        let available = source.visit_field_posting(field, predicate, cancellation, |id| {
            cancellation.check()?;
            visited = true;
            if restrict.is_some_and(|ids| !ids.contains(id)) {
                return Ok(());
            }
            #[cfg(all(test, feature = "makoto-counts"))]
            leaf::observe(leaf::LIMIT);
            if !policy.fits(ids.len(), cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            reserve_posting_id(memory, id)?;
            // Range and membership visit one ID-ordered posting per distinct scalar. A
            // non-array field can contribute an ID to only one such posting.
            let invalid_order = if ordered_by_value {
                ids.contains(id)
            } else {
                ids.get_max().is_some_and(|previous: &Arc<str>| {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    leaf::observe(leaf::ORDER);
                    !policy.before(previous, id)
                })
            };
            if invalid_order {
                return Err(Error::new(
                    ErrorCode::Corruption,
                    "unordered field postings",
                ));
            }
            ids.insert(self.ids.get(id).cloned().unwrap_or_else(|| Arc::from(id)));
            Ok(())
        })?;
        #[cfg(all(test, feature = "makoto-counts"))]
        leaf::observe(leaf::PARTIAL);
        if policy.incomplete(available, visited) {
            return Err(Error::new(ErrorCode::Corruption, "partial field postings").into());
        }
        Ok(available.then_some(ids))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn candidates<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
        &self,
        source: &S,
        node: &Node<'_>,
        universe: &IdSet,
        resident_universe: bool,
        allow_scan: bool,
        allow_index_reads: bool,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> ReadResult<IdSet, S::Failure> {
        cancellation.check()?;
        if allow_scan
            && matches!(node, Node::And(_) | Node::Or(_) | Node::Not(_))
            && let Some(scan) = Scan::prepare(node, &self.fields)?
            && scan.has_leaf()
        {
            check_size(universe.len(), cap)?;
            #[cfg(feature = "makoto-predicate")]
            let scan = predicate::Filter::new(&scan, universe.len());
            let mut selected = IdSet::new();
            for id in universe {
                let matched =
                    document_source::with_live(source, id, None, cancellation, |document| {
                        scan.evaluate(&document.body, cancellation)
                    })?;
                if matched {
                    selected.insert(id.clone());
                }
            }
            return Ok(selected);
        }
        let policy = posting::BooleanPolicy::current();
        let charge = |size| {
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_boolean(4);
            if policy.limit(size, cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        };
        match node {
            Node::All => {
                check_size(universe.len(), cap)?;
                Ok(universe.clone())
            }
            Node::And(children) => {
                let order = self.conjunct_order(children, universe.len(), resident_universe)?;
                if let [first, second] = order.as_slice()
                    && resident_universe
                    && universe.ptr_eq(&self.ids)
                    && let Some(ids) = self.intersect_range_posting(
                        &children[*first],
                        &children[*second],
                        cap,
                        cancellation,
                    )?
                {
                    return Ok(ids);
                }
                let mut survivors: Option<IdSet> = None;
                for position in order {
                    let input = survivors.as_ref().unwrap_or(universe);
                    let next = self.candidates(
                        source,
                        &children[position],
                        input,
                        resident_universe,
                        allow_scan,
                        allow_index_reads,
                        cap,
                        cancellation,
                        memory,
                    )?;
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_boolean(32);
                    let empty = policy.stop(next.len());
                    survivors = Some(next);
                    if empty {
                        break;
                    }
                }
                Ok(survivors.unwrap_or_else(|| universe.clone()))
            }
            Node::Or(children) => {
                let mut candidates = IdSet::new();
                for child in children {
                    let mut other = self.candidates(
                        source,
                        child,
                        universe,
                        resident_universe,
                        allow_scan,
                        allow_index_reads,
                        cap,
                        cancellation,
                        memory,
                    )?;
                    // Share the larger root and insert only the smaller side.
                    // An initial posting or a repeated root needs no ID walk.
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_boolean(1);
                    if policy.swap(candidates.len(), other.len()) {
                        std::mem::swap(&mut candidates, &mut other);
                    }
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_boolean(2);
                    if policy.walk(other.len()) && !candidates.ptr_eq(&other) {
                        for id in &other {
                            cancellation.check()?;
                            candidates.insert(Arc::clone(id));
                        }
                    }
                    charge(candidates.len())?;
                }
                Ok(candidates)
            }
            Node::Not(child) => {
                // The canonical never-matching filter needs no candidates.
                if matches!(**child, Node::All) {
                    return Ok(IdSet::new());
                }
                // The child bounds its own candidates and any documents it
                // scans. Excluded IDs are a subset of the universe, so the
                // complement's size is known before it is built.
                let excluded = self.candidates(
                    source,
                    child,
                    universe,
                    resident_universe,
                    allow_scan,
                    allow_index_reads,
                    cap,
                    cancellation,
                    memory,
                )?;
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_boolean(8);
                charge(policy.minus(universe.len(), excluded.len()))?;
                Ok(complement(universe, &excluded, cancellation, policy)?)
            }
            Node::Leaf { path, test } => {
                let kind = self.field_kind(path, allow_scan)?;
                // A selective preceding conjunct is cheaper to test directly
                // than walking a broad range's every posting. Archived rows
                // already retain their indexed scalar, so no archive fetch is
                // introduced. The outer BoundSource verifies each loan.
                if allow_index_reads
                    && kind.is_some()
                    && matches!(test, Test::Range { .. })
                    && !universe.ptr_eq(&self.ids)
                    && sparse::NarrowPolicy::current().direct(
                        universe.len(),
                        self.ids.len(),
                        || self.estimate(node, self.ids.len(), universe.len(), resident_universe),
                    )?
                {
                    let prepared = PreparedTest::new(test, kind)?;
                    #[cfg(feature = "makoto-predicate")]
                    let prepared = predicate::Test::new(&prepared, universe.len());
                    let mut selected = IdSet::new();
                    for id in universe {
                        let matched = source.with_record(id, None, cancellation, |record| {
                            cancellation.check()?;
                            let record = record.ok_or_else(|| {
                                Error::new(
                                    ErrorCode::Corruption,
                                    "index/document generation mismatch",
                                )
                            })?;
                            if matches!(record, Record::Live(document) if document.id != id.as_ref()) {
                                return Err(Error::new(
                                    ErrorCode::Corruption,
                                    "source document identity/version differs",
                                ));
                            }
                            prepared.evaluate(record_value(record, path), kind, cancellation)
                        })?;
                        if matched {
                            selected.insert(id.clone());
                        }
                    }
                    return Ok(selected);
                }
                match self.fields.get(*path) {
                    Some(index) => Ok(index.candidates(
                        test,
                        universe,
                        universe.ptr_eq(&self.ids),
                        resident_universe,
                        cap,
                        cancellation,
                        memory,
                    )?),
                    None => {
                        check_size(universe.len(), cap)?;
                        let prepared = PreparedTest::new(test, kind)?;
                        #[cfg(feature = "makoto-predicate")]
                        let prepared = predicate::Test::new(&prepared, universe.len());
                        let mut selected = IdSet::new();
                        for id in universe {
                            let matched = document_source::with_live(
                                source,
                                id,
                                None,
                                cancellation,
                                |document| {
                                    prepared.evaluate(
                                        crate::allocation::pointer(&document.body, path),
                                        kind,
                                        cancellation,
                                    )
                                },
                            )?;
                            if matched {
                                selected.insert(id.clone());
                            }
                        }
                        Ok(selected)
                    }
                }
            }
        }
    }
}

impl crate::CollectionIndexes {
    #[allow(
        clippy::too_many_arguments,
        reason = "Preserve the selected query source, its planning limits and workspace through fallback"
    )]
    pub(crate) fn fallback_candidates<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
        &self,
        source: &S,
        filter: &Node<'_>,
        restricted: Option<&IdSet>,
        allow_scan: bool,
        allow_index_reads: bool,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> ReadResult<IdSet, S::Failure> {
        #[cfg(feature = "learned-scan")]
        if allow_scan
            && restricted.is_none()
            && let Some(prediction) = self.learned.plan(filter, cap)
            && let Some(scan) = Scan::prepare(filter, &self.structured.fields)?
            && let Some(ids) =
                prediction.candidates(self, source, cap, cancellation, memory, |body| {
                    scan.evaluate(body, cancellation)
                })?
        {
            return Ok(ids);
        }
        let mut selected = IdSet::new();
        let policy = primary::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        primary::observe(primary::UNIVERSE);
        let choice = policy.universe(restricted.is_some(), self.logical_ids.is_some());
        let universe = match (choice, restricted, &self.logical_ids) {
            (primary::Universe::Restricted, Some(ids), _) => ids,
            (primary::Universe::Resident, None, None) => &self.structured.ids,
            (primary::Universe::Directory, None, Some(logical)) => {
                if let Some(scan) = Scan::prepare(filter, &self.structured.fields)?
                    && !scan.has_leaf()
                    && !scan.evaluate(&Value::Null, cancellation)?
                {
                    return Ok(selected);
                }
                logical.visit_selected(source, cancellation, |id| {
                    cancellation.check()?;
                    #[cfg(all(test, feature = "makoto-counts"))]
                    primary::observe(primary::SET);
                    let last = selected.get_max().map(|id: &Arc<str>| id.as_ref());
                    match policy.insert(last, id, selected.len(), cap) {
                        primary::Step::Unordered => return Err(primary::unordered()),
                        primary::Step::Full => return Err(primary::full()),
                        primary::Step::Grow | primary::Step::Append => {}
                    }
                    reserve_posting_id(memory, id)?;
                    selected.insert(Arc::from(id));
                    Ok(())
                })?;
                &selected
            }
            _ => unreachable!("the candidate universe matches its available inputs"),
        };
        #[cfg(all(test, feature = "makoto-counts"))]
        primary::observe(primary::RESIDENT);
        self.structured.candidates(
            source,
            filter,
            universe,
            policy.resident(universe.ptr_eq(&self.structured.ids), universe.len()),
            allow_scan,
            allow_index_reads,
            cap,
            cancellation,
            memory,
        )
    }
}

// Each inserted ID may allocate a 16-slot persistent tree node and its edges,
// as well as the string backing. Admit these before mutating the private set.
pub(super) fn reserve_posting_id<W: crate::QueryWorkspace>(
    memory: &mut crate::QueryMemory<W>,
    id: &str,
) -> Result<()> {
    memory.reserve(crate::allocation::add(
        2048 + (2 * size_of::<usize>()) as u64,
        crate::allocation::string_clone_bytes(id)?,
    )?)
}

/// `universe` without `excluded` (a subset of it). A small exclusion shares
/// the universe's persistent nodes instead of copying every surviving ID.
fn complement(
    universe: &IdSet,
    excluded: &IdSet,
    cancellation: &QueryCancellation,
    policy: posting::BooleanPolicy,
) -> Result<IdSet> {
    #[cfg(all(test, feature = "makoto-counts"))]
    posting::observe_boolean(16);
    if policy.half(excluded.len(), universe.len()) {
        let mut candidates = universe.clone();
        for id in excluded {
            cancellation.check()?;
            candidates.remove(id);
        }
        return Ok(candidates);
    }
    let mut candidates = IdSet::new();
    for id in universe {
        cancellation.check()?;
        if !excluded.contains(id) {
            candidates.insert(id.clone());
        }
    }
    Ok(candidates)
}

/// Validated scalar ranges start after null and missing, including when the
/// request omits its lower bound. Every matching document owns one value.
pub(crate) struct ScalarRange<'a> {
    field: &'a FieldIndex,
    bounds: Option<(Bound<Scalar>, Bound<Scalar>)>,
}

impl<'a> ScalarRange<'a> {
    fn new(field: &'a FieldIndex, lower: Bound<&Value>, upper: Bound<&Value>) -> Result<Self> {
        let bounds = index_range(lower, upper, Some(field.kind))?;
        Ok(Self {
            field,
            bounds: (!empty_range(&bounds)).then_some(bounds),
        })
    }

    pub(crate) fn entries(&self) -> impl DoubleEndedIterator<Item = (&'a Scalar, &'a Posting)> {
        self.bounds.as_ref().into_iter().flat_map(|(lower, upper)| {
            self.field
                .entries
                .range::<_, Scalar>((lower.as_ref(), upper.as_ref()))
        })
    }

    /// A whole-collection range charges each visited value. Within a subset
    /// only surviving IDs count toward the candidate budget.
    fn visit(
        &self,
        visit_cap: Option<usize>,
        cancellation: &QueryCancellation,
        mut visit: impl FnMut(&Posting) -> Result<()>,
    ) -> Result<()> {
        let policy = posting::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        let mut visits = 0;
        for (visited, (_, posting)) in self.entries().enumerate() {
            cancellation.check()?;
            if let Some(cap) = visit_cap
                && !policy.visit(visited, cap)
            {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_range(posting::Stage::Visit(visited + 1, false));
                return Err(exhausted("query candidate budget exceeded"));
            }
            visit(posting)?;
            #[cfg(all(test, feature = "makoto-counts"))]
            {
                visits = visited + 1;
            }
        }
        #[cfg(all(test, feature = "makoto-counts"))]
        if visits != 0 {
            posting::observe_range(if visit_cap.is_some() {
                posting::Stage::Visit(visits, true)
            } else {
                posting::Stage::Uncapped(visits)
            });
        }
        Ok(())
    }

    /// An unrestricted scalar field's presence counts every indexed value,
    /// including null. A one-sided count can subtract a short excluded tail.
    pub(crate) fn row_count(&self, cap: usize, cancellation: &QueryCancellation) -> Result<usize> {
        cancellation.check()?;
        let Some(bounds) = &self.bounds else {
            return Ok(0);
        };
        let policy = posting::RowPolicy::current();
        let charge = |rows| {
            cancellation.check()?;
            if policy.limit(rows, cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        };
        let entries = &self.field.entries;
        let (lower, upper) = (bounds.0.as_ref(), bounds.1.as_ref());
        let mut postings = entries.range::<_, Scalar>((lower, upper));
        let mut rows = 0;
        let mut route = policy.route(
            matches!(upper, Bound::Unbounded),
            matches!(lower, Bound::Excluded(Scalar::Null)),
        );
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_row(posting::Row::Scan);
        loop {
            // Count a batch before attempting the complementary interval.
            // Selective queries can finish using only the requested range.
            let mut last = None;
            let mut visited = 0;
            while policy.batch(visited) {
                let Some((key, posting)) = postings.next() else {
                    charge(rows)?;
                    return Ok(rows);
                };
                rows = policy.sum(rows, posting.len());
                last = Some(key);
                visited += 1;
            }
            charge(rows)?;
            if route != 0 {
                // Keep one cursor live at a time. If both sides are long,
                // resume strictly after the last value counted in this batch.
                drop(postings);
                let outside = if route == 1 {
                    Self::excluded_tail(entries.iter(), bounds, policy)
                } else {
                    Self::excluded_tail(entries.iter().rev(), bounds, policy)
                };
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_row(posting::Row::Tail(route, outside));
                if let Some(outside) = outside {
                    let nulls = entries.get(&Scalar::Null).map_or(0, Posting::len);
                    let count = policy.net(self.field.present.len(), nulls, outside);
                    charge(count)?;
                    return Ok(count);
                }
                route = 0;
                postings = entries
                    .range::<_, Scalar>((Bound::Excluded(last.expect("one full batch")), upper));
            }
        }
    }

    // Probe at most eight keys after seeing 32 matching keys. Presence minus
    // null already excludes null and missing rows from the range's domain.
    fn excluded_tail(
        mut edge: impl Iterator<Item = (&'a Scalar, &'a Posting)>,
        bounds: &(Bound<Scalar>, Bound<Scalar>),
        policy: posting::RowPolicy,
    ) -> Option<usize> {
        let mut rows = 0;
        let mut visited = 0;
        while policy.edge(visited) {
            let Some((key, posting)) = edge.next() else {
                return Some(rows);
            };
            if policy.present(key.cmp(&Scalar::Null)) {
                if bounds.contains(key) {
                    return Some(rows);
                }
                rows = policy.outside(rows, posting.len());
            }
            visited += 1;
        }
        None
    }

    /// Distinct scalar postings partition their rows. Sum their sizes and
    /// count the selected values before admitting any aggregate groups.
    pub(crate) fn cardinality(
        &self,
        cap: usize,
        cancellation: &QueryCancellation,
    ) -> Result<(usize, usize)> {
        let policy = posting::Policy::current();
        let (mut rows, mut values) = (0usize, 0);
        self.visit(Some(cap), cancellation, |posting| {
            rows = policy.rows(rows, posting.len());
            values = policy.values(values);
            if policy.over(rows, cap) {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_range(posting::Stage::Cardinality(rows, values, false));
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        })?;
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_range(posting::Stage::Cardinality(rows, values, true));
        Ok((rows, values))
    }
}

impl FieldIndex {
    /// `whole` means `universe` is the collection's complete ID set, so every
    /// index entry is already a subset of it and can be shared in O(1).
    #[allow(clippy::too_many_arguments)]
    fn candidates<W: crate::QueryWorkspace>(
        &self,
        test: &Test<'_>,
        universe: &IdSet,
        whole: bool,
        resident_universe: bool,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> Result<IdSet> {
        let kind = Some(self.kind);
        let policy = posting::CandidatePolicy::current();
        let charge = |size| {
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_candidate(8);
            if policy.limit(size, cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        };
        let mut candidates = IdSet::new();
        let mut add = |posting: &Posting| -> Result<()> {
            let ids = match posting {
                Posting::Many(ids) => ids,
                Posting::One(id) => {
                    if whole || universe.contains(id) {
                        candidates.insert(Arc::clone(id));
                    }
                    return charge(candidates.len());
                }
            };
            if whole {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_candidate(1);
                charge(policy.estimate(candidates.len(), ids.len(), universe.len()))?;
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_candidate(2);
                if policy.replace(candidates.len(), ids.len()) {
                    let previous = std::mem::replace(&mut candidates, ids.clone());
                    for id in previous {
                        cancellation.check()?;
                        candidates.insert(id);
                    }
                } else {
                    for id in ids {
                        cancellation.check()?;
                        candidates.insert(id.clone());
                    }
                }
                return charge(candidates.len());
            }
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_candidate(4);
            let (shorter, longer) = if policy.shorter(ids.len(), universe.len()) {
                (ids, universe)
            } else {
                (universe, ids)
            };
            let mut insert = |id: &Arc<str>| {
                candidates.insert(Arc::clone(id));
                charge(candidates.len())
            };
            if crate::group_counts::intersect(shorter.len(), longer.len()).0
                == crate::group_counts::Intersect::Merge
            {
                let merged = memory.scope(|memory| -> Result<_> {
                    // Probing already has one cursor in the recursive planner
                    // budget. A merge adds a second one. Keep the one-cursor
                    // plan when workspace cannot admit the additional walk.
                    if let Err(error) = memory.reserve(crate::workspace::imbl_iterator_bytes()?) {
                        if error.code == ErrorCode::ResourceExhausted {
                            cancellation.check()?;
                            return Ok((false, 0));
                        }
                        return Err(error);
                    }
                    crate::group_counts::visit_intersection(
                        shorter,
                        longer,
                        cancellation,
                        &mut insert,
                    )?;
                    Ok((true, 0))
                })?;
                if merged {
                    return Ok(());
                }
            }
            for id in shorter {
                cancellation.check()?;
                if longer.contains(id) {
                    insert(id)?;
                }
            }
            Ok(())
        };
        match test {
            Test::Exists(true) => add(&Posting::Many(self.present.clone()))?,
            Test::Exists(false) if resident_universe => {
                // Only an absent field contributes to this posting. Null and
                // empty arrays are present. Every resident survivor belongs
                // to exactly one of presence and absence.
                if let Some(missing) = self.entries.get(&Scalar::Missing) {
                    add(missing)?;
                }
            }
            Test::Exists(false) => {
                // A source can supply IDs outside the resident index. Preserve
                // presence testing within that independently selected universe.
                for id in universe {
                    cancellation.check()?;
                    if !self.present.contains(id) {
                        candidates.insert(id.clone());
                        charge(candidates.len())?;
                    }
                }
            }
            Test::Eq(value) | Test::Contains(value) => {
                if let Some(ids) = self.entries.get(&scalar(Some(value), kind)?) {
                    add(ids)?;
                }
            }
            Test::In(values) => {
                // Equal values, including decimal spellings that normalize
                // alike, share one posting: add and charge it only once.
                let mut keys = BTreeSet::new();
                for value in *values {
                    cancellation.check()?;
                    keys.insert(scalar(Some(value), kind)?);
                }
                for key in &keys {
                    cancellation.check()?;
                    if let Some(ids) = self.entries.get(key) {
                        add(ids)?;
                    }
                }
            }
            Test::Range { lower, upper } => {
                ScalarRange::new(self, *lower, *upper)?.visit(
                    whole.then_some(cap),
                    cancellation,
                    add,
                )?;
            }
        }
        Ok(candidates)
    }
}

#[cfg(test)]
mod intersection_tests {
    use super::*;
    use crate::{QueryMemory, QueryWorkspace};

    struct CursorSpace(bool);

    impl QueryWorkspace for CursorSpace {
        fn ensure_peak(&mut self, _: u64) -> Result<()> {
            if self.0 {
                Ok(())
            } else {
                Err(exhausted("no space for a second cursor"))
            }
        }
    }

    #[test]
    fn intersections_preserve_owners_and_caps_with_one_or_two_cursors() {
        let ids =
            |first, end| -> IdSet { (first..end).map(|i| Arc::from(format!("{i:03}"))).collect() };
        let posted = ids(0, 64);
        let index = FieldIndex {
            kind: ScalarType::Boolean,
            share_strings: false,
            max_posting_len: 1,
            equal_pairs: 0,
            entries: OrdMap::new(),
            present: posted.clone(),
        };
        for universe in [ids(32, 96), ids(32, 80)] {
            let owners = if universe.len() == posted.len() {
                &posted
            } else {
                &universe
            };
            for allow_cursor in [true, false] {
                let mut memory = QueryMemory::empty(CursorSpace(allow_cursor));
                let mut collect = |cap| {
                    index.candidates(
                        &Test::Exists(true),
                        &universe,
                        false,
                        true,
                        cap,
                        &QueryCancellation::default(),
                        &mut memory,
                    )
                };
                let matches = collect(32).unwrap();
                assert_eq!(matches.len(), 32);
                for id in &matches {
                    assert!(Arc::ptr_eq(id, owners.get(id).unwrap()));
                }
                assert_eq!(
                    collect(31).unwrap_err().message,
                    "query candidate budget exceeded"
                );
                assert_eq!(memory.peak_bytes() > 0, allow_cursor);
                assert_eq!(memory.live_bytes(), 0);
            }
        }
    }
}
