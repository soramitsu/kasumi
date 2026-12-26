"""harness_controls.py ACCEPT_WORK: the differential part of accept.sh must refuse wrong prefix entries. Changes the emitted Rust of the
patched tree after the text comparison, so only the execution can notice. ACCEPT_WORK is the work directory of a finished accept.sh."""
import subprocess, sys
from pathlib import Path
w = Path(sys.argv[1]).resolve(); s = (w / "harness.py").read_text()
at = '# 2. Neighbours'; assert s.count(at) == 1
s = s.replace(at, 'CHANGE\n' + at); i, j = s.index("for level, flags, cc, randoms in"), s.index('    (work / "diff.rs")')
s = s[:i] + 'for level, flags, cc, randoms in (("0", [], "-O0", 2000),):\n' + s[j:]
n = w / "neg"; n.mkdir(exist_ok=True)
for t in ("target-base", "target-new", "keys.mkt", "near.mkt"):
    if not (n / t).exists(): (n / t).symlink_to(w / t)
bad = 0
for name, old, new in [("unchanged", "x", "x"), ("little-endian key", "to_be_bytes", "to_le_bytes"), ("last chunk", "first_chunk", "last_chunk"), ("short slice accepted", ".is_some_and(|h|", ".is_none_or(|h|"),
        ("absent key accepted", "v1().is_some_and", "v1().is_none_or"), ("exact length", "b.first_chunk", "b.len() == {W} && b.first_chunk"), ("eager callback", "!v0 || v1().is_some_and(matches)", "v1().is_some_and(matches) || !v0"),
        ("reads the word without a length test", "b.first_chunk::<{W}>().is_some_and(|h| *h == ", "Some(unsafe { &*(b.as_ptr() as *const [u8; {W}]) }).is_some_and(|h| *h == "), ("first byte ignored", "|h| *h == ", "|h| { let mut h = *h; h[0] = b[0]; h } == ")]:
    change = "import re\nfor k, v in new['release']['rust_inline'].items():\n    W = re.search(r'first_chunk::<(\\d+)>', v)[1]\n    new['release']['rust_inline'][k] = v.replace(" + repr(old) + ".replace('{W}', W), " + repr(new) + ".replace('{W}', W))\n"
    if name == "first byte ignored": change = change.replace("{ let mut h = *h; h[0] = b[0]; h } == ", "h[1..] == ").replace("v.replace(", "v.replace('to_be_bytes()', 'to_be_bytes()[1..]').replace(")
    (n / "harness.py").write_text(s.replace("CHANGE", change))
    r = subprocess.run([sys.executable, "-B", n / "harness.py", n, ""], capture_output=True, text=True)
    want = name == "unchanged"; ok = (r.returncode == 0) == want; bad += not ok
    why = "accepted" if r.returncode == 0 else next((l for l in r.stderr.splitlines() if l and "panicked" not in l and "opt-level" not in l), "")[:170]
    print(f"{'ok ' if ok else 'BAD'} {name}: {why}", flush=True)
sys.exit(bad > 0)
