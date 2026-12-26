//! The table that an index keeps for its two joint fields.
use super::Kept;
use crate::structured::{FieldIndex, Structured};
use kasumi_types::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) type Table = Arc<Kept>;

/// The positions of the filter and the group among the indexed fields.
#[inline]
pub(crate) fn positions(table: &Table) -> (usize, usize) {
    table.positions
}

#[inline]
pub(crate) fn build(index: &Structured) -> Option<Table> {
    Kept::build(index)
}

#[inline]
pub(crate) fn should_build(old: usize, new: usize, changes: usize) -> bool {
    Kept::should_build(old, new, changes)
}

#[inline]
pub(crate) fn update(
    table: &mut Option<Table>,
    before: Option<(Option<&Value>, Option<&Value>)>,
    after: Option<(Option<&Value>, Option<&Value>)>,
) -> Result<()> {
    Kept::update(table, before, after)
}

/// Bind a table that this batch changed to the published dictionaries, or
/// drop it.
#[inline]
pub(crate) fn bind(table: &mut Option<Table>, fields: &BTreeMap<String, FieldIndex>) {
    if let Some(changed) = table.as_mut().and_then(Arc::get_mut)
        && !changed.bind_order(fields)
    {
        *table = None;
    }
}
