//! Run the collector on a prepared filter posting, before response sorting
//! or conversion. Check every retained count, including aliases and groups
//! admitted before the switch to global ID order.
use super::{
    Accumulator, Aggregation, CountRank, GroupAdmission, GroupOrder, GroupPostings, Groups, Limits,
    OrderedRunIds, Posting, QueryCancellation, Scalar, StringBins, collect_runs,
};
use crate::{
    QueryIndexes,
    paired_bench::{CountBin, CountMixed, CountRun, Counts},
    source_test_utils::{FixtureQueries, ResidentSource, pending, query_memory},
    workspace,
};
use kasumi_types::{CollectionState, Document, QueryRequest};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Debug)]
struct Page {
    groups: Groups,
    resumed: bool,
    peak: u64,
}

impl Page {
    // Project the aliases only during untimed checks.
    fn rows(&self) -> impl Iterator<Item = (&Scalar, Vec<u64>)> {
        self.groups.iter().map(|(key, values)| {
            let counts = values.iter().map(|value| {
                let Accumulator::Count(n) = value else {
                    panic!("expected counts only")
                };
                *n
            });
            (&key[0].value, counts.collect())
        })
    }
}

impl PartialEq for Page {
    fn eq(&self, other: &Self) -> bool {
        self.resumed == other.resumed && self.peak == other.peak && self.rows().eq(other.rows())
    }
}

fn tag(name: &str, i: usize) -> usize {
    match name {
        "clustered" => (i / 8) % 4,
        "short" => i % 4,
        "plain" | "aliases" => 2 + i % 16,
        "sparse" if i < 8 || i % 4 < 2 => i % 2,
        "sparse" => 2 + i % 16,
        // The sample owns g02 through g09. Missing and null first occur
        // during the merge. The final eight IDs break the count ties.
        "high" | "low" if i < 8 => i + 2,
        "high" | "low" if i < 120 => (i - 8) % 16,
        "high" | "low" => 14 + i % 4,
        _ => unreachable!(),
    }
}

fn check(name: &str, timed: bool) {
    let matched = if name == "short" { 9 } else { 128 };
    let aliases = if name == "plain" { 1 } else { 3 };
    let ranked = matches!(name, "high" | "low");
    let mixed = !matches!(name, "clustered" | "short");
    let definition = serde_json::from_value::<kasumi_types::CollectionDefinition>(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[
            {"name":"bucket","fields":[{"path":"/bucket","kind":"string"}]},
            {"name":"tag","fields":[{"path":"/tag","kind":"string"}]}
        ]
    }))
    .unwrap();
    let mut totals = [0u64; 18];
    let documents = (0..2 * matched)
        .map(|i| {
            let id = format!("{i:08}");
            let group = tag(name, i % matched);
            if i < matched {
                totals[group] += 1;
            }
            let mut body = json!({"bucket": if i < matched { "yes" } else { "no" }});
            match group {
                0 => {}
                1 => body["tag"] = json!(null),
                _ => body["tag"] = json!(format!("g{group:02}")),
            }
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body,
                }),
            )
        })
        .collect();
    let rows = BTreeMap::from([(
        "orders".into(),
        CollectionState {
            definition: definition.into(),
            documents,
            data_epoch: 1,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )]);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let source = ResidentSource {
        collection: &rows["orders"],
        indexes: &indexes,
    };
    let fields = &indexes.collections["orders"].structured.fields;
    let field = &fields["/tag"];
    let posting = &fields["/bucket"].entries[&Scalar::String("yes".into())];
    let Posting::Many(ids) = posting else {
        panic!("expected a filter posting")
    };
    assert_eq!(ids.len(), matched);

    let mut request = QueryRequest::new("orders").group_by(["/tag"]);
    for alias in ["rows", "copy", "total"].into_iter().take(aliases) {
        request = request.aggregate(alias, Aggregation::count());
    }
    let request = match name {
        "high" => request.sort_desc("/values/rows").limit(3),
        "low" => request
            .sort_asc("/values/rows")
            .sort_desc("/group/tag")
            .limit(3),
        _ => request,
    };
    let aggregates: Vec<_> = request.aggregate.values().collect();
    let order = GroupOrder::new(&request).unwrap();
    let limits = Limits {
        max_query_groups: matched,
        ..Limits::default()
    };
    let cancel = QueryCancellation::default();
    let execute = |posting: &Posting, token: &QueryCancellation| {
        let mut memory = query_memory();
        memory
            .reserve(workspace::imbl_iterator_bytes().unwrap())
            .unwrap();
        let mut resumed = false;
        let groups = collect_runs(
            &source,
            field,
            "/tag",
            GroupPostings::Single(Some(posting)),
            matched,
            |_| {
                resumed = true;
                Ok(OrderedRunIds::Set(ids.clone()))
            },
            &order,
            &aggregates,
            &limits,
            &mut GroupAdmission {
                keep: None,
                check_returned: !ranked,
                returned: 0,
            },
            token,
            &mut memory,
        )?;
        Ok::<_, crate::ReadFailure<std::convert::Infallible>>(Page {
            groups,
            resumed,
            peak: memory.peak_bytes(),
        })
    };

    // The collector retains the sample and special keys before the final
    // sort. Among the remaining strings, g10..g13 tie at seven, g14 and
    // g15 have nine, and g16 and g17 have two.
    let expected: Vec<_> = totals
        .into_iter()
        .enumerate()
        .filter(|&(i, n)| {
            n > 0
                && match name {
                    "high" => i < 10 || matches!(i, 10 | 14 | 15),
                    "low" => i < 10 || matches!(i, 13 | 16 | 17),
                    _ => true,
                }
        })
        .map(|(i, n)| {
            let value = match i {
                0 => Scalar::Missing,
                1 => Scalar::Null,
                _ => Scalar::String(format!("g{i:02}").into()),
            };
            (value, vec![n; aliases])
        })
        .collect();
    for (label, component) in [
        ("run_walk", CountRun),
        ("walk", Counts),
        ("bin_walk", CountBin),
        ("mixed_walk", CountMixed),
    ] {
        if !mixed && matches!(component, CountBin | CountMixed) {
            continue;
        }
        for rust in [false, true] {
            component.with_rust(rust, || {
                let page = execute(posting, &cancel).unwrap();
                assert_eq!(page.resumed, name != "clustered", "{name}");
                if page.resumed {
                    let remaining = matched - 8;
                    let rank = CountRank::from_order(
                        &order,
                        field.entries.len().min(remaining),
                        matched,
                        &limits,
                    );
                    assert_eq!(rank.is_some(), ranked);
                    assert_eq!(StringBins::worthwhile(field, remaining, ranked), mixed);
                }
                assert_eq!(
                    page.rows().collect::<Vec<_>>(),
                    expected
                        .iter()
                        .map(|(k, v)| (k, v.clone()))
                        .collect::<Vec<_>>(),
                    "{name}"
                );
                let err = execute(posting, &QueryCancellation::after_checks(8)).unwrap_err();
                assert_eq!(err.into_query_error().message, "query work cancelled");
            });
        }
        if timed {
            component.compare(
                &format!("totals_{label}_{name}"),
                std::slice::from_ref(posting),
                4,
                |p| execute(p, &cancel).unwrap(),
            );
        }
    }
}

fn run(timed: bool) {
    for name in [
        "clustered",
        "short",
        "plain",
        "aliases",
        "sparse",
        "high",
        "low",
    ] {
        check(name, timed);
    }
}

#[test]
fn run_and_mixed_counts_keep_all_aliases_and_deferred_winners() {
    run(false);
}

#[test]
#[ignore = "paired release-mode grouped run and mixed count walks"]
fn bench_makoto_totals_walk() {
    run(true);
}
