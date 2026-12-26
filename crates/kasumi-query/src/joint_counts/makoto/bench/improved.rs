//! The table of the port with safe Rust in place of every compiled function: a
//! total beside each row, ranks, and loops over whole rows of a fixed size. The
//! measurements against it show what the layout gives without Makoto.
use super::super::super::tests::{FILTER, GROUP};
use super::super::*;

#[derive(Clone)]
pub(super) struct SafeTable(JointTable);

impl SafeTable {
    pub(super) fn build(index: &Structured) -> Option<Arc<Self>> {
        JointTable::build(index).map(|table| Arc::new(Self((*table).clone())))
    }

    pub(super) fn bind_order(&mut self, fields: &BTreeMap<String, FieldIndex>) -> bool {
        self.0.bind_order(fields)
    }

    pub(super) fn update(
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
            let kept = &mut current.0;
            let row = Lookup::new(old_row, kept.filter_kind)?;
            let old = Lookup::new(old_class, kept.group_kind)?;
            let new = Lookup::new(new_class, kept.group_kind)?;
            if let Ok(row) = kept.row(&row)
                && let Some(from) = kept.class(&old)
                && let Some(to) = kept.class(&new)
                && kept.rows[row][from] > 0
            {
                if kept.totals[from] > 1 && kept.totals[to] > 0 {
                    let counts = &mut kept.rows[row];
                    counts[from] -= 1;
                    counts[to] += 1;
                    kept.totals[from] -= 1;
                    kept.totals[to] += 1;
                } else {
                    // The classes in use change.
                    current.remove(row, from);
                    current.add(row, to);
                }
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

    fn change(
        &mut self,
        filter: Option<&Value>,
        group: Option<&Value>,
        insert: bool,
    ) -> Result<bool> {
        let table = &mut self.0;
        let filter = Lookup::new(filter, table.filter_kind)?;
        let group = Lookup::new(group, table.group_kind)?;
        let class = if let Some(class) = table.class(&group) {
            class
        } else if !insert {
            return Ok(false);
        } else {
            let Some(group) = group.into_small_key() else {
                return Ok(false);
            };
            if table.classes.len() < MAX_CLASSIFIED_VALUES {
                Arc::make_mut(&mut table.classes).push(group);
                table.classes.len() - 1
            } else if let Some(class) = table.totals.iter().position(|&total| total == 0) {
                Arc::make_mut(&mut table.classes)[class] = group;
                class
            } else {
                return Ok(false);
            }
        };
        let row = match table.row(&filter) {
            Ok(row) => row,
            Err(row) if insert && table.rows.len() < MAX_ROWS => {
                let Some(key) = filter.into_small_key() else {
                    return Ok(false);
                };
                let keys = Arc::make_mut(&mut table.row_keys);
                keys.reserve_exact(1);
                keys.insert(row, key);
                table.rows.reserve_exact(1);
                table.rows.insert(row, [0; ROW_WORDS]);
                row
            }
            _ => return Ok(false),
        };
        if insert {
            self.add(row, class);
            return Ok(true);
        }
        if table.rows[row][class] == 0 {
            return Ok(false);
        }
        self.remove(row, class);
        let table = &mut self.0;
        if table.rows[row][MAX_CLASSIFIED_VALUES] == 0 {
            table.rows.remove(row);
            Arc::make_mut(&mut table.row_keys).remove(row);
        }
        Ok(true)
    }

    fn add(&mut self, row: usize, class: usize) {
        let table = &mut self.0;
        if table.totals[class] == 0 {
            let used = table.ranks.iter().take_while(|&&c| c < VACANT).count();
            let key = &table.classes[class];
            let before = |&&c: &&u8| table.classes[usize::from(c)] < *key;
            let rank = table.ranks[..used].iter().take_while(before).count();
            table.ranks.copy_within(rank..used, rank + 1);
            table.ranks[rank] = class as u8;
            table.ranks_changed = true;
        }
        table.totals[class] += 1;
        let counts = &mut table.rows[row];
        counts[class] += 1;
        counts[MAX_CLASSIFIED_VALUES] += 1;
    }

    /// Take out a document that the table has.
    fn remove(&mut self, row: usize, class: usize) {
        let table = &mut self.0;
        let counts = &mut table.rows[row];
        counts[class] -= 1;
        counts[MAX_CLASSIFIED_VALUES] -= 1;
        table.totals[class] -= 1;
        if table.totals[class] == 0
            && let Some(rank) = table.ranks.iter().position(|&c| usize::from(c) == class)
        {
            table.ranks.copy_within(rank + 1.., rank);
            table.ranks[MAX_CLASSIFIED_VALUES - 1] = VACANT;
            table.ranks_changed = true;
        }
    }

    /// The rows or classes of a filter as in the port, then the sums in Rust.
    pub(super) fn counts<'a>(
        &self,
        index: &'a Structured,
        filter: &Node<'_>,
        groups: &[String],
        cap: usize,
        cancellation: &QueryCancellation,
    ) -> Result<Option<KnownCounts<'a>>> {
        let table = &self.0;
        let [group] = groups else { return Ok(None) };
        let by_row = group == table.group.as_ref();
        let (axis, kind, size) = if by_row {
            (&table.filter, table.filter_kind, table.row_keys.len())
        } else if group == table.filter.as_ref() {
            (&table.group, table.group_kind, table.classes.len())
        } else {
            return Ok(None);
        };
        let (positive, complement) = match filter {
            Node::Not(child) => (child.as_ref(), true),
            _ => (filter, false),
        };
        let mut mask = 0u64;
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
                    table.row(&key).ok()
                } else {
                    table.class(&key)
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
        let matched = if by_row {
            let sums = Self::rows(&table.rows, mask, cancellation)?;
            let used = field.entries.len();
            for (bin, &class) in bins[..used].iter_mut().zip(&table.ranks) {
                *bin = sums[usize::from(class)];
            }
            sums[MAX_CLASSIFIED_VALUES]
        } else {
            let mut matched = 0;
            while mask != 0 {
                cancellation.check()?;
                let class = mask.trailing_zeros() as usize % MAX_CLASSIFIED_VALUES;
                mask &= mask - 1;
                for (bin, row) in bins.iter_mut().zip(&table.rows) {
                    *bin += row[class];
                }
                matched += table.totals[class];
            }
            matched
        };
        if complement {
            check_size(index.ids.len() - matched, cap)?;
        }
        check_size(matched, cap)?;
        Ok(Some(KnownCounts {
            field,
            matched,
            bins,
        }))
    }

    /// In a function of its own the nine sums stay in registers between checks.
    #[inline(never)]
    fn rows(rows: &[Row], mut mask: u64, cancellation: &QueryCancellation) -> Result<Row> {
        let mut sums = [0usize; ROW_WORDS];
        while mask != 0 {
            let row = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            cancellation.check()?;
            let counts = &rows[row];
            sums = std::array::from_fn(|c| sums[c].wrapping_add(counts[c]));
        }
        Ok(sums)
    }
}

/// The three forms give the same sums and stay equal under the same changes.
#[test]
fn improved_table_agrees_with_both_forms() {
    use crate::structured::plan;
    use serde_json::json;
    let indexes = super::super::tests::indexes(9, 7);
    let index = &indexes.collections["docs"].structured;
    let mut safe = SafeTable::build(index);
    let mut port = JointTable::build(index);
    let key = |i: usize| json!(format!("row-{i:03}"));
    let class = |i: usize| json!(format!("class-{i}"));
    for i in 0..400 {
        // Rows and classes come, go and change places.
        let (row, other) = (key(i * 5 % 13), key(i * 7 % 13));
        let (from, to) = (class(i % 9), class(i / 3 % 9));
        for (before, after) in [
            (None, Some((Some(&row), Some(&from)))),
            (
                Some((Some(&row), Some(&from))),
                Some((Some(&row), Some(&to))),
            ),
            (
                Some((Some(&row), Some(&to))),
                Some((Some(&other), Some(&to))),
            ),
            (Some((Some(&other), Some(&to))), None),
        ] {
            SafeTable::update(&mut safe, before, after).unwrap();
            JointTable::update(&mut port, before, after).unwrap();
            assert_eq!(safe.is_some(), port.is_some());
            let (Some(safe), Some(port)) = (&safe, &port) else {
                safe = SafeTable::build(index);
                port = JointTable::build(index);
                break;
            };
            assert_eq!(safe.0.rows, port.rows);
            assert_eq!(safe.0.totals, port.totals);
            assert_eq!(safe.0.ranks, port.ranks);
            assert_eq!(safe.0.classes, port.classes);
            assert_eq!(safe.0.row_keys, port.row_keys);
        }
    }
    let safe = SafeTable::build(index).unwrap();
    let port = JointTable::build(index).unwrap();
    for (filter, group) in [
        (
            json!({FILTER: {"in": [key(0), key(3), key(8), "none"]}}),
            GROUP,
        ),
        (json!({"not": {FILTER: {"eq": key(3)}}}), GROUP),
        (json!({GROUP: {"in": [class(0), class(6)]}}), FILTER),
        (json!({"not": {GROUP: {"eq": class(2)}}}), FILTER),
    ] {
        let filter = serde_json::from_value(filter).unwrap();
        let (node, groups) = (plan(&filter).unwrap(), [group.to_owned()]);
        let token = QueryCancellation::default();
        let ours = safe.counts(index, &node, &groups, usize::MAX, &token);
        let ports = port.counts(index, &node, &groups, usize::MAX, &token);
        let (ours, ports) = (ours.unwrap().unwrap(), ports.unwrap().unwrap());
        assert_eq!((ours.matched, ours.bins), (ports.matched, ports.bins));
    }
}
