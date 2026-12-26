#!/usr/bin/env python3
"""Recomputes every table cell of kv-directory.md from its raw files with code of
its own (nothing of summarize.py) and compares it with the text of the report.

usage: recompute.py DIRECTORY_OF_THE_REPORT"""
import math, re, sys
from pathlib import Path
from statistics import median

D = Path(sys.argv[1])
report = (D / "kv-directory.md").read_text()


def load(name):
    runs, run = [], None
    for line in (D / f"kv-directory-{name}.txt").read_text().splitlines():
        if re.fullmatch(r"RUN \d+", line):
            run = {}
            runs.append(run)
        elif line.startswith(("KERNEL ", "CORE ")):
            kind, case, *rest = line.split()
            data = dict(x.split("=") for x in rest)
            core = data.pop("core", "all")
            key = case, core if kind == "CORE" else "all"
            assert key not in run, key
            run[key] = {k: float(v) for k, v in data.items()}
    return runs


F = {n: load(n) for n in ("shipping", "established", "trial", "first", "second", "second-established", "second-trial")}
def cases(name): return list(dict.fromkeys(c for r in F[name] for c, k in r if k == "all"))
def ratios(name, case, core="all", key="cpu_ratio", least=5):
    out = [r[case, core][key] for r in F[name] if (case, core) in r and (core == "all" or r[case, core]["pairs"] >= least)]
    return out
def mid(name, case, core="all", key="cpu_ratio"):
    v = ratios(name, case, core, key)
    return median(v) if v else None


for n in F: print(n, "runs", len(F[n]), "cases", len(cases(n)), "per run", [sum(k == "all" for _, k in r) for r in F[n]])
checked = wrong = 0
def cell(where, text, value):
    global checked, wrong
    checked += 1
    if text != value:
        wrong += 1
        print("DIFFERENT", where, "report", text, "recomputed", value)


# The seven shape tables, in the order shipping, trial, established.
sections = {"shipping": report.index("## Release profile"), "trial": report.index("## A faster Rust side"),
            "established": report.index("## Without cross-unit inlining")}
for name, start in sections.items():
    end = min([p for p in sections.values() if p > start] + [report.index("## Is search alone")] )
    part = report[start:end]
    seen = set()
    for table in re.findall(r"\| (?:Operation|Read) \|.*?(?:\n\n)", part + "\n\n", flags=re.S):
        rows = [[c.strip(" `") for c in line.strip("|").split("|")] for line in table.strip().splitlines()]
        head = [h.strip(" `") for h in rows[0]]
        for row in rows[2:]:
            for shape, text in zip(head[1:], row[1:]):
                case = f"{row[0]}/{shape}"
                if text == "–":
                    assert case not in cases(name)
                    continue
                seen.add(case)
                cell(f"{name} {case}", text, f"{mid(name, case):.3f}")
    print(name, "cases in tables", len(seen), "missing", set(cases(name)) - seen)
G = {"Validate a page": ["validate"], "Search a page": ["search-hit", "search-miss"], "Select a child by key": ["child"],
     "Select a child by rank": ["rank"], "Add up child counts": ["sum"], "Compare with the parent's keys": ["range"],
     "Find an entry by number": ["nth"], "Point reads": ["get-hit", "get-miss", "get-uncached"],
     "Next and previous record": ["next", "previous"], "Reads by rank": ["at-ordinal", "ordinal-after"],
     "Walks": ["ascend-leaf", "descend-100"]}
G["All"] = [x for v in G.values() for x in v]
for line in report.splitlines():
    c = [x.strip() for x in line.strip("|").split("|")]
    if c[0] in G and len(c) == 8:
        sel = [x for x in cases("shipping") if x.split("/")[0] in G[c[0]]]
        cell(c[0] + " count", c[1], str(len(sel)))
        i = 2
        for name in ("shipping", "established", "trial"):
            for core in ("all", "P"):
                v = [m for m in (mid(name, x, core) for x in sel) if m is not None]
                g = math.exp(sum(map(math.log, v)) / len(v))
                cell(f"{c[0]} {name} {core} ({len(v)} cases)", c[i], f"{g:.3f} ({min(v):.3f}–{max(v):.3f})")
                i += 1
print("cells checked", checked, "different", wrong)
log = (D / "kv-directory-load.txt").read_text()
for name in ("shipping", "established", "trial"):
    med = [mid(name, c, key="control_ratio") for c in cases(name)]
    one = [r[k]["control_ratio"] for r in F[name] for k in r if k[1] == "all"]
    p, e, x = (sum(r[k][f"{q}_pairs"] for r in F[name] for k in r if k[1] == "all") for q in ("performance", "efficiency", "mixed"))
    t = p + e + x
    loads = [float(a) for a in re.findall(rf"^{name} .*load averages?: ([\d.]+)", log, flags=re.M)]
    ex = re.findall(rf"^{name} run=\d+ \w+ exit (\d+)", log, flags=re.M)
    print(name, f"control medians {min(med):.3f}-{max(med):.3f} single {min(one):.3f}-{max(one):.3f} P/E/both {100*p/t:.1f} {100*e/t:.1f} {100*x/t:.1f} load {min(loads):.0f}-{max(loads):.0f} exits {len(ex)} nonzero {[a for a in ex if a != '0']}")
def rng(name, pred, key="cpu_ratio"):
    v = [mid(name, c, key=key) for c in cases(name) if pred(*c.split("/"))]
    return f"{min(v):.3f}-{max(v):.3f} (n={len(v)})"
few = lambda s: s.endswith("few")
print("search ns full Makoto", rng("shipping", lambda o, s: o.startswith("search") and not few(s), "cpu_makoto_ns"), "Rust", rng("shipping", lambda o, s: o.startswith("search") and not few(s), "cpu_rust_ns"))
print("search ns few Makoto", rng("shipping", lambda o, s: o.startswith("search") and few(s), "cpu_makoto_ns"), "Rust", rng("shipping", lambda o, s: o.startswith("search") and few(s), "cpu_rust_ns"))
print("cached get shipping", rng("shipping", lambda o, s: o in ("get-hit", "get-miss")), "trial", rng("trial", lambda o, s: o in ("get-hit", "get-miss")))
print("uncached shipping", rng("shipping", lambda o, s: o == "get-uncached"), "trial", rng("trial", lambda o, s: o == "get-uncached"))
reads = {"get-hit", "get-miss", "get-uncached", "next", "previous", "descend-100", "ascend-leaf", "at-ordinal", "ordinal-after"}
for n in ("shipping", "trial"):
    print(n, "validate w/o few", rng(n, lambda o, s: o == "validate" and not few(s)), "validate all", rng(n, lambda o, s: o == "validate"), "search", rng(n, lambda o, s: o.startswith("search")), "reads", rng(n, lambda o, s: o in reads))
    print(n, "cases above 1:", sum(mid(n, c) > 1 for c in cases(n)), "not:", [(c, mid(n, c)) for c in cases(n) if mid(n, c) <= 1])
for n in ("second", "second-established", "second-trial", "first"):
    for o in ("rank", "sum"): print(n, o, rng(n, lambda a, s: a == o))
for c in ("nth/leaf-few", "rank/branch-few"): print("trial", c, "Makoto", mid("trial", c, key="cpu_makoto_ns"), "Rust", mid("trial", c, key="cpu_rust_ns"), "ratios", ratios("trial", c))
for o in (["search-hit", "search-miss"], ["get-hit", "get-miss", "get-uncached"], ["next", "previous"], ["at-ordinal", "ordinal-after"], ["ascend-leaf", "descend-100"]):
    v = []
    for c in cases("shipping"):
        if c.split("/")[0] in o:
            m, r = mid("shipping", c, key="cpu_makoto_ns"), mid("shipping", c, key="cpu_rust_ns")
            v.append((1 - mid("trial", c) / mid("shipping", c)) / (1 - 1 / mid("shipping", c)))
    print("share of the saved time open to Rust", o[0], f"median {median(v):.2f} range {min(v):.2f}-{max(v):.2f}")
