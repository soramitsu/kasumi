//! Compare the port with the reference and with a new table.
use super::super::tests::{Collections, FILTER, GROUP, collection};
use super::*;
use crate::QueryIndexes;
use crate::scalar::scalar;
use crate::source_test_utils::FixtureQueries;
use crate::structured::plan;
use kasumi_types::Filter;
use serde_json::json;

/// Documents of `rows` row keys and `classes` class keys, at least two of
/// each pair, and enough for a table.
pub(super) fn documents(rows: usize, classes: usize) -> Collections {
    let n = (2 * rows * classes).max(super::super::MIN_ROWS);
    collection(n, false, |i| body(i % rows, i / rows % classes))
}

pub(super) fn body(row: usize, class: usize) -> Value {
    json!({"f/~": format!("row-{row:03}"), "attrs": {"g/~": format!("class-{class}")}})
}

pub(super) fn indexes(rows: usize, classes: usize) -> QueryIndexes {
    QueryIndexes::build_fixture(&documents(rows, classes)).unwrap()
}

/// The paths of the rows and of the classes of a table.
pub(super) fn axes(index: &Structured) -> [&'static str; 2] {
    let table = JointCounts::build(index).unwrap();
    if *table.filter == *FILTER {
        [FILTER, GROUP]
    } else {
        [GROUP, FILTER]
    }
}

/// Repeatable choices.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as usize % n
    }
}

/// A document as the pair of its keys. An absent key is a key of its own.
type Pair = (Option<Value>, Option<Value>);

fn pair_body((row, class): &Pair) -> Value {
    let mut body = json!({"attrs": {}});
    if let Some(row) = row {
        body["f/~"] = row.clone();
    }
    if let Some(class) = class {
        body["attrs"]["g/~"] = class.clone();
    }
    body
}

fn index_of(pairs: &[Pair], number: bool) -> QueryIndexes {
    let mut data = collection(pairs.len(), false, |i| pair_body(&pairs[i]));
    if number {
        let docs = data.get_mut("docs").unwrap();
        let mut definition = docs.definition.as_ref().clone();
        definition.indexes[1].fields[0].kind = ScalarType::Number;
        docs.definition = definition.into();
    }
    QueryIndexes::build_fixture(&data).unwrap()
}

/// Both forms after the same changes.
struct Both {
    port: Option<Arc<JointTable>>,
    reference: Option<Arc<JointCounts>>,
}

impl Both {
    fn build(index: &Structured) -> Self {
        Self {
            port: JointTable::build(index),
            reference: JointCounts::build(index),
        }
    }

    fn update(&mut self, before: Option<&Pair>, after: Option<&Pair>) {
        let refs = |pair: &'_ Pair| (pair.0.clone(), pair.1.clone());
        let (before, after) = (before.map(refs), after.map(refs));
        fn lend(pair: &Option<Pair>) -> Option<(Option<&Value>, Option<&Value>)> {
            pair.as_ref().map(|(r, c)| (r.as_ref(), c.as_ref()))
        }
        // The table may have the two fields the other way round.
        let turned = self.reference.as_ref().is_some_and(|t| *t.filter == *GROUP);
        let turn = |pair: Option<Pair>| pair.map(|(r, c)| if turned { (c, r) } else { (r, c) });
        let (before, after) = (turn(before), turn(after));
        let port = JointTable::update(&mut self.port, lend(&before), lend(&after));
        let reference = JointCounts::update(&mut self.reference, lend(&before), lend(&after));
        assert_eq!(
            port.map_err(|e| (e.code, e.message)),
            reference.map_err(|e| (e.code, e.message))
        );
        self.compare();
    }

    /// The same words in both forms, and what the port keeps besides.
    fn compare(&self) {
        assert_eq!(self.port.is_some(), self.reference.is_some());
        let (Some(port), Some(reference)) = (&self.port, &self.reference) else {
            return;
        };
        assert_eq!(port.positions, reference.positions);
        assert_eq!(port.classes, reference.columns);
        assert_eq!(port.row_keys, reference.row_keys);
        assert_eq!(port.totals, reference.column_totals);
        assert_eq!(port.ranks_changed, reference.order_dirty);
        assert_eq!(port.rows.len(), reference.rows.len());
        assert_eq!(port.row_keys.len(), port.rows.len());
        for (row, counts) in port.rows.iter().zip(&reference.rows) {
            assert_eq!(row[..8], counts[..]);
            assert_eq!(row[8], counts.iter().sum::<usize>());
            assert_ne!(row[8], 0);
        }
        let mut used: Vec<_> = (0..port.classes.len())
            .filter(|&c| port.totals[c] != 0)
            .collect();
        used.sort_by(|&a, &b| port.classes[a].cmp(&port.classes[b]));
        let ranks: Vec<_> = port.ranks.iter().map(|&c| usize::from(c)).collect();
        assert_eq!(ranks[..used.len()], used);
        assert!(ranks[used.len()..].iter().all(|&c| c == 8));
        if !reference.order_dirty {
            assert_eq!(reference.order[..used.len()], used);
        }
    }

    fn bind(&mut self, fields: &BTreeMap<String, FieldIndex>) {
        let bound = [
            self.port
                .as_mut()
                .is_none_or(|t| Arc::make_mut(t).bind_order(fields)),
            self.reference
                .as_mut()
                .is_none_or(|t| Arc::make_mut(t).bind_order(fields)),
        ];
        assert_eq!(bound, [true; 2]);
        self.compare();
    }

    /// Every outcome of a sum: with each number of flag reads, and with a
    /// limit on either side of the count.
    fn counts(&self, index: &Structured, filter: &Filter, group: &str) -> Option<Counts> {
        let node = plan(filter).unwrap();
        let groups = [group.to_owned()];
        let (port, reference) = (self.port.as_ref()?, self.reference.as_ref()?);
        let run = |cap: usize, checks: usize| {
            let token = || QueryCancellation::after_checks(checks);
            let port = port.counts(index, &node, &groups, cap, &token());
            let reference = reference.counts(index, &node, &groups, cap, &token());
            let plain = |counts: Result<Option<KnownCounts<'_>>>| match counts {
                Ok(counts) => Ok(counts.map(|c| {
                    assert!(std::ptr::eq(c.field, &index.fields[group]));
                    (c.matched, c.bins)
                })),
                Err(e) => Err((e.code, e.message)),
            };
            let [port, reference] = [plain(port), plain(reference)];
            assert_eq!(port, reference, "{filter:?} by {group}, {cap}, {checks}");
            port
        };
        let whole = run(usize::MAX, usize::MAX);
        // The first number of reads that suffices.
        let mut checks = 0;
        while matches!(run(usize::MAX, checks), Err(e) if e.1 == "query work cancelled") {
            checks += 1;
        }
        assert_eq!(run(usize::MAX, checks), whole);
        if let Ok(Some((matched, _))) = whole {
            let rest = index.ids.len() - matched;
            for cap in [matched, rest] {
                for cap in [cap.saturating_sub(1), cap, cap + 1] {
                    for checks in [checks.saturating_sub(1), checks] {
                        let _ = run(cap, checks);
                    }
                }
            }
        }
        whole.ok().flatten().map(|(matched, bins)| Counts {
            matched,
            bins: bins.to_vec(),
            checks,
        })
    }
}

struct Counts {
    matched: usize,
    bins: Vec<usize>,
    checks: usize,
}

/// Filters on one field: single keys, sets with repeated and unknown keys,
/// unions, the empty set and every complement. The last ones are refused.
fn filters(random: &mut Random, path: &str, keys: &[Value]) -> Vec<Value> {
    let mut some = |n: usize| -> Vec<Value> {
        (0..n)
            .map(|_| keys[random.below(keys.len())].clone())
            .collect()
    };
    let one = some(1);
    let positive = [
        json!({path: {"eq": one[0]}}),
        json!({path: {"in": some(3)}}),
        json!({path: {"in": some(keys.len())}}),
        json!({path: {"in": keys}}),
        json!({path: {"in": []}}),
        json!({"or": [{path: {"in": some(2)}}, {path: {"eq": some(1)[0]}}]}),
    ];
    let mut filters: Vec<_> = positive
        .iter()
        .flat_map(|f| [f.clone(), json!({"not": f})])
        .collect();
    let list = json!([one[0], ["not a key"], one[0]]);
    filters.extend([
        json!({path: {"in": list}}),
        json!({path: {"gte": one[0]}}),
        json!({"or": [{path: {"eq": one[0]}}, {path: {"gte": one[0]}}]}),
        json!({"or": [{path: {"eq": one[0]}}, {"/other": {"eq": 1}}]}),
    ]);
    filters
}

/// The keys of an axis: the first few are in use at the start.
fn keys(axis: usize, n: usize, number: bool) -> Vec<Option<Value>> {
    (0..n)
        .map(|i| match i {
            1 => None,
            2 => Some(Value::Null),
            _ if number => Some(json!(i as i64 * 7 % 11 - 5)),
            // Out of order, so that new rows and classes go everywhere.
            _ => Some(json!(format!("{axis}-{:02}", i * 37 % 101))),
        })
        .collect()
}

/// Sums of both forms and of a new table against the documents.
fn compare_sums(tables: &Both, pairs: &[Pair], number: bool, random: &mut Random) {
    let indexes = index_of(pairs, number);
    let index = &indexes.collections["docs"].structured;
    let fresh = Both::build(index);
    fresh.compare();
    let mut kept = Both {
        port: tables.port.clone(),
        reference: tables.reference.clone(),
    };
    kept.bind(&index.fields);
    for (path, group, column) in [(FILTER, GROUP, 0), (GROUP, FILTER, 1)] {
        let key = |pair: &Pair, column: usize| {
            let key = if column == 0 { &pair.0 } else { &pair.1 };
            key.clone().unwrap_or(json!("absent"))
        };
        let mut present: Vec<_> = pairs
            .iter()
            .filter_map(|p| {
                if column == 0 {
                    p.0.clone()
                } else {
                    p.1.clone()
                }
            })
            .collect();
        present.sort_by_key(Value::to_string);
        present.dedup();
        present.push(if number && column == 1 {
            json!(99)
        } else {
            json!("none")
        });
        for filter in filters(random, path, &present) {
            let parsed: Filter = serde_json::from_value(filter.clone()).unwrap();
            let sums = kept.counts(index, &parsed, group);
            let new = fresh.counts(index, &parsed, group);
            if let (Some(sums), Some(new)) = (&sums, &new) {
                assert_eq!((sums.matched, &sums.bins), (new.matched, &new.bins));
            }
            let Some(sums) = sums.or(new) else { continue };
            // What the documents say.
            let (positive, complement) = match filter.get("not") {
                Some(filter) => (filter, true),
                None => (&filter, false),
            };
            let selected = |leaf: &Value, key: &Value| match &leaf[path] {
                Value::Object(test) if test.contains_key("eq") => test["eq"] == *key,
                test => test["in"].as_array().unwrap().contains(key),
            };
            let matches = |pair: &&Pair| {
                let key = key(pair, column);
                let inside = match positive.get("or") {
                    Some(leaves) => leaves
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|leaf| selected(leaf, &key)),
                    None => selected(positive, &key),
                };
                inside != complement
            };
            let matched: Vec<_> = pairs.iter().filter(matches).collect();
            assert_eq!(sums.matched, matched.len(), "{filter}");
            for (bin, stored) in sums.bins.iter().zip(index.fields[group].entries.keys()) {
                let expected = matched
                    .iter()
                    .filter(|pair| {
                        let key = if column == 0 { &pair.1 } else { &pair.0 };
                        scalar(key.as_ref(), Some(index.fields[group].kind)).unwrap() == *stored
                    })
                    .count();
                assert_eq!(*bin, expected, "{filter} {stored:?}");
            }
            // One read for each operand and for each selected row or class.
            assert!(sums.checks <= present.len() * 2 + 64);
        }
    }
}

/// Random changes near every boundary of the table: rows and classes come and
/// go, and tables with 64 rows or 8 classes refuse another one.
#[test]
fn random_changes_keep_both_forms_equal_to_a_new_table() {
    for (seed, rows, classes, number) in [
        (1, 4, 3, false),
        (2, 12, 8, false),
        (3, 20, 10, true),
        (4, 64, 5, false),
        (5, 66, 8, false),
        (6, 70, 9, false),
    ] {
        let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ seed);
        let (row_keys, class_keys) = (keys(0, rows, false), keys(1, classes, number));
        // Within the limits at first, and again after a table is dropped.
        let fits = |n: usize, most: usize| if n > most { most - 1 } else { n };
        let (first_rows, first_classes) = (fits(rows, 64), fits(classes, 8));
        let pick = |random: &mut Random, rows: usize, classes: usize| -> Pair {
            // Few documents for the higher keys, so that they come and go.
            let class = random.below(classes).min(random.below(classes));
            (
                row_keys[random.below(rows)].clone(),
                class_keys[class].clone(),
            )
        };
        // Enough for rows to stay when a table shall fill up.
        let documents = if rows > 64 { 480 } else { 160 };
        let mut pairs: Vec<Pair> = (0..documents)
            .map(|i| match i {
                _ if i < first_rows => (row_keys[i].clone(), class_keys[i % first_classes].clone()),
                _ => pick(&mut random, first_rows, first_classes),
            })
            .collect();
        let start = |pairs: &[Pair]| {
            let indexes = index_of(pairs, number);
            Both::build(&indexes.collections["docs"].structured)
        };
        let mut tables = start(&pairs);
        tables.compare();
        assert!(tables.port.is_some());
        let (mut dropped, mut fullest, mut widest) = (0, 0, 0);
        for step in 0..600 {
            // A snapshot shares the table before some of the changes.
            let snapshot = (random.below(4) == 0).then(|| Both {
                port: tables.port.clone(),
                reference: tables.reference.clone(),
            });
            let i = random.below(pairs.len());
            match random.below(5) {
                0 => {
                    let new = pick(&mut random, rows, classes);
                    tables.update(None, Some(&new));
                    pairs.push(new);
                }
                1 if pairs.len() > 130 => {
                    let old = pairs.swap_remove(i);
                    tables.update(Some(&old), None);
                }
                2 => {
                    // Another class, or the same one.
                    let new = (pairs[i].0.clone(), pick(&mut random, rows, classes).1);
                    tables.update(Some(&pairs[i]), Some(&new));
                    pairs[i] = new;
                }
                _ => {
                    let new = pick(&mut random, rows, classes);
                    tables.update(Some(&pairs[i]), Some(&new));
                    pairs[i] = new;
                }
            }
            if let Some(snapshot) = snapshot {
                snapshot.compare();
            }
            if let Some(table) = &tables.port {
                fullest = fullest.max(table.rows.len());
                widest = widest.max(table.totals.iter().filter(|&&n| n != 0).count());
            } else {
                dropped += 1;
                // Go on with what fits.
                for pair in &mut pairs {
                    let fits = row_keys[..first_rows].contains(&pair.0)
                        && class_keys[..first_classes].contains(&pair.1);
                    if !fits {
                        *pair = pick(&mut random, first_rows, first_classes);
                    }
                }
                tables = start(&pairs);
                assert!(tables.port.is_some());
            }
            if step % 60 == 59 {
                compare_sums(&tables, &pairs, number, &mut random);
            }
        }
        assert_eq!(fullest, rows.min(MAX_ROWS), "seed {seed}");
        assert_eq!(widest, classes.min(MAX_CLASSIFIED_VALUES), "seed {seed}");
        assert_eq!(dropped > 0, rows > 64 || classes > 8, "seed {seed}");
    }
}

/// A document that the table does not have ends it. So does a long new key.
#[test]
fn unknown_documents_and_long_keys_drop_both_forms() {
    let pairs: Vec<Pair> = (0..128)
        .map(|i| {
            (
                Some(json!(format!("r{}", i % 5))),
                // One class for each row but the first.
                Some(json!(format!(
                    "c{}",
                    if i % 5 == 0 { i % 3 } else { i % 5 % 3 }
                ))),
            )
        })
        .collect();
    let indexes = index_of(&pairs, false);
    let index = &indexes.collections["docs"].structured;
    let pair = |r: &str, c: &str| (Some(json!(r)), Some(json!(c)));
    let long = "x".repeat(super::super::MAX_KEY_BYTES + 1);
    let fits = "x".repeat(super::super::MAX_KEY_BYTES);
    for (before, after, kept) in [
        // A pair without documents, an unknown row and an unknown class.
        (Some(pair("r1", "c2")), None, false),
        (Some(pair("r9", "c1")), None, false),
        (Some(pair("r1", "c9")), None, false),
        (Some(pair("r1", "c2")), Some(pair("r1", "c1")), false),
        (Some(pair("r9", "c1")), Some(pair("r9", "c1")), false),
        (None, Some(pair(&long, "c1")), false),
        (None, Some(pair("r1", &long)), false),
        (None, Some(pair(&fits, &fits)), true),
        (Some(pair("r1", "c1")), Some(pair("r1", "c1")), true),
        (Some(pair("r1", "c1")), None, true),
        (None, None, true),
    ] {
        let mut tables = Both::build(index);
        tables.update(before.as_ref(), after.as_ref());
        assert_eq!(tables.port.is_some(), kept, "{before:?} {after:?}");
        // Later changes leave a dropped table alone.
        tables.update(None, Some(&pair("r1", "c1")));
        assert_eq!(tables.port.is_some(), kept);
    }
    // A value of another type is an error in both.
    let mut tables = Both::build(index);
    let list = (Some(json!([1])), Some(json!("c1")));
    tables.update(Some(&list), Some(&list));
    tables.update(None, Some(&list));
    tables.update(
        Some(&pair("r1", "c1")),
        Some(&(Some(json!("r1")), Some(json!({"a": 1})))),
    );
}

/// The decision to build is that of the reference at every boundary.
#[test]
fn both_forms_build_tables_after_the_same_batches() {
    let edges = [
        0,
        1,
        31,
        32,
        33,
        127,
        128,
        129,
        130,
        131,
        132,
        511,
        512,
        513,
        usize::MAX - 3,
        usize::MAX - 1,
        usize::MAX,
    ];
    for old in edges {
        for new in edges {
            let quarter = new / 4;
            for changes in edges
                .into_iter()
                .chain(quarter.saturating_sub(1)..=quarter + 2)
            {
                assert_eq!(
                    JointTable::should_build(old, new, changes),
                    JointCounts::should_build(old, new, changes),
                    "{old} {new} {changes}"
                );
            }
        }
    }
}

/// The compiled sums at words that no table reaches: they wrap at 2^64, and a
/// call without a row, a class or a place has no effect.
#[test]
fn compiled_functions_wrap_and_refuse_as_specified() {
    let mut random = Random(77);
    let word = |random: &mut Random| match random.below(5) {
        0 => usize::MAX,
        1 => usize::MAX - random.below(3),
        2 => 0,
        _ => random.below(9),
    };
    for rows in [0usize, 1, 2, 3, 7, 8, 31, 63, 64, 65] {
        for _ in 0..20 {
            let table: Vec<Row> = (0..rows)
                .map(|_| std::array::from_fn(|_| word(&mut random)))
                .collect();
            let totals: Totals = std::array::from_fn(|_| word(&mut random));
            let start: [usize; MAX_ROWS] = std::array::from_fn(|_| word(&mut random));
            for mask in [0, 1, 2, 5, 128, 255, 256, 257, u64::MAX, 1 << 63] {
                let (mut bins, mut matched) = (start, 3);
                let rest = kernel::fold_class(
                    &table.as_slice().into(),
                    &totals,
                    mask,
                    &mut bins,
                    &mut matched,
                );
                if mask == 0 || mask > 255 || rows > 64 {
                    assert_eq!((rest, matched, bins), (0, 3, start));
                    continue;
                }
                let class = mask.ilog2() as usize;
                assert_eq!(rest, mask - (1 << class));
                assert_eq!(matched, totals[class].wrapping_add(3));
                for (r, bin) in bins.iter().enumerate() {
                    let cell = table.get(r).map_or(0, |row| row[class]);
                    assert_eq!(*bin, start[r].wrapping_add(cell));
                }
            }
            for row in [0, 1, rows / 2, rows.wrapping_sub(1), rows, usize::MAX] {
                let mut open = table.clone();
                let opened = kernel::open(&mut open.as_mut_slice().into(), row as u64);
                let mut close = table.clone();
                let closed = kernel::close(&mut close.as_mut_slice().into(), row as u64);
                let (mut expect_open, mut expect_close) = (table.clone(), table.clone());
                // No table has more than 64 rows.
                let closes = row < rows.min(MAX_ROWS);
                let opens = closes && rows <= MAX_ROWS;
                if opens {
                    expect_open.insert(row, [0; ROW_WORDS]);
                    expect_open.pop();
                }
                if closes {
                    expect_close.remove(row);
                    expect_close.push(table[rows - 1]);
                }
                assert_eq!((opened, open), (u8::from(opens), expect_open));
                assert_eq!((closed, close), (u8::from(closes), expect_close));
            }
            let known = random.below(10);
            let place = kernel::place(&totals, known as u64) as usize;
            let expected = match known {
                0..8 => known,
                _ => totals.iter().position(|&n| n == 0).unwrap_or(8),
            };
            assert_eq!(place, expected, "{totals:?} {known}");
        }
    }
}
