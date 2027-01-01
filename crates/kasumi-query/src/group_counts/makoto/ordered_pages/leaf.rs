//! Compare stored ID and value order, restriction and fallback with a full scan.
use super::{
    Filter, FixtureQueries, QueryIndexes,
    candidate::fixture,
    json, pending_document_mut,
    stored::{
        Visit::{List, Range, Rows, Unsupported},
        run,
    },
};
use crate::{
    paired_bench::{CountLeafLimit, CountLeafMode, CountLeafOrder, CountLeafPartial},
    structured::posting::leaf::take_leaf,
};

fn queries(timed: bool) {
    const LIMIT: u8 = 1;
    const MODE: u8 = 2;
    const ORDER: u8 = 4;
    const PARTIAL: u8 = 8;
    const EMPTY: u8 = MODE | PARTIAL;
    const VALUES: u8 = EMPTY | LIMIT;
    const IDS: u8 = VALUES | ORDER;
    const FULL: (u8, usize) = (LIMIT | MODE | ORDER, 1);

    // Posting i contains i, i+4, ..., i+60, so each new value takes
    // the source backwards in ID order. The result page remains sorted.
    let mut data = fixture();
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    for i in 0..64 {
        pending_document_mut(docs.get_mut(&format!("{i:03}")).unwrap()).body["bucket"] =
            json!(i % 4);
    }
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();

    let bucket = |i: usize| Filter::new().eq("/bucket", i);
    let left = || Filter::new().contains("/tags", "left");
    let cases = [
        (
            "single",
            Filter::new().eq("/serial", 7),
            1,
            1,
            VALUES,
            (LIMIT | MODE, 1),
            vec![Rows(1)],
        ),
        ("equal", bucket(2), 16, 16, IDS, FULL, vec![Rows(16)]),
        ("contains", left(), 24, 24, IDS, FULL, vec![Rows(24)]),
        (
            "range",
            Filter::new().gt("/bucket", 0).lte("/bucket", 2),
            32,
            32,
            VALUES,
            (LIMIT | MODE, 2),
            vec![Range(16), Range(16)],
        ),
        (
            "list",
            Filter::new().is_in("/bucket", [3, 1, 3, 99]),
            32,
            32,
            VALUES,
            (LIMIT | MODE, 2),
            vec![List(16), List(16)],
        ),
        (
            "restrict",
            left().and(bucket(0)),
            16,
            6,
            IDS,
            FULL,
            vec![Rows(16), Rows(24)],
        ),
        (
            "subset",
            left().is_in("/bucket", [3, 0, 2]),
            24,
            18,
            IDS,
            FULL,
            vec![Rows(24), List(16), List(16), List(16)],
        ),
        // The last posting lends 32 IDs but none survive. Returning false
        // after those visits still counts as a partial posting.
        (
            "filtered",
            bucket(1).contains("/tags", "even"),
            16,
            0,
            IDS,
            FULL,
            vec![Rows(16), Rows(32)],
        ),
        (
            "absent",
            Filter::new().eq("/serial", 99),
            0,
            0,
            EMPTY,
            (0, 0),
            vec![Rows(0)],
        ),
        (
            "fallback",
            Filter::new().exists("/serial"),
            64,
            64,
            EMPTY,
            (EMPTY, 1),
            vec![Unsupported],
        ),
    ];
    run(
        data,
        "leaf",
        cases,
        &[
            (CountLeafLimit, "limit_query", LIMIT),
            (CountLeafMode, "mode_query", MODE),
            (CountLeafOrder, "order_query", ORDER),
            (CountLeafPartial, "partial_query", PARTIAL),
        ],
        take_leaf,
        timed,
    );
}

#[test]
fn leaf_queries_check_order_restriction_and_partial_results() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode stored leaf decisions in complete count queries"]
fn bench_makoto_leaf_queries() {
    queries(true);
}
