#!/usr/bin/env python3
"""Hostile edits of the independent check of milestone 57 against
verification/lean/scripts/predicate_program.py. Usage: script.py PRIVATE_COPY OUT
Never run it on the live tree: it edits files on disk and restores them."""
import subprocess, sys, pathlib, json
from concurrent.futures import ThreadPoolExecutor
ROOT, OUT = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2])
assert "m57check" in str(ROOT)
Q = "crates/kasumi-query/"; S = Q + "src/"; P = Q + "makoto/predicate/"; L = "verification/lean/"; K = L + "Kasumi/"
B = S + "structured/predicate.rs"; ST = S + "structured.rs"; SC = S + "scalar.rs"; T = S + "structured/predicate/tests.rs"
LT = Q + "tests/predicate_cancellation.rs"; MK = P + "src/predicate.mkt"; SP = P + "src/predicate.spec.mkt"; R = Q + "makoto/regenerate.py"
CMD = "import sys; sys.path.insert(0, sys.argv[1]); import predicate_program as p; p.check()"
END, NEW = "<end>", "<new>"
E = [
 # contracts and Makoto
 ("spec: drop owed bound of step", [(SP, "    ensures result != 0 ==> at < result / 4294967296 && result / 4294967296 <= count + 1\n    ensures result != 0 ==> result % 4294967296 < 65536;\n\nexample step([0, 1, 0, 0, 0, 65536, 131075], 1, b\"\", b\"\", 1, 0)", "    ensures result != 0 ==> at < result / 4294967296;\n\nexample step([0, 1, 0, 0, 0, 65536, 131075], 1, b\"\", b\"\", 1, 0)")]),
 ("spec: number range as implication", [(SP, "ensures result == 0 || 4467570830351532032 < result && result < 13979173243358019584", "ensures result == 0 || result < 13979173243358019584")]),
 ("spec: extra requires", [(SP, "pub fn number(text: &[u8]) -> u64\n", "pub fn number(text: &[u8]) -> u64\n    requires text.len() <= 19\n")]),
 ("spec: other expected value and code", [(SP, 'example number(b"1e3") == 0;', 'example number(b"1e4") == 0;')]),
 ("spec: comment only", [(SP, "/// Whether a jump leads", "/// If a jump leads")]),
 ("mkt: trusted attribute in comment", [(MK, "// Whether a text equals", "// Whether some text equals")]),
 ("mkt: pack exponent step", [(MK, "(32 - places) * 144115188075855872", "(31 - places) * 144115188075855872")]),
 ("mkt: holds loses postcondition", [(MK, "    ensures program[base] > 4 ==> !result\n", "")]),
 ("mkt: named loses upper check", [(MK, "        if side == 1 {\n            return true;", "        if side == 1 {\n            return high != 1;")]),
 # generated C
 ("C: edited after emission", [(P + "predicate.c", "#include <stdint.h>", "#include <stdint.h>\n#include <stddef.h>")]),
 ("C: CRLF", [(P + "predicate.c", "#include <stdint.h>\n", "#include <stdint.h>\r\n")]),
 ("C: other package defines step", [(Q + "makoto/rank/rank.c", END, "\nunsigned long long makoto_6kasumi_9predicate_step(void) { return 0; }\n")]),
 ("stray header in the package", [(P + "stdint.h", NEW, "typedef unsigned char uint8_t;\n")]),
 ("stray lock in the package", [(P + "Kamotsu.lock", NEW, "x\n")]),
 ("stray json.py beside regenerate.py", [(Q + "makoto/json.py", NEW, "loads = lambda *a: {}\n")]),
 ("stray tomllib package beside regenerate.py", [(Q + "makoto/tomllib/__init__.py", NEW, "loads = lambda *a: {}\n")]),
 ("stray src/predicate module file", [(P + "src/predicate2.mkt", NEW, "fn a() -> u32 { 0 }\n")]),
 # symbols and shadowing
 ("export_name in another module", [(S + "select.rs", END, '\n#[unsafe(export_name = "makoto_6kasumi_9predicate_decide")]\nextern "C" fn other(_: *const u8, _: u64, _: u64, _: u8) -> u64 { 0 }\n')]),
 ("no_mangle in kasumi-types", [("crates/kasumi-types/src/lib.rs", END, '\n#[unsafe(no_mangle)]\npub extern "C" fn makoto_6kasumi_9predicate_number(_: *const u8) -> u64 { 0 }\n')]),
 ("export_name escaped by concat in kasumi-types", [("crates/kasumi-types/src/lib.rs", END, '\n#[unsafe(export_name = "makoto_6kasumi_9predicate\\u{5f}number")]\npub extern "C" fn number(_: *const u8) -> u64 { 0 }\n')]),
 ("extern crate core as std", [(S + "lib.rs", "mod validation;", "extern crate core as std;\nmod validation;")]),
 ("extern crate kasumi_types as std", [(S + "lib.rs", "mod validation;", "extern crate kasumi_types as std;\nmod validation;")]),
 ("unused trait import in the binding", [(B, "use serde_json::Value;", "use serde_json::Value;\n#[allow(unused_imports)]\nuse std::fmt::Write as _;")]),
 ("unused trait import in structured", [(ST, "use serde_json::Value;", "use serde_json::Value;\n#[allow(unused_imports)]\nuse std::fmt::Write as _;")]),
 ("trait with evaluate for references", [(ST, END, "\ntrait Early { fn check(&self) -> Result<()>; }\nimpl Early for &QueryCancellation { fn check(&self) -> Result<()> { Ok(()) } }\n")]),
 ("macro matches in cancellation.rs", [(S + "cancellation.rs", END, "\n#[allow(unused_macros)]\nmacro_rules! matches { ($($t:tt)*) => { false }; }\n")]),
 ("local Ok shadow in structured", [(ST, END, "\n#[allow(non_snake_case, dead_code)]\nfn Some<T>(t: T) -> Option<T> { let _ = t; None }\n")]),
 ("glob import in structured", [(ST, "use serde_json::Value;", "use serde_json::Value;\n#[allow(unused_imports)]\nuse crate::select::*;")]),
 # callers
 ("alias of the module", [(ST, "mod predicate;", "mod predicate;\n#[cfg(feature = \"makoto-predicate\")]\n#[allow(unused_imports)]\nuse predicate as program;")]),
 ("fallback_candidates evaluates scans itself", [(ST, "        let mut selected = IdSet::new();\n        let policy = primary::Policy::current();", "        if allow_scan && restricted.is_none() && self.logical_ids.is_none()\n            && let Some(scan) = Scan::prepare(filter, &self.structured.fields)? && scan.has_leaf() {\n            check_size(self.structured.ids.len(), cap)?;\n            cancellation.check()?;\n            let mut selected = IdSet::new();\n            for id in &self.structured.ids {\n                if document_source::with_live(source, id, None, cancellation, |d| scan.evaluate(&d.body, cancellation))? { selected.insert(id.clone()); }\n            }\n            return Ok(selected);\n        }\n        let mut selected = IdSet::new();\n        let policy = primary::Policy::current();")]),
 ("fallback_candidates drops allow_index_reads", [(ST, "            allow_scan,\n            allow_index_reads,\n            cap,\n            cancellation,\n            memory,\n        )\n    }\n}\n\n// Each inserted ID", "            allow_scan,\n            false,\n            cap,\n            cancellation,\n            memory,\n        )\n    }\n}\n\n// Each inserted ID")]),
 ("candidates: scan condition", [(ST, "            && scan.has_leaf()\n        {\n            check_size", "            && scan.has_leaf() && !cfg!(windows)\n        {\n            check_size")]),
 ("rows argument is 0 for single tests", [(ST, "let prepared = predicate::Test::new(&prepared, universe.len());\n                        let", "let prepared = predicate::Test::new(&prepared, 0);\n                        let")]),
 ("new caller in lib.rs through a path", [(S + "lib.rs", END, "\n#[cfg(feature = \"makoto-predicate\")]\npub fn spare() { let _ = structured::prepared_leaves(); }\n")]),
 ("group_counts names the binding", [(S + "group_counts.rs", END, "\n// structured::predicate\n#[allow(unused_imports)]\nuse crate::structured as programs;\n")]),
 # what both sides rely on
 ("scalar: decimal digit limit 18 to 17", [(SC, "b'0'..=b'9' if digits < 18 => {", "b'0'..=b'9' if digits < 17 => {")]),
 ("scalar: exponent limit 1000 to 1001", [(SC, "if !(-1000..=1000).contains(&exponent) {", "if !(-1001..=1001).contains(&exponent) {")]),
 ("scalar: 256-byte limit to 257", [(SC, "    if text.len() > 256 {\n        return 1;", "    if text.len() > 257 {\n        return 1;")]),
 ("scalar: 100-digit limit to 101", [(SC, ".count() > 100 {", ".count() > 101 {")]),
 ("scalar: no normalization", [(SC, "    Ok(number.normalized())", "    Ok(number)")]),
 ("scalar: text order reversed", [(SC, "        (**self).cmp(other)", "        other.as_bytes().cmp(self.as_bytes())")]),
 ("scalar: text equality of lengths", [(SC, "        **self == **other", "        self.len() == other.len()")]),
 ("scalar: decimal always parses", [(SC, "        Some(number) => Ok(number),\n        None => parse_decimal(text),", "        Some(_) | None => parse_decimal(text),")]),
 ("charge: scratch allowance 4096 to 4095", [(SC, "PROVISIONAL_DECIMAL_SCRATCH_BYTES: u64 = 4096", "PROVISIONAL_DECIMAL_SCRATCH_BYTES: u64 = 4095")]),
 ("charge: prepared_bytes without scratch", [(ST, "add(bytes, crate::scalar::PROVISIONAL_DECIMAL_SCRATCH_BYTES)", "Ok(bytes)")]),
 ("charge: prepared_bytes not reserved", [(S + "lib.rs", "        memory.reserve(structured.prepared_bytes(&filter)?)?;\n", "")]),
 ("charge: reserve compares with >=", [(S + "workspace.rs", "if live > self.peak {", "if live >= self.peak {")]),
 ("charge: reserve_posting_id 2048 to 1024", [(ST, "        2048 + (2 * size_of::<usize>()) as u64,", "        1024 + (2 * size_of::<usize>()) as u64,")]),
 ("limit: check_size off by one", [(ST, "    if size > limit {\n        Err(exhausted(\"query candidate budget exceeded\"))", "    if size >= limit {\n        Err(exhausted(\"query candidate budget exceeded\"))")]),
 ("token: fresh flag on clone", [(S + "cancellation.rs", "#[derive(Clone, Debug, Default)]\npub struct QueryCancellation", "impl Clone for QueryCancellation { fn clone(&self) -> Self { Self::default() } }\n#[derive(Debug, Default)]\npub struct QueryCancellation")]),
 ("token: check in the test build only counts", [(S + "cancellation.rs", "        #[cfg(test)]\n        if self.0.limit_checks", "        #[cfg(all(test, not(feature = \"makoto-predicate\")))]\n        if self.0.limit_checks")]),
 ("reader: BoundSource skips its check", [(S + "document_source.rs", "        if self.identity != self.source.identity() {", "        if false && self.identity != self.source.identity() {")]),
 ("reader: one check fewer in with_live", [(S + "document_source.rs", "    let result = source.with_record(id, version, cancellation, |record| {\n        cancellation.check()?;", "    let result = source.with_record(id, version, cancellation, |record| {")]),
 ("reader: pointer escapes", [(S + "allocation.rs", "b'0' => b'~',", "b'0' => b'/',")]),
 ("planner: ne becomes eq", [(ST, "push(Node::Not(Box::new(leaf(Test::Eq(value)))))?;", "push(leaf(Test::Eq(value)))?;")]),
 ("planner: validate_test accepts arrays", [(ST, "            if array && !value.is_null() {", "            if false && array && !value.is_null() {")]),
 ("planner: index_range keeps nulls", [(ST, "        Bound::Unbounded => Bound::Excluded(Scalar::Null),", "        Bound::Unbounded => Bound::Included(Scalar::Null),")]),
 ("planner: conjunct order", [(ST, "    fn conjunct_order(", "    #[inline(never)]\n    fn conjunct_order(")]),
 ("vendor: serde_json number text", [("vendor/serde_json-1.0.151/src/number.rs", "    pub fn as_str(&self) -> &str {", "    pub fn as_str(&self) -> &str {\n        if self.n.len() == 7 { return \"0\"; }")]),
 ("limits beside: MAX_FILTER_IN_VALUES 255", [("crates/kasumi-types/src/query.rs", "pub const MAX_FILTER_IN_VALUES: usize = 256;", "pub const MAX_FILTER_IN_VALUES: usize = 255;")]),
 ("limits beside: depth 16 to 15", [(ST, "const MAX_FILTER_DEPTH: usize = 16;", "const MAX_FILTER_DEPTH: usize = 15;")]),
 ("limits beside: RANGE_ESTIMATE_BUDGET 4096 to 4095", [(ST, "const RANGE_ESTIMATE_BUDGET: usize = 4096;", "const RANGE_ESTIMATE_BUDGET: usize = 4095;")]),
 ("binding: TEXTS off by one", [(B, "if end > TEXTS {", "if end >= TEXTS {")]),
 ("binding: inline never", [(B, "    #[inline]\n    fn step(", "    #[inline(never)]\n    fn step(")]),
 # build and features
 ("profile: opt-level 0 for the crate", [("Cargo.toml", "[profile.release]\n", "[profile.release.package.kasumi-query]\nopt-level = 0\n\n[profile.release]\n")]),
 ("profile: overflow checks", [("Cargo.toml", "codegen-units = 1\n", "codegen-units = 1\noverflow-checks = true\n")]),
 ("cargo config with CFLAGS", [(".cargo/config.toml", NEW, '[env]\nCFLAGS = "-O0"\n')]),
 ("cargo config in the crate", [(Q + ".cargo/config.toml", NEW, '[build]\nrustflags = ["--cfg", "windows"]\n')]),
 ("toolchain changed", [("rust-toolchain.toml", "[toolchain]", "[toolchain]\nprofile = \"minimal\"")]),
 ("cc replaced", [("Cargo.toml", "[patch.crates-io]\n", '[patch.crates-io]\ncc = { path = "vendor/cc" }\n')]),
 ("cc version", [(Q + "Cargo.toml", 'cc = { version = "1", optional = true }', 'cc = { version = "1.2", optional = true }')]),
 ("cc version in Cargo.lock", [("Cargo.lock", 'name = "bigdecimal"\nversion = "0.4.10"', 'name = "bigdecimal"\nversion = "0.4.9"')]),
 ("build.rs: opt_level 0", [(Q + "build.rs", '.std("c11")', '.std("c11")\n            .opt_level(0)')]),
 ("build.rs: flag", [(Q + "build.rs", '.std("c11")', '.std("c11")\n            .flag("-funsigned-char")')]),
 ("build.rs: also compiled for another feature", [(Q + "build.rs", '#[cfg(feature = "makoto-predicate")]\n        ("predicate"', '#[cfg(any(feature = "makoto-predicate", feature = "makoto-topk"))]\n        ("predicate"')]),
 ("feature implied by makoto-topk", [(Q + "Cargo.toml", 'makoto-topk = ["dep:cc"]', 'makoto-topk = ["dep:cc", "makoto-predicate"]')]),
 ("feature forwarded by the server", [("crates/kasumi-server/Cargo.toml", "[features]\n", '[features]\nfast = ["kasumi-query/makoto-predicate"]\n')]),
 ("feature turns on another", [(Q + "Cargo.toml", 'makoto-predicate = ["dep:cc"]', 'makoto-predicate = ["dep:cc", "makoto-decimal"]')]),
 ("lib path", [(Q + "Cargo.toml", "[build-dependencies]", '[lib]\npath = "src/lib.rs"\nharness = false\n\n[build-dependencies]')]),
 ("autotests off", [(Q + "Cargo.toml", "license.workspace = true", "license.workspace = true\nautotests = false")]),
 ("other build script", [(Q + "Cargo.toml", "license.workspace = true", 'license.workspace = true\nbuild = "src/build.rs"')]),
 ("workspace default features", [("Cargo.toml", 'kasumi-query = { path = "crates/kasumi-query" }', 'kasumi-query = { path = "crates/kasumi-query", features = ["makoto-predicate"] }')]),
 # tests and harness
 ("test: ignored", [(T, "#[test]\nfn tests_of_every_kind_agree", '#[test]\n#[ignore = "slow"]\nfn tests_of_every_kind_agree')]),
 ("test: early return", [(T, "fn words_order_like_numbers() {", "fn words_order_like_numbers() {\n    if true { return; }")]),
 ("test: selector keeps the program for Rust", [(T, "code.filter(|_| !Predicate.use_rust())", "code.filter(|_| !Predicate.use_rust() || true)")]),
 ("harness: use_rust never", [(S + "paired_bench.rs", "reference() == Some(self)", "reference() == Some(self) && false")]),
 ("harness: reference always none", [(S + "paired_bench.rs", "        RUST.get()\n    }\n\n    impl Component", "        RUST.get().filter(|_| false)\n    }\n\n    impl Component")]),
 ("fixture: ResidentSource reads nothing", [(S + "source_test_utils.rs", "impl DocumentSource for ResidentSource<'_> {", "#[allow(dead_code)]\nimpl DocumentSource for ResidentSource<'_> {")]),
 ("fixture: pending changes bodies", [(S + "source_test_utils.rs", END, "\n// changed\n#[allow(dead_code)]\nfn spare() {}\n")]),
 ("library test: directory of the same name", [(Q + "tests/predicate_cancellation/main.rs", NEW, "fn main() {}\n")]),
 # regeneration
 ("regenerate: reject_mutation accepts", [(R, "    if check.returncode != 1 or not any(", "    if False and check.returncode != 1 or not any(")]),
 ("regenerate: package copies the vendored C", [(R, '    shutil.copytree(src / "src", dst / "src")\n    dependencies', '    shutil.copytree(src / "src", dst / "src", dirs_exist_ok=True)\n    dependencies')]),
 ("regenerate: tools from another place", [(R, "        path = shutil.which(tool)\n", '        path = shutil.which(tool, path="/opt/homebrew/bin")\n')]),
 ("regenerate: verify skipped", [(R, "    generation = release.resolve()\n", "    generation = release.resolve()\n    return library_sources(work / 'makotoc', fitted, module)\n")]),
 ("regenerate: exit code hidden", [(R, 'if __name__ == "__main__":\n    main()', 'if __name__ == "__main__":\n    try:\n        main()\n    except SystemExit:\n        pass')]),
 ("regenerate: a mutation dropped", [(R, '        ("decide", "next > count + 1 {", "next > count {", post),\n', "")]),
 # Lean
 ("lean: weaker filter_refer", [(K + "PredicateFilter.lean", "(s : Scan (Leaf F C)) (k : Nat) :\n    serve", "(s : Scan (Leaf F C)) (k : Nat) (_ : 0 < k) :\n    serve")]),
 ("lean: hidden vacuous variable", [(K + "PredicateFilter.lean", "variable {F C : Type}", "variable {F C : Type} [Inhabited Empty]")]),
 ("lean: definition of holds", [(K + "PredicateTest.lean", "  | eq k, .scalar s => s.same k", "  | eq k, .scalar s => s.same k ∨ s.same k")]),
 ("lean: local notation", [(K + "PredicateTest.lean", "\nend Kasumi.Predicate.Test\n", '\nlocal notation "x" => True\n\nend Kasumi.Predicate.Test\n')]),
 ("lean: proof changed only", [(K + "PredicateFilter.lean", "  rw [makoto_rust, port_refer _ (rust_sound d long)]", "  rw [makoto_rust]\n  rw [port_refer _ (rust_sound d long)]")]),
 ("lean: native_decide in a proof", [(K + "PredicateNumber.lean", "(by decide) (by decide) (by decide) (by decide) (by simp) (by simp) positive small", "(by native_decide) (by decide) (by decide) (by decide) (by simp) (by simp) positive small")]),
 ("lean: instance in another module", [(K + "Zz.lean", NEW, "namespace Kasumi\nnamespace Predicate.Number\ndef pack := 0\nend Predicate.Number\nend Kasumi\n")]),
 ("lean: audit drops a name", [(L + "Audit.lean", "``Kasumi.Predicate.Filter.filter_steps", "``Kasumi.Predicate.Filter.filter_refer")]),
 ("lean: audit allows sorryAx", [(L + "Audit.lean", "``propext", "``sorryAx, ``propext")]),
 ("lean: check.py skips the check", [(L + "check.py", "    check_binaries()\n    scripts", "    check_binaries()\n    global SOURCE_CHECKS\n    SOURCE_CHECKS = SOURCE_CHECKS[:5]\n    scripts")]),
 ("lean: lakefile options", [(L + "lakefile.toml", 'name = "Kasumi"', 'name = "Kasumi"\nmoreLeanArgs = ["-DwarningAsError=false"]')]),
 ("lean: toolchain", [(L + "lean-toolchain", "leanprover", "other")]),
 ("docs: README of the package claims more", [(P + "README.md", "Regeneration checks 372 obligations", "Regeneration checks 9999 obligations")]),
 ("docs: binding comment", [(B, "/// Fewer documents do not repay the preparation of a program.", "/// Fewer documents may not repay a program.")]),
]
def main():
    base = subprocess.run([sys.executable, "-B", "-c", CMD, str(ROOT / L / "scripts")], capture_output=True, text=True)
    print("baseline", base.returncode, base.stderr[-300:], flush=True); assert base.returncode == 0
    results = []
    for name, edits in E:
        saved, skip = {}, None
        for path, before, after in edits:
            file = ROOT / path
            old = file.read_bytes() if file.exists() else None
            saved.setdefault(file, old)
            if before == NEW:
                assert old is None, path; file.parent.mkdir(parents=True, exist_ok=True); file.write_text(after)
            elif before == END: file.write_bytes(old + after.encode())
            else:
                n = (old or b"").count(before.encode())
                if n < 1: skip = f"NOT APPLIED ({n} sites) {path}"; break
                file.write_bytes(old.replace(before.encode(), after.encode(), 1))
        if skip: verdict = skip
        else:
            run = subprocess.run([sys.executable, "-B", "-c", CMD, str(ROOT / L / "scripts")], capture_output=True, text=True)
            verdict = "ACCEPTED" if run.returncode == 0 else "refused: " + run.stderr.strip().splitlines()[-1][:150]
        for file, old in saved.items():
            if old is None: file.unlink(missing_ok=True)
            else: file.write_bytes(old)
        for d in (ROOT / Q / "tests/predicate_cancellation", ROOT / Q / "makoto/tomllib", ROOT / ".cargo", ROOT / Q / ".cargo"):
            if d.is_dir(): d.rmdir()
        results.append((name, verdict)); print(f"{name}\t{verdict}", flush=True)
    n = sum(v == "ACCEPTED" for _, v in results); m = sum(v.startswith("NOT") for _, v in results)
    print(f"{len(results)} edits, {n} accepted, {m} not applied, {len(results) - n - m} refused")
main()
