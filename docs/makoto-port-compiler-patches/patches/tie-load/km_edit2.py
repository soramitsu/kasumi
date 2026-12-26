"""km_edit2.py: measurement-only benchmark over many selections, added to km (after km_edit.py). Not part of any patch.
word_query_many: 25 different selections of 158 neighbouring IDs, one query each per batch. word_query_first / _mid: one of them replayed."""
import pathlib
W = pathlib.Path(__file__).parent; C = W / "km/crates/kasumi-query/src/group_counts"
p = C / "makoto/query_bench.rs"; s = p.read_text()
a = '''                    "selected".to_owned()
                } else {
'''
assert s.count(a) == 1
s = s.replace(a, '''                    "selected".to_owned()
                } else if matches == 0 && i < SELECTIONS * 158 {
                    format!("run-{:02}", i / 158)
                } else {
''')
s = s.replace("pub(in crate::group_counts) fn fixture_by_id(", "pub(in crate::group_counts) const SELECTIONS: usize = 25;\npub(in crate::group_counts) fn fixture_by_id(", 1)
p.write_text(s)
p = C / "classify/word_queries.rs"; s = p.read_text()
s += '''
#[test]
#[ignore = "paired release-mode grouped-count queries over many selections"]
fn bench_makoto_many_selections() {
    use super::super::makoto::query_bench::SELECTIONS;
    let limits = Limits::default();
    for (name, shape) in [
        ("overlap9", Shape::Overlap9),
        ("overlap15", Shape::Overlap15),
        ("pair16", Shape::Pair16),
        ("mixed15", Shape::Mixed15),
    ] {
        let rows = fixture_by_id(Some((4, 0)), |i| shape.id(i));
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        let field = &tree.fields["/region"];
        let postings: Vec<_> = field.entries.values().enumerate().map(|(i, p)| (p, i)).collect();
        let segment = |k: usize| format!("run-{k:02}");
        let requests: Vec<_> = (0..SELECTIONS)
            .map(|k| {
                QueryRequest::new("orders")
                    .filter(Filter::new().eq("/segment", segment(k)))
                    .group_by(["/region"])
                    .aggregate("rows", Aggregation::count())
                    .sort_desc("/values/rows")
            })
            .collect();
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        for (k, request) in requests.iter().enumerate() {
            let Posting::Many(ids) = &tree.fields["/segment"].entries[&Scalar::String(segment(k).into())] else {
                panic!("expected a resident posting")
            };
            assert_eq!(ids.len(), 158);
            let (lo, hi) = (ids.get_min().unwrap(), ids.get_max().unwrap());
            assert_eq!(classify::shared_interval_offset(lo, hi, &postings), None);
            assert_eq!(lookup(lo.len(), lo.len(), hi.len(), 158), Lookup::Inspect);
            let previous = FORCE.replace(Some(Force::Documents));
            let oracle = execute(request);
            FORCE.set(previous);
            let oracle = oracle.unwrap();
            for rust in [false, true] {
                Counts.with_rust(rust, || assert_eq!(execute(request).unwrap(), oracle, "{name} {k}"));
            }
            // The late path of the measurement copy.
            crate::paired_bench::CountLate
                .with_rust(true, || assert_eq!(execute(request).unwrap(), oracle, "{name} {k}"));
        }
        for (label, cases, repeats) in
            [("many", &requests[..], 1), ("first", &requests[..1], 4), ("mid", &requests[12..13], 4)]
        {
            compare(
                &format!("word_query_{label}_{name}"),
                cases,
                repeats,
                |q| Counts.with_rust(false, || execute(q).unwrap()),
                |q| Counts.with_rust(true, || execute(q).unwrap()),
            );
        }
    }
}
'''
p.write_text(s)
