#!/usr/bin/env python3
"""Runs the crate's tests on edits that the source check accepts.
usage: accepted.py WORK_DIR NAMES.json"""
import json, os, subprocess, sys
from pathlib import Path
W = Path(sys.argv[1]); names = json.loads(Path(sys.argv[2]).read_text())
text = (W / "mutate.py").read_text().replace("\nmain()\n", "\n"); sys.argv = ["x", str(W / "frozen"), str(W / "mt"), "1"]
g = {}; exec(text, g); tree = W / "pt/tree0"
env = dict(os.environ, CARGO_TARGET_DIR=str(W / "target-acc"))
for kind, name, edits in g["E"]:
    if name not in names: continue
    saved = {}
    try:
        for path, a, b in edits:
            f = tree / path; old = f.read_text() if f.exists() else None; saved.setdefault(path, old); f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text((old or "") + b if a == "" else old.replace(a, b, 1))
        locked = [] if any("Cargo" in p for p, *_ in edits) else ["--locked"]
        lock = (tree / "Cargo.lock").read_text()
        d = subprocess.run(["cargo", "test", *locked, "--offline", "-p", "kasumi-query", "--lib", "--features", "makoto-topk"], cwd=tree, env=env, capture_output=True, text=True)
        (tree / "Cargo.lock").write_text(lock)
        out = (d.stdout + d.stderr).splitlines()
        failed = [l.split()[1] for l in out if l.startswith("test ") and "FAILED" in l]
        print(f"exit {d.returncode} | [{kind}] {name} | {next((l[13:70] for l in out if l.startswith('test result')), '') or [l for l in out if l.startswith('error')][:2]} | {len(failed)}: {', '.join(failed[:4])}", flush=True)
    finally:
        for path, old in saved.items():
            if old is None: (tree / path).unlink(missing_ok=True)
            else: (tree / path).write_text(old)
