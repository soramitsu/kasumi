//! Time sums over selected rows and classes, single changes and complete
//! queries and writes with the table in Makoto and in Rust.
use super::super::tests::{Collections, changed, collection};
use super::tests::{axes, body, indexes};
use super::*;
use crate::{
    Limits, QueryIndexes, QueryRequest,
    paired_bench::{Joint, compare_inputs},
    source_test_utils::FixtureQueries,
    structured::plan,
};
use kasumi_types::{Aggregation, Filter};
use serde_json::json;
use std::{cell::RefCell, time::Instant};

mod improved;
use improved::SafeTable;

/// A table of each kind, as a library build has it.
#[derive(Clone)]
enum Kind {
    Makoto(Arc<JointTable>),
    Rust(Arc<JointCounts>),
    Safe(Arc<SafeTable>),
}

/// The port, the Rust table and the port's table in safe Rust.
fn kinds(index: &Structured) -> [Kind; 3] {
    [
        Kind::Makoto(JointTable::build(index).unwrap()),
        Kind::Rust(JointCounts::build(index).unwrap()),
        Kind::Safe(SafeTable::build(index).unwrap()),
    ]
}

/// Repeats so that a batch takes about a millisecond.
fn repeats(pass: impl Fn()) -> usize {
    let passes = (0..5).map(|_| {
        let start = Instant::now();
        pass();
        start.elapsed().as_nanos()
    });
    (1_000_000 / passes.min().unwrap().max(1)).max(1) as usize
}

const FILLS: [(usize, usize); 9] = [
    (3, 2),
    (8, 3),
    (9, 8),
    (16, 4),
    (16, 8),
    (32, 8),
    (48, 2),
    (64, 3),
    (64, 8),
];

/// Every table selects its rows and its classes with each kind of filter.
#[test]
#[ignore = "paired release-mode sums of a joint table"]
fn bench_makoto_joint_folds() {
    let cancellation = QueryCancellation::default();
    for (rows, classes) in FILLS {
        let indexes = indexes(rows, classes);
        let index = &indexes.collections["docs"].structured;
        let [row_path, class_path] = axes(index);
        let kinds = kinds(index);
        for (axis, path, grouped, size, name) in [
            ("rows", row_path, class_path, rows, "row-"),
            ("classes", class_path, row_path, classes, "class-"),
        ] {
            let keys = |n: usize| -> Vec<Value> {
                (0..n)
                    .map(|i| {
                        let i = i * size / n;
                        match axis {
                            "rows" => json!(format!("{name}{i:03}")),
                            _ => json!(format!("{name}{i}")),
                        }
                    })
                    .collect()
            };
            let mut shapes = vec![
                ("one", keys(1), false),
                ("two", keys(2), false),
                ("all", keys(size), false),
                ("not_one", keys(1), true),
            ];
            if size > 4 {
                shapes.push(("half", keys(size / 2), false));
                shapes.push(("not_half", keys(size / 2), true));
            }
            for (shape, keys, not) in shapes {
                let filter = match (keys.len(), not) {
                    (1, false) => json!({path: {"eq": keys[0]}}),
                    (_, false) => json!({path: {"in": keys}}),
                    _ => json!({"not": {path: {"in": keys}}}),
                };
                let filter: Filter = serde_json::from_value(filter).unwrap();
                let node = plan(&filter).unwrap();
                let groups = [grouped.to_owned()];
                let run = |kind: &Kind, node: &Node<'_>| {
                    let counts = match kind {
                        Kind::Makoto(table) => {
                            table.counts(index, node, &groups, usize::MAX, &cancellation)
                        }
                        Kind::Rust(table) => {
                            table.counts(index, node, &groups, usize::MAX, &cancellation)
                        }
                        Kind::Safe(table) => {
                            table.counts(index, node, &groups, usize::MAX, &cancellation)
                        }
                    };
                    let counts = counts.unwrap().unwrap();
                    (counts.matched, counts.bins[0], counts.bins[1])
                };
                let times = repeats(|| {
                    std::hint::black_box(run(&kinds[1], &node));
                });
                let times = times.min(20_000);
                for (kind, other) in [("fold", &kinds[1]), ("safe_fold", &kinds[2])] {
                    compare_inputs(
                        &format!("joint_{kind}_{axis}_{rows}x{classes}_{shape}"),
                        std::slice::from_ref(&node),
                        times,
                        [kinds[0].clone(), other.clone()],
                        run,
                    );
                }
            }
        }
    }
}

type Pair<'a> = Option<(Option<&'a Value>, Option<&'a Value>)>;

/// A table that this batch owns, or a published one that others hold.
enum State {
    Makoto(RefCell<Option<Arc<JointTable>>>),
    Rust(RefCell<Option<Arc<JointCounts>>>),
    Safe(RefCell<Option<Arc<SafeTable>>>),
}

impl State {
    /// The published table that others hold, or a copy of its own.
    fn new(kind: &Kind, shared: bool) -> Self {
        fn state<T: Clone>(table: &Arc<T>, shared: bool) -> RefCell<Option<Arc<T>>> {
            let own = || Arc::new(T::clone(table));
            RefCell::new(Some(if shared { table.clone() } else { own() }))
        }
        match kind {
            Kind::Makoto(table) => Self::Makoto(state(table, shared)),
            Kind::Rust(table) => Self::Rust(state(table, shared)),
            Kind::Safe(table) => Self::Safe(state(table, shared)),
        }
    }
}

type Fields = BTreeMap<String, FieldIndex>;

/// What the changes below need of a table.
trait Changing: Clone {
    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()>;
    fn bind(&mut self, fields: &Fields) -> bool;

    /// One change. A write starts from the published table, drops its own here
    /// and binds it to the next dictionaries. A batch keeps the table that it owns.
    #[inline(always)]
    fn once(
        table: &RefCell<Option<Arc<Self>>>,
        fields: Option<&Fields>,
        before: Pair<'_>,
        after: Pair<'_>,
    ) -> bool {
        if let Some(fields) = fields {
            let mut table = table.borrow().clone();
            Self::update(&mut table, before, after).unwrap();
            Arc::get_mut(table.as_mut().unwrap()).unwrap().bind(fields)
        } else {
            let mut table = table.borrow_mut();
            Self::update(&mut table, before, after).unwrap();
            table.is_some()
        }
    }
}

impl Changing for JointTable {
    #[inline(always)]
    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {
        Self::update(table, before, after)
    }

    #[inline(always)]
    fn bind(&mut self, fields: &Fields) -> bool {
        self.bind_order(fields)
    }
}

impl Changing for JointCounts {
    #[inline(always)]
    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {
        Self::update(table, before, after)
    }

    #[inline(always)]
    fn bind(&mut self, fields: &Fields) -> bool {
        self.bind_order(fields)
    }
}

impl Changing for SafeTable {
    #[inline(always)]
    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {
        Self::update(table, before, after)
    }

    #[inline(always)]
    fn bind(&mut self, fields: &Fields) -> bool {
        self.bind_order(fields)
    }
}

/// Single changes. A batch goes back and forth in its own table. A published
/// table is copied, changed and bound to the next dictionaries, like a write.
#[test]
#[ignore = "paired release-mode changes of a joint table"]
fn bench_makoto_joint_updates() {
    for (rows, classes) in [(3, 2), (8, 3), (32, 7), (63, 7)] {
        let data = super::tests::documents(rows, classes);
        let indexes = QueryIndexes::build_fixture(&data).unwrap();
        let index = &indexes.collections["docs"].structured;
        assert_eq!(axes(index)[0], super::super::tests::FILTER);
        let row = |i: usize| json!(format!("row-{i:03}"));
        let class = |i: usize| json!(format!("class-{i}"));
        let (first, last, middle) = (row(0), row(rows - 1), row(rows / 2));
        let (one, two, new_class) = (class(0), class(1), class(classes));
        let (new_first, new_last) = (json!("a"), json!("z"));
        let at = |r, c| Some((Some(r), Some(c)));
        let changes: [(&str, Vec<(Pair<'_>, Pair<'_>)>); 7] = [
            (
                "class",
                vec![
                    (at(&middle, &one), at(&middle, &two)),
                    (at(&middle, &two), at(&middle, &one)),
                ],
            ),
            (
                "row",
                vec![
                    (at(&first, &one), at(&last, &one)),
                    (at(&last, &one), at(&first, &one)),
                ],
            ),
            (
                "insert",
                vec![(None, at(&middle, &two)), (at(&middle, &two), None)],
            ),
            (
                "new_class",
                vec![
                    (None, at(&middle, &new_class)),
                    (at(&middle, &new_class), None),
                ],
            ),
            (
                "class_to_new",
                vec![
                    (at(&middle, &one), at(&middle, &new_class)),
                    (at(&middle, &new_class), at(&middle, &one)),
                ],
            ),
            (
                "new_first_row",
                vec![(None, at(&new_first, &one)), (at(&new_first, &one), None)],
            ),
            (
                "new_last_row",
                vec![(None, at(&new_last, &one)), (at(&new_last, &one), None)],
            ),
        ];
        let kinds = kinds(index);
        for (name, changes) in &changes {
            // The dictionaries after the first change.
            let (before, after) = changes[0];
            let id = before.map_or(4096, |(r, c)| {
                (0..data["docs"].documents.len())
                    .find(|&i| {
                        let body = body(i % rows, i / rows % classes);
                        (body.get("f/~"), body["attrs"].get("g/~")) == (r, c)
                    })
                    .unwrap()
            });
            let next = after.map(|(r, c)| json!({"f/~": r, "attrs": {"g/~": c}}));
            let next = changed(&indexes, &data, id, next).0;
            let fields = &next.collections["docs"].structured.fields;
            for shared in [false, true] {
                let run = |state: &State, &(before, after): &(Pair<'_>, Pair<'_>)| {
                    let fields = shared.then_some(fields);
                    match state {
                        State::Makoto(table) => JointTable::once(table, fields, before, after),
                        State::Rust(table) => JointCounts::once(table, fields, before, after),
                        State::Safe(table) => SafeTable::once(table, fields, before, after),
                    }
                };
                // Only the first of the two changes applies to the published table.
                let cases = if shared { &changes[..1] } else { &changes[..] };
                let from = if shared { "published" } else { "batch" };
                for (kind, other) in [("update", &kinds[1]), ("safe_update", &kinds[2])] {
                    let states = [&kinds[0], other].map(|kind| State::new(kind, shared));
                    let times = repeats(|| {
                        for case in cases {
                            std::hint::black_box(run(&states[1], case));
                        }
                    });
                    compare_inputs(
                        &format!("joint_{kind}_{from}_{rows}x{classes}_{name}"),
                        cases,
                        times.min(20_000),
                        states,
                        |state, case| assert_true(run(state, case)),
                    );
                }
            }
        }
    }
}

/// Every timed change keeps its table.
fn assert_true(kept: bool) -> bool {
    assert!(kept);
    kept
}

/// 4,096 documents with 17 segments and `values` regions, of which 32 are
/// selected, as the grouped count benchmarks have them.
fn orders(values: usize) -> Collections {
    collection(4096, false, |i| {
        let segment = if i < 32 {
            "selected".to_owned()
        } else {
            format!("other-{:02}", i % 16)
        };
        match i % values {
            0 => json!({"f/~": segment, "attrs": {}}),
            1 => json!({"f/~": segment, "attrs": {"g/~": null}}),
            g => json!({"f/~": segment, "attrs": {"g/~": format!("g{g:02}")}}),
        }
    })
}

#[test]
#[ignore = "paired release-mode queries with a joint table"]
fn bench_makoto_joint_queries() {
    use super::super::tests::{FILTER, GROUP};
    let segments = |n: usize| (0..n).map(|i| json!(format!("other-{i:02}")));
    for (name, values, filter) in [
        ("joint_ready", 7, json!({FILTER: {"in": ["selected"]}})),
        ("joint_deferred", 8, json!({FILTER: {"in": ["selected"]}})),
        ("joint_eq", 7, json!({FILTER: {"eq": "selected"}})),
        (
            "joint_in_8",
            7,
            json!({FILTER: {"in": segments(8).collect::<Vec<_>>()}}),
        ),
        (
            "joint_not",
            7,
            json!({"not": {FILTER: {"in": ["selected"]}}}),
        ),
    ] {
        let rows = orders(values);
        let request = QueryRequest::new("docs")
            .filter(serde_json::from_value::<Filter>(filter).unwrap())
            .group_by([GROUP])
            .aggregate("rows", Aggregation::count());
        let limits = Limits::default();
        let sides = [false, true]
            .map(|rust| Joint.with_rust(rust, || QueryIndexes::build_fixture(&rows).unwrap()));
        let run = |indexes: &QueryIndexes, request: &QueryRequest| {
            indexes.execute_fixture(&rows, request, &limits).unwrap()
        };
        let times = repeats(|| {
            std::hint::black_box(run(&sides[1], &request));
        });
        compare_inputs(
            &format!("cutoff_query_{name}"),
            std::slice::from_ref(&request),
            times,
            sides,
            run,
        );
    }
}

/// One changed document in a collection, with every index and the table.
#[test]
#[ignore = "paired release-mode writes and builds with a joint table"]
fn bench_makoto_joint_writes() {
    for (rows, classes) in [(8, 3), (63, 7)] {
        let data = super::tests::documents(rows, classes);
        let sides = [false, true]
            .map(|rust| Joint.with_rust(rust, || QueryIndexes::build_fixture(&data).unwrap()));
        for (name, next) in [
            ("class", body(0, 1)),
            ("row", body(1, 0)),
            ("new_row", body(rows, 0)),
        ] {
            let next = changed(&sides[0], &data, 0, Some(next)).1;
            let ids = BTreeMap::from([(
                "docs".to_owned(),
                std::collections::BTreeSet::from(["文-0".to_owned()]),
            )]);
            let run = |indexes: &QueryIndexes, next: &Collections| {
                let next = indexes.update_fixture(&data, next, &ids).unwrap();
                next.collections["docs"].structured.joint.is_some()
            };
            let times = repeats(|| {
                std::hint::black_box(run(&sides[1], &next));
            });
            compare_inputs(
                &format!("joint_write_{rows}x{classes}_{name}"),
                std::slice::from_ref(&next),
                times,
                [&sides[0], &sides[1]],
                |indexes, next| run(indexes, next),
            );
        }
        let index = &sides[0].collections["docs"].structured;
        let times = repeats(|| {
            std::hint::black_box(JointCounts::build(index));
        });
        compare_inputs(
            &format!("joint_build_{rows}x{classes}"),
            std::slice::from_ref(&index),
            times,
            [false, true],
            |&rust, index| {
                if rust {
                    JointCounts::build(index).is_some()
                } else {
                    JointTable::build(index).is_some()
                }
            },
        );
    }
}
