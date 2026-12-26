"""share.py TREE: a scratch test that measures how much of a sorted query the sort takes."""
import sys
A=sys.argv[1]+"/crates/kasumi-query/src/"
def e(p,*r):
    s=open(A+p).read()
    for a,b in r:
        assert s.count(a)==1,(p,s.count(a),a); s=s.replace(a,b)
    open(A+p,"w").write(s)
e("lib.rs",("    cancellation::sort(&mut ordered, cancellation, |left, right| {\n","    let start = std::time::Instant::now();\n    cancellation::sort(&mut ordered, cancellation, |left, right| {\n"),
("    memory.release(decimal_scratch)?;\n    // Keys are only","    SORT_NS.fetch_add(start.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);\n    memory.release(decimal_scratch)?;\n    // Keys are only"),
("struct OrderedRow<'a> {","pub(crate) static SORT_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);\n\nstruct OrderedRow<'a> {"))
s=open(A+"group_counts/topk/bench.rs").read()
s+='''
#[test]
#[ignore = "share of the sort in sorted document queries"]
fn share_of_document_sort() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut random = Random(5613);
    for n in [100, 1_000, 5_000] {
        // One document for each key, or ten for each.
        for (keys, counts) in [("unique", vec![1; n]), ("tens", vec![10; n / 10])] {
            let mut collections = collection(&counts);
            let state = collections.0.get_mut("docs").unwrap();
            // Keys that do not follow the IDs.
            state.documents = state
                .documents
                .iter()
                .map(|(id, document)| {
                    let mut document = document.clone();
                    let key = random.next();
                    if keys == "unique" {
                        std::sync::Arc::make_mut(&mut document).body["a"] = json!(format!("key-{key:016x}"));
                        std::sync::Arc::make_mut(&mut document).body["b"] = json!(key >> 20);
                    }
                    (id.clone(), document)
                })
                .collect();
            let indexes = QueryIndexes::build_fixture(&collections.0).unwrap();
            for sort in [&["/a"][..], &["-/b"], &["/b", "/a"]] {
                for limit in [10, 100] {
                    let request: QueryRequest = serde_json::from_value(json!({
                        "collection": "docs", "filter": {}, "sort": sort, "limit": limit,
                    }))
                    .unwrap();
                    let source = ResidentSource { collection: &collections.0["docs"], indexes: &indexes };
                    let (mut total, mut sorts) = (Vec::new(), Vec::new());
                    for _ in 0..41 {
                        let mut memory = query_memory();
                        crate::SORT_NS.store(0, Relaxed);
                        let start = Instant::now();
                        black_box(
                            indexes
                                .execute_with_cancellation(&source, &request, &Limits::default(), &QueryCancellation::default(), &mut memory)
                                .ok()
                                .unwrap(),
                        );
                        total.push(start.elapsed().as_nanos() as u64);
                        sorts.push(crate::SORT_NS.load(Relaxed));
                    }
                    total.sort_unstable();
                    sorts.sort_unstable();
                    println!("SHARE n={n} {keys} sort={sort:?} limit={limit} query_ns={} sort_ns={} share={:.3}", total[20], sorts[20], sorts[20] as f64 / total[20] as f64);
                }
            }
        }
    }
}
'''
open(A+"group_counts/topk/bench.rs","w").write(s)
