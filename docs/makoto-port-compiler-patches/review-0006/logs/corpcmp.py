"""corpcmp.py BASE_DRV NEW_DRV CORE_DIR | corpcmp.py --pkg BASE_DRVPKG NEW_DRVPKG DIR...: compare every emitted text."""
import json, re, subprocess, sys
LAZY = re.compile(r"^#\[inline\(always\)\]\n#\[allow\(dead_code\)\]\npub fn lazy_ordering_.*?^\}\n", re.M | re.S)
pkg = sys.argv[1] == "--pkg"; a = sys.argv[1 + pkg:]
def lines(tool):
    cmd = [tool, *a[2:]] if pkg else [tool, "emitcore", a[2]]
    return [json.loads(l) for l in subprocess.run(cmd, capture_output=True, text=True, check=True).stdout.splitlines()]
old, new = lines(a[0]), lines(a[1]); assert len(old) == len(new)
n = same = err = inl = 0; differ = []; other = []
for o, p in zip(old, new):
    key = o.get("dir") or o["name"]; assert key == (p.get("dir") or p["name"])
    if "load" in o: err += 1; assert "load" in p; print("not loaded", key, o["load"][:160]); continue
    O, P = (o, p) if pkg else (o["out"], p["out"]); n += 1
    inl += len(O["release"].get("rust_inline", {})) 
    if O["release"] == P["release"] and O["checked"] == P["checked"]: same += 1; continue
    changed = [k for k in P["release"]["rust_inline"] if O["release"]["rust_inline"].get(k) != P["release"]["rust_inline"][k]]
    clean = {m: {**P[m], **({"rust_inline": {k: LAZY.sub("", v, count=1) for k, v in P[m]["rust_inline"].items()}} if "rust_inline" in P[m] else {})} for m in ("release", "checked")}
    (differ if clean["release"] == O["release"] and P["checked"] == O["checked"] else other).append((key, changed))
print(f"programs {n}, not loaded {err}, inline definitions in the base {inl}, identical output {same}, only the new entry added {len(differ)}, any other difference {len(other)}")
for k, c in differ + other: print(" ", k, c)
