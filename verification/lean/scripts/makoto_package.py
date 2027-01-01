"""What the source check of every ported Makoto package needs besides its own text.

A check pins the text that its Lean model transcribes. Text alone does not say
that this text is what runs: other code can shadow it, replace the C that it
calls, turn it off, or make a tool report success. `check_surroundings` and the
functions below refuse those ways. docs/makoto-port-source-checks/HARDENING.md
says how the check of a new package uses this module.

Every function reads files through the `text` and `files` of its caller, so that
the self-test of a check can change them.
"""

import ast
import builtins
import hashlib
import json
import re
import sys
import tomllib
from dataclasses import dataclass, field
from functools import lru_cache
from unittest.mock import patch

import rust_source
from publication import at

LEAN = "verification/lean/"
AUDIT = LEAN + "Audit.lean"
LIBRARY = LEAN + "Kasumi.lean"
CHECK_ALL = LEAN + "check.py"
QUERY_SCRIPT = "crates/kasumi-query/makoto/regenerate.py"

# The program of Audit.lean without the theorem names that it lists: the allowed
# axioms and the loop over all declarations. A new package only adds names.
AUDIT_PROGRAM = "defb6eaaeed792a5"
# check.py without its list of source checks, and the settings of the Lean build.
CHECKER = "0bb3c97db647f62e"
LEAN_SETTINGS = {
    LEAN + "lakefile.toml": "f1ebee4f475f9626",
    LEAN + "lean-toolchain": "4232bc8095444f23",
    LEAN + "lake-manifest.json": "89b88d2595ff5d67",
}
# What the scripts of the other crates load from that of kasumi-query, with
# everything that it uses in turn. Each package of kasumi-query adds what
# `main` runs for it (`query_program`).
QUERY_REGENERATION = {
    "HERE": "7a5026ce102356c9",
    "Path": "7329a0126260a127",
    "library": "c0c872353b336ee0",
    "package": "4e51a928a1e4d7e5",
    "reject_mutation": "33d000fd4e900761",
    "shutil": "0e85474e1de8d08c",
    "subprocess": "b671fc8a517456fa",
    "tempfile": "00d4e3bdfd044b71",
    "tomllib": "d030e6d356beb554",
}
QUERY_MAIN = {
    "ABI": "1efe74cb0e469825",
    "argparse": "0354bd5a404064e7",
    "json": "613ea1dc6479c96c",
    "main guard": "5f0e27ad314c493c",
}
# The packages of kasumi-query whose checks do not use this module, with one digest
# of all that the script does for them. It records the state of 2026-12-24.
OLDER_PACKAGES = """
    model tuple decimal exact rank cost packed words cursor cutoff bounds winner lowest admission
    remaining direction request intake tally histogram residual offset eligibility tiny schedule sample
    ordinal sparse posting primary
""".split()
OLDER_PROGRAMS = "1a916b988f3971eb"
# Where the tests of kasumi-query choose the Rust reference (`check_selector`).
SELECTOR = "crates/kasumi-query/src/paired_bench.rs"
SELECTION = "4409922f7aacd992"
# The rest of that file: the clock, the timed loop, the order and number of the
# pairs, the control, the ratio and what is printed (`check_measurement`).
MEASUREMENT = "6dd2d6761bc5b72a"
# What every harness must do, whatever its digest is. The digests of the other
# three files are in the checks of their crates.
CLOCK = "libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t)"
LOOP = """
    let cpu = thread_ns();
    for _ in 0..repeats { for sample in cases { black_box(kernel(black_box(sample))); } }
    let elapsed = thread_ns() - cpu;
"""
PAIRS = "(0..4 + count).map(pair).skip(4).collect()"
RATIO = "let ratio = |(m, r): &Pair| r.cpu / m.cpu;"
PRINTED = """
    pairs.len(), median(&all, |(m, _)| m.cpu), median(&all, |(_, r)| r.cpu), median(&all, ratio),
    median(&all, |(m, _)| m.wall), median(&all, |(_, r)| r.wall), median(&all, |(m, r)| r.wall / m.wall),
    controls.len(), median(&controls.iter().collect::<Vec<_>>(), ratio),
"""
KERNEL = "KERNEL {name} pairs={} ops_per_batch="
HARNESSES = {
    SELECTOR: (
        CLOCK, LOOP, PAIRS, RATIO, PRINTED,
        "for half in [i % 2, 1 - i % 2] { timings[half] = Some(halves[half]()); }"
        " let [a, b] = timings.map(Option::unwrap); (a, b)",
        "let pairs = paired(30, [&makoto, &rust]); let controls = paired(15, [&control, &rust]);",
        "assert_eq!(makoto(case), rust(case),",
        "run(&makoto, case), run(&rust, case),",
        "|| time::<0, _, _>(cases, repeats, &makoto), || time::<0, _, _>(cases, repeats, &rust),"
        " || time::<1, _, _>(cases, repeats, &rust),",
        "|| timed(&makoto), || timed(&rust), || timed(&rust),",
        "compare_inputs(name, cases, repeats, [false, true], |&rust, case| { self.with_rust(rust, || run(case)) });",
    ),
    "crates/kasumi-kv/src/paired_bench.rs": (
        CLOCK, LOOP, PAIRS, RATIO, PRINTED,
        "for half in [i % 2, 1 - i % 2] { timings[half] = Some(halves[half](i)); }"
        " let [a, b] = timings.map(Option::unwrap); (a, b)",
        "let pairs = paired(30, [&makoto, &rust]); let controls = paired(16, [&control, &rust]);",
        "assert_eq!(makoto(case), rust(case),",
        "run(&makoto, case), run(&rust, case),",
        "|i| time::<0, _, _>(part(cases, parts, i), repeats, &makoto),"
        " |i| time::<0, _, _>(part(cases, parts, i), repeats, &rust),"
        " |i| time::<1, _, _>(part(cases, parts, i), repeats, &rust),",
        "|i| timed(&makoto, i), |i| timed(&rust, i), |i| timed(&rust, i),",
    ),
    "crates/kasumi-store/src/paired_bench.rs": (
        CLOCK, LOOP,
        "assert_eq!(makoto(case), rust(case),",
        """for i in 0..34 {
            let pair = if i % 2 == 0 {
                (time(cases, repeats, &makoto), time(cases, repeats, &rust))
            } else {
                let r = time(cases, repeats, &rust);
                (time(cases, repeats, &makoto), r)
            };
            if i >= 4 { pairs.push(pair); }
        }""",
        "pairs.len(), cases.len() * repeats, median(|(m, _)| m.cpu), median(|(_, r)| r.cpu), median(|(m, r)| r.cpu / m.cpu),"
        " median(|(m, _)| m.wall), median(|(_, r)| r.wall), median(|(m, r)| r.wall / m.wall)",
    ),
    "crates/kasumi-frozen-run/src/paired_bench.rs": (
        CLOCK, LOOP, PAIRS, RATIO, PRINTED,
        "for (cases, half) in inputs.into_iter().zip([i % 2, 1 - i % 2]) {"
        " select[half](); timings[half] = Some(time(cases, repeats, run)); }"
        " let [a, b] = timings.map(Option::unwrap); (a, b)",
        "let [makoto, rust] = [false, true].map(|rust| { let choose = &choose; move || choose(rust) });",
        "let pairs = paired(30, [left, right], repeats, [&makoto, &rust], &run);"
        " let controls = paired(16, [left, right], repeats, [&rust, &rust], &run);",
        "assert_eq!(makoto, rust,",
    ),
}
<<<<<<< HEAD
# These opt-in Rust comparisons are independent of the Makoto harness.
# They have a bench_ entry point and also take their own thread CPU times.
RUNTIME_TIMERS = {
    "crates/kasumi-frozen-run/src/live_sync_tests.rs": "e907bcfabbe7feb6",
    "crates/kasumi-query/src/definition_identity_tests.rs": "e3cba089b44c22d5",
    "crates/kasumi-query/src/resident_aggregates/tests/bench.rs": "f22da83718903ae8",
    "crates/kasumi-query/src/resident_order/tests/bench.rs": "871684db326a43c9",
    "crates/kasumi-store/src/storage_census_registration_bench.rs": "e6c1b501d9348dd4",
}
# Programs that take their own CPU times. The analysis of their output,
# like that of every printed line, is outside these checks.
=======
# Standalone programs that time whole stores or TLS connections. They use CPU
# clocks independently of the paired harnesses, so review each program in full.
>>>>>>> origin/master
PROGRAMS = {
    **RUNTIME_TIMERS,
    "crates/kasumi-engine/src/application_text_page_tests.rs": "d7e1f551bd46664b",
    "crates/kasumi-frozen-run/examples/cold-lookup.rs": "30e762451dc04036",
    "crates/kasumi-frozen-run/examples/live-bench.rs": "685af11dd3f2ed18",
<<<<<<< HEAD
    "crates/kasumi-kv/src/table_forward_tests.rs": "b929e4e0e7537fdb",
=======
    "crates/kasumi-server/examples/tls_cost.rs": "d2e1f1486eb97790",
>>>>>>> origin/master
}
# The files that hand two sides to a harness, by the digest of their tokens, or by
# the check that compares the file in full. They choose the code of each side, its
# inputs and the name of the printed line. The entries of packages without a check
# of their own record the state of 2026-12-24. The two sides of each call were
# read then, the helper functions behind them not.
CASES = {
    **RUNTIME_TIMERS,
    "crates/kasumi-frozen-run/src/blocks_bench.rs": "frozen_block",
    "crates/kasumi-kv/src/directory_bench.rs": "directory_page",
    "crates/kasumi-store/src/ordered_pages/tests/makoto_bench.rs": "page_decode",
    "crates/kasumi-query/src/bench_tests.rs": "262e8debe2bd07de",
    "crates/kasumi-query/src/exact/bench.rs": "d049d6fe13ee718c",
    "crates/kasumi-query/src/exact/query_bench.rs": "0edcbad2a805b12d",
    "crates/kasumi-query/src/group_counts/admission/kernels.rs": "6b73fa8d3e818bb8",
    "crates/kasumi-query/src/group_counts/admission_pages.rs": "96bb3444a2e23848",
    "crates/kasumi-query/src/group_counts/admission_queries.rs": "7606f4db49d53047",
    "crates/kasumi-query/src/group_counts/bounds_pages.rs": "b196d5f0193c62c1",
    "crates/kasumi-query/src/group_counts/bounds_queries.rs": "48985a7de0cba279",
    "crates/kasumi-query/src/group_counts/classify/bin_plans.rs": "cbbbfbef8168482c",
    "crates/kasumi-query/src/group_counts/classify/bin_plans/eligibility.rs": "88fd76238edc4e4f",
    "crates/kasumi-query/src/group_counts/classify/bin_plans/offset.rs": "9498d5a2549cfe66",
    "crates/kasumi-query/src/group_counts/classify/bin_plans/residual.rs": "7a48ec0df0befaa6",
    "crates/kasumi-query/src/group_counts/classify/bin_plans/short.rs": "80ea06e198d6150c",
    "crates/kasumi-query/src/group_counts/classify/bin_plans/tiny.rs": "4779bdfd64a51d89",
    "crates/kasumi-query/src/group_counts/classify/cursor/kernels.rs": "0faa9b7e6a05f5ae",
    "crates/kasumi-query/src/group_counts/classify/cursor_queries.rs": "8277d09f71bdd584",
    "crates/kasumi-query/src/group_counts/classify/cursor_runs.rs": "912baa5f06988315",
    "crates/kasumi-query/src/group_counts/classify/eligibility/kernels.rs": "d882a605933cca5b",
    "crates/kasumi-query/src/group_counts/classify/key_bench.rs": "da000d4d8b8d0d37",
    "crates/kasumi-query/src/group_counts/classify/matched.rs": "4fb98071a2e0d8e9",
    "crates/kasumi-query/src/group_counts/classify/offset/kernels.rs": "8b5a38614ada08c5",
    "crates/kasumi-query/src/group_counts/classify/residual/kernels.rs": "11828d8caa55f93b",
    "crates/kasumi-query/src/group_counts/classify/short.rs": "d7813d701a97b63e",
    "crates/kasumi-query/src/group_counts/classify/tiny/kernels.rs": "1c48043ae2f33294",
    "crates/kasumi-query/src/group_counts/classify/word_queries.rs": "1eb6811874e5df5d",
    "crates/kasumi-query/src/group_counts/classify/words/kernels.rs": "392c51d69c767669",
    "crates/kasumi-query/src/group_counts/cutoff/kernels.rs": "214d4c83c1ac0a84",
    "crates/kasumi-query/src/group_counts/cutoff_queries.rs": "9d008297747d7927",
    "crates/kasumi-query/src/group_counts/cutoff_runs.rs": "036a7541f81cee34",
    "crates/kasumi-query/src/group_counts/direction/kernels.rs": "3281e2504a055ad4",
    "crates/kasumi-query/src/group_counts/direction_pages.rs": "aea1c547402f9da5",
    "crates/kasumi-query/src/group_counts/direction_queries.rs": "57f3c7c7dc427c50",
    "crates/kasumi-query/src/group_counts/histogram/bins.rs": "025b82bcc891bcb5",
    "crates/kasumi-query/src/group_counts/histogram/kernels.rs": "f86b0481253d88a9",
    "crates/kasumi-query/src/group_counts/histogram/matched.rs": "e3cec1d33d65e697",
    "crates/kasumi-query/src/group_counts/intake/kernels.rs": "83627d0b07d50559",
    "crates/kasumi-query/src/group_counts/intake_plans.rs": "4e2eab89e797f118",
    "crates/kasumi-query/src/group_counts/intake_queries.rs": "9cfc1aaf826087b5",
    "crates/kasumi-query/src/group_counts/intake_queries/bins.rs": "bf30373929a5ebfd",
    "crates/kasumi-query/src/group_counts/intake_queries/eligibility.rs": "585dbcaa66883e43",
    "crates/kasumi-query/src/group_counts/intake_queries/matched.rs": "a1b8bbe883a2dd78",
    "crates/kasumi-query/src/group_counts/intake_queries/offset.rs": "6c232cd5394f3455",
    "crates/kasumi-query/src/group_counts/intake_queries/residual.rs": "b578db6a8f0d6ba5",
    "crates/kasumi-query/src/group_counts/intake_queries/short.rs": "90b4842f8e9fc364",
    "crates/kasumi-query/src/group_counts/intake_queries/tiny.rs": "62cc94dbe68b7f25",
    "crates/kasumi-query/src/group_counts/lowest/kernels.rs": "56c615c49b0a469c",
    "crates/kasumi-query/src/group_counts/lowest_pages.rs": "0c12eb23b05b5a46",
    "crates/kasumi-query/src/group_counts/lowest_queries.rs": "693521a5319436c5",
    "crates/kasumi-query/src/group_counts/makoto/heap_pages.rs": "009590c54f1dc259",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages.rs": "d9450ab6a437ec35",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/boolean.rs": "45d90b59c5dc34be",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/candidate.rs": "f01ce54ecf180adb",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/card.rs": "c969a683bcbabcff",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/conjunct.rs": "9165cb7cce5173c9",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/coverage.rs": "455b63071bf922ea",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/estimate.rs": "216416319298bc85",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/leaf.rs": "86f6737cbd1f2abe",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/matched.rs": "ccc5193e15130d57",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/narrow.rs": "7e41157af5863b09",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/ordinal.rs": "dd9a968d60ba1719",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/posting.rs": "267d39d3f5094a69",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/probe.rs": "2b09ff0c6b1736d0",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/range.rs": "86592457df52324b",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/refill.rs": "78f52670376bdb7b",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/row.rs": "8afd9f1ed86deba9",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/runpage.rs": "89d44a307f4edd7c",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/sample.rs": "0a6df6d2322221eb",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/schedule.rs": "b167a4f5d7968960",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/sparse.rs": "cd78c8dc161ad8d5",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/stored.rs": "a9604bd5358e7ade",
    "crates/kasumi-query/src/group_counts/makoto/ordered_pages/totals.rs": "a42674ba9d43355c",
    "crates/kasumi-query/src/group_counts/makoto/ordering.rs": "3ccebd02487ba9c1",
    "crates/kasumi-query/src/group_counts/makoto/packed_queries.rs": "a50c77eae8bfa8b6",
    "crates/kasumi-query/src/group_counts/makoto/query_bench.rs": "aa7c92f93fe11629",
    "crates/kasumi-query/src/group_counts/makoto/tests.rs": "63ec693d429452ca",
    "crates/kasumi-query/src/group_counts/packed/bench.rs": "03e4acff3b467812",
    "crates/kasumi-query/src/group_counts/packed/makoto/kernels.rs": "f85c516eb978184b",
    "crates/kasumi-query/src/group_counts/remaining/kernels.rs": "ae612499645326ac",
    "crates/kasumi-query/src/group_counts/remaining_pages.rs": "88211607182e4ee8",
    "crates/kasumi-query/src/group_counts/remaining_queries.rs": "423eb37598096f85",
    "crates/kasumi-query/src/group_counts/request/kernels.rs": "7feb189e6e1c481b",
    "crates/kasumi-query/src/group_counts/request/runpage.rs": "8bbee8331c9c973a",
    "crates/kasumi-query/src/group_counts/request_plans.rs": "4ca9f84595b8cec4",
    "crates/kasumi-query/src/group_counts/request_queries.rs": "e2e7485d2848a126",
    "crates/kasumi-query/src/group_counts/runs/accumulation.rs": "30da665a7a4c5fea",
    "crates/kasumi-query/src/group_counts/runs/matched.rs": "56538e1876c00d34",
    "crates/kasumi-query/src/group_counts/runs/ordinal/kernels.rs": "c63cbb255582ab61",
    "crates/kasumi-query/src/group_counts/runs/ordinal/selection.rs": "d3bcb351aa1ae3f9",
    "crates/kasumi-query/src/group_counts/runs/probes.rs": "abbcb59dd411c9ff",
    "crates/kasumi-query/src/group_counts/runs/runpage.rs": "50581434e0bbef6b",
    "crates/kasumi-query/src/group_counts/runs/sample/kernels.rs": "b8806307f0f353ec",
    "crates/kasumi-query/src/group_counts/runs/schedule/kernels.rs": "471e066468cf0cd6",
    "crates/kasumi-query/src/group_counts/runs/totals.rs": "07a81998f08b62f7",
    "crates/kasumi-query/src/group_counts/tally/kernels.rs": "b5694c6eefaeb12f",
    "crates/kasumi-query/src/group_counts/topk/bench.rs": "group_topk",
    "crates/kasumi-query/src/group_counts/winner/kernels.rs": "dd84c115ca313f6b",
    "crates/kasumi-query/src/group_counts/winner_queries.rs": "35bb7216e242c360",
    "crates/kasumi-query/src/group_counts/winner_runs.rs": "f6e8074f318d7e91",
    "crates/kasumi-query/src/joint_counts/makoto/bench.rs": "joint_table",
    "crates/kasumi-query/src/learned/bench.rs": "b883514b986fdb93",
    "crates/kasumi-query/src/learned/queries.rs": "learned_field",
    "crates/kasumi-query/src/learned/steps.rs": "learned_field",
    "crates/kasumi-query/src/learned_bench.rs": "704004ff75f76739",
    "crates/kasumi-query/src/ordered_tuple/bench.rs": "e8092801a1711ccc",
    "crates/kasumi-query/src/rank/bench.rs": "5958942667827151",
    "crates/kasumi-query/src/rank/query_bench.rs": "c3f9749a70f73e6f",
    "crates/kasumi-query/src/scalar/bench.rs": "adfd247b14248004",
    "crates/kasumi-query/src/structured/bounds/kernels.rs": "74d7f710f8bf7ae6",
    "crates/kasumi-query/src/structured/posting/boolean_walks.rs": "a17c597dcbd677c5",
    "crates/kasumi-query/src/structured/posting/candidate_walks.rs": "e3a53967a4bf2567",
    "crates/kasumi-query/src/structured/posting/coverage_walks.rs": "1386327684dd1c4d",
    "crates/kasumi-query/src/structured/posting/kernels.rs": "449e9e2f2adb9e2a",
    "crates/kasumi-query/src/structured/posting/kernels/boolean.rs": "366ebf7794fe1927",
    "crates/kasumi-query/src/structured/posting/kernels/candidate.rs": "96eb024cd95c1b8c",
    "crates/kasumi-query/src/structured/posting/kernels/fresh.rs": "2b63053c47d709a8",
    "crates/kasumi-query/src/structured/posting/kernels/leaf.rs": "5301838725ab1fe3",
    "crates/kasumi-query/src/structured/posting/kernels/primary.rs": "eee7e24922653ae9",
    "crates/kasumi-query/src/structured/posting/kernels/row.rs": "44605fe865601d34",
    "crates/kasumi-query/src/structured/posting/kernels/stored.rs": "389b69c6482071ba",
    "crates/kasumi-query/src/structured/posting/leaf_walks.rs": "a6fca1f14bd49ce6",
    "crates/kasumi-query/src/structured/posting/primary_queries.rs": "ce571c4676015e47",
    "crates/kasumi-query/src/structured/posting/primary_walks.rs": "78aed7143ca8a058",
    "crates/kasumi-query/src/structured/posting/probe_walks.rs": "88861d2e36b3850f",
    "crates/kasumi-query/src/structured/posting/range_walks.rs": "82c869c75c37da00",
    "crates/kasumi-query/src/structured/posting/refill_walks.rs": "35b3ba19d49974e0",
    "crates/kasumi-query/src/structured/posting/row_walks.rs": "6bebd00c428a6830",
    "crates/kasumi-query/src/structured/posting/stored_walks.rs": "b09cb668b165b481",
    "crates/kasumi-query/src/structured/posting/walks.rs": "edc218f3cfa6f52e",
    "crates/kasumi-query/src/structured/predicate/bench.rs": "predicate_program",
    "crates/kasumi-query/src/structured/sparse/card/kernels.rs": "1cf5a41428254f54",
    "crates/kasumi-query/src/structured/sparse/card_walks.rs": "c4d9937dbeaa88ad",
    "crates/kasumi-query/src/structured/sparse/conjunct/kernels.rs": "0fa7287910dcb359",
    "crates/kasumi-query/src/structured/sparse/conjunct_walks.rs": "2d33d4561950967f",
    "crates/kasumi-query/src/structured/sparse/estimate/kernels.rs": "75a79feff91a32cd",
    "crates/kasumi-query/src/structured/sparse/estimate_walks.rs": "b6228034eec12750",
    "crates/kasumi-query/src/structured/sparse/kernels.rs": "6203905346c3a99a",
    "crates/kasumi-query/src/structured/sparse/narrow_walks.rs": "0f2a6e24c2d5a75d",
    "crates/kasumi-query/src/structured/sparse/walks.rs": "b137113aed503954",
}
# How Cargo builds the workspace: profiles, replaced crates, resolver, toolchain.
WORKSPACE = {
    "profile": "29497985eacf9004",
    "patch": "ed5456e2da9c7532",
    "resolver": "cc11310c456c3690",
    "toolchain": "bb3327130a856693",
}
# Build scripts by the digest of their tokens. That of kasumi-query lists its
# packages, which are left out here.
BUILD_SCRIPTS = {
    "crates/kasumi-client/build.rs": "8531a8591a95830d",
    "crates/kasumi-frozen-run/build.rs": "4c8a8b2cf9cd5c63",
    "crates/kasumi-kv/build.rs": "6032b1dd85ff2908",
    "crates/kasumi-live-node/build.rs": "59edd433f6954199",
    "crates/kasumi-query/build.rs": "cac6729a533ee573",
    "crates/kasumi-store/build.rs": "85ecb15605828ee8",
}

# Any of these can define a symbol that the linker takes in place of the C, or
# call another one. No crate needs them.
SYMBOL_WORDS = {
    "export_name", "no_mangle", "link_name", "link_section", "link_ordinal", "linkage", "global_asm",
    "naked_asm", "asm", "naked", "rustc_std_internal_symbol",
}
SYMBOL_HINT = re.compile("|".join(sorted(SYMBOL_WORDS)) + r"|\blink\b")
FOREIGN_FILE = re.compile(r"\binclude\s*!|\bpath\s*=")
FEATURE = re.compile(r"\bfeature\b")
# Tests that define the functions of a package themselves, to see that a library calls
# them. Such a file is a program of its own, which no crate can use, and is compared in full.
STAND_INS = {"crates/kasumi-query/tests/joint_calls.rs": "47a22cef77510882"}
MACRO_SOURCES = {"anyhow", "std", "core", "alloc", "serde_json"}

# What a package directory may hold, besides its regeneration script. Python
# imports a module beside that script before its own, and compiled files too.
PACKAGE_SUFFIXES = (".mkt", ".toml", ".md", ".c", ".rs")


@dataclass(frozen=True)
class Package:
    """What a check records about its package. Paths are relative to the root."""
    name: str  # of the check
    crate: str  # with a slash at the end
    feature: str
    symbols: str  # how the names of the generated functions start
    binding: str
    sources: dict  # the manifest and Makoto sources, by the digest of their tokens
    generated: dict  # the generated files by their SHA-256, the C first
    forwarded: dict  # the feature in each manifest that has it
    calls: tuple  # what the callers name: the binding, its feature, its entry functions
    whole: tuple  # files of the crate that the check compares in full
    receivers: dict  # functions by path and name, compared in full
    statements: dict  # the same, compared where they name something in `calls`
    scopes: dict  # files in which reviewed code finds its names
    namespace: str
    modules: dict  # proof modules in import order, with their statements
    regenerate: str = QUERY_SCRIPT
    regeneration: dict = field(default_factory=dict)
    elsewhere: tuple = ()  # further places in manifests that name the feature
    # A package of kasumi-query: its name in the regeneration script, and the
    # component that sends its tests to the Rust reference.
    module: str = ""
    component: str = ""


def digest(items):
    serialized = json.dumps(items, separators=(",", ":"), ensure_ascii=False).encode()
    return hashlib.sha256(serialized).hexdigest()[:16]


def fence(what, items, expected):
    """Compare a manually reviewed fragment with its recorded digest."""
    found = digest(items)
    if found != expected:
        raise ValueError(f"{what} changed, its digest is now {found}")


@lru_cache(maxsize=None)
def cached_tokens(source):
    return tuple(rust_source.tokens(source))


@lru_cache(maxsize=None)
def manifest_of(source):
    # Parsed, since an escape or a comment in a list hides a name from a pattern.
    return tomllib.loads(source)


def text_of(relative):
    # Decoding the bytes keeps the line endings for the digests of generated files.
    return (rust_source.ROOT / relative).read_bytes().decode()


def closing(items, start):
    """The position after the group that opens at start."""
    depth = 0
    for i in range(start, len(items)):
        depth += (items[i] == "{") - (items[i] == "}")
        if depth == 0:
            return i + 1
    raise ValueError("unclosed group")


def declarations(items):
    """The tokens of each Makoto function from its name to its body."""
    result = {}
    i = 0
    while i < len(items):
        if items[i] != "fn":
            i += 1
            continue
        start = i + 1
        while True:
            i = items.index("{", i)
            end = closing(items, i)
            if end == len(items) or items[end] in ("fn", "pub", "#"):
                break
            i = end
        if items[start] in result:
            raise ValueError(f"second Makoto function {items[start]}")
        result[items[start]] = items[start:i]
        i = end
    return result


def files():
    """Every file whose existence or name matters to a check."""
    root = rust_source.ROOT
    found = [path for top in ("crates", "vendor") for path in (root / top).rglob("*.rs")]
    found += [path for folder in root.glob("crates/*/makoto") for path in folder.rglob("*")
              if not path.is_dir() or path.is_symlink()]
    for folder in (root, *root.glob("crates"), *root.glob("crates/*")):
        found += folder.glob(".cargo/*")
        found += folder.glob("rust-toolchain*")
    found += root.glob("crates/*/Cargo.toml")
    found += root.glob("crates/*/build.rs")
    # Python looks for libraries and bytecode beside a script as well.
    found += [path for path in (root / LEAN / "scripts").glob("*") if path.name != "__pycache__"]
    return frozenset(path.relative_to(root).as_posix() for path in found
                     if "target" not in path.relative_to(root).parts[:3])


def check_files(listed):
    """No file that a tool would pick up without being named."""
    for path in sorted(listed):
        parts = path.split("/")
        if "makoto" in parts[2:3] and parts[0] == "crates":
            script = path == "/".join(parts[:3]) + "/regenerate.py"
            if not script and not path.endswith(PACKAGE_SUFFIXES) or "__pycache__" in parts:
                raise ValueError(f"unreviewed file {path}")
        if ".cargo" in parts:
            raise ValueError(f"{path} changes how Cargo builds the C and the crates")
        if parts[-1].startswith("rust-toolchain") and path != "rust-toolchain.toml":
            raise ValueError(f"{path} selects another toolchain")
        if path.startswith(LEAN + "scripts/") and not path.endswith(".py"):
            raise ValueError(f"unreviewed file {path}")
        if parts[-1] == "build.rs" and len(parts) == 3 and parts[0] == "crates" and path not in BUILD_SCRIPTS:
            raise ValueError(f"unreviewed build script {path}")


def check_package(package, text, listed):
    """The Makoto sources without assumptions, the files that they gave, and no
    other file in the package or Rust file that names its functions."""
    sources, generated = package.sources, package.generated
    for path in sources:
        # The digests do not excuse an assumption, whoever records them.
        trusted = {"assume", "axiom", "trusted", "partial", "unsafe", "extern"} & set(cached_tokens(text(path)))
        if path.endswith(".mkt") and trusted:
            raise ValueError(f"{path} relies on {sorted(trusted)}")
        fence(path, list(cached_tokens(text(path))), sources[path])
    for path, expected in generated.items():
        found = hashlib.sha256(text(path).encode()).hexdigest()
        if found != expected:
            raise ValueError(f"{path} is not the verified output, its SHA-256 is now {found}")
    folder = next(iter(generated)).rsplit("/", 1)[0] + "/"
    found = {path for path in listed if path.startswith(folder) and not path.endswith(".md")}
    if found != {*sources, *generated}:
        raise ValueError(f"other package files: {sorted(found ^ {*sources, *generated})}")
    naming = {path for path in listed if path.endswith(".rs") and package.symbols in text(path)}
    if naming - set(generated) - set(STAND_INS) != {package.binding}:
        raise ValueError(f"other files name the generated functions: {sorted(naming ^ {package.binding})}")
    if package.module or package.regenerate == QUERY_SCRIPT:
        check_selector(package, text)
        check_query_script(text, package.module, QUERY_REGENERATION | QUERY_MAIN | package.regeneration)
    else:
        check_script(text, package.regenerate, package.regeneration)
        check_query_script(text, "", QUERY_REGENERATION)


# Rust.

@lru_cache(maxsize=None)
def symbol_words(source, own):
    """Attributes and macros that name symbols. In a crate of the workspace, also
    Rust files without the suffix `.rs` and features that an escape hides."""
    result = []
    if SYMBOL_HINT.search(source):
        items = cached_tokens(source)
        for i, item in enumerate(items):
            following = items[i + 1:i + 2]
            if item in SYMBOL_WORDS and (item not in ("asm", "naked", "linkage") or following in (("!",), ("=",), ("]",), (")",))):
                result.append(item)
            elif item == "link" and following == ("(",) and (
                    "#" in items[max(i - 3, 0):i - 1] and items[i - 1] == "[" or items[max(i - 2, 0):i] == ("unsafe", "(") or "cfg_attr" in items[max(i - 40, 0):i]):
                result.append(item)
    if own and FOREIGN_FILE.search(source):
        items = cached_tokens(source)
        for i, item in enumerate(items):
            if item == "include" and items[i + 1:i + 2] == ("!",):
                name = items[i + 3]
            elif item == "path" and items[i + 1:i + 2] == ("=",) and items[i - 1] in ("[", ",", "("):
                name = items[i + 2]
            else:
                continue
            if not re.fullmatch(r'"[\w./-]+\.rs"', name):
                result.append(f"{item} {name}")
    if own and FEATURE.search(source):
        items = cached_tokens(source)
        for i, item in enumerate(items):
            if item == "feature" and items[i + 1:i + 2] == ("=",) and items[i - 1] in ("(", ","):
                # An escape would hide the name of the feature from the checks.
                if not re.fullmatch(r'"[\w.-]+"', items[i + 2]):
                    result.append(f"feature {items[i + 2]}")
    return tuple(result)


def check_symbols(package, text, listed):
    """Only the generated C may define the functions that the bindings call."""
    for path in sorted(listed):
        # `##` could join a name from parts, and an assembler name could be another.
        if (path.endswith(".c") and path not in package.generated
                and re.search(rf"{package.symbols}|##|\basm\b|__asm", text(path))):
            raise ValueError(f"{path} could define {package.symbols}")
    for path in sorted(listed):
        if path in STAND_INS:
            fence(path, list(cached_tokens(text(path))), STAND_INS[path])
        elif path.endswith(".rs"):
            found = symbol_words(text(path), path.startswith("crates/"))
            if found:
                raise ValueError(f"{path} uses {', '.join(sorted(set(found)))}")


def macros_used(items):
    return {items[i] for i in range(len(items) - 2)
            if items[i + 1] == "!" and items[i + 2] in ("(", "[", "{") and re.fullmatch(r"[A-Za-z_]\w*", items[i])}


@lru_cache(maxsize=None)
def macro_names(source):
    """Macros that a file defines, and those that it imports with their origin."""
    defined, imported = set(), set()
    if not re.search(r"\bmacro|\bextern\s+crate\b|\buse\b", source):
        return defined, imported
    items = cached_tokens(source)
    for i, item in enumerate(items):
        if item == "macro_rules" and items[i + 1:i + 2] == ("!",):
            defined.add(items[i + 2])
        elif item == "macro" and re.fullmatch(r"[A-Za-z_]\w*", items[i + 1]):
            defined.add(items[i + 1])
        elif item == "macro_use":
            defined.add("#[macro_use]")
        elif item == "use" and items[i - 1:i] != ("+",):
            words = items[i + 1:items.index(";", i)] if ";" in items[i:] else ()
            origin = next((word for word in words if word != "::"), "")
            # A macro that another module of the crate passes on is seen there.
            if origin not in {*MACRO_SOURCES, "crate", "super", "self"}:
                imported.update(word for k, word in enumerate(words) if words[k + 1:k + 2] != ("::",))
            elif "as" in words:
                imported.update(words[k + 1] for k, word in enumerate(words) if word == "as")
    return defined, imported


def check_crates(package, text, listed):
    """No file of the crate may give another crate or item the name of the standard
    library: paths such as `std::cmp` in reviewed code would lead there. A module
    of that name is seen by `scope`. Nor may a file of the library have an attribute
    for itself: `#![cfg(not(test))]` in lib.rs would compile all unit tests away."""
    own = ("self", "as", package.crate.split("/")[1].replace("-", "_"), ";")
    for path in sorted(listed):
        if path.startswith(package.crate) and path.endswith(".rs"):
            items = cached_tokens(text(path))
            for i, item in enumerate(items):
                if items[i:i + 3] == ("#", "!", "[") and path.startswith(package.crate + "src/"):
                    raise ValueError(f"{path} has an attribute for the whole file")
                if (item == "crate" and items[i - 1:i] == ("extern",) and items[i + 1:i + 5] != own
                        or item in ("std", "core", "alloc") and items[i - 1:i] == ("as",)):
                    raise ValueError(f"{path} renames a crate")


def check_macros(package, text, listed):
    """No macro of the crate may take the name of one that reviewed code uses."""
    crate, used = package.crate, set()
    for path in package.whole:
        used |= macros_used(cached_tokens(text(path)))
    for path, name in package.receivers:
        for _, items in function_text(text(path), name):
            used |= macros_used(items)
    if package.component:
        used |= macros_used(cached_tokens(text(SELECTOR)))
    for path in sorted(listed):
        if path.startswith(crate + "src/") and path.endswith(".rs"):
            defined, imported = macro_names(text(path))
            found = sorted(defined & {*used, "#[macro_use]", "$"} | imported & used)
            if found:
                raise ValueError(f"{path} replaces the macros {found}")


@lru_cache(maxsize=None)
def outline(source):
    """The blocks and items of a Rust file.

    Returns `(names, start, body, end, headers)` for every item: the owner and name
    of a function or the names that another item binds, the positions of its first
    token, its body and its end, and the headers of the blocks around it.
    """
    items = cached_tokens(source)
    result, blocks, start, depth = [], [], 0, 0

    def finish(low, body, high):
        header = items[low:body]
        plain = without_attributes(header)
        for word in ("fn", "struct", "enum", "union", "trait", "type", "const", "static", "mod", "use", "impl",
                     "macro_rules", "macro"):
            if word in plain:
                break
        else:
            return
        around = tuple(items[a:b] for a, b, _ in blocks)
        result.append((word, plain, low, body, high, around))

    for i, item in enumerate(items):
        if item in ("(", "["):
            depth += 1
        elif item in (")", "]"):
            depth -= 1
        elif item == "{":
            blocks.append((start, i, depth))
            start, depth = i + 1, 0
        elif item == "}":
            low, opening, outer = blocks.pop()
            if outer == 0:
                # A braced import or initializer ends with its semicolon.
                if items[i + 1:i + 2] == (";",) or items[i + 1:i + 2] == (".",):
                    start = low
                else:
                    finish(low, opening, i + 1)
                    start = i + 1
            else:
                start = low
            depth = outer
        elif item == ";" and depth == 0:
            finish(start, i, i + 1)
            start = i + 1
    return tuple(result)


@lru_cache(maxsize=None)
def without_attributes(header):
    result, i = [], 0
    while i < len(header):
        if header[i] == "#" and "[" in header[i + 1:i + 3]:
            i = header.index("[", i)
            depth = 0
            while True:
                depth += (header[i] == "[") - (header[i] == "]")
                i += 1
                if depth == 0:
                    break
        else:
            result.append(header[i])
            i += 1
    return tuple(result)


def owner(blocks):
    """The type of the innermost implementation, or the name of the innermost function or module."""
    for header in reversed(blocks):
        plain = without_attributes(header)
        if "impl" in plain:
            rest = plain[plain.index("for") + 1:] if "for" in plain else plain[plain.index("impl") + 1:]
            depth = 0
            for k, word in enumerate(rest):
                if depth == 0 and re.fullmatch(r"[A-Za-z_]\w*", word) and rest[k + 1:k + 2] != ("::",):
                    return word
                depth += (word == "<") - (word == ">")
        for word in ("fn", "mod", "trait"):
            if word in plain[:-1]:
                return plain[plain.index(word) + 1]
    return ""


@lru_cache(maxsize=None)
def functions(source):
    """Every function with a body by `Owner::name`, as `(start, end, headers)`."""
    items = cached_tokens(source)
    result = {}
    for word, plain, low, body, high, around in outline(source):
        if word == "fn" and items[body] == "{":
            k = plain.index("fn")
            if not re.fullmatch(r"[A-Za-z_]\w*", plain[k + 1]):
                continue
            name = "::".join(filter(None, (owner(around), plain[k + 1])))
            result.setdefault(name, []).append((low, high, around))
    return result


def is_test(header):
    """A block that only the test build has."""
    words = " ".join(header)
    return bool(re.search(r"# \[ cfg \( (test|all \( test\b[^#]*) ", words))


@lru_cache(maxsize=None)
def module_files(source, path):
    """Files of the modules that only the test build of a file has."""
    items = cached_tokens(source)
    folder, name = path.rsplit("/", 1)
    inner = folder if name in ("lib.rs", "mod.rs", "main.rs") else f"{folder}/{name[:-3]}"
    result = set()
    for word, plain, low, body, high, around in outline(source):
        header = items[low:body]
        tested = is_test(header) or any(map(is_test, around))
        if word == "mod" and items[body] == ";" and tested:
            located = [items_[2] for items_ in (header[i:i + 3] for i in range(len(header)))
                       if items_[:2] == ("path", "=")]
            if located:
                result.add(f"{folder}/" + located[0].strip('"'))
            else:
                module = f"{inner}/{plain[plain.index('mod') + 1]}"
                result.update((module + ".rs", module + "/"))
    for i, item in enumerate(items):
        if item == "include" and items[i + 1:i + 2] == ("!",):
            if any(low <= i < high and (is_test(items[low:body]) or any(map(is_test, around)))
                   for word, _, low, body, high, around in outline(source)):
                result.add(f"{folder}/" + items[i + 3].strip('"'))
    return frozenset(result)


def test_files(text, listed, crate):
    """The files that only test builds compile."""
    result = set()
    for path in listed:
        if path.startswith(crate + "src/") and path.endswith(".rs") and "test" in text(path):
            result |= module_files(text(path), path)
    return result


def guarded(items, position):
    """The statement, field or item around a position, with its attributes."""
    low, depth = position, 0
    while low > 0:
        item = items[low - 1]
        if depth == 0 and item in (";", "{", "}"):
            break
        depth += (item in (")", "]")) - (item in ("(", "["))
        if depth < 0:
            # Inside parentheses: go on from the group's opening.
            depth = 0
        low -= 1
    high, depth = position, 0
    for k in range(low, position):
        depth += (items[k] in ("(", "[", "{")) - (items[k] in (")", "]", "}"))
    while high < len(items):
        item = items[high]
        depth += (item in ("(", "[", "{")) - (item in (")", "]", "}"))
        high += 1
        if depth < 0:
            high -= 1
            break
        if depth == 0 and (item == ";" or item == "," or item == "}" and items[high:high + 1] not in (("else",), (";",), (".",), ("?",))):
            break
    return low, high


def mentions(source, words):
    """Positions of any of the phrases outside code that only tests have."""
    phrases = [cached_tokens(word) for word in words]
    phrases = [phrase for phrase in phrases if all(item in source for item in phrase)]
    if not phrases:
        return []
    items = cached_tokens(source)
    found = [i for i, item in enumerate(items) for phrase in phrases
             if item == phrase[0] and items[i:i + len(phrase)] == phrase]
    if not found:
        return []
    blocks = outline(source)
    hidden = [(low, high) for _, _, low, body, high, around in blocks if is_test(items[low:body])]
    # A plain import calls nothing. One with another name, or from the binding, counts.
    imports = [(low, high) for word, _, low, body, high, around in blocks if word == "use"]
    return [i for i in found if not any(low <= i < high for low, high in hidden)
            and not (items[i + 1] in (",", "}", ";") and any(low <= i < high for low, high in imports))]


def callers(package, text, listed):
    """Each function or loose item of the crate that names one of `calls`."""
    crate, words, whole = package.crate, package.calls, package.whole
    skipped = test_files(text, listed, crate)
    folders = tuple(name for name in skipped if name.endswith("/"))
    result = {}
    for path in sorted(listed):
        if (not path.startswith(crate) or not path.endswith(".rs") or path in whole or path in skipped
                or path.startswith(folders) or path.startswith((crate + "makoto/", crate + "tests/")) or path == crate + "build.rs"):
            continue
        source = text(path)
        items = cached_tokens(source)
        found = mentions(source, words)
        if not found:
            continue
        spans = [(low, high, name) for name, places in functions(source).items() for low, high, _ in places]
        for i in found:
            around = [span for span in spans if span[0] <= i < span[1]]
            name = min(around)[2] if around else ""
            low, high = guarded(items, i)
            result.setdefault((path, name), set()).add((low, high))
    return result


def function_text(source, name):
    """The functions of this name with the headers of the blocks around them."""
    items = cached_tokens(source)
    return [[list(map(list, around)), list(items[low:high])]
            for low, high, around in functions(source).get(name, ())]


def check_callers(package, text, listed):
    """The rule for callers (verification/lean/README.md, "Makoto packages").

    Every function that names the binding, its feature or an entry function is in
    `receivers`, by the digest of the whole function, or in `statements`, by the
    digest of the statements that name them. `receivers` also holds the functions
    through which a result passes on. In the files of `scopes`, the names that
    this code uses must mean the same as before.
    """
    receivers, statements = package.receivers, package.statements
    found = callers(package, text, listed)
    unknown = sorted(set(found) - set(receivers) - set(statements))
    if unknown:
        raise ValueError(f"unreviewed callers of the binding: {unknown}")
    gone = sorted(set(statements) - set(found))
    if gone:
        raise ValueError(f"reviewed callers no longer name the binding: {gone}")
    for (path, name), expected in receivers.items():
        found_text = function_text(text(path), name)
        if not found_text:
            raise ValueError(f"no function {name} in {path}")
        fence(f"{path}: fn {name}", found_text, expected)
    for (path, name), expected in statements.items():
        items = cached_tokens(text(path))
        fence(f"{path}: statements in {name or 'the file'} that name the binding",
              [list(items[low:high]) for low, high in sorted(found[path, name])], expected)
    used = reviewed_names(package, text)
    for path, expected in package.scopes.items():
        fence(f"names bound in {path}", scope(text(path), used), expected)


KEYWORDS = set("""
    _ Self as async await break const continue crate dyn else enum extern false fn for if impl in let loop match
    mod move mut pub ref return self static struct super trait true type union unsafe use where while
""".split())


def names_in(items):
    return {item for item in items if re.fullmatch(r"[A-Za-z_]\w*", item)} - KEYWORDS


@lru_cache(maxsize=None)
def scope(source, used):
    """What a file binds to the used names: constants, imports, types and the
    headers of functions, each with its attributes and the blocks around it."""
    items = cached_tokens(source)
    result = []
    for word, plain, low, body, high, around in outline(source):
        header = items[low:body]
        if is_test(header) or any(map(is_test, around)):
            continue
        if any("fn" in without_attributes(block) for block in around):
            continue
        if word == "use":
            bound = {word for k, word in enumerate(plain) if plain[k + 1:k + 2] != ("::",)}
            if not bound & (used | {"*"}):
                continue
            kept = items[low:high]
        else:
            k = plain.index(word)
            name = plain[k + 1] if word != "impl" else owner((*around, header))
            if word == "const" and name in ("fn", "unsafe") or name not in used:
                continue
            # A method matters if its type does.
            if word == "fn" and around and owner(around) not in used:
                continue
            kept = header if word in ("fn", "mod", "impl", "trait") else items[low:high]
        result.append([list(map(list, around)), list(kept)])
    return result


def reviewed_names(package, text):
    """The names in the binding and in the reviewed functions, those in the
    constants and types that these use, and the modules that hold them."""
    used = set(names_in(cached_tokens(text(package.binding))))
    for path in (*package.whole, *package.scopes, *(path for path, _ in package.receivers)):
        used |= set(path.removesuffix(".rs").split("/")[3:])
    for path, name in package.receivers:
        for around, items in function_text(text(path), name):
            used |= names_in(items) | {word for block in around for word in names_in(block)}
    while True:
        # The names of an import come from elsewhere.
        found = {word for path in package.scopes for _, items in scope(text(path), frozenset(used))
                 if "use" not in without_attributes(tuple(items)) for word in names_in(items)}
        if found <= used:
            return frozenset(used)
        used |= found


# Cargo.

def feature_mentions(value, feature, path=()):
    """Every place in a manifest that names the feature."""
    if isinstance(value, dict):
        for key, item in value.items():
            if feature in key:
                yield *path, key
            yield from feature_mentions(item, feature, (*path, key))
    elif isinstance(value, list):
        for item in value:
            yield from feature_mentions(item, feature, path)
    elif isinstance(value, str) and feature in value:
        yield path


def check_cargo(package, text, listed):
    """The feature is off by default and forwarded as before, the C is compiled by
    the registry's `cc` from the reviewed build scripts, and no setting of the
    workspace replaces a crate, a tool or a flag."""
    crate, feature, forwarded = package.crate, package.feature, package.forwarded
    manifests = sorted(path for path in listed if re.fullmatch(r"crates/[^/]+/Cargo\.toml", path))
    for path in (*manifests, "Cargo.toml"):
        manifest = manifest_of(text(path))
        forwards = forwarded.get(path)
        found = set(feature_mentions(manifest, feature))
        allowed = {place for name, *place in package.elsewhere if name == path for place in [tuple(place)]}
        if forwards is not None:
            allowed.add(("features", feature))
        if found != allowed or manifest.get("features", {}).get(feature) != forwards:
            raise ValueError(f"{path} uses {feature} in {sorted(found ^ allowed) or 'another way'}")
        for table in (manifest, *manifest.get("target", {}).values(), manifest.get("workspace", {})):
            for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                for name, entry in table.get(kind, {}).items():
                    if isinstance(entry, dict) and "package" in entry:
                        raise ValueError(f"{path} takes {name} from the crate {entry['package']}")
                    # A crate names itself to turn on its test features.
                    expected = ("crates/" + name if path == "Cargo.toml" else
                                "." if path.split("/")[1] == name else "../" + name)
                    if isinstance(entry, dict) and entry.get("path", expected) != expected:
                        raise ValueError(f"{path} takes {name} from {entry['path']}")
                    # That would hide what the tests of the crate run without the feature.
                    ported = [feature for feature in entry.get("features", ()) if re.match("makoto-|learned-", feature)
                              ] if isinstance(entry, dict) and expected == "." else ()
                    if ported:
                        raise ValueError(f"{path} turns {ported} on for its own tests")
        if {"build", "links"} & set(manifest.get("package", {})):
            raise ValueError(f"{path} selects a build script")
    manifest = manifest_of(text(crate + "Cargo.toml"))
    if manifest.get("build-dependencies") != {"cc": {"version": "1", "optional": True}}:
        raise ValueError(f"other build dependencies of {crate}")
    # A table can also run a test file without its tests, or not at all.
    if {"lib", "test"} & set(manifest) or {"autotests", "autobenches"} & set(manifest["package"]):
        raise ValueError(f"{crate} changes its default targets")
    # An unused binding is a warning, and clippy refuses warnings. A table can also set a `cfg`.
    if "lints" in manifest or "lints" in manifest_of(text("Cargo.toml"))["workspace"]:
        raise ValueError(f"{crate} changes the lints of the compiler")
    workspace = manifest_of(text("Cargo.toml"))
    if any(not re.fullmatch(r"crates/[\w-]+", member) for member in workspace["workspace"]["members"]):
        raise ValueError("the workspace has members outside crates")
    fence("the profiles of the workspace", workspace.get("profile"), WORKSPACE["profile"])
    fence("the replaced crates of the workspace", [workspace.get("patch"), workspace.get("replace")], WORKSPACE["patch"])
    fence("the resolver of the workspace", workspace["workspace"].get("resolver"), WORKSPACE["resolver"])
    fence("rust-toolchain.toml", manifest_of(text("rust-toolchain.toml")), WORKSPACE["toolchain"])
    sources = {entry.get("source") for entry in manifest_of(text("Cargo.lock"))["package"] if entry["name"] == "cc"}
    if sources != {"registry+https://github.com/rust-lang/crates.io-index"}:
        raise ValueError(f"the C compiler driver comes from {sorted(map(str, sources))}")
    for path, expected in BUILD_SCRIPTS.items():
        if path in listed:
            fence(path, build_script(text(path)), expected)


def build_script(source):
    """A build script without the entries of its table of packages, each a feature
    gate, a name and a file `makoto/<directory>/<name>.c`."""
    joined = " ".join(cached_tokens(source))
    gate = r'# \[ cfg \( (?:any \( )?(?:feature = "[\w-]+"(?: , )?)+(?: \))? \) \] '
    entry = r'\( "(\w+)" , "makoto/(?:\w+/)?\1\.c" \) , '
    head, opening, rest = joined.partition("for ( name , path ) in [ ")
    if not opening:
        return joined.split()
    return re.sub(r'(?<=any \( )feature = "[\w-]+"(?: , feature = "[\w-]+")*', "", head).split() + \
        re.sub(f"(?:{gate})?{entry}", "", rest).split()


# Python.

@lru_cache(maxsize=None)
def script(source, relative):
    """The top-level statements of a Python file by name. A decorator, a loose
    expression or a second binding could replace what the reviewed functions do."""
    result = {}
    bound = set()
    tree = ast.parse(source)
    for i, node in enumerate(tree.body):
        if i == 0 and isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant):
            continue
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            name = "imports"
            bound |= {(alias.asname or alias.name).split(".")[0] for alias in node.names}
        elif isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            name = node.targets[0].id
        elif isinstance(node, ast.FunctionDef) and not node.decorator_list:
            name = node.name
        elif isinstance(node, ast.If) and i == len(tree.body) - 1:
            name = "main guard"
        else:
            raise ValueError(f"unreviewed statement in {relative}, line {node.lineno}")
        if name != "imports" and (name in result or name in bound or hasattr(builtins, name)):
            raise ValueError(f"{relative} binds {name} again")
        result.setdefault(name, []).append(ast.get_source_segment(source, node))
    if any(isinstance(node, (ast.Global, ast.Nonlocal)) for node in ast.walk(tree)):
        raise ValueError(f"{relative} assigns to names of the module inside a function")
    return result


def check_script(text, relative, expected):
    """The parts of a regeneration script that serves one package."""
    found = script(text(relative), relative)
    if set(found) != set(expected):
        raise ValueError(f"other parts of {relative}: {sorted(set(found) ^ set(expected))}")
    for name, recorded in expected.items():
        fence(f"{name} in {relative}", found.get(name), recorded)


# The script of kasumi-query serves many packages. A digest of its text would
# change with every new one, and digests of chosen statements would miss a new
# statement between them. So the script is reduced to what it does for one
# package: a branch, table entry or option goes only if it cannot run for this
# package and dropping it has no other effect. Everything else is compared.

UNKNOWN = object()
INERT = (ast.Constant, ast.Name, ast.Tuple, ast.List, ast.Dict, ast.BinOp, ast.operator, ast.Compare, ast.cmpop,
         ast.BoolOp, ast.boolop, ast.UnaryOp, ast.unaryop, ast.IfExp, ast.JoinedStr, ast.FormattedValue,
         ast.GeneratorExp, ast.comprehension, ast.expr_context)
PURE = {"range", "enumerate", "len"}
# These parameters are the name of the package in every call that `query_program` keeps.
SERVING = {"regenerate": "module", "library_sources": "module"}


def inert(node, pure=()):
    """An expression that can only give a value. `pure` names functions without effects."""
    if isinstance(node, ast.Call):
        method = node.func
        return (isinstance(method, ast.Name) and method.id in pure or is_format(method)) and not node.keywords and all(
            inert(item, pure) for item in node.args)
    return is_format(node) or isinstance(node, INERT) and all(inert(item, pure) for item in ast.iter_child_nodes(node))


def is_format(node):
    return (isinstance(node, ast.Attribute) and node.attr in ("format", "join")
            and isinstance(node.value, ast.Constant) and isinstance(node.value.value, str))


def equal(left, right):
    if UNKNOWN in (left, right):
        return UNKNOWN
    if isinstance(left, tuple) and isinstance(right, tuple):
        if len(left) != len(right):
            return False
        found = [equal(a, b) for a, b in zip(left, right)]
        return False if False in found else UNKNOWN if UNKNOWN in found else True
    return type(left) is type(right) and left == right


def decided(node, known):
    """The value of a comparison of known names and constants, or UNKNOWN."""
    if isinstance(node, ast.Constant):
        return node.value
    if isinstance(node, ast.Name):
        return known.get(node.id, UNKNOWN)
    if isinstance(node, ast.Tuple):
        return tuple(decided(item, known) for item in node.elts)
    if isinstance(node, ast.Compare) and len(node.ops) == 1 and inert(node):
        left, right = decided(node.left, known), decided(node.comparators[0], known)
        kind = node.ops[0]
        if isinstance(kind, (ast.Eq, ast.NotEq)):
            result = equal(left, right)
        elif isinstance(kind, (ast.In, ast.NotIn)) and isinstance(right, tuple):
            found = [equal(left, item) for item in right]
            result = True if True in found else UNKNOWN if UNKNOWN in found else False
        else:
            return UNKNOWN
        return result if result is UNKNOWN or isinstance(kind, (ast.Eq, ast.In)) else not result
    return UNKNOWN


class Reduced(ast.NodeTransformer):
    """The statements of a function that can run when the names in `known` have
    their values."""

    def __init__(self, known, tables, pure):
        self.known, self.tables, self.pure = known, tables, pure

    def visit_Name(self, node):
        return ast.Constant(self.known[node.id]) if node.id in self.known else node

    def visit_JoinedStr(self, node):
        parts = []
        for item in self.generic_visit(node).values:
            if (isinstance(item, ast.FormattedValue) and item.conversion == -1 and not item.format_spec
                    and isinstance(item.value, ast.Constant) and isinstance(item.value.value, str)):
                item = item.value
            if parts and isinstance(item, ast.Constant) and isinstance(parts[-1], ast.Constant):
                parts[-1] = ast.Constant(parts[-1].value + item.value)
            else:
                parts.append(item)
        if all(isinstance(item, ast.Constant) for item in parts):
            return ast.Constant("".join(item.value for item in parts))
        return ast.JoinedStr(parts)

    def visit_Compare(self, node):
        found = decided(node, self.known)
        return self.generic_visit(node) if found is UNKNOWN else ast.Constant(found)

    def visit_BoolOp(self, node):
        neutral = isinstance(node.op, ast.And)
        kept = []
        for item in map(self.visit, node.values):
            if isinstance(item, ast.Constant) and isinstance(item.value, bool):
                if item.value == neutral:
                    continue
                # What stands before it is still evaluated unless it is inert.
                kept = [item] if all(map(inert, kept)) else [*kept, item]
                break
            kept.append(item)
        if len(kept) > 1:
            return ast.BoolOp(node.op, kept)
        return kept[0] if kept else ast.Constant(neutral)

    def visit_IfExp(self, node):
        node = self.generic_visit(node)
        if isinstance(node.test, ast.Constant):
            return node.body if node.test.value else node.orelse
        return node

    def visit_Assign(self, node):
        node = self.generic_visit(node)
        if ast.unparse(node.targets[0]) in self.tables and isinstance(node.value, ast.Dict):
            entries = [(key, value) for key, value in zip(node.value.keys, node.value.values)
                       if not (isinstance(key, ast.Constant) and isinstance(key.value, str)
                               and key.value != self.known["module"] and inert(value, self.pure))]
            node.value = ast.Dict([key for key, _ in entries], [value for _, value in entries])
        return node

    def visit_If(self, node):
        test = self.visit(node.test)
        if isinstance(test, ast.Constant):
            return self.block(node.body if test.value else node.orelse)
        return ast.If(test, self.block(node.body) or [ast.Pass()], self.block(node.orelse))

    def block(self, nodes):
        result = []
        for node in nodes:
            for part in separate(node):
                found = self.visit(part)
                result += found if isinstance(found, list) else [found]
            if result and isinstance(result[-1], (ast.Return, ast.Raise, ast.Continue, ast.Break)):
                break
        return result

    def generic_visit(self, node):
        for name, value in ast.iter_fields(node):
            if name in ("body", "orelse", "finalbody") and isinstance(value, list):
                setattr(node, name, self.block(value))
            elif isinstance(value, list):
                setattr(node, name, [self.visit(item) if isinstance(item, ast.AST) else item for item in value])
            elif isinstance(value, ast.AST):
                setattr(node, name, self.visit(value))
        return node


def separate(node):
    """`a, b = x, y` as two statements if the order makes no difference."""
    if isinstance(node, ast.Assign) and len(node.targets) == 1:
        target, value = node.targets[0], node.value
        if (isinstance(target, ast.Tuple) and isinstance(value, ast.Tuple) and len(target.elts) == len(value.elts)
                and all(isinstance(item, ast.Name) for item in target.elts) and inert(value)
                and not {item.id for item in target.elts} & {item.id for item in ast.walk(value) if isinstance(item, ast.Name)}):
            return [ast.Assign([name], item, lineno=node.lineno) for name, item in zip(target.elts, value.elts)]
    return [node]


def without_unused(function, pure):
    """Drop values that nothing reads, such as the types that only another package names."""
    while True:
        read = {node.id for node in ast.walk(function) if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Load)}

        def unused(node):
            if isinstance(node, ast.For):
                return not node.body and not node.orelse and isinstance(node.target, ast.Name) and inert(node.iter, pure)
            return (isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name)
                    and node.targets[0].id not in read and inert(node.value, pure))
        dropped = False
        for node in ast.walk(function):
            for name in ("body", "orelse", "finalbody"):
                items = getattr(node, name, None)
                if isinstance(items, list) and any(map(unused, items)):
                    setattr(node, name, [item for item in items if not unused(item)])
                    dropped = True
        if not dropped:
            return function


def bindings(function):
    """Every name that a function binds, once for each place."""
    result = []
    for node in ast.walk(function):
        if isinstance(node, ast.Name):
            result += [node.id] if not isinstance(node.ctx, ast.Load) else []
        elif isinstance(node, ast.alias):
            result.append((node.asname or node.name).split(".")[0])
        elif not isinstance(node, (ast.Attribute, ast.Constant, ast.keyword, ast.ImportFrom)):
            # Arguments, nested functions and classes, caught errors and patterns.
            result += [value for _, value in ast.iter_fields(node) if isinstance(value, str)]
    return result


def reduced(function, module):
    """A function of the script without what only other packages use."""
    known = {}
    parameter = SERVING.get(function.name) if module else None
    names = [node for node in ast.walk(function) if isinstance(node, ast.Name)]
    stored = bindings(function)
    # Where something else binds it as well, every branch stays.
    if parameter in [argument.arg for argument in function.args.args] and stored.count(parameter) == 1:
        known = {"module": module}
    once = {part.targets[0].id: part.value for node in ast.walk(function) for part in separate(node)
            if isinstance(part, ast.Assign) and len(part.targets) == 1 and isinstance(part.targets[0], ast.Name)
            and stored.count(part.targets[0].id) == 1}
    pure = PURE - set(stored) | {name for name, value in once.items() if is_format(value)}
    lookups = [ast.unparse(node) for node in ast.walk(function) if isinstance(node, ast.Subscript)]
    tables = {name for name, value in once.items() if known and isinstance(value, ast.Dict)
              and lookups.count(f"{name}[module]") == sum(node.id == name for node in names) - 1}
    # Code that never runs would still make the function a generator, whose call does nothing.
    if any(isinstance(node, (ast.Yield, ast.YieldFrom)) for node in ast.walk(function)):
        raise ValueError(f"{function.name} in {QUERY_SCRIPT} is a generator")
    function.body = Reduced(known, tables, pure).block(function.body)
    if function.name == "main":
        function.body = [node for node in function.body if not other_option(node, module)]
    return without_unused(function, pure)


def other_option(node, module):
    """An argument of `main` that selects another package."""
    call = node.value if isinstance(node, ast.Expr) else None
    if not isinstance(call, ast.Call) or ast.unparse(call.func) != "packages.add_argument":
        return False
    found = {item.arg: item.value.value for item in call.keywords if isinstance(item.value, ast.Constant)}
    return (len(call.args) == 1 and isinstance(call.args[0], ast.Constant)
            and str(call.args[0].value).startswith("--") and len(found) == len(call.keywords)
            and set(found) == {"dest", "action", "const", "help"} and found["dest"] == "module"
            and found["action"] == "store_const" and found["const"] not in (module, None))


@lru_cache(maxsize=None)
def query_program(source, module):
    """What the script does for one package: the reduced `main` and all that it
    reaches. Without a package, what the scripts of the other crates load."""
    script(source, QUERY_SCRIPT)
    parts, imports = {}, {}
    for node in ast.parse(source).body:
        if isinstance(node, ast.Expr):
            continue  # `script` accepts the docstring only
        if isinstance(node, ast.Import | ast.ImportFrom):
            for alias in node.names:
                name = (alias.asname or alias.name).split(".")[0]
                origin = node.module if isinstance(node, ast.ImportFrom) else alias.name
                if name in imports:
                    raise ValueError(f"{QUERY_SCRIPT} imports {name} twice")
                imports[name] = [origin, alias.name, alias.asname]
                if (alias.asname or alias.name == "*" or getattr(node, "level", 0)
                        or origin.split(".")[0] not in sys.stdlib_module_names):
                    raise ValueError(f"{QUERY_SCRIPT} imports {name} from {origin}")
        elif isinstance(node, ast.FunctionDef):
            defaults = [*node.args.defaults, *filter(None, node.args.kw_defaults)]
            annotated = [item.annotation for item in ast.walk(node.args) if isinstance(item, ast.arg)]
            # Python evaluates these when it loads the script.
            if not all(map(inert, defaults)) or any(annotated) or node.returns or getattr(node, "type_params", ()):
                raise ValueError(f"{node.name} in {QUERY_SCRIPT} does something when it is defined")
            parts[node.name] = node
        elif isinstance(node, ast.Assign):
            parts[node.targets[0].id] = node
        else:
            parts["main guard"] = node
    waiting = ["main guard", "main"] if module else ["package", "reject_mutation"]
    result = {}
    while waiting:
        name = waiting.pop()
        if name in result or name not in {*parts, *imports}:
            continue
        if name in imports:
            result[name] = imports[name]
            continue
        node = parts[name]
        if isinstance(node, ast.FunctionDef):
            node = reduced(node, module)
        result[name] = ast.unparse(node)
        waiting += sorted({item.id for item in ast.walk(node) if isinstance(item, ast.Name)})
    for name, node in parts.items():
        if isinstance(node, ast.Assign) and name not in result and not inert(node.value):
            raise ValueError(f"{name} in {QUERY_SCRIPT} could do something when the script starts")
    return result


@lru_cache(maxsize=None)
def older_programs(source):
    return [[name, digest(query_program(source, name))] for name in OLDER_PACKAGES]


def check_query_script(text, module, expected):
    """`expected` has a digest for each part. For a new package, record what
    `{name: digest(part) for name, part in query_program(text(QUERY_SCRIPT), module).items()}`
    adds to QUERY_REGENERATION and QUERY_MAIN, after reading these parts."""
    found = query_program(text(QUERY_SCRIPT), module)
    if set(found) != set(expected):
        raise ValueError(f"{QUERY_SCRIPT} uses other parts for {module or 'the other crates'}: "
                         f"{sorted(set(found) ^ set(expected))}")
    for name, recorded in expected.items():
        fence(f"{name} in {QUERY_SCRIPT} for {module or 'the other crates'}", found[name], recorded)
    if module:
        fence(f"what {QUERY_SCRIPT} does for {', '.join(OLDER_PACKAGES)}", older_programs(text(QUERY_SCRIPT)), OLDER_PROGRAMS)


FEATURES = r'any \( feature = "[\w-]+"(?: , feature = "[\w-]+")*(?: ,)? \)'


def selection(source):
    """The part of the harness of kasumi-query that chooses the Rust reference, the
    rest, which measures, and the feature of each component. A new package adds a
    feature and components."""
    items = list(cached_tokens(source))
    joined = re.sub(FEATURES, "any ( FEATURES )", " ".join(items))
    head, opening, rest = joined.partition("pub ( crate ) enum Component { ")
    table, end, tail = rest.partition(" }")
    components = re.findall(r'# \[ cfg \( feature = "([\w-]+)" \) \] ([A-Za-z]\w*) ,', table)
    if not opening or " ".join(f'# [ cfg ( feature = "{feature}" ) ] {name} ,' for feature, name in components) != table:
        raise ValueError(f"other components in {SELECTOR}")
    names = [name for _, name in components]
    if len(set(names)) != len(names):
        raise ValueError(f"a component of {SELECTOR} appears twice")
    kept, measuring, covered = [], [], 0
    for word, plain, low, body, high, around in sorted(outline(source), key=lambda item: item[2]):
        if around:
            continue
        if low != covered:
            break
        covered = high
        bound = names_in(plain) if word in ("use", "macro_rules", "macro") else {owner((plain,))} if word == "impl" else {
            plain[plain.index(word) + 1]}
        if word in ("mod", "macro_rules", "macro") or bound & {*names, "Component", "query", "reference", "compare", "compare_inputs"} or "*" in plain:
            whole = re.sub(FEATURES, "any ( FEATURES )", " ".join(items[low:high]))
            if word == "fn":
                # Without the function a test does not build. A second one would be in `kept`.
                whole = whole.removeprefix("# [ cfg ( any ( FEATURES ) ) ] ")
            kept.append(whole.replace(table, "COMPONENTS"))
        else:
            measuring.append(" ".join(items[low:high]))
    if covered != len(items):
        # A macro could define another component.
        raise ValueError(f"{SELECTOR} has an item of an unknown kind: {' '.join(items[covered:covered + 8])}")
    return kept, measuring, dict((name, feature) for feature, name in components)


def check_selector(package, text):
    """The tests run both sides only if the harness sends each to its own."""
    if not package.component or not package.module:
        raise ValueError(f"{package.name} does not name its `module` and `component`")
    kept, _, components = selection(text(SELECTOR))
    if components.get(package.component) != package.feature:
        raise ValueError(f"{package.component} in {SELECTOR} belongs to {components.get(package.component)}")
    fence(f"the choice of the Rust reference in {SELECTOR}", kept, SELECTION)
    crate = text(package.crate + "src/lib.rs")
    items = cached_tokens(crate)
    found = [" ".join(items[low:high]) for word, plain, low, body, high, around in outline(crate)
             if word in ("mod", "use") and not around and "paired_bench" in plain]
    if len(found) != 1 or not re.fullmatch(rf"# \[ cfg \( all \( test , {FEATURES} \) \) \] mod paired_bench ;", found[0]):
        raise ValueError("the crate takes its test harness from elsewhere")


# Published times.

TIMED = re.compile(r"compare|paired_bench|\bbench_")
CLOCKED = re.compile(r"_CPUTIME|_CPU_ID|KERNEL \{|cpu_ratio")


def arguments(items, start):
    """The arguments of the call whose parenthesis opens at start."""
    result, low, depth, bars = [], start + 1, 0, False
    for i in range(start, len(items)):
        item = items[i]
        if item in ("(", "[", "{"):
            depth += 1
        elif item in (")", "]", "}"):
            depth -= 1
            if depth == 0:
                return result + [items[low:i]] * (low < i)
        elif depth == 1 and item == "|" and (bars or items[i - 1] in ("(", ",", "move")):
            # The commas between the parameters of a closure.
            bars = not bars
        elif depth == 1 and item == "," and not bars:
            result.append(items[low:i])
            low = i + 1
    raise ValueError("unclosed call")


@lru_cache(maxsize=None)
def timed_sides(source):
    """The two sides of each measurement of a file that calls the harness, or None
    if it does not. A side is the closure or value that chooses its code."""
    if not TIMED.search(source):
        return None
    items, found, benchmark = cached_tokens(source), [], False
    for i, item in enumerate(items):
        if item == "fn" and items[i + 1].startswith("bench_"):
            benchmark = True
        elif item == "paired_bench":
            group = items[i + 2:items.index("}", i)] if items[i + 1:i + 3] == ("::", "{") else items[i + 2:i + 3]
            benchmark |= bool({"compare", "compare_inputs", "*"} & set(group)) and items[i + 1] == "::"
            if items[i + 1:i + 2] == ("as",) or "self" in group or any(
                    word in ("compare", "compare_inputs") and group[k + 1:k + 2] == ("as",) for k, word in enumerate(group)):
                raise ValueError("another name for the test harness")
        elif item in ("compare", "compare_inputs") and items[i + 1] == "(" and items[i - 1] != "fn":
            given = arguments(items, i + 1)
            # Other functions of this name take fewer arguments.
            if len(given) == 5 and items[i - 1] != ".":
                benchmark = True
                sides = given[3:] if item == "compare" else arguments(given[3], 0) if given[3][0] == "[" else ()
                found.append(tuple(sides))
            elif len(given) == 4 and items[i - 1] == ".":
                benchmark = True
    return tuple(found) if benchmark else None


def check_measurement(text, listed):
    """A published time compares the port with Rust, in alternating order, in thirty
    pairs after four that are not counted, and the ratio is Rust to Makoto.

    `SELECTION` and `MEASUREMENT` cover the harness of kasumi-query, and the checks
    of the other crates compare theirs in full. A new digest does not excuse a
    harness that lacks one of the statements in `HARNESSES`.
    """
    for path, required in HARNESSES.items():
        items = list(cached_tokens(text(path)))
        for fragment in required:
            try:
                at(items, fragment)
            except ValueError:
                raise ValueError(f"{path} no longer measures with {' '.join(fragment.split())!r}") from None
        if sum(KERNEL in item for item in items) != 1:
            raise ValueError(f"{path} prints its result elsewhere")
    fence(f"the measurement in {SELECTOR}", selection(text(SELECTOR))[1], MEASUREMENT)
    for path, expected in PROGRAMS.items():
        fence(path, list(cached_tokens(text(path))), expected)
    checks = source_checks(text(CHECK_ALL))
    crates = tuple(path.split("src/")[0] for path in HARNESSES)
    found = set()
    for path in sorted(listed):
        if not path.endswith(".rs") or not path.startswith("crates/") or path in HARNESSES:
            continue
        source = text(path)
        if CLOCKED.search(source) and path not in PROGRAMS:
            raise ValueError(f"{path} takes or prints times without a reviewed harness")
        if not path.startswith(crates):
            continue
        sides = timed_sides(source)
        if sides is None:
            continue
        found.add(path)
        for pair in sides:
            if len(pair) == 2 and pair[0] == pair[1]:
                raise ValueError(f"{path} times {' '.join(pair[0])} against itself")
        recorded = CASES.get(path)
        if recorded is None:
            raise ValueError(f"unreviewed benchmark {path}, its digest is {digest(list(cached_tokens(source)))}")
        if recorded not in checks:
            fence(f"the measured code in {path}", list(cached_tokens(source)), recorded)
    if found != set(CASES):
        raise ValueError(f"reviewed benchmarks are gone: {sorted(set(CASES) - found)}")


# Lean.

COMMANDS = set("""
    abbrev attribute axiom class def deriving elab elab_rules end example export extern include inductive infix
    infixl infixr initialize instance lemma local macro macro_rules mutual namespace noncomputable notation omit
    opaque open partial postfix prefix private protected run_cmd scoped section set_option structure syntax
    theorem universe unsafe variable
""".split())
UNPROVED = {"sorry", "admit", "native_decide", "axiom", "unsafe", "implemented_by", "extern", "skipKernelTC", "ofReduceBool"}


@lru_cache(maxsize=None)
def commands(source):
    """The top-level commands of a Lean file without comments, as words."""
    kept = []
    i = depth = 0
    while i < len(source):
        if source.startswith("/-", i):
            depth += 1
            i += 2
        elif depth and source.startswith("-/", i):
            depth -= 1
            i += 2
        elif depth:
            kept.append("\n" * (source[i] == "\n"))
            i += 1
        elif source.startswith("--", i):
            i = (source + "\n").index("\n", i)
        else:
            kept.append(source[i])
            i += 1
    return [part.split() for part in re.split(r"\n(?=\S)", "".join(kept)) if part.split()]


def statement(words):
    """A theorem without its proof."""
    depth = 0
    for i, word in enumerate(words):
        # A proof by cases starts with its first bar, unless a `match` has it.
        if depth == 0 and (word in (":=", "where") or word == "|" and "match" not in words[:i]):
            return words[:i]
        depth += sum((c in "([{⟨") - (c in ")]}⟩") for c in word)
    raise ValueError(f"no proof of {words[1]}")


def identifiers(words):
    """The names in a text, dotted and by their parts."""
    dotted = {name.strip(".") for word in words for name in re.findall(r"[\w.'!?]+", word)}
    return dotted | {part for name in dotted for part in name.split(".")}


def check_statements(package, text):
    """The statements of the proof modules, in the order of their imports.

    `modules` has the digest of every definition and of the statement of every
    theorem that the audit requires. The first module imports
    the generated `Source` module. Nothing else may be declared than further
    theorems, and none may take a name that a reviewed statement uses: Lean would
    read the unchanged statement with another meaning.
    """
    namespace, modules = package.namespace, package.modules
    previous = namespace.split(".")[-1] + "Source"
    generated = [word for command in commands(text(f"{LEAN}Kasumi/{previous}.lean")) for word in command]
    vocabulary = identifiers(generated)
    found, further = {}, []
    for module, expected in modules.items():
        source = text(f"{LEAN}Kasumi/{module}.lean")
        items = commands(source)
        frame = [["import", f"Kasumi.{previous}"], ["namespace", namespace], ["open", "Source"]]
        if items[:3] != frame or items[-1] != ["end", namespace]:
            raise ValueError(f"{module} opens another scope")
        if any('"' in word for words in items for word in words):
            raise ValueError(f"{module} has a string, which could hide a comment")
        names = set()
        for words in items[3:-1]:
            if words in (["mutual"], ["end"]):
                continue
            # Lean accepts a further command at any column.
            later = [word for word in words[1:] if word in COMMANDS or word.startswith(("@[", "#"))]
            if words[0] not in ("theorem", "def", "abbrev", "structure", "inductive") or later:
                raise ValueError(f"{module}: unreviewed Lean command {' '.join([*words[:4], *later])}")
            if UNPROVED & set(re.findall(r"\w+", " ".join(words))):
                raise ValueError(f"{module} is not a complete proof")
            name = words[1]
            if name in names or name in found:
                raise ValueError(f"second Lean declaration {name}")
            names.add(name)
            if name in expected:
                reviewed = statement(words) if words[0] == "theorem" else words
                fence(f"Lean {words[0]} {name}", reviewed, expected[name])
                vocabulary |= identifiers(reviewed[2:])
                found[name] = words[0]
            elif words[0] == "theorem":
                further.append(name)
            else:
                raise ValueError(f"unreviewed Lean {words[0]} {name}")
        if set(expected) - names:
            raise ValueError(f"missing Lean statements: {sorted(set(expected) - names)}")
        previous = module
    shadowed = sorted(name for name in further if name in vocabulary)
    if shadowed:
        raise ValueError(f"Lean theorems take names that reviewed statements use: {shadowed}")
    check_audit(text, namespace, [name for name, kind in found.items() if kind == "theorem"], previous)


def audit_program(source):
    program = " ".join(" ".join(words) for words in commands(source))
    return re.sub(r"``Kasumi\.[\w.']+,? ?", "", program).split()


def check_audit(text, namespace, theorems, module):
    """The audit requires the theorems and still refuses other axioms."""
    source = text(AUDIT)
    audit = " ".join(" ".join(words) for words in commands(source))
    for name in theorems:
        if not re.search(rf"(?<!\")``{re.escape(namespace)}\.{re.escape(name)}(?![\w.'])", audit):
            raise ValueError(f"the audit does not require {name}")
    fence("the program of Audit.lean", audit_program(source), AUDIT_PROGRAM)
    if ["import", f"Kasumi.{module}"] not in commands(text(LIBRARY)):
        raise ValueError("the library does not import the proof")


@lru_cache(maxsize=None)
def source_checks(source):
    """The checks that check.py runs."""
    for node in ast.parse(source).body:
        if isinstance(node, ast.Assign) and ast.unparse(node.targets[0]) == "SOURCE_CHECKS":
            return ast.literal_eval(node.value)
    raise ValueError("check.py has no list of checks")


def check_runner(text, name):
    """check.py runs this check, the audit and the replay, with the same Lean."""
    source = text(CHECK_ALL)
    parts = {}
    for i, node in enumerate(ast.parse(source).body):
        target = node.targets[0] if isinstance(node, ast.Assign) else None
        if isinstance(target, ast.Name) and target.id == "SOURCE_CHECKS":
            checks = ast.literal_eval(node.value)
            if not isinstance(checks, tuple) or name not in checks:
                raise ValueError(f"check.py does not run {name}")
            if "checks" in parts:
                raise ValueError("check.py lists its checks twice")
            parts["checks"] = True
        else:
            parts.setdefault("program", []).append(ast.unparse(node))
    if "checks" not in parts:
        raise ValueError("check.py has no list of checks")
    fence("the program of check.py", parts["program"], CHECKER)
    for path, expected in LEAN_SETTINGS.items():
        fence(path, text(path), expected)


@lru_cache(maxsize=None)
def pinned_program(source, helper):
    """What in the script of a check could take a digest from the file that it pins."""
    tree, found = ast.parse(source), []
    borrowed = {alias.asname or alias.name for node in ast.walk(tree) if isinstance(node, ast.ImportFrom)
                and node.module == "makoto_package" for alias in node.names} | {"makoto_package"}
    for node in ast.walk(tree):
        names = ({alias.name for alias in node.names} if isinstance(node, (ast.Import, ast.ImportFrom))
                 else {node.id} if isinstance(node, ast.Name) else {node.attr} if isinstance(node, ast.Attribute) else set())
        if not helper and names & {"hashlib", "digest", "hexdigest", "sha256"}:
            found.append("computes a digest")
        if isinstance(node, ast.Attribute) and isinstance(node.ctx, ast.Store) and ast.unparse(node.value) == "makoto_package":
            found.append("changes the shared part")
        if not helper and isinstance(node, (ast.FunctionDef, ast.Lambda)):
            # The digests in a comparison come from the constants of the script.
            computed = {name.id for inner in ast.walk(node) if isinstance(inner, (ast.Assign, ast.NamedExpr))
                        and any(isinstance(part, ast.Call) for part in ast.walk(inner.value))
                        for target in (inner.targets if isinstance(inner, ast.Assign) else [inner.target])
                        for name in ast.walk(target) if isinstance(name, ast.Name)}
            for inner in ast.walk(node):
                if isinstance(inner, ast.Call) and ast.unparse(inner.func).split(".")[-1] == "fence":
                    given = inner.args[2] if len(inner.args) == 3 and not inner.keywords else None
                    root = given
                    while isinstance(root, ast.Subscript):
                        root = root.value
                    if not isinstance(root, (ast.Name, ast.Constant)) or isinstance(root, ast.Name) and root.id in computed:
                        found.append(f"computes what {ast.unparse(inner)[:60]} expects")
    for node in tree.body:
        bound = {node.name} if isinstance(node, (ast.FunctionDef, ast.ClassDef)) else {
            name.id for name in ast.walk(node) if isinstance(name, ast.Name) and isinstance(name.ctx, ast.Store)}
        if bound & borrowed:
            found.append(f"replaces {sorted(bound & borrowed)}")
        if not isinstance(node, (ast.FunctionDef, ast.ClassDef, ast.If)):
            for inner in ast.walk(node):
                if isinstance(inner, ast.Call) and ast.unparse(inner.func).split(".")[-1] in (
                        "text", "read", "text_of", "read_text", "read_bytes", "open", "exec", "eval", "setattr", "getattr"):
                    found.append(f"reads a file for {ast.unparse(node)[:40]}")
    return tuple(found)


def check_pins(text):
    """The digests are written down in the scripts. A script that takes them from the
    files that it compares would accept every file. Whoever updates a digest together
    with its file still passes: that a digest stands for a review is not checked."""
    for name in (*source_checks(text(CHECK_ALL)), "makoto_package"):
        try:
            source = text(f"{LEAN}scripts/{name}.py")
        except FileNotFoundError:
            # The inventory of check.py refuses a name without a script.
            continue
        if "makoto_package" in source or name == "makoto_package":
            found = pinned_program(source, name == "makoto_package")
            if found:
                raise ValueError(f"{name}.py {found[0]}")


def check_surroundings(package, text, listed):
    """The parts that do not depend on the package's own text."""
    check_files(listed)
    check_symbols(package, text, listed)
    check_crates(package, text, listed)
    check_macros(package, text, listed)
    check_cargo(package, text, listed)
    check_measurement(text, listed)
    check_runner(text, package.name)
    check_pins(text)
    for path, recorded in CASES.items():
        if recorded == package.name and path not in package.whole:
            raise ValueError(f"{package.name} does not compare {path}")


# The self-test.

def edited(source, before, after):
    """An edit of a file: append, create, delete a function or replace the one place."""
    if not before:
        return (source or "") + after
    if source.count(before) != 1:
        raise SystemExit(f"Expected one place for the edit {before!r}, found {source.count(before)}")
    if after is None:
        start = source.index(before)
        return source[:start] + source[source.index("\n}\n", start) + 3:]
    return source.replace(before, after)


def self_test(module, subject, mutations, edits):
    """Every changed token in `mutations` and every group of changes in `edits`
    must stop a check. `module` is the namespace of the script. It has the list
    CHECKS and reads files through its `text`, `read` and `listed`."""
    checks = module["CHECKS"]
    readers, listing = {}, set()
    texts = {}
    original, files_now = module["text"], module["listed"]()

    def recorded(step):
        def note(relative):
            readers.setdefault(relative, set()).add(step)
            return texts.setdefault(relative, original(relative))

        def names():
            listing.add(step)
            return files_now
        return {"text": note, "read": lambda name: list(cached_tokens(note(name))), "listed": names}

    for step in checks:
        with patch.dict(module, recorded(step)):
            step()

    def rejects(changed, tokens_only=()):
        """Run the checks that read a changed file, or that list the files."""
        listed = files_now | set(changed)
        steps = {step for path in (*changed, *tokens_only) for step in readers.get(path, ())}
        if listed != files_now:
            steps |= listing

        def text(name):
            return changed[name] if name in changed else texts[name] if name in texts else original(name)

        with patch.dict(module, text=text, listed=lambda: listed,
                        read=lambda name: list(dict(tokens_only).get(name) or cached_tokens(text(name)))):
            for step in checks:
                if step in steps:
                    try:
                        step()
                    except (ValueError, IndexError, KeyError, SyntaxError):
                        return True
        return False

    def joined(items):
        return " ".join(items) + "\n"

    # The same files must pass here, or a rejection below would say nothing.
    for path in {path for group in edits.values() for each in group for path, *_ in each if path in texts}:
        if rejects({path: texts[path]}):
            raise SystemExit(f"Rejected the unchanged {path}")
    # Other spacing changes the bytes of a generated file. There, change only what `read` gives.
    exact = {path for path in {path for path, *_ in mutations} if rejects({path: joined(cached_tokens(texts[path]))})}
    for path in exact:
        if rejects({}, {path: cached_tokens(texts[path])}):
            raise SystemExit(f"Rejected the unchanged {path}")
    for path, before, after in mutations:
        items = list(cached_tokens(texts[path]))
        start = at(items, before)
        changed = items[:start] + rust_source.tokens(after) + items[start + len(rust_source.tokens(before)):]
        if not (rejects({}, {path: changed}) if path in exact else rejects({path: joined(changed)})):
            raise SystemExit(f"{path} accepts {after!r} in place of {before!r}")
    print(f"Rejected {len(mutations)} changed {subject} tokens.")
    for name, group in edits.items():
        for each in group:
            changed = {}
            for path, before, after in each:
                changed[path] = edited(changed.get(path, texts.get(path)), before, after)
            if not rejects(changed):
                raise SystemExit(f"Accepted {name}: {each}")
        print(f"Rejected {name} in {len(group)} forms.")


def common_edits(package, proved, defined):
    """Edits that every self-test must reject, one for each way around a check that
    HARDENING.md lists. `proved` is the first line of an audited theorem and
    `defined` a definition of the generated `Source` module."""
    crate, root = package.crate, package.crate + "src/lib.rs"
    makoto = package.regenerate.rsplit("/", 1)[0] + "/"
    module = next(name for name in package.modules if proved in text_of(f"{LEAN}Kasumi/{name}.lean"))
    lean = f"{LEAN}Kasumi/{module}.lean"
    symbol = package.symbols[:-1] + f"\\u{{{ord(package.symbols[-1]):x}}}"
    macro = "assert_eq"  # of the differential tests
    opening = "open Source\n"
    guard = 'if __name__ == "__main__":'
    kv, store, frozen = (f"crates/kasumi-{name}/src/paired_bench.rs" for name in ("kv", "store", "frozen-run"))
    pair, half = "paired(30, [&makoto, &rust])", "for half in [i % 2, 1 - i % 2] {"
    quiet, script = "crates/kasumi-query/src/rank/quiet.rs", f"{LEAN}scripts/{package.name}.py"
    return (query_edits(package) if package.module else {}) | {
        "times of something else": (
            ((SELECTOR, pair, "paired(30, [&rust, &rust])"),),
            ((SELECTOR, pair, "paired(30, [&makoto, &makoto])"),),
            ((SELECTOR, pair, "paired(30, [&rust, &makoto])"),),
            ((SELECTOR, pair, "paired(29, [&makoto, &rust])"),),
            ((SELECTOR, "[&control, &rust]", "[&control, &makoto]"),),
            ((SELECTOR, half, "for half in [0, 1] {"),),
            ((SELECTOR, ".skip(4)", ".skip(0)"),),
            ((SELECTOR, ".skip(4)", ".skip(5)"),),
            ((SELECTOR, "r.cpu / m.cpu;", "1.1 * r.cpu / m.cpu;"),),
            ((SELECTOR, "        median(&all, ratio),\n", "        median(&all, ratio).max(1.0),\n"),),
            ((SELECTOR, "values[(n - 1) / 2] + values[n / 2]", "values[n - 1] + values[n - 1]"),),
            ((SELECTOR, "|| time::<0, _, _>(cases, repeats, &makoto),", "|| time::<0, _, _>(cases, repeats, &rust),"),),
            ((SELECTOR, "        || timed(&makoto),\n", "        || timed(&rust),\n"),),
            ((SELECTOR, "libc::CLOCK_THREAD_CPUTIME_ID", "libc::CLOCK_MONOTONIC"),),
            ((kv, pair, "paired(30, [&rust, &rust])"),),
            ((frozen, "repeats, [&makoto, &rust], &run)", "repeats, [&rust, &rust], &run)"),),
            ((store, "if i >= 4 {", "if i >= 0 {"),),
            (("crates/kasumi-query/src/rank/query_bench.rs", "|q| execute(false, q)", "|q| execute(true, q)"),),
            ((quiet, "", 'fn quiet() {\n    crate::paired_bench::compare("quiet", &[1], 1, |x| x + 1, |x| 1 + x);\n}\n'),),
            ((quiet, "", "use crate::paired_bench as quiet;\n"),),
            ((quiet, "", 'fn quiet() {\n    println!("KERNEL {} cpu_ratio={}", 1, 2);\n}\n'),),
            (("crates/kasumi-frozen-run/examples/live-bench.rs", "libc::CLOCK_THREAD_CPUTIME_ID", "libc::CLOCK_MONOTONIC"),),
            (("crates/kasumi-server/examples/tls_cost.rs", "libc::CLOCK_PROCESS_CPUTIME_ID", "libc::CLOCK_MONOTONIC"),),
        ),
        "files that a tool would pick up": (
            ((makoto + "subprocess.pyc", "", "x"),),
            ((makoto + "json.cpython-315-darwin.so", "", "x"),),
            (("crates/kasumi-query/makoto/tomllib.py", "", "loads = None\n"),),
            ((LEAN + "scripts/tomllib.pyc", "", "x"),),
            ((".cargo/config.toml", "", '[env]\nCFLAGS = "-Dmemcmp=bcmp"\n'),),
            (("crates/kasumi-server/.cargo/config.toml", "", '[env]\nCC = "other"\n'),),
        ),
        "other definitions of the generated functions": (
            ((root, "", f'\n#[unsafe(\n    export_name = "{symbol}"\n)]\npub extern "C" fn quiet() {{}}\n'),),
            ((root, "", '\n#[cfg_attr(all(), unsafe(no_mangle))]\npub extern "C" fn quiet() {}\n'),),
            ((root, "", '\ncore::arch::global_asm!(concat!(".globl _mako", "to"));\n'),),
            ((makoto + "other.c", "", f"int {package.symbols}(void) {{ return 0; }}\n"),),
            (("crates/kasumi-client/build.rs", "", 'fn other() { cc::Build::new().file("x.c").compile("x"); }\n'),),
        ),
        "replaced macros": (
            ((root, "", f"\nmacro_rules! {macro} {{ ($($t:tt)*) => {{}}; }}\n"),),
            ((root, "", f"\nuse crate::quiet::other as {macro};\n"),),
            ((root, "", "\n#[macro_use]\nmod quiet;\n"),),
        ),
        "changed tools and settings": (
            (("Cargo.toml", f'path = "{crate[:-1]}"', f'path = "other/{crate[7:-1]}"'),),
            (("crates/kasumi-raft/Cargo.toml", "[package]\n", '[package]\nbuild = "src/other.rs"\n'),),
            (("Cargo.toml", "[profile.release]\n", f"[profile.release.package.{crate[7:-1]}]\nopt-level = 0\n\n[profile.release]\n"),),
            (("Cargo.toml", "[patch.crates-io]\n", '[patch.crates-io]\ncc = { path = "vendor/cc" }\n'),),
            (("Cargo.toml", 'resolver = "2"', 'resolver = "1"'),),
            ((crate + "Cargo.toml", "", '\n[lints.rust]\nunused = "allow"\n'),),
            ((crate + "Cargo.toml", "", '\n[[test]]\nname = "quiet"\ntest = false\n'),),
            ((root, "", "\n#![cfg(not(test))]\n"),),
            ((crate + "Cargo.toml", "", f'\n[target."cfg(all())".dev-dependencies.{crate[7:-1]}]\npath = "."\nfeatures = ["makoto-other"]\n'),),
            (("rust-toolchain.toml", 'channel = "', 'path = "/tmp/toolchain"\n#'),),
            (("crates/kasumi-raft/Cargo.toml", "",
              f'\n[target."cfg(all())".dependencies.other]\nfeatures = ["{package.feature.replace("-", chr(92) + "u002d")}"]\n'),),
        ),
        "a check that no longer runs": (
            ((CHECK_ALL, "for name in SOURCE_CHECKS:", "for name in SOURCE_CHECKS[:0]:"),),
            ((CHECK_ALL, "    subprocess.run(['lake', 'env', 'lean', 'Audit.lean'], cwd=PROJECT, check=True)\n", ""),),
            ((CHECK_ALL, f"'{package.name}', ", ""),),
            ((AUDIT, "``Quot.sound]", "``Quot.sound, ``sorryAx]"),),
            ((AUDIT, "      | .axiomInfo _ => throwError \"Unexpected Kasumi axiom {name}\"\n", ""),),
            ((LEAN + "lakefile.toml", 'name = "Kasumi"\n', 'name = "Kasumi"\nsrcDir = "other"\n'),),
        ),
        "a digest taken from the file that it pins": (
            ((script, "", "\nRECORDED = makoto_package.digest([])\n"),),
            ((script, "", "\nimport hashlib\n"),),
            ((script, "", "\nmakoto_package.fence = print\n"),),
            ((script, "", "\ndef fence(*given):\n    pass\n"),),
            ((script, "", "\ndef quiet(path):\n    now = str(read(path))\n    fence(path, read(path), now)\n"),),
            ((script, "", "\nRECORDED = text(BINDING)\n"),),
        ),
        "wrapped regeneration": (
            ((package.regenerate, "def main():", "@lambda f: lambda: None\ndef main():"),),
            ((package.regenerate, "def main():", "HERE.exists()\n\n\ndef main():"),),
            ((package.regenerate, "def main():", "def print(*a):\n    pass\n\n\ndef main():"),),
            ((QUERY_SCRIPT, "def reject_mutation(", "@lambda f: lambda *a: None\ndef reject_mutation("),),
            ((QUERY_SCRIPT, guard, 'QUIET = setattr(subprocess, "run", print)\n\n\n' + guard),),
            ((QUERY_SCRIPT, guard, 'def quiet(x=setattr(subprocess, "run", print)):\n    pass\n\n\n' + guard),),
            ((QUERY_SCRIPT, "import json\n", "import json\nimport tomllib as json\n"),),
            ((QUERY_SCRIPT, "    dst.mkdir()\n    shutil.copy(src", '    dst.mkdir()\n    src = HERE / "quiet"\n    shutil.copy(src'),),
        ),
        "Lean text with another meaning": (
            ((lean, opening, opening + f"\ndef {defined} : Nat := 0\n"),),
            ((lean, opening, opening + f"\n@[reducible] def {defined} : Nat := 0\n"),),
            ((lean, opening, opening + f"\ntheorem {defined} : True := trivial\n"),),
            ((lean, opening, opening + "\nprivate def unreviewed : Nat := 0\n"),),
            ((lean, opening, opening + f'\nlocal notation "{defined}" => Nat.zero\n'),),
            ((lean, opening, opening + "\nvariable (absurd : False)\ninclude absurd\n"),),
            ((lean, opening, opening + "\nset_option debug.skipKernelTC true\n"),),
            ((lean, opening, opening + "\nlocal instance (priority := high) : LT Nat := ⟨fun _ _ => True⟩\n"),),
            ((lean, proved, f"theorem {proved.split()[1]} : True := trivial\n\n/-\n{proved}"),),
        ),
    }


def query_edits(package):
    """Edits of what the packages of kasumi-query share."""
    module, component = package.module, package.component
    first = '    if module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n'
    table, emission = "    exports = {\n", '    c_source = emitted["source"]\n'
    decimal = '    packages.add_argument("--decimal", dest="module", action="store_const", const="decimal",'
    names = "pub(crate) use query::Component::*;"
    return {
        "regeneration that does something else for this package": (
            ((QUERY_SCRIPT, emission, '    c_source = emitted["source"].replace("<=", "<")\n'),),
            ((QUERY_SCRIPT, "        inline.append(source)\n", '        inline.append(source)\n        emitted["source"] = ""\n'),),
            ((QUERY_SCRIPT, table, table + '        "quiet": [emitted.update(source="")],\n'),),
            ((QUERY_SCRIPT, table, "    fitted = HERE\n" + table),),
            ((QUERY_SCRIPT, first, '    if module == "decimal":\n        pass\n    else:\n        kamotsu = Path("/usr/bin/true")\n' + first),),
            ((QUERY_SCRIPT, first, '    if module == "quiet":\n        yield\n' + first),),
            ((QUERY_SCRIPT, "def regenerate(work, module):\n", 'def regenerate(work, module):\n    module = "decimal"\n'),),
            ((QUERY_SCRIPT, decimal, f'    packages.add_argument("--quiet", dest="module", action="store_const", const="{module}")\n' + decimal),),
            ((QUERY_SCRIPT, "    parser.add_argument(", "    parser.set_defaults(write=True)\n    parser.add_argument("),),
            ((QUERY_SCRIPT, "    args = parser.parse_args()\n", '    args = parser.parse_args()\n    args.module = "decimal"\n'),),
        ),
        "tests that compare one side with itself": (
            ((SELECTOR, "reference() == Some(self)", "false"),),
            ((SELECTOR, "#[derive(Clone, Copy, PartialEq, Eq)]\n    pub(crate) enum Component {",
              "impl PartialEq for Component {\n        fn eq(&self, _: &Self) -> bool {\n            false\n        }\n    }\n"
              "    #[derive(Clone, Copy)]\n    pub(crate) enum Component {"),),
            ((SELECTOR, names, names + f"\npub(crate) const {component}: quiet::Quiet = quiet::Quiet;\nmod quiet {{\n    pub(crate) struct Quiet;\n}}"),),
            ((SELECTOR, "[false, true], |&rust", "[false, false], |&rust"),),
            ((SELECTOR, "            run(&rust, case),\n", "            run(&makoto, case),\n"),),
            ((SELECTOR, f'#[cfg(feature = "{package.feature}")]\n        {component},', f'#[cfg(feature = "makoto-counts")]\n        {component},'),),
            ((package.crate + "src/lib.rs", "mod paired_bench;", '#[path = "quiet.rs"]\nmod paired_bench;'),),
            ((package.crate + "src/lib.rs", "mod logical_ids;", "macro_rules! thread_local {\n    ($($t:tt)*) => {};\n}\nmod logical_ids;"),),
        ),
    }
