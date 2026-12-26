//! Everything that a caller of the library can observe about grouped counts through the joint table,
//! from a library without cfg(test). Run once without and once with makoto-joint and compare the files.
//! usage: seq log OUT | seq gaps OUT
use kasumi_query::{trace, *};
use kasumi_types::*;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::fmt::Write as _;
use std::io::Write as _;
use std::rc::Rc;

const ROW: &str = "/row";
const CLASS: &str = "/class";

#[derive(Clone)]
struct Docs {
    definition: CollectionDefinition,
    documents: BTreeMap<String, Document>,
}
impl Docs {
    fn new(kinds: [&str; 2], bodies: impl Iterator<Item = Value>) -> Self {
        let definition = serde_json::from_value(json!({
            "name": "docs", "schema": {"type": "object"}, "write_mode": "mutable",
            "retention_class": "operational", "strict_read_audit": false, "indexes": [
                {"name": "row", "fields": [{"path": ROW, "kind": kinds[0]}]},
                {"name": "class", "fields": [{"path": CLASS, "kind": kinds[1]}]},
                {"name": "size", "fields": [{"path": "/size", "kind": "number"}]},
            ],
        }))
        .unwrap();
        let mut docs = Self { definition, documents: BTreeMap::new() };
        for (i, body) in bodies.enumerate() {
            docs.put(i, Some(body));
        }
        docs
    }
    fn put(&mut self, i: usize, body: Option<Value>) {
        let id = format!("{i:05}");
        let Some(body) = body else {
            self.documents.remove(&id);
            return;
        };
        let version = self.documents.get(&id).map_or(1, |old| old.version + 1);
        self.documents.insert(id.clone(), Document { id, version, body });
    }
}

#[derive(Clone)]
struct Space {
    count: Rc<Cell<usize>>,
    refuse: usize,
}
impl QueryWorkspace for Space {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        let n = self.count.replace(self.count.get() + 1);
        trace::note(format!("peak {n} {bytes}"));
        if n == self.refuse {
            return Err(Error::new(ErrorCode::ResourceExhausted, format!("refused {bytes}")));
        }
        Ok(())
    }
}

struct Lent<'a>(&'a Docs);
impl CollectionRecords for Lent<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.0, "fixture", "incarnation", "docs")
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.0.definition
    }
    fn visit_records(&self, mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>) -> ReadResult<(), Infallible> {
        for (id, document) in &self.0.documents {
            lend(id, Record::Live(document))?;
        }
        Ok(())
    }
}
struct Source<'a>(&'a Docs, &'a QueryIndexes);
impl CollectionRecords for Source<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.0, "fixture", "incarnation", "docs")
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.0.definition
    }
    fn visit_records(&self, lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>) -> ReadResult<(), Infallible> {
        Lent(self.0).visit_records(lend)
    }
}
impl DocumentSource for Source<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.1
    }
    fn with_record<T>(&self, id: &str, version: Option<u64>, _: &QueryCancellation, lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>) -> ReadResult<T, Infallible> {
        trace::note(format!("read {id} {version:?}"));
        Ok(lend(self.0.documents.get(id).map(Record::Live))?)
    }
    fn header_after<T>(&self, after: Option<&str>, _: &QueryCancellation, lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>) -> ReadResult<T, Infallible> {
        trace::note(format!("header after {after:?}"));
        let next = self.0.documents.values().find(|each| after.is_none_or(|after| each.id.as_str() > after));
        Ok(lend(next.map(|d| Header { id: &d.id, version: d.version, kind: RecordKind::Live }))?)
    }
}
struct Changes<'a> {
    before: &'a Docs,
    after: &'a Docs,
    ids: &'a BTreeSet<String>,
    indexes: &'a QueryIndexes,
}
impl DocumentChanges for Changes<'_> {
    type Failure = Infallible;
    fn old_identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.before, "fixture", "incarnation", "docs")
    }
    fn new_identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.after, "fixture", "incarnation", "docs")
    }
    fn old_definition(&self) -> &CollectionDefinition {
        &self.before.definition
    }
    fn new_definition(&self) -> &CollectionDefinition {
        &self.after.definition
    }
    fn indexes(&self) -> &QueryIndexes {
        self.indexes
    }
    fn visit_changes(&self, mut lend: impl for<'a> FnMut(DocumentDelta<'a>) -> Result<()>) -> ReadResult<(), Infallible> {
        for id in self.ids {
            lend(DocumentDelta {
                id,
                old: self.before.documents.get(id).map(Record::Live),
                new: self.after.documents.get(id).map(Record::Live),
            })?;
        }
        Ok(())
    }
}

struct Out {
    file: std::io::BufWriter<std::fs::File>,
    queries: usize,
    stops: usize,
    refusals: usize,
    writes: usize,
}

fn run(docs: &Docs, indexes: &QueryIndexes, request: &QueryRequest, limits: &Limits, stop: usize, refuse: usize) -> (String, Vec<String>, usize, usize) {
    let space = Space { count: Rc::default(), refuse };
    let mut memory = QueryMemory::empty(space.clone());
    let token = QueryCancellation::default();
    trace::start(1, stop);
    let result = indexes.execute_with_cancellation(&Source(docs, indexes), request, limits, &token, &mut memory);
    let (log, polls) = trace::finish();
    let result = match result {
        Ok(response) => format!("ok {}", serde_json::to_string(&response).unwrap()),
        Err(error) => format!("error {error:?}"),
    };
    let result = format!("{result} live={} peak={} cancelled={}", memory.live_bytes(), memory.peak_bytes(), token.is_cancelled());
    (result, log, polls, space.count.get())
}

/// The complete log of a query, then the result and the counts of events for each place where it is
/// cancelled and for each reservation that is refused.
fn query(out: &mut Out, name: &str, docs: &Docs, indexes: &QueryIndexes, request: &QueryRequest, limits: &Limits, everywhere: bool) {
    let (result, log, polls, peaks) = run(docs, indexes, request, limits, usize::MAX, usize::MAX);
    out.queries += 1;
    writeln!(out.file, "Q {name}").unwrap();
    for event in &log {
        writeln!(out.file, "{event}").unwrap();
    }
    writeln!(out.file, "= {result}").unwrap();
    if !everywhere {
        return;
    }
    let short = |log: &[String]| {
        let of = |kind: &str| log.iter().filter(|event| event.starts_with(kind)).count();
        format!("events={} polls={} reads={} peaks={} reserve={} release={} charges={} last={:?}", log.len(), of("poll"), of("read"), of("peak"), of("reserve"), of("release"), of("charge"), log.last())
    };
    let all = if polls > 400 { 7 } else { 1 };
    for stop in (0..polls).step_by(all) {
        let (result, log, _, _) = run(docs, indexes, request, limits, stop, usize::MAX);
        out.stops += 1;
        writeln!(out.file, "C {stop} {} = {result}", short(&log)).unwrap();
    }
    for refuse in 0..peaks {
        let (result, log, _, _) = run(docs, indexes, request, limits, usize::MAX, refuse);
        out.refusals += 1;
        writeln!(out.file, "R {refuse} {} = {result}", short(&log)).unwrap();
    }
}

fn random(state: &mut u64) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as usize
}

/// Keys of the two fields by kind. Position 0 is null, position 1 is absent where `gaps` says so.
fn key(kind: &str, i: usize, gaps: bool) -> Option<Value> {
    match (gaps, i) {
        (true, 0) => Some(Value::Null),
        (true, 1) => None,
        _ => Some(match kind {
            "string" => json!(format!("k{i:02}")),
            "number" => serde_json::from_str(&format!("{}.5", i as i64 * 3 - 7)).unwrap(),
            "decimal" => json!(format!("{}.25", i as i64 * 3 - 7)),
            _ => json!(i % 2 == 0),
        }),
    }
}
/// The same key written otherwise, where the kind allows it.
fn again(kind: &str, i: usize, gaps: bool) -> Value {
    match key(kind, i, gaps) {
        Some(Value::Number(n)) => serde_json::from_str(&format!("{n}00")).unwrap(),
        Some(Value::String(text)) if kind == "decimal" => json!(format!("{text}00")),
        other => other.unwrap_or(Value::Null),
    }
}
fn body(kinds: [&str; 2], row: usize, class: usize, gaps: bool, i: usize) -> Value {
    let mut body = json!({"size": i % 50});
    if let Some(value) = key(kinds[0], row, gaps) {
        body["row"] = value;
    }
    if let Some(value) = key(kinds[1], class, gaps) {
        body["class"] = value;
    }
    body
}

/// Filters on one field.
fn filters(path: &str, kind: &str, size: usize, gaps: bool) -> Vec<(String, Value)> {
    let k = |i: usize| again(kind, i, gaps);
    let plain = |i: usize| key(kind, i, gaps).unwrap_or(Value::Null);
    let keys = |n: usize| (0..n).map(|i| plain(i * size / n)).collect::<Vec<_>>();
    let wrong = if kind == "string" || kind == "decimal" { json!(5) } else { json!("text") };
    let other = if path == ROW { CLASS } else { ROW };
    let unknown = match kind {
        "string" => json!("zz"),
        "decimal" => json!("1000"),
        "number" => json!(1000),
        _ => Value::Null,
    };
    let mut many: Vec<Value> = (0..256).map(|i| k(i % size)).collect();
    many[255] = unknown.clone();
    let mut out = vec![
        ("eq first", json!({path: {"eq": plain(0)}})),
        ("eq last", json!({path: {"eq": k(size - 1)}})),
        ("eq null", json!({path: {"eq": null}})),
        ("eq unknown", json!({path: {"eq": unknown}})),
        ("eq wrong", json!({path: {"eq": wrong}})),
        ("ne last", json!({path: {"ne": k(size - 1)}})),
        ("in two", json!({path: {"in": [k(size - 1), k(0)]}})),
        ("in twice", json!({path: {"in": [plain(1), k(1), plain(size - 1), k(1)]}})),
        ("in half", json!({path: {"in": keys(size.div_ceil(2))}})),
        ("in all", json!({path: {"in": keys(size)}})),
        ("in none", json!({path: {"in": []}})),
        ("in 256", json!({path: {"in": many.clone()}})),
        ("in wrong second", json!({path: {"in": [plain(0), wrong, unknown]}})),
        ("nin two", json!({path: {"nin": [k(0), k(size - 1)]}})),
        ("nin none", json!({path: {"nin": []}})),
        ("nin all", json!({path: {"nin": keys(size)}})),
        ("nin 256", json!({path: {"nin": many.clone()}})),
        ("not in half", json!({"not": {path: {"in": keys(size.div_ceil(2))}}})),
        ("not not", json!({"not": {"not": {path: {"eq": plain(0)}}}})),
        ("or same", json!({"or": [{path: {"eq": k(0)}}, {path: {"in": [k(size - 1), k(0)]}}]})),
        ("or not", json!({"not": {"or": [{path: {"eq": k(0)}}, {path: {"eq": k(1)}}]}})),
        ("or other", json!({"or": [{path: {"eq": k(0)}}, {other: {"exists": true}}]})),
        ("or range", json!({"or": [{path: {"eq": k(0)}}, {path: {"gte": k(1)}}]})),
        ("or wrong", json!({"or": [{path: {"eq": k(0)}}, {path: {"eq": wrong}}]})),
        ("and", json!({path: {"eq": k(0)}, other: {"exists": true}})),
        ("both", json!({path: {"in": [k(0), k(1)], "ne": k(0)}})),
        ("exists", json!({path: {"exists": true}})),
        ("absent", json!({path: {"exists": false}})),
        ("other field", json!({"/size": {"lt": 20}})),
        ("undeclared", json!({"/none": {"eq": 1}})),
        ("nothing", json!({})),
    ];
    if kind != "boolean" {
        out.push(("range", json!({path: {"gte": k(size / 2)}})));
    }
    let mut over = many;
    over.push(json!(null));
    out.push(("in 257", json!({path: {"in": over}})));
    out.into_iter().map(|(name, filter)| (format!("{path} {name}"), filter)).collect()
}

fn base(filter: &Value, group: &str) -> QueryRequest {
    QueryRequest::new("docs")
        .filter(serde_json::from_value::<Filter>(filter.clone()).unwrap())
        .group_by([group])
        .aggregate("n", Aggregation::count())
}

fn update(docs: &Docs, next: &Docs, indexes: &QueryIndexes, ids: &BTreeSet<String>) -> (std::result::Result<QueryIndexes, String>, Vec<String>) {
    trace::start(1, usize::MAX);
    let changes = Changes { before: docs, after: next, ids, indexes };
    let result = indexes.update([IndexUpdate::<Lent<'_>, _>::Delta(changes)]);
    let log = trace::finish().0;
    (result.map_err(|error| format!("{error:?}")), log)
}

fn log(path: &str) {
    let mut out = Out { file: std::io::BufWriter::new(std::fs::File::create(path).unwrap()), queries: 0, stops: 0, refusals: 0, writes: 0 };
    let tables: [([&str; 2], usize, usize, usize, bool); 14] = [
        (["string", "number"], 2, 2, 640, false),
        (["string", "string"], 3, 2, 640, true),
        (["string", "number"], 8, 3, 640, false),
        (["string", "string"], 9, 8, 128, true),
        (["string", "string"], 9, 8, 127, true),
        (["number", "string"], 31, 8, 640, true),
        (["string", "decimal"], 32, 7, 640, false),
        (["decimal", "number"], 33, 7, 640, true),
        (["string", "boolean"], 48, 2, 640, false),
        (["string", "string"], 63, 7, 640, false),
        (["string", "number"], 63, 8, 1024, true),
        (["string", "string"], 64, 8, 640, false),
        (["number", "decimal"], 64, 8, 1024, true),
        (["string", "string"], 65, 8, 640, false),
    ];
    for (kinds, rows, classes, n, gaps) in tables {
        // Uneven counts, so that an exchange of two rows or classes shows.
        let docs = Docs::new(kinds, (0..n).map(|i| {
            let class = if i < rows * classes { i / rows % classes } else { (i * i / 7 + i / 3) % classes };
            body(kinds, i % rows, class, gaps, i)
        }));
        let table = format!("{kinds:?} {rows}x{classes} n={n} gaps={gaps}");
        trace::start(1, usize::MAX);
        let indexes = QueryIndexes::build([Lent(&docs)]).unwrap();
        writeln!(out.file, "B {table} {:?}", trace::finish().0).unwrap();
        let limits = Limits::default();
        for (path, group, kind, size) in [(ROW, CLASS, kinds[0], rows), (CLASS, ROW, kinds[1], classes)] {
            let deep = [2, 3, 9, 32, 64].contains(&rows);
            for (name, filter) in filters(path, kind, size, gaps) {
                let field = &group[1..];
                let plain = base(&filter, group);
                let requests = [
                    ("plain", plain.clone()),
                    ("limit 1 by count", plain.clone().sort_desc("/values/n").limit(1)),
                    ("limit 3 by count up", plain.clone().sort_asc("/values/n").limit(3)),
                    ("limit 2 by key down", plain.clone().sort_desc(format!("/group/{field}")).limit(2)),
                    ("by count and key", plain.clone().sort_desc("/values/n").sort_desc(format!("/group/{field}")).limit(5)),
                    ("limit 1", plain.clone().limit(1)),
                    ("scan", plain.clone().allow_scan()),
                    ("same group", base(&filter, path)),
                    ("two groups", plain.clone().group_by([group, path])),
                    ("sum", plain.clone().aggregate("s", Aggregation::sum("/size"))),
                ];
                for (kind, request) in &requests {
                    let everywhere = deep && ["plain", "limit 1 by count", "limit 2 by key down"].contains(kind);
                    query(&mut out, &format!("{table} | {name} | {kind}"), &docs, &indexes, request, &limits, everywhere);
                }
                // The limits around the number of matched documents and groups.
                let (result, _, _, _) = run(&docs, &indexes, &plain, &limits, usize::MAX, usize::MAX);
                let Some(json) = result.strip_prefix("ok ") else { continue };
                let response: Value = serde_json::from_str(&json[..json.rfind(" live=").unwrap()]).unwrap();
                let groups = response["aggregates"].as_array().unwrap();
                let matched: u64 = groups.iter().map(|g| g["values"]["n"].as_u64().unwrap()).sum();
                let (matched, all, groups) = (matched as usize, docs.documents.len(), groups.len());
                let mut caps = BTreeSet::from([0, 1, matched, matched + 1, all, all - matched, all - matched + 1]);
                caps.extend(matched.checked_sub(1));
                caps.extend((all - matched).checked_sub(1));
                for cap in caps {
                    let limits = Limits { max_query_candidates: cap, ..Limits::default() };
                    for request in [&plain, &requests[1].1] {
                        query(&mut out, &format!("{table} | {name} | {} | candidates {cap}", request.limit.is_some()), &docs, &indexes, request, &limits, false);
                    }
                }
                for cap in BTreeSet::from([0, 1, groups.saturating_sub(1), groups, groups + 1]) {
                    let limits = Limits { max_query_groups: cap, ..Limits::default() };
                    query(&mut out, &format!("{table} | {name} | groups {cap}"), &docs, &indexes, &plain, &limits, false);
                }
                for cap in [0, 10, 40, 100] {
                    let limits = Limits { max_result_bytes: cap, ..Limits::default() };
                    query(&mut out, &format!("{table} | {name} | bytes {cap}"), &docs, &indexes, &plain, &limits, false);
                }
            }
        }
    }
    writes(&mut out);
    println!("{} queries, {} cancelled runs, {} refused runs, {} writes", out.queries, out.stops, out.refusals, out.writes);
}

/// Random writes on a table that grows to its limits, loses and gains keys, is dropped and returns.
fn writes(out: &mut Out) {
    for (seed, kinds, rows, classes, gaps) in [
        (1u64, ["string", "number"], 5, 3, false),
        (2, ["string", "string"], 20, 9, true),
        (3, ["number", "decimal"], 66, 5, true),
        (4, ["decimal", "string"], 12, 10, true),
        (5, ["string", "string"], 67, 8, false),
    ] {
        let mut state = seed * 0x9e37_79b9_7f4a_7c15;
        // Rare rows and classes, so that they come and go.
        let draw = |state: &mut u64| {
            let r = if random(state) % 4 == 0 { random(state) % rows } else { random(state) % rows.min(4) };
            let c = if random(state) % 5 == 0 { random(state) % classes } else { random(state) % classes.min(3) };
            (r, c)
        };
        let mut docs = Docs::new(kinds, (0..135).map(|i| {
            let (r, c) = draw(&mut state);
            body(kinds, r, c, gaps, i)
        }));
        let mut indexes = QueryIndexes::build([Lent(&docs)]).unwrap();
        for step in 0..500 {
            let mut next = docs.clone();
            let size = match random(&mut state) % 12 { 0 => 40, 1 => 5, _ => 1 };
            let mut ids = BTreeSet::new();
            for _ in 0..size {
                let i = random(&mut state) % 150;
                let present = next.documents.contains_key(&format!("{i:05}"));
                let what = random(&mut state) % 10;
                let new = if what < 2 {
                    None
                } else if what == 2 && present {
                    // A write that leaves both fields alone.
                    let mut same = next.documents[&format!("{i:05}")].body.clone();
                    same["size"] = json!(step % 50);
                    Some(same)
                } else {
                    let (r, c) = draw(&mut state);
                    let mut b = body(kinds, r, c, gaps, i);
                    match random(&mut state) % 200 {
                        // Refused writes: a wrong kind in either field or in both, and long keys.
                        0 => b["row"] = json!([1]),
                        1 => b["class"] = json!([1]),
                        2 => { b["row"] = json!({"a": 1}); b["class"] = json!({"b": 1}); }
                        3 if kinds[0] == "string" => b["row"] = json!("r".repeat(129)),
                        4 if kinds[1] == "string" => b["class"] = json!("c".repeat(129)),
                        5 if kinds[0] == "string" => b["row"] = json!("r".repeat(128)),
                        _ => {}
                    }
                    Some(b)
                };
                if new.is_none() && !docs.documents.contains_key(&format!("{i:05}")) {
                    continue;
                }
                next.put(i, new);
                ids.insert(format!("{i:05}"));
            }
            ids.retain(|id| docs.documents.contains_key(id) || next.documents.contains_key(id));
            if ids.is_empty() {
                continue;
            }
            for id in &ids {
                // One new version, whatever number of times the batch wrote it.
                if let Some(new) = next.documents.get_mut(id) {
                    new.version = docs.documents.get(id).map_or(1, |old| old.version + 1);
                }
            }
            out.writes += 1;
            let (result, log) = update(&docs, &next, &indexes, &ids);
            writeln!(out.file, "W {seed} {step} {}", ids.len()).unwrap();
            for event in log {
                writeln!(out.file, "{event}").unwrap();
            }
            match result {
                Err(error) => writeln!(out.file, "= {error}").unwrap(),
                Ok(new) => {
                    writeln!(out.file, "= ok").unwrap();
                    // The old generation still answers from its own table.
                    let old = (docs, indexes);
                    (docs, indexes) = (next, new);
                    for (path, group, kind, size) in [(ROW, CLASS, kinds[0], rows), (CLASS, ROW, kinds[1], classes)] {
                        let few: Vec<_> = (0..size).step_by(2).map(|i| again(kind, i, gaps)).collect();
                        for (name, filter) in [("not none", json!({"not": {path: {"in": []}}})), ("nin", json!({path: {"nin": few}})), ("eq", json!({path: {"eq": again(kind, step % size, gaps)}}))] {
                            for (docs, indexes, which) in [(&docs, &indexes, "new"), (&old.0, &old.1, "old")] {
                                query(out, &format!("W {seed} {step} {which} {path} {name}"), docs, indexes, &base(&filter, group), &Limits::default(), false);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Times between the flag reads of complete queries: for each position the mean of the middle half.
fn gaps(path: &str) {
    let mut out = String::new();
    for (rows, classes) in [(3, 2), (8, 3), (9, 8), (16, 8), (32, 7), (48, 2), (64, 3), (64, 8)] {
        let kinds = ["string", "string"];
        let docs = Docs::new(kinds, (0..2048).map(|i| body(kinds, i % rows, i / rows % classes, false, i)));
        let indexes = QueryIndexes::build([Lent(&docs)]).unwrap();
        for (path, group, size) in [(ROW, CLASS, rows), (CLASS, ROW, classes)] {
            let keys = |n: usize| (0..n).map(|i| key("string", i * size / n, false).unwrap()).collect::<Vec<_>>();
            for (name, filter) in [
                ("one", json!({path: {"in": keys(1)}})),
                ("not_one", json!({path: {"nin": keys(1)}})),
                ("half", json!({path: {"in": keys(size.div_ceil(2))}})),
                ("not_none", json!({path: {"nin": []}})),
            ] {
                let request = base(&filter, group);
                let limits = Limits::default();
                let mut samples: Vec<Vec<u64>> = Vec::new();
                for round in 0..6000 {
                    let token = QueryCancellation::default();
                    let mut memory = QueryMemory::empty(Space { count: Rc::default(), refuse: usize::MAX });
                    trace::start(2, usize::MAX);
                    let response = indexes.execute_with_cancellation(&Source(&docs, &indexes), &request, &limits, &token, &mut memory);
                    let ticks = trace::ticks();
                    std::hint::black_box(response.unwrap());
                    if round < 500 {
                        continue;
                    }
                    samples.resize(ticks.len() - 1, Vec::new());
                    for (sample, pair) in samples.iter_mut().zip(ticks.windows(2)) {
                        sample.push(pair[1] - pair[0]);
                    }
                }
                write!(out, "G {rows}x{classes} {path} {name}").unwrap();
                for sample in &mut samples {
                    sample.sort_unstable();
                    let middle = &sample[sample.len() / 4..sample.len() * 3 / 4];
                    let mean = middle.iter().sum::<u64>() as f64 / middle.len() as f64 * 1000.0 / 24.0;
                    write!(out, " {mean:.1}").unwrap();
                }
                out.push('\n');
            }
        }
    }
    std::fs::write(path, out).unwrap();
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    match args[1].as_str() {
        "log" => log(&args[2]),
        _ => gaps(&args[2]),
    }
}
