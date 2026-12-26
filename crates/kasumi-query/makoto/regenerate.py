#!/usr/bin/env python3
"""Check a Makoto package and compare its generated sources with the vendored files."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
ABI = {"lower": 2, "upper": 2, "span": 2, "overlap": 4, "distance": 3, "outlier": 3, "merge_cost": 4}


def package(src, dst):
    dst.mkdir()
    shutil.copy(src / "Kamotsu.toml", dst)
    shutil.copytree(src / "src", dst / "src")
    dependencies = tomllib.loads((src / "Kamotsu.toml").read_text()).get("dependencies", {})
    for name in dependencies:
        library(dst.parent / name)


def library(dst):
    """Copy a sibling package under the name its dependents import."""
    if not dst.exists():
        dst.mkdir()
        manifest = (HERE / dst.name / "Kamotsu.toml").read_text()
        if manifest.count('name = "kasumi"') != 1:
            raise SystemExit(f"Unexpected package name in {dst.name}.")
        (dst / "Kamotsu.toml").write_text(manifest.replace('name = "kasumi"', f'name = "{dst.name}"'))
        shutil.copytree(HERE / dst.name / "src", dst / "src")


def reject_mutation(kamotsu, fitted, item, before, after, goal):
    module = item.split("::")[0]
    # Keep mutations of the same function independent in the disposable workspace.
    broken = Path(tempfile.mkdtemp(dir=fitted.parent)) / ("broken-" + item.replace("::", "-"))
    package(fitted, broken)
    path = broken / "src" / f"{module}.mkt"
    original = path.read_text()
    if original.count(before) != 1:
        raise SystemExit(f"Expected one mutation site for {item}.")
    path.write_text(original.replace(before, after))
    check = subprocess.run(
        [kamotsu, "--package", broken, "check"], capture_output=True, text=True
    )
    diagnostic = check.stdout + check.stderr
    if check.returncode != 1 or not any(
        f"{item}#" in line and goal in line for line in diagnostic.splitlines()
    ):
        raise SystemExit(f"Expected rejection of changed {item}.\n{diagnostic}")
    print(f"Negative control passed. The changed {item} failed its {goal} check.")


def learn_model(kamotsu, work, fitted):
    teacher = work / "teacher"
    package(HERE, teacher)
    subprocess.run([kamotsu, "--package", teacher, "fmt", "--check"], check=True)
    subprocess.run(
        [kamotsu, "--package", teacher, "learn",
         "--item", "model::gap", "--as", "model::span", "--architecture", "relu",
         "--samples", "256", "--selection", "static", "--max-error", "0",
         "--out", fitted],
        check=True,
    )
    report = json.loads((fitted / "learn.json").read_text())
    if report["proof"]["assumptions"] != 0 or report["validation"]["exact"] != 256:
        raise SystemExit("Expected an empty assumption ledger and 256 exact examples.")
    reject_mutation(kamotsu, fitted, "model::overlap", "hi < query_lo",
                    "hi <= query_lo", "postcondition")


def prepare_tuples(kamotsu, fitted):
    package(HERE / "tuples", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    reject_mutation(kamotsu, fitted, "tuple::inclusive", "if lower == 0",
                    "if lower != 0", "postcondition")
    reject_mutation(kamotsu, fitted, "tuple::part", "out[pos] = 255;",
                    "out[pos] = 254;", "invariant_preserved")


def prepare_decimal(kamotsu, fitted):
    package(HERE / "decimal", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    reject_mutation(kamotsu, fitted, "decimal::short_parts", "scale = 0;",
                    "scale = 1;", "postcondition")
    reject_mutation(kamotsu, fitted, "decimal::limits", "if text.len() > 256 {",
                    "if text.len() >= 256 {", "postcondition")


def prepare_exact(kamotsu, fitted):
    package(HERE / "exact", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    reject_mutation(kamotsu, fitted, "exact::checked_sum", "out = a + b;",
                    "out = a;", "postcondition")


def prepare_rank(kamotsu, fitted):
    package(HERE / "rank", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    reject_mutation(kamotsu, fitted, "rank::score", "2147483647 - left",
                    "left", "postcondition")
    for before, after in [
        ("if i < b.len() {\n        return 0;", "if i < b.len() {\n        return 2;"),
        ("if a[i] < b[i] {\n            return 0;", "if a[i] < b[i] {\n            return 2;"),
        ("if a[i] > b[i] {\n            return 2;", "if a[i] > b[i] {\n            return 0;"),
    ]:
        reject_mutation(kamotsu, fitted, "rank::id", before, after, "postcondition")


def prepare_cost(kamotsu, fitted):
    package(HERE / "cost", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    reject_mutation(kamotsu, fitted, "cost::packed", "n < 1024",
                    "n < 1023", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::decision", "upper <= cutoff",
                    "upper < cutoff", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::alternative", "classify < upper",
                    "classify <= upper", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::classification", "values > 8 ||",
                    "values >= 8 ||", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::allowance", "if cost <= cutoff",
                    "if cost < cutoff", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::endpoint", "if width <= 16",
                    "if width <= 17", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::lookup", "&& hi == first",
                    "&& lo == first", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::short_key", "length >= 8",
                    "length >= 7", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::bins", "(distinct + 1) / 2",
                    "distinct / 2", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::record", "ordinal < 64) || count > 1",
                    "ordinal <= 64) || count > 1", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::pending", "count - 1",
                    "count", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::count_key", "u64::MAX - count",
                    "count", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::priority", "u8::MAX - ordinal",
                    "ordinal", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::frontier", "remaining <= cutoff",
                    "remaining < cutoff", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::rankable", "bound <= budget",
                    "bound < budget", "postcondition")
    reject_mutation(kamotsu, fitted, "cost::prefix", "cap < limit",
                    "cap <= limit", "postcondition")


def prepare_packed(kamotsu, fitted):
    package(HERE / "packed", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("compact", "low >> 4", "low >> 3"),
        ("high", "0xf0f0_f0f0_f0f0_f0f0", "0xf0f0_f0f0_f0f0_f000"),
        ("words", "n > 131072", "n >= 131072"),
        ("words", "n > candidates", "n >= candidates"),
        ("layout", "expected != high(hi)", "expected == high(hi)"),
        ("offset", "high(word) != shape", "high(word) == shape"),
        ("mask", "position % 64", "position % 63"),
        ("mark", "bits | mask", "bits ^ mask"),
        ("member", "mask(position) != 0", "mask(position) == 0"),
    ]:
        reject_mutation(kamotsu, fitted, f"packed::{name}", before, after, "postcondition")


def prepare_words(kamotsu, fitted):
    package(HERE / "words", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("join", "<< 32", "<< 31"),
        ("word", "left < right", "left <= right"),
        ("word", "left == right { 1 }", "left != right { 1 }"),
        ("pair", "word(tail, end)", "word(end, tail)"),
        ("pair", "word(left, right)", "word(right, left)"),
    ]:
        reject_mutation(kamotsu, fitted, f"words::{name}", before, after, "postcondition")


def prepare_cursor(kamotsu, fitted):
    package(HERE / "cursor", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("eligible", "total >= 64", "total > 64"),
        ("posting", "total > 1152921504606846975", "total >= 1152921504606846975"),
        ("posting", "length <= 16 * total", "length < 16 * total"),
        ("lookahead", "2 * (1 +", "2 * (0 +"),
        ("lookahead", "length == 0", "length <= 1"),
        ("lookahead", "gap >= 16", "gap >= 15"),
        ("pair", "left >= 64", "left > 64"),
        ("pair", "right >= 64", "right > 64"),
    ]:
        reject_mutation(kamotsu, fitted, f"cursor::{name}", before, after, "postcondition")


def prepare_cutoff(kamotsu, fitted):
    package(HERE / "cutoff", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("eligible", "distinct >= 2", "distinct > 2"),
        ("eligible", "matched <= universe", "matched < universe"),
        ("remaining", "documents < upper", "documents <= upper"),
        ("remaining", "upper - 1", "upper"),
        ("remaining", "limit - setup", "limit"),
        ("budget", "distinct > 8", "distinct > 9"),
        ("budget", "values > 8", "values > 9"),
        ("plus", "return u64::MAX;", "return a;"),
        ("step", "total > cutoff", "total >= cutoff"),
        ("step", "plus(cost, next)", "plus(cost, 0)"),
    ]:
        reject_mutation(kamotsu, fitted, f"cutoff::{name}", before, after, "postcondition")


def prepare_bounds(kamotsu, fitted):
    package(HERE / "bounds", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("choose", "if n == 0 {\n        return 0;", "if n == 0 {\n        return 1;"),
        ("pairs", "high = 0;", "high = 1;"),
        ("floor_sub", "a - b", "a"),
        ("ceiling", "else { size + 1 }", "else { size }"),
        ("whole", "upper = maximum;", "upper = 0;"),
    ]:
        reject_mutation(kamotsu, fitted, f"bounds::{name}", before, after, "postcondition")


def prepare_winner(kamotsu, fitted):
    package(HERE / "winner", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for before, after, goal in [
        ("length != best", "length == best", "postcondition"),
        ("winners >= limit", "winners > limit", "overflow"),
        ("next = winners;", "next = 0;", "postcondition"),
        ("next = winners + 1;", "next = winners;", "postcondition"),
        ("next == limit", "winners == limit", "postcondition"),
        ("return 0;", "return 1;", "postcondition"),
    ]:
        reject_mutation(kamotsu, fitted, "winner::step", before, after, goal)


def prepare_lowest(kamotsu, fitted):
    package(HERE / "lowest", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("stop", "cutoff == 1", "cutoff <= 1"),
        ("stop", "cutoff == 1", "cutoff == 2"),
        ("replace", "count < cutoff", "count <= cutoff"),
        ("replace", "count < cutoff", "count > cutoff"),
        ("replace", "count < cutoff { 1 }", "count < cutoff { 2 }"),
    ]:
        reject_mutation(kamotsu, fitted, f"lowest::{name}", before, after, "postcondition")


def prepare_admission(kamotsu, fitted):
    package(HERE / "admission", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("admit", "count == 0", "count == 1"),
        ("admit", "used < limit", "used <= limit"),
        ("admit", "else { 2 }", "else { 0 }"),
        ("grow", "return 1;", "return 0;"),
        ("grow", "return limit;", "return slots;"),
        ("grow", "slots * 2", "slots"),
    ]:
        reject_mutation(kamotsu, fitted, f"admission::{name}", before, after, "postcondition")


def prepare_remaining(kamotsu, fitted):
    package(HERE / "remaining", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("empty", "left == 0", "left == 1"),
        ("empty", "else { 0 }", "else { 2 }"),
        ("consume", "count > left", "count >= left"),
        ("consume", "next = left;", "next = count;"),
        ("consume", "return 0;", "return 1;"),
        ("consume", "left - count", "left"),
    ]:
        reject_mutation(kamotsu, fitted, f"remaining::{name}", before, after, "postcondition")


def prepare_direction(kamotsu, fitted):
    package(HERE / "direction", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("lead", "kind != 2", "kind == 2"),
        ("lead", "kind != 2", "kind == 1"),
        ("lead", "if descending == 1", "if descending == 0"),
        ("tie", "if kind == 2", "if kind == 1"),
        ("tie", "kind == 1 && descending", "kind == 0 && descending"),
        ("tie", "&& descending == 1", "&& descending == 0"),
    ]:
        reject_mutation(kamotsu, fitted, f"direction::{name}", before, after, "postcondition")


def prepare_offset(kamotsu, fitted):
    package(HERE / "offset", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("reserve", "width < 8", "width <= 8"),
        ("reserve", "width - 8", "width - 7"),
        ("required", "shared < 8", "shared < 7"),
        ("bound", "shared < width", "shared > width"),
        ("enough", "shared >= required", "shared > required"),
        ("common", "return i;", "return 0;"),
        ("common", "a[i] != b[i]", "a[i] == b[i]"),
    ]:
        reject_mutation(kamotsu, fitted, f"offset::{name}", before, after, "postcondition")


def prepare_eligibility(kamotsu, fitted):
    package(HERE / "eligibility", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("exact", "width == expected", "width >= expected"),
        ("exact", "width == expected", "width <= expected"),
        ("fits", "width - offset >= 8", "width - offset > 8"),
        ("fits", "width - offset >= 8", "width - offset >= 7"),
        ("fits", "offset <= width", "offset == width"),
    ]:
        reject_mutation(kamotsu, fitted, f"eligibility::{name}", before, after, "postcondition")


def prepare_tiny(kamotsu, fitted):
    package(HERE / "tiny", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("admit", "width <= 7", "width < 7"),
        ("admit", "width <= 7", "width <= 8"),
        ("fixed", "width == expected", "width <= expected"),
        ("fixed", "owner == expected", "owner != expected"),
        ("fixed", "&&", "||"),
    ]:
        reject_mutation(kamotsu, fitted, f"tiny::{name}", before, after, "postcondition")


def prepare_schedule(kamotsu, fitted):
    package(HERE / "schedule", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("probe", "opportunity != 0", "opportunity == 0"),
        ("probe", "opportunity -% 1", "opportunity -% 2"),
        ("probe", "opportunity &", "opportunity |"),
        ("seed", "tail +% 1", "tail"),
        ("seed", "tail +% 1", "tail +% 2"),
        ("advance", "run != 1", "run == 1"),
        ("advance", "return 1;", "return opportunity;"),
        ("advance", "{ opportunity }", "{ 1 }"),
        ("advance", "opportunity + 1", "opportunity"),
    ]:
        reject_mutation(kamotsu, fitted, f"schedule::{name}", before, after, "postcondition")


def prepare_sample(kamotsu, fitted):
    package(HERE / "sample", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("start", "matched > 8", "matched >= 8"),
        ("start", "matched > 8", "matched > 9"),
        ("record", "run > 1", "run >= 1"),
        ("record", "run > 1", "run > 2"),
        ("record", "len >= 8", "len > 8"),
        ("record", "len + 1", "len"),
        ("full", "len == 8", "len >= 8"),
        ("full", "len == 8", "len == 7"),
    ]:
        reject_mutation(kamotsu, fitted, f"sample::{name}", before, after, "postcondition")


def prepare_posting(kamotsu, fitted):
    package(HERE / "posting", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("bounded", "matches >= 2", "matches > 2"),
        ("bounded", "matches >= 2", "matches >= 1"),
        ("bounded", "matches <= universe / 2", "matches < universe / 2"),
        ("bounded", "universe / 2", "universe"),
        ("repeated", "entries != universe", "entries == universe"),
        ("repeated", "entries != universe", "entries < universe"),
        ("scalar", "kind < 4", "kind <= 4"),
        ("scalar", "kind < 4", "kind < 3"),
        ("scalar", "kind < 4", "kind != 4"),
        ("covers", "rows == matches", "rows <= matches"),
        ("covers", "rows == matches", "rows >= matches"),
        ("covers", "rows == matches", "rows != matches"),
        ("too_many", "count > matches / 2", "count >= matches / 2"),
        ("too_many", "count > matches / 2", "count > matches"),
        ("too_many", "count > matches / 2", "count > matches / 3"),
        ("full", "slot + 1 == capacity", "slot + 1 < capacity"),
        ("full", "slot + 1 == capacity", "slot + 1 <= capacity"),
        ("full", "slot + 1 == capacity", "slot == capacity"),
        ("resume", "order == 0", "order <= 1"),
        ("resume", "order == 0", "order == 1"),
        ("resume", "order == 0", "order != 0"),
        ("nonempty", "matches != 0", "matches == 0"),
        ("nonempty", "matches != 0", "matches > 1"),
        ("nonempty", "matches != 0", "matches != 1"),
        ("smaller", "other <= matches", "other < matches"),
        ("smaller", "other <= matches", "other == matches"),
        ("smaller", "other <= matches", "other >= matches"),
        ("visit", "visited < cap", "visited <= cap"),
        ("visit", "visited < cap", "visited == cap"),
        ("visit", "visited < cap", "visited != cap"),
        ("rows", "return u64::MAX;", "return total;"),
        ("rows", "total + length", "total"),
        ("rows", "total + length", "length"),
        ("values", "rows(total, 1)", "rows(total, 0)"),
        ("values", "rows(total, 1)", "rows(total, 2)"),
        ("over", "total > cap", "total >= cap"),
        ("over", "total > cap", "total < cap"),
        ("over", "total > cap", "total != cap"),
        ("batch", "visited < 32", "visited <= 32"),
        ("batch", "visited < 32", "visited < 31"),
        ("batch", "visited < 32", "visited == 32"),
        ("route", "upper == 1", "upper != 0"),
        ("route", "upper == 1", "lower == 1"),
        ("route", "if lower == 1 { 2 }", "if lower == 1 { 1 }"),
        ("edge", "visited < 8", "visited <= 8"),
        ("edge", "visited < 8", "visited < 7"),
        ("edge", "visited < 8", "visited != 8"),
        ("present", "order == 2", "order >= 2"),
        ("present", "order == 2", "order != 0"),
        ("present", "order == 2", "order == 1"),
        ("net", "let rows = present - nulls;", "let rows = present;"),
        ("net", "rows - outside", "rows"),
        ("net", "rows - outside", "outside"),
        ("estimate", "rows(total, length)", "rows(total, 0)"),
        ("estimate", "sum > universe", "sum < universe"),
        ("estimate", "{ universe }", "{ sum }"),
        ("replace", "total < length", "total <= length"),
        ("replace", "total < length", "total > length"),
        ("minus", "universe - excluded", "universe"),
        ("minus", "universe - excluded", "0"),
        ("minus", "if excluded > universe {\n        return 0;", "if excluded > universe {\n        return 1;"),
        ("half", "excluded <= total / 2", "excluded < total / 2"),
        ("half", "excluded <= total / 2", "excluded <= total"),
        ("half", "excluded <= total / 2", "excluded <= total / 3"),
        ("empty", "next == 0", "next != 0"),
        ("empty", "next == 0", "next <= 1"),
        ("empty", "next == 0 { 1 }", "next == 0 { 2 }"),
        ("by_value", "kind >= 2", "kind > 2"),
        ("by_value", "kind >= 2", "kind >= 1"),
        ("by_value", "kind >= 2", "kind == 2"),
        ("incomplete", "available == 0", "available != 0"),
        ("incomplete", "visited != 0", "visited == 1"),
        ("incomplete", "available == 0 && visited != 0", "available == 0 || visited != 0"),
        ("incomplete", "available == 0 && visited != 0", "visited != 0"),
    ]:
        reject_mutation(kamotsu, fitted, f"posting::{name}", before, after, "postcondition")


def prepare_sparse(kamotsu, fitted):
    package(HERE / "sparse", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("cutoff", "universe % 8 == 0", "universe % 8 != 0"),
        ("cutoff", "whole + 1", "whole"),
        ("single", "rows >= 2", "rows > 2"),
        ("single", "rows >= 2", "rows >= 1"),
        ("single", "&& rows < cutoff", "&& rows <= cutoff"),
        ("below", "if rows < cutoff", "if rows <= cutoff"),
        ("below", "if rows < cutoff", "if rows > cutoff"),
        ("multiple", "values != 0", "values == 0"),
        ("multiple", "values <= rows / 2", "values < rows / 2"),
        ("multiple", "rows / 2", "rows"),
        ("narrow", "below(remaining, cutoff(collection))", "below(remaining, collection)"),
        ("narrow", "below(remaining, cutoff(collection))", "below(cutoff(collection), remaining)"),
        ("narrow", "below(remaining, cutoff(collection))", "single(remaining, cutoff(collection))"),
        ("limit", "budget < 4096", "budget < 4095"),
        ("limit", "else { 4096 }", "else { 4097 }"),
        ("stop", "total > limit", "total >= limit"),
        ("stop", "visited >= limit", "visited > limit"),
        ("stop", "limit || visited", "limit && visited"),
        ("broad", "universe > total", "universe < total"),
        ("broad", "else { total }", "else { universe }"),
        ("minimum", "a < b", "a > b"),
        ("minimum", "else { b }", "else { a }"),
        ("existence", "wanted != 0", "wanted == 0"),
        ("existence", "resident != 0", "resident == 0"),
        ("existence", "resident != 0 { 1 } else { 2 }", "resident != 0 { 1 } else { 0 }"),
        ("scheduled", "range == pass", "range != pass"),
        ("scheduled", "range == pass { 1 }", "range == pass { 0 }"),
        ("priority", "au < bu", "au <= bu"),
        ("priority", "au > bu", "au < bu"),
        ("priority", "an < bn", "an <= bn"),
        ("priority", "an > bn", "an < bn"),
        ("priority", "ap < bp", "ap <= bp"),
        ("priority", "ap > bp", "ap < bp"),
        ("priority", "ap > bp { 2 } else { 1 }", "ap > bp { 2 } else { 0 }"),
    ]:
        reject_mutation(kamotsu, fitted, f"sparse::{name}", before, after, "postcondition")


def prepare_ordinal(kamotsu, fitted):
    package(HERE / "ordinal", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("nonempty", "count > 0", "count == 0"),
        ("nonempty", "count > 0", "count > 1"),
        ("advance", "used >= 64", "used > 64"),
        ("advance", "used >= 64", "used >= 63"),
        ("advance", "used + 1", "used"),
        ("partition", "limit < used", "limit <= used"),
        ("partition", "limit < used", "limit > used"),
    ]:
        reject_mutation(kamotsu, fitted, f"ordinal::{name}", before, after, "postcondition")


def prepare_residual(kamotsu, fitted):
    package(HERE / "residual", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("limit", "size == 0", "size == 1"),
        ("limit", "total != size", "total < size"),
        ("limit", "total != size", "total > size"),
        ("limit", "values - 1", "values"),
        ("prefer", "present == 0", "present == 1"),
        ("prefer", "return fallback;", "return index;"),
    ]:
        reject_mutation(kamotsu, fitted, f"residual::{name}", before, after, "postcondition")


def prepare_histogram(kamotsu, fitted):
    package(HERE / "histogram", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("merge", "return u64::MAX;", "return total;"),
        ("merge", "total + count", "count"),
        ("merge", "total + count", "total"),
        ("increment", "merge(total, 1)", "merge(total, 0)"),
        ("increment", "merge(total, 1)", "merge(total, 2)"),
    ]:
        reject_mutation(kamotsu, fitted, f"histogram::{name}", before, after, "postcondition")


def prepare_tally(kamotsu, fitted):
    package(HERE / "tally", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("advance", "distinct + 1", "distinct"),
        ("advance", "distinct + 1", "distinct + 2"),
        ("advance", "distinct >= 8", "distinct >= 7"),
        ("accumulate", "return u64::MAX;", "return matched;"),
        ("accumulate", "matched + length", "length"),
        ("accumulate", "matched + length", "matched"),
    ]:
        reject_mutation(kamotsu, fitted, f"tally::{name}", before, after, "postcondition")


def prepare_intake(kamotsu, fitted):
    package(HERE / "intake", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("operands", "n >= 2", "n >= 1"),
        ("operands", "n <= 8", "n < 8"),
        ("dictionary", "values >= 1", "values > 1"),
        ("dictionary", "values <= 8", "values <= 9"),
        ("dictionary", "array == 0", "array != 1"),
        ("dictionary", "rows != 0", "rows > 1"),
    ]:
        reject_mutation(kamotsu, fitted, f"intake::{name}", before, after, "postcondition")


def prepare_request(kamotsu, fitted):
    package(HERE / "request", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    for name, before, after in [
        ("ranks", "limited == 0", "limited == 1"),
        ("ranks", "head == 3420028085488415535", "head == 3420028085488415534"),
        ("complete", "n == 0 ||", "n == 1 ||"),
        ("complete", "n == universe", "n >= universe"),
        ("within", "cost <= budget", "cost < budget"),
        ("within", "cost <= budget", "budget <= cost"),
        ("small_page", "ids <= 1024", "ids < 1024"),
        ("small_page", "ids <= 1024", "ids <= 1025"),
        ("selective", "ranked == 1", "ranked == 0"),
        ("selective", "n <= universe", "n < universe"),
    ]:
        reject_mutation(kamotsu, fitted, f"request::{name}", before, after, "postcondition")


def prepare_primary(kamotsu, fitted):
    package(HERE / "primary", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    order = "if count != 0 && posting::resume(rank::id(&last, &id)) == 0"
    for name, before, after in [
        # The first ID has no predecessor. Later ones must come strictly after it.
        ("admit", "count != 0", "count == 0"),
        ("admit", "count != 0 && ", ""),
        ("admit", "count != 0", "count > 1"),
        ("admit", "rank::id(&last, &id)", "rank::id(&id, &last)"),
        ("admit", "posting::resume(", "posting::present("),
        ("admit", "&id)) == 0", "&id)) != 0"),
        # An unordered ID is corruption even at the candidate limit.
        ("admit", order, "if count < cap && " + order.removeprefix("if ")),
        ("admit", "posting::visit(count, cap)", "posting::visit(cap, count)"),
        ("admit", "posting::visit(count, cap)", "posting::visit(posting::rows(count, 1), cap)"),
        ("admit", "count == slots { 2 } else { 3 }", "count == slots { 3 } else { 2 }"),
        ("admit", "count == slots", "count >= slots"),
        ("admit", "count == slots", "count + 1 == slots"),
        ("grow", "slots < 16", "slots < 32"),
        ("grow", "slots < 16 { 16 }", "slots < 16 { 15 }"),
        ("grow", "base > cap / 2", "base >= cap / 2"),
        ("grow", "cap / 2", "cap / 3"),
        ("grow", "{ cap } else", "{ base } else"),
        ("grow", "base * 2", "base + 1"),
    ]:
        reject_mutation(kamotsu, fitted, f"primary::{name}", before, after, "postcondition")


def prepare_field(kamotsu, fitted):
    package(HERE / "field", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    post, pre = "postcondition", "precondition"
    # A function that cites its result in a lemma call fails there first.
    for name, before, after, goal in [
        # The first of the cheapest neighbors merges, counted with the new leaf.
        ("choose", "edge < best ||", "edge <= best ||", pre),
        ("choose", "at <= cut + 1)", "at < cut)", pre),
        ("choose", "before <= after", "before < after", pre),
        ("choose", "[cut as u32 + 1, best]", "[cut as u32, best]", post),
        ("pick", "if k < at { a[k] }", "if k <= at { a[k] }", post),
        ("smallest", "lower(pick(", "upper(pick(", post),
        ("largest", "upper(pick(", "lower(pick(", post),
        ("join", "a[cut] = joint;", "a[cut] = x;", post),
        ("merge", "x, cut, end)", "x, cut, start)", post),
        # A value on the last end of a leaf belongs to it.
        ("below", "if a[k] < x {", "if a[k] <= x {", "invariant"),
        ("few", "if hi[1] < x { 2 }", "if hi[1] <= x { 2 }", post),
        ("locate", "below(&hi, 8, x)", "below(&hi, 4, x)", pre),
        ("outlier", "gap > 4096", "gap >= 4096", post),
        ("outlier", "(gap as u64) > 4", "(gap as u64) >= 4", post),
        ("insert", "|| at > n {", "|| at >= n {", post),
        ("insert", "open(&mut f.id_hi, n, at, id)", "open(&mut f.id_hi, n, at, x)", post),
        ("shrink", "if x >= a[at] {", "if x <= a[at] {", post),
        ("extend", "if x <= a[at] {", "if x >= a[at] {", post),
        ("record", "f.owners[m] = id;", "f.owners[m] = x;", post),
        ("fit", "f.exceptions < 16 && outlier", "f.exceptions < 15 && outlier", post),
        ("fit", "f.value_lo[at] <= x {", "f.value_lo[at] < x {", post),
        # Predictions enclose every leaf that shares an end with the range.
        ("reached", "if a[k] <= x {", "if a[k] < x {", "invariant"),
        ("masked", "if lo <= end { yes }", "if lo < end { yes }", post),
        ("sweep", "if stop <= at {", "if stop <= at + 1 {", "assert"),
        ("enclose", "start > hi || at >= n", "start >= hi || at >= n", pre),
        ("enclose", "start > hi || at >= n", "start > hi", pre),
        ("enclose", "f.value_lo[next] > hi", "f.value_lo[next] >= hi", pre),
        ("predict", "lo <= f.value_hi[0]", "lo < f.value_hi[0]", post),
        # Windows stay sorted, distinct and outside the main interval.
        ("seek", "ids[j - 1] > id", "ids[j - 1] >= id", "invariant"),
        ("add", "if at > 0 && ids", "if at > 1 && ids", pre),
        ("add", "if id < first { front + 1 }", "if id > last { front + 1 }", pre),
        ("windows", "lo <= x && x <= hi && (id", "lo < x && x <= hi && (id", pre),
        ("windows", " && (id < first || id > last)", "", pre),
        ("domain", "{ start + 1 }", "{ start }", post),
        ("domain", "{ end - 1 }", "{ end }", post),
        ("allowance", "rows > cap", "rows >= cap", post),
        ("allowance", "extent / 2 + 1", "extent / 2", post),
        ("prefer", "span >= limit", "span > limit", post),
    ]:
        reject_mutation(kamotsu, fitted, f"field::{name}", before, after, goal)


def prepare_topk(kamotsu, fitted):
    package(HERE / "topk", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    post, pre, kept = "postcondition", "precondition", "invariant"
    for name, before, after, goal in [
        # The greater child moves up, and a later sibling wins a tie.
        ("greater", "heap[child] <= heap[child + 1]", "heap[child] >= heap[child + 1]", post),
        ("settle", "if x >= best {", "if x <= best {", pre),
        ("settle", "heap[at] = best;", "heap[at] = x;", pre),
        ("settle", "at = next;", "at = child;", kept),
        ("rise", "if x <= above {", "if x >= above {", pre),
        ("rise", "(at - 1) / 2", "at / 2", pre),
        ("word", "place * 65536 + slot\n}", "place * 65536 + place\n}", post),
        ("fill", "if left == 0 {", "if left == 1 {", kept),
        ("fill", "} else if count > left", "} else if count >= left", kept),
        ("fill", "count >= 268435456 || place >= 1048576 {\n            code = 5;\n        } else if",
         "count > 268435456 || place >= 1048576 {\n            code = 5;\n        } else if", pre),
        ("fill", "place >= 1048576 {\n            code = 5;\n        } else if",
         "place > 1048576 {\n            code = 5;\n        } else if", pre),
        ("fill", "len as usize >= heap.len()", "len as usize > heap.len()", pre),
        ("fill", "{ 268435455 - count } else { count };\n            rise",
         "{ 268435456 - count } else { count };\n            rise", pre),
        ("fill", "i as u32 * 65536 + len as u32", "i as u32 * 65536 + m as u32", pre),
        ("fill", "len = len + 1;", "len = len + 0;", kept),
        ("fill", "if left == 0 && len < limit {", "if len < limit {", post),
        ("closed", "key == 1", "key <= 1", post),
        ("closed", "else { left <= 268435455", "else { left < 268435455", post),
        ("replace", "        if count > left", "        if count >= left", kept),
        ("replace", "place >= 1048576 {\n            code = 5;\n        } else {",
         "place > 1048576 {\n            code = 5;\n        } else {", pre),
        ("replace", "key < root / 68719476736", "key <= root / 68719476736", kept),
        ("replace", "let slot = root % 65536;", "let slot = place % 65536;", pre),
        ("replace", "root = heap[0];\n            }", "}", kept),
        ("offer", "scan.used > offers.len() as u64", "scan.used >= offers.len() as u64", post),
        ("offer", "scan.placed = 0;", "scan.placed = scan.used;", pre),
        # A sift stays within the heap and counts every comparison.
        ("sift", "while child + 1 < words.len()", "while child < words.len()", "bounds"),
        ("sift", "steps = 0u64;\n    while child", "steps = 1u64;\n    while child", kept),
        ("gather", "words[0..end], build", "words[0..end + 1], build", "bounds"),
        ("gather", "while build > 0 && steps < budget", "while build > 1 && steps < budget", post),
        ("empty", "end as u64 > rest", "end as u64 > rest + 1", post),
        ("empty", "words[end] = top;", "words[end + 1] = top;", "bounds"),
        ("empty", "steps + 1 + done", "steps + done", kept),
        ("drain", "state.build > state.end / 2", "state.build > state.end", pre),
        ("drain", "        || budget == 0\n", "", pre),
    ]:
        reject_mutation(kamotsu, fitted, f"topk::{name}", before, after, goal)


def prepare_predicate(kamotsu, fitted):
    package(HERE / "predicate", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    post, pre, kept = "postcondition", "precondition", "invariant"
    for name, before, after, goal in [
        ("pack", "if n == 0 {", "if n == 1 {", post),
        ("pack", "n < 100000000000000000 && scale <= 16\n",
         "n < 100000000000000000 && scale <= 33\n", "overflow"),
        ("pack", "m = m * 100000000;", "m = m * 1000000000000;", "overflow"),
        ("pack", "{ 9223372036854775808 - size }", "{ 9223372036854775808 + size }", post),
        ("number", "text.len() > 19", "text.len() > 20", post),
        ("number", "text[0] == 45", "text[0] == 43", post),
        ("number", "scale > 16", "scale > 17", pre),
        ("number", "n >= 100000000000000000 {", "n > 100000000000000000 {", pre),
        ("number", "i = i + 1;\n    }\n    let scale",
         "i = i + 0;\n    }\n    let scale", "decreases"),
        ("number", "point = digits;", "point = digits + 1;", kept),
        ("same", "if value.len() != to - from {", "if value.len() > to - from {", kept),
        ("same", "let x = value[i];\n        let y = texts[from + i];\n        if x != y {\n            return false;",
         "let x = value[i];\n        let y = texts[i];\n        if x != y {\n            return false;", kept),
        ("order", "{ 0 } else if value.len() == n { 1 }",
         "{ 1 } else if value.len() == n { 1 }", post),
        ("order", "{ 1 } else { 2 };", "{ 1 } else { 1 };", post),
        ("order", "{ value.len() } else { n };", "{ n } else { value.len() };", kept),
        ("order", "if x < y { 0 } else { 2 }", "if x < y { 0 } else { 1 }", post),
        ("compare", "from > to || to > texts.len()", "from > to", pre),
        ("compare", "from > to || to > texts.len()", "to > texts.len()", pre),
        ("compare", "return 3;", "return 4;", post),
        ("listed", "from >= to || to > program.len() as u64 {\n        return false;\n    }\n    let mut low = from as usize;\n    let mut high = to as usize;\n    while low < high\n        invariant from",
         "to > program.len() as u64 {\n        return false;\n    }\n    let mut low = from as usize;\n    let mut high = to as usize;\n    while low < high\n        invariant from", kept),
        ("listed", "if program[middle] < key {\n            low = middle + 1;",
         "if program[middle] < key {\n            low = middle;", "decreases"),
        ("listed", "low < to as usize &&", "low <= to as usize &&", "bounds"),
        ("named", "low = middle + 1;\n        }\n    }\n    false",
         "low = middle;\n        }\n    }\n    false", "decreases"),
        ("named", "if side == 0 {\n            high = middle;",
         "if side == 0 {\n            high = middle + 1;", "decreases"),
        ("holds", "a <= key && key <= b", "a <= key && key < b", post),
        ("holds", "(kind != 0) == (a != 0)", "(kind == 0) == (a != 0)", post),
        ("holds", "if kind != 5 {", "if kind != 4 {", post),
        ("holds", "return test == 4 &&", "return test >= 4 &&", post),
        ("holds", "return from <= to && to <= texts.len() && same",
         "return to <= texts.len() && same", pre),
        ("holds", "if test != 3 {", "if test == 5 {", post),
        ("step", "at >= count || count > 65536 || count > program.len() as u64 / 7 {\n        return 0;\n    }\n    let mut",
         "at > count || count > 65536 || count > program.len() as u64 / 7 {\n        return 0;\n    }\n    let mut", pre),
        ("step", "count > 65536 || count > program.len() as u64 / 7 {\n        return 0;\n    }\n    let mut",
         "count > 65537 || count > program.len() as u64 / 6 {\n        return 0;\n    }\n    let mut", pre),
        ("step", "kind, key, 7 * at as usize)", "kind, key, 8 * at as usize)", pre),
        ("step", "key = (kind - 1) as u64;", "key = (kind - 4) as u64;", "overflow"),
        ("decide", "count > program.len() as u64 / 7 {\n        return 0;\n    }\n    let base",
         "count > program.len() as u64 / 6 {\n        return 0;\n    }\n    let base", "bounds"),
        ("decide", "if pass != 0 {", "if pass == 0 {", post),
        ("decide", "program[base + 6] };", "program[base + 5] };", post),
        ("decide", "next * 4294967296 + jump % 65536", "next * 4294967296 + jump % 65535", post),
        ("decide", "if next <= at || next", "if next < at || next", post),
        ("decide", "next > count + 1 {", "next > count + 2 {", post),
        ("decide", "next > count + 1 {", "next > count {", post),
    ]:
        reject_mutation(kamotsu, fitted, f"predicate::{name}", before, after, goal)


def prepare_joint(kamotsu, fitted):
    package(HERE / "joint", fitted)
    subprocess.run([kamotsu, "--package", fitted, "fmt", "--check"], check=True)
    post, pre, kept = "postcondition", "precondition", "invariant"
    for name, before, after, goal in [
        ("width", "count += 1;", "count += 2;", kept),
        ("rebuild", "after >= 128 &&", "after > 128 &&", post),
        ("rebuild", "before < 128 ||", "before <= 128 ||", post),
        ("rebuild", "{ 0 } else { 1 }))", "{ 1 } else { 0 }))", post),
        ("others", "if size >= 64 {", "if size >= 63 {", post),
        ("others", "-% 1) }", "-% 2) }", post),
        ("place", "if known < 8 {", "if known <= 8 {", post),
        ("place", "if totals[i as usize] == 0 {", "if totals[i as usize] == 1 {", kept),
        ("place", "    8\n}", "    7\n}", post),
        # A copied row has its counts and their sum.
        ("copy", "total = total +% n;", "total = n;", kept),
        ("copy", "table[to + 8] = total;", "table[to + 7] = total;", post),
        ("load", "counts.len() > 512 ||", "counts.len() > 520 ||", kept),
        ("load", " || counts.len() % 8 != 0", "", kept),
        ("load", "table.len() != 9 * rows", "table.len() < 9 * rows", kept),
        # A new row is empty and moves the later ones.
        ("open", "9 * row + 9 > table.len() as u64 {\n        return false;\n    }\n    let base",
         "9 * row > table.len() as u64 {\n        return false;\n    }\n    let base", "overflow"),
        ("open", "table.len() > 576", "table.len() > 585", post),
        ("open", "table[base + c] = 0;", "table[base + c] = 1;", kept),
        ("open", "table[i + 9] = table[i];", "table[i + 8] = table[i];", kept),
        ("open", "while i > base", "while i > base + 1", kept),
        ("close", "9 * row + 9 > table.len() as u64 {\n        return false;\n    }\n    let mut",
         "9 * row > table.len() as u64 {\n        return false;\n    }\n    let mut", "overflow"),
        ("close", "table[i] = table[i + 9];", "table[i] = table[i + 8];", kept),
        ("close", "let end = table.len() - 9;", "let end = table.len() - 10;", "overflow"),
        # A class with a first document takes its rank, and only then.
        ("add", "if total == 0 {", "if total <= 1 {", post),
        ("add", "|| ranks[7] != 8", "", post),
        ("add", "seat(&mut ranks, class as u8, rank as usize);", "seat(&mut ranks, class as u8, 0);", post),
        ("add", "table[base + 8] = sum +% 1;", "table[base + 8] = sum;", post),
        ("add", "totals[c] = total +% 1;", "totals[c] = total;", post),
        ("add", "done = 3;", "done = 2;", post),
        ("seat", "ranks[rank] = class;", "ranks[rank] = 8;", post),
        ("seat", "ranks[i] = ranks[i - 1];", "ranks[i] = class;", kept),
        ("leave", "ranks[7] = 8;", "ranks[7] = 0;", post),
        ("leave", "let mut i = at;", "let mut i = at + 1;", kept),
        ("remove", "count == 0 || sum == 0", "sum == 0", "overflow"),
        ("remove", "count == 0 || sum == 0 || total == 0", "count == 0 || total == 0", "overflow"),
        ("remove", "table[base + 8] = sum - 1;", "table[base + 8] = sum;", post),
        ("remove", "totals[c] = total - 1;", "totals[c] = total;", post),
        ("remove", "if sum == 1 { 5 }", "if count == 1 { 5 }", post),
        ("remove", "if total == 1 {", "if sum == 1 {", post),
        ("remove", "done = done + 2;", "done = done + 4;", post),
        # A move keeps both classes in use.
        ("shift", "total < 2", "total < 1", post),
        ("shift", "count == 0 || total", "total", "overflow"),
        ("shift", "if others == 0 {", "if other == 0 {", post),
        ("shift", "if a == b {\n        return true;\n    }\n", "", post),
        ("shift", "totals[b] = others +% 1;", "totals[b] = others;", post),
        ("both", "a +% b", "a -% b", post),
        ("settle", "bins[k] = sums[c];", "bins[k] = sums[k];", kept),
        ("settle", "if c < 8 {", "if c <= 8 {", kept),
        ("settle", "used < 8 { used as usize } else { 8 }", "used < 8 { used as usize } else { 7 }", post),
        ("settle", "    sums[8]\n", "    sums[7]\n", post),
        # A fold takes one row or class from the mask.
        ("highest", "{ 64 } else { size - 1 }", "{ 0 } else { size - 1 }", post),
        ("highest", "{ 64 } else { size - 1 }", "{ 64 } else { size }", post),
        ("fold_row", "s0 = s0 +% c0;", "s0 = s0 +% c1;", post),
        ("fold_row", "s7 = s7 +% c7;", "s7 = c7;", post),
        ("fold_row", "s8 = s8 +% c8;", "", post),
        ("fold_row", "    rest(mask)\n", "    mask\n", post),
        ("rest", "((size - 1) as u32)) }", "(size as u32)) }", post),
        ("fold_class", "size > 8 ||", "size > 9 ||", kept),
        ("fold_class", "table.len() > 64 {", "table.len() > 65 {", kept),
        ("fold_class", "both(bins[r], table[r][class])", "table[r][class]", pre),
        ("fold_class", "both(bins[r], table[r][class])", "both(bins[r], table[r][0])", pre),
        ("fold_class", "both(matched, totals[class])", "both(matched, totals[0])", post),
        ("fold_class", "mask ^ (1u64 <<% (class as u32))", "mask ^ (1u64 <<% (size as u32))", post),
    ]:
        reject_mutation(kamotsu, fitted, f"joint::{name}", before, after, goal)


def library_sources(compiler, fitted, module):
    emitted = json.loads(subprocess.check_output(
        [compiler, "emit-c", "--library-json", "--release", "--inline-rust", fitted]
    ))
    header = emitted["header"]
    desc = "makoto_6kasumi_slice_uint8_t"
    layout = f"typedef struct {{ uint8_t *data; uint64_t len; }} {desc};"
    if module in ("tuple", "decimal", "rank", "offset", "primary", "predicate") and layout not in header:
        raise SystemExit("Unexpected Makoto byte slice layout.")
    byte = "uint8_t"
    read = f"const {desc} *"
    word, out = "uint64_t", "uint64_t *"
    half, array = "uint32_t", "makoto_6kasumi_a{}_uint32_t".format
    words = "makoto_6kasumi_a{}_uint64_t".format
    counts = words(8)
    ranks = "makoto_6kasumi_a8_uint8_t"
    rows = "makoto_6kasumi_slice_mk_a9_uint64_t"
    state = "makoto_6kasumi_s0"
    members = [array(64)] * 4 + [array(16)] * 2 + [half] * 2
    members = " ".join(f"{ty} f{i};" for i, ty in enumerate(members))
    if module == "field" and f"typedef struct {{ {members} }} {state};" not in header:
        raise SystemExit("Unexpected Makoto field layout.")
    wide = "makoto_6kasumi_slice_uint64_t"
    narrow = "makoto_6kasumi_slice_uint32_t"
    for layout in (
        f"typedef struct {{ uint64_t *data; uint64_t len; }} {wide};",
        f"typedef struct {{ uint32_t *data; uint64_t len; }} {narrow};",
        f"typedef struct {{ {' '.join(f'uint64_t f{i};' for i in range(6))} }} {state};",
        f"typedef struct {{ {' '.join(f'uint64_t f{i};' for i in range(3))} }} makoto_6kasumi_s1;",
    ):
        if module == "topk" and layout not in header:
            raise SystemExit("Unexpected Makoto selection layout.")
    if module == "predicate" and f"typedef struct {{ uint64_t *data; uint64_t len; }} {wide};" not in header:
        raise SystemExit("Unexpected Makoto program layout.")
    if module == "joint" and not (
            f"typedef struct {{ uint64_t *data; uint64_t len; }} {wide};" in header
            and f"typedef struct {{ uint64_t data[9]; }} {words(9)};" in header
            and f"typedef struct {{ {words(9)} *data; uint64_t len; }} {rows};" in header):
        raise SystemExit("Unexpected Makoto table layout.")
    exports = {
        "model": [(name, "uint32_t", ["uint32_t"] * n) for name, n in ABI.items()],
        "winner": [("step", byte, [word] * 4 + [out])],
        "lowest": [("stop", byte, [word]), ("replace", byte, [word, word])],
        "admission": [("admit", byte, [word] * 3), ("grow", word, [word, word])],
        "remaining": [("empty", byte, [word]), ("consume", byte, [word, word, out])],
        "direction": [("lead", byte, [byte, byte]), ("tie", byte, [byte, byte])],
        "intake": [("operands", byte, [word]), ("dictionary", byte, [word, byte, word])],
        "tally": [("advance", word, [word]), ("accumulate", word, [word, word])],
        "histogram": [("merge", word, [word, word]), ("increment", word, [word])],
        "residual": [("limit", word, [word, word, word]), ("prefer", word, [byte, word, word])],
        "offset": [
            ("reserve", word, [word]), ("required", word, [word]),
            ("bound", word, [word, word]), ("enough", byte, [word, word]),
            ("common", word, [read, read]),
        ],
        "eligibility": [("exact", byte, [word, word]), ("fits", byte, [word, word])],
        "tiny": [("admit", byte, [word]), ("fixed", byte, [word] * 3)],
        "schedule": [("probe", byte, [word]), ("seed", word, [word]), ("advance", word, [word, word])],
        "sample": [("start", byte, [word]), ("record", word, [word, word]), ("full", byte, [word])],
        "ordinal": [("nonempty", byte, [word]), ("advance", word, [word]), ("partition", byte, [word, word])],
        "posting": [
            ("bounded", byte, [word, word]), ("repeated", byte, [word, word]),
            ("scalar", byte, [byte]), ("covers", byte, [word, word]),
            ("too_many", byte, [word, word]),
            ("full", byte, [word, word]), ("resume", byte, [byte]),
            ("nonempty", byte, [word]), ("smaller", byte, [word, word]),
            ("visit", byte, [word, word]), ("rows", word, [word, word]),
            ("values", word, [word]), ("over", byte, [word, word]),
            ("batch", byte, [word]), ("route", byte, [byte, byte]),
            ("edge", byte, [word]), ("present", byte, [byte]),
            ("net", word, [word] * 3),
            ("estimate", word, [word] * 3), ("replace", byte, [word, word]),
            ("minus", word, [word, word]), ("half", byte, [word, word]),
            ("empty", byte, [word]),
            ("by_value", byte, [byte]), ("incomplete", byte, [byte, byte]),
        ],
        "primary": [
            ("admit", byte, [read, read] + [word] * 3), ("grow", word, [word, word]),
        ],
        "field": [
            ("fit", array(3), [f"{state} *", half, half]),
            ("insert", array(3), [f"{state} *", word, half, half]),
            ("predict", array(2), [f"const {state} *", half, half]),
            ("windows", array(2), [f"const {state} *"] + [half] * 4 + [f"{array(16)} *"]),
            ("allowance", half, [word, word, half, half]),
            ("domain", byte, [half] * 4 + ["uint32_t *"] * 2),
            ("prefer", byte, [half, half, "uint32_t *"]),
        ],
        "topk": [
            ("offer", byte, [f"{wide} *", f"const {wide} *", f"{narrow} *", f"{state} *"]),
            ("drain", word, [f"{wide} *", "makoto_6kasumi_s1 *", word]),
        ],
        "predicate": [
            ("number", word, [read]),
            ("step", word, [f"const {wide} *", word, read, read, half, word]),
            ("decide", word, [f"const {wide} *", word, word, byte]),
        ],
        "joint": [
            ("rebuild", byte, [word] * 3), ("others", word, [word] * 2),
            ("place", word, [f"const {counts} *", word]),
            ("load", byte, [f"const {wide} *", f"{wide} *"]),
            ("open", byte, [f"{wide} *", word]),
            ("close", byte, [f"{wide} *", word]),
            ("add", byte, [f"{wide} *", f"{counts} *", f"{ranks} *"] + [word] * 3),
            ("remove", byte, [f"{wide} *", f"{counts} *", f"{ranks} *"] + [word] * 2),
            ("shift", byte, [f"{wide} *", f"{counts} *"] + [word] * 3),
            ("highest", word, [word]),
            ("fold_row", word, [word] * 10 + [out] * 9),
            ("settle", word, [f"const {words(9)} *", f"const {ranks} *", word, f"{words(64)} *"]),
            ("fold_class", word, [f"const {rows} *", f"const {counts} *", word,
                                  f"{words(64)} *", out]),
        ],
        "sparse": [
            ("cutoff", word, [word]), ("single", byte, [word, word]),
            ("below", byte, [word, word]), ("multiple", byte, [word, word]),
            ("narrow", byte, [word, word]),
            ("limit", word, [word]), ("stop", byte, [word] * 3),
            ("broad", word, [word, word]),
            ("minimum", word, [word, word]), ("existence", byte, [byte, byte]),
            ("scheduled", byte, [byte, byte]), ("priority", byte, [byte, word, word] * 2),
        ],
        "request": [
            ("ranks", byte, [byte, word]),
            ("complete", byte, [word, word]),
            ("within", byte, [word, word]),
            ("selective", byte, [word, word, byte]),
            ("small_page", byte, [word]),
        ],
        "bounds": [
            ("pairs", word, [word, out]),
            ("whole", word, [word] * 5 + [out]),
        ],
        "cutoff": [
            ("eligible", byte, [word] * 3),
            ("budget", word, [word] * 4),
            ("step", byte, [word] * 3 + [out]),
        ],
        "cursor": [
            ("eligible", byte, [word]),
            ("posting", byte, [word] * 2),
            ("lookahead", word, [word] * 2),
            ("pair", byte, [word] * 2),
        ],
        "words": [
            ("join", word, ["uint32_t"] * 2),
            ("word", byte, [word] * 2),
            ("pair", byte, [word] * 4),
        ],
        "packed": [
            ("compact", "uint32_t", [word]),
            ("high", word, [word]),
            ("words", word, ["uint32_t", "uint32_t", word]),
            ("layout", word, [word, word, word, "uint32_t *", out]),
            ("offset", word, [word, word, "uint32_t"]),
            ("mask", word, [word]),
            ("mark", word, [word, word]),
            ("member", byte, [word, word]),
        ],
        "cost": [
            ("width", word, [word]),
            ("intersection", "uint32_t", [word, word, out]),
            ("documents", word, [word, word]),
            ("hash_steps", word, [word] * 3),
            ("packed", "uint32_t", [word] * 3),
            ("ordered", word, [word] * 3),
            ("route", byte, [word, word, byte, byte, byte]),
            ("alternative", byte, [word] * 5),
            ("lower", word, [word] * 3),
            ("decision", byte, [word] * 3),
            ("classification", word, [word] * 3),
            ("allowance", byte, [word] * 3),
            ("endpoint", byte, [word] * 2),
            ("lookup", byte, [word] * 4),
            ("short_key", byte, [word]),
            ("bins", byte, [word, word, byte, byte]),
            ("record", byte, [word, word, byte]),
            ("pending", word, [word, word, byte]),
            ("count_key", word, [word, byte]),
            ("priority", word, [word, byte, byte, byte, "uint8_t *"]),
            ("frontier", byte, [word, word, word, byte]),
            ("rankable", byte, [word] * 4),
            ("prefix", byte, [word] * 4 + [byte, out, out]),
        ],
        "rank": [
            ("score", byte, ["uint32_t", "uint32_t"]),
            ("id", byte, [read, read]),
        ],
        "tuple": [
            ("part", "uint64_t", [byte, read, f"{desc} *"]),
            ("inclusive", byte, [byte, byte, byte]),
            ("compare", byte, [read, read]),
            ("valid_row", byte, [read, read, byte, read, byte, read, byte]),
            ("valid_step", byte, [read, read, byte]),
        ],
        "decimal": [
            ("short_parts", "uint32_t", [read, "uint64_t *", "uint64_t *"]),
            ("limits", "uint32_t", [read]),
        ],
        "exact": [
            ("scaled", "uint32_t", [word] * 3 + [out] * 2),
            ("add", "uint32_t", [word] * 6 + [out] * 2),
            ("compare", "uint32_t", [word] * 6),
            ("average", "uint32_t", [word] * 4 + [out] * 3),
        ],
    }
    rust_types = {
        byte: "u8", word: "u64", "uint32_t": "u32", read: "&[u8]",
        "uint8_t *": "&mut u8", "uint32_t *": "&mut u32",
        out: "&mut i64" if module == "decimal" else "&mut u64",
    }
    inline = []
    for name, result, parameters in exports[module]:
        args = ", ".join(f"{ty} v{i}".replace("* v", "*v") for i, ty in enumerate(parameters))
        symbol = f"makoto_6kasumi_{len(module)}{module}_{name}"
        if f"{result} {symbol}({args});" not in header:
            raise SystemExit(f"Unexpected generated ABI for {name}.")
        if (module, name) in (("tuple", "part"), ("decimal", "limits")):
            continue
        # Inline Rust has no form for the state. Rust calls these through C.
        if module in ("topk", "predicate") or module == "field" and name in ("fit", "insert", "predict", "windows"):
            continue
        # Nor for slices of words and arrays.
        if module == "joint" and name not in ("rebuild", "others", "highest", "fold_row"):
            continue
        args = ", ".join(f"v{i}: {rust_types[ty]}" for i, ty in enumerate(parameters))
        source = emitted["rust_inline"].get(symbol, "")
        rust_result = "usize" if (module, name) == ("offset", "common") else rust_types[result]
        if (module, name) == ("joint", "rebuild"):
            rust_result = "bool"
        if f"pub fn {symbol}({args}) -> {rust_result}" not in source:
            raise SystemExit(f"Missing or changed inline definition for {symbol}.")
        if (module, name) == ("offset", "common"):
            if f"pub fn bounded_{symbol}({args}, limit: usize) -> usize" not in source:
                raise SystemExit("Missing bounded common-prefix comparison.")
        if (module, name) == ("sparse", "existence"):
            if f"pub fn flags_{symbol}(v0: bool, v1: bool) -> u8" not in source:
                raise SystemExit("Missing Boolean existence selector.")
        if (module, name) == ("sparse", "priority"):
            flags = args.replace(": u8", ": bool")
            if f"pub fn flag_order_{symbol}({flags}) -> ::core::cmp::Ordering" not in source:
                raise SystemExit("Missing conjunct ordering with Boolean flags.")
        if (module, name) in (("residual", "limit"), ("offset", "reserve")):
            entry = "reduced" if module == "residual" else "checked"
            if f"pub fn {entry}_{symbol}({args}) -> Option<u64>" not in source:
                raise SystemExit(f"Missing or changed optional decrement for {symbol}.")
        if (module, name) in (("tuple", "compare"), ("rank", "id"), ("words", "word")):
            if f"pub fn ordering_{symbol}({args}) -> ::core::cmp::Ordering" not in source:
                raise SystemExit(f"Missing or changed native order result for {symbol}.")
        if (module, name) == ("residual", "prefer"):
            args = "index: Option<u64>, fallback: Option<u64>"
            if f"pub fn optional_{symbol}({args}) -> Option<u64>" not in source:
                raise SystemExit("Missing or changed optional index selection.")
        if (module, name) == ("words", "pair"):
            args = "v0: u64, v2: u64, tails: Option<(u64, u64)>"
            if f"pub fn ordering_{symbol}({args}) -> ::core::cmp::Ordering" not in source:
                raise SystemExit("Missing or changed optional tail comparison.")
            args = "v0: u64, v2: u64, tails: Option<impl FnOnce() -> (u64, u64)>"
            if f"pub fn lazy_ordering_{symbol}({args}) -> ::core::cmp::Ordering" not in source:
                raise SystemExit("Missing or changed late tail comparison.")
        if (module, name) == ("winner", "step"):
            if f"pub mod active_{symbol}" not in source:
                raise SystemExit("Missing active counter for the winner probe.")
        if module in ("tally", "ordinal") and name == "advance":
            if f"pub mod slot_{symbol}" not in source:
                raise SystemExit(f"Missing checked slot for {module}.")
        if (module, name) == ("posting", "full"):
            if f"pub mod slot_{symbol}" not in source or "pub fn precedes(self, end: u64) -> bool" not in source:
                raise SystemExit("Missing checked successor predicate.")
            if "pub fn check<const N: usize>(pairs: [(u64, u64); N]) -> [bool; N]" not in source:
                raise SystemExit("Missing fresh slot checks.")
        if module == "posting" and name in ("resume", "present"):
            if f"pub fn order_{symbol}(order: ::core::cmp::Ordering) -> bool" not in source:
                raise SystemExit("Missing native ordering predicate.")
        if module == "histogram" or (module, name) in (
            ("tally", "accumulate"), ("posting", "rows"), ("posting", "values"),
        ):
            if f"pub fn overflowing_{symbol}({args}) -> (u64, bool)" not in source:
                raise SystemExit(f"Missing unsigned sum and carry for {symbol}.")
            if f"pub fn checked_{symbol}({args}) -> Option<u64>" not in source:
                raise SystemExit(f"Missing checked sum for {symbol}.")
        if (module, name) == ("request", "ranks"):
            prefix = f"pub fn prefix_{symbol}<'a>(v0: bool, v1: impl FnOnce() -> Option<&'a [u8]>)"
            if f"{prefix} -> bool" not in source:
                raise SystemExit("Missing guarded prefix comparison.")
        if (module, name) == ("request", "selective"):
            args = "v0: u64, v1: u64, v2: bool"
        if (module, name) == ("intake", "dictionary"):
            args = "v0: u64, v1: bool, v2: u64"
        if (module == "lowest" or (module, name) in (
            ("remaining", "empty"), ("request", "within"), ("request", "selective"),
            ("request", "small_page"),
            ("intake", "dictionary"), ("offset", "enough"), ("eligibility", "exact"),
            ("tiny", "admit"), ("sample", "start"), ("sample", "full"),
            ("ordinal", "nonempty"), ("ordinal", "partition"),
            ("sparse", "below"), ("sparse", "scheduled"),
            ("posting", "repeated"), ("posting", "scalar"),
            ("posting", "covers"), ("posting", "resume"),
            ("posting", "nonempty"), ("posting", "smaller"),
            ("posting", "visit"), ("posting", "over"), ("posting", "replace"),
            ("posting", "empty"), ("posting", "by_value"),
            ("posting", "batch"), ("posting", "edge"), ("posting", "present"),
        )) and (
            f"pub fn predicate_{symbol}({args}) -> bool" not in source
        ):
            raise SystemExit(f"Missing native predicate for {name}.")
        inline.append(source)
    c_source = emitted["source"]
    if module == "model":
        # Retain the original C symbols for direct comparison.
        prefix = "/* Regenerate with python3 regenerate.py --write. Use the Rust ABI names. */\n"
        for name in ABI:
            prefix += f"#define makoto_6kasumi_5model_{name} kasumi_model_{name}\n"
        c_source = prefix + "\n" + c_source
        return {"model.c": c_source.encode(), "model.rs": "\n".join(inline).encode()}
    if module in ("topk", "predicate"):
        return {f"{module}/{module}.c": c_source.encode()}
    folder = "tuples" if module == "tuple" else module
    return {f"{folder}/{module}.c": c_source.encode(),
            f"{folder}/inline.rs": "\n".join(inline).encode()}


def regenerate(work, module):
    for tool in ("kamotsu", "makotoc"):
        path = shutil.which(tool)
        if not path:
            raise SystemExit(f"Missing {tool} on PATH. See makoto/README.md.")
        shutil.copy(path, work / tool)
    kamotsu, fitted = work / "kamotsu", work / "fitted"
    if module == "tuple":
        prepare_tuples(kamotsu, fitted)
    elif module == "decimal":
        prepare_decimal(kamotsu, fitted)
    elif module == "exact":
        prepare_exact(kamotsu, fitted)
    elif module == "rank":
        prepare_rank(kamotsu, fitted)
    elif module == "cost":
        prepare_cost(kamotsu, fitted)
    elif module == "packed":
        prepare_packed(kamotsu, fitted)
    elif module == "words":
        prepare_words(kamotsu, fitted)
    elif module == "cursor":
        prepare_cursor(kamotsu, fitted)
    elif module == "cutoff":
        prepare_cutoff(kamotsu, fitted)
    elif module == "bounds":
        prepare_bounds(kamotsu, fitted)
    elif module == "winner":
        prepare_winner(kamotsu, fitted)
    elif module == "lowest":
        prepare_lowest(kamotsu, fitted)
    elif module == "admission":
        prepare_admission(kamotsu, fitted)
    elif module == "remaining":
        prepare_remaining(kamotsu, fitted)
    elif module == "direction":
        prepare_direction(kamotsu, fitted)
    elif module == "request":
        prepare_request(kamotsu, fitted)
    elif module == "intake":
        prepare_intake(kamotsu, fitted)
    elif module == "tally":
        prepare_tally(kamotsu, fitted)
    elif module == "histogram":
        prepare_histogram(kamotsu, fitted)
    elif module == "residual":
        prepare_residual(kamotsu, fitted)
    elif module == "offset":
        prepare_offset(kamotsu, fitted)
    elif module == "eligibility":
        prepare_eligibility(kamotsu, fitted)
    elif module == "tiny":
        prepare_tiny(kamotsu, fitted)
    elif module == "schedule":
        prepare_schedule(kamotsu, fitted)
    elif module == "sample":
        prepare_sample(kamotsu, fitted)
    elif module == "ordinal":
        prepare_ordinal(kamotsu, fitted)
    elif module == "sparse":
        prepare_sparse(kamotsu, fitted)
    elif module == "posting":
        prepare_posting(kamotsu, fitted)
    elif module == "primary":
        prepare_primary(kamotsu, fitted)
    elif module == "field":
        prepare_field(kamotsu, fitted)
    elif module == "topk":
        prepare_topk(kamotsu, fitted)
    elif module == "predicate":
        prepare_predicate(kamotsu, fitted)
    elif module == "joint":
        prepare_joint(kamotsu, fitted)
    else:
        learn_model(kamotsu, work, fitted)
    base = [kamotsu, "--package", fitted]
    subprocess.run([*base, "test", "--native"], check=True)
    build = [*base, "build", "--release", "--unreviewed", "--native-proofs"]
    subprocess.run(build, check=True)
    release = fitted / "target/release"
    subprocess.run(
        [*base, "verify", "--unreviewed", release / "kasumi.ofuda", release / "kasumi"],
        check=True,
    )
    generation = release.resolve()
    subprocess.run([*build, "--locked"], check=True)
    if generation != release.resolve():
        raise SystemExit("Locked rebuild produced a different release generation.")

    return library_sources(work / "makotoc", fitted, module)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    packages = parser.add_mutually_exclusive_group()
    packages.add_argument("--tuples", dest="module", action="store_const", const="tuple",
                          help="check the ordered tuple library")
    packages.add_argument("--decimal", dest="module", action="store_const", const="decimal",
                          help="check the short decimal library")
    packages.add_argument("--exact", dest="module", action="store_const", const="exact",
                          help="check the exact aggregation library")
    packages.add_argument("--rank", dest="module", action="store_const", const="rank",
                          help="check search score and document ID ordering")
    packages.add_argument("--counts", dest="module", action="store_const", const="cost",
                          help="check grouped-count planning costs")
    packages.add_argument("--packed", dest="module", action="store_const", const="packed",
                          help="check packed membership for grouped counts")
    packages.add_argument("--words", dest="module", action="store_const", const="words",
                          help="check word comparisons for grouped-count classification")
    packages.add_argument("--cursor", dest="module", action="store_const", const="cursor",
                          help="check forward cursor decisions for grouped counts")
    packages.add_argument("--cutoff", dest="module", action="store_const", const="cutoff",
                          help="check grouped-count classification and posting walk cutoffs")
    packages.add_argument("--bounds", dest="module", action="store_const", const="bounds",
                          help="check whole-collection posting length bounds")
    packages.add_argument("--winner", dest="module", action="store_const", const="winner",
                          help="check winner counting and early stopping in ranked posting probes")
    packages.add_argument("--lowest", dest="module", action="store_const", const="lowest",
                          help="check the cutoff and replacement decisions for lowest counts")
    packages.add_argument("--admission", dest="module", action="store_const", const="admission",
                          help="check heap admission and capacity growth for ranked counts")
    packages.add_argument("--remaining", dest="module", action="store_const", const="remaining",
                          help="check remaining match accounting for ranked counts")
    packages.add_argument("--direction", dest="module", action="store_const", const="direction",
                          help="check sort eligibility and tie direction for count ranking")
    packages.add_argument("--request", dest="module", action="store_const", const="request",
                          help="check count requests, posting eligibility and ordered page decisions")
    packages.add_argument("--intake", dest="module", action="store_const", const="intake",
                          help="check IN operand and dictionary eligibility")
    packages.add_argument("--tally", dest="module", action="store_const", const="tally",
                          help="check distinct posting and match accounting for IN")
    packages.add_argument("--histogram", dest="module", action="store_const", const="histogram",
                          help="check partial bin merges and singleton increments for IN")
    packages.add_argument("--residual", dest="module", action="store_const", const="residual",
                          help="check residual lookup eligibility and hit selection")
    packages.add_argument("--offset", dest="module", action="store_const", const="offset",
                          help="check the shared byte prefix and classifier word offset")
    packages.add_argument("--eligibility", dest="module", action="store_const", const="eligibility",
                          help="check the classifier's per-key suffix and prefix word eligibility")
    packages.add_argument("--tiny", dest="module", action="store_const", const="tiny",
                          help="check tiny ID admission and fixed-width comparison eligibility")
    packages.add_argument("--schedule", dest="module", action="store_const", const="schedule",
                          help="check posting run probes, backoff and seed accounting")
    packages.add_argument("--sample", dest="module", action="store_const", const="sample",
                          help="check the eight-seed sample and fallback decisions")
    packages.add_argument("--ordinal", dest="module", action="store_const", const="ordinal",
                          help="check nonempty string ordinals and the rank cutoff")
    packages.add_argument("--sparse", dest="module", action="store_const", const="sparse",
                          help="check sparse range cutoffs and posting eligibility")
    packages.add_argument("--posting", dest="module", action="store_const", const="posting",
                          help="check grouped posting selection, refills, intersections and range counting")
    packages.add_argument("--primary", dest="module", action="store_const", const="primary",
                          help="check primary directory order, candidate limits and result growth")
    packages.add_argument("--field", dest="module", action="store_const", const="field",
                          help="check the fitted leaves, exceptions and windows of a learned field")
    packages.add_argument("--topk", dest="module", action="store_const", const="topk",
                          help="check the selection of the best counts and the resumable heapsort")
    packages.add_argument("--predicate", dest="module", action="store_const", const="predicate",
                          help="check the flat programs of filters and the words of numbers")
    packages.add_argument("--joint", dest="module", action="store_const", const="joint",
                          help="check the changes and sums of a joint count table")
    parser.set_defaults(module="model")
    parser.add_argument("--write", action="store_true", help="replace generated code after verification")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        results = regenerate(Path(tmp), args.module)
    for filename, result in results.items():
        path = HERE / filename
        if args.write:
            path.write_bytes(result)
            print(f"Updated {filename}.")
        elif path.read_bytes() != result:
            raise SystemExit(f"{filename} differs. Review tool versions before using --write.")
        else:
            print(f"Verified {filename} byte for byte.")


if __name__ == "__main__":
    main()
