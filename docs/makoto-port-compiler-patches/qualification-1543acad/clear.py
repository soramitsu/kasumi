"""clear.py REPRODUCER EMIT.json: every inline definition of the reproducer must stay clear of its #[clear_registers] functions."""
import json, re, sys
src = open(sys.argv[1]).read(); d = json.load(open(sys.argv[2]))
fns = {m[3]: (bool(m[1]), bool(m[2]), m[4]) for m in re.finditer(r'(#\[clear_registers\]\n)?(pub )?fn (\w+)\([^\n]*?\)(?: -> \w+)? (\{[^\n]*)', src)}
calls = {f: {g for g in fns if g != f and re.search(r'\b%s\(' % g, b)} for f, (_, _, b) in fns.items()}
def reach(f, seen=()): return {f}.union(*(reach(g) for g in calls[f]))
want = sorted(f for f, (_, pub, _) in fns.items() if pub and not any(fns[g][0] for g in reach(f)))
bad = 0
for mode in ("release", "checked"):
    keys = {k: next(f for f in sorted(fns, key=len, reverse=True) if k.endswith("_" + f)) for k in d[mode].get("rust_inline") or {}}
    got = sorted(set(keys.values())); reached = [f for f in got if any(fns[g][0] for g in reach(f))]
    c = d[mode]["source"]; exports = [f for f, (_, pub, _) in fns.items() if pub and re.search(r'makoto_\w*_%s\(' % f, c)]
    print(f"{mode}: inline definitions {got}; that reach a marked function {reached}; expected {want}; C exports {len(exports)} of {sum(p for _, p, _ in fns.values())}; zero_call_used_regs in C {c.count('zero_call_used_regs')}")
    bad += bool(reached) + (mode == "release" and got != want)
print("PASS" if not bad else "FAIL"); sys.exit(bool(bad))
