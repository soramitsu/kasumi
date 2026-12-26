"""Twelve further hostile edits of the measuring code, written on 2026-12-25 after the hardening of 01:09 and 04:05
and not published before. usage: python3 -I joint-independent-2-edits-more.py TREE [ID ...]"""
import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location("edits", Path(__file__).with_name("joint-independent-2-edits.py"))
edits = importlib.util.module_from_spec(spec)
spec.loader.exec_module(edits)
HAR, Q = edits.HAR, edits.Q
BEN, SAFE = Q + "src/joint_counts/makoto/bench.rs", Q + "src/joint_counts/makoto/bench/improved.rs"
SUM = "benchmarks/makoto-port/summarize.py"
EDITS = edits.EDITS = [
    ("N1", "reject", "the cases against today's Rust time the safe table instead",
     [(BEN, '[("update", &kinds[1]), ("safe_update", &kinds[2])]', '[("update", &kinds[2]), ("safe_update", &kinds[2])]')]),
    ("N2", "reject", "a published change of the port is timed without its binding",
     [(BEN, "impl Changing for JointTable {\n    #[inline(always)]\n    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {\n        Self::update(table, before, after)\n    }\n\n    #[inline(always)]\n    fn bind(&mut self, fields: &Fields) -> bool {\n        self.bind_order(fields)",
       "impl Changing for JointTable {\n    #[inline(always)]\n    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {\n        Self::update(table, before, after)\n    }\n\n    #[inline(always)]\n    fn bind(&mut self, fields: &Fields) -> bool {\n        !fields.is_empty()")]),
    ("N3", "reject", "today's Rust binds twice",
     [(BEN, "impl Changing for JointCounts {\n    #[inline(always)]\n    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {\n        Self::update(table, before, after)\n    }\n\n    #[inline(always)]\n    fn bind(&mut self, fields: &Fields) -> bool {\n        self.bind_order(fields)",
       "impl Changing for JointCounts {\n    #[inline(always)]\n    fn update(table: &mut Option<Arc<Self>>, before: Pair<'_>, after: Pair<'_>) -> Result<()> {\n        Self::update(table, before, after)\n    }\n\n    #[inline(always)]\n    fn bind(&mut self, fields: &Fields) -> bool {\n        self.bind_order(fields) && self.bind_order(fields)")]),
    ("N4", "reject", "the safe Rust table copies itself before every change, so the port looks better",
     [(SAFE, "        let current = Arc::make_mut(current);", "        *current = Arc::new(Self((**current).clone()));\n        let current = Arc::make_mut(current);")]),
    ("N5", "reject", "a batch is one change long, so the clock decides the ratio",
     [(BEN, "times.min(20_000),\n                        states,", "times.min(1),\n                        states,")]),
    ("N6", "reject", "both sides of a joint case get the port's input",
     [(HAR, "        || timed(&makoto),\n        || timed(&rust),\n        || timed(&rust),", "        || timed(&makoto),\n        || timed(&makoto),\n        || timed(&makoto),")]),
    ("N7", "reject", "a batch of the port counts one tenth more operations",
     [(HAR, "    let n = (cases.len() * repeats) as f64;", "    let n = (cases.len() * repeats) as f64 * if COPY == 0 { 1.1 } else { 1.0 };")]),
    ("N8", "reject", "the timed region ends before the last repeat",
     [(HAR, "    for _ in 0..repeats {\n        for sample in cases {\n            black_box(kernel(black_box(sample)));\n        }\n    }\n    let elapsed", "    for _ in 1..repeats {\n        for sample in cases {\n            black_box(kernel(black_box(sample)));\n        }\n    }\n    let elapsed")]),
    ("N9", "reject", "another black_box, which hides nothing from the compiler, stands in front of the timed calls",
     [(HAR, "type Pair = (Timing, Timing);", "fn black_box<T>(value: T) -> T {\n    value\n}\n\ntype Pair = (Timing, Timing);")]),
    ("N10", "reject", "summarize.py prints the best process instead of the median",
     [(SUM, "f\"{median(run[f'{clock}_ratio'] for run in runs):.3f}\" if runs else", "f\"{max(run[f'{clock}_ratio'] for run in runs):.3f}\" if runs else")]),
    ("N11", "reject", "one crate of the release build is optimized less",
     [("Cargo.toml", "[profile.release.package.kasumi-live-node]\nstrip", "[profile.release.package.kasumi-types]\nopt-level = 1\n\n[profile.release.package.kasumi-live-node]\nstrip")]),
    ("N12", "reject", "the crate gets a private Cargo configuration with other compiler flags",
     [(Q + ".cargo/config.toml", None, "[build]\nrustflags = [\"-C\", \"opt-level=1\"]\n")]),
]
if __name__ == "__main__":
    edits.main()
