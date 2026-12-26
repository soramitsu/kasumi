#!/usr/bin/env python3
"""Plants defects in private copies of milestone 56 and runs the crate's own tests.
usage: plant.py FROZEN_TREE WORK_DIR WORKERS"""
import os, re, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
FROZEN, WORK, WORKERS = Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3])
Q = "crates/kasumi-query/"
C, P, O, G, L = Q + "makoto/topk/topk.c", Q + "src/group_counts/topk.rs", Q + "src/topk.rs", Q + "src/group_counts.rs", Q + "src/lib.rs"
def fn(n, a, b): return (C, rf"^static .*\bmk_fn{n}\(.*\{{$", a, b)
def rs(p, a, b): return (p, None, a, b)
DEFECTS = [
 # the C
 ("C greater: equal children go left", fn(8, "(v7) <= (uint64_t)(v10)", "(v7) < (uint64_t)(v10)")),
 ("C greater: the last lone child compared one late", fn(8, "(v2) < (uint64_t)(v3)", "(v2) + 1 < (uint64_t)(v3)")),
 ("C settle: stops only above the child", fn(9, "(v1) >= (uint64_t)(v12)", "(v1) > (uint64_t)(v12)")),
 ("C settle: child index 2i+2", fn(9, "v18 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(UINT64_C(1)), 64);", "v18 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(UINT64_C(2)), 64);")),
 ("C rise: stops at equal parent only below", fn(10, "(v2) <= (uint64_t)(v11)", "(v2) < (uint64_t)(v11)")),
 ("C rise: parent is i/2", fn(10, "v8 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);", "v8 = v3;")),
 ("C word: place shifted by 15", fn(11, "(v1) * (uint64_t)(UINT64_C(65536))", "(v1) * (uint64_t)(UINT64_C(32768))")),
 ("C fill: end not noticed before an offer", fn(12, "v24 = ((v7) == (UINT64_C(0)));", "v24 = 0;")),
 ("C fill: a count equal to the rest is corrupt", fn(12, "(v20) > (uint64_t)(v7)", "(v20) >= (uint64_t)(v7)")),
 ("C fill: asks for room one slot early", fn(12, "(v29) >= (uint64_t)(v30)", "(v29) + 1 >= (uint64_t)(v30)")),
 ("C fill: ascending key when descending", fn(12, "v32 = !(((v5) == (UINT64_C(0))));", "v32 = 0;")),
 ("C fill: count not subtracted", fn(12, "v45 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v20), 64);", "v45 = v7;")),
 ("C fill: the final code 1 is lost", fn(12, "v47 = ((v7) == (UINT64_C(0)));", "v47 = 0;")),
 ("C fill: limit 2^28 on counts halved", fn(12, "UINT64_C(268435456)", "UINT64_C(134217728)")),
 ("C fill: limit 2^20 on places halved", fn(12, "UINT64_C(1048576)", "UINT64_C(524288)")),
 ("C closed: descending needs less than the cutoff", fn(13, "(v1) <= (uint64_t)(v9)", "(v1) < (uint64_t)(v9)")),
 ("C closed: ascending stops at 2", fn(13, "v8 = ((v3) == (UINT64_C(1)));", "v8 = ((v3) <= (UINT64_C(2)));")),
 ("C closed: ascending never stops at 1", fn(13, "v8 = ((v3) == (UINT64_C(1)));", "v8 = 0;")),
 ("C closed: ascending ignores an empty rest", fn(13, "v6 = ((v1) == (UINT64_C(0)));", "v6 = 0;")),
 ("C replace: equal keys replace", fn(14, "(v32) < (uint64_t)(v33)", "(v32) <= (uint64_t)(v33)")),
 ("C replace: slot of the note is off by one", fn(14, "v42 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(v41), 32);", "v42 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(v41 ^ 1), 32);")),
 ("C replace: passed offers not subtracted", fn(14, "v48 = ((v4) == (UINT64_C(0)));", "v48 = 0;")),
 ("C replace: passed offers subtracted when descending", fn(14, "v48 = ((v4) == (UINT64_C(0)));", "v48 = 1;")),
 ("C replace: a count above the rest is no error", fn(14, "v26 = ((uint64_t)(v22) > (uint64_t)(v5));", "v26 = 0;")),
 ("C offer: notes of an earlier call kept", fn(6, "(*v3).f5 = UINT64_C(0);", ";")),
 ("C offer: does not go on to replace", fn(6, "v44 = ((uint64_t)(v42) < (uint64_t)(v43));", "v44 = 1;")),
 ("C sift: takes the left of unequal children", fn(15, "(v10) < (uint64_t)(v13)", "(v10) > (uint64_t)(v13)")),
 ("C sift: the lone last child is forgotten", fn(15, "v20 = ((uint64_t)(v4) < (uint64_t)(v19));", "v20 = 0;")),
 ("C sift: a comparison of the first loop not counted", fn(15, "v18 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);", "v18 = v5;")),
 ("C sift: climbs past the place", fn(15, "(v22) < (uint64_t)(v31)", "(v22) > (uint64_t)(v31)")),
 ("C gather: stops one node early", fn(16, "(v6) > (uint64_t)(UINT64_C(0))", "(v6) > (uint64_t)(UINT64_C(1))")),
 ("C gather: budget ignored", fn(16, "v10 = ((uint64_t)(v7) < (uint64_t)(v2));", "v10 = 1;")),
 ("C empty: extraction not counted", fn(17, "v26 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);", "v26 = v6;")),
 ("C empty: one extraction too many", fn(17, "(v7) > (uint64_t)(v3)", "(v7) >= (uint64_t)(v3)")),
 ("C empty: budget ignored", fn(17, "v12 = ((uint64_t)(v6) < (uint64_t)(v2));", "v12 = 1;")),
 ("C drain: ends with two words left", fn(7, "v27 = ((uint64_t)(v26) <= (uint64_t)(UINT64_C(1)));", "v27 = ((uint64_t)(v26) <= (uint64_t)(UINT64_C(2)));")),
 # the selection's host
 ("host: threshold after a full page one too low", rs(P, "(low, span) = (worst + 1, COUNTS);", "(low, span) = (worst, COUNTS);")),
 ("host: threshold after a full page one too high", rs(P, "(low, span) = (worst + 1, COUNTS);", "(low, span) = (worst + 2, COUNTS);")),
 ("host: ascending threshold one too low", rs(P, "span = worst;", "span = worst - 1;")),
 ("host: ascending counted pages use a threshold too", rs(P, "} else if !counted {\n                    span = worst;", "} else {\n                    span = worst;")),
 ("host: limit 1 keeps the later of equal counts", rs(P, "(low, span) = (count + 1, COUNTS);", "(low, span) = (count, COUNTS);")),
 ("host: limit 1 ascending keeps the later of equal counts", rs(P, "span = count;", "span = count + 1;")),
 ("host: scan ends one group of one early", rs(P, "if ones == limit {", "if ones + 1 == limit {")),
 ("host: scan never ends at ones", rs(P, "if ones == limit {", "if ones == limit + limit {")),
 ("host: empty postings offered on counted pages", rs(P, "(usize::from(counted), usize::MAX)", "(0, usize::MAX)")),
 ("host: one check too few at the end of a counted page", rs(P, "(last + 1 + usize::from(counted)).min(total)", "(last + 1).min(total)")),
 ("host: one check too many at the end of a counted page", rs(P, "(last + 1 + usize::from(counted)).min(total)", "last + 1 + usize::from(counted)")),
 ("host: checks before a growth not made", rs(P, "observe(self.cancellation, seen - checked)?;\n                        checked = seen;\n", "checked = seen;\n")),
 ("host: checks before a growth made again", rs(P, "observe(self.cancellation, seen - checked)?;\n                        checked = seen;\n", "observe(self.cancellation, seen - checked)?;\n")),
 ("host: checks before the corruption error not made", rs(P, "let seen = place(scan.used) + 1;\n                        observe(self.cancellation, seen - checked)?;\n                        return", "return")),
 ("host: growth by one slot", rs(P, "page.slots.saturating_mul(2).max(1).min(limit)", "(page.slots + 1).min(limit)")),
 ("host: old bytes released before the new are reserved", rs(P, "self.memory.reserve(next_bytes)?;\n                        page.grow(next);\n                        self.memory.release(bytes)?;", "self.memory.release(bytes)?;\n                        self.memory.reserve(next_bytes)?;\n                        page.grow(next);")),
 ("host: buffer admitted by words of 8 bytes", rs(P, "vec_bytes::<(usize, usize, &Scalar)>", "vec_bytes::<u64>")),
 ("host: page buffer released before the insertions", rs(P, "        self.memory.release(iterator_bytes)?;\n        for i in 0..scan.len as usize {", "        self.memory.release(iterator_bytes)?;\n        self.memory.release(bytes)?;\n        bytes = 0;\n        for i in 0..scan.len as usize {")),
 ("host: insertions without a check", rs(P, "            self.cancellation.check()?;\n            let word", "            let word")),
 ("host: insertions in reverse array order", rs(P, "for i in 0..scan.len as usize {", "for i in (0..scan.len as usize).rev() {")),
 ("host: page of 33 and more slots loses its first keys", rs(P, "self.large_keys.extend_from_slice(self.small_keys.held());", "let first = self.small_keys.held()[0]; self.large_keys.extend(self.small_keys.held().iter().map(|_| first));")),
 ("host: pages of 65,537 groups accepted", rs(P, "(1..=SLOTS).contains(&rank.limit)", "(1..=SLOTS + 1).contains(&rank.limit)")),
 ("host: 2^20 + 1 postings accepted", rs(P, "values <= PLACES", "values <= PLACES + 1")),
 ("host: more postings than matches accepted", rs(P, "&& values <= matched\n", "\n")),
 ("host: filtered queries accepted", rs(P, "&& matches!(self.filtered, Filtered::Ordered)\n", "\n")),
 ("host: a posting longer than 2^28 accepted", rs(P, "&& self.field.max_posting_len < COUNTS\n", "\n")),
 # the order of groups
 ("rank: ties of a multi-field map by the first field", rs(O, "GroupSort::Group(_) if order.layout.len() == 1", "GroupSort::Group(_) if order.layout.len() >= 1")),
 ("rank: any aggregate taken as a count", rs(O, "    if aggregates[*index].function != AggregateFunction::Count {\n        return None;\n    }\n", "")),
 ("rank: another count among the ties ignored", rs(O, "GroupSort::Value(other) if other == index => {}", "GroupSort::Value(_) => {}")),
 ("rank: reversed ties ignored", rs(O, "return Some((*index, *descending, *reverse));", "return Some((*index, *descending, false));")),
 ("rank: descending complement off by one", rs(O, "u32::MAX - count", "(u32::MAX - 1).wrapping_sub(count)")),
 ("rank: counts of 2^32 and more cut", rs(O, "let Ok(count) = u32::try_from(count) else {\n            return Ok(None);\n        };", "let count = count as u32;")),
 ("rank: one node of the heap not built", rs(O, "build: len as u64 / 2", "build: (len as u64 / 2).saturating_sub(1)")),
 ("rank: a full sort of two words left out", rs(O, "(len - returned) as u64 } else { 1 }", "(len - returned) as u64 } else { 2 }")),
 ("rank: partial page not reversed", rs(O, "        words[len - returned..].reverse();\n", "")),
 ("rank: partial page from the front", rs(O, "        words.copy_within(len - returned.., 0);\n", "")),
 ("rank: one check too few before the sort", rs(O, "observe(cancellation, len + 1)?;", "observe(cancellation, len)?;")),
 ("rank: steps not observed", rs(O, "        observe(cancellation, steps as usize)?;\n", "")),
 ("rank: last check left out", rs(O, "    cancellation.check()?;\n    let place", "    let place")),
 ("rank: budget 2^20 steps", rs(O, "const BUDGET: u64 = 1024;", "const BUDGET: u64 = 1 << 20;")),
 ("observe: no check in a production build", rs(O, "    if checks > 0 { token.check() } else { Ok(()) }", "    #[cfg(test)]\n    if checks > 0 { return token.check(); }\n    let _ = (token, checks);\n    Ok(())")),
 ("walk: 2^20 entries between two checks", rs(P, "const WALK: usize = 4 * BATCH;", "const WALK: usize = 1 << 20;")),
 # the callers
 ("caller: averages released twice as much scratch", rs(L, "        drop(averages);\n        memory.release(scratch)?;\n        return Ok((entries, chosen, admitted));", "        drop(averages);\n        return Ok((entries, chosen, admitted));")),
 ("caller: ties never reversed", rs(G, "if rank.reverse_ties {\n                fill.select(entries.rev()", "if false {\n                fill.select(entries.rev()")),
 ("caller: descending whole pages not counted", rs(G, "let counted = prefix.is_some() || rank.descending;", "let counted = prefix.is_some();")),
 ("caller: ascending whole pages counted", rs(G, "let counted = prefix.is_some() || rank.descending;", "let counted = true;")),
 ("caller: prefix ignored", rs(G, "let total = prefix.unwrap_or(values);", "let total = values;")),
]
def tree_of(i): return WORK / f"tree{i}"
def light(i):
    tree = tree_of(i)
    if not tree.exists():
        subprocess.run(["rsync", "-a", "--exclude", "target", "--exclude", ".lake", "--exclude", "tmp", f"{FROZEN}/", f"{tree}/"], check=True)
def test(i, only=None):
    env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / f"target{i}"))
    env.pop("RUSTFLAGS", None)
    try:
        d = subprocess.run(["cargo", "test", "--locked", "--offline", "-p", "kasumi-query", "--lib", "--features", "makoto-topk"], cwd=tree_of(i), env=env, capture_output=True, text=True, timeout=900)
        out, code = d.stdout + d.stderr, d.returncode
    except subprocess.TimeoutExpired as e:
        return -1, "timeout", []
    failed = [l.split()[1] for l in out.splitlines() if l.startswith("test ") and "FAILED" in l]
    result = [l for l in out.splitlines() if l.startswith("test result")]
    errors = [l for l in out.splitlines() if l.startswith("error")]
    return code, result[0][13:60] if result else " / ".join(errors[:2]), failed
def attempt(i, item):
    name, (path, scope, a, b) = item
    f = tree_of(i) / path; old = f.read_text(); start = 0
    if scope:
        start = [m for m in re.finditer(scope, old, re.M)][0].start()
    at = old.find(a, start)
    if at < 0: return "NOT APPLICABLE", name, "", []
    # `replace` and `fill` have their loop twice in the C: change both copies.
    if scope:
        end = old.index("\n}\n", start)
        new = old[:start] + old[start:end].replace(a, b) + old[end:]
    else:
        new = old[:at] + b + old[at + len(a):]
    f.write_text(new); begin = time.time()
    try: code, result, failed = test(i)
    finally: f.write_text(old)
    kind = "caught" if failed or code == -1 else "NOT BUILT" if "test result" not in result and "passed" not in result and "FAILED" not in result and "ok" not in result and code else "MISSED" if code == 0 else "caught (abort)"
    return kind, name, f"{result} {time.time() - begin:.0f}s", failed
def main():
    with ThreadPoolExecutor(WORKERS) as pool:
        list(pool.map(light, range(WORKERS)))
        print("unchanged:", list(pool.map(test, range(WORKERS))), flush=True)
        def work(i):
            for item in DEFECTS[i::WORKERS]:
                kind, name, result, failed = attempt(i, item)
                print(f"{kind:14} | {name} | {result} | {len(failed)}: {', '.join(x.removeprefix('group_counts::') for x in failed[:5])}", flush=True)
        list(pool.map(work, range(WORKERS)))
        print("unchanged again:", list(pool.map(test, range(WORKERS))), flush=True)
    print(len(DEFECTS), "defects")
main()
