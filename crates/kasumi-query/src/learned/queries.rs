//! Compare complete models, plans and queries. Both implementations start
//! from the same documents, and a third index without learning scans them.
use super::{
    EXCEPTIONS, Interval, Learner, Model, Prediction, domain,
    reference::{self, Leaf},
    steps::Random,
};
use crate::{
    DocumentDelta, QueryIndexes, Record,
    paired_bench::{Learned, compare_inputs},
    source_test_utils::{FixtureQueries, ResidentSource, pending, query_memory},
    structured::{self, Node},
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionState, Document, Limits, QueryRequest,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Rows = BTreeMap<String, CollectionState>;

fn definition() -> Arc<CollectionDefinition> {
    let definition: CollectionDefinition = serde_json::from_value(json!({
        "name": "events", "schema": {"type": "object"}, "write_mode": "mutable",
        "retention_class": "operational", "strict_read_audit": false, "indexes": []
    }))
    .unwrap();
    definition.into()
}

fn document(i: u32, body: Value) -> Document {
    Document {
        id: format!("e-{i:07}"),
        version: 1,
        body,
    }
}

fn state(documents: impl IntoIterator<Item = Document>) -> Rows {
    let state = CollectionState {
        definition: definition(),
        documents: documents
            .into_iter()
            .map(|document| (document.id.clone(), pending(document)))
            .collect(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
        data_epoch: 1,
    };
    BTreeMap::from([("events".into(), state)])
}

/// Four fields with different relations to the ID. Values repeat, arrive
/// late, reach the largest word and are sometimes missing.
fn body(random: &mut Random, i: u32, late: u32) -> Value {
    let mut body = json!({
        "day": if random.below(late) == 0 { random.below(i / 60 + 1) } else { i / 60 },
        "key": u32::MAX - i,
        "shard": random.below(3),
        "user": random.below(500),
        "note": "text",
    });
    if random.below(30) == 0 {
        body.as_object_mut().unwrap().remove("shard");
    }
    body
}

fn rows(random: &mut Random, n: u32) -> Rows {
    let mut id = 0;
    let documents: Vec<_> = (0..n)
        .map(|i| {
            // Leave gaps, one of them wide enough for outliers behind it.
            id += 1 + random.below(3) + if i == n / 2 { 30_000 } else { 0 };
            document(id, body(random, i, 40))
        })
        .collect();
    state(documents)
}

/// One test on a field, including ranges that are inverted, out of range or
/// not integral, and conditions that never give a prediction.
fn condition(random: &mut Random, n: u32) -> Value {
    let (path, x) = match random.below(5) {
        0 | 1 => ("/day", random.below(n / 60 + 3)),
        2 => ("/key", u32::MAX - random.below(n + 3)),
        3 => ("/shard", random.below(5)),
        _ => ("/user", random.below(520)),
    };
    let y = x.saturating_add(random.below(4));
    let test = match random.below(16) {
        0..=3 => json!(x),
        4 => json!({"gte": x, "lt": y}),
        5 => json!({"gt": x, "lte": y}),
        6 => json!({"gte": x}),
        7 => json!({"lt": x}),
        8 => json!({"gt": y, "lt": x}),
        9 => json!({"gt": u32::MAX}),
        10 => json!({"lt": 0}),
        11 => json!({"gte": x, "lte": u64::from(u32::MAX) + 1}),
        12 => json!({"gte": -1, "lte": x}),
        13 => json!({"gte": f64::from(x) + 0.5}),
        14 => json!({"in": [x, y]}),
        _ => json!({"exists": true}),
    };
    json!({path: test})
}

fn filter(random: &mut Random, n: u32, depth: u32) -> Value {
    let choice = if depth == 0 { 0 } else { random.below(8) };
    let many = |random: &mut Random| -> Vec<Value> {
        (0..2 + random.below(3))
            .map(|_| filter(random, n, depth - 1))
            .collect()
    };
    match choice {
        0..=2 => condition(random, n),
        3..=5 => json!({"and": many(random)}),
        6 => json!({"or": many(random)}),
        _ => json!({"not": filter(random, n, depth - 1)}),
    }
}

fn request(filter: &Value) -> QueryRequest {
    serde_json::from_value(json!({"collection": "events", "allow_scan": true, "filter": filter}))
        .unwrap()
}

fn learner(indexes: &QueryIndexes) -> &Learner {
    &indexes.collections["events"].learned
}

fn model(learner: &Learner) -> Option<&Model> {
    match learner {
        Learner::Active(model) => Some(model),
        Learner::Pending | Learner::Disabled => None,
    }
}

type Fitted = (Interval, usize, Vec<(String, Vec<Leaf>, Vec<(u32, u32)>)>);

fn fitted(learner: &Learner, rust: bool) -> Option<Fitted> {
    let model = model(learner)?;
    let fields = model.fields.iter().map(|field| {
        assert_eq!(field.state.is_rust(), rust);
        let state = &field.state;
        (field.path.clone(), state.leaves(), state.exceptions())
    });
    Some((model.extent, model.rows, fields.collect()))
}

/// The field, the main interval, the searched values and all windows.
type Planned = (String, Option<Interval>, Interval, Vec<Interval>);

fn planned(plan: Option<Prediction<'_>>) -> Option<Planned> {
    let plan = plan?;
    let mut fields = plan.model.fields.iter();
    let field = fields.find(|f| std::ptr::eq(&f.state, plan.field))?;
    let windows = plan.windows(&mut [0; EXCEPTIONS]).collect();
    Some((field.path.clone(), plan.main, plan.values, windows))
}

/// Every conjunct that has a prediction, in the order of the filter.
fn conjuncts<'a>(node: &'a Node<'a>, visit: &mut impl FnMut(&'a Node<'a>)) {
    match node {
        Node::And(nodes) => nodes.iter().for_each(|node| conjuncts(node, visit)),
        node => visit(node),
    }
}

/// State the choice without either walk. The narrowest interval wins, the
/// first one when several are equally narrow, if at most half the extent.
fn expected(model: &Model, node: &Node<'_>, cap: usize) -> Option<Planned> {
    let mut all = Vec::new();
    conjuncts(node, &mut |node| {
        if let Node::Leaf { path, test } = node
            && let Some(values) = reference::domain(test)
            && let Some(field) = model.fields.iter().find(|f| f.path == *path)
        {
            let ids = field.state.leaves().into_iter().filter(|leaf| {
                values.lo <= values.hi && leaf.values.lo <= values.hi && values.lo <= leaf.values.hi
            });
            let ids: Vec<_> = ids.flat_map(|leaf| [leaf.ids.lo, leaf.ids.hi]).collect();
            let main = ids.iter().min().zip(ids.iter().max());
            let main = main.map(|(&lo, &hi)| Interval { lo, hi });
            let mut ids = [0; EXCEPTIONS];
            let windows = field.state.windows(values, main, &mut ids).collect();
            all.push((field.path.clone(), main, values, windows));
        }
    });
    let width = |main: Option<Interval>| main.map_or(0, |r| r.hi - r.lo);
    let least = all.iter().map(|plan| width(plan.1)).min()?;
    let best = all.into_iter().find(|plan| width(plan.1) == least)?;
    let extent = model.extent.hi - model.extent.lo;
    (model.rows >= 256 && model.rows <= cap && least <= extent / 2).then_some(best)
}

struct Both {
    rows: Rows,
    makoto: QueryIndexes,
    rust: QueryIndexes,
}

impl Both {
    fn build(rows: Rows) -> Self {
        let build = || QueryIndexes::build_fixture(&rows).unwrap();
        let (makoto, rust) = (build(), Learned.with_rust(true, build));
        let both = Self { rows, makoto, rust };
        both.check_states();
        both
    }

    fn update(&self, next: Rows, changed: BTreeSet<String>) -> Self {
        let changed = BTreeMap::from([("events".to_string(), changed)]);
        let update = |old: &QueryIndexes| old.update_fixture(&self.rows, &next, &changed).unwrap();
        // An index keeps its implementation, whatever is selected later.
        let makoto = Learned.with_rust(true, || update(&self.makoto));
        let rust = update(&self.rust);
        let both = Self {
            rows: next,
            makoto,
            rust,
        };
        both.check_states();
        both
    }

    fn check_states(&self) {
        let makoto = fitted(learner(&self.makoto), false);
        assert_eq!(makoto, fitted(learner(&self.rust), true));
        // Deleted and replaced documents leave the count of live rows exact.
        if let Some((_, rows, _)) = makoto {
            assert_eq!(rows, self.rows["events"].documents.len());
        }
    }

    /// Compare the plans for one filter and return the common one.
    fn plan(&self, filter: &Value) -> Option<Planned> {
        let request = request(filter);
        let node = structured::plan(&request.filter).unwrap();
        let count = self.rows["events"].documents.len();
        let mut last = None;
        for cap in [0, 255, 256, count - 1, count, usize::MAX] {
            let makoto = planned(learner(&self.makoto).plan(&node, cap));
            let rust = planned(learner(&self.rust).plan(&node, cap));
            assert_eq!(makoto, rust, "{filter} {cap}");
            let expected = model(learner(&self.makoto)).and_then(|m| expected(m, &node, cap));
            assert_eq!(makoto, expected, "{filter} {cap}");
            last = makoto;
        }
        last
    }

    fn query(&self, scan: &QueryIndexes, request: &QueryRequest) {
        let limits = Limits::default();
        let run = |indexes: &QueryIndexes| indexes.execute_fixture(&self.rows, request, &limits);
        let expected = run(scan).unwrap();
        assert_eq!(run(&self.makoto).unwrap(), expected, "{request:?}");
        assert_eq!(run(&self.rust).unwrap(), expected, "{request:?}");
    }

    fn scan(&self) -> QueryIndexes {
        QueryIndexes::without_learning_for_test(|| QueryIndexes::build_fixture(&self.rows)).unwrap()
    }
}

#[test]
fn random_filters_choose_the_same_plan_and_match_scans() {
    let mut random = Random(0x9e37_79b9);
    let mut fields = BTreeSet::new();
    let mut shapes = BTreeSet::new();
    for n in [255, 256, 700, 2_500] {
        let both = Both::build(rows(&mut random, n));
        let scan = both.scan();
        assert!(matches!(learner(&scan), Learner::Disabled));
        for i in 0..400 {
            let filter = filter(&mut random, n, 3);
            let plan = both.plan(&filter);
            assert!(n >= 256 || plan.is_none());
            if let Some((path, main, _, windows)) = plan {
                fields.insert(path);
                shapes.insert((main.is_some(), windows.len().min(3)));
            }
            let request = request(&filter);
            match i % 4 {
                0 => both.query(&scan, &request),
                1 => both.query(&scan, &request.sort_desc("/user").select(["/day", "/key"])),
                2 => both.query(&scan, &request.aggregate("rows", Aggregation::count())),
                _ => {}
            }
        }
    }
    let all = ["/day", "/key", "/shard", "/user"].map(String::from);
    assert!(
        fields.is_subset(&BTreeSet::from(all)) && fields.len() >= 3,
        "{fields:?}"
    );
    // No match at all, the main interval alone and with exceptions.
    for shape in [(false, 0), (true, 1), (true, 2)] {
        assert!(shapes.contains(&shape), "{shapes:?}");
    }
}

#[test]
fn equal_widths_keep_the_first_conjunct() {
    // Both fields identify one row, and so do exact duplicates of a field.
    let both = Both::build(state(
        (0..400).map(|i| document(i, json!({"a": i, "b": i + 1_000, "c": 7}))),
    ));
    for (filter, first) in [
        (json!({"and": [{"/a": 3}, {"/b": 1_003}]}), "/a"),
        (json!({"and": [{"/b": 1_003}, {"/a": 3}]}), "/b"),
        // The narrow conjunct may stand in a nested conjunction.
        (
            json!({"and": [{"/c": 7}, {"and": [{"/b": 1_009}, {"/a": 9}]}]}),
            "/b",
        ),
        (
            json!({"and": [{"and": [{"/c": 7}, {"/a": 9}]}, {"/b": 1_009}]}),
            "/a",
        ),
        // A miss has no main interval and beats everything after it.
        (json!({"and": [{"/a": 9}, {"/b": 9}, {"/c": 1}]}), "/b"),
        (
            json!({"and": [{"/a": {"lt": 0}}, {"/b": {"gt": 1.5}}, {"/c": 1}]}),
            "/c",
        ),
    ] {
        assert_eq!(both.plan(&filter).unwrap().0, first, "{filter}");
    }
    // A constant field covers the whole extent.
    assert!(both.plan(&json!({"/c": 7})).is_none());
    // Exactly half of the extent of 399 is admitted, one more ID is not.
    let model = model(learner(&both.makoto)).unwrap();
    let node = |lo: u32, hi: u32| json!({"/a": {"gte": lo, "lte": hi}});
    let mut seen = [0; 2];
    for hi in 150..260 {
        let request = request(&node(0, hi));
        let filter = structured::plan(&request.filter).unwrap();
        let Node::Leaf { test, .. } = &filter else {
            panic!()
        };
        let main = model.fields[0]
            .state
            .predict(domain(test).unwrap())
            .unwrap();
        let admitted = both.plan(&node(0, hi)).is_some();
        assert_eq!(admitted, main.hi - main.lo <= 199);
        seen[usize::from(admitted)] += 1;
    }
    assert!(seen.iter().all(|&n| n > 0));
}

#[test]
fn updates_match_and_leave_older_generations_unchanged() {
    let mut random = Random(4_242);
    for round in 0..6 {
        let n = 300 + 200 * round;
        let mut history = vec![Both::build(rows(&mut random, n))];
        for step in 0..12 {
            let last = history.last().unwrap();
            let mut next = last.rows.clone();
            let mut changed = BTreeSet::new();
            let collection = next.get_mut("events").unwrap();
            collection.data_epoch += 1;
            for _ in 0..1 + random.below(6) {
                let at = random.below(collection.documents.len() as u32) as usize;
                let mut id = collection.documents.keys().nth(at).unwrap().clone();
                match random.below(4) {
                    0 => {
                        collection.documents.remove(&id);
                    }
                    choice => {
                        if choice == 1 {
                            // A late row far behind the others.
                            id = format!("e-{:07}", 200_000 + random.below(5) * 40_000);
                        }
                        let version = collection.documents.get(&id).map_or(1, |d| d.version() + 1);
                        // A value from an old row often keeps its leaf.
                        let old = random.below(n);
                        let body = body(&mut random, old, 40);
                        let id = id.clone();
                        let document = Document { id, version, body };
                        collection
                            .documents
                            .insert(document.id.clone(), pending(document));
                    }
                }
                changed.insert(id);
            }
            let old = fitted(learner(&last.makoto), false);
            let both = last.update(next, changed);
            assert_eq!(fitted(learner(&last.makoto), false), old, "step {step}");
            history.push(both);
        }
        for both in [&history[0], &history[6], &history[12]] {
            let scan = both.scan();
            for _ in 0..30 {
                let filter = filter(&mut random, n, 2);
                both.plan(&filter);
                both.query(&scan, &request(&filter));
            }
        }
    }
}

#[test]
fn field_discovery_and_retirement_are_unchanged() {
    let same = |rows: Rows| {
        let both = Both::build(rows);
        fitted(learner(&both.makoto), false).map(|(_, _, fields)| {
            let paths = fields.into_iter().map(|field| field.0);
            paths.collect::<Vec<_>>()
        })
    };
    let numbered = |i: u32| json!({"a": i, "b": -1, "c": i, "d": 1, "e": 2, "f": 3, "g": "x"});
    assert_eq!(
        same(state((0..300).map(|i| document(i, numbered(i))))).unwrap(),
        ["/a", "/c", "/d", "/e"]
    );
    // An exponent retires its field alone, a string leaves it in place.
    for (value, kept) in [
        (json!(1e3), vec!["/c", "/d", "/e"]),
        (json!(-4), vec!["/c", "/d", "/e"]),
        (json!(u64::from(u32::MAX) + 1), vec!["/c", "/d", "/e"]),
        (json!("4"), vec!["/a", "/c", "/d", "/e"]),
        (Value::Null, vec!["/a", "/c", "/d", "/e"]),
    ] {
        let documents = (0..300).map(|i| {
            let mut body = numbered(i);
            if i == 150 {
                body["a"] = value.clone();
            }
            document(i, body)
        });
        assert_eq!(same(state(documents)).unwrap(), kept, "{value}");
    }
    // Once every field is gone, so is the model.
    let documents = (0..300).map(|i| {
        let a = if i == 299 { json!(0.5) } else { json!(i) };
        document(i, json!({"a": a}))
    });
    assert_eq!(same(state(documents)), None);
}

#[test]
fn a_model_reports_the_memory_that_it_holds() {
    let documents = |n| state((0..n).map(|i| document(i, json!({"a": i, "b": i}))));
    let bytes = |indexes: &QueryIndexes| indexes.learned_bytes_for_test("events");
    let (small, large) = (Both::build(documents(1)), Both::build(documents(3_000)));
    // The flat state never allocates again. The Rust leaves grow.
    assert_eq!(bytes(&small.makoto), bytes(&large.makoto));
    assert!(bytes(&small.rust) < bytes(&large.rust));
    let field = size_of::<super::field::State>() + size_of::<String>();
    let model = model(learner(&large.makoto)).unwrap();
    let paths: usize = model.fields.iter().map(|f| f.path.capacity()).sum();
    assert_eq!(
        bytes(&large.makoto),
        size_of::<Model>() + model.prefix.capacity() + paths + model.fields.capacity() * field
    );
    assert_eq!(field, 1_184);
}

// Observe documents from an empty model, as a collection build does.
fn observe(documents: &[Document]) -> Learner {
    let mut learner = Learner::new(&definition());
    for document in documents {
        learner.observe(&document.id, Record::Live(document));
    }
    learner
}

fn digest(plan: Option<Prediction<'_>>) -> [u64; 3] {
    let mut digest = [0; 3];
    if let Some(plan) = plan {
        for window in plan.windows(&mut [0; EXCEPTIONS]) {
            digest[0] += 1;
            digest[1] += u64::from(window.lo);
            digest[2] += u64::from(window.hi);
        }
    }
    digest
}

#[test]
#[ignore = "paired release-mode learned models, plans and queries"]
fn bench_makoto_learned_queries() {
    const ROWS: u32 = 100_000;
    let mut random = Random(726);
    // Rows arrive in ID order. Days repeat, users recur at random and one
    // key is distinct. Late rows are rare enough to stay exceptions.
    let documents: Vec<_> = (0..ROWS)
        .map(|i| document(i, body(&mut random, i, 5_000)))
        .collect();
    let days: Vec<_> = (0..ROWS)
        .map(|i| document(i, json!({"day": i / 1_000})))
        .collect();
    let keys: Vec<_> = (0..ROWS).map(|i| document(i, json!({"key": i}))).collect();
    for (label, documents) in [("days", &days), ("keys", &keys), ("mixed", &documents)] {
        let state = |rust| Learned.with_rust(rust, || observe(documents));
        assert_eq!(fitted(&state(false), false), fitted(&state(true), true));
        Learned.compare(&format!("learned_build_{label}"), &[()], 1, |_| {
            model(&observe(documents)).map(|model| (model.extent, model.rows))
        });
    }

    // Publish one changed row, which copies the model of the last generation.
    // The constant field has one leaf, but its state is as large as any.
    let constant: Vec<_> = (0..ROWS / 100)
        .map(|i| document(i, json!({"kind": 7})))
        .collect();
    for (label, documents) in [("mixed", &documents), ("constant", &constant)] {
        let old = &documents[documents.len() / 2];
        let mut new = old.clone();
        new.version += 1;
        let learners = [false, true].map(|rust| Learned.with_rust(rust, || observe(documents)));
        let update = |learner: &Learner| {
            let mut next = learner.clone();
            next.update(DocumentDelta {
                id: &new.id,
                old: Some(Record::Live(old)),
                new: Some(Record::Live(&new)),
            });
            model(&next).map(|model| (model.extent, model.rows))
        };
        compare_inputs(
            &format!("learned_update_{label}"),
            &[()],
            4_096,
            learners,
            |learner, _| update(learner),
        );
    }

    let n = 20_000;
    let both = Both::build(state(documents.into_iter().take(n as usize)));
    let scan = both.scan();
    let filters: Vec<_> = (0..512).map(|_| filter(&mut random, n, 2)).collect();
    let equal: Vec<_> = (0..512)
        .map(|_| json!({"/day": random.below(400)}))
        .collect();
    let both_keys: Vec<_> = (0..512)
        .map(|_| {
            let (day, key) = (random.below(330), u32::MAX - random.below(n));
            json!({"and": [{"/day": {"gte": day, "lt": day + 3}}, {"/user": 5}, {"/key": {"lte": key}}]})
        })
        .collect();
    for (label, filters) in [
        ("equal", &equal),
        ("range", &both_keys),
        ("random", &filters),
    ] {
        let requests: Vec<_> = filters.iter().map(request).collect();
        let nodes: Vec<_> = requests
            .iter()
            .map(|request| structured::plan(&request.filter).unwrap())
            .collect();
        for filter in filters {
            both.plan(filter);
        }
        let plan = |indexes, node: &Node<'_>| digest(learner(indexes).plan(node, usize::MAX));
        compare_inputs(
            &format!("learned_plan_{label}"),
            &nodes,
            64,
            [&both.makoto, &both.rust],
            |&indexes, node| plan(indexes, node),
        );
    }

    let limits = Limits::default();
    let requests = [
        ("equal", json!({"/day": 100})),
        ("late", json!({"/day": {"gte": 7, "lt": 9}})),
        ("key", json!({"/key": u32::MAX - 12_345})),
        ("miss", json!({"/day": 1_000_000})),
        (
            "conjunct",
            json!({"/day": {"gte": 50, "lt": 60}, "/user": 5, "/shard": 1}),
        ),
        ("scan", json!({"/shard": 1, "/user": 5})),
    ];
    for (label, filter) in requests {
        let request = request(&filter);
        both.query(&scan, &request);
        let run = |indexes: &QueryIndexes| {
            let source = ResidentSource {
                collection: &both.rows["events"],
                indexes,
            };
            source
                .indexes
                .execute(&source, &request, &limits, &mut query_memory())
                .unwrap()
        };
        compare_inputs(
            &format!("learned_query_{label}"),
            &[()],
            if label == "scan" { 1 } else { 16 },
            [&both.makoto, &both.rust],
            |&indexes, _| run(indexes),
        );
    }
}
