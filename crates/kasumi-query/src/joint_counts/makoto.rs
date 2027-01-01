//! The joint count table in Makoto. Makoto owns the counts, their totals, the
//! places of classes and their ranks, and adds up selected rows and classes.
//! Rust keeps the keys, finds rows and classes by key and reads the
//! cancellation flag.
use super::{JointCounts, Lookup, MAX_ROWS};
use crate::QueryCancellation;
use crate::group_counts::{KnownCounts, MAX_CLASSIFIED_VALUES};
use crate::scalar::Scalar;
use crate::structured::{FieldIndex, Node, Structured, Test, check_size};
use kasumi_types::{Result, ScalarType};
use serde_json::Value;
use std::{collections::BTreeMap, marker::PhantomData, sync::Arc};

#[cfg(test)]
mod bench;
#[cfg(test)]
mod tests;

mod inline {
    include!("../../makoto/joint/inline.rs");
}

/// Eight counts and their total.
const ROW_WORDS: usize = MAX_CLASSIFIED_VALUES + 1;
/// The rank of no class.
const VACANT: u8 = MAX_CLASSIFIED_VALUES as u8;

const _: () = {
    assert!(size_of::<usize>() == size_of::<u64>());
    assert!(MAX_CLASSIFIED_VALUES == 8 && MAX_ROWS == 64 && super::MIN_ROWS == 128);
};

type Row = [usize; ROW_WORDS];
type Totals = [usize; MAX_CLASSIFIED_VALUES];
type Ranks = [u8; MAX_CLASSIFIED_VALUES];

// Slices as the generated C describes them, borrowed for one call.
#[repr(C)]
struct Lent<'a, T> {
    data: *const T,
    len: u64,
    slice: PhantomData<&'a [T]>,
}

impl<'a, T> From<&'a [T]> for Lent<'a, T> {
    fn from(slice: &'a [T]) -> Self {
        Self {
            data: slice.as_ptr(),
            len: slice.len() as u64,
            slice: PhantomData,
        }
    }
}

#[repr(C)]
struct LentMut<'a> {
    data: *mut usize,
    len: u64,
    slice: PhantomData<&'a mut [usize]>,
}

/// The words of the rows, one row after the other.
impl<'a> From<&'a mut [Row]> for LentMut<'a> {
    fn from(rows: &'a mut [Row]) -> Self {
        let words = rows.as_flattened_mut();
        Self {
            data: words.as_mut_ptr(),
            len: words.len() as u64,
            slice: PhantomData,
        }
    }
}

// SAFETY: Each generated function is total on every word and slice. It reads
// and writes only the lent ranges and retains no pointer.
unsafe extern "C" {
    safe fn makoto_6kasumi_5joint_place(totals: &Totals, known: u64) -> u64;
    safe fn makoto_6kasumi_5joint_load(counts: &Lent<'_, usize>, table: &mut LentMut<'_>) -> u8;
    safe fn makoto_6kasumi_5joint_open(table: &mut LentMut<'_>, row: u64) -> u8;
    safe fn makoto_6kasumi_5joint_close(table: &mut LentMut<'_>, row: u64) -> u8;
    safe fn makoto_6kasumi_5joint_add(
        table: &mut LentMut<'_>,
        totals: &mut Totals,
        ranks: &mut Ranks,
        row: u64,
        class: u64,
        rank: u64,
    ) -> u8;
    safe fn makoto_6kasumi_5joint_remove(
        table: &mut LentMut<'_>,
        totals: &mut Totals,
        ranks: &mut Ranks,
        row: u64,
        class: u64,
    ) -> u8;
    safe fn makoto_6kasumi_5joint_shift(
        table: &mut LentMut<'_>,
        totals: &mut Totals,
        row: u64,
        from: u64,
        to: u64,
    ) -> u8;
    safe fn makoto_6kasumi_5joint_settle(
        sums: &[u64; ROW_WORDS],
        ranks: &Ranks,
        used: u64,
        bins: &mut [usize; MAX_ROWS],
    ) -> u64;
    safe fn makoto_6kasumi_5joint_fold_class(
        table: &Lent<'_, Row>,
        totals: &Totals,
        mask: u64,
        bins: &mut [usize; MAX_ROWS],
        matched: &mut usize,
    ) -> u64;
}

/// The functions that the tests call themselves.
#[cfg(test)]
mod kernel {
    pub(super) use super::{
        makoto_6kasumi_5joint_close as close, makoto_6kasumi_5joint_fold_class as fold_class,
        makoto_6kasumi_5joint_open as open, makoto_6kasumi_5joint_place as place,
    };
}

// Results of `add` and `remove`.
/// The change took place.
const DONE: u8 = 1;
/// The classes in use changed.
const RANKED: u8 = 2;
/// The row has no document left.
const EMPTY: u8 = 4;

#[derive(Debug, Clone)]
pub(crate) struct JointTable {
    filter: Arc<str>,
    group: Arc<str>,
    pub(crate) positions: (usize, usize),
    filter_kind: ScalarType,
    group_kind: ScalarType,
    /// Class keys by class. A class keeps its key until another one takes it.
    classes: Arc<Vec<Scalar>>,
    totals: Totals,
    /// The classes in use in the order of their keys.
    ranks: Ranks,
    ranks_changed: bool,
    /// Row keys in order.
    row_keys: Arc<Vec<Scalar>>,
    /// For each row the count of each class, and their total.
    rows: Vec<Row>,
}

impl JointTable {
    pub(crate) fn build(index: &Structured) -> Option<Arc<Self>> {
        // The two fields are joined by ID in Rust.
        Arc::into_inner(JointCounts::build(index)?)
            .and_then(Self::load)
            .map(Arc::new)
    }

    fn load(counts: JointCounts) -> Option<Self> {
        let mut rows = vec![[0; ROW_WORDS]; counts.rows.len()];
        let loaded = makoto_6kasumi_5joint_load(
            &counts.rows.as_flattened().into(),
            &mut rows.as_mut_slice().into(),
        );
        let classes = counts.columns.len();
        (loaded != 0).then(|| Self {
            filter: counts.filter,
            group: counts.group,
            positions: counts.positions,
            filter_kind: counts.filter_kind,
            group_kind: counts.group_kind,
            // A new table has its classes in the order of their keys.
            ranks: std::array::from_fn(|k| if k < classes { k as u8 } else { VACANT }),
            ranks_changed: false,
            classes: counts.columns,
            totals: counts.column_totals,
            row_keys: counts.row_keys,
            rows,
        })
    }

    /// Whether to build a table after a batch. See the reference.
    pub(crate) fn should_build(old: usize, new: usize, changes: usize) -> bool {
        inline::makoto_6kasumi_5joint_rebuild(old as u64, new as u64, changes as u64)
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
        if let (Some((old_row, old_class)), Some((new_row, new_class))) = (before, after)
            && old_row == new_row
        {
            let row = Lookup::new(old_row, current.filter_kind)?;
            let old = Lookup::new(old_class, current.group_kind)?;
            let new = Lookup::new(new_class, current.group_kind)?;
            if let Ok(row) = current.row(&row)
                && let Some(from) = current.class(&old)
                && let Some(to) = current.class(&new)
                && current.shift(row, from, to)
            {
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

    fn class(&self, key: &Lookup<'_>) -> Option<usize> {
        self.classes.iter().position(|c| key.compare(c).is_eq())
    }

    fn row(&self, key: &Lookup<'_>) -> std::result::Result<usize, usize> {
        self.row_keys.binary_search_by(|k| key.compare(k).reverse())
    }

    /// Move a document to another class of its row, if there is one.
    fn shift(&mut self, row: usize, from: usize, to: usize) -> bool {
        let table = &mut self.rows.as_mut_slice().into();
        let (row_word, from_word, to_word) = (row as u64, from as u64, to as u64);
        makoto_6kasumi_5joint_shift(table, &mut self.totals, row_word, from_word, to_word) != 0
            // The classes in use change.
            || self.remove(row, from) != 0 && self.add(row, to)
    }

    fn add(&mut self, row: usize, class: usize) -> bool {
        let rank = if self.totals[class] == 0 {
            let key = &self.classes[class];
            let before = |&&c: &&u8| c < VACANT && self.classes[usize::from(c)] < *key;
            self.ranks.iter().take_while(before).count()
        } else {
            0
        };
        let done = makoto_6kasumi_5joint_add(
            &mut self.rows.as_mut_slice().into(),
            &mut self.totals,
            &mut self.ranks,
            row as u64,
            class as u64,
            rank as u64,
        );
        self.ranks_changed |= done & RANKED != 0;
        done & DONE != 0
    }

    /// Remove a document. Zero if the table has none there.
    fn remove(&mut self, row: usize, class: usize) -> u8 {
        let done = makoto_6kasumi_5joint_remove(
            &mut self.rows.as_mut_slice().into(),
            &mut self.totals,
            &mut self.ranks,
            row as u64,
            class as u64,
        );
        self.ranks_changed |= done & RANKED != 0;
        done
    }

    fn change(
        &mut self,
        filter: Option<&Value>,
        group: Option<&Value>,
        insert: bool,
    ) -> Result<bool> {
        let filter = Lookup::new(filter, self.filter_kind)?;
        let group = Lookup::new(group, self.group_kind)?;
        let class = if let Some(class) = self.class(&group) {
            class
        } else if !insert {
            return Ok(false);
        } else {
            let Some(group) = group.into_small_key() else {
                return Ok(false);
            };
            let known = self.classes.len();
            let class = makoto_6kasumi_5joint_place(&self.totals, known as u64) as usize;
            if class >= MAX_CLASSIFIED_VALUES {
                return Ok(false);
            }
            let classes = Arc::make_mut(&mut self.classes);
            if class < known {
                classes[class] = group;
            } else {
                classes.push(group);
            }
            class
        };
        let row = match self.row(&filter) {
            Ok(row) => row,
            Err(row) if insert && self.row_keys.len() < MAX_ROWS => {
                let Some(key) = filter.into_small_key() else {
                    return Ok(false);
                };
                // Grow the copy of a private generation by one row, as Rust does.
                let keys = Arc::make_mut(&mut self.row_keys);
                keys.reserve_exact(1);
                keys.insert(row, key);
                self.rows.reserve_exact(1);
                self.rows.push([0; ROW_WORDS]);
                let table = &mut self.rows.as_mut_slice().into();
                if makoto_6kasumi_5joint_open(table, row as u64) == 0 {
                    return Ok(false);
                }
                row
            }
            _ => return Ok(false),
        };
        if insert {
            return Ok(self.add(row, class));
        }
        let done = self.remove(row, class);
        if done & EMPTY != 0 {
            let table = &mut self.rows.as_mut_slice().into();
            if makoto_6kasumi_5joint_close(table, row as u64) == 0 {
                return Ok(false);
            }
            self.rows.pop();
            Arc::make_mut(&mut self.row_keys).remove(row);
        }
        Ok(done & DONE != 0)
    }

    /// Whether the ranks give the published dictionary of the groups, after a
    /// batch that changed the classes in use.
    pub(crate) fn bind_order(&mut self, fields: &BTreeMap<String, FieldIndex>) -> bool {
        if !self.ranks_changed {
            return true;
        }
        self.ranks_changed = false;
        let group = &fields[self.group.as_ref()];
        let ranked = self.ranks.iter().take_while(|&&c| c < VACANT);
        self.row_keys.len() == fields[self.filter.as_ref()].entries.len()
            && ranked.clone().count() == group.entries.len()
            && ranked
                .zip(group.entries.keys())
                .all(|(&c, key)| self.classes[usize::from(c)] == *key)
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
            (&self.filter, self.filter_kind, self.row_keys.len())
        } else if group == self.filter.as_ref() {
            (&self.group, self.group_kind, self.classes.len())
        } else {
            return Ok(None);
        };
        let (positive, complement) = match filter {
            Node::Not(child) => (child.as_ref(), true),
            _ => (filter, false),
        };
        let mut mask = 0u64;
        // Repeated and normalized-equivalent keys share a bit.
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
                    self.row(&key).ok()
                } else {
                    self.class(&key)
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
        // A copy for the loops, since the closure keeps its word in memory.
        let mut mask = if complement {
            inline::makoto_6kasumi_5joint_others(mask, size as u64)
        } else {
            mask
        };
        let field = &index.fields[group];
        let mut bins = [0; MAX_ROWS];
        let matched = if by_row {
            // Local words stay in registers between the checks.
            let [mut s0, mut s1, mut s2, mut s3] = [0; 4];
            let [mut s4, mut s5, mut s6, mut s7, mut s8] = [0; 5];
            while mask != 0 {
                cancellation.check()?;
                let row = inline::makoto_6kasumi_5joint_highest(mask) as usize;
                let [c0, c1, c2, c3, c4, c5, c6, c7, c8] = self.rows[row];
                mask = inline::makoto_6kasumi_5joint_fold_row(
                    mask, c0 as u64, c1 as u64, c2 as u64, c3 as u64, c4 as u64, c5 as u64,
                    c6 as u64, c7 as u64, c8 as u64, &mut s0, &mut s1, &mut s2, &mut s3, &mut s4,
                    &mut s5, &mut s6, &mut s7, &mut s8,
                );
            }
            let sums = [s0, s1, s2, s3, s4, s5, s6, s7, s8];
            let used = field.entries.len() as u64;
            makoto_6kasumi_5joint_settle(&sums, &self.ranks, used, &mut bins) as usize
        } else {
            let table = Lent::from(self.rows.as_slice());
            let mut matched = 0;
            while mask != 0 {
                cancellation.check()?;
                mask = makoto_6kasumi_5joint_fold_class(
                    &table,
                    &self.totals,
                    mask,
                    &mut bins,
                    &mut matched,
                );
            }
            matched
        };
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
