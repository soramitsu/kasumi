#!/bin/bash
# Compare every flag read and reservation of grouped counts between a library
# without and with makoto-joint. The library is built without cfg(test) from a
# copy whose QueryCancellation::check records its caller and can cancel.
# usage: joint-sequences.sh TREE WORK, with an absolute WORK outside of TREE
set -e
TREE=$1 WORK=$2
mkdir -p $WORK; rsync -a --delete --exclude target --exclude .git --exclude .lake $TREE/ $WORK/tree/
cd $WORK/tree
python3 - <<'E'
p="crates/kasumi-query/src/cancellation.rs"; s=open(p).read()
a="    pub fn check(&self) -> Result<()> {\n"
assert s.count(a)==1
s=s.replace(a,"    #[track_caller]\n    pub fn check(&self) -> Result<()> {\n        if trace(format!(\"check {}\", std::panic::Location::caller().file())) {\n            self.cancel();\n        }\n")
s+='''
thread_local! {
    pub static TRACE: std::cell::RefCell<(Vec<String>, usize)> = const { std::cell::RefCell::new((Vec::new(), usize::MAX)) };
}
/// Record an event. Whether the query shall stop at it.
pub fn trace(event: String) -> bool {
    TRACE.with_borrow_mut(|(events, stop)| {
        events.push(event.replace("joint_counts/makoto.rs", "joint_counts.rs"));
        events.len() - 1 == *stop
    })
}
'''
open(p,"w").write(s)
p="crates/kasumi-query/src/lib.rs"; s=open(p).read()
assert s.count("mod cancellation;")==1
open(p,"w").write(s.replace("mod cancellation;","pub mod cancellation;"))
E
cat > crates/kasumi-query/tests/sequences.rs <<'E'
#[allow(dead_code)]
mod joint;
use joint::*;
use kasumi_query::{QueryCancellation, cancellation::{TRACE, trace}};
use serde_json::{Value, json};

fn pair(row: usize, class: usize) -> (Value, Value) {
    (json!(format!("r{row:02}")), json!(class))
}
fn run(from: &Documents, indexes: &kasumi_query::QueryIndexes, filter: &Value, group: &str, stop: usize) -> (String, usize, usize, usize) {
    TRACE.set((Vec::new(), stop));
    let found = count(from, indexes, filter, group, Stop::Never, &QueryCancellation::default());
    let events = TRACE.take().0;
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&(format!("{:?}", found.groups), &events), &mut hash);
    let joint = events.iter().filter(|event| event.contains("joint_counts.rs")).count();
    let checks = events.iter().filter(|event| event.starts_with("check ")).count();
    let digest = std::hash::Hasher::finish(&hash);
    (format!("{} events, {checks} checks, {joint} joint, {digest:016x}\n", events.len()), events.len(), checks, joint)
}
#[test]
fn sequences() {
    let _ = trace;
    let (mut out, mut joint, mut all) = (String::new(), 0, 0);
    for (rows, classes) in [(3, 2), (8, 3), (20, 5), (31, 8), (64, 8)] {
        let mut from = Documents::new((0..640).map(|i| pair(i % rows, i / rows % classes)));
        let mut indexes = from.build();
        for change in 0..3 {
            let keys = |n: usize| -> Vec<Value> { (0..n).map(|r| pair(r * 7 % rows, 0).0).collect() };
            let mut cases = Vec::new();
            for n in [0, 1, 2, rows / 2, rows, rows + 3] {
                cases.push((json!({ROW: {"in": keys(n)}}), CLASS));
                cases.push((json!({CLASS: {"in": (0..n.min(classes + 1)).collect::<Vec<_>>()}}), ROW));
            }
            cases.push((json!({ROW: {"eq": "r00"}}), CLASS));
            cases.push((json!({CLASS: {"eq": 1}}), ROW));
            cases.push((json!({"or": [{ROW: {"eq": "r00"}}, {ROW: {"in": ["r02", "r00"]}}]}), CLASS));
            cases.push((json!({"or": [{CLASS: {"eq": 1}}, {CLASS: {"in": [0, 77]}}]}), ROW));
            cases.push((json!({ROW: {"gte": "r01"}}), CLASS));
            cases.push((json!({"or": [{ROW: {"eq": "r00"}}, {CLASS: {"eq": 1}}]}), CLASS));
            cases.push((json!({"and": [{ROW: {"eq": "r00"}}, {CLASS: {"eq": 1}}]}), CLASS));
            for not in cases.clone() {
                cases.push((json!({"not": not.0}), not.1));
            }
            for (filter, group) in cases {
                out += &format!("{rows}x{classes} {change} {filter} {group}\n");
                let whole = run(&from, &indexes, &filter, group, usize::MAX);
                joint += whole.3;
                all += whole.2;
                out += &whole.0;
                let events = whole.1;
                // Cancel at every check and see how far the query goes on.
                for stop in 0..events {
                    out += &run(&from, &indexes, &filter, group, stop).0;
                }
            }
            let before = from.clone();
            // A new row and class where there is room, then a changed class.
            let next = if change == 0 { pair(rows.min(63), classes.min(7)) } else { pair(1, 0) };
            from.put(5, Some(next));
            indexes = from.update(&indexes, &before, 5);
        }
    }
    println!("{} lines, {all} checks in whole queries, {joint} of them in the joint table", out.lines().count());
    std::fs::write(std::env::var("OUT").unwrap(), out).unwrap();
}
E
python3 - <<'E'
p="crates/kasumi-query/tests/joint/mod.rs"; s=open(p).read()
a="    fn note(&self, event: Event) -> bool {\n"; assert s.count(a)==1
s=s.replace(a,a+'''        let stops = kasumi_query::cancellation::trace(match &event {
            Event::Read(id) => format!("read {id}"),
            Event::Reserve(bytes) => format!("reserve {bytes}"),
        });
        if stops {
            self.token.cancel();
        }
''')
open(p,"w").write(s)
E
export CARGO_TARGET_DIR=$WORK/target; unset XDG_CACHE_HOME
for f in off on; do
  OUT=$WORK/$f.txt nice cargo test --release --locked --offline -p kasumi-query $([ $f = on ] && echo --features makoto-joint) --test sequences -- --nocapture 2>&1 | grep -E "lines,|test |error|panicked"
done
shasum -a 256 $WORK/off.txt $WORK/on.txt; cmp $WORK/off.txt $WORK/on.txt && echo "equal sequences"
