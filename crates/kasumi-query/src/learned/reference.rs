//! The Rust implementation of one field, its predictions and windows. Tests
//! and paired benchmarks compare it with the Makoto one. An index keeps the
//! implementation that was selected when its model started.
use super::{EXCEPTIONS, Interval, LEAVES, Model, Prediction, field, number};
use crate::{
    paired_bench::Learned,
    structured::{Node, Test},
};
use std::ops::Bound;

pub(super) const MIN_ROWS: usize = 256;

// Use plain Rust, not the generated functions behind `Interval`.
pub(super) fn union(a: Interval, b: Interval) -> Interval {
    Interval {
        lo: a.lo.min(b.lo),
        hi: a.hi.max(b.hi),
    }
}
pub(super) fn span(r: Interval) -> u32 {
    r.hi.saturating_sub(r.lo)
}
pub(super) fn overlaps(a: Interval, b: Interval) -> bool {
    a.lo.max(b.lo) <= a.hi.min(b.hi)
}
pub(super) fn distance(r: Interval, id: u32) -> u32 {
    if r.lo > r.hi {
        0
    } else {
        id.abs_diff(id.clamp(r.lo, r.hi))
    }
}
pub(super) fn outlier(r: Interval, id: u32) -> bool {
    let distance = distance(r, id);
    distance > 4096 && u64::from(distance) > 4 * u64::from(span(r))
}

pub(super) fn domain(test: &Test<'_>) -> Option<Interval> {
    match test {
        Test::Eq(v) => Some(Interval::point(number(v)?)),
        Test::Range { lower, upper } => Some(Interval {
            lo: match lower {
                Bound::Unbounded => 0,
                Bound::Included(v) => number(v)?,
                Bound::Excluded(v) => number(v)?.checked_add(1)?,
            },
            hi: match upper {
                Bound::Unbounded => u32::MAX,
                Bound::Included(v) => number(v)?,
                Bound::Excluded(v) => number(v)?.checked_sub(1)?,
            },
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Leaf {
    pub(super) values: Interval,
    pub(super) ids: Interval,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Field {
    pub(super) leaves: Vec<Leaf>,
    pub(super) exceptions: Vec<(u32, u32)>,
}

impl Field {
    // Keep leaves ordered by value. At capacity merge the neighboring pair
    // with smallest combined ID span. Merges can only widen coverage.
    pub(super) fn fit(&mut self, x: u32, id: u32) {
        let leaves = &mut self.leaves;
        let at = leaves.partition_point(|leaf| leaf.values.hi < x);
        if let Some(leaf) = leaves.get_mut(at).filter(|leaf| leaf.values.lo <= x) {
            // An isolated backfill can destroy an otherwise tight prediction.
            // A full exception list simply forces growth of the interval.
            if self.exceptions.len() < EXCEPTIONS && outlier(leaf.ids, id) {
                self.exceptions.push((x, id));
            } else {
                leaf.ids = union(leaf.ids, Interval::point(id));
            }
            return;
        }
        leaves.insert(
            at,
            Leaf {
                values: Interval::point(x),
                ids: Interval::point(id),
            },
        );
        if leaves.len() > LEAVES {
            let at = (0..LEAVES)
                .min_by_key(|&i| span(union(leaves[i].ids, leaves[i + 1].ids)))
                .expect("at least two leaves");
            let right = leaves.remove(at + 1);
            let left = &mut leaves[at];
            left.values = union(left.values, right.values);
            left.ids = union(left.ids, right.ids);
        }
    }

    pub(super) fn predict(&self, values: Interval) -> Option<Interval> {
        self.leaves
            .iter()
            .filter(|leaf| overlaps(leaf.values, values))
            .map(|leaf| leaf.ids)
            .reduce(union)
    }

    // Sort the main range and disjoint exception singletons, including
    // stale observations, in primary ID order. Deduplicate repeated updates.
    pub(super) fn windows(
        &self,
        values: Interval,
        main: Option<Interval>,
    ) -> impl Iterator<Item = Interval> + use<> {
        let mut all = [Interval::point(0); EXCEPTIONS + 1];
        let mut used = 0;
        if let Some(range) = main {
            all[0] = range;
            used = 1;
        }
        for &(value, id) in &self.exceptions {
            if overlaps(values, Interval::point(value))
                && !all[..used].iter().any(|&r| distance(r, id) == 0)
            {
                all[used] = Interval::point(id);
                used += 1;
            }
        }
        all[..used].sort_unstable_by_key(|r| r.lo);
        all.into_iter().take(used)
    }
}

enum Windows<'a, R> {
    Makoto(field::Windows<'a>),
    Rust(R),
}

impl<R: Iterator<Item = Interval>> Iterator for Windows<'_, R> {
    type Item = Interval;

    #[inline]
    fn next(&mut self) -> Option<Interval> {
        match self {
            Self::Makoto(windows) => windows.next(),
            Self::Rust(windows) => windows.next(),
        }
    }
}

/// The state of a field in a test build.
#[allow(
    clippy::large_enum_variant,
    reason = "Keep the Makoto state inline, as it is without tests"
)]
#[derive(Clone, Debug)]
pub(super) enum State {
    Makoto(field::State),
    Rust(Field),
}

impl State {
    pub(super) fn new() -> Self {
        if Learned.use_rust() {
            Self::Rust(Field::default())
        } else {
            Self::Makoto(field::State::new())
        }
    }

    pub(super) fn is_rust(&self) -> bool {
        matches!(self, Self::Rust(_))
    }

    #[inline]
    pub(super) fn fit(&mut self, x: u32, id: u32) {
        match self {
            Self::Makoto(state) => state.fit(x, id),
            Self::Rust(field) => field.fit(x, id),
        }
    }

    #[inline]
    pub(super) fn predict(&self, values: Interval) -> Option<Interval> {
        match self {
            Self::Makoto(state) => state.predict(values),
            Self::Rust(field) => field.predict(values),
        }
    }

    #[inline]
    pub(super) fn windows<'a>(
        &self,
        values: Interval,
        main: Option<Interval>,
        ids: &'a mut [u32; EXCEPTIONS],
    ) -> impl Iterator<Item = Interval> + use<'a> {
        match self {
            Self::Makoto(state) => Windows::Makoto(state.windows(values, main, ids)),
            Self::Rust(field) => Windows::Rust(field.windows(values, main)),
        }
    }

    pub(super) fn leaves(&self) -> Vec<Leaf> {
        match self {
            Self::Makoto(state) => state
                .leaves()
                .into_iter()
                .map(|(values, ids)| Leaf { values, ids })
                .collect(),
            Self::Rust(field) => field.leaves.clone(),
        }
    }

    pub(super) fn exceptions(&self) -> Vec<(u32, u32)> {
        match self {
            Self::Makoto(state) => state.exceptions(),
            Self::Rust(field) => field.exceptions.clone(),
        }
    }

    pub(super) fn inline_bytes(&self) -> usize {
        match self {
            Self::Makoto(_) => size_of::<field::State>(),
            Self::Rust(_) => size_of::<Field>(),
        }
    }

    pub(super) fn heap_bytes(&self) -> usize {
        match self {
            Self::Makoto(_) => 0,
            Self::Rust(field) => {
                field.leaves.capacity() * size_of::<Leaf>()
                    + field.exceptions.capacity() * size_of::<(u32, u32)>()
            }
        }
    }
}

pub(super) fn plan<'a>(model: &'a Model, node: &Node<'_>, cap: usize) -> Option<Prediction<'a>> {
    // Keep admission independent of model quality and build history.
    if !(MIN_ROWS..=cap).contains(&model.rows) {
        return None;
    }
    let best = predict(model, node)?;
    if width(&best) > span(model.extent) / 2 {
        return None;
    }
    Some(best)
}

fn width(prediction: &Prediction<'_>) -> u32 {
    prediction.main.map_or(0, span)
}

fn predict<'a>(model: &'a Model, filter: &Node<'_>) -> Option<Prediction<'a>> {
    match filter {
        Node::Leaf { path, test } => {
            let values = domain(test)?;
            let field = &model.fields.iter().find(|f| f.path == *path)?.state;
            Some(Prediction {
                model,
                field,
                main: field.predict(values),
                values,
            })
        }
        // Any necessary conjunct supplies a superset. Never infer a
        // restriction from just one alternative or a negated condition.
        Node::And(nodes) => nodes
            .iter()
            .filter_map(|node| predict(model, node))
            .min_by_key(width),
        _ => None,
    }
}
