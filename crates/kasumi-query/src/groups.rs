//! Order and limit for aggregate queries.
//!
//! A sort key of an aggregate query is a JSON Pointer into each returned entry
//! `{"group": {...}, "values": {...}}`: `/group` followed by one of the
//! `group_by` paths, or `/values/<aggregate>`. Group fields order as scalars do
//! (absent, null, booleans, numbers, strings). Values order by what the entry
//! returns, numerically even for decimal fields, with null first. Ties fall
//! back to the group key in ascending order, so every order is total.
//!
//! When no key is an aggregate value, a group's place is known as soon as its
//! first document is read. A map ordered by rank then keeps only the best
//! `limit` groups: a new group that ranks after every kept one while the map
//! is full is never needed, and the worst kept group goes when a better one
//! arrives. The worst kept rank only ever improves, so an evicted group can
//! never qualify again, and a group of the final result is never evicted, so
//! it misses none of its documents. Documents of groups that are not kept
//! still have their undeclared numeric inputs checked, so a limit never hides
//! an error the same query reports without one.
use crate::scalar::{Scalar, invalid, validate_pointer};
use kasumi_types::{Direction, QueryRequest, Result};
use std::cmp::Ordering;

/// One part of a group's key, compared in its sort direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Directed {
    pub(crate) value: Scalar,
    pub(crate) descending: bool,
}

impl Ord for Directed {
    fn cmp(&self, other: &Self) -> Ordering {
        // Directions match at each key position in a query. Ordering the
        // direction too keeps comparisons total for any two Directed values.
        self.descending.cmp(&other.descending).then_with(|| {
            if self.descending {
                other.value.cmp(&self.value)
            } else {
                self.value.cmp(&other.value)
            }
        })
    }
}
impl PartialOrd for Directed {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What one sort key of an aggregate query compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupSort {
    /// A group field, by its position in `group_by`.
    Group(usize),
    /// An aggregate value, by its position among the aggregates.
    Value(usize),
}

/// The resolved `sort` and `limit` of an aggregate query.
#[derive(Debug)]
pub(crate) struct GroupOrder {
    /// Sort keys in order, each with whether it descends.
    pub(crate) keys: Vec<(GroupSort, bool)>,
    /// The parts of a group's map key: `group_by` positions in rank order, each
    /// with whether it descends. A permutation of every `group_by` position.
    pub(crate) layout: Vec<(usize, bool)>,
    /// Where each `group_by` position sits in `layout`.
    pub(crate) slot: Vec<usize>,
    /// Groups returned at most.
    pub(crate) limit: Option<usize>,
}

impl GroupOrder {
    pub(crate) fn new(request: &QueryRequest) -> Result<Self> {
        let mut keys = Vec::with_capacity(request.sort.len());
        for sort in &request.sort {
            keys.push((
                resolve(&sort.field, request)?,
                sort.direction == Direction::Desc,
            ));
        }
        let mut layout: Vec<(usize, bool)> = Vec::with_capacity(request.group_by.len());
        if keys
            .iter()
            .all(|(key, _)| matches!(key, GroupSort::Group(_)))
        {
            // A field sorted twice ranks by its first key alone; ties then
            // order by the remaining fields in group_by order, ascending.
            for (key, descending) in &keys {
                if let GroupSort::Group(position) = *key
                    && !layout.iter().any(|(placed, _)| *placed == position)
                {
                    layout.push((position, *descending));
                }
            }
        }
        for position in 0..request.group_by.len() {
            if !layout.iter().any(|(placed, _)| *placed == position) {
                layout.push((position, false));
            }
        }
        let mut slot = vec![0; layout.len()];
        for (index, (position, _)) in layout.iter().enumerate() {
            slot[*position] = index;
        }
        Ok(Self {
            keys,
            layout,
            slot,
            limit: request.limit,
        })
    }

    /// Whether the map order of groups is the result order, so no value has
    /// to be compared and a limit can bound the groups kept while reading.
    pub(crate) fn by_key(&self) -> bool {
        self.keys
            .iter()
            .all(|(key, _)| matches!(key, GroupSort::Group(_)))
    }
}

fn resolve(field: &str, request: &QueryRequest) -> Result<GroupSort> {
    if let Some(path) = field.strip_prefix("/group")
        && path.starts_with('/')
    {
        // The pointer limits apply to the group_by path after the prefix.
        validate_pointer(path)?;
        return match request.group_by.iter().position(|group| group == path) {
            Some(position) => Ok(GroupSort::Group(position)),
            None => Err(invalid(format!(
                "sort key `{field}` names no group_by field; sort by a group field as /group followed by its group_by path{}",
                example_group(request)
            ))),
        };
    }
    validate_pointer(field)?;
    if let Some(token) = field.strip_prefix("/values/")
        && !token.contains('/')
    {
        let alias = token.replace("~1", "/").replace("~0", "~");
        return match request.aggregate.keys().position(|name| *name == alias) {
            Some(position) => Ok(GroupSort::Value(position)),
            None => Err(invalid(format!(
                "sort key `{field}` names no aggregate; sort by an aggregate as /values/<name>{}",
                example_value(request)
            ))),
        };
    }
    Err(invalid(format!(
        "aggregate queries sort by their returned entries, /group/<group_by field> or /values/<aggregate name>, not `{field}`{}",
        example_value(request)
    )))
}

fn escape(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

fn example_value(request: &QueryRequest) -> String {
    request
        .aggregate
        .keys()
        .next()
        .map(|name| format!(", e.g. \"-/values/{}\"", escape(name)))
        .unwrap_or_default()
}

fn example_group(request: &QueryRequest) -> String {
    request
        .group_by
        .first()
        .map(|path| format!(", e.g. \"/group{path}\""))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasumi_types::Aggregation;

    fn query() -> QueryRequest {
        QueryRequest::new("docs")
            .group_by(["/region", "/customer/tier"])
            .aggregate("n", Aggregation::count())
            .aggregate("a/b~c", Aggregation::sum("/amount"))
    }

    #[test]
    fn sort_keys_resolve_to_group_fields_and_escaped_aggregate_names() {
        let order = GroupOrder::new(
            &query()
                .sort_desc("/values/a~1b~0c")
                .sort_asc("/group/customer/tier"),
        )
        .unwrap();
        assert_eq!(
            order.keys,
            vec![(GroupSort::Value(0), true), (GroupSort::Group(1), false)]
        );
        assert!(!order.by_key());
        // Value orders keep groups in group key order for their ties.
        assert_eq!(order.layout, vec![(0, false), (1, false)]);
    }

    #[test]
    fn group_orders_lay_out_sorted_fields_first_and_repeat_none() {
        let order = GroupOrder::new(
            &query()
                .sort_desc("/group/customer/tier")
                .sort_asc("/group/customer/tier"),
        )
        .unwrap();
        assert!(order.by_key());
        assert_eq!(order.layout, vec![(1, true), (0, false)]);
        assert_eq!(order.slot, vec![1, 0]);
    }

    #[test]
    fn other_sort_keys_are_rejected_with_the_accepted_forms() {
        for (field, message) in [
            ("/region", "\"-/values/a~1b~0c\""),
            ("/group/amount", "\"/group/region\""),
            ("/group", "/values/<aggregate name>"),
            ("/values/missing", "names no aggregate"),
            ("/values/a/b~0c", "/values/<aggregate name>"),
            ("/values/~2", "escape"),
        ] {
            let error = GroupOrder::new(&query().sort_asc(field)).unwrap_err();
            assert!(error.message.contains(message), "{field}: {error:?}");
        }
    }

    #[test]
    fn group_fields_of_the_longest_pointer_are_sort_keys() {
        let path = format!("/{}", "a".repeat(1023));
        let request = QueryRequest::new("docs")
            .group_by([path.clone()])
            .aggregate("n", Aggregation::count());
        let order = GroupOrder::new(&request.clone().sort_desc(format!("/group{path}"))).unwrap();
        assert_eq!(order.keys, vec![(GroupSort::Group(0), true)]);
        let longer = format!("/group/{}", "a".repeat(1024));
        let error = GroupOrder::new(&request.sort_asc(longer)).unwrap_err();
        assert!(error.message.contains("at most 1024 bytes"), "{error:?}");
    }

    #[test]
    fn directed_parts_reverse_only_descending_comparisons() {
        let part = |value: bool, descending| Directed {
            value: Scalar::Boolean(value),
            descending,
        };
        assert!(part(false, false) < part(true, false));
        assert!(part(false, true) > part(true, true));
        let ascending = part(true, false);
        let descending = part(true, true);
        assert_eq!(
            ascending.cmp(&descending),
            descending.cmp(&ascending).reverse()
        );
    }
}
