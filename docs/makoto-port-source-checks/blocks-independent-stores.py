#!/usr/bin/env python3
"""Complete stores through live-bench and cold-lookup, makoto-blocks on against off, by thread CPU
time, with an off-against-off and an on-against-on control in every round.
stores.py BIN PROFILE COLD ZSTD LIVE SCRATCH ROUNDS OUT"""
import json, os, resource, subprocess, sys
from pathlib import Path
B, prof, cold, zstd, live, scratch, rounds, out = Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5], Path(sys.argv[6]), int(sys.argv[7]), Path(sys.argv[8])
def run(tool, side, *args, env=None):
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    p = subprocess.run([str(B / f"{tool}-{prof}-{side}"), *map(str, args)], capture_output=True, text=True, env=dict(os.environ, **(env or {})))
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    assert p.returncode == 0, p.stderr[-400:]
    # User time of the whole process, without the kernel, which dominates imports on a busy disk.
    return [dict(json.loads(x), user=after.ru_utime - before.ru_utime) for x in p.stdout.splitlines() if x.startswith("{")]
def med(v): v = sorted(v); n = len(v); return (v[(n - 1) // 2] + v[n // 2]) / 2
n = [0]
def fresh():
    n[0] += 1; d = scratch / f"s{n[0]}-{os.getpid()}"; return str(d)
def cold_read(d, rows): return lambda s: {"cpu_us_per_lookup": min(x["cpu_us_per_lookup"] for x in run("cold", s, "read", d, rows, 20000))}
def live_read(mib, warm): return lambda s: (lambda r: {"point_cpu": r["point_cpu_mean_ns"], "scan_cpu": min(r["scan_cpu_ns"]), "warmup_cpu": r["warmup_cpu_ns"]})(run("live", s, "read", live, 100000, 100000, mib, env={"READ_ONLY_WARMUP": str(warm)})[0])
def cold_build(rows, *z): return lambda s: (lambda r: {"cpu_seconds": r["cpu_seconds"], "user": r["user"]})(run("cold", s, "build", fresh(), rows, *z)[0])
def write(blocks): return lambda s: (lambda r: {"cpu": r["cpu_ns"], "user": r["user"]})(run("live", s, "write", fresh(), blocks, "interval")[0])
CASES = [("cold lookup lz4", cold_read(cold, 200000)), ("cold lookup zstd", cold_read(zstd, 60000)), ("live read, 1 MiB cache", live_read(1, 20000)),
         ("live read, 256 MiB cache", live_read(256, 20000)), ("bulk build lz4", cold_build(40000)), ("bulk build zstd", cold_build(20000, "zstd")), ("write 1,500 blocks", write(1500))]
if sys.argv[9:]: CASES = [c for c in CASES if any(c[0].startswith(a) for a in sys.argv[9:])]
for name, f in CASES:
    r = {}
    for k in range(rounds):
        order = [("on", 0), ("off", 0), ("off", 1), ("on", 1)]
        order = order[k % 4:] + order[:k % 4]
        got = {o: f(o[0]) for o in order}
        for key in got["on", 0]:
            q = r.setdefault(key, {"rust/makoto": [], "off/off": [], "on/on": [], "on": [], "off": []})
            a, b, c, d = got["on", 0][key], got["off", 0][key], got["off", 1][key], got["on", 1][key]
            q["rust/makoto"] += [b / a, c / d]; q["off/off"].append(b / c); q["on/on"].append(a / d); q["on"] += [a, d]; q["off"] += [b, c]
    load = os.getloadavg()
    with out.open("a") as g:
        for key, q in r.items():
            g.write(f"STORE {prof} {name} | {key} rust/makoto={med(q['rust/makoto']):.4f} ({min(q['rust/makoto']):.3f}-{max(q['rust/makoto']):.3f}) off/off={med(q['off/off']):.4f} on/on={med(q['on/on']):.4f} on={med(q['on']):.4g} off={med(q['off']):.4g} rounds={rounds} load={load[0]:.1f}\n")
