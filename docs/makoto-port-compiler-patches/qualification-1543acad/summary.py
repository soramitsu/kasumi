"""summary.py A B: compare two regeneration runs (logs/regen-X, artefacts/X) package by package."""
import collections, hashlib, json, pathlib, re, sys
W = pathlib.Path(__file__).parent; runs = sys.argv[1:3]
ALL = "model tuple decimal exact rank cost packed words cursor cutoff bounds winner lowest admission remaining direction request intake tally histogram residual offset eligibility tiny schedule sample ordinal sparse posting primary field pages directory".split()
def flat(d, p=""):
    if isinstance(d, dict): return {k: v for a, b in d.items() for k, v in flat(b, f"{p}.{a}" if p else a).items()}
    return {p: json.dumps(d, sort_keys=True)}
def read(run, m):
    t = (W / f"logs/regen-{run}/{m}.log").read_text(errors="replace"); a = W / f"artefacts/{run}/{m}"; r = {}
    last = lambda p: (re.findall(p, t) or ["-"])[-1]
    r["obligations"] = last(r"generated (\d+) obligations"); r["accepted"] = last(r"replay accepted all (\d+) obligations")
    r["examples"] = last(r"(\d+ of \d+) tests and examples passed"); r["native"] = last(r"Native  (\d+ agree with the interpreter, \d+ disagree, \d+ not run natively)")
    r["controls"] = t.count("Negative control passed"); r["searches"] = (re.findall(r"native witnesses for \w+: (\d+ searches, \d+ replays, \d+ cache hits)", t) or ["-"])[0]
    r["rejected"] = sum(map(int, re.findall(r"(\d+) rejected candidates", t))); r["exit"] = last(r"RESULT \w+ (passed|FAILED) \d+ s"); r["learn"] = sorted(set(re.findall(r"sha256:[0-9a-f]{64}(?=.*learn)", t)))
    o = json.loads((a / "kasumi.ofuda").read_text()); r["ofuda"] = flat({k: v for k, v in o.items() if k not in ("obligations",)})
    r["goals"] = {x["id"]: json.dumps({k: v for k, v in x.items() if k not in ("evidence", "proof")}, sort_keys=True) for x in o["obligations"]}
    r["obl"] = {x["id"]: x for x in o["obligations"]}
    r["emit"] = json.loads((a / "emit.json").read_text()); r["files"] = {str(p.relative_to(a)): hashlib.sha256(p.read_bytes()).hexdigest() for p in a.rglob("*") if p.is_file() and "evidence" not in str(p)}
    ev = {}
    for p in (a / "kasumi.evidence").iterdir():
        e = json.loads(p.read_text()); ev[e["id"]] = e
    r["ev"] = ev; r["profiles"] = collections.Counter(e["profile"] for e in ev.values()); return r
tot = collections.defaultdict(collections.Counter); fields = collections.Counter(); evf = collections.Counter(); values = {}
print(f"package      obligations        examples            native agree  controls     artifact emit.json proofs(changed beyond base)  [{runs[0]} | {runs[1]}]")
for m in ALL:
    try: a, b = (read(x, m) for x in runs)
    except FileNotFoundError as e: print(f"{m:12} missing {e.filename}"); continue
    for x, r in zip(runs, (a, b)):
        tot[x]["packages"] += 1; tot[x]["obligations"] += int(r["accepted"]); tot[x]["controls"] += r["controls"]; tot[x]["examples"] += int(r["examples"].split()[0]) if r["examples"] != "-" else 0
        tot[x]["native agree"] += int(r["native"].split()[0]) if r["native"] != "-" else 0; tot[x]["rejected candidates"] += r["rejected"]
        for p, n in r["profiles"].items(): tot[x]["evidence " + p] += n
    diff = lambda k: sorted(f for f in set(a[k]) | set(b[k]) if a[k].get(f) != b[k].get(f))
    for f in diff("ofuda"): fields[f] += 1; values.setdefault(f, (a["ofuda"].get(f), b["ofuda"].get(f)))
    goals = diff("goals"); core = 0
    for i in set(a["ev"]) | set(b["ev"]):
        x, y = a["ev"].get(i), b["ev"].get(i)
        if x is None or y is None: evf["only in one run"] += 1; core += 1; continue
        d = [k for k in set(x) | set(y) if x.get(k) != y.get(k)]
        for k in d: evf[k] += 1
        core += bool(set(d) - {"base"})
    emit = [k for k in a["emit"] if a["emit"][k] != b["emit"].get(k)]
    print(f"{m:12} {a['obligations']}/{a['accepted']} {b['obligations']}/{b['accepted']} | {a['examples']} {b['examples']} | {a['native'].split()[0]} {b['native'].split()[0]} | {a['controls']} {b['controls']} | {a['exit']} {b['exit']} | "
          f"{'same' if a['files'].get('kasumi') == b['files'].get('kasumi') else 'DIFF'} | {','.join(emit) or 'same'} | goals {len(goals)} proofs {core} | searches {a['searches']} {b['searches']}{' other files ' + str([f for f in diff('files') if f not in ('kasumi.ofuda','emit.json','Kamotsu.lock')]) if [f for f in diff('files') if f not in ('kasumi.ofuda','emit.json','Kamotsu.lock')] else ''}")
for x in runs: print(x, dict(tot[x]))
print("Ofuda fields that differ (packages):", dict(fields)); print("Evidence fields that differ (objects):", dict(evf))
for f, (x, y) in values.items(): print(f"  {f}\n    {str(x)[:200]}\n    {str(y)[:200]}")
