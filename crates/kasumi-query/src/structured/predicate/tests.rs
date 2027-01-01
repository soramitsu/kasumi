//! Compare programs with the Rust evaluation of the same filters, with every
//! cancellation check and every refused reservation.
use super::*;
use crate::{
    CollectionRecords, DocumentSource, Header, Limits, QueryIndexes, QueryMemory, QueryWorkspace,
    ReadFailure, ReadResult, Record, SourceIdentity,
    paired_bench::Predicate,
    source_test_utils::{FixtureQueries, ResidentSource, pending},
};
use kasumi_types::{
    CollectionDefinition, CollectionRetentionClass, CollectionState, CollectionWriteMode, Document,
    Filter as Json, QueryRequest,
};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    convert::Infallible,
    rc::Rc,
};

/// A generator with a fixed seed (SplitMix64).
pub(crate) struct Random(pub(crate) u64);

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

const NUMBERS: [&str; 24] = [
    "0",
    "-0",
    "0.0",
    "1",
    "1.0",
    "1e0",
    "10e-1",
    "-1",
    "2",
    "2.50",
    "2.5",
    "-2.5",
    "10",
    "100",
    "1e2",
    "0.1",
    "0.0000000000000001",
    "0.00000000000000001",
    "12345678901234567",
    "123456789012345678",
    "123456789012345678901234567890",
    "-99999999999999999",
    "1e40",
    "1e-40",
];
const STRINGS: [&str; 14] = [
    "", "a", "aa", "ab", "b", "é", "z", "1", "1.0", "2.5", "-1", "01", "+1", "1e2",
];

fn number(random: &mut Random) -> String {
    if random.below(2) == 0 {
        return random.pick(&NUMBERS).into();
    }
    let digits = |random: &mut Random, most: usize| -> String {
        (0..1 + random.below(most))
            .map(|_| char::from(b'0' + random.below(10) as u8))
            .collect()
    };
    let most = random.pick(&[2, 9, 18]);
    let whole = digits(random, most);
    let whole = whole.trim_start_matches('0');
    let mut text = String::from(random.pick(&["", "-"]));
    text += if whole.is_empty() { "0" } else { whole };
    if random.below(2) == 0 {
        text.push('.');
        text += &digits(random, most);
    }
    text
}

fn json_number(random: &mut Random) -> Value {
    serde_json::from_str(&number(random)).unwrap()
}

fn text(random: &mut Random) -> Value {
    match random.below(8) {
        0 => json!(number(random)),
        1 => json!("long ".repeat(1 + random.below(40))),
        _ => json!(random.pick(&STRINGS)),
    }
}

fn constant(random: &mut Random) -> Value {
    match random.below(9) {
        0 => Value::Null,
        1 | 2 => json!(random.below(2) == 0),
        3..=5 => json_number(random),
        _ => text(random),
    }
}

fn value(random: &mut Random) -> Value {
    match random.below(12) {
        0 => json!({"x": 1}),
        1 | 2 => (0..random.below(5)).map(|_| constant(random)).collect(),
        _ => constant(random),
    }
}

const PATHS: [&str; 7] = ["/a", "/b", "/c", "/d", "/n/x", "/n/y", "/absent"];

/// Fields that are missing, mistyped or well typed.
fn document(random: &mut Random) -> Value {
    let mut document = json!({"n": {}});
    for path in &PATHS[..6] {
        if random.below(6) > 0 {
            let value = value(random);
            match path.strip_prefix("/n/") {
                Some(name) => document["n"][name] = value,
                None => document[&path[1..]] = value,
            }
        }
    }
    document
}

fn range(random: &mut Random) -> Value {
    let mut bounds = [constant(random), constant(random)];
    if random.below(4) > 0 {
        // Bounds of one type.
        bounds = match random.below(5) {
            0 => [json!(false), json!(true)],
            1 | 2 => [json_number(random), json_number(random)],
            _ => [text(random), text(random)],
        };
    }
    let [low, high] = bounds;
    match random.below(3) {
        0 => json!({random.pick(&["gt", "gte"]): low}),
        1 => json!({random.pick(&["lt", "lte"]): high}),
        _ => json!({random.pick(&["gt", "gte"]): low, random.pick(&["lt", "lte"]): high}),
    }
}

fn condition(random: &mut Random) -> Value {
    match random.below(9) {
        0 => json!({"eq": constant(random)}),
        1 => json!({"ne": constant(random)}),
        2..=4 => range(random),
        5 | 6 => {
            let most = random.pick(&[1, 4, 30]);
            let set: Value = (0..1 + random.below(most))
                .map(|_| constant(random))
                .collect();
            json!({random.pick(&["in", "nin"]): set})
        }
        7 => json!({"exists": random.below(2) == 0}),
        _ => json!({"contains": constant(random)}),
    }
}

/// A filter of up to `size` conditions, nested up to `depth` levels.
fn filter(random: &mut Random, size: usize, depth: usize) -> Value {
    let mut filter = json!({});
    if size <= 1 || depth == 0 {
        for _ in 0..size.min(3) {
            filter[random.pick(&PATHS)] = condition(random);
        }
        return filter;
    }
    if size > 200 {
        // Close to the most nodes: a list of small objects.
        let mut children: Vec<Value> = (0..60).map(|_| self::filter(random, 3, 0)).collect();
        // The results of all but the last few decide nothing.
        let (list, quiet) = random.pick(&[("and", "nin"), ("or", "in")]);
        for child in children.iter_mut().skip(random.below(8)) {
            for (path, condition) in child.as_object_mut().unwrap() {
                *condition = json!({quiet: [format!("none {path}"), constant(random), 7]});
            }
        }
        filter[list] = children.into();
        return filter;
    }
    match random.below(8) {
        0 => filter["not"] = self::filter(random, size - 1, depth - 1),
        kind => {
            let parts = 1 + random.below(size.min(5));
            let children: Value = (0..parts)
                .map(|_| self::filter(random, (size - 1) / parts, depth - 1))
                .collect();
            filter[if kind < 5 { "and" } else { "or" }] = children;
            if random.below(3) == 0 {
                filter[random.pick(&PATHS)] = condition(random);
            }
        }
    }
    filter
}

thread_local! {
    /// Programs that queries of this thread used.
    static PROGRAMS: Cell<usize> = const { Cell::new(0) };
    /// Whether to build programs for any number of documents.
    static ALWAYS: Cell<bool> = const { Cell::new(false) };
}

/// Whether to build a program: never when a test asks for the Rust side, so
/// that it does what a build without the feature does.
pub(super) fn selected(repaid: bool) -> bool {
    !Predicate.use_rust() && (repaid || ALWAYS.get())
}

/// Count the programs that a filter keeps.
pub(super) fn used(kept: bool) {
    PROGRAMS.set(PROGRAMS.get() + usize::from(kept));
}

/// Run with programs for any number of documents.
fn always<T>(run: impl FnOnce() -> T) -> T {
    ALWAYS.set(true);
    let result = run();
    ALWAYS.set(false);
    result
}

/// A program for every filter, also where Rust is as fast.
fn ported<'a>(scan: &'a Scan<'a>) -> Filter<'a> {
    let code = Some(Code::filter(scan));
    Filter { scan, code }
}

fn ported_test(test: &PreparedTest) -> Test<'_> {
    let code = Some(Code::test(test));
    Test { test, code }
}

fn outcome(result: Result<bool>) -> std::result::Result<bool, String> {
    result.map_err(|e| format!("{:?} {}", e.code, e.message))
}

/// Compare two evaluations at every check. Returns the checks and the result.
fn agree(
    label: &dyn std::fmt::Debug,
    makoto: impl Fn(&QueryCancellation) -> Result<bool>,
    rust: impl Fn(&QueryCancellation) -> Result<bool>,
) -> (usize, bool) {
    let mut checks = 0;
    loop {
        let [makoto, rust] = [
            outcome(makoto(&QueryCancellation::after_checks(checks))),
            outcome(rust(&QueryCancellation::after_checks(checks))),
        ];
        assert_eq!(makoto, rust, "{label:?} after {checks} checks");
        if let Ok(matched) = rust {
            return (checks, matched);
        }
        checks += 1;
    }
}

#[test]
fn words_order_like_numbers() {
    let mut random = Random(5710);
    let numbers: Vec<_> = (0..700)
        .map(|i| match NUMBERS.get(i) {
            Some(text) => text.to_string(),
            None => number(&mut random),
        })
        .map(|text| {
            let word = word(text.as_bytes());
            let value: Value = serde_json::from_str(&text).unwrap();
            let scalar = crate::scalar::scalar(Some(&value), None).unwrap();
            (text, word, scalar)
        })
        .collect();
    let mut compared = 0;
    for (a, x, left) in &numbers {
        let digits = a.bytes().filter(u8::is_ascii_digit).count();
        let places = a.split_once('.').map_or(0, |(_, places)| places.len());
        if !a.contains('e') && digits <= 16 && places <= 16 {
            assert_ne!(*x, 0, "{a} has a word");
        }
        for (b, y, right) in numbers.iter().filter(|_| *x != 0) {
            if *y != 0 {
                assert_eq!(x.cmp(y), left.cmp(right), "{a} and {b}");
                compared += 1;
            }
        }
    }
    println!("{compared} pairs of numbers");
    assert!(compared > 100_000);
}

/// The longest numbers that the kernel takes, and one more of each kind. A
/// smaller limit would pass every other test, since Rust takes over.
#[test]
fn the_longest_numbers_have_words() {
    for (longest, longer) in [
        ("12345678901234567", "123456789012345678"),
        ("99999999999999999", "100000000000000001"),
        ("-12345678901234567", "-123456789012345678"),
        ("1.2345678901234567", "1.23456789012345678"),
        ("0.1234567890123456", "0.12345678901234567"),
        // 19 bytes.
        ("-1.2345678901234567", "-12.3456789012345678"),
        ("-1234567890.1234567", "-1234567890.12345678"),
    ] {
        assert_ne!(word(longest.as_bytes()), 0, "{longest}");
        assert_eq!(word(longer.as_bytes()), 0, "{longer}");
        let value: Value = serde_json::from_str(longest).unwrap();
        let test = PreparedTest::new(&super::super::Test::Eq(&value), None).unwrap();
        let program = Code::test(&test);
        assert!(program.leaves[0].side == Side::Value && program.gains());
    }
}

/// A test makes its check after its field is read, as `Scan::evaluate` and
/// `PreparedTest::evaluate` do, and a node makes its check before.
#[test]
fn a_field_is_read_between_the_checks_of_its_node_and_its_test() {
    let present = json!({"a": 5, "b": "text", "c": [1, 2], "d": 1e40, "e": true});
    for json in [
        json!({"/a": {"eq": 5}}),
        json!({"/a": {"in": [1, 5, "x"]}}),
        json!({"/b": {"gt": "a"}}),
        json!({"/c": {"contains": 2}}),
        json!({"/d": {"gt": 5}}),
        json!({"/e": {"exists": true}}),
        json!({"/none": {"eq": 5}}),
        json!({"and": [{"/a": {"eq": 5}}, {"not": {"/b": {"eq": "x"}}}, {"/c": {"contains": 9}}]}),
        json!({"or": [{"/a": {"lt": 5}}, {"not": {"not": {"/none": {"exists": true}}}}, {"/e": {"eq": true}}]}),
    ] {
        let parsed: Json = serde_json::from_value(json.clone()).unwrap();
        let node = super::super::plan(&parsed).unwrap();
        let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
        let program = Code::filter(&scan);
        // The checks before each field, in the order of the Rust code.
        let mut expected = Vec::new();
        reference(&scan, &present, &mut 0, &mut expected);
        for (field, &(checks, path)) in expected.iter().enumerate() {
            // The last check before the field, and the first after it.
            for (allowed, fields) in [(checks - 1, field), (checks, field + 1)] {
                let read = RefCell::new(Vec::new());
                let token = QueryCancellation::after_checks(allowed);
                let result = program.run(None, &token, |path| {
                    read.borrow_mut().push(path.to_owned());
                    crate::allocation::pointer(&present, path)
                });
                assert!(result.is_err(), "{json} {path} after {allowed} checks");
                assert_eq!(
                    read.borrow().len(),
                    fields,
                    "{json} {path} after {allowed} checks"
                );
                assert!(read.borrow().iter().zip(&expected).all(|(a, b)| a == b.1));
            }
        }
        assert!(!expected.is_empty());
    }
}

/// The checks that `Scan::evaluate` makes before each field that it reads.
fn reference<'a>(
    scan: &Scan<'a>,
    document: &Value,
    checks: &mut usize,
    fields: &mut Vec<(usize, &'a str)>,
) -> bool {
    *checks += 1;
    match scan {
        Scan::All => true,
        Scan::Leaf(path, test) => {
            fields.push((*checks, path));
            let actual = crate::allocation::pointer(document, path);
            let (made, matched) = agree(
                path,
                |token| test.evaluate(actual, None, token),
                |token| test.evaluate(actual, None, token),
            );
            *checks += made;
            matched
        }
        Scan::Not(child) => !reference(child, document, checks, fields),
        Scan::And(children) => children
            .iter()
            .all(|child| reference(child, document, checks, fields)),
        Scan::Or(children) => children
            .iter()
            .any(|child| reference(child, document, checks, fields)),
    }
}

/// The unit tests count checks, which no test of the library can do. So the
/// library must run the same code: only these lines may depend on the build.
#[test]
fn the_library_runs_the_tested_code() {
    let source = include_str!("../predicate.rs");
    let mut found: Vec<_> = source
        .match_indices("cfg")
        .map(|(at, _)| {
            let line = source[..at].rfind('\n').map_or(0, |end| end + 1);
            source[line..]
                .lines()
                .take(2)
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "#[cfg(test)] let repaid = tests::selected(repaid);",
            "#[cfg(test)] mod bench;",
            "#[cfg(test)] pub(crate) mod tests;",
            "#[cfg(test)] tests::used(code.is_some());",
        ]
    );
    assert!(!source.contains("debug_assert"));
}

/// A program is built only where enough documents repay it.
#[test]
fn few_documents_build_no_program() {
    let numbers: Value = (0..256).map(|i| json!(i)).collect();
    let texts: Value = (0..256).map(|i| json!(format!("{i:03}"))).collect();
    let eight: Value = (0..8).map(|i| json!({"/n": {"lt": i}})).collect();
    for (json, least) in [
        (json!({"/n": {"eq": 5}}), Some(33)),
        (json!({"/n": {"gt": 5, "lt": 9.5}}), Some(53)),
        (json!({"/n": {"eq": null}}), Some(13)),
        (json!({"/s": {"eq": "text"}}), Some(14)),
        (json!({"/s": {"eq": "x".repeat(2560)}}), Some(24)),
        (json!({"/n": {"in": [1, 2, 3]}}), Some(133)),
        (json!({"/n": {"in": [null, 2, "3"]}}), Some(133)),
        (json!({"/n": {"in": numbers}}), Some(10_253)),
        (json!({"/s": {"in": texts}}), Some(269)),
        (json!({"and": eight}), Some(180)),
        (json!({"/n": {"gt": 5}, "/s": {"exists": true}}), Some(34)),
        (json!({"/s": {"exists": true}}), None),
        (json!({"/n": {"eq": true}}), None),
        (json!({"/n": {"in": [true, false]}}), None),
        (json!({"/n": {"contains": 5}}), None),
        // Numbers without a word stay in Rust.
        (json!({"/n": {"lt": 1e40}}), None),
        (json!({}), None),
    ] {
        let parsed: Json = serde_json::from_value(json.clone()).unwrap();
        let node = super::super::plan(&parsed).unwrap();
        let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
        let kept = |rows| {
            let kept = Filter::new(&scan, rows).code.is_some();
            if let Scan::Leaf(_, test) = &scan {
                assert_eq!(Test::new(test, rows).code.is_some(), kept, "{json}");
            }
            kept
        };
        for rows in [0, 1, 12, least.map_or(12, |rows| rows - 1)] {
            assert!(!kept(rows), "{json} for {rows} documents");
        }
        for rows in [least.unwrap_or(1 << 20), usize::MAX] {
            assert_eq!(kept(rows), least.is_some(), "{json} for {rows} documents");
            let rust = Predicate.with_rust(true, || Filter::new(&scan, rows));
            assert!(rust.code.is_none(), "{json}");
        }
    }
    // Nothing is counted for the fewest documents, and nothing is built that
    // could not gain.
    assert!(built(12, || panic!("counted"), || panic!("built")).is_none());
    assert!(built(usize::MAX, || (false, 0), || panic!("built")).is_none());
}

/// Single tests over a narrow range and filters over whole collections use
/// programs, also as queries build them.
#[test]
fn queries_use_programs_where_they_gain() {
    let bodies = (0..400)
        .map(|i| json!({"a": i, "b": if i % 9 == 0 { "a" } else { "b" }, "c": i % 10}))
        .collect();
    let collections = collection(bodies, serde_json::from_str(INDEXES).unwrap()).unwrap();
    for (filter, programs, rows) in [
        // An index keeps 45 of 400 documents, less than an eighth. The
        // range is then tested on each of them.
        (
            json!({"and": [{"/b": {"eq": "a"}}, {"/a": {"gte": 9}}]}),
            1,
            44,
        ),
        (json!({"/c": {"lt": 5}}), 1, 200),
        (json!({"/c": {"exists": true}}), 0, 400),
        (json!({"/c": {"in": (5..25).collect::<Vec<_>>()}}), 0, 200),
    ] {
        let request: QueryRequest = serde_json::from_value(json!({
            "collection": "docs", "filter": filter, "allow_scan": true, "limit": 1000,
        }))
        .unwrap();
        let before = PROGRAMS.get();
        let (result, _) = seen(&collections, &request, u64::MAX, None);
        assert_eq!(PROGRAMS.get() - before, programs, "{filter}");
        let response: Value = serde_json::from_str(&result.unwrap()).unwrap();
        assert_eq!(response["rows"].as_array().unwrap().len(), rows, "{filter}");
    }
}

#[test]
fn texts_without_a_number_have_no_word() {
    for text in [
        "", "-", ".", "1.", ".5", "--1", "+1", " 1", "1 ", "1e2", "1E2", "1.2.3", "a", "1a",
        "\u{661}", "1-", "0x1", "NaN", "inf", "1_0",
    ] {
        let word = word(text.as_bytes());
        assert_eq!(word, 0, "{text:?}");
    }
}

#[test]
fn random_filters_agree_at_every_check() {
    let mut random = Random(5711);
    let (mut filters, mut rows, mut checks, mut hits) = (0, 0, 0, 0);
    let (mut largest, mut skipped, mut routed) = (0, 0, 0);
    for (size, rounds) in [(1, 1500), (3, 1500), (12, 600), (60, 100), (250, 30)] {
        for _ in 0..rounds {
            let json = filter(&mut random, size, 16);
            let parsed: Json = match serde_json::from_value(json.clone()) {
                Ok(parsed) => parsed,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let Ok(node) = super::super::plan(&parsed) else {
                skipped += 1;
                continue;
            };
            let Ok(Some(scan)) = Scan::prepare(&node, &BTreeMap::new()) else {
                skipped += 1;
                continue;
            };
            // Also run the programs that `Filter::new` leaves to Rust.
            let program = ported(&scan);
            routed += usize::from(Filter::new(&scan, usize::MAX).code.is_some());
            largest = largest.max(count(&scan));
            for _ in 0..6 {
                let document = document(&mut random);
                let (made, matched) = agree(
                    &(&json, &document),
                    |token| program.evaluate(&document, token),
                    |token| scan.evaluate(&document, token),
                );
                rows += 1;
                checks += made;
                hits += usize::from(matched);
            }
            filters += 1;
        }
    }
    println!(
        "{filters} filters ({skipped} invalid, {routed} routed to Makoto), {rows} rows, {hits} matches, {checks} checks, at most {largest} tests"
    );
    assert!(
        filters > 3000
            && routed > filters / 2
            && routed < filters
            && hits > rows / 10
            && hits < rows * 9 / 10
            && largest > 100
    );
}

#[test]
fn filters_at_the_limits_agree() {
    let mut random = Random(5712);
    let leaf = json!({"/a": {"gte": 1}});
    // 256 nodes, and 16 levels of negation.
    let wide: Vec<Value> = (0..128).map(|i| json!({PATHS[i % 7]: {"ne": i}})).collect();
    let deep = |levels| (0..levels).fold(leaf.clone(), |inner, _| json!({"not": inner}));
    let documents: Vec<_> = (0..40).map(|_| document(&mut random)).collect();
    for (json, valid) in [
        (json!({"and": wide}), true),
        (json!({"or": (wide[..127].to_vec())}), true),
        (
            json!({"and": ([wide.clone(), vec![leaf.clone()]].concat())}),
            false,
        ),
        (deep(16), true),
        (deep(17), false),
    ] {
        let parsed: Json = serde_json::from_value(json.clone()).unwrap();
        let node = super::super::plan(&parsed);
        assert_eq!(node.is_ok(), valid);
        let Ok(node) = node else { continue };
        let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
        let program = ported(&scan);
        for document in &documents {
            agree(
                &(&json, document),
                |token| program.evaluate(document, token),
                |token| scan.evaluate(document, token),
            );
        }
    }
}

#[test]
fn tests_of_every_kind_agree() {
    use ScalarType::{Boolean, Decimal, Number, NumberArray, String, StringArray};
    let mut random = Random(5713);
    let kinds = [
        None,
        Some(Boolean),
        Some(Number),
        Some(Decimal),
        Some(String),
        Some(StringArray),
        Some(NumberArray),
    ];
    let (mut tests, mut rows, mut hits, mut direct) = (0, 0, 0, 0);
    for kind in kinds {
        for _ in 0..4000 {
            let json = json!({"/a": condition(&mut random)});
            let parsed: Json = serde_json::from_value(json.clone()).unwrap();
            let node = super::super::plan(&parsed).unwrap();
            let leaf = match &node {
                super::super::Node::Not(child) => child,
                node => node,
            };
            let super::super::Node::Leaf { test, .. } = leaf else {
                panic!("one test")
            };
            let Ok(prepared) = PreparedTest::new(test, kind) else {
                continue;
            };
            let program = ported_test(&prepared);
            direct += usize::from(program.code.as_ref().unwrap().leaves[0].side == Side::Direct);
            for i in 0..12 {
                let value = (i > 0).then(|| value(&mut random));
                let (_, matched) = agree(
                    &(kind, &json, &value),
                    |token| program.evaluate(value.as_ref(), kind, token),
                    |token| prepared.evaluate(value.as_ref(), kind, token),
                );
                rows += 1;
                hits += usize::from(matched);
            }
            tests += 1;
        }
    }
    println!("{tests} tests ({direct} direct), {rows} values, {hits} matches");
    assert!(tests > 7000 && direct < tests / 2 && hits > rows / 20);
}

/// The jumps of a small filter: one instruction for each test, no
/// instruction for `and`, `or` and `not`, and their checks on the jumps.
#[test]
fn combinators_need_no_instruction() {
    let parsed: Json = serde_json::from_value(json!({
        "/a": {"gte": 1, "lt": 5},
        "or": [{"/b": {"eq": "x"}}, {"not": {"/c": {"exists": true}}}],
    }))
    .unwrap();
    let node = super::super::plan(&parsed).unwrap();
    let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
    let Code {
        leaves,
        program,
        start,
        ..
    } = Code::filter(&scan);
    assert_eq!(leaves.len(), 3);
    assert_eq!(program.len(), 3 * WORDS);
    // The checks of the `and` and of its first leaf.
    assert_eq!(start, 2);
    let jump = |at: u64, owed: u64| at << 16 | owed;
    let jumps: Vec<_> = program
        .chunks(WORDS)
        .map(|word| [word[5], word[6]])
        .collect();
    assert_eq!(
        jumps,
        [
            [jump(1, 2), jump(4, 0)],
            [jump(3, 0), jump(2, 2)],
            [jump(4, 0), jump(3, 0)],
        ]
    );
}

#[test]
fn many_constants_stay_in_rust() {
    let long = "x".repeat(TEXTS - 1);
    for (texts, side) in [
        (vec![json!(long)], Side::Value),
        (vec![json!(long), json!("y")], Side::Value),
        (vec![json!(long), json!("yz")], Side::Direct),
        (vec![json!(long), json!(1e300)], Side::Direct),
    ] {
        let test = PreparedTest::In(
            texts
                .iter()
                .map(|text| crate::scalar::scalar(Some(text), None).unwrap())
                .collect(),
        );
        let program = ported_test(&test);
        let code = program.code.as_ref().unwrap();
        assert!(code.leaves[0].side == side);
        if side == Side::Direct {
            assert!(code.texts.is_empty() && code.program.len() == WORDS);
        }
        for value in texts.iter().chain(&[json!("y"), json!(2), json!(null)]) {
            agree(
                &"long",
                |token| program.evaluate(Some(value), None, token),
                |token| test.evaluate(Some(value), None, token),
            );
        }
    }
}

fn loan<'a>(program: &'a [u64], count: u64, texts: &'a [u8]) -> Loan<'a> {
    Loan {
        program: program.into(),
        count,
        texts: texts.into(),
    }
}

/// Whatever a program holds, the kernel stays within its limits.
#[test]
fn the_kernel_refuses_what_exceeds_its_limits() {
    let step = |program: &[u64], count, at, value: &[u8], texts: &[u8]| {
        loan(program, count, texts).step(value, 5, at)
    };
    // The last of 65,536 instructions, with the most checks on a jump.
    let most = 65_536;
    let instruction = |at: u64| [SAME, 0, 0, 1, 0, (at + 1) << 16 | 65_535, (at + 2) << 16];
    let program: Vec<u64> = (0..=most).flat_map(instruction).collect();
    for (value, next) in [(b"x", most << 32 | 65_535), (b"y", (most + 1) << 32)] {
        assert_eq!(step(&program, most, most - 1, value, b"x"), next);
        assert_eq!(step(&program, most + 1, most - 1, value, b"x"), 0);
        assert_eq!(step(&program, most, most, value, b"x"), 0);
        assert_eq!(
            step(
                &program[..7 * most as usize - 1],
                most,
                most - 1,
                value,
                b"x"
            ),
            0
        );
    }
    // Texts that end behind the constants, or before they start.
    for (place, texts, next) in [
        (2 << 32 | 3, &b"abx"[..], 1 << 32),
        (2 << 32 | 4, b"abx", 2 << 32),
        (2 << 32 | 1, b"abx", 2 << 32),
        (u64::MAX, b"abx", 2 << 32),
    ] {
        let program = [SAME, 0, 0, place, 0, 1 << 16, 2 << 16];
        assert_eq!(step(&program, 1, 0, b"x", texts), next);
    }
    // Lists that end behind the program, or before they start.
    for (from, to, next) in [
        (7, 8, 1 << 32),
        (7, 9, 2 << 32),
        (8, 7, 2 << 32),
        (0, u64::MAX, 2 << 32),
    ] {
        let program = [LISTED, 0, 0, from, to, 1 << 16, 2 << 16, 1];
        assert_eq!(step(&program, 1, 0, b"x", b"x"), next);
    }
    // Jumps back, to the same place and beyond the results.
    for hit in [0, 1, 4] {
        let mut program: Vec<u64> = (0..2).flat_map(instruction).collect();
        program[7 + 5] = hit << 16;
        assert_eq!(step(&program, 2, 1, b"x", b"x"), 0);
        assert_eq!(loan(&program, 2, b"x").decide(1, true), 0);
    }
}

/// Lists of 256 values, all that a condition accepts.
#[test]
fn the_longest_lists_agree() {
    for texts in [false, true] {
        let value = |i: usize| match texts {
            false => json!(i * 3),
            true => json!(format!("{:04}", i * 3)),
        };
        let set = |n| (0..n).map(value).collect::<Value>();
        for (n, valid) in [(255, true), (256, true), (257, false)] {
            let parsed: std::result::Result<Json, _> =
                serde_json::from_value(json!({"/a": {"in": set(n)}, "/b": {"nin": set(n)}}));
            let node = parsed.ok().filter(|_| valid || n > 256);
            let Some(json) = node else {
                assert!(!valid);
                continue;
            };
            let node = super::super::plan(&json);
            assert_eq!(node.is_ok(), valid);
            let Ok(node) = node else { continue };
            let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
            let program = ported(&scan);
            let code = program.code.as_ref().unwrap();
            assert_eq!(code.program.len(), 2 * (WORDS + n));
            assert_eq!(code.program.capacity(), code.program.len());
            for i in 0..=n {
                for absent in [json!("0001"), json!(1), value(i)] {
                    let document = json!({"a": value(i), "b": absent});
                    agree(
                        &(n, i),
                        |token| program.evaluate(&document, token),
                        |token| scan.evaluate(&document, token),
                    );
                }
            }
        }
    }
}

type Log = Rc<RefCell<Vec<String>>>;

/// Records every reservation and refuses those above a limit.
struct Ledger {
    limit: u64,
    log: Log,
}

impl QueryWorkspace for Ledger {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        self.log.borrow_mut().push(format!("peak {bytes}"));
        if bytes > self.limit {
            return Err(crate::scalar::exhausted("fixture ledger refused"));
        }
        Ok(())
    }
}

/// Records every document that a query reads, before and after the loan.
struct Recorded<'a> {
    source: ResidentSource<'a>,
    log: Log,
}

impl CollectionRecords for Recorded<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.source.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.source.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.source.visit_records(lend)
    }
}

impl DocumentSource for Recorded<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.source.indexes()
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.log.borrow_mut().push(format!("read {id}"));
        let result = self.source.with_record(id, version, cancellation, lend);
        self.log
            .borrow_mut()
            .push(format!("done {id} {}", result.is_ok()));
        result
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.log.borrow_mut().push(format!("header {after:?}"));
        self.source.header_after(after, cancellation, lend)
    }
}

pub(super) type Collections = (BTreeMap<String, CollectionState>, QueryIndexes);

/// A collection with the given bodies and indexes.
pub(super) fn collection(bodies: Vec<Value>, indexes: Value) -> Option<Collections> {
    let definition = CollectionDefinition {
        name: "docs".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}),
        strict_read_audit: false,
        indexes: serde_json::from_value(indexes).unwrap(),
    };
    let documents = bodies
        .into_iter()
        .enumerate()
        .map(|(i, body)| {
            let id = format!("{i:05}");
            let version = 1;
            (id.clone(), pending(Document { id, version, body }))
        })
        .collect();
    let state = CollectionState {
        definition: definition.into(),
        documents,
        data_epoch: 1,
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    let collections = BTreeMap::from([("docs".into(), state)]);
    let indexes = QueryIndexes::build_fixture(&collections).ok()?;
    Some((collections, indexes))
}

type Seen = (std::result::Result<String, String>, Vec<String>);

fn seen(
    (collections, indexes): &Collections,
    request: &QueryRequest,
    limit: u64,
    checks: Option<usize>,
) -> Seen {
    let log = Log::default();
    let token = checks.map_or_else(Default::default, QueryCancellation::after_checks);
    let mut memory = QueryMemory::empty(Ledger {
        limit,
        log: log.clone(),
    });
    let source = Recorded {
        source: ResidentSource {
            collection: &collections["docs"],
            indexes,
        },
        log: log.clone(),
    };
    let result = indexes
        .execute_with_cancellation(&source, request, &Limits::default(), &token, &mut memory)
        .map_err(ReadFailure::into_query_error)
        .map(|response| serde_json::to_string(&response).unwrap())
        .map_err(|e| format!("{:?} {}", e.code, e.message));
    let live = format!("held {} {}", memory.live_bytes(), memory.peak_bytes());
    log.borrow_mut().push(live);
    let log = log.borrow().clone();
    (result, log)
}

/// Compare a query that is cancelled at each check, refused each reservation,
/// or neither, with every read and reservation in order.
fn compare(collections: &Collections, request: &QueryRequest) -> (usize, usize, bool, Seen) {
    let programs = Cell::new(0);
    let both = |limit, checks| {
        let run = || seen(collections, request, limit, checks);
        let before = PROGRAMS.get();
        let rust = Predicate.with_rust(true, run);
        // The Rust side must be the reference and not the port again.
        assert_eq!(PROGRAMS.get(), before);
        let makoto = always(|| Predicate.with_rust(false, run));
        programs.set(programs.get() + PROGRAMS.get() - before);
        assert_eq!(makoto, rust, "{request:?} limit {limit} checks {checks:?}");
        // As a query decides it for itself.
        let makoto = Predicate.with_rust(false, run);
        assert_eq!(makoto, rust, "{request:?} limit {limit} checks {checks:?}");
        rust
    };
    let plain = both(u64::MAX, None);
    let mut refused = 0;
    for event in &plain.1 {
        if let Some(bytes) = event.strip_prefix("peak ") {
            let _ = both(bytes.parse::<u64>().unwrap() - 1, None);
            refused += 1;
        }
    }
    let mut checks = 0;
    loop {
        let limited = both(u64::MAX, Some(checks));
        if !matches!(&limited.0, Err(e) if e.ends_with("query work cancelled")) {
            assert_eq!(limited, plain);
            return (checks, refused, programs.get() > 0, plain);
        }
        checks += 1;
    }
}

/// Bodies whose indexed fields have one type each or are absent.
fn typed(random: &mut Random) -> Value {
    let mut body = document(random);
    let n = random.below(40);
    body["a"] = json!(n);
    body["b"] = json!(random.pick(&STRINGS));
    if random.below(5) == 0 {
        body.as_object_mut().unwrap().remove("a");
    }
    body
}

const INDEXES: &str = r#"[
    {"name": "a", "fields": [{"path": "/a", "kind": "number"}]},
    {"name": "b", "fields": [{"path": "/b", "kind": "string"}]}
]"#;

#[test]
fn complete_queries_agree_at_every_check() {
    let mut random = Random(5714);
    let (mut queries, mut failed, mut checks, mut refusals, mut reads) = (0, 0, 0, 0, 0);
    let mut ported = 0;
    for round in 0..30 {
        let bodies = (0..24).map(|_| typed(&mut random)).collect();
        let indexes = if round % 3 == 0 { "[]" } else { INDEXES };
        let collections = collection(bodies, serde_json::from_str(indexes).unwrap()).unwrap();
        for _ in 0..12 {
            let size = random.pick(&[1, 2, 5]);
            let mut json = filter(&mut random, size, 4);
            if random.below(3) == 0 {
                // A selective conjunct before a broad range on an index.
                let n = random.below(40);
                json = json!({"and": [{"/b": {"eq": "a"}}, {"/a": {"gte": n / 2}}, json]});
            }
            let request: QueryRequest = match serde_json::from_value(json!({
                "collection": "docs", "filter": json, "allow_scan": true, "limit": 50,
            })) {
                Ok(request) => request,
                Err(_) => continue,
            };
            let (made, refused, used, plain) = compare(&collections, &request);
            queries += 1;
            ported += usize::from(used);
            failed += usize::from(plain.0.is_err());
            checks += made;
            refusals += refused;
            reads += plain.1.iter().filter(|e| e.starts_with("read")).count();
        }
    }
    println!(
        "{queries} queries ({ported} use programs, {failed} fail), {checks} checks, {refusals} refusals, {reads} reads"
    );
    assert!(
        queries > 250
            && ported > queries / 4
            && failed < queries / 2
            && refusals > 0
            && reads > queries
    );
}

/// The IDs that a query returns.
fn ids(collections: &Collections, request: &Value) -> Option<Vec<String>> {
    let request: QueryRequest = serde_json::from_value(request.clone()).ok()?;
    let (result, _) = seen(collections, &request, u64::MAX, None);
    let response: Value = serde_json::from_str(&result.ok()?).unwrap();
    let rows = response["rows"].as_array().expect("rows");
    Some(
        rows.iter()
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect(),
    )
}

#[test]
fn full_scans_agree_with_indexed_plans() {
    let mut random = Random(5715);
    let (mut queries, mut rows) = (0, 0);
    for _ in 0..20 {
        let bodies: Vec<_> = (0..200).map(|_| typed(&mut random)).collect();
        let indexed = collection(bodies.clone(), serde_json::from_str(INDEXES).unwrap()).unwrap();
        let scanned = collection(bodies, json!([])).unwrap();
        for _ in 0..40 {
            // Constants of the type of their index, on indexed fields only.
            let leaf = |random: &mut Random| {
                let n = random.below(40);
                match random.below(6) {
                    0 => json!({"/a": {"eq": n}}),
                    1 => json!({"/a": {random.pick(&["gt", "gte"]): n}}),
                    2 => json!({"/a": {"in": [n, n / 2, n + 3]}}),
                    3 => json!({"/b": {"eq": random.pick(&STRINGS)}}),
                    4 => json!({"/b": {random.pick(&["lt", "lte"]): random.pick(&STRINGS)}}),
                    _ => json!({"/b": {"in": [random.pick(&STRINGS), random.pick(&STRINGS)]}}),
                }
            };
            let [a, b, c, d] = std::array::from_fn(|_| leaf(&mut random));
            let filter = random.pick(&[0, 1, 2]);
            let filter = match filter {
                0 => json!({"and": [a, {"or": [b, c]}, {"not": d}]}),
                1 => json!({"or": [a, {"and": [b, c]}, {"not": d}]}),
                _ => json!({"and": [a, {"not": {"or": [b, c, d]}}]}),
            };
            let request = json!({
                "collection": "docs", "filter": filter, "allow_scan": true, "limit": 500,
            });
            let [index, scan] = [&indexed, &scanned].map(|from| ids(from, &request).unwrap());
            assert_eq!(index, scan, "{filter}");
            queries += 1;
            rows += scan.len();
        }
    }
    println!("{queries} queries with {rows} rows");
    assert_eq!(queries, 800);
    assert!(rows > queries);
}
