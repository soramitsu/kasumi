//! Added by the checker of milestone 56 to private copies only. It opens the two
//! places where the feature replaces Rust: `collect_groups` and `rank_groups`.
use crate::group_counts::probe_collect;
use crate::groups::{Directed, GroupOrder};
use crate::scalar::Scalar;
use crate::structured::{FieldIndex, IdSet, Posting, posting_pairs};
use crate::*;
use kasumi_types::{Limits, QueryRequest, ScalarType};

pub struct Field {
    pub(crate) field: FieldIndex,
    pub(crate) ids: IdSet,
}
impl Field {
    /// Postings of the given lengths under the given ascending keys.
    pub fn new(counts: &[usize], key: impl Fn(usize) -> String, stale: usize, matched: usize) -> Self {
        // Postings of one length share a set, so large fields stay small.
        let mut sets: BTreeMap<usize, IdSet> = BTreeMap::new();
        for &count in counts {
            sets.entry(count).or_insert_with(|| (0..count).map(|id| format!("{id:06}")).collect());
        }
        let entries = counts.iter().enumerate().map(|(i, count)| {
            (Scalar::String(key(i).into()), Posting::from_set(&sets[count]))
        });
        let field = FieldIndex {
            kind: ScalarType::String,
            share_strings: false,
            max_posting_len: counts.iter().max().unwrap() + stale,
            equal_pairs: counts.iter().map(|&count| posting_pairs(count)).sum(),
            entries: entries.collect(),
            present: IdSet::new(),
        };
        Self { field, ids: (0..matched).map(|id| format!("{id:06}")).collect() }
    }
}

pub struct Order {
    pub(crate) order: GroupOrder,
    pub(crate) request: QueryRequest,
}
impl Order {
    pub fn new(request: QueryRequest) -> Self {
        Self { order: GroupOrder::new(&request).unwrap(), request }
    }
}

type Map = BTreeMap<Vec<Directed>, Vec<Accumulator>>;
#[derive(Clone)]
pub struct Groups(pub(crate) Map);
impl Groups {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn rows(&self) -> Vec<(String, String)> {
        self.0.iter().map(|(k, v)| (format!("{k:?}"), format!("{:?}", v.iter().map(number).collect::<Vec<_>>()))).collect()
    }
    /// Groups of one or two fields with a count, and a second count.
    pub fn new(counts: &[u64], others: &[u64], fields: usize, order: &Order) -> Self {
        let part = |value: usize, slot: usize| Directed {
            value: Scalar::String(format!("{value:06}").into()),
            descending: order.order.layout[slot].1,
        };
        Self(counts.iter().zip(others).enumerate().map(|(i, (&n, &m))| {
            let key = if fields == 1 { vec![part(i, 0)] } else { vec![part(i / 7, 0), part(i % 7, 1)] };
            let values = order.request.aggregate.keys().map(|name| {
                Accumulator::Count(if name == "n" { n } else { m })
            });
            (key, values.collect())
        }).collect())
    }
}
fn number(value: &Accumulator) -> u64 {
    match value { Accumulator::Count(n) => *n, _ => u64::MAX }
}

pub fn collect<W: QueryWorkspace>(
    field: &Field, order: &Order, charge: bool, limits: &Limits, token: &QueryCancellation, memory: &mut QueryMemory<W>,
) -> Result<(Groups, usize)> {
    let mut admission = GroupAdmission { keep: None, check_returned: charge, returned: 0 };
    let aggregates: Vec<&Aggregation> = order.request.aggregate.values().collect();
    let groups = probe_collect(&field.field, &mut admission, &order.order, &aggregates, &field.ids, limits, token, memory)?;
    Ok((Groups(groups), admission.returned))
}

pub fn rank<W: QueryWorkspace>(
    groups: Groups, order: &Order, token: &QueryCancellation, memory: &mut QueryMemory<W>,
) -> Result<(usize, Vec<usize>, u64)> {
    let aggregates: Vec<&Aggregation> = order.request.aggregate.values().collect();
    rank_groups(groups.0, &aggregates, &order.order, token, memory).map(|(e, c, a)| (e.len(), c, a))
}
impl Field {
    /// Read every entry, as a scan does.
    pub fn touch(&self) -> u64 {
        self.field.entries.iter().map(|(_, posting)| posting.len() as u64).sum()
    }
}

/// Sets of the first ids, by their size. Every copy of the crate takes them from here.
pub type Sets = BTreeMap<usize, imbl::OrdSet<std::sync::Arc<str>>>;
impl Field {
    /// Like `new` with sets that all fields of a process share.
    pub fn shared(counts: &[usize], key: impl Fn(usize) -> String, sets: &Sets) -> Self {
        let entries = counts.iter().enumerate().map(|(i, count)| {
            (Scalar::String(key(i).into()), Posting::from_set(&sets[count]))
        });
        let field = FieldIndex {
            kind: ScalarType::String,
            share_strings: false,
            max_posting_len: *counts.iter().max().unwrap(),
            equal_pairs: counts.iter().map(|&count| posting_pairs(count)).sum(),
            entries: entries.collect(),
            present: IdSet::new(),
        };
        Self { field, ids: sets[&counts.iter().sum()].clone() }
    }
}
