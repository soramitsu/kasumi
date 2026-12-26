//! A bounded contingency table for a pair of low-cardinality scalar indexes.
use crate::QueryCancellation;
use crate::group_counts::{KnownCounts, MAX_CLASSIFIED_VALUES};
use crate::scalar::{Scalar, scalar};
use crate::structured::{FieldIndex, Node, Structured, Test, check_size};
use kasumi_types::{Result, ScalarType};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) const MAX_ROWS: usize = 64;
// Wait until a unique field has outgrown either dimension.
const MIN_ROWS: usize = 2 * MAX_ROWS;
const MAX_KEY_BYTES: usize = 128;
type Bins = [usize; MAX_CLASSIFIED_VALUES];

#[derive(Debug, Clone)]
pub(crate) struct JointCounts {
    filter: Arc<str>,
    group: Arc<str>,
    pub(crate) positions: (usize, usize),
    filter_kind: ScalarType,
    group_kind: ScalarType,
    columns: Arc<Vec<Scalar>>,
    column_totals: Bins,
    order_dirty: bool,
    // Dictionary ordinal to stable table column for the published generation.
    order: [usize; MAX_CLASSIFIED_VALUES],
    row_keys: Arc<Vec<Scalar>>,
    rows: Vec<Bins>,
}

fn small_key(key: &Scalar) -> bool {
    !matches!(key, Scalar::String(text) if text.len() > MAX_KEY_BYTES)
}

// Indexed string values can be looked up directly in the stored dictionary.
// Other scalar types retain the query engine's exact normalization rules.
enum Lookup<'a> {
    Text(&'a str),
    Scalar(Scalar),
}

impl<'a> Lookup<'a> {
    fn new(value: Option<&'a Value>, kind: ScalarType) -> Result<Self> {
        match (kind, value) {
            (ScalarType::String, Some(Value::String(text))) => Ok(Self::Text(text)),
            _ => scalar(value, Some(kind)).map(Self::Scalar),
        }
    }

    fn compare(&self, stored: &Scalar) -> Ordering {
        match (self, stored) {
            (Self::Scalar(key), _) => key.cmp(stored),
            (Self::Text(text), Scalar::String(key)) => (*text).cmp(key),
            (Self::Text(_), Scalar::UpperBound) => Ordering::Less,
            (Self::Text(_), _) => Ordering::Greater,
        }
    }

    fn into_small_key(self) -> Option<Scalar> {
        match self {
            Self::Text(text) => (text.len() <= MAX_KEY_BYTES).then(|| Scalar::String(text.into())),
            Self::Scalar(key) => Some(key),
        }
    }
}

// The port only builds with it outside of tests.
#[cfg_attr(all(not(test), feature = "makoto-joint"), allow(dead_code))]
impl JointCounts {
    pub(crate) fn build(index: &Structured) -> Option<Arc<Self>> {
        if index.ids.len() < MIN_ROWS {
            return None;
        }
        let eligible = |field: &FieldIndex, limit| {
            (2..=limit).contains(&field.entries.len())
                && !matches!(
                    field.kind,
                    ScalarType::StringArray | ScalarType::NumberArray
                )
                && field.entries.keys().all(small_key)
        };
        // Prefer the most distinct filter values and then the widest group
        // dictionary that fits on the stack. Both choices are schema-independent.
        let fields = index.fields.iter().filter(|(_, f)| eligible(f, MAX_ROWS));
        let (filter_path, filter) = fields.clone().max_by_key(|(_, f)| f.entries.len())?;
        let (group_path, group) = fields
            .filter(|(p, f)| *p != filter_path && f.entries.len() <= MAX_CLASSIFIED_VALUES)
            .max_by_key(|(_, f)| f.entries.len())?;
        let rows = if index.ids.len() <= 2 * MIN_ROWS {
            // Probing the small group postings avoids setting up dozens of
            // cursors to visit just a few IDs each at the activation threshold.
            let groups: Vec<_> = group.entries.values().collect();
            let mut rows = Vec::with_capacity(filter.entries.len());
            for posting in filter.entries.values() {
                let mut bins = [0; MAX_CLASSIFIED_VALUES];
                for id in posting {
                    bins[groups[..groups.len() - 1]
                        .iter()
                        .position(|p| p.contains(id))
                        .unwrap_or(groups.len() - 1)] += 1;
                }
                rows.push(bins);
            }
            rows
        } else {
            Self::join(index, group, filter)?
        };
        let mut column_totals = [0; MAX_CLASSIFIED_VALUES];
        for (total, posting) in column_totals.iter_mut().zip(group.entries.values()) {
            *total = posting.len();
        }
        let positions = (
            index.fields.keys().position(|p| p == filter_path)?,
            index.fields.keys().position(|p| p == group_path)?,
        );
        Some(Arc::new(Self {
            filter: filter_path.as_str().into(),
            group: group_path.as_str().into(),
            positions,
            column_totals,
            order_dirty: false,
            filter_kind: filter.kind,
            group_kind: group.kind,
            columns: Arc::new(group.entries.keys().cloned().collect()),
            order: std::array::from_fn(|i| i),
            row_keys: Arc::new(filter.entries.keys().cloned().collect()),
            rows,
        }))
    }

    fn join(index: &Structured, group: &FieldIndex, filter: &FieldIndex) -> Option<Vec<Bins>> {
        // Both fields partition the same ordered IDs. Join in bounded blocks
        // so each posting advances once and construction scratch is independent
        // of collection size. A bytewise key also matches independently owned IDs.
        const BLOCK: usize = 512;
        fn cursors(
            field: &FieldIndex,
        ) -> Vec<std::iter::Peekable<crate::structured::PostingIter<'_>>> {
            field
                .entries
                .values()
                .map(|p| p.iter().peekable())
                .collect()
        }
        let mut groups = cursors(group);
        let mut filters = cursors(filter);
        let mut rows = vec![[0; MAX_CLASSIFIED_VALUES]; filters.len()];
        let mut owners = HashMap::with_capacity(BLOCK);
        let boundaries = index.ids.iter().skip(BLOCK - 1).step_by(BLOCK).map(Some);
        for upper in boundaries.chain(std::iter::once(None)) {
            let in_block = |id: &&Arc<str>| upper.is_none_or(|last| *id <= last);
            for (column, ids) in groups.iter_mut().enumerate() {
                while let Some(id) = ids.next_if(in_block) {
                    if owners.len() == BLOCK || owners.insert(id.as_ref(), column).is_some() {
                        return None;
                    }
                }
            }
            for (bins, ids) in rows.iter_mut().zip(&mut filters) {
                while let Some(id) = ids.next_if(in_block) {
                    bins[owners.remove(id.as_ref())?] += 1;
                }
            }
            if !owners.is_empty() {
                return None;
            }
        }
        Some(rows)
    }

    // Cold builds always consider eligible pairs. During writes, a single row
    // can activate the table at MIN_ROWS; any later backfill must be amortized
    // across a batch touching at least one quarter of the resulting collection.
    pub(crate) fn should_build(old: usize, new: usize, changes: usize) -> bool {
        new >= MIN_ROWS && (old < MIN_ROWS || changes >= new.div_ceil(4))
    }

    pub(crate) fn update(
        table: &mut Option<Arc<Self>>,
        before: Option<(Option<&Value>, Option<&Value>)>,
        after: Option<(Option<&Value>, Option<&Value>)>,
    ) -> Result<()> {
        let Some(current) = table.as_mut() else {
            return Ok(());
        };
        let current = Arc::make_mut(current);
        if let (Some((old_row, old_col)), Some((new_row, new_col))) = (before, after)
            && old_row == new_row
        {
            let row = Lookup::new(old_row, current.filter_kind)?;
            let old = Lookup::new(old_col, current.group_kind)?;
            let new = Lookup::new(new_col, current.group_kind)?;
            if let Ok(r) = current
                .row_keys
                .binary_search_by(|k| row.compare(k).reverse())
                && let Some(a) = current.column(&old)
                && let Some(b) = current.column(&new)
                && current.rows[r][a] > 0
            {
                current.rows[r][a] -= 1;
                current.rows[r][b] += 1;
                current.column_totals[a] -= 1;
                current.order_dirty |=
                    current.column_totals[a] == 0 || current.column_totals[b] == 0;
                current.column_totals[b] += 1;
                return Ok(());
            }
        }
        if let Some((filter, group)) = before
            && !current.change(filter, group, false)?
        {
            *table = None;
            return Ok(());
        }
        if let Some((filter, group)) = after
            && !current.change(filter, group, true)?
        {
            *table = None;
        }
        Ok(())
    }

    fn column(&self, key: &Lookup<'_>) -> Option<usize> {
        self.columns.iter().position(|c| key.compare(c).is_eq())
    }

    fn change(
        &mut self,
        filter: Option<&Value>,
        group: Option<&Value>,
        insert: bool,
    ) -> Result<bool> {
        let filter = Lookup::new(filter, self.filter_kind)?;
        let group = Lookup::new(group, self.group_kind)?;
        let column = if let Some(i) = self.column(&group) {
            i
        } else if !insert {
            return Ok(false);
        } else {
            let Some(group) = group.into_small_key() else {
                return Ok(false);
            };
            if self.columns.len() < MAX_CLASSIFIED_VALUES {
                Arc::make_mut(&mut self.columns).push(group);
                self.columns.len() - 1
            } else if let Some(i) = self.column_totals[..self.columns.len()]
                .iter()
                .position(|&count| count == 0)
            {
                Arc::make_mut(&mut self.columns)[i] = group;
                i
            } else {
                return Ok(false);
            }
        };
        let row = match self
            .row_keys
            .binary_search_by(|key| filter.compare(key).reverse())
        {
            Ok(row) => row,
            Err(row) if insert && self.rows.len() < MAX_ROWS => {
                let Some(key) = filter.into_small_key() else {
                    return Ok(false);
                };
                // A private generation copies only its live rows. Adding a key
                // should grow that copy by one row, even near the 64-row limit.
                let keys = Arc::make_mut(&mut self.row_keys);
                keys.reserve_exact(1);
                keys.insert(row, key);
                self.rows.reserve_exact(1);
                self.rows.insert(row, [0; MAX_CLASSIFIED_VALUES]);
                row
            }
            _ => return Ok(false),
        };
        if insert {
            self.order_dirty |= self.column_totals[column] == 0;
            self.column_totals[column] += 1;
            self.rows[row][column] += 1;
        } else {
            let Some(count) = self.rows[row][column].checked_sub(1) else {
                return Ok(false);
            };
            self.rows[row][column] = count;
            self.column_totals[column] -= 1;
            self.order_dirty |= self.column_totals[column] == 0;
            if count == 0 && self.rows[row].iter().all(|&n| n == 0) {
                self.rows.remove(row);
                Arc::make_mut(&mut self.row_keys).remove(row);
            }
        }
        Ok(true)
    }

    // A batch that changed either axis already owns a private table. Rebind the
    // sorted group dictionary once, including removal of its last key owner.
    pub(crate) fn bind_order(
        &mut self,
        fields: &std::collections::BTreeMap<String, FieldIndex>,
    ) -> bool {
        if !self.order_dirty {
            return true;
        }
        self.order_dirty = false;
        let group = &fields[self.group.as_ref()];
        if self.rows.len() != fields[self.filter.as_ref()].entries.len()
            || group.entries.len() > self.order.len()
        {
            return false;
        }
        for (out, key) in self.order.iter_mut().zip(group.entries.keys()) {
            let Some(slot) = self.columns.iter().position(|c| c == key) else {
                return false;
            };
            *out = slot;
        }
        true
    }

    pub(crate) fn counts<'a>(
        &self,
        index: &'a Structured,
        filter: &Node<'_>,
        groups: &[String],
        cap: usize,
        cancellation: &QueryCancellation,
    ) -> Result<Option<KnownCounts<'a>>> {
        let [group] = groups else { return Ok(None) };
        let by_row = group == self.group.as_ref();
        let (axis, kind, size) = if by_row {
            (&self.filter, self.filter_kind, self.rows.len())
        } else if group == self.filter.as_ref() {
            (&self.group, self.group_kind, self.columns.len())
        } else {
            return Ok(None);
        };
        let (positive, complement) = match filter {
            Node::Not(child) => (child.as_ref(), true),
            _ => (filter, false),
        };
        let mut mask = 0u64;
        // A union of equality postings on one scalar axis is a union of
        // disjoint cells. Repeated and normalized-equivalent keys share a bit.
        let mut include = |node: &Node<'_>| -> Result<bool> {
            let Node::Leaf { path, test } = node else {
                return Ok(false);
            };
            if *path != axis.as_ref() {
                return Ok(false);
            }
            let operands = match test {
                Test::Eq(v) => std::slice::from_ref(*v),
                Test::In(values) => *values,
                _ => return Ok(false),
            };
            for value in operands {
                cancellation.check()?;
                let key = Lookup::new(Some(value), kind)?;
                let slot = if by_row {
                    self.row_keys
                        .binary_search_by(|k| key.compare(k).reverse())
                        .ok()
                } else {
                    self.column(&key)
                };
                if let Some(i) = slot {
                    mask |= 1u64 << i;
                }
            }
            Ok(true)
        };
        match positive {
            Node::Or(children) => {
                for child in children {
                    if !include(child)? {
                        return Ok(None);
                    }
                }
            }
            leaf if !include(leaf)? => return Ok(None),
            _ => {}
        }
        if complement {
            mask ^= if size == 64 {
                u64::MAX
            } else {
                (1u64 << size) - 1
            };
        }
        let field = &index.fields[group];
        let mut bins = [0; MAX_ROWS];
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            cancellation.check()?;
            if by_row {
                for (bin, &slot) in bins[..field.entries.len()].iter_mut().zip(&self.order) {
                    *bin += self.rows[i][slot];
                }
            } else {
                for (bin, row) in bins.iter_mut().zip(&self.rows) {
                    *bin += row[i];
                }
            }
        }
        let matched = bins.iter().sum();
        if complement {
            // The ordinary evaluator also charges the excluded child of NOT.
            check_size(index.ids.len() - matched, cap)?;
        }
        check_size(matched, cap)?;
        Ok(Some(KnownCounts {
            field,
            matched,
            bins,
        }))
    }
}

#[cfg(feature = "makoto-joint")]
mod makoto;
#[cfg(all(test, feature = "makoto-joint"))]
#[path = "joint_counts/paired.rs"]
mod table;
#[cfg(not(all(test, feature = "makoto-joint")))]
mod table;
pub(crate) use table::*;

/// The type that an index keeps outside of tests.
#[cfg(not(feature = "makoto-joint"))]
use JointCounts as Kept;
#[cfg(all(not(test), feature = "makoto-joint"))]
use makoto::JointTable as Kept;

#[cfg(test)]
mod tests;
