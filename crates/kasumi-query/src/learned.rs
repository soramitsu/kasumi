//! Conservative, online piecewise prediction of a primary ID interval from a
//! numeric value. A model belongs to exactly one immutable index generation.
//! Every observation is covered, even if the fit is uninformative.
use crate::{
    CollectionIndexes, DocumentDelta, DocumentSource, QueryCancellation, QueryMemory,
    QueryWorkspace, ReadResult, Record, allocation, document_source,
    structured::{IdSet, Node, Test, check_size, reserve_posting_id},
    workspace,
};
use kasumi_types::{CollectionDefinition, Error, ErrorCode, Result};
use serde_json::Value;
use std::{ops::Bound, sync::Arc};

mod field;
#[cfg(test)]
mod reference;
use field::End;
#[cfg(not(test))]
use field::State;
#[cfg(test)]
use reference::State;

const FIELDS: usize = 4;
const LEAVES: usize = 64;
const EXCEPTIONS: usize = 16;

// Production uses only the two ends of a union. Tests and benchmarks cover
// the other functions of this package.
#[cfg_attr(not(test), allow(dead_code))]
mod model {
    include!("../makoto/model.rs");
}

// SAFETY: Each generated C function is total on copied u32 words. Only the
// parity tests and benchmarks call these exports.
#[cfg(test)]
unsafe extern "C" {
    safe fn kasumi_model_lower(a: u32, b: u32) -> u32;
    safe fn kasumi_model_upper(a: u32, b: u32) -> u32;
    safe fn kasumi_model_span(lo: u32, hi: u32) -> u32;
    safe fn kasumi_model_overlap(lo: u32, hi: u32, start: u32, end: u32) -> u32;
    safe fn kasumi_model_distance(id: u32, lo: u32, hi: u32) -> u32;
    safe fn kasumi_model_outlier(id: u32, lo: u32, hi: u32) -> u32;
    safe fn kasumi_model_merge_cost(lo: u32, hi: u32, other_lo: u32, other_hi: u32) -> u32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Interval {
    lo: u32,
    hi: u32,
}
impl Interval {
    fn point(x: u32) -> Self {
        Self { lo: x, hi: x }
    }
    fn union(self, other: Self) -> Self {
        Self {
            lo: model::makoto_6kasumi_5model_lower(self.lo, other.lo),
            hi: model::makoto_6kasumi_5model_upper(self.hi, other.hi),
        }
    }
}
#[cfg(test)]
impl Interval {
    fn span(self) -> u32 {
        model::makoto_6kasumi_5model_span(self.lo, self.hi)
    }
    fn overlaps(self, other: Self) -> bool {
        model::makoto_6kasumi_5model_overlap(self.lo, self.hi, other.lo, other.hi) != 0
    }
    fn distance(self, id: u32) -> u32 {
        model::makoto_6kasumi_5model_distance(id, self.lo, self.hi)
    }
    fn outlier(self, id: u32) -> bool {
        model::makoto_6kasumi_5model_outlier(id, self.lo, self.hi) != 0
    }
    fn merge_cost(self, other: Self) -> u32 {
        model::makoto_6kasumi_5model_merge_cost(self.lo, self.hi, other.lo, other.hi)
    }
}

fn number(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

fn domain(test: &Test<'_>) -> Option<Interval> {
    let end = |bound: &Bound<&Value>| {
        Some(match bound {
            Bound::Unbounded => End::Unbounded,
            Bound::Included(v) => End::Included(number(v)?),
            Bound::Excluded(v) => End::Excluded(number(v)?),
        })
    };
    match test {
        Test::Eq(v) => Some(Interval::point(number(v)?)),
        Test::Range { lower, upper } => field::domain(end(lower)?, end(upper)?),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct Field {
    path: String,
    state: State,
}

// Every ID must round-trip through the same fixed-width decimal suffix.
// Lexicographic order, including across gaps, is therefore numeric order.
#[derive(Debug, Clone)]
pub(super) struct Model {
    prefix: String,
    width: usize,
    extent: Interval,
    rows: usize,
    fields: Vec<Field>,
}

impl Model {
    fn start(id: &str, body: &Value) -> Option<Self> {
        let prefix = id.trim_end_matches(|c: char| c.is_ascii_digit());
        let width = id.len() - prefix.len();
        if !(1..=10).contains(&width) {
            return None;
        }
        let first = id[prefix.len()..].parse::<u32>().ok()?;
        let fields: Vec<_> = body
            .as_object()?
            .iter()
            .take(32)
            .filter(|(key, v)| key.len() <= 64 && !key.contains(['/', '~']) && number(v).is_some())
            .take(FIELDS)
            .map(|(key, _)| Field {
                path: format!("/{key}"),
                state: State::new(),
            })
            .collect();
        (!fields.is_empty()).then(|| Self {
            prefix: prefix.to_owned(),
            width,
            extent: Interval::point(first),
            rows: 0,
            fields,
        })
    }
    fn add(&mut self, id: &str, body: &Value) -> Option<()> {
        let suffix = id.strip_prefix(&self.prefix)?;
        if suffix.len() != self.width || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let id = suffix.parse::<u32>().ok()?;
        self.extent = self.extent.union(Interval::point(id));
        self.rows = self.rows.checked_add(1)?;
        self.fields.retain_mut(|field| {
            let Some(actual) = allocation::pointer(body, &field.path) else {
                return true;
            };
            if let Some(x) = number(actual) {
                field.state.fit(x, id);
            } else if actual.is_number() {
                // A decimal or exponent can compare equal to an integer.
                // Never silently round it or omit a potentially matching ID.
                return false;
            }
            true
        });
        (!self.fields.is_empty()).then_some(())
    }
    fn key(&self, id: u32) -> String {
        format!("{}{:0width$}", self.prefix, id, width = self.width)
    }
}

#[derive(Clone, Debug)]
pub(super) enum Learner {
    Pending,
    Active(Arc<Model>),
    Disabled,
}

impl Learner {
    pub(super) fn new(definition: &CollectionDefinition) -> Self {
        #[cfg(test)]
        if DISABLED.get() {
            return Self::Disabled;
        }
        if definition.indexes.is_empty() {
            Self::Pending
        } else {
            Self::Disabled
        }
    }

    pub(super) fn observe(&mut self, id: &str, record: Record<'_>) {
        let Record::Live(document) = record else {
            *self = Self::Disabled;
            return;
        };
        if matches!(self, Self::Pending) {
            *self = match Model::start(id, &document.body) {
                Some(model) => Self::Active(Arc::new(model)),
                None => Self::Disabled,
            };
        }
        if let Self::Active(model) = self
            && Arc::make_mut(model).add(id, &document.body).is_none()
        {
            *self = Self::Disabled;
        }
    }

    pub(super) fn update(&mut self, delta: DocumentDelta<'_>) {
        // Never shrink a leaf after deletion. Obsolete predictions can only
        // cost reads. All windows walk the new generation's actual ID owner.
        if delta.old.is_some()
            && let Self::Active(model) = self
        {
            let m = Arc::make_mut(model);
            let Some(rows) = m.rows.checked_sub(1) else {
                *self = Self::Disabled;
                return;
            };
            m.rows = rows;
        }
        if let Some(record) = delta.new {
            self.observe(delta.id, record);
        }
    }

    pub(super) fn plan(&self, node: &Node<'_>, cap: usize) -> Option<Prediction<'_>> {
        let Self::Active(model) = self else {
            return None;
        };
        #[cfg(test)]
        if model.fields[0].state.is_rust() {
            return reference::plan(model, node, cap);
        }
        // Keep admission independent of model quality and build history.
        let mut limit = field::allowance(model.rows, cap, model.extent);
        if limit == 0 {
            return None;
        }
        let mut best = None;
        model.predict(node, &mut limit, &mut best);
        best
    }
}

pub(super) struct Prediction<'a> {
    model: &'a Model,
    field: &'a State,
    main: Option<Interval>,
    values: Interval,
}

impl Model {
    // Any necessary conjunct supplies a superset. Never infer a restriction
    // from just one alternative or a negated condition. Nested conjunctions
    // lower the same limit, so the first of the narrowest intervals wins.
    fn predict<'a>(
        &'a self,
        filter: &Node<'_>,
        limit: &mut u32,
        best: &mut Option<Prediction<'a>>,
    ) {
        match filter {
            Node::Leaf { path, test } => {
                if let Some(values) = domain(test)
                    && let Some(field) = self.fields.iter().find(|f| f.path == *path)
                {
                    let field = &field.state;
                    let main = field.predict(values);
                    if field::prefer(main, limit) {
                        *best = Some(Prediction {
                            model: self,
                            field,
                            main,
                            values,
                        });
                    }
                }
            }
            Node::And(nodes) => {
                for node in nodes {
                    self.predict(node, limit, best);
                }
            }
            _ => {}
        }
    }
}

impl Prediction<'_> {
    // The main interval and disjoint exception singletons, including stale
    // observations, in primary ID order.
    fn windows<'a>(
        &self,
        ids: &'a mut [u32; EXCEPTIONS],
    ) -> impl Iterator<Item = Interval> + use<'a> {
        self.field.windows(self.values, self.main, ids)
    }

    /// Search the existing ID owner, never an inferred contiguous vector of
    /// numeric IDs. Keep body loans on the checked source, including for a
    /// detached worker whose only ID owner is the selected header directory.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn candidates<S: DocumentSource + ?Sized, W: QueryWorkspace>(
        &self,
        indexes: &CollectionIndexes,
        source: &S,
        cap: usize,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
        matches: impl Fn(&Value) -> Result<bool>,
    ) -> ReadResult<Option<IdSet>, S::Failure> {
        let mut selected = IdSet::new();
        let mut visited = 0;
        // Admit traversal buffers before constructing either iterator.
        let scratch = 4 * 256 + workspace::imbl_iterator_bytes()?;
        memory.reserve(scratch)?;
        let mut visit =
            |id: &str, owner: Option<&Arc<str>>, version| -> ReadResult<(), S::Failure> {
                cancellation.check()?;
                visited += 1;
                check_size(visited, cap)?;
                if document_source::with_live(source, id, version, cancellation, |document| {
                    matches(&document.body)
                })? {
                    let owned = if let Some(owner) = owner {
                        Arc::clone(owner)
                    } else {
                        reserve_posting_id(memory, id)?;
                        Arc::from(id)
                    };
                    selected.insert(owned);
                }
                Ok(())
            };
        let mut ids = [0; EXCEPTIONS];
        for (i, window) in self.windows(&mut ids).enumerate() {
            cancellation.check()?;
            let lo = self.model.key(window.lo);
            let hi = self.model.key(window.hi);
            if indexes.logical_ids.is_none() {
                let bounds = (Bound::Included(lo.as_str()), Bound::Included(hi.as_str()));
                for id in indexes.structured.ids.range::<_, str>(bounds) {
                    visit(id, Some(id), None)?;
                }
                continue;
            }
            // Only the bound source knows which native directory is selected.
            // Never switch owners after lending even one key or range.
            let after = window.lo.checked_sub(1).map(|n| self.model.key(n));
            let mut previous = String::with_capacity(256);
            let available = source.visit_primary_window(
                after.as_deref(),
                &hi,
                cancellation,
                |id, version| {
                    if id < lo.as_str()
                        || id > hi.as_str()
                        || id <= previous.as_str()
                        || id.len() > 256
                    {
                        return Err(Error::new(
                            ErrorCode::Corruption,
                            "invalid predicted ID window",
                        )
                        .into());
                    }
                    previous.clear();
                    previous.push_str(id);
                    visit(id, None, Some(version))
                },
            )?;
            if !available {
                if i != 0 || !previous.is_empty() {
                    return Err(
                        Error::new(ErrorCode::Corruption, "partial predicted ID window").into(),
                    );
                }
                memory.release(scratch)?;
                return Ok(None);
            }
        }
        memory.release(scratch)?;
        Ok(Some(selected))
    }
}

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
}

#[cfg(test)]
impl crate::QueryIndexes {
    pub(crate) fn without_learning_for_test<T>(build: impl FnOnce() -> T) -> T {
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                DISABLED.set(self.0);
            }
        }
        let _restore = Restore(DISABLED.replace(true));
        build()
    }

    pub(crate) fn learned_bytes_for_test(&self, name: &str) -> usize {
        let Learner::Active(model) = &self.collections[name].learned else {
            return 0;
        };
        size_of::<Model>()
            + model.prefix.capacity()
            + model
                .fields
                .iter()
                .map(|f| f.path.capacity() + f.state.heap_bytes())
                .sum::<usize>()
            + model.fields.capacity() * (size_of::<String>() + model.fields[0].state.inline_bytes())
    }
}

#[cfg(test)]
mod bench;
#[cfg(test)]
mod queries;
#[cfg(test)]
mod steps;
#[cfg(test)]
mod tests;
