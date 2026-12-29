#!/usr/bin/env python3
"""Summarize the paired Rust and Makoto timings from successful test runs."""
import argparse
import importlib.util
import json
from pathlib import Path
import re
from statistics import geometric_mean, mean, median


def select(cases, names, label):
    missing = names.difference(cases)
    if missing:
        raise ValueError(f"Missing {label} cases: {sorted(missing)}")
    return {name: row for name, row in cases.items() if name in names}


def primary(cases):
    ids = "full equal reverse long long_equal utf8"
    names = {f"primary_{abi}{op}_{s}" for op, labels in (
        ("append", f"append grow {ids}"),
        ("insert", f"next first {ids}"),
        ("grow", "first small double clamp none half wide max"),
    ) for abi in ("", "c_") for s in [*labels.split(), "mixed"]}
    names.update(f"primary_{op}_{s}" for op, labels in (
        ("finish", "declined partial empty complete"),
        ("universe", "resident directory restricted both"),
        ("resident", "other copied empty one many max"),
    ) for s in [*labels.split(), "mixed"])
    # A failure in the callback skips the completion check. Selection runs
    # once per request, so only short walks and the queries time it alone.
    long = ("clamp double edge exact_cancel large partial_full partial_many "
            "prefix small utf8 wide wide_cancel")
    failed = ("end equal fault full_equal full_reverse large_over middle near "
              "over partial_equal short start")
    for scope, groups in (
        ("direct_walk", (
            ("list grow finish", f"{long} exact one partial"),
            ("list grow", failed),
            ("list", "none"),
            ("finish", "empty fallback_short"),
            ("finish universe resident", "fallback"),
        )),
        ("logical_walk", (
            ("list grow finish", f"{long} exact one partial fallback fallback_short"),
            ("list grow", failed),
            ("list", "none"),
            ("finish", "empty"),
        )),
        ("collect_walk", (
            ("set finish", f"{long} fallback_short"),
            ("set", f"{failed} none"),
            ("set finish universe", "partial"),
            ("set finish universe resident", "exact fallback one"),
            ("finish universe resident", "empty"),
            ("", "fault_empty"),
        )),
        ("query", (
            ("set finish universe resident", "absent all declined equal page"),
            ("list grow finish", "ids ids_logical ids_rows"),
            ("finish universe resident", "ids_declined"),
        )),
    ):
        for ops, labels in groups:
            for shape in labels.split():
                names.add(f"primary_{scope}_{shape}")
                names.update(f"primary_{op}_{scope}_{shape}" for op in ops.split())
    return select(cases, names, "primary directory")


def leaf(cases, *, walks_only=False):
    names = set()
    for op, labels in (
        ("limit", "zero first last full above wide end max"),
        ("mode", "exists equal range list"),
        ("order", "ascending equal reverse prefix shorter utf8 late long_equal"),
        ("partial", "fallback rejected empty complete"),
    ):
        names.update(f"leaf_{abi}{op}_{s}" for abi in ("", "c_") for s in [*labels.split(), "mixed"])
    # Only time the strict comparison when the posting has a previous ID.
    # Errors in the callback skip the final availability check.
    for scope, groups in (
        ("walk", (
            ("mode limit order partial", "equal contains exists restricted prefix"),
            ("mode limit partial", "first range in range_restricted partial"),
            ("mode partial", "empty fallback filtered filtered_partial"),
            ("mode limit order", "reverse duplicate"),
            ("mode limit", "repeat full"),
        )),
        ("query", (
            ("mode limit order partial", "equal contains restrict subset filtered"),
            ("mode limit partial", "single range list"),
            ("mode partial", "absent fallback"),
        )),
    ):
        for ops, labels in groups:
            for shape in labels.split():
                names.add(f"leaf_{scope}_{shape}")
                names.update(f"leaf_{op}_{scope}_{shape}" for op in ops.split())
    if walks_only:
        names = {name for name in names if "_walk_" in name}
    return select(cases, names, "stored leaf")


def stored(cases):
    names = set()
    sizes = ("empty", "one", "many", "max")
    caps = ("zero", "first", "last", "full", "above", "wide", "end", "max")
    for op, shapes in (("stop", sizes), ("adopt", sizes), ("limit", caps)):
        names.update(f"stored_{abi}{op}_{shape}" for abi in ("", "c_") for shape in (*shapes, "mixed"))
    # Charge only a new ID after adopting the first posting. Repeat a
    # workload for a single decision only when its reachability check ran.
    for scope, groups in (
        ("walk", (
            ("stop", "early late hits restricted and_fallback"),
            ("adopt", "empty first duplicate subset"),
            ("adopt limit", "disjoint overlap reverse or_fallback"),
            ("stop adopt limit", "nested mixed"),
        )),
        ("query", (
            ("stop", "survive halt restrict"),
            ("adopt", "leading shared fallback"),
            ("adopt limit", "grow overlap all"),
            ("stop adopt limit", "subset nested first"),
        )),
    ):
        for ops, shapes in groups:
            for shape in shapes.split():
                names.add(f"stored_{scope}_{shape}")
                names.update(f"stored_{op}_{scope}_{shape}" for op in ops.split())
    return select(cases, names, "stored candidates")


def flag_control(cases):
    comparisons = ("known", "unknown", "less", "more", "first", "later", "equal", "both", "mixed")
    routes = ("present", "stored", "missing", "absent", "mixed")
    names = {f"{entry}_{op}_{case}" for entry in ("byte", "flags")
             for op, shapes in (("compare", comparisons), ("route", routes)) for case in shapes}
    return select(cases, names, "Boolean flag interfaces")


def conjunct(cases):
    names = set()
    for op, shapes in (
        ("pass", ("exact", "defer", "skip", "range")),
        ("budget", ("zero", "empty", "lower", "equal", "higher", "limit", "wide", "last")),
        ("compare", ("known", "unknown", "less", "more", "first", "later", "equal", "both")),
    ):
        names.update(f"conjunct_{abi}{op}_{shape}" for abi in ("", "c_") for shape in (*shapes, "mixed"))
    # No comparisons for a single child. Only known estimates update the budget.
    for scope, multi, unknowns in (
        ("walk", ("sorted", "reverse", "ties", "maximum", "deferred", "nested", "tighten", "retain",
                  "zero", "interleaved", "wide"), ("unknowns",)),
        ("query", ("ordered", "reverse", "unknown", "short", "broad", "range_tie", "list_tie",
                   "ranges", "mixed", "many"), ("unknowns", "swapped")),
    ):
        for op in ("", "pass_", "compare_"):
            names.update(f"conjunct_{op}{scope}_{shape}" for shape in multi + unknowns)
        names.update(f"conjunct_budget_{scope}_{shape}" for shape in multi)
    for op in ("", "pass_"):
        names.update(f"conjunct_{op}walk_single_{shape}" for shape in ("unknown", "range"))
    names.add("conjunct_budget_walk_single_range")
    return select(cases, names, "conjunct ordering")


def card_compiler(cases):
    names = set()
    for op, shapes in (
        ("route", ("present", "stored", "missing", "absent")),
        ("cap", ("zero", "empty", "below", "equal", "above", "high", "wide", "last")),
    ):
        names.update(f"{version}_{op}_{shape}" for version in ("previous", "current")
                     for shape in (*shapes, "mixed"))
    return select(cases, names, "cardinality compiler")


def card(cases):
    names = set()
    bounds = ("zero", "empty", "below", "equal", "above", "high", "wide", "last")
    additions = ("zero", "first", "empty", "small", "wide", "last", "overflow", "both")
    sources = ("present", "stored", "missing", "absent")
    for op, shapes in (
        ("min", bounds), ("sum", additions), ("cap", bounds), ("list", additions),
        ("route", sources), ("missing", bounds), ("absent", bounds),
    ):
        names.update(f"card_{abi}{op}_{shape}" for abi in ("", "c_") for shape in (*shapes, "mixed"))
    # An unknown OR child bypasses the cap. A query can try both existence paths.
    for scope, groups in (
        ("walk", (
            ("min", "replace retain tie zero skip"),
            ("sum", "unknown"),
            ("cap", "empty_or"),
            ("sum cap", "under exact over"),
            ("list", "duplicates nulls miss"),
            ("route", "present present_subset"),
            ("route missing", "missing missing_cap complete"),
            ("route absent", "absent saturate"),
            ("min sum cap list route missing", "nested"),
            ("min sum cap list route absent", "stored_nested"),
        )),
        ("query", (
            ("min sum cap", "nested skip"),
            ("sum cap", "overlap capped"),
            ("sum", "unknown"),
            ("list", "duplicate miss wide"),
            ("route", "present"),
            ("route missing absent", "missing"),
            ("min sum cap list route missing absent", "mixed"),
        )),
    ):
        for ops, shapes in groups:
            for shape in shapes.split():
                names.add(f"card_{scope}_{shape}")
                names.update(f"card_{op}_{scope}_{shape}" for op in ops.split())
    return select(cases, names, "cardinality estimate")


def estimate(cases):
    names = set()
    for op, shapes in (
        ("limit", ("zero", "one", "below", "equal", "above", "wide", "high", "last")),
        ("add", ("zero", "first", "below", "equal", "above", "last", "overflow", "wide")),
        ("stop", ("zero", "below", "equal", "above", "ordinal", "both", "high", "last")),
        ("broad", ("zero", "first", "below", "equal", "above", "high", "wide", "last")),
    ):
        names.update(f"estimate_{abi}{op}_{shape}" for abi in ("", "c_") for shape in (*shapes, "mixed"))
    # An empty iterator only sees the cap. Only early exits compute the broad estimate.
    for scope, empty, exact, excess in (
        ("walk", "miss", ("one", "exact", "uneven", "cap"),
         ("zero", "first", "over", "floor", "cap_over")),
        ("query", "absent", ("short", "tie", "multi", "cap_below", "cap_equal"),
         ("cross", "single", "late", "deferred", "cap_above")),
    ):
        for op in ("", "limit_"):
            names.update(f"estimate_{op}{scope}_{shape}" for shape in (empty, *exact, *excess))
        for op in ("add", "stop"):
            names.update(f"estimate_{op}_{scope}_{shape}" for shape in exact + excess)
        names.update(f"estimate_broad_{scope}_{shape}" for shape in excess)
    return select(cases, names, "range estimate")


def narrow_compiler(cases):
    shapes = ("zero", "empty", "below", "equal", "above", "round", "wide", "overflow",
              "mixed", "varied", "ties", "survivors")
    return select(cases, {f"{mode}_{shape}" for mode in ("previous", "current") for shape in shapes},
                  "strict ceiling comparison")


def narrow(cases):
    names = set()
    for op, shapes in (
        ("cutoff", ("zero", "empty", "below", "equal", "above", "round", "wide", "overflow", "mixed")),
        ("estimate", ("zero", "first", "below", "equal", "above", "high", "wide", "last", "mixed")),
    ):
        names.update(f"narrow_{abi}{op}_{shape}" for abi in ("", "c_") for shape in shapes)
    # At or above one eighth the planner never asks for the posting estimate.
    for scope, rejected, admitted in (
        ("walk", ("tie", "above"), ("below", "round", "smaller", "equal", "larger",
                                    "miss", "empty", "archived", "mixed", "live")),
        ("query", ("eighth", "above"), ("below", "smaller", "equal", "larger", "all", "miss")),
    ):
        names.update(f"narrow_{prefix}{scope}_{shape}"
                     for prefix in ("", "cutoff_") for shape in rejected + admitted)
        names.update(f"narrow_estimate_{scope}_{shape}" for shape in admitted)
    return select(cases, names, "narrow range")


def boolean(cases):
    names = set()
    for op in ("swap", "nonempty", "limit", "minus", "half", "stop"):
        if op in ("nonempty", "stop"):
            shapes = ("zero", "one", "two", "many", "high", "wide", "mixed")
        else:
            shapes = ("zero", "first", "below", "equal", "above", "wide", "mixed")
        names.update(f"boolean_{abi}{op}_{shape}" for abi in ("", "c_") for shape in shapes)
    for scope, union, negate, conjunction in (
        ("walk", {"empty", "first", "grow", "equal", "keep", "overlap", "shared", "distinct"},
         {"none", "below", "tie", "above", "full"}, {"hits", "early", "late"}),
        ("query", {"grow", "keep", "tie", "overlap", "shared", "empty", "nested", "mixed"},
         {"small", "half", "large", "nested", "subset", "mixed"}, {"survive", "halt", "subset", "mixed"}),
    ):
        # Some queries reach multiple Boolean branches. Charge once per
        # workload even when the same limit check runs at multiple levels.
        for prefix, shapes in (("swap_", union), ("nonempty_", union),
                               ("limit_", union | negate), ("minus_", negate),
                               ("half_", negate), ("stop_", conjunction),
                               ("", union | negate | conjunction)):
            names.update(f"boolean_{prefix}{scope}_{shape}" for shape in shapes)
    return select(cases, names, "Boolean candidates")


def candidate(cases):
    names = set()
    for op in ("estimate", "replace", "shorter", "limit"):
        extra = ("overflow",) if op == "estimate" else ("first",)
        shapes = ("zero", "below", "equal", "above", "wide", "mixed") + extra
        names.update(f"candidate_{abi}{op}_{shape}" for abi in ("", "c_") for shape in shapes)
    for scope, whole, subset, other in (
        ("walk", ("first", "grow", "equal", "keep", "overlap"),
         ("posting", "tie", "universe", "fallback", "probe"), ("single", "miss", "absent")),
        ("query", ("grow", "equal", "keep", "all", "posting", "tie", "overlap"),
         ("posting", "tie", "overlap"), ("single",)),
    ):
        # The subset queries start by collecting the first posting in the whole universe.
        for shape in set(whole + subset + other):
            names.update((f"candidate_{scope}_{shape}", f"candidate_limit_{scope}_{shape}"))
        names.update(f"candidate_{op}_{scope}_{shape}" for op in ("estimate", "replace")
                     for shape in whole)
        names.update(f"candidate_shorter_{scope}_{shape}" for shape in subset)
    return select(cases, names, "field candidates")


def row_count(cases, *, queries_only=False):
    visits = ("zero", "first", "last", "full", "past", "wide")
    added = ("first", "single", "dense", "mixed_width", "high", "wide")
    names = {f"row_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("batch", visits), ("sum", added),
                 ("limit", ("zero", "first", "below", "equal", "above", "wide")),
                 ("route", ("bounded", "forward", "reverse", "both")),
                 ("edge", visits), ("present", ("missing", "null", "value")),
                 ("outside", added), ("net", ("zero", "all", "nulls", "tail", "high", "wide")),
             ) for shape in shapes + ("mixed",)}
    for scope, bounded, whole in (
        ("walk", ("batch31", "batch32", "batch33"), "all"),
        ("query", ("b31", "b32", "b33"), "whole"),
    ):
        tails = ("forward", "forward_resume", "reverse", "reverse_resume")
        for op in ("", "batch_", "sum_", "limit_", "route_"):
            names.update(f"row_{op}{scope}_{label}" for label in bounded + (whole,) + tails)
        for op in ("edge", "present"):
            names.update(f"row_{op}_{scope}_{label}" for label in (whole,) + tails)
        names.update(f"row_outside_{scope}_{label}" for label in tails)
        names.update(f"row_net_{scope}_{label}" for label in (whole, "forward", "reverse"))
    if queries_only:
        names = {k for k in names if "_query_" in k}
    return select(cases, names, "batched row count and excluded tail")


def fresh(cases):
    names = {f"fresh_{mode}_{width}_{shape}" for mode in ("old", "new")
             for width in (8, 16, 32)
             for shape in ("first", "near", "last", "past", "one", "wide", "mixed", "overflow")}
    names.update(f"fresh_{mode}_{width}_mixed" for mode in ("old", "new")
                 for width in (2, 4, 64))
    return select(cases, names, "fresh slot validation")


def scalar_range(cases):
    bounds = ("zero", "first", "below", "equal", "above", "wide", "mixed")
    names = {f"range_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("visit", bounds), ("limit", bounds),
                 ("rows", ("first", "single", "dense", "mixed_width", "high", "wide", "mixed")),
                 ("values", ("first", "second", "small", "page", "high", "wide", "mixed")),
             ) for shape in shapes}
    for scope, labels, visits in (
        ("walk", ("one", "exact", "mixed", "long", "visit_over", "row_over"),
         ("capped", "capped_over", "zero")),
        ("query", ("one", "unique", "dense", "mixed", "head", "tail"), ("candidates",)),
    ):
        # A zero visit cap rejects before either counter or the row check.
        for op in ("", "visit_", "rows_", "values_", "limit_"):
            for label in labels + (visits if op in ("", "visit_") else ()):
                names.add(f"range_{op}{scope}_{label}")
    return select(cases, names, "scalar range accounting")


def probe(cases):
    names = {f"probe_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("nonempty", ("empty", "one", "pair", "eight", "sixteen", "wide", "mixed")),
                 ("size", ("shorter", "tie", "larger", "merge", "boundary", "wide", "mixed")),
             ) for shape in shapes}
    # The resident planner puts an absent or shorter posting first.
    # A missing second key or an empty range bypasses the size comparison.
    for scope, labels in (
        ("walk", ("empty", "absent", "shorter", "tie", "larger", "merge", "boundary",
                  "hit", "miss", "contains", "missing")),
        ("query", ("empty", "tie", "merge", "probe", "all", "miss", "contains", "missing")),
    ):
        for label in labels:
            names.add(f"probe_nonempty_{scope}_{label}")
            if label not in ("empty", "absent"):
                names.add(f"probe_size_{scope}_{label}")
            names.add(f"probe_{scope}_{label}")
    return select(cases, names, "range cardinality and second posting size")


def refill(cases, *, checked=True):
    names = {f"refill_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("full", ("first", "near", "last", "past", "one", "wide", "mixed", "cycle")),
                 ("resume", ("before", "at", "after", "mixed")),
             ) for shape in shapes}
    # The first page is prepared before iteration. Only a full refill
    # needs to compare its final key with the upper bound.
    for scope, route, widths in (
        ("walk", "", (128, 129, 255, 256, 257, 383, 384, 385)),
        ("query", "sparse_", (129, 255, 256, 257, 384, 385)),
        ("query", "grouped_", (129, 257)),
    ):
        for width in widths:
            case = f"{scope}_{route}{width}"
            names.add(f"refill_{case}")
            if width > 128:
                names.add(f"refill_full_{case}")
            if width >= 256:
                names.add(f"refill_resume_{case}")
    if checked:
        names.update(f"refill_slot_{s}" for s in
                     ("first", "near", "last", "past", "one", "wide", "mixed"))
    return select(cases, names, "posting page capacity and resume decisions")


def coverage(cases):
    names = {f"coverage_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("equal", ("empty", "two", "short", "exact", "long", "wide", "mixed")),
                 ("cutoff", ("even", "odd", "excess", "limit", "refill", "wide", "mixed")),
                 ("final", ("empty", "full", "short", "exact", "long", "wide", "mixed")),
             ) for shape in shapes}
    # The first excess posting ends the range before final coverage.
    for scope, equal, completed, stopped in (
        ("walk", ("eq_exact", "eq_short", "eq_long"),
         ("even", "odd", "short", "long", "full", "refill", "late_short", "late_long"),
         ("thin", "early", "limit")),
        ("query", ("two", "odd", "large"),
         ("single", "full", "uneven", "refill"), ("late", "thin")),
    ):
        names.update(f"coverage_equal_{scope}_{s}" for s in equal)
        names.update(f"coverage_cutoff_{scope}_{s}" for s in completed + stopped)
        names.update(f"coverage_final_{scope}_{s}" for s in completed)
        names.update(f"coverage_{scope}_{s}" for s in equal + completed + stopped)
    return select(cases, names, "equality posting length, range cutoff and coverage")


def posting(cases):
    names = {f"posting_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("bounds", ("one", "two", "half", "odd", "over", "wide", "mixed")),
                 ("repeated", ("empty", "zero", "below", "equal", "above", "wide", "mixed")),
                 ("scalar", ("string", "number", "boolean", "decimal", "string_array",
                             "number_array", "mixed")),
             ) for shape in shapes}
    # Sparse ranges can stop before the grouped path. An out-of-bounds
    # count skips the dictionary, and a unique dictionary skips the kind.
    for scope, scalar, outside, sparse_only in (
        ("walk", ("two", "half", "odd", "range", "thin", "refill", "string_array", "number_array"),
         ("one", "over", "range_over"), ("sparse_unique", "sparse_repeated")),
        ("query", ("two", "equal", "range", "thin", "string_array", "number_array"),
         ("one",), ("sparse",)),
    ):
        fields = scalar + ("unique",)
        names.update(f"posting_scalar_{scope}_{s}" for s in scalar)
        names.update(f"posting_repeated_{scope}_{s}" for s in fields + sparse_only)
        names.update(f"posting_bounds_{scope}_{s}" for s in fields + outside)
        names.update(f"posting_{scope}_{s}" for s in fields + outside + sparse_only)
    return select(cases, names, "posting match bounds and field eligibility")


def sparse(cases):
    names = {f"sparse_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("cutoff", ("zero", "below", "exact", "above", "wide", "mixed")),
                 ("single", ("one", "two", "below", "equal", "wide", "mixed")),
                 ("below", ("zero", "less", "equal", "above", "wide", "mixed")),
                 ("multiple", ("empty", "thin", "even", "odd", "wide", "mixed")),
             ) for shape in shapes}
    # Only time the final density test if every prefix cleared the cutoff.
    for scope, singles, complete, stopped in (
        ("walk", ("one", "pair", "single_edge", "single_round"),
         ("thin", "even", "odd", "round", "refill"), ("edge", "early", "late")),
        ("query", ("one", "two", "rounded", "exact"),
         ("pair", "thin", "paged", "below"), ("edge", "above", "early")),
    ):
        names.update(f"sparse_{prefix}{scope}_{s}" for prefix in ("", "cutoff_")
                     for s in singles + complete + stopped)
        names.update(f"sparse_single_{scope}_{s}" for s in singles)
        names.update(f"sparse_below_{scope}_{s}" for s in complete + stopped)
        names.update(f"sparse_multiple_{scope}_{s}" for s in complete)
    return select(cases, names, "sparse range cutoff and posting eligibility")


def runpage(cases):
    names = {f"runpage_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("prepaid", ("empty", "zero", "short", "exact", "wide", "mixed")),
                 ("sort", ("empty", "below", "equal", "above", "wide", "mixed")),
             ) for shape in shapes}
    names.update(f"runpage_quote_{s}" for s in
                 ("empty", "short", "exact", "rounded", "last", "power", "multiply", "mixed"))
    for prefix in ("prepaid_", "sort_", ""):
        names.update(f"runpage_{prefix}build_{s}" for s in
                     ("empty", "single", "below", "equal", "above", "refill"))
        if prefix != "sort_":
            names.update(f"runpage_{prefix}build_{s}" for s in ("zero", "short"))
        names.update(f"runpage_{prefix}query_{s}" for s in
                     ("nine", "mixed", "below", "edge", "above", "paged"))
    return select(cases, names, "ordered page workspace and sort cutoff")


def ordinal(cases):
    names = {f"ordinal_{abi}{op}_{shape}" for abi in ("", "c_")
             for op, shapes in (
                 ("nonempty", ("zero", "one", "max", "mixed")),
                 ("advance", ("first", "last", "full", "mixed")),
                 ("partition", ("empty", "below", "equal", "above", "mixed")),
             ) for shape in shapes}
    names.update(f"ordinal_slot_{s}" for s in ("first", "middle", "last", "mixed"))
    names.update(f"ordinal_collect_{s}" for s in
                 ("absent", "empty", "sparse", "sampled", "alternating", "ties", "full", "mixed"))
    for scope, shapes in (
        ("winners", ("empty", "sparse", "sampled", "ties", "reverse", "below", "equal", "above")),
        ("query", ("empty", "below", "equal", "above", "forward", "reverse")),
    ):
        names.update(f"ordinal_{prefix}{scope}_{shape}"
                     for prefix in ("only_", "partition_", "") for shape in shapes)
    return select(cases, names, "nonempty ordinals and rank cutoff")


def totals(cases):
    names = {f"totals_increment_{s}" for s in ("zero", "ordinary", "limit", "mixed")}
    names.update(f"totals_checked_{s}" for s in ("zero", "ordinary", "wide", "limit", "overflow", "mixed"))
    names.update(f"totals_alias_{s}" for s in ("single", "four", "eight", "zero", "limit", "first", "middle", "last"))
    names.update(f"totals_record_{order}_{s}" for order in ("plain", "ranked")
                 for s in ("string", "missing", "null", "unknown", "mixed"))
    for scope, mixed in (
        ("walk", ("plain", "aliases", "sparse", "high", "low")),
        ("query", ("plain", "aliases", "top", "bottom")),
    ):
        names.update(f"totals_{prefix}{scope}_{s}" for prefix in ("bin_", "mixed_") for s in mixed)
        names.update(f"totals_{prefix}{scope}_{s}" for prefix in ("run_", "")
                     for s in (*mixed, "clustered", "short"))
    return select(cases, names, "string bins and checked count updates")


def sample(cases):
    names = {f"sample_{abi}{op}_{shape}" for abi in ("", "c_")
             for op in ("start", "record", "full")
             for shape in ("seven", "eight", "nine", "mixed")}
    for scope, shapes in (
        ("walk", ("seven", "eight", "nine", "early", "eighth", "postings", "split", "fallback")),
        ("query", ("seven", "eight", "nine", "first", "eighth", "fallback")),
    ):
        names.update(f"sample_{prefix}{scope}_{shape}"
                     for prefix in ("only_", "") for shape in shapes)
    return select(cases, names, "eight-seed sampling")


def schedule(cases):
    names = {f"schedule_{abi}{op}_{shape}" for abi in ("", "c_")
             for op in ("probe", "advance", "seed")
             for shape in ("miss", "hit", "limit", "mixed")}
    for scope, shapes in (
        ("walk", ("single", "miss", "skipped", "reset", "postings", "long", "eighth", "fallback")),
        ("query", ("gap", "eighth", "reset", "boundary", "long", "fallback")),
    ):
        names.update(f"schedule_{prefix}{scope}_{shape}"
                     for prefix in ("only_", "seed_", "") for shape in shapes)
    return select(cases, names, "probe scheduling and seed accounting")


def medium(cases):
    names = {f"medium_{case}_{n}" for case in ("equal", "middle", "last")
             for n in (31, 32, 33, 34, 39, 40, 41, 47, 48, 49, 63, 64)}
    return select(cases, names, "three-word prefix scans")


def matched(cases):
    names = {f"matched_{path}_increment_{name}" for path in ("shared", "tail", "c")
             for name in ("zero", "ordinary", "limit", "mixed")}
    for path, scans, queries in (
        ("shared", ("full", "long", "one", "partial", "copied", "lookahead32", "gap33", "denied"),
         ("threshold", "first", "partial", "independent", "last", "full")),
        ("tail", ("empty", "miss", "single", "partial", "full", "copied", "mixed", "long"),
         ("miss", "pair", "partial", "last", "full", "mixed")),
    ):
        names.update(f"matched_{path}_scan_{name}" for name in scans)
        names.update(f"matched_{path}_{scope}_{name}"
                     for scope in ("query", "only_query") for name in queries)
    return select(cases, names, "matched ID counts")


def equal(cases):
    lengths = (0, 1, 3, 4, 7, 8, 12, 15, 16, 17, 31, 32, 33, 64, 128, 256)
    names = {f"equal_len{n}" for n in lengths}
    names.update(f"equal_{name}" for name in ("left", "right", "mixed", "partial"))
    return select(cases, names, "matching byte ranges")


def short(cases):
    names = {f"short_{stage}_{name}" for stage in ("exact", "c_exact", "compare")
             for name in ("eight", "overlap", "sixteen", "short", "long", "mixed")}
    names.update(f"short_{stage}_{name}"
                 for stage in ("lookup", "plan", "only_plan", "query", "only_query")
                 for name in ("eight", "nine", "sixteen", "mixed", "ties", "inspect"))
    return select(cases, names, "short ID width checks")


def first(cases):
    names = {"first_" + name for name in (
        "one", "four", "seven", "eight", "nine", "sixteen", "long", "unequal", "mixed", "varied",
    )}
    return select(cases, names, "first-byte comparisons")


def tiny(cases):
    names = {f"{prefix}_{operation}_{name}" for prefix in ("tiny", "tiny_c")
             for operation, variants in (
                 ("admit", ("empty", "seven", "eight", "mixed")),
                 ("exact", ("empty", "equal", "short", "long", "mixed")),
                 ("fixed", ("hit", "candidate", "owner", "both", "mixed")),
             ) for name in variants}
    names.update(f"tiny_{stage}_{name}"
                 for stage in ("lookup", "plan", "only_plan", "query", "only_query")
                 for name in ("three", "fixed4", "fixed5", "fixed6", "fixed7", "mixed"))
    return select(cases, names, "tiny-key decisions")


def eligibility(cases):
    names = {f"{prefix}_{operation}_{name}" for prefix in ("eligibility", "eligibility_c")
             for operation, variants in (
                 ("exact", ("below", "equal", "above", "mixed")),
                 ("fits", ("past", "short", "exact", "long", "mixed")),
             ) for name in variants}
    names.update(f"eligibility_{stage}_{name}"
                 for stage in ("lookup", "plan", "only_plan", "query", "only_query")
                 for name in ("suffix", "mixed", "prefix", "short", "ties", "switch"))
    return select(cases, names, "per-key word eligibility")


def offset(cases):
    names = {f"{prefix}_{operation}_{name}" for prefix in ("offset", "offset_c")
             for operation, variants in (
                 ("reserve", ("short", "threshold", "long", "mixed")),
                 ("required", ("short", "threshold", "long", "mixed")),
                 ("bound", ("below", "equal", "above", "mixed")),
                 ("enough", ("below", "equal", "above", "mixed")),
                 ("common", ("empty", "unequal", "first", "threshold", "equal", "long",
                             "utf8", "mixed")),
             ) for name in variants}
    names.update("offset_interval_" + name for name in (
        "short", "eight", "empty", "single", "many", "threshold", "below", "utf8", "long",
    ))
    names.update(prefix + name for prefix in (
        "offset_lookup_", "offset_plan_", "offset_only_plan_",
    ) for name in ("eight", "suffix", "prefix", "reject_candidate", "reject_posting", "mixed", "utf8"))
    names.update(prefix + name for prefix in ("offset_query_", "offset_only_query_") for name in (
        "zero", "suffix", "prefix", "mixed", "utf8", "reject_hi", "reject_group",
    ))
    return select(cases, names, "shared interval offset")


def residual(cases, *, scalars_only=False):
    names = {f"{prefix}_{operation}_{name}" for prefix in ("residual", "residual_c")
             for operation, variants in (
                 ("limit", ("zero", "equal", "under", "over", "single", "mixed")),
                 ("prefer", ("present", "missing", "mixed")),
             ) for name in variants}
    names.update("residual_add_" + name for name in ("empty", "ordinary", "limit", "overflow", "mixed"))
    names.update("residual_probes_" + name for name in ("all", "last", "mixed"))
    names.update("residual_resolve_" + name for name in ("explicit", "residual", "missing", "mixed"))
    names.update("residual_fold_" + name for name in (
        "unknown", "zero", "complete", "incomplete", "overflow", "mixed",
    ))
    if scalars_only:
        return select(cases, names, "residual operations")
    names.update(prefix + name for prefix in ("residual_plan_", "residual_only_plan_") for name in (
        "complete", "unknown", "zero", "incomplete", "external", "swaps", "single",
        "pair", "pair_incomplete", "exhausted",
    ))
    names.update(prefix + name for prefix in ("residual_query_", "residual_only_query_") for name in (
        "explicit", "last", "swaps", "one_group", "singleton", "pair", "stored",
    ))
    return select(cases, names, "residual lookup")


def bins(cases, plans_only=False):
    shared = ("prefix_partial", "prefix_full", "prefix_pair", "remaining_explicit",
              "remaining_residual", "remaining_pair")
    plans = shared + ("prefix_empty", "remaining_missing", "remaining_incomplete")
    names = {prefix + name for prefix in ("bins_plan_", "bins_only_plan_") for name in plans}
    if plans_only:
        return select(cases, names, "prefix and remaining candidate plans")
    names.update("bins_prefix_" + name for name in ("empty", "partial", "full", "limit", "mixed"))
    names.update("bins_remaining_" + name for name in ("first", "ordinary", "last", "limit", "mixed"))
    names.update(prefix + name for prefix in ("bins_query_", "bins_only_query_") for name in shared)
    return select(cases, names, "prefix and remaining candidate bins")


def histogram(cases):
    names = {f"{prefix}_{operation}_{name}" for prefix in ("histogram", "histogram_c")
             for operation in ("add", "increment")
             for name in ("zero", "ordinary", "limit", "mixed")}
    names.update("histogram_merge_" + name for name in ("empty", "sparse", "dense", "skewed", "limit"))
    names.update("histogram_singleton_" + name for name in ("first", "last", "mixed"))
    names.update(prefix + name for prefix in ("histogram_plan_", "histogram_only_plan_") for name in (
        "many", "singles", "mixed", "missing", "full", "skewed", "repeated", "pair",
    ))
    names.update(prefix + name for prefix in ("histogram_query_", "histogram_only_query_") for name in (
        "three_many", "eight_many", "mixed", "mixed_reverse", "singletons", "skewed",
    ))
    return select(cases, names, "partial histograms and singleton bins")


def tally(cases, include_prepared=True):
    names = {f"{prefix}_advance_{name}" for prefix in ("tally", "tally_c")
             for name in ("first", "last", "full", "mixed")}
    names.update(f"{prefix}_accumulate_{name}" for prefix in ("tally", "tally_c")
                 for name in ("empty", "ordinary", "limit", "overflow", "saturated", "mixed"))
    names.update("tally_step_" + name for name in ("first", "last", "overflow", "mixed"))
    if include_prepared:
        names.update("tally_prepared_" + name for name in ("first", "last", "overflow", "mixed"))
    names.update(prefix + name for prefix in ("tally_plan_", "tally_only_plan_") for name in (
        "missing", "repeated", "uneven", "singleton", "interleaved", "capacity",
        "late_new", "late_error",
    ))
    names.update(prefix + name for prefix in ("tally_query_", "tally_only_query_") for name in (
        "pair_small_first", "pair_large_first", "duplicate_missing", "eight_skewed",
        "eight_reverse", "singleton_deferred",
    ))
    return select(cases, names, "distinct posting and match counters")


def intake(cases):
    names = {f"{prefix}_operands_{name}" for prefix in ("intake", "intake_c")
             for name in ("one", "two", "eight", "nine", "mixed")}
    names.update(f"{prefix}_dictionary_{name}" for prefix in ("intake", "intake_c")
                 for name in ("zero", "one", "eight", "nine", "string_array",
                              "number_array", "no_ids", "mixed"))
    names.update(prefix + name for prefix in ("intake_plan_", "intake_only_plan_") for name in (
        "no_operands", "one", "pair", "eight", "nine", "repeated", "single_posting",
        "group_first", "nine_values", "string_array", "number_array", "no_ids",
    ))
    names.update(prefix + name for prefix in ("intake_query_", "intake_only_query_") for name in (
        "one", "two", "eight", "nine", "duplicate_missing", "single_hit", "dictionary_nine",
        "group_first",
    ))
    return select(cases, names, "direct IN classification")


def request(cases):
    shapes = {
        "ranks": ("unlimited", "group", "value", "mixed"),
        "complete": ("zero", "whole", "partial", "mixed"),
        "within": ("equal", "over", "mixed"),
        "selective": ("half", "over", "unranked", "mixed"),
    }
    names = {f"{prefix}_{op}_{shape}" for prefix in ("request", "request_c")
             for op, variants in shapes.items() for shape in variants}
    names.update("request_keys_" + name for name in (
        "unlimited", "none", "short", "group", "value", "second",
    ))
    names.update(prefix + name for prefix in ("request_plan_", "request_only_plan_") for name in (
        "empty", "whole", "ordered_equal", "ordered_over", "classify_ready",
        "classify_deferred", "count_first", "group_first", "unsupported", "saturated",
    ))
    names.update(prefix + name for prefix in ("request_query_", "request_only_query_") for name in (
        "joint_ready", "joint_count", "joint_group", "joint_deferred", "joint_ordered",
        "selective_unlimited", "selective_count", "selective_group",
    ))
    return select(cases, names, "count request and posting eligibility")


def direction(cases):
    names = {prefix + op + "_" + name
             for prefix in ("direction_", "direction_c_")
             for op in ("lead", "tie")
             for name in ("end", "group", "alias", "mixed")}
    names.update("direction_keys_" + name for name in (
        "empty", "group_first", "default", "reverse", "aliases", "conflict", "long", "mixed",
    ))
    names.update(prefix + name for prefix in ("direction_page_", "direction_only_page_") for name in (
        "high_default", "low_alias", "high_alias_reverse", "high_conflict",
        "low_conflict_reverse", "group_first", "group_only", "budget",
    ))
    names.update(prefix + name for prefix in ("direction_query_", "direction_only_query_") for name in (
        "default_high", "default_low", "aliases_high", "aliases_low",
        "conflict_high", "conflict_low", "group_first", "full_limit",
    ))
    return select(cases, names, "count sort eligibility and tie direction")


def remaining(cases, include_invalid=True):
    names = {prefix + op + "_" + name
             for prefix in ("remaining_", "remaining_c_")
             for op, shapes in (("empty", ("zero", "nonzero", "mixed")),
                                ("consume", ("zero", "partial", "last", "invalid", "mixed")))
             for name in shapes}
    names.update(f"remaining_page_{direction}_{shape}" for direction in ("high", "low")
                 for shape in ("dense", "sparse", "stop"))
    names.update(("remaining_page_high_skip", "remaining_page_high_skip_reverse"))
    names.update("remaining_query_" + name for name in (
        "early_high", "early_low", "early_high_reverse", "early_low_reverse",
        "dense_high", "dense_low_reverse", "skip_high", "skip_high_reverse",
    ))
    if not include_invalid:
        names.difference_update(("remaining_consume_invalid", "remaining_c_consume_invalid"))
    return select(cases, names, "remaining matches and exhaustion")


def admission(cases):
    names = {prefix + name for prefix in ("admission_", "admission_c_")
             for name in ("zero", "insert", "compare", "mixed", "grow_first",
                          "grow_double", "grow_clip", "grow_wide", "grow_mixed")}
    names.update(f"admission_page_{direction}_{shape}" for direction in ("high", "low")
                 for shape in ("sparse", "ties", "replace", "growth"))
    names.update("admission_query_" + name for name in (
        "ties_high", "ties_low_reverse", "ramp_high", "ramp_high_reverse",
        "ramp_low", "ramp_low_reverse", "sparse_high", "sparse_low_reverse"
    ))
    return select(cases, names, "heap admission and growth")


def lowest(cases):
    names = {prefix + op + "_" + name
             for prefix in ("lowest_", "lowest_c_")
             for op, shapes in (("stop", ("one", "continue", "mixed")),
                                ("replace", ("smaller", "tie", "larger", "mixed")))
             for name in shapes}
    names.update(prefix + shape + direction
                 for prefix in ("lowest_page_", "lowest_query_")
                 for shape in ("ties", "replace", "early", "late")
                 for direction in ("", "_reverse"))
    return select(cases, names, "lowest-count heap")


def winner(cases):
    names = {prefix + name for prefix in ("winner_", "winner_c_", "winner_active_")
             for name in ("miss", "hit", "stop", "mixed")}
    names.update("winner_run_" + name for name in (
        "uniform", "scan", "first", "repeat", "last", "beyond", "reverse_last",
        "reverse_beyond", "none", "stale", "cap_last", "cap_beyond", "cap_reverse",
        "cap_reverse_miss", "cap_gate", "cap_all"
    ))
    names.update(f"winner_query_{direction}_{name}" for direction in ("high", "low")
                 for name in ("early", "last", "beyond", "none"))
    return select(cases, names, "winner counting and early stopping")


def bounds(cases):
    names = {prefix + name for prefix in ("bounds_", "bounds_c_")
             for name in ("pairs", "uniform", "stale", "balanced", "almost", "skew", "wide", "mixed")}
    names.update(prefix + name for prefix in ("bounds_page_", "bounds_query_") for name in (
        "uniform_high", "uniform_low", "stale_uniform", "balanced_high", "balanced_low",
        "balanced_miss", "balanced_scan", "stale_high", "stale_low", "almost_high",
        "almost_low", "skew_high", "skew_low", "skew_miss"
    ))
    return select(cases, names, "whole-collection bounds")


def cutoffs(cases):
    names = {prefix + name for prefix in ("cutoff_", "cutoff_c_")
             for name in ("eligible", "budget", "step")}
    names.update("cutoff_run_" + case for case in (
        "lower", "upper", "documents", "hash", "first", "last", "below", "equal", "above"
    ))
    names.update("cutoff_query_" + case for case in (
        "in_equal", "in_over", "in_discount", "in_reject", "in_single", "in_half", "in_broad",
        "joint_ready", "joint_deferred", "docs_below", "docs_equal", "docs_above",
        "hash_below", "hash_equal", "hash_above"
    ))
    return select(cases, names, "grouped-count cutoff")


def cursor(cases):
    operations = ("eligible", "posting", "lookahead", "pair")
    names = {prefix + op for prefix in ("cursor_", "cursor_c_") for op in operations}
    names.update("cursor_run_" + case for case in (
        "short63", "threshold64", "clustered", "independent", "interleaved",
        "lookahead32", "gap33", "dense_limit", "denied", "pair_short",
        "pair_clustered", "pair_interleaved", "pair_denied", "pair_limited"
    ))
    names.update("cursor_query_" + case for case in (
        "clustered", "interleaved", "short", "threshold", "independent",
        "denied", "pair", "pair_short", "pair_denied"
    ))
    return select(cases, names, "forward cursor")


def words(cases, *, include_short=True):
    operations = ("join", "single", "pair", "pair_tied", "pair_mixed", "pair_mixed32k")
    names = {prefix + name for prefix in ("word_", "word_c_") for name in operations}
    names.update("word_key_" + case for case in (
        "tiny", "fixed4", "fixed5", "fixed6", "fixed7", "short8",
        "overlap", "short16", "mismatch", "suffix", "prefix"
    ))
    for prefix in ("word_lookup_", "word_classify_", "word_query_"):
        if include_short:
            names.add(prefix + "short8")
        names.update(prefix + case for case in (
            "tiny3", "fixed7", "overlap9", "overlap15", "pair16", "mixed15", "prefix_tie"
        ))
    return select(cases, names, "classifier word")


def packed(cases):
    operations = ("compact", "high", "words", "layout", "offset", "mask", "mark", "member")
    names = {prefix + name for prefix in ("packed_", "packed_c_") for name in operations}
    names.update("packed_build_" + case for case in (
        "dense", "mixed", "width", "high", "sparse", "denied", "mib", "over_mib"
    ))
    names.update(("packed_contains_dense", "packed_contains_mixed"))
    names.update("packed_query_" + case for case in (
        "dense", "aliases", "denied", "mixed_width", "mixed_high", "sparse"
    ))
    return select(cases, names, "packed membership")


def ordered_counts(cases):
    decisions = ("bins", "record", "pending", "count_key", "priority", "frontier",
                 "rankable", "prefix")
    names = {prefix + name for prefix in ("cost_", "cost_c_") for name in decisions}
    names.update(("cost_select_ties", "cost_select_unique"))
    names.update("cost_query_runs_" + case for case in (
        "keys", "reverse", "top", "bottom", "short", "clustered", "exact", "exhausted", "unknown"
    ))
    names.update("cost_query_heap_" + case for case in (
        "high", "low", "scan", "uniform", "hit", "miss"
    ))
    return select(cases, names, "ordered grouped-count")


def parse(lines):
    measurements = {}
    for name, data in re.findall(r"KERNEL (\w+) (.*)", lines):
        if name in measurements:
            raise ValueError(f"Repeated measurement for {name}")
        measurements[name] = {
            k: float(v) for k, v in (entry.split("=") for entry in data.split())
        }
    if not measurements:
        raise ValueError("No KERNEL lines found")
    return measurements


def pages(profile, clock):
    """Print the ordered page tables. The harness fits each batch to about
    three milliseconds, so batch sizes differ between runs and only the paired
    ratios are ranged."""
    name = {"release": "results"}.get(profile, profile)
    cases = {}
    for case, data in re.findall(r"KERNEL (\S+) (.*)",
                                 Path(__file__).with_name(f"pages-{name}.txt").read_text()):
        cases.setdefault(case, []).append(
            {k: float(v) for k, v in (entry.split("=") for entry in data.split())})
    runs = 3 if profile == "inlined-reader" else 7
    if len(cases) != 52 or any(len(samples) != runs for samples in cases.values()):
        raise ValueError(f"Expected {runs} runs of the 52 ordered page cases")
    print(f"| Operation | Rust {clock} ns | Makoto {clock} ns | Paired Rust / Makoto (range) |")
    print("| --- | ---: | ---: | ---: |")
    for case in sorted(cases):
        rust, makoto, ratio = ([sample[f"{clock}_{key}"] for sample in cases[case]]
                               for key in ("rust_ns", "makoto_ns", "ratio"))
        print(f"| {case} | {median(rust):,.2f} | {median(makoto):,.2f} | "
              f"{median(ratio):.3f} ({min(ratio):.3f}–{max(ratio):.3f}) |")


def shipping(pattern, clock):
    """Print the suite in the release profile that ships next to the established
    runs without LTO. The harness did not record the core type. A run on an
    efficiency core takes over twice the CPU time, so runs above 1.6 times the
    fastest are left out of the ratio on fast cores and counted instead."""
    profiles = []
    for filename in ("shipping-profile.txt", "results.txt"):
        cases = {}
        for case, data in re.findall(r"KERNEL (\w+) (.*)",
                                     Path(__file__).with_name(filename).read_text()):
            cases.setdefault(case, []).append(
                {k: float(v) for k, v in (entry.split("=") for entry in data.split())})
        if any(len(samples) != 7 for samples in cases.values()):
            raise ValueError(f"Expected seven runs of every case in {filename}")
        profiles.append(cases)
    if not profiles[0] or profiles[0].keys() != profiles[1].keys():
        raise ValueError("The two profiles time different cases")
    names = [case for case in profiles[0] if re.search(pattern, case)]
    if not names:
        raise ValueError(f"No case matches {pattern!r}")

    def columns(samples):
        rust, makoto, ratio = (median(sample[f"{clock}_{key}"] for sample in samples)
                               for key in ("rust_ns", "makoto_ns", "ratio"))
        least = min(sample["cpu_makoto_ns"] for sample in samples)
        fast = [sample[f"{clock}_ratio"] for sample in samples
                if sample["cpu_makoto_ns"] < 1.6 * least]
        return rust, makoto, ratio, median(fast), len(samples) - len(fast)

    print(f"| Operation | Shipping Rust {clock} ns | Shipping Makoto {clock} ns | Shipping ratio "
          "| Fast cores (slow runs) | Established ratio | Fast cores (slow runs) |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for case in names:
        rust, makoto, ratio, fast, slow = columns(profiles[0][case])
        *_, before, before_fast, before_slow = columns(profiles[1][case])
        print(f"| {case} | {rust:,.2f} | {makoto:,.2f} | {ratio:.3f} | {fast:.3f} ({slow}) | "
              f"{before:.3f} | {before_fast:.3f} ({before_slow}) |")


def core_runs(filename):
    """Read the runs of one file by case and core type. Since 2026-12-23 the
    harness reports the pairs of each core type apart, each with a control
    that has Rust in both halves. A process counts for a core type if at least
    five of its thirty pairs ran there from start to end."""
    cases = {}
    for section in re.split(r"^# run ", Path(__file__).with_name(filename).read_text(), flags=re.M)[1:]:
        lines = section.split("\n", 1)[1]
        for case, sample in parse(lines).items():
            runs = cases.setdefault(case, {"P": [], "E": [], "mixed": 0, "processes": 0})
            runs["processes"] += 1
            runs["mixed"] += int(sample["mixed_pairs"])
        for case, core, data in re.findall(r"CORE (\w+) core=([PE]) (.*)", lines):
            sample = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
            if sample["pairs"] >= 5:
                cases[case][core].append(sample)
    return cases


def harness_full_v6(arguments):
    """Run harness-full-v6-analyze.py, which reads the raw files of that suite."""
    path = Path(__file__).resolve().parent / "harness-full-v6-analyze.py"
    spec = importlib.util.spec_from_file_location("harness_full_v6_analyze", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    if arguments:
        return module.main(arguments)
    for run in ("shipping", "all-shipping", "established", "all-established"):
        if (path.parent / module.RUNS[run][0]).exists():
            module.main(["tables", run])
            print()


def harness(pattern, prefix="harness"):
    """Print the paired CPU ratios on each core type next to the ratio of Rust
    to itself. Read a difference as real only where it exceeds its control."""
    profiles = [core_runs(f"{prefix}-{name}.txt") for name in ("shipping", "established")]
    names = [case for case in profiles[0] if re.search(pattern, case)]
    if not names:
        raise ValueError(f"No case matches {pattern!r}")

    def spread(samples, key):
        values = [sample[key] for sample in samples if sample[key] == sample[key]]
        return f"{median(values):.3f} ({min(values):.3f}–{max(values):.3f})" if values else "–"

    print("| Operation | Shipping ratio on P cores | Control | On E cores | Processes P/E, mixed pairs "
          "| Established ratio on P cores | Control | On E cores | Processes P/E, mixed pairs |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for case in names:
        cells = [case]
        for cases in profiles:
            runs = cases.get(case)
            if not runs:
                cells += ["–"] * 4
                continue
            fast, slow = runs["P"], runs["E"]
            cells += [spread(fast, "cpu_ratio"), spread(fast, "control_ratio"), spread(slow, "cpu_ratio"),
                      f"{len(fast)}/{len(slow)} of {runs['processes']}, {runs['mixed']}"]
        print("| " + " | ".join(cells) + " |")


# The rows of the group table in kv-directory.md, by the operation of a case.
KV_DIRECTORY = (
    ("Validate a page", ("validate",)),
    ("Search a page", ("search-hit", "search-miss")),
    ("Select a child by key", ("child",)),
    ("Select a child by rank", ("rank",)),
    ("Add up child counts", ("sum",)),
    ("Compare with the parent's keys", ("range",)),
    ("Find an entry by number", ("nth",)),
    ("Point reads", ("get-hit", "get-miss", "get-uncached")),
    ("Next and previous record", ("next", "previous")),
    ("Reads by rank", ("at-ordinal", "ordinal-after")),
    ("Walks", ("ascend-leaf", "descend-100")),
)


def kv_directory_runs(profile):
    """Read the seven processes of one build profile."""
    here = Path(__file__)
    exits = re.findall(rf"^{profile} run=(\d) (\w+) exit (\d+) ", here.with_name("kv-directory-load.txt").read_text(), flags=re.M)
    if exits != [(str(run), group, "0") for run in range(1, 8) for group in ("operations", "reads")]:
        raise ValueError(f"Expected fourteen finished processes in {profile}")
    cases = {}
    for section in re.split(r"^RUN \d$", here.with_name(f"kv-directory-{profile}.txt").read_text(), flags=re.M)[1:]:
        cores = {}
        for case, core, data in re.findall(r"^CORE (\S+) core=([PE]) (.*)", section, flags=re.M):
            cores[case, core] = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
        for case, data in re.findall(r"^KERNEL (\S+) (.*)", section, flags=re.M):
            sample = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
            if sample["pairs"] != 30:
                raise ValueError(f"Expected 30 pairs for {case}")
            sample |= {core: cores.get((case, core)) for core in "PE"}
            cases.setdefault(case, []).append(sample)
    if len(cases) != 103 or any(len(runs) != 7 for runs in cases.values()):
        raise ValueError(f"Expected seven runs of the 103 directory cases in {profile}")
    operations = {case.split("/")[0] for case in cases}
    if operations != {operation for _, names in KV_DIRECTORY for operation in names}:
        raise ValueError("The groups do not cover the measured operations")
    return cases


def kv_directory(profile, clock):
    """Print the tables of kv-directory.md. A process counts for a core type if
    at least five of its thirty pairs ran there from start to end."""
    def spread(values):
        return f"{median(values):.3f} ({min(values):.3f}–{max(values):.3f})" if values else "–"

    def on(runs, core, key):
        return [run[core][key] for run in runs if run[core] and run[core]["pairs"] >= 5 and run[core][key] == run[core][key]]

    if profile != "report":
        cases = kv_directory_runs(profile)
        print(f"| Case | Makoto {clock} ns | Rust {clock} ns | Ratio (range) | On P cores | On E cores | Control "
              "| Pairs on P, E, both |")
        print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        for case, runs in cases.items():
            makoto, rust, ratio = (median(run[f"{clock}_{key}"] for run in runs)
                                   for key in ("makoto_ns", "rust_ns", "ratio"))
            pairs = ", ".join(str(int(sum(run[f"{core}_pairs"] for run in runs)))
                              for core in ("performance", "efficiency", "mixed"))
            ratios = [run[f"{clock}_ratio"] for run in runs]
            print(f"| `{case}` | {makoto:,.1f} | {rust:,.1f} | {spread(ratios)} | "
                  f"{spread(on(runs, 'P', 'cpu_ratio'))} | {spread(on(runs, 'E', 'cpu_ratio'))} | "
                  f"{spread([run['control_ratio'] for run in runs])} | {pairs} |")
        return
    profiles = {name: kv_directory_runs(name) for name in ("shipping", "established", "trial")}
    print("| Operations | Cases | Shipping, geometric mean (lowest–highest) | On P cores | LTO off, 16 units | On P cores "
          "| Faster Rust | On P cores |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for title, names in (*KV_DIRECTORY, ("All", tuple(name for _, names in KV_DIRECTORY for name in names))):
        cells = []
        for cases in profiles.values():
            chosen = [runs for case, runs in cases.items() if case.split("/")[0] in names]
            for values in ([median(run[f"{clock}_ratio"] for run in runs) for runs in chosen],
                           [median(on(runs, "P", "cpu_ratio")) for runs in chosen if on(runs, "P", "cpu_ratio")]):
                cells.append(f"{geometric_mean(values):.3f} ({min(values):.3f}–{max(values):.3f})")
        print(f"| {title} | {len(chosen)} | {' | '.join(cells)} |")
    for name, cases in profiles.items():
        controls = [median(run["control_ratio"] for run in runs) for runs in cases.values()]
        single = [run["control_ratio"] for runs in cases.values() for run in runs]
        pairs = [sum(run[f"{core}_pairs"] for runs in cases.values() for run in runs)
                 for core in ("performance", "efficiency", "mixed")]
        loads = [float(load) for load in re.findall(
            rf"^{name} .*load averages: ([\d.]+)", Path(__file__).with_name("kv-directory-load.txt").read_text(), flags=re.M)]
        shares = ", ".join(f"{100 * count / sum(pairs):.0f}%" for count in pairs)
        print(f"{name}: control medians {min(controls):.3f}–{max(controls):.3f}, single processes "
              f"{min(single):.3f}–{max(single):.3f}; pairs on P, E and both {shares}; load {min(loads):.0f}–{max(loads):.0f}")
    for name, cases in profiles.items():
        names = [case.split("/") for case in cases]
        for title, chosen in (("Operation", [n for n in names if not re.search(r"\d", n[1])]),
                              ("Read", [n for n in names if re.search(r"\d", n[1])])):
            shapes = list(dict.fromkeys(shape for _, shape in chosen))
            print(f"\n{name}\n\n| {title} | {' | '.join(f'`{shape}`' for shape in shapes)} |")
            print(f"| --- |{' ---: |' * len(shapes)}")
            for operation in dict.fromkeys(operation for operation, _ in chosen):
                cells = [cases.get(f"{operation}/{shape}") for shape in shapes]
                print(f"| `{operation}` | " + " | ".join(
                    f"{median(run[f'{clock}_ratio'] for run in runs):.3f}" if runs else "–" for runs in cells) + " |")


# The rows of the group table in predicate-program.md.
PREDICATE = (
    ("One document", r"predicate_row_.*"),
    ("Scan of 10,000 documents", r"predicate_scan_.*_10000"),
    ("Scan of 1, 4 or 32 documents, with the program built", r"predicate_scan_.*_(1|4|32)"),
    ("Complete query over 10,000 documents", r"predicate_query_.*"),
)
# predicate-trial.py makes the last three: the cancellation check of the library
# in place of the one for tests, alone, with a Rust side that copies nothing,
# and with one call for all tests of a field.
PREDICATE_PROFILES = ("shipping", "established", "plain", "improved", "loop")


def predicate_runs(profile):
    """Read the seven processes of one build profile, or of one trial."""
    here = Path(__file__)
    exits = re.findall(rf"^{profile} run=(\d) exit (\d+) ", here.with_name("predicate-load.txt").read_text(), flags=re.M)
    if exits != [(str(run), "0") for run in range(1, 8)]:
        raise ValueError(f"Expected seven finished processes in {profile}")
    cases = {}
    for section in re.split(r"^RUN \d$", here.with_name(f"predicate-{profile}.txt").read_text(), flags=re.M)[1:]:
        cores = {}
        for case, core, data in re.findall(r"^CORE (\S+) core=([PE]) (.*)", section, flags=re.M):
            cores[case, core] = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
        for case, data in re.findall(r"KERNEL (\S+) (.*)", section):
            sample = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
            if sample["pairs"] != 30:
                raise ValueError(f"Expected 30 pairs for {case}")
            sample |= {core: cores.get((case, core)) for core in "PE"}
            cases.setdefault(case, []).append(sample)
    if len(cases) != 69 or any(len(runs) != 7 for runs in cases.values()):
        raise ValueError(f"Expected seven runs of the 69 cases in {profile}")
    if any(sum(bool(re.fullmatch(group, case)) for _, group in PREDICATE) != 1 for case in cases):
        raise ValueError("The groups do not divide the measured cases")
    return cases


def predicate(profile, clock):
    """Print the tables of predicate-program.md, or every case of one profile."""
    def ratio(runs):
        return median(run[f"{clock}_ratio"] for run in runs)

    def control(runs):
        return median(run["control_ratio"] for run in runs)

    if profile != "report":
        print(f"| Case | Makoto {clock} ns | Rust {clock} ns | Ratio (range) | Instructions on P cores, Makoto and Rust | Control (range) |")
        print("| --- | ---: | ---: | ---: | ---: | ---: |")
        for case, runs in predicate_runs(profile).items():
            makoto, rust = (median(run[f"{clock}_{key}"] for run in runs) for key in ("makoto_ns", "rust_ns"))
            ratios, controls = ([run[key] for run in runs] for key in (f"{clock}_ratio", "control_ratio"))
            fast = [run["P"] for run in runs if run["P"]]
            counts = " and ".join(f"{median(core[key] for core in fast):,.0f}"
                                  for key in ("makoto_instructions", "rust_instructions")) if fast else "–"
            print(f"| `{case}` | {makoto:,.1f} | {rust:,.1f} | {ratio(runs):.3f} ({min(ratios):.3f}–{max(ratios):.3f}) | "
                  f"{counts} | {control(runs):.3f} ({min(controls):.3f}–{max(controls):.3f}) |")
        return
    profiles = {name: predicate_runs(name) for name in PREDICATE_PROFILES}
    print("| Work | Cases | Shipping, geometric mean (lowest–highest) | LTO off, 16 units | Library check | Improved Rust | One call for a field |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for title, group in (*PREDICATE, ("All", r"predicate_.*")):
        cells = []
        for cases in profiles.values():
            values = [ratio(runs) for case, runs in cases.items() if re.fullmatch(group, case)]
            cells.append(f"{geometric_mean(values):.3f} ({min(values):.3f}–{max(values):.3f})")
        print(f"| {title} | {len(values)} | {' | '.join(cells)} |")
    log = Path(__file__).with_name("predicate-load.txt").read_text()
    for name, cases in profiles.items():
        controls = [control(runs) for runs in cases.values()]
        single = [run["control_ratio"] for runs in cases.values() for run in runs]
        pairs = [sum(run[f"{core}_pairs"] for runs in cases.values() for run in runs)
                 for core in ("performance", "efficiency", "mixed")]
        loads = [float(load) for line in log.splitlines() if line.startswith(f"{name} ")
                 for load in re.findall(r"load averages: ([\d.]+)", line)]
        low = sorted((ratio(runs), case) for case, runs in cases.items() if ratio(runs) < 1)
        print(f"\n{name}: {len(low)} of {len(cases)} cases below 1; control medians {min(controls):.3f}–{max(controls):.3f}, "
              f"single processes {min(single):.3f}–{max(single):.3f}; pairs on P, E and both "
              f"{', '.join(f'{100 * count / sum(pairs):.0f}%' for count in pairs)}; load {min(loads):.0f}–{max(loads):.0f}")
        for value, case in low:
            print(f"- `{case}` {value:.3f} (control {control(cases[case]):.3f})")
    for title, group in PREDICATE:
        print(f"\n{title}\n\n| Case | Makoto ns | Rust ns | {' | '.join(PREDICATE_PROFILES)} |")
        print(f"| --- |{' ---: |' * (2 + len(profiles))}")
        for case, runs in profiles["shipping"].items():
            if re.fullmatch(group, case):
                times = (median(run[f"{clock}_{key}"] for run in runs) for key in ("makoto_ns", "rust_ns"))
                print(f"| `{re.sub('predicate_[a-z]+_', '', case, count=1)}` | {' | '.join(f'{time:,.1f}' for time in times)} | "
                      f"{' | '.join(f'{ratio(cases[case]):.3f}' for cases in profiles.values())} |")


# The rows of the group tables in joint-table.md. A case of `safe_fold` and
# `safe_update` has the port's table in safe Rust on its Rust side.
JOINT = (
    ("Sum over rows", r"joint_fold_rows_.*"),
    ("Sum over classes", r"joint_fold_classes_.*"),
    ("Change in a batch", r"joint_update_batch_.*"),
    ("Change of a published table", r"joint_update_published_.*"),
    ("Complete write", r"joint_write_.*"),
    ("New table", r"joint_build_.*"),
    ("Complete query", r"cutoff_query_joint_.*"),
    ("Sum over rows, against the same layout in Rust", r"joint_safe_fold_rows_.*"),
    ("Sum over classes, against the same layout in Rust", r"joint_safe_fold_classes_.*"),
    ("Change in a batch, against the same layout in Rust", r"joint_safe_update_batch_.*"),
    ("Change of a published table, against the same layout in Rust", r"joint_safe_update_published_.*"),
)
# The second has the cancellation check of the library in place of the one for tests.
JOINT_PROFILES = ("shipping", "established")


def joint_runs(profile):
    """Read the seven processes of one build profile."""
    here = Path(__file__)
    exits = re.findall(rf"^{profile} run=(\d) exit (\d+) ", here.with_name("joint-load.txt").read_text(), flags=re.M)
    if exits != [(str(run), "0") for run in range(1, 8)]:
        raise ValueError(f"Expected seven finished processes in {profile}")
    cases = {}
    for section in re.split(r"^RUN \d$", here.with_name(f"joint-{profile}.txt").read_text(), flags=re.M)[1:]:
        cores = {}
        for case, core, data in re.findall(r"^CORE (\S+) core=([PE]) (.*)", section, flags=re.M):
            cores[case, core] = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
        for case, data in re.findall(r"KERNEL (\S+) (.*)", section):
            sample = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
            if sample["pairs"] != 30:
                raise ValueError(f"Expected 30 pairs for {case}")
            sample |= {core: cores.get((case, core)) for core in "PE"}
            cases.setdefault(case, []).append(sample)
    if len(cases) != 317 or any(len(runs) != 7 for runs in cases.values()):
        raise ValueError(f"Expected seven runs of the 317 cases in {profile}, found {len(cases)} cases")
    if any(sum(bool(re.fullmatch(group, case)) for _, group in JOINT) != 1 for case in cases):
        raise ValueError("The groups do not divide the measured cases")
    return cases


def joint(profile, clock):
    """Print the tables of joint-table.md, or every case of one profile."""
    def ratio(runs):
        return median(run[f"{clock}_ratio"] for run in runs)

    def control(runs):
        return median(run["control_ratio"] for run in runs)

    if profile != "report":
        print(f"| Case | Makoto {clock} ns | Rust {clock} ns | Ratio (range) | Instructions on P cores, Makoto and Rust | Control (range) |")
        print("| --- | ---: | ---: | ---: | ---: | ---: |")
        for case, runs in joint_runs(profile).items():
            makoto, rust = (median(run[f"{clock}_{key}"] for run in runs) for key in ("makoto_ns", "rust_ns"))
            ratios, controls = ([run[key] for run in runs] for key in (f"{clock}_ratio", "control_ratio"))
            fast = [run["P"] for run in runs if run["P"]]
            counts = " and ".join(f"{median(core[key] for core in fast):,.0f}"
                                  for key in ("makoto_instructions", "rust_instructions")) if fast else "–"
            print(f"| `{case}` | {makoto:,.1f} | {rust:,.1f} | {ratio(runs):.3f} ({min(ratios):.3f}–{max(ratios):.3f}) | "
                  f"{counts} | {control(runs):.3f} ({min(controls):.3f}–{max(controls):.3f}) |")
        return
    profiles = {name: joint_runs(name) for name in JOINT_PROFILES}
    print("| Work | Cases | Shipping, geometric mean (lowest–highest) | LTO off, 16 units | Below 1, shipping |")
    print("| --- | ---: | ---: | ---: | ---: |")
    for title, group in JOINT:
        cells = []
        for cases in profiles.values():
            values = [ratio(runs) for case, runs in cases.items() if re.fullmatch(group, case)]
            cells.append(f"{geometric_mean(values):.3f} ({min(values):.3f}–{max(values):.3f})")
        low = sum(ratio(runs) < 1 for case, runs in profiles["shipping"].items() if re.fullmatch(group, case))
        print(f"| {title} | {len(values)} | {' | '.join(cells)} | {low} |")
    log = Path(__file__).with_name("joint-load.txt").read_text()
    for name, cases in profiles.items():
        controls = [control(runs) for runs in cases.values()]
        single = [run["control_ratio"] for runs in cases.values() for run in runs]
        pairs = [sum(run[f"{core}_pairs"] for runs in cases.values() for run in runs)
                 for core in ("performance", "efficiency", "mixed")]
        loads = [float(load) for line in log.splitlines() if line.startswith(f"{name} ")
                 for load in re.findall(r"load averages: ([\d.]+)", line)]
        print(f"\n{name}: control medians {min(controls):.3f}–{max(controls):.3f}, "
              f"single processes {min(single):.3f}–{max(single):.3f}; pairs on P, E and both "
              f"{', '.join(f'{100 * count / sum(pairs):.0f}%' for count in pairs)}; load {min(loads):.0f}–{max(loads):.0f}")
        for safe in (False, True):
            low = sorted((ratio(runs), case) for case, runs in cases.items() if ratio(runs) < 1 and ("_safe_" in case) == safe)
            count = sum(("_safe_" in case) == safe for case in cases)
            print(f"\n{len(low)} of {count} cases below 1 against {'the same layout in Rust' if safe else 'the Rust table'}:")
            for value, case in low:
                print(f"- `{case}` {value:.3f} (control {control(cases[case]):.3f})")
    for title, group in JOINT:
        print(f"\n{title}\n\n| Case | Makoto ns | Rust ns | {' | '.join(JOINT_PROFILES)} |")
        print(f"| --- |{' ---: |' * (2 + len(profiles))}")
        for case, runs in profiles["shipping"].items():
            if re.fullmatch(group, case):
                times = (median(run[f"{clock}_{key}"] for run in runs) for key in ("makoto_ns", "rust_ns"))
                print(f"| `{case}` | {' | '.join(f'{time:,.1f}' for time in times)} | "
                      f"{' | '.join(f'{ratio(cases[case]):.3f}' for cases in profiles.values())} |")


# The rows of the group table in topk.md.
TOPK = (
    ("Page of the greatest counts", "topk_page_high_"),
    ("Page of the smallest counts", "topk_page_low_"),
    ("Order of counted groups", "topk_order_"),
    ("The same with its vectors", "topk_groups_"),
    ("Complete queries", "topk_query_"),
)
# Three trials measure the copy that topk-trial.py makes: the cancellation check
# of the library in place of the one for tests, and two faster Rust sides.
TOPK_PROFILES = ("shipping", "plain", "established", "packed", "std")


def topk_runs(profile):
    """Read the seven processes of one build profile, or of one trial."""
    here = Path(__file__)
    exits = re.findall(rf"^{profile} run=(\d) exit (\d+) ", here.with_name("topk-load.txt").read_text(), flags=re.M)
    if exits != [(str(run), "0") for run in range(1, 8)]:
        raise ValueError(f"Expected seven finished processes in {profile}")
    cases = {}
    for section in re.split(r"^RUN \d$", here.with_name(f"topk-{profile}.txt").read_text(), flags=re.M)[1:]:
        cores = {}
        for case, core, data in re.findall(r"^CORE (\S+) core=([PE]) (.*)", section, flags=re.M):
            cores[case, core] = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
        # The test runner may start a line.
        for case, data in re.findall(r"KERNEL (\S+) (.*)", section):
            sample = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
            if sample["pairs"] != 30:
                raise ValueError(f"Expected 30 pairs for {case}")
            sample |= {core: cores.get((case, core)) for core in "PE"}
            cases.setdefault(case, []).append(sample)
    if len(cases) != 268 or any(len(runs) != 7 for runs in cases.values()):
        raise ValueError(f"Expected seven runs of the 268 cases in {profile}")
    if any(sum(case.startswith(prefix) for _, prefix in TOPK) != 1 for case in cases):
        raise ValueError("The groups do not divide the measured cases")
    return cases


def topk(profile, clock):
    """Print the tables of topk.md, or every case of one profile."""
    def spread(values):
        return f"{median(values):.3f} ({min(values):.3f}–{max(values):.3f})" if values else "–"

    def on(runs, core):
        return [run[core]["cpu_ratio"] for run in runs if run[core] and run[core]["pairs"] >= 5]

    def ratio(runs):
        return median(run[f"{clock}_ratio"] for run in runs)

    if profile != "report":
        print(f"| Case | Makoto {clock} ns | Rust {clock} ns | Ratio (range) | On P cores | On E cores | Control |")
        print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
        for case, runs in topk_runs(profile).items():
            makoto, rust = (median(run[f"{clock}_{key}"] for run in runs) for key in ("makoto_ns", "rust_ns"))
            print(f"| `{case}` | {makoto:,.1f} | {rust:,.1f} | {spread([run[f'{clock}_ratio'] for run in runs])} | "
                  f"{spread(on(runs, 'P'))} | {spread(on(runs, 'E'))} | "
                  f"{spread([run['control_ratio'] for run in runs])} |")
        return
    profiles = {name: topk_runs(name) for name in TOPK_PROFILES}
    print("| Work | Cases | Shipping, geometric mean (lowest–highest) | Library check | LTO off, 16 units | Packed Rust | Standard library |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for title, prefix in (*TOPK, ("All", "topk_")):
        cells = []
        for cases in profiles.values():
            values = [ratio(runs) for case, runs in cases.items() if case.startswith(prefix)]
            cells.append(f"{geometric_mean(values):.3f} ({min(values):.3f}–{max(values):.3f})")
        print(f"| {title} | {len(values)} | {' | '.join(cells)} |")
    log = Path(__file__).with_name("topk-load.txt").read_text()
    for name, cases in profiles.items():
        controls = [median(run["control_ratio"] for run in runs) for runs in cases.values()]
        single = [run["control_ratio"] for runs in cases.values() for run in runs]
        pairs = [sum(run[f"{core}_pairs"] for runs in cases.values() for run in runs)
                 for core in ("performance", "efficiency", "mixed")]
        loads = [float(load) for line in log.splitlines() if line.startswith(f"{name} ")
                 for load in re.findall(r"load averages: ([\d.]+)", line)]
        shares = ", ".join(f"{100 * count / sum(pairs):.0f}%" for count in pairs)
        low = sorted((ratio(runs), case) for case, runs in cases.items() if ratio(runs) < 1)
        print(f"\n{name}: {len(low)} of {len(cases)} cases below 1; control medians {min(controls):.3f}–{max(controls):.3f}, "
              f"single processes {min(single):.3f}–{max(single):.3f}; pairs on P, E and both {shares}; "
              f"load {min(loads):.0f}–{max(loads):.0f}")
        # Most orders are below the two faster Rust sides.
        for value, case in low if len(low) < 20 else ():
            print(f"- `{case}` {value:.3f} (control {spread([run['control_ratio'] for run in cases[case]])})")
    for name, cases in profiles.items():
        print(f"\n{name}")
        for _, prefix in TOPK:
            names = [case.removeprefix(prefix) for case in cases if case.startswith(prefix)]
            # Shapes in rows and sizes in columns, or queries in rows.
            split = [re.fullmatch(r"(\D+)_(\d.*)", case).groups() for case in names]
            rows, columns = (list(dict.fromkeys(part)) for part in zip(*split))
            print(f"\n| `{prefix}` | {' | '.join(f'`{column}`' for column in columns)} |")
            print(f"| --- |{' ---: |' * len(columns)}")
            for row in rows:
                cells = (cases.get(f"{prefix}{row}_{column}") for column in columns)
                print(f"| `{row}` | " + " | ".join(f"{ratio(runs):.3f}" if runs else "–" for runs in cells) + " |")


def learned_runs(profile):
    """Read the seven processes of one build profile and compare them with the
    load log. Each process has a run of the field cases and one of the scalars."""
    name, label = {"established": ("est", "established"), "shipping": ("ship", "shipping")}[profile]
    here = Path(__file__)
    load = {}
    for line in here.with_name("learned-load.txt").read_text().splitlines():
        process, start, end, _, cases, outcome = (part.strip() for part in line.split("|"))
        loads = [float(time.split()[2]) for time in (start, end)]
        load[process] = int(cases), loads, outcome.startswith("test result: ok.") and " 0 failed;" in outcome
    cases, loads = {}, []
    sections = re.split(r"^# run ", here.with_name(f"learned-{profile}.txt").read_text(), flags=re.M)[1:]
    expected = [f"{kind} {run}" for run in range(1, 8) for kind in (name, f"{name}-arith")]
    found = []
    for section in sections:
        header, lines = section.split("\n", 1)
        run, kind, build = re.fullmatch(r"(\d) set (\S+) profile (\w+) .*", header).groups()
        process = f"{kind} {run}"
        found.append(process)
        measured = parse(lines)
        count, times, passed = load[process]
        if build != label or not passed or len(measured) != count or count != (14 if "arith" in kind else 54):
            raise ValueError(f"Incomplete or failed learned run: {process}")
        loads += times
        for case, sample in measured.items():
            if sample["pairs"] != 30:
                raise ValueError(f"Expected 30 pairs for {case} in {process}")
            cases.setdefault(case, []).append(sample)
    if sorted(found) != sorted(expected) or len(cases) != 68 or any(len(runs) != 7 for runs in cases.values()):
        raise ValueError(f"Expected seven runs of the 68 learned cases in {profile}")
    return cases, loads


# The rows of the group table in learned.md.
LEARNED = (
    ("Complete queries", 6, r"learned_query_.*"),
    ("Index build", 3, r"learned_build_.*"),
    ("Fit, 100,000 pairs", 8, r"learned_fit_100000_.*"),
    ("Fit, short streams", 8, r"learned_fit_[a-z]+"),
    ("Update", 2, r"learned_update_.*"),
    ("Planner", 3, r"learned_plan_.*"),
    ("Prediction", 18, r"learned_predict_.*"),
    ("Windows", 6, r"learned_windows_.*"),
    ("Scalar kernels, inline", 7, r"(?!learned_)\w+(?<!_c)"),
    ("Scalar kernels through C (not called in production)", 7, r"\w+_c"),
)


def learned(clock):
    """Print the tables of learned.md from the two saved profiles."""
    profiles = {name: learned_runs(name) for name in ("established", "shipping")}
    ratios = {name: {case: [sample[f"{clock}_ratio"] for sample in runs] for case, runs in cases.items()}
              for name, (cases, _) in profiles.items()}
    for name, (_, loads) in profiles.items():
        print(f"Load average in the {name} profile: {min(loads):.0f}–{max(loads):.0f}.")
    groups = []
    for title, count, pattern in LEARNED:
        members = sorted(case for case in ratios["shipping"] if re.fullmatch(pattern, case))
        if len(members) != count:
            raise ValueError(f"Expected {count} cases for {title}, found {len(members)}")
        groups.append((title, members))
    if sorted(case for _, members in groups for case in members) != sorted(ratios["shipping"]):
        raise ValueError("The groups do not divide the learned cases")

    def cells(case):
        return " | ".join(f"{median(ratios[name][case]):.3f} ({min(ratios[name][case]):.3f}–{max(ratios[name][case]):.3f})"
                          for name in ratios)

    def table(title, cases):
        print(f"\n{title}\n\n| Case | Established | Shipping |\n| --- | ---: | ---: |")
        for case in cases:
            print(f"| `{case}` | {cells(case)} |")

    production = [case for _, members in groups[:-1] for case in members]
    slower = [case for case in production if median(ratios["shipping"][case]) < 1]
    table("Below Rust in the shipping profile", sorted(slower, key=lambda case: median(ratios["shipping"][case])))
    print("\nSummary by group\n\n| Group | Cases | Established | Shipping |\n| --- | ---: | ---: | ---: |")
    for title, members in groups:
        medians = ([median(ratios[name][case]) for case in members] for name in ratios)
        print(f"| {title} | {len(members)} | " + " | ".join(f"{min(m):.3f}–{max(m):.3f}" for m in medians) + " |")
    table("Every case", [case for _, members in groups for case in members])


def learned_times(profile, clock):
    """Print one profile with the time columns of the other tables."""
    cases, _ = learned_runs(profile)
    print(f"| Operation | Rust {clock} ns | Makoto {clock} ns | Paired Rust / Makoto (range) |")
    print("| --- | ---: | ---: | ---: |")
    for case, runs in cases.items():
        rust, makoto, ratio = ([sample[f"{clock}_{key}"] for sample in runs]
                               for key in ("rust_ns", "makoto_ns", "ratio"))
        print(f"| {case} | {median(rust):,.2f} | {median(makoto):,.2f} | "
              f"{median(ratio):.3f} ({min(ratio):.3f}–{max(ratio):.3f}) |")


# The rows of the group table in frozen-blocks.md, by the operation of a case.
FROZEN_BLOCKS = (
    ("Encode a block", ("encode",)),
    ("Decode a block", ("decode",)),
    ("Check and index a plain block", ("index",)),
    ("Build key heads", ("heads",)),
    ("Search with heads", ("find-hit", "find-miss")),
    ("Search without heads", ("find-first",)),
)
# The last two are private copies with a faster Rust side, made by
# frozen-blocks-trial.py, in the profile that ships.
FROZEN_PROFILES = ("shipping", "established", "safe", "search", "moves")


def frozen_runs(profile):
    """Read the processes of one build: seven, or three with Rust on both sides."""
    here, expected = Path(__file__), 3 if profile.endswith("-off") else 7
    exits = re.findall(rf"^{profile} run=(\d) exit (\d+) ", here.with_name("frozen-blocks-load.txt").read_text(), flags=re.M)
    if exits != [(str(run), "0") for run in range(1, expected + 1)]:
        raise ValueError(f"Expected {expected} finished processes in {profile}")
    cases = {}
    for section in re.split(r"^RUN \d$", here.with_name(f"frozen-blocks-{profile}.txt").read_text(), flags=re.M)[1:]:
        cores = {}
        for case, core, data in re.findall(r"^CORE (\S+) core=([PE]) (.*)", section, flags=re.M):
            cores[case, core] = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
        for case, data in re.findall(r"^KERNEL (\S+) (.*)", section, flags=re.M):
            sample = {k: float(v) for k, v in (entry.split("=") for entry in data.split())}
            if sample["pairs"] != 30:
                raise ValueError(f"Expected 30 pairs for {case}")
            sample |= {core: cores.get((case, core)) for core in "PE"}
            cases.setdefault(case, []).append(sample)
    if len(cases) != 83 or any(len(runs) != expected for runs in cases.values()):
        raise ValueError(f"Expected {expected} runs of the 83 block cases in {profile}")
    if {case.split("/")[0] for case in cases} != {name for _, names in FROZEN_BLOCKS for name in names}:
        raise ValueError("The groups do not cover the measured operations")
    return cases


def frozen_blocks(profile, clock):
    """Print the tables of frozen-blocks.md. A process counts for the P cores if
    at least five of its thirty pairs ran there from start to end."""
    def spread(values):
        return f"{median(values):.3f} ({min(values):.3f}–{max(values):.3f})" if values else "–"

    def fast(runs, key="cpu_ratio"):
        return [run["P"][key] for run in runs if run["P"] and run["P"]["pairs"] >= 5]

    if profile != "report":
        print(f"| Case | Makoto {clock} ns | Rust {clock} ns | Ratio (range) | On P cores | Control |")
        print("| --- | ---: | ---: | ---: | ---: | ---: |")
        for case, runs in frozen_runs(profile).items():
            makoto, rust = (median(run[f"{clock}_{key}"] for run in runs) for key in ("makoto_ns", "rust_ns"))
            print(f"| `{case}` | {makoto:,.1f} | {rust:,.1f} | {spread([run[f'{clock}_ratio'] for run in runs])} | "
                  f"{spread(fast(runs))} | {spread([run['control_ratio'] for run in runs])} |")
        return
    profiles = {name: frozen_runs(name) for name in FROZEN_PROFILES}
    ratios = {name: {case: median(run[f"{clock}_ratio"] for run in runs) for case, runs in cases.items()}
              for name, cases in profiles.items()}
    print("| Operation | Cases | Shipping, geometric mean (lowest–highest) | On P cores | LTO off, 16 units "
          "| Safe Rust changes | Also a branching search | Safe changes and 16-byte moves |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for title, names in (*FROZEN_BLOCKS, ("All", tuple(name for _, names in FROZEN_BLOCKS for name in names))):
        chosen = [case for case in ratios["shipping"] if case.split("/")[0] in names]
        columns = [[ratios[name][case] for case in chosen] for name in FROZEN_PROFILES]
        columns.insert(1, [median(fast(profiles["shipping"][case])) for case in chosen if fast(profiles["shipping"][case])])
        cells = [f"{geometric_mean(values):.3f} ({min(values):.3f}–{max(values):.3f})" for values in columns]
        print(f"| {title} | {len(chosen)} | {' | '.join(cells)} |")
    load = Path(__file__).with_name("frozen-blocks-load.txt").read_text()
    for name, cases in profiles.items():
        controls = [median(run["control_ratio"] for run in runs) for runs in cases.values()]
        single = [run["control_ratio"] for runs in cases.values() for run in runs]
        pairs = [sum(run[f"{core}_pairs"] for runs in cases.values() for run in runs)
                 for core in ("performance", "efficiency", "mixed")]
        loads = [float(value) for value in re.findall(rf"^{name} run.*load averages: ([\d.]+)", load, flags=re.M)]
        shares = ", ".join(f"{100 * count / sum(pairs):.0f}%" for count in pairs)
        print(f"{name}: control medians {min(controls):.3f}–{max(controls):.3f}, single processes "
              f"{min(single):.3f}–{max(single):.3f}; pairs on P, E and both {shares}; load {min(loads):.0f}–{max(loads):.0f}")
    for name in ("shipping", "established"):
        # Rust without the feature against the Rust half of the pairs, on P cores.
        plain = {case: [value for run in runs if run["P"] and run["P"]["pairs"] >= 5
                        for value in (run["P"]["cpu_rust_ns"], run["P"]["cpu_makoto_ns"])]
                 for case, runs in frozen_runs(f"{name}-off").items()}
        shares = [median(plain[case]) / median(fast(runs, "cpu_rust_ns")) for case, runs in profiles[name].items()
                  if plain[case] and fast(runs)]
        print(f"{name}: Rust without the feature takes {geometric_mean(shares):.3f} times as long "
              f"({min(shares):.3f}–{max(shares):.3f}, {len(shares)} cases)")
    shapes = list(dict.fromkeys(case.split("/")[1] for case in ratios["shipping"]))
    for name in FROZEN_PROFILES:
        print(f"\n{name}\n\n| Operation | {' | '.join(f'`{shape}`' for shape in shapes)} |")
        print(f"| --- |{' ---: |' * len(shapes)}")
        for operation in dict.fromkeys(case.split("/")[0] for case in ratios[name]):
            values = [ratios[name].get(f"{operation}/{shape}") for shape in shapes]
            print(f"| `{operation}` | " + " | ".join(f"{value:.3f}" if value else "–" for value in values) + " |")


# Rows of the store tables: a title, the case and what a process spent, in the unit named.
FROZEN_STORE = (
    ("Import sorted rows, LZ4", "import-lz4", "s", lambda out, time: out[0]["cpu_seconds"]),
    ("Import sorted rows, Zstandard", "import-zstd", "s", lambda out, time: out[0]["cpu_seconds"]),
    ("Load and checkpoint", "load", "s", lambda out, time: time["user"] + time["sys"]),
    ("Small commits", "commit", "ms", lambda out, time: out[0]["cpu_ns"] / 1e6),
    ("Cold point read, LZ4", "cold-lz4", "µs", lambda out, time: mean(line["cpu_us_per_lookup"] for line in out)),
    ("Cold point read, Zstandard", "cold-zstd", "µs", lambda out, time: mean(line["cpu_us_per_lookup"] for line in out)),
    ("Point read, 4 MiB cache", "read-4-mib", "µs", lambda out, time: out[0]["point_cpu_mean_ns"] / 1e3),
    ("Point read, 64 MiB cache", "read-64-mib", "µs", lambda out, time: out[0]["point_cpu_mean_ns"] / 1e3),
    ("Full scan", "read-4-mib", "ms", lambda out, time: mean(out[0]["scan_cpu_ns"]) / 1e6),
)


def frozen_store():
    """Print the tables of complete stores in frozen-blocks.md. A round runs the
    three executables one after the other, and the ratios compare within a round."""
    for profile in ("shipping", "established"):
        text = Path(__file__).with_name(f"frozen-blocks-store-{profile}.txt").read_text()
        samples = {}
        for case, side, turn, body in re.findall(
                r"^CASE (\S+) side=(\w+) round=(\d) .*\n((?:\{.*\n)+TIME .*exit 0)$", text, flags=re.M):
            lines = body.splitlines()
            time = {name: float(value) for value, name in re.findall(r"([\d.]+) (\w+)", lines[-1])}
            samples[case, side, int(turn)] = [json.loads(line) for line in lines[:-1]], time
        if len(samples) != 8 * 3 * 7:
            raise ValueError(f"Expected 168 processes in {profile}, found {len(samples)}")
        loads = [float(value) for value in re.findall(r"^CASE .*averages: ([\d.]+)", text, flags=re.M)]
        print(f"\n{profile}, load {min(loads):.0f}–{max(loads):.0f}\n")
        print("| Workload | CPU with Makoto | CPU with Rust | Ratio (range) | Control (range) | Instructions |")
        print("| --- | ---: | ---: | ---: | ---: | ---: |")
        for title, case, unit, cost in FROZEN_STORE:
            spent = {side: [cost(*samples[case, side, turn]) for turn in range(1, 8)] for side in ("on", "off", "control")}
            ratios, controls = ([x / y for x, y in zip(spent["off"], spent[side])] for side in ("on", "control"))
            work = [samples[case, "off", turn][1]["instructions"] / samples[case, "on", turn][1]["instructions"]
                    for turn in range(1, 8)]
            print(f"| {title} | {median(spent['on']):.3g} {unit} | {median(spent['off']):.3g} {unit} | " + " | ".join(
                f"{median(values):.3f} ({min(values):.3f}–{max(values):.3f})" for values in (ratios, controls))
                + f" | {median(work):.3f} |")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--clock", choices=("cpu", "wall"), default="cpu")
    history = parser.add_mutually_exclusive_group()
    history.add_argument("--pages", choices=("plain-shipping", "plain-established", "release", "no-lto",
                                             "inlined-reader", "plain-candidate"),
                         help="show the ordered page decoder in one of its saved builds")
    history.add_argument("--learned", nargs="?", const="report", choices=("report", "shipping", "established"),
                         help="show the tables of the learned field model, or one profile with times")
    history.add_argument("--kv-directory", nargs="?", const="report",
                         choices=("report", "shipping", "established", "trial", "first", "second", "second-established"),
                         help="show the group table of the directory pages, or every case of one profile")
    history.add_argument("--topk", nargs="?", const="report", choices=("report", *TOPK_PROFILES),
                         help="show the tables of the counted pages, or every case of one profile or trial")
    history.add_argument("--predicate", nargs="?", const="report", choices=("report", *PREDICATE_PROFILES),
                         help="show the tables of the filter programs, or every case of one profile or trial")
    history.add_argument("--joint", nargs="?", const="report", choices=("report", *JOINT_PROFILES),
                         help="show the tables of the joint count table, or every case of one profile")
    history.add_argument("--frozen-blocks", nargs="?", const="report",
                         choices=("report", *FROZEN_PROFILES, "repeat", "shipping-off", "established-off", "store"),
                         help="show the tables of the frozen-run blocks, every case of one profile, or complete stores")
    history.add_argument("--shipping", nargs="?", const="", metavar="REGEX",
                         help="compare the release profile that ships with the established runs")
    history.add_argument("--harness", nargs="?", const="", metavar="REGEX",
                         help="show the runs that record core types and time Rust against itself")
    history.add_argument("--harness-full-v6", nargs="*", metavar="ARG",
        help="the whole query suite on compiler v6 output: a command of harness-full-v6-analyze.py, by default the tables of every run")
    history.add_argument("--harness-queries", nargs="?", const="", metavar="REGEX",
                         help="show the extra processes of the eligibility and word queries")
    history.add_argument("--primary", action="store_true", help="show primary directory decisions")
    history.add_argument("--primary-replay", action="store_true", help="show the focused primary directory repeat")
    history.add_argument("--primary-long", action="store_true", help="show longer primary directory samples")
    history.add_argument("--primary-quiet", action="store_true", help="show the primary directory repeat at lower load")
    history.add_argument("--before-primary", action="store_true", help="show the suite before primary directory decisions")
    history.add_argument("--leaf", action="store_true", help="show stored leaf decisions")
    history.add_argument("--leaf-replay", action="store_true", help="show the focused stored leaf repeat")
    history.add_argument("--leaf-long", action="store_true", help="show longer stored leaf walk samples")
    history.add_argument("--before-leaf", action="store_true", help="show the suite before stored leaf decisions")
    history.add_argument("--stored", action="store_true", help="show stored posting decisions")
    history.add_argument("--stored-replay", action="store_true", help="show the focused stored posting repeat")
    history.add_argument("--before-stored", action="store_true", help="show the suite before stored posting decisions")
    history.add_argument("--flag-compiler", choices=("before", "after"),
                         help="compare the cardinality and conjunction repeats around Boolean flag lowering")
    history.add_argument("--flag-control", action="store_true", help="show byte and Boolean controls in one executable")
    history.add_argument("--conjunct", action="store_true", help="show conjunction planning decisions")
    history.add_argument("--conjunct-replay", action="store_true", help="show the focused conjunct ordering repeat")
    history.add_argument("--before-conjunct", action="store_true", help="show the suite before conjunct ordering")
    history.add_argument("--card-compiler", action="store_true", help="compare both minimum and tag lowerings")
    history.add_argument("--card-conjunct-replay", action="store_true", help="show cardinality after compiler changes")
    history.add_argument("--card", action="store_true", help="show AND, OR, IN and existence estimates")
    history.add_argument("--card-replay", action="store_true", help="show the focused cardinality repeat")
    history.add_argument("--before-card", action="store_true", help="show the suite before cardinality decisions")
    history.add_argument("--estimate", action="store_true", help="show range estimation decisions")
    history.add_argument("--estimate-replay", action="store_true", help="show the focused range estimate repeat")
    history.add_argument("--narrow-compiler", action="store_true", help="compare both strict cutoff lowerings")
    history.add_argument("--narrow-estimate-replay", action="store_true", help="show narrow subsets after cutoff fusion")
    history.add_argument("--before-estimate", action="store_true", help="show the suite before range estimation")
    history.add_argument("--narrow", action="store_true",
                         help="show narrow range cutoffs and estimated posting sizes")
    history.add_argument("--narrow-replay", action="store_true",
                         help="show the focused narrow range repeat")
    history.add_argument("--before-narrow", action="store_true",
                         help="show the suite before narrow range decisions")
    history.add_argument("--boolean", action="store_true",
                         help="show Boolean candidate unions, complements and conjunctions")
    history.add_argument("--boolean-replay", action="store_true",
                         help="show the focused Boolean candidate repeat")
    history.add_argument("--before-boolean", action="store_true",
                         help="show the suite before Boolean candidate selection")
    history.add_argument("--fresh-boolean-replay", action="store_true",
                         help="show the fresh slot repeat after packing comparison masks")
    history.add_argument("--fresh-masks", action="store_true",
                         help="compare slot validation before and after packing comparison masks")
    history.add_argument("--candidate", action="store_true",
                         help="show field candidate bounds, replacement, subset and budget checks")
    history.add_argument("--candidate-replay", action="store_true",
                         help="show the focused field candidate repeat")
    history.add_argument("--before-candidate", action="store_true",
                         help="show the suite before field candidate decisions")
    history.add_argument("--fresh-candidate-replay", action="store_true",
                         help="show the fresh slot repeat after small-block specialization")
    history.add_argument("--fresh-short", action="store_true",
                         help="compare small slot blocks with the portable loop and both Rust controls")
    history.add_argument("--row-count", action="store_true",
                         help="show batched row counts and excluded tails")
    history.add_argument("--row-count-replay", action="store_true",
                         help="show the focused row count repeat")
    history.add_argument("--before-row", action="store_true",
                         help="show the suite before batched row count accounting")
    history.add_argument("--row-count-long", action="store_true",
                         help="show the longer resident count samples")
    history.add_argument("--fresh-blocks", action="store_true",
                         help="compare both fresh slot schedules in one binary")
    history.add_argument("--fresh-row-replay", action="store_true",
                         help="show the fresh slot repeat after block scheduling")
    history.add_argument("--scalar-range", action="store_true",
                         help="show visits, row and value counts, and row limits")
    history.add_argument("--scalar-range-replay", action="store_true",
                         help="show the focused scalar range repeat")
    history.add_argument("--before-scalar-range", action="store_true",
                         help="show the suite before scalar range accounting")
    history.add_argument("--fresh", action="store_true",
                         help="show validation of independent fresh slot pairs")
    history.add_argument("--fresh-replay", action="store_true",
                         help="show the focused repeat of fresh slot validation")
    history.add_argument("--probe", action="store_true",
                         help="show range cardinality, second posting size, intersections and queries")
    history.add_argument("--probe-replay", action="store_true",
                         help="show the focused repeat for range intersections")
    history.add_argument("--before-probe", action="store_true",
                         help="show the suite before the range intersection port")
    history.add_argument("--refill-compiler", choices=("control", "current"),
                         help="compare checked slots and native ordering with the previous exports")
    history.add_argument("--refill", action="store_true",
                         help="show posting page capacity, resume, iteration and resident queries")
    history.add_argument("--refill-replay", action="store_true",
                         help="show the focused repeat for posting page refills")
    history.add_argument("--before-refill", action="store_true",
                         help="show the suite before posting page refills")
    history.add_argument("--coverage", action="store_true",
                         help="show equality posting length, range cutoff and coverage")
    history.add_argument("--coverage-replay", action="store_true",
                         help="show the focused repeat for grouped posting coverage")
    history.add_argument("--before-coverage", action="store_true",
                         help="show the suite before grouped posting coverage")
    history.add_argument("--posting", action="store_true",
                         help="show posting match bounds, field checks, walks and queries")
    history.add_argument("--posting-replay", action="store_true",
                         help="show the focused repeat for grouped posting eligibility")
    history.add_argument("--before-posting", action="store_true",
                         help="show the suite before grouped posting eligibility")
    history.add_argument("--sparse", action="store_true",
                         help="show sparse range cutoffs, posting walks and queries")
    history.add_argument("--sparse-replay", action="store_true",
                         help="show the focused repeat for sparse ranges")
    history.add_argument("--before-sparse", action="store_true",
                         help="show the suite before sparse posting eligibility")
    history.add_argument("--runpage", action="store_true",
                         help="show ordered ID page workspace and sort decisions")
    history.add_argument("--runpage-replay", action="store_true",
                         help="show the focused repeat for ordered ID pages")
    history.add_argument("--before-runpage", action="store_true",
                         help="show the suite before ordered ID page admission")
    history.add_argument("--ordinal", action="store_true",
                         help="show nonempty string ordinals and the rank cutoff")
    history.add_argument("--ordinal-replay", action="store_true",
                         help="show the focused repeat of ordinal collection and selection")
    history.add_argument("--before-ordinal", action="store_true",
                         help="show the suite before deferred ordinal selection")
    history.add_argument("--totals", action="store_true",
                         help="show string bins and checked count updates")
    history.add_argument("--totals-replay", action="store_true",
                         help="show the focused repeat of string bins and checked count updates")
    history.add_argument("--before-totals", action="store_true",
                         help="show the suite before posting count accumulation")
    history.add_argument("--sample", action="store_true",
                         help="show the eight-seed sample and fallback decisions")
    history.add_argument("--sample-replay", action="store_true",
                         help="show the separate rerun of the eight-seed sample")
    history.add_argument("--before-sample", action="store_true",
                         help="show the suite before eight-seed sampling")
    history.add_argument("--schedule", action="store_true",
                         help="show probe scheduling and seed accounting in posting runs")
    history.add_argument("--schedule-replay", action="store_true",
                         help="show the independent rerun of the posting schedule cases")
    history.add_argument("--schedule-control", action="store_true",
                         help="show the original probe with the zero check first")
    history.add_argument("--schedule-selector", action="store_true",
                         help="show the optimized probe with the original test selectors")
    history.add_argument("--before-schedule", action="store_true",
                         help="show the suite before posting probe scheduling")
    history.add_argument("--matched", action="store_true",
                         help="show matched-ID increments, scans and grouped queries")
    history.add_argument("--medium", action="store_true",
                         help="show common prefixes around the three-word range")
    history.add_argument("--before-matched", action="store_true",
                         help="show the suite before matched-ID accounting")
    history.add_argument("--matched-compiler", choices=("control", "current"),
                         help="compare matched-ID counting with both prefix implementations")
    history.add_argument("--medium-compiler", choices=("control", "current"),
                         help="compare medium input lengths with both prefix implementations")
    history.add_argument("--equal-scan", choices=("prior", "control", "current"),
                         help="compare equal and empty ranges across the three-word change")
    history.add_argument("--first-scan", choices=("prior", "control", "current"),
                         help="check first mismatches across the three-word change")
    history.add_argument("--offset-scan", choices=("prior", "control", "current"),
                         help="check interval and prefix workloads across the three-word change")
    history.add_argument("--short", action="store_true",
                         help="show short ID width checks, comparisons, lookups and queries")
    history.add_argument("--equal", action="store_true",
                         help="show equal and empty common-prefix inputs")
    history.add_argument("--before-short", action="store_true",
                         help="show the suite before the ShortId width port")
    history.add_argument("--short-compiler", choices=("control", "current"),
                         help="compare short ID decisions in matched builds")
    history.add_argument("--equal-compiler", choices=("control", "current"),
                         help="compare equal and empty byte ranges")
    history.add_argument("--walk-compiler", choices=("prior", "control", "current"),
                         help="compare interval walks, prefix scans and complete offset queries")
    history.add_argument("--early-compiler", choices=("prior", "control", "current"),
                         help="check first-byte performance with the bounded scan changes")
    history.add_argument("--tiny", action="store_true",
                         help="show tiny ID decisions, membership probes, classifiers and queries")
    history.add_argument("--first", action="store_true",
                         help="show common-prefix scans with first-byte mismatches")
    history.add_argument("--before-tiny", action="store_true",
                         help="show the suite before the tiny ID port")
    history.add_argument("--tiny-compiler", choices=("control", "current"),
                         help="show tiny ID measurements from either matched build")
    history.add_argument("--first-compiler", choices=("control", "trial", "current"),
                         help="compare first-byte distributions across compiler builds")
    history.add_argument("--mismatch-compiler", choices=("prior", "control", "trial", "current"),
                         help="compare the full common-prefix and offset family")
    history.add_argument("--eligibility", action="store_true",
                         help="show per-key word decisions, membership probes, classifiers and queries")
    history.add_argument("--before-eligibility", action="store_true",
                         help="show the suite before the per-key word eligibility port")
    history.add_argument("--scan-compiler", choices=("prior", "control", "inline", "current"),
                         help="compare common byte scans, interval walks and offset queries")
    history.add_argument("--sum-compiler", choices=("prior", "control", "current", "projection", "repeat"),
                         help="compare checked coverage folds and residual queries")
    history.add_argument("--eligibility-compiler", choices=("control", "current"),
                         help="compare per-key word checks with both compiler builds")
    history.add_argument("--offset", action="store_true",
                         help="show shared interval offsets, endpoint scans and lookups")
    history.add_argument("--before-offset", action="store_true",
                         help="show the suite before the shared interval offset port")
    offset_builds = ("control", "walk", "shortcut", "repeat", "current")
    history.add_argument("--offset-compiler", choices=offset_builds,
                         help="compare scalar and native offsets with and without the zero shortcut")
    history.add_argument("--fold-compiler", choices=("prior", *offset_builds),
                         help="compare coverage folds before and after the size guard")
    history.add_argument("--prefix-compiler", choices=("prior", *offset_builds),
                         help="compare classifier runs with and without endpoint inspection")
    history.add_argument("--prefix-plans", choices=("prior", "walk", "shortcut", "current"),
                         help="compare the 32 repeated rounds of classifier plans")
    history.add_argument("--residual", action="store_true",
                         help="show residual lookup eligibility, hit selection and queries")
    history.add_argument("--before-residual", action="store_true",
                         help="show the suite before the residual lookup port")
    history.add_argument("--selector", choices=("prior", "hoist"),
                         help="compare old bin benchmarks before and after moving test selection")
    history.add_argument("--classifier-compiler", choices=("control", "current"),
                         help="compare classifier bins using scalar and native entries")
    history.add_argument("--order-compiler", choices=("control", "current"),
                         help="compare classifier keys using tags and native ordering")
    history.add_argument("--optional-compiler", choices=("control", "current"),
                         help="compare residual decisions using scalar and native entries")
    history.add_argument("--optional-repeat", choices=("control", "current"),
                         help="show the separate 21-run repeat of residual operations")
    history.add_argument("--bins", action="store_true",
                         help="show prefix and remaining candidate updates, classifiers and queries")
    history.add_argument("--bins-suffix", choices=("current", "rust"),
                         help="show the classifier comparison with the standard or Rust suffix lookup")
    history.add_argument("--before-bins", action="store_true",
                         help="show the run before the cursor bin updates and carry results")
    history.add_argument("--carry-compiler", choices=("control", "current"),
                         help="compare saturating and carry-producing additions")
    history.add_argument("--carry-replay", action="store_true",
                         help="show histogram runs on the previous executable")
    history.add_argument("--histogram", action="store_true",
                         help="show bin updates, partial histogram merges, plans and queries")
    history.add_argument("--before-histogram", action="store_true",
                         help="show the run before histogram accumulation and checked slots")
    history.add_argument("--slot-compiler", choices=("control", "current"),
                         help="compare the total counter and the generated checked slot")
    history.add_argument("--slot-replay", action="store_true",
                         help="show posting accounting on the previous executable")
    history.add_argument("--tally", action="store_true",
                         help="show distinct posting and match counters, plans and queries")
    history.add_argument("--before-tally", action="store_true",
                         help="show the run before posting accounting and the range predicate")
    history.add_argument("--range-compiler", choices=("control", "current"),
                         help="compare the guarded range predicate with the byte result")
    history.add_argument("--range-replay", action="store_true",
                         help="show IN eligibility measurements from the previous executable")
    history.add_argument("--intake", action="store_true",
                         help="show direct IN classification guards, plans and queries")
    history.add_argument("--before-intake", action="store_true",
                         help="show the run before direct IN classification guards")
    history.add_argument("--guarded-compiler", choices=("control", "current"),
                         help="compare the guarded prefix and quotient exports with byte tags")
    history.add_argument("--guarded-replay", action="store_true",
                         help="show request measurements from the previous executable")
    history.add_argument("--request", action="store_true",
                         help="show count request decisions, posting plans and queries")
    history.add_argument("--request-eager", action="store_true",
                         help="show the same request cases with unconditional sort projection")
    history.add_argument("--request-binding", choices=("eager", "lazy"),
                         help="compare the sort field read in alternating request-only runs")
    history.add_argument("--before-request", action="store_true",
                         help="show the run before count request and posting eligibility")
    history.add_argument("--tie-compiler", choices=("control", "current"),
                         help="compare branch and match emission on the same sort fixtures")
    history.add_argument("--tie-replay", action="store_true",
                         help="show the retained sort executable on the same host")
    history.add_argument("--direction", action="store_true",
                         help="show count sort eligibility, tie direction, pages and queries")
    history.add_argument("--before-direction", action="store_true",
                         help="show the run before count sort eligibility and tie direction")
    history.add_argument("--remaining", action="store_true",
                         help="show remaining matches, exhaustion, ranked pages and complete queries")
    history.add_argument("--before-remaining", action="store_true",
                         help="show the run before checked remaining-match accounting")
    history.add_argument("--remaining-rust", choices=("control", "current"),
                         help="compare against the original or checked Rust subtraction")
    history.add_argument("--admission", action="store_true",
                         help="show heap admission, growth, ranked pages and complete queries")
    history.add_argument("--before-admission", action="store_true",
                         help="show the run before native predicates and heap admission")
    history.add_argument("--predicate-compiler", choices=("control", "current"),
                         help="compare native predicates on lowest-count and admission fixtures")
    history.add_argument("--lowest-replay", action="store_true",
                         help="show the rerun of the archived lowest-count executable")
    history.add_argument("--lowest", action="store_true",
                         help="show lowest-count heap decisions, pages and queries")
    history.add_argument("--before-lowest", action="store_true",
                         help="show the run before active counters and lowest-count heaps")
    history.add_argument("--counter-compiler", choices=("control", "current"),
                         help="compare the active counter and all-input step on identical fixtures")
    history.add_argument("--winner", action="store_true",
                         help="show winner decisions, bounded posting walks and ranked queries")
    history.add_argument("--before-winner", action="store_true",
                         help="show the run before winner counting and zero-product elimination")
    history.add_argument("--product-compiler", choices=("control", "current"),
                         help="compare zero-product elimination on identical bounds fixtures")
    history.add_argument("--bounds", action="store_true",
                         help="show posting pairs, whole-collection bounds, ranked pages and queries")
    history.add_argument("--before-bounds", action="store_true",
                         help="show the run before whole-collection bounds and bounded products")
    history.add_argument("--budget-compiler", choices=("control", "current"),
                         help="compare the bounded product optimization on identical cutoff fixtures")
    history.add_argument("--bounds-compiler", choices=("control", "current"),
                         help="compare saturating subtraction on identical whole-collection fixtures")
    history.add_argument("--cutoff", action="store_true",
                         help="show grouped-count cutoffs, posting walks and queries")
    history.add_argument("--cursor", action="store_true",
                         help="show just forward cursor decisions, runs and queries")
    history.add_argument("--words", action="store_true",
                         help="show just classifier word comparisons and their query fixtures")
    history.add_argument("--packed", action="store_true",
                         help="show just packed membership, set construction and grouped queries")
    history.add_argument("--ordered-counts", action="store_true",
                         help="show just ordered runs, ranked posting pages and their components")
    history.add_argument("--baseline", action="store_true",
                         help="show the original scalar byte loop measurements")
    history.add_argument("--before-inline", action="store_true",
                         help="show the C-only library before inline emission")
    history.add_argument("--before-aggregation", action="store_true",
                         help="show the first inline implementation of exact aggregation")
    history.add_argument("--before-ordering", action="store_true",
                         help="show the run before native integer ordering and minimum selection")
    history.add_argument("--before-scaling", action="store_true",
                         help="show the run before checked powers and zero-product elimination")
    history.add_argument("--before-runs", action="store_true",
                         help="show the run before ordered grouped counts and ranked pages")
    history.add_argument("--before-packed", action="store_true",
                         help="show the run before packed membership")
    history.add_argument("--before-words", action="store_true",
                         help="show the run before classifier word comparisons")
    history.add_argument("--before-cursor", action="store_true",
                         help="show the run before cursor decisions and pair optimization")
    history.add_argument("--before-cutoff", action="store_true",
                         help="show the run before grouped-count cutoffs and window ordering")
    history.add_argument("--window-compiler", choices=("control", "current"),
                         help="compare optional tails and bounded lookahead on the same fixtures")
    history.add_argument("--pair-compiler", choices=("control", "current"),
                         help="compare the two-word emitters on identical classifier fixtures")
    history.add_argument("--compiler", choices=("control", "current"),
                         help="compare the ordering emitters at the previous porting milestone")
    history.add_argument("--scaling-compiler", choices=("control", "current"),
                         help="compare code generation for scaling and document costs")
    parser.add_argument("logs", nargs="*", type=Path, help="one cargo test log per run")
    args = parser.parse_args()
    if args.pages:
        return pages(args.pages, args.clock)
    if args.learned == "report":
        return learned(args.clock)
    if args.learned:
        return learned_times(args.learned, args.clock)
    if args.kv_directory:
        return kv_directory(args.kv_directory, args.clock)
    if args.topk:
        return topk(args.topk, args.clock)
    if args.predicate:
        return predicate(args.predicate, args.clock)
    if args.joint:
        return joint(args.joint, args.clock)
    if args.frozen_blocks == "store":
        return frozen_store()
    if args.frozen_blocks:
        return frozen_blocks(args.frozen_blocks, args.clock)
    if args.shipping is not None:
        return shipping(args.shipping, args.clock)
    if args.harness is not None:
        return harness(args.harness)
    if args.harness_full_v6 is not None:
        return harness_full_v6(args.harness_full_v6)
    if args.harness_queries is not None:
        return harness(args.harness_queries, "harness-queries")
    filename, expected = ("results.txt", 148)
    if args.baseline:
        filename, expected = ("baseline.txt", 2)
    elif args.before_inline:
        filename, expected = ("before-inline.txt", 3)
    elif args.before_aggregation:
        filename, expected = ("before-aggregation.txt", 4)
    elif args.before_ordering:
        filename, expected = ("before-ordering.txt", 9)
    elif args.before_scaling:
        filename, expected = ("before-scaling.txt", 9)
    elif args.before_runs:
        filename, expected = ("before-runs.txt", 9)
    elif args.before_packed:
        filename, expected = ("before-packed.txt", 12)
    elif args.before_words:
        filename, expected = ("before-words.txt", 15)
    elif args.before_cursor:
        filename, expected = ("before-cursor.txt", 18)
    elif args.before_cutoff:
        filename, expected = ("before-cutoff.txt", 21)
    elif args.primary_long:
        filename, expected = ("primary-long.txt", 3)
    elif args.primary_replay:
        filename, expected = ("primary-replay.txt", 3)
    elif args.primary_quiet:
        filename, expected = ("primary-quiet.txt", 3)
    elif args.before_primary:
        filename, expected = ("before-primary.txt", 145)
    elif args.leaf_long:
        filename, expected = ("leaf-long.txt", 1)
    elif args.leaf_replay:
        filename, expected = ("leaf-replay.txt", 3)
    elif args.before_leaf:
        filename, expected = ("before-leaf.txt", 142)
    elif args.stored_replay:
        filename, expected = ("stored-replay.txt", 3)
    elif args.before_stored:
        filename, expected = ("before-stored.txt", 139)
    elif args.flag_compiler:
        filename, expected = (f"flag-{args.flag_compiler}.txt", 6)
    elif args.flag_control:
        filename, expected = ("flag-control.txt", 1)
    elif args.conjunct_replay:
        filename, expected = ("conjunct-replay.txt", 3)
    elif args.before_conjunct:
        filename, expected = ("before-conjunct.txt", 136)
    elif args.card_compiler:
        filename, expected = ("card-compiler.txt", 1)
    elif args.card_conjunct_replay:
        filename, expected = ("card-conjunct-replay.txt", 3)
    elif args.card_replay:
        filename, expected = ("card-replay.txt", 3)
    elif args.before_card:
        filename, expected = ("before-card.txt", 133)
    elif args.estimate_replay:
        filename, expected = ("estimate-replay.txt", 3)
    elif args.narrow_compiler:
        filename, expected = ("narrow-compiler.txt", 1)
    elif args.narrow_estimate_replay:
        filename, expected = ("narrow-estimate-replay.txt", 3)
    elif args.before_estimate:
        filename, expected = ("before-estimate.txt", 130)
    elif args.narrow_replay:
        filename, expected = ("narrow-replay.txt", 3)
    elif args.before_narrow:
        filename, expected = ("before-narrow.txt", 127)
    elif args.boolean_replay:
        filename, expected = ("boolean-replay.txt", 3)
    elif args.before_boolean:
        filename, expected = ("before-boolean.txt", 124)
    elif args.fresh_boolean_replay:
        filename, expected = ("fresh-boolean-replay.txt", 1)
    elif args.fresh_masks:
        filename, expected = ("fresh-masks.txt", 1)
    elif args.candidate_replay:
        filename, expected = ("candidate-replay.txt", 3)
    elif args.before_candidate:
        filename, expected = ("before-candidate.txt", 121)
    elif args.fresh_candidate_replay:
        filename, expected = ("fresh-candidate-replay.txt", 1)
    elif args.fresh_short:
        filename, expected = ("fresh-short.txt", 1)
    elif args.row_count_replay:
        filename, expected = ("row-count-replay.txt", 3)
    elif args.row_count_long:
        filename, expected = ("row-count-long.txt", 1)
    elif args.fresh_blocks:
        filename, expected = ("fresh-blocks.txt", 1)
    elif args.fresh_row_replay:
        filename, expected = ("fresh-row-replay.txt", 1)
    elif args.before_row:
        filename, expected = ("before-row.txt", 118)
    elif args.scalar_range_replay:
        filename, expected = ("scalar-range-replay.txt", 3)
    elif args.fresh_replay:
        filename, expected = ("fresh-replay.txt", 1)
    elif args.before_scalar_range:
        filename, expected = ("before-scalar-range.txt", 114)
    elif args.probe_replay:
        filename, expected = ("probe-replay.txt", 3)
    elif args.before_probe:
        filename, expected = ("before-probe.txt", 111)
    elif args.refill_compiler:
        filename, expected = (f"refill-{args.refill_compiler}.txt", 3)
    elif args.refill_replay:
        filename, expected = ("refill-replay.txt", 3)
    elif args.before_refill:
        filename, expected = ("before-refill.txt", 108)
    elif args.coverage_replay:
        filename, expected = ("coverage-replay.txt", 3)
    elif args.before_coverage:
        filename, expected = ("before-coverage.txt", 105)
    elif args.posting_replay:
        filename, expected = ("posting-replay.txt", 3)
    elif args.before_posting:
        filename, expected = ("before-posting.txt", 102)
    elif args.sparse_replay:
        filename, expected = ("sparse-replay.txt", 3)
    elif args.before_sparse:
        filename, expected = ("before-sparse.txt", 99)
    elif args.runpage_replay:
        filename, expected = ("runpage-replay.txt", 4)
    elif args.before_runpage:
        filename, expected = ("before-runpage.txt", 95)
    elif args.ordinal_replay:
        filename, expected = ("ordinal-replay.txt", 4)
    elif args.before_ordinal:
        filename, expected = ("before-ordinal.txt", 91)
    elif args.totals_replay:
        filename, expected = ("totals-replay.txt", 5)
    elif args.before_totals:
        filename, expected = ("before-totals.txt", 86)
    elif args.sample_replay:
        filename, expected = ("sample-replay.txt", 3)
    elif args.before_sample:
        filename, expected = ("before-sample.txt", 83)
    elif args.schedule_replay:
        filename, expected = ("schedule-replay.txt", 3)
    elif args.schedule_control:
        filename, expected = ("schedule-control.txt", 3)
    elif args.schedule_selector:
        filename, expected = ("schedule-selector.txt", 3)
    elif args.before_schedule:
        filename, expected = ("before-schedule.txt", 80)
    elif args.before_matched:
        filename, expected = ("before-matched.txt", 74)
    elif args.matched_compiler:
        filename, expected = (f"matched-{args.matched_compiler}.txt", 5)
    elif args.medium_compiler:
        filename, expected = (f"medium-{args.medium_compiler}.txt", 1)
    elif args.equal_scan:
        filename, expected = (f"equal-scan-{args.equal_scan}.txt", 1)
    elif args.first_scan:
        filename, expected = (f"first-scan-{args.first_scan}.txt", 1)
    elif args.offset_scan:
        filename, expected = (f"offset-scan-{args.offset_scan}.txt", 3)
    elif args.before_short:
        filename, expected = ("before-short.txt", 70)
    elif args.short_compiler:
        filename, expected = (f"short-{args.short_compiler}.txt", 3)
    elif args.equal_compiler:
        filename, expected = (f"equal-{args.equal_compiler}.txt", 1)
    elif args.walk_compiler:
        filename, expected = (f"walk-{args.walk_compiler}.txt", 3)
    elif args.early_compiler:
        filename, expected = (f"early-{args.early_compiler}.txt", 1)
    elif args.before_tiny:
        filename, expected = ("before-tiny.txt", 66)
    elif args.tiny_compiler:
        filename, expected = (f"tiny-{args.tiny_compiler}.txt", 3)
    elif args.first_compiler:
        filename, expected = (f"first-{args.first_compiler}.txt", 1)
    elif args.mismatch_compiler:
        filename, expected = (f"mismatch-{args.mismatch_compiler}.txt", 3)
    elif args.before_eligibility:
        filename, expected = ("before-eligibility.txt", 63)
    elif args.scan_compiler:
        filename, expected = (f"scan-{args.scan_compiler}.txt", 3)
    elif args.sum_compiler:
        filename, expected = (f"sum-{args.sum_compiler}.txt", 3)
    elif args.eligibility_compiler:
        filename, expected = (f"eligibility-{args.eligibility_compiler}.txt", 3)
    elif args.before_offset:
        filename, expected = ("before-offset.txt", 60)
    elif args.offset_compiler:
        filename, expected = (f"offset-{args.offset_compiler}.txt", 3)
    elif args.fold_compiler:
        filename, expected = (f"fold-{args.fold_compiler}.txt", 3)
    elif args.prefix_compiler:
        filename, expected = (f"prefix-{args.prefix_compiler}.txt", 3)
    elif args.prefix_plans:
        filename, expected = (f"prefix-plans-{args.prefix_plans}.txt", 1)
    elif args.before_residual:
        filename, expected = ("before-residual.txt", 57)
    elif args.selector:
        filename, expected = (f"selector-{args.selector}.txt", 3)
    elif args.classifier_compiler:
        filename, expected = (f"classifier-{args.classifier_compiler}.txt", 3)
    elif args.order_compiler:
        filename, expected = (f"order-{args.order_compiler}.txt", 3)
    elif args.optional_compiler:
        filename, expected = (f"optional-{args.optional_compiler}.txt", 3)
    elif args.optional_repeat:
        filename, expected = (f"optional-repeat-{args.optional_repeat}.txt", 1)
    elif args.bins_suffix:
        filename, expected = (f"bins-suffix-{args.bins_suffix}.txt", 3)
    elif args.before_bins:
        filename, expected = ("before-bins.txt", 54)
    elif args.carry_compiler:
        filename, expected = (f"carry-{args.carry_compiler}.txt", 3)
    elif args.carry_replay:
        filename, expected = ("carry-replay.txt", 3)
    elif args.before_histogram:
        filename, expected = ("before-histogram.txt", 51)
    elif args.slot_compiler:
        filename, expected = (f"slot-{args.slot_compiler}.txt", 3)
    elif args.slot_replay:
        filename, expected = ("slot-replay.txt", 3)
    elif args.before_tally:
        filename, expected = ("before-tally.txt", 48)
    elif args.range_compiler:
        filename, expected = (f"range-{args.range_compiler}.txt", 3)
    elif args.range_replay:
        filename, expected = ("range-replay.txt", 3)
    elif args.before_intake:
        filename, expected = ("before-intake.txt", 45)
    elif args.guarded_compiler:
        filename, expected = (f"guarded-{args.guarded_compiler}.txt", 3)
    elif args.guarded_replay:
        filename, expected = ("guarded-replay.txt", 3)
    elif args.before_request:
        filename, expected = ("before-request.txt", 42)
    elif args.request_eager:
        filename, expected = ("request-eager.txt", 45)
    elif args.request_binding:
        filename, expected = (f"binding-{args.request_binding}.txt", 3)
    elif args.tie_compiler:
        filename, expected = (f"tie-{args.tie_compiler}.txt", 3)
    elif args.tie_replay:
        filename, expected = ("tie-replay.txt", 3)
    elif args.before_direction:
        filename, expected = ("before-direction.txt", 39)
    elif args.before_remaining:
        filename, expected = ("before-remaining.txt", 36)
    elif args.remaining_rust:
        filename, expected = (f"remaining-{args.remaining_rust}.txt", 3)
    elif args.before_admission:
        filename, expected = ("before-admission.txt", 33)
    elif args.predicate_compiler:
        filename, expected = (f"predicate-{args.predicate_compiler}.txt", 6)
    elif args.lowest_replay:
        filename, expected = ("lowest-replay.txt", 3)
    elif args.before_lowest:
        filename, expected = ("before-lowest.txt", 30)
    elif args.counter_compiler:
        filename, expected = (f"counter-{args.counter_compiler}.txt", 3)
    elif args.before_winner:
        filename, expected = ("before-winner.txt", 27)
    elif args.product_compiler:
        filename, expected = (f"product-{args.product_compiler}.txt", 3)
    elif args.before_bounds:
        filename, expected = ("before-bounds.txt", 24)
    elif args.budget_compiler:
        filename, expected = (f"budget-{args.budget_compiler}.txt", 3)
    elif args.bounds_compiler:
        filename, expected = (f"bounds-{args.bounds_compiler}.txt", 3)
    elif args.window_compiler:
        filename, expected = (f"window-{args.window_compiler}.txt", 6)
    elif args.pair_compiler:
        filename, expected = (f"pair-{args.pair_compiler}.txt", 3)
    elif args.compiler:
        filename, expected = (f"compiler-{args.compiler}.txt", 3)
    elif args.scaling_compiler:
        filename, expected = (f"scaling-{args.scaling_compiler}.txt", 2)
    focused = any((args.ordered_counts, args.packed, args.words, args.cursor, args.cutoff,
                   args.bounds, args.winner, args.lowest, args.admission, args.remaining,
                   args.direction, args.request, args.intake, args.tally, args.histogram, args.bins,
                   args.residual, args.offset, args.eligibility, args.tiny, args.first,
                   args.short, args.equal, args.medium, args.matched, args.schedule, args.sample,
                   args.totals, args.ordinal, args.runpage, args.sparse, args.posting,
                   args.coverage, args.refill, args.probe, args.scalar_range, args.fresh, args.row_count,
                   args.candidate, args.boolean, args.narrow, args.estimate, args.card, args.conjunct,
                   args.stored, args.leaf, args.primary))
    runs = []
    for path in args.logs:
        log = path.read_text()
        allowed = (1 if args.first or args.equal or args.medium or args.fresh else 3, expected) if focused else (expected,)
        if args.matched or args.totals:
            allowed = (5, expected)
        if args.ordinal or args.runpage:
            allowed = (4, expected)
        if args.lowest or args.admission:
            allowed = (3, 6, expected)
        if not any(f"test result: ok. {n} passed; 0 failed" in log for n in allowed):
            raise ValueError(f"Expected {' or '.join(map(str, allowed))} successful benchmarks in {path}")
        runs.append(parse(log))
    if not runs:
        saved = Path(__file__).with_name(filename).read_text()
        runs = [parse(run) for run in re.split(r"^RUN \d+\n", saved, flags=re.M) if run.strip()]
    if args.ordered_counts:
        runs = [ordered_counts(run) for run in runs]
    if args.packed:
        runs = [packed(run) for run in runs]
    if args.words or args.pair_compiler or args.order_compiler:
        runs = [words(run, include_short=not args.pair_compiler) for run in runs]
    if args.window_compiler:
        runs = [words(run) | cursor(run) for run in runs]
    if args.predicate_compiler:
        runs = [admission(run) | lowest(run) for run in runs]
    if args.remaining or args.remaining_rust:
        runs = [remaining(run, include_invalid=args.remaining_rust != "control") for run in runs]
    if args.primary or args.primary_replay or args.primary_long or args.primary_quiet:
        runs = [primary(run) for run in runs]
    if args.primary_long:
        batches = {"walk": {4096, 256}, "query": {64, 256}, "scalar": {2097152}}
        for run in runs:
            for name, row in run.items():
                kind = next((k for k in ("walk", "query") if f"_{k}_" in name), "scalar")
                if row["ops_per_batch"] not in batches[kind]:
                    raise ValueError(f"Expected a longer sample for {name}")
    if args.leaf or args.leaf_replay:
        runs = [leaf(run) for run in runs]
    if args.leaf_long:
        runs = [leaf(run, walks_only=True) for run in runs]
        if any(row["ops_per_batch"] != 4096 for run in runs for row in run.values()):
            raise ValueError("Expected 4096 stored leaf walks per sample")
    if args.stored or args.stored_replay:
        runs = [stored(run) for run in runs]
    if args.flag_compiler:
        runs = [card(run) | conjunct(run) for run in runs]
    if args.flag_control:
        runs = [flag_control(run) for run in runs]
    if args.conjunct or args.conjunct_replay:
        runs = [conjunct(run) for run in runs]
    if args.card_compiler:
        runs = [card_compiler(run) for run in runs]
    if args.card or args.card_replay or args.card_conjunct_replay:
        runs = [card(run) for run in runs]
    if args.estimate or args.estimate_replay:
        runs = [estimate(run) for run in runs]
    if args.narrow_compiler:
        runs = [narrow_compiler(run) for run in runs]
    if args.narrow or args.narrow_replay or args.narrow_estimate_replay:
        runs = [narrow(run) for run in runs]
    if args.boolean or args.boolean_replay:
        runs = [boolean(run) for run in runs]
    if args.candidate or args.candidate_replay:
        runs = [candidate(run) for run in runs]
    if args.row_count_long:
        runs = [row_count(run, queries_only=True) for run in runs]
        if any(row["ops_per_batch"] != 256 for run in runs for row in run.values()):
            raise ValueError("Expected 256 resident queries per sample")
    if args.fresh_blocks or args.fresh_short or args.fresh_masks:
        names = {f"{mode}_{n}" for mode in ("previous", "current", "checked")
                 for n in (2, 4, 5, 7, 8, 16, 32, 33, 47, 63, 64, 65, 96, 128)}
        names.update(("single_checked", "single_raw"))
        if args.fresh_short or args.fresh_masks:
            names.update(f"portable_{n}" for n in (2, 4, 5, 7, 8, 16, 32, 33, 47, 63, 64, 65, 96, 128))
            names.update(f"short_{n}_{shape}" for n in (2, 4)
                         for shape in ("first", "near", "last", "past", "one", "wide", "overflow"))
        if args.fresh_masks:
            names.update(f"low_{n}_{shape}" for n in (2, 4)
                         for shape in ("mixed", "first", "near", "last", "past", "one", "wide", "overflow"))
        runs = [select(run, names, "slot block schedules") for run in runs]
    if args.row_count or args.row_count_replay:
        runs = [row_count(run) for run in runs]
    if args.scalar_range or args.scalar_range_replay:
        runs = [scalar_range(run) for run in runs]
    if any((args.fresh, args.fresh_replay, args.fresh_row_replay, args.fresh_candidate_replay,
            args.fresh_boolean_replay)):
        runs = [fresh(run) for run in runs]
    if args.probe or args.probe_replay:
        runs = [probe(run) for run in runs]
    if args.refill or args.refill_replay or args.refill_compiler:
        runs = [refill(run, checked=not args.refill_replay) for run in runs]
    if args.coverage or args.coverage_replay:
        runs = [coverage(run) for run in runs]
    if args.posting or args.posting_replay:
        runs = [posting(run) for run in runs]
    if args.sparse or args.sparse_replay:
        runs = [sparse(run) for run in runs]
    if args.runpage or args.runpage_replay:
        runs = [runpage(run) for run in runs]
    if args.ordinal or args.ordinal_replay:
        runs = [ordinal(run) for run in runs]
    if args.totals or args.totals_replay:
        runs = [totals(run) for run in runs]
    if args.sample or args.sample_replay:
        runs = [sample(run) for run in runs]
    if args.schedule or args.schedule_replay or args.schedule_control or args.schedule_selector:
        runs = [schedule(run) for run in runs]
    if args.matched or args.matched_compiler:
        runs = [matched(run) for run in runs]
    if args.medium or args.medium_compiler:
        runs = [medium(run) for run in runs]
    if args.equal or args.equal_compiler or args.equal_scan:
        runs = [equal(run) for run in runs]
    if args.short or args.short_compiler:
        runs = [short(run) for run in runs]
    if args.first or args.first_compiler or args.early_compiler or args.first_scan:
        runs = [first(run) for run in runs]
    if args.tiny or args.tiny_compiler:
        runs = [tiny(run) for run in runs]
    if args.eligibility or args.eligibility_compiler:
        runs = [eligibility(run) for run in runs]
    if (args.offset or args.offset_compiler or args.scan_compiler or args.mismatch_compiler
            or args.walk_compiler or args.offset_scan):
        runs = [offset(run) for run in runs]
    if (args.residual or args.optional_compiler or args.optional_repeat
            or args.fold_compiler or args.sum_compiler):
        runs = [residual(run, scalars_only=bool(args.optional_repeat)) for run in runs]
    if args.bins or args.bins_suffix or args.selector or args.classifier_compiler or args.prefix_compiler:
        runs = [bins(run) for run in runs]
    if args.prefix_plans:
        runs = [bins(run, plans_only=True) for run in runs]
    if args.histogram or args.carry_compiler or args.carry_replay:
        runs = [histogram(run) for run in runs]
    if args.tally or args.slot_compiler or args.slot_replay:
        prepared = args.slot_compiler != "control" and not args.slot_replay
        runs = [tally(run, prepared) for run in runs]
    if args.intake or args.range_compiler or args.range_replay:
        runs = [intake(run) for run in runs]
    if (args.request or args.request_eager or args.request_binding
            or args.guarded_compiler or args.guarded_replay):
        runs = [request(run) for run in runs]
    if args.direction or args.tie_compiler or args.tie_replay:
        runs = [direction(run) for run in runs]
    if args.admission:
        runs = [admission(run) for run in runs]
    if args.lowest or args.lowest_replay:
        runs = [lowest(run) for run in runs]
    if args.winner or args.counter_compiler:
        runs = [winner(run) for run in runs]
    if args.bounds or args.bounds_compiler or args.product_compiler:
        runs = [bounds(run) for run in runs]
    if args.cutoff or args.budget_compiler:
        runs = [cutoffs(run) for run in runs]
    if args.cursor:
        runs = [cursor(run) for run in runs]
    if not runs or any(run.keys() != runs[0].keys() for run in runs):
        raise ValueError("Missing or mismatched benchmark cases")
    # A truncated single log, or the same omission in every run, also
    # passes the cross-run check. Check the new family by name as well.
    if filename == "results.txt" and not focused:
        if len(runs[0]) != 4150:
            raise ValueError(f"Incomplete benchmark suite: got {len(runs[0])} of 4150 cases")
        residual(runs[0])
        offset(runs[0])
        eligibility(runs[0])
        tiny(runs[0])
        first(runs[0])
        equal(runs[0])
        short(runs[0])
        medium(runs[0])
        matched(runs[0])
        schedule(runs[0])
        sample(runs[0])
        totals(runs[0])
        ordinal(runs[0])
        runpage(runs[0])
        sparse(runs[0])
        posting(runs[0])
        coverage(runs[0])
        refill(runs[0])
        probe(runs[0])
        scalar_range(runs[0])
        fresh(runs[0])
        row_count(runs[0])
        candidate(runs[0])
        boolean(runs[0])
        narrow(runs[0])
        estimate(runs[0])
        card(runs[0])
        conjunct(runs[0])
        stored(runs[0])
        leaf(runs[0])
        primary(runs[0])
    if args.before_primary and len(runs[0]) != 3735:
        raise ValueError("Expected the 3735 cases before primary directory decisions")
    if args.before_leaf and len(runs[0]) != 3565:
        raise ValueError("Expected the 3565 cases before stored leaf decisions")
    if args.before_stored and len(runs[0]) != 3456:
        raise ValueError("Expected the 3456 cases before stored candidates")
    if args.before_conjunct and len(runs[0]) != 3312:
        raise ValueError("Expected the 3312 cases before conjunct ordering")
    if args.before_card and len(runs[0]) != 3096:
        raise ValueError("Expected the 3096 cases before cardinality decisions")
    if args.before_estimate and len(runs[0]) != 2934:
        raise ValueError("Expected the 2934 cases before range estimation")
    if args.before_narrow and len(runs[0]) != 2842:
        raise ValueError("Expected the 2842 cases before narrow range selection")
    if args.before_boolean and len(runs[0]) != 2642:
        raise ValueError("Expected the 2642 cases before Boolean candidate selection")
    if args.before_candidate and len(runs[0]) != 2512:
        raise ValueError("Expected the 2512 cases before field candidate decisions")
    if args.before_row and len(runs[0]) != 2296:
        raise ValueError("Expected the 2296 cases before batched row counting")
    if args.before_scalar_range and len(runs[0]) != 2118:
        raise ValueError("Expected the 2118 cases before scalar range accounting")
    if args.before_probe and len(runs[0]) != 2029:
        raise ValueError("Expected the 2029 cases before range intersections")
    if args.before_refill and len(runs[0]) != 1964:
        raise ValueError("Expected the 1964 cases before posting page refills")
    if args.before_coverage and len(runs[0]) != 1864:
        raise ValueError("Expected the 1864 cases before grouped posting coverage")
    if args.before_posting and len(runs[0]) != 1746:
        raise ValueError("Expected the 1746 cases before grouped posting eligibility")
    if args.before_sparse and len(runs[0]) != 1620:
        raise ValueError("Expected the 1620 cases before sparse posting eligibility")
    if args.before_runpage and len(runs[0]) != 1548:
        raise ValueError("Expected the 1548 cases before ordered ID page admission")
    if args.before_ordinal and len(runs[0]) != 1468:
        raise ValueError("Expected the 1468 cases before deferred ordinal selection")
    if args.before_totals and len(runs[0]) != 1396:
        raise ValueError("Expected the 1396 cases before posting count accumulation")
    if args.before_sample and len(runs[0]) != 1344:
        raise ValueError("Expected the 1344 cases before eight-seed sampling")
    if args.before_schedule and len(runs[0]) != 1278:
        raise ValueError("Expected the 1278 cases before probe scheduling")
    if args.before_matched and len(runs[0]) != 1190:
        raise ValueError("Expected the 1190 cases before matched-ID accounting")
    if args.before_short and len(runs[0]) != 1122:
        raise ValueError("Expected the 1122 cases before short ID width checks")
    if args.before_tiny and len(runs[0]) != 1054:
        raise ValueError("Expected the 1054 cases before tiny ID decisions")
    if args.before_eligibility and len(runs[0]) != 1006:
        raise ValueError("Expected the 1006 cases before per-key word eligibility")
    if args.before_offset and len(runs[0]) != 914:
        raise ValueError("Expected the 914 cases before shared interval offsets")
    if args.before_residual and len(runs[0]) != 844:
        raise ValueError("Expected the 844 cases before residual lookup")
    print(f"| Operation | Rust {args.clock} ns | Makoto {args.clock} ns | Paired Rust / Makoto |")
    print("| --- | ---: | ---: | ---: |")
    for name in runs[0]:
        samples = [run[name] for run in runs]
        if len({(x["pairs"], x["ops_per_batch"]) for x in samples}) != 1:
            raise ValueError(f"Batch parameters changed for {name}")
        rust, makoto, ratio = (
            median(sample[f"{args.clock}_{key}"] for sample in samples)
            for key in ("rust_ns", "makoto_ns", "ratio")
        )
        print(f"| {name} | {rust:,.2f} | {makoto:,.2f} | {ratio:.3f} |")


if __name__ == "__main__":
    main()
