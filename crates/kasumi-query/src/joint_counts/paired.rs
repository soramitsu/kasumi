//! In tests an index keeps either form of the table. A build with the
//! reference selected makes the Rust table, and later changes keep its form.
use super::{JointCounts, makoto::JointTable};
use crate::QueryCancellation;
use crate::group_counts::KnownCounts;
use crate::paired_bench::Joint;
use crate::structured::{FieldIndex, Node, Structured};
use kasumi_types::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) enum Table {
    Makoto(Arc<JointTable>),
    Rust(Arc<JointCounts>),
}

#[inline]
pub(crate) fn positions(table: &Table) -> (usize, usize) {
    match table {
        Table::Makoto(table) => table.positions,
        Table::Rust(table) => table.positions,
    }
}

#[inline]
pub(crate) fn build(index: &Structured) -> Option<Table> {
    if Joint.use_rust() {
        JointCounts::build(index).map(Table::Rust)
    } else {
        JointTable::build(index).map(Table::Makoto)
    }
}

#[inline]
pub(crate) fn should_build(old: usize, new: usize, changes: usize) -> bool {
    if Joint.use_rust() {
        JointCounts::should_build(old, new, changes)
    } else {
        JointTable::should_build(old, new, changes)
    }
}

#[inline]
pub(crate) fn update(
    table: &mut Option<Table>,
    before: Option<(Option<&Value>, Option<&Value>)>,
    after: Option<(Option<&Value>, Option<&Value>)>,
) -> Result<()> {
    match table.take() {
        None => Ok(()),
        Some(Table::Makoto(kept)) => {
            let mut kept = Some(kept);
            let result = JointTable::update(&mut kept, before, after);
            *table = kept.map(Table::Makoto);
            result
        }
        Some(Table::Rust(kept)) => {
            let mut kept = Some(kept);
            let result = JointCounts::update(&mut kept, before, after);
            *table = kept.map(Table::Rust);
            result
        }
    }
}

#[inline]
pub(crate) fn bind(table: &mut Option<Table>, fields: &BTreeMap<String, FieldIndex>) {
    let bound = match table {
        None => true,
        Some(Table::Makoto(table)) => {
            Arc::get_mut(table).is_none_or(|table| table.bind_order(fields))
        }
        Some(Table::Rust(table)) => {
            Arc::get_mut(table).is_none_or(|table| table.bind_order(fields))
        }
    };
    if !bound {
        *table = None;
    }
}

impl Table {
    #[inline]
    pub(crate) fn counts<'a>(
        &self,
        index: &'a Structured,
        filter: &Node<'_>,
        groups: &[String],
        cap: usize,
        cancellation: &QueryCancellation,
    ) -> Result<Option<KnownCounts<'a>>> {
        match self {
            Self::Makoto(table) => table.counts(index, filter, groups, cap, cancellation),
            Self::Rust(table) => table.counts(index, filter, groups, cap, cancellation),
        }
    }
}
