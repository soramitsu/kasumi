use super::*;

// Zero and -1 stand for explicit null and absent. All other classes are
// numbers represented as exact decimal strings in the indexed fixture.
fn class(row: usize) -> i8 {
    match row % 16 {
        0..=9 => 1,
        10..=11 => 2,
        12 => 3,
        13 => 4,
        14 => 0,
        _ => -1,
    }
}

fn status(row: usize) -> &'static str {
    ["east", "north", "west"][(row / 7) % 3]
}

fn fixture() -> (Collections, QueryIndexes) {
    let mut data = collection(MIN_ROWS, false, |row| {
        let mut body = json!({"attrs":{"g/~":status(row)}});
        match class(row) {
            -1 => (),
            0 => body["f/~"] = Value::Null,
            1 => body["f/~"] = json!(["1.00", "0.1e1", "1"][row % 3]),
            n => body["f/~"] = json!(format!("{n}.0")),
        }
        body
    });
    let definition = Arc::make_mut(&mut data.get_mut("docs").unwrap().definition);
    definition.indexes[0].fields[0].kind = ScalarType::Decimal;
    let indexes = QueryIndexes::build_fixture(&data).unwrap();
    assert!(indexes.collections["docs"].structured.joint.is_some());
    (data, indexes)
}

fn check_result(
    data: &Collections,
    indexes: &QueryIndexes,
    filter: Filter,
    grouped: &str,
    cap: usize,
    accept: impl Fn(usize) -> bool,
) {
    let mut expected = BTreeMap::<Option<String>, usize>::new();
    for row in (0..MIN_ROWS).filter(|&row| accept(row)) {
        let label = if grouped == GROUP {
            Some(json!(status(row)))
        } else {
            match class(row) {
                -1 => None,
                0 => Some(Value::Null),
                n => Some(json!(n.to_string())),
            }
        };
        *expected.entry(label.map(|v| v.to_string())).or_default() += 1;
    }
    let request = QueryRequest::new("docs")
        .filter(filter)
        .group_by([grouped])
        .aggregate("n", Aggregation::count());
    let limits = Limits {
        max_query_candidates: cap,
        ..Limits::default()
    };
    let result = indexes.execute_fixture(data, &request, &limits).unwrap();
    assert_eq!(result.aggregates.len(), expected.len());
    let actual: BTreeMap<_, _> = result
        .aggregates
        .iter()
        .map(|row| {
            (
                row["group"].pointer(grouped).map(Value::to_string),
                row["values"]["n"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn union_deduplicates_overlapping_branches_and_equivalent_decimal_spellings() {
    let (data, indexes) = fixture();
    let eq = Filter::new().eq(FILTER, "1.0");
    let alternatives = Filter::or([
        eq.clone(),
        Filter::new().is_in(FILTER, ["0.1e1", "2.000", "2e0"]),
        eq,
        Filter::new().eq(FILTER, "3.00"),
    ]);
    let matched = |row| matches!(class(row), 1..=3);
    check_result(
        &data,
        &indexes,
        alternatives,
        GROUP,
        (0..MIN_ROWS).filter(|&row| matched(row)).count(),
        matched,
    );
    let status_union = Filter::or([
        Filter::new().eq(GROUP, "east"),
        Filter::new().is_in(GROUP, ["west", "east", "west"]),
    ]);
    check_result(&data, &indexes, status_union, FILTER, MIN_ROWS, |row| {
        status(row) != "north"
    });
}

#[test]
fn complement_enforces_both_intermediate_and_output_candidate_limits() {
    let (data, indexes) = fixture();
    // The first operand excludes the majority. The second keeps the majority.
    // The third repeats a class between branches and excludes explicit null.
    let cases: [(Filter, &[i8]); 3] = [
        (!Filter::new().eq(FILTER, "1.000"), &[1]),
        (
            Filter::new().not_in(FILTER, ["2.0", "2.00", "3e0"]),
            &[2, 3],
        ),
        (
            !Filter::or([
                Filter::new().eq(FILTER, "1e0"),
                Filter::new().is_in(FILTER, [json!("1.0"), Value::Null]),
            ]),
            &[1, 0],
        ),
    ];
    for (filter, excluded) in cases {
        let excluded_count = (0..MIN_ROWS)
            .filter(|&i| excluded.contains(&class(i)))
            .count();
        let cap = excluded_count.max(MIN_ROWS - excluded_count);
        check_result(&data, &indexes, filter.clone(), GROUP, cap, |row| {
            !excluded.contains(&class(row))
        });
        let limits = Limits {
            max_query_candidates: cap - 1,
            ..Limits::default()
        };
        let error = indexes
            .execute_fixture(&data, &query(filter), &limits)
            .unwrap_err();
        assert_eq!(error.message, "query candidate budget exceeded");
    }
}

#[test]
fn union_across_different_axes_preserves_overlapping_and_single_branch_matches() {
    let (data, indexes) = fixture();
    let filter = Filter::or([
        Filter::new().eq(FILTER, "4.0"),
        Filter::new().eq(GROUP, "west"),
    ]);
    check_result(&data, &indexes, filter, GROUP, MIN_ROWS, |row| {
        class(row) == 4 || status(row) == "west"
    });
}
