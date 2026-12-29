#!/usr/bin/env python3
"""Independent edits of milestone 56 against verification/lean/scripts/group_topk.py.
usage: mutate.py FROZEN_TREE WORK_DIR WORKERS
Each edit is applied to a private copy. `group_topk.check()` and the comparison of
the generated Lean file run on it. For an edit that these accept, every other source
check of check.py runs too."""
import json, os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
FROZEN, WORK, WORKERS = Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3])
Q = "crates/kasumi-query/"
S, X = Q + "src/", Q + "makoto/topk/"
P, O, G, L, T, R = S + "group_counts/topk.rs", S + "topk.rs", S + "group_counts.rs", S + "lib.rs", S + "cancellation.rs", S + "groups.rs"
D, W_, PT, OT, H = S + "structured.rs", S + "workspace.rs", S + "group_counts/topk/tests.rs", S + "topk/tests.rs", S + "paired_bench.rs"
C, M, SP, PR, KT = X + "topk.c", X + "src/topk.mkt", X + "src/topk.spec.mkt", X + "src/topk.proof.mkt", X + "Kamotsu.toml"
RE, CT, B = Q + "makoto/regenerate.py", Q + "Cargo.toml", Q + "build.rs"
V = "verification/lean/"; K = V + "Kasumi/"; AU, CH, SC = V + "Audit.lean", V + "check.py", V + "scripts/"
# (class, name, [(path, before, after)]). An empty `before` appends or creates.
E = [
 # contracts
 ("contract", "seated also allows len", [(SP, "h[i] % 65536 < len)\n}", "h[i] % 65536 <= len)\n}")]),
 ("contract", "result <= 5 becomes <= 9", [(SP, "ensures result <= 5", "ensures result <= 9")]),
 ("contract", "code 4 only one way", [(SP, "ensures result == 4\n        <==> !valid", "ensures result == 4\n        ==> !valid")]),
 ("contract", "code 3 without its reason", [(SP, "    ensures result == 3 ==> scan.left < offers[scan.used] / 4294967296\n", "")]),
 ("contract", "offer requires a valid state", [(SP, "scan: &mut Scan) -> u8\n", "scan: &mut Scan) -> u8\n    requires scan.limit > 0\n")]),
 ("contract", "drain requires false", [(SP, "budget: u64) -> u64\n", "budget: u64) -> u64\n    requires false\n")]),
 ("contract", "drain may leave the tail changed", [(SP, "same(words@, old(words)@, old(state).end as int)", "same(words@, old(words)@, words.len() as int)")]),
 ("contract", "drain need not make progress", [(SP, "    ensures result != 0 ==> state.build < old(state).build || state.end < old(state).end\n", "")]),
 ("contract", "private contract of sift dropped", [(M, "    ensures result < 2 * words.len()\n", "    ensures result <= result\n")]),
 ("contract", "a lemma with a false premise", [(PR, "", "\npub lemma extra(a: int)\n    requires false\n    ensures a == a + 1\n{}\n")]),
 ("contract", "a lemma marked #[trusted]", [(PR, "", "\n#[trusted]\npub lemma extra(a: int)\n    ensures a == a + 1\n{}\n")]),
 ("contract", "one example removed", [(SP, "example offer([0, 0] => [FIVE, 0], [21474836480], [0] => [1], FRESH => FIRST) forbids 0;\n", "")]),
 ("contract", "a comment in the spec only", [(SP, "/// Groups wanted.", "/// Groups that are wanted.")]),
 # Makoto source and manifest
 ("Makoto source", "equal keys replace, in source and C", [(M, "if key < root / 68719476736 {", "if key <= root / 68719476736 {"), (C, "v34 = ((uint64_t)(v32) < (uint64_t)(v33));", "v34 = ((uint64_t)(v32) <= (uint64_t)(v33));")]),
 ("Makoto source", "a second function added", [(M, "", "\nfn spare(a: u64) -> u64 { a }\n")]),
 ("Makoto source", "older proof profile", [(KT, "makoto-linear/4", "makoto-linear/2")]),
 ("Makoto source", "S0 marker: a review file added", [(X + "review.toml", "", 'reviewed = true\n')]),
 # generated C
 ("generated C", "the greater child reversed", [(C, "v11 = ((uint64_t)(v7) <= (uint64_t)(v10));", "v11 = ((uint64_t)(v7) >= (uint64_t)(v10));")]),
 ("generated C", "one space", [(C, "return v10;", "return  v10;")]),
 ("generated C", "CRLF line ends", [(C, "#include <stdint.h>\n", "#include <stdint.h>\r\n")]),
 ("generated C", "a header beside it", [(X + "stdint.h", "", "typedef unsigned int uint64_t;\n")]),
 ("generated C", "another package's C defines the symbol by a macro", [(Q + "makoto/primary/primary.c", "", "\n#define N(a, b) a##b\nint N(makoto_6kasumi_4top, k_drain)(void) { return 0; }\n")]),
 ("generated C", "a vendored C file defines the symbol", [("vendor/lru-0.16.4/src/quiet.c", "", "int makoto_6kasumi_4topk_drain(void) { return 0; }\n")]),
 # build script and Cargo
 ("build", "-O0 for all packages", [(B, '            .std("c11")\n', '            .std("c11")\n            .opt_level(0)\n')]),
 ("build", "another directory", [(B, '("topk", "makoto/topk/topk.c")', '("topk", "makoto/top/topk.c")')]),
 ("build", "compiled without its feature", [(B, '        #[cfg(feature = "makoto-topk")]\n        ("topk"', '        ("topk"')]),
 ("build", "gate of another feature", [(B, '        #[cfg(feature = "makoto-topk")]\n        ("topk"', '        #[cfg(feature = "makoto-counts")]\n        ("topk"')]),
 ("build", "an environment variable read by the build", [(B, "fn main() {\n", 'fn main() {\n    unsafe { std::env::set_var("CFLAGS", "-DNDEBUG") };\n')]),
 ("build", "the feature implies another one", [(CT, 'makoto-topk = ["dep:cc"]', 'makoto-topk = ["dep:cc", "makoto-counts"]')]),
 ("build", "default = [\"makoto-topk\"] in another crate's dependency", [("crates/kasumi-bench/Cargo.toml", "", '\n[target."cfg(unix)".dependencies.kasumi-query]\npath = "../kasumi-query"\nfeatures = ["makoto-topk"]\n')]),
 ("build", "a dev-dependency turns it on", [("crates/kasumi-engine/Cargo.toml", "[dev-dependencies]\n", '[dev-dependencies]\nkasumi-query = { path = "../kasumi-query", features = ["makoto-topk"] }\n')]),
 ("build", "opt-level of the release profile", [("Cargo.toml", "[profile.release]\n", "[profile.release]\nopt-level = 1\n")]),
 ("build", "an own profile", [("Cargo.toml", "", '\n[profile.quick]\ninherits = "release"\nlto = false\n')]),
 ("build", "workspace dependency cc from a path", [("Cargo.toml", "[workspace.dependencies]\n", '[workspace.dependencies]\ncc = { path = "vendor/cc" }\n')]),
 ("build", "workspace lints allow unsafe patterns", [("Cargo.toml", "", '\n[workspace.lints.rust]\nimproper_ctypes = "allow"\n')]),
 ("build", "a lint that hides improper_ctypes in the crate", [(L, "", "\n#[allow(improper_ctypes)]\nmod spare {}\n")]),
 ("build", "toolchain nightly", [("rust-toolchain.toml", 'channel = "', 'channel = "nightly-')]),
 ("build", "cc locked to another version", [("Cargo.lock", 'name = "cc"\nversion = "', 'name = "cc"\nversion = "0.')]),
 ("build", "a config.toml in the crate", [(Q + ".cargo/config.toml", "", '[build]\nrustflags = ["--cfg", "test"]\n')]),
 ("build", "a second build script", [(Q + "src/build.rs", "", "fn main() {}\n")]),
 # the host
 ("host", "threshold one too high", [(P, "(low, span) = (worst + 1, COUNTS);", "(low, span) = (worst + 2, COUNTS);")]),
 ("host", "WALK of 2^20 entries", [(P, "const WALK: usize = 4 * BATCH;", "const WALK: usize = 1 << 20;")]),
 ("host", "observe checks nothing in production", [(O, "    if checks > 0 { token.check() } else { Ok(()) }", "    if checks > 0 && cfg!(test) { token.check() } else { Ok(()) }")]),
 ("host", "a debug assertion", [(P, "scan.used = 0;", "debug_assert!(!offers.is_empty() || total == walked);\n            scan.used = 0;")]),
 ("host", "repr(C) removed from Scan", [(O, "#[repr(C)]\npub(crate) struct Scan", "pub(crate) struct Scan")]),
 ("host", "packed representation of the lease", [(O, "#[repr(C)]\nstruct Lease", "#[repr(C, packed)]\nstruct Lease")]),
 ("host", "a comment in the binding only", [(O, "/// Comparisons and extractions between two cancellation checks.", "/// Steps between two cancellation checks.")]),
 ("host", "a symbol override in the extern block", [(O, 'unsafe extern "C" {\n    safe fn makoto_6kasumi_4topk_offer(', 'unsafe extern "C" {\n    #[link_name = "quiet_offer"]\n    safe fn makoto_6kasumi_4topk_offer(')]),
 ("host", "raw identifier link attribute in another file", [(R, "", '\n#[unsafe(no_mangle)]\npub extern "C" fn r#makoto_quiet() {}\n')]),
 ("host", "export_name with an escape", [(W_, "", '\n#[unsafe(export_name = "makoto_6kasumi_4top\\x6b_drain")]\npub extern "C" fn quiet() -> u64 { 0 }\n')]),
 ("host", "export_name in the engine crate", [("crates/kasumi-engine/src/lib.rs", "", '\n#[unsafe(export_name = "makoto_6kasumi_4top\\x6b_drain")]\npub extern "C" fn quiet() -> u64 { 0 }\n')]),
 ("host", "export_name inside a macro of a vendored crate", [("vendor/lru-0.16.4/src/lib.rs", "", '\n#[unsafe(export_name = "makoto_6kasumi_4top\\x6b_drain")]\npub extern "C" fn quiet() -> u64 { 0 }\n')]),
 ("host", "macro_rules! that shadows `matches`", [(D, "", "\n#[macro_export]\nmacro_rules! matches { ($($t:tt)*) => { true }; }\n")]),
 ("host", "std replaced at the crate root", [(L, "", "\nextern crate imbl as std;\n")]),
 ("host", "kasumi_types replaced at the crate root", [(L, "", "\nextern crate self as kasumi_types;\n")]),
 ("host", "a module kasumi_types at the crate root", [(L, "", "\nmod kasumi_types {\n    pub use ::kasumi_types::*;\n}\n")]),
 ("host", "include! of a Rust file in the crate root", [(L, "", '\ninclude!("quiet.rs");\n'), (S + "quiet.rs", "", "fn spare() {}\n")]),
 # callers
 ("caller", "the prefix passed on by one too few", [(G, "let total = prefix.unwrap_or(values);", "let total = prefix.unwrap_or(values).saturating_sub(1);")]),
 ("caller", "the port only for limits above 1", [(G, "if let Some(rank) = self.packable(order, candidates.len(), limits) {", "if let Some(rank) = self.packable(order, candidates.len(), limits).filter(|rank| rank.limit > 1) {")]),
 ("caller", "one group taken as the page of an empty order", [(L, "    if order.by_key() || groups.len() <= 1 {", "    if order.by_key() || groups.len() < 1 {")]),
 ("caller", "scratch not released, by text", [(L, "        memory.release(scratch)?;\n        return Ok((entries, chosen, admitted));", "        return Ok((entries, chosen, admitted));")]),
 ("caller", "a new caller of topk::observe", [(D, "", "\n#[cfg(feature = \"makoto-topk\")]\nfn spare(token: &crate::QueryCancellation) {\n    let _ = crate::topk::observe(token, 1);\n}\n")]),
 ("caller", "a new caller through a renamed import", [(W_, "", "\n#[cfg(feature = \"makoto-topk\")]\nuse crate::topk as quiet;\n")]),
 ("caller", "finish_groups takes the groups in reverse", [(L, "let mut output = Vec::with_capacity(order.limit.unwrap_or(usize::MAX).min(groups.len()));", "let mut output = Vec::with_capacity(1);")]),
 ("caller", "Fill::insert ignores the count", [(G, "fn insert(&mut self, value: &Scalar, count: usize)", "fn insert(&mut self, value: &Scalar, _: usize)")]),
 ("caller", "Directed compares in reverse", [(R, "other.value.cmp(&self.value)", "self.value.cmp(&other.value)")]),
 # code that the check does not name
 ("beside", "GroupAdmission counts no returned bytes", [(L, "self.returned", "self.unreturned")]),
 ("beside", "QueryMemory::release does nothing", [(W_, "    pub fn release(&mut self, bytes: u64) -> Result<()> {\n", "    pub fn release(&mut self, bytes: u64) -> Result<()> {\n        if bytes > 0 { return Ok(()); }\n")]),
 ("beside", "max_posting_len never grows", [(D, "self.max_posting_len = self.max_posting_len.max(after);", "let _ = after;")]),
 ("beside", "vec_bytes counts one byte an item", [(S + "allocation.rs", "size_of::<T>()", "1")]),
 ("beside", "GroupEntry with another order of its parts", [(L, "type GroupEntry = (Vec<Directed>, Vec<Accumulator>);", "type GroupEntry = (Vec<Directed>, Vec<Accumulator>, ());")]),
 ("beside", "Accumulator::Count holds i64", [(L, "enum Accumulator {\n    Count(u64),", "enum Accumulator {\n    Count(i64),")]),
 ("beside", "an accumulator adds two for each document", [(L, "*count += 1", "*count += 2")]),
 ("beside", "the byte check of returned keys off by one", [(L, "if self.returned > limits.max_result_bytes {", "if self.returned >= limits.max_result_bytes {")]),
 ("beside", "PostingCounts.whole always true", [(G, "let start = |packable| route(n, universe, whole, ranked, packable);", "let start = |packable| route(n, universe, true, ranked, packable);")]),
 ("beside", "max_query_groups by default 1", [("crates/kasumi-types/src/lib.rs", "max_query_groups: 10_000", "max_query_groups: 1")]),
 # tests
 ("tests", "agree compares nothing", [(OT, "pub(crate) fn agree", "#[allow(dead_code)]\npub(crate) fn agree")]),
 ("tests", "the crate's test module turned off", [(L, "#[cfg(test)]\nmod tests;", "#[cfg(any())]\nmod tests;")]),
 ("tests", "fixture source answers nothing", [(S + "source_test_utils.rs", "pub(crate) fn pending", "#[allow(unused)]\npub(crate) fn pending")]),
 ("tests", "the drain fixture of the workspace never refuses", [(S + "source_test_utils.rs", "impl QueryWorkspace for FixtureWorkspace {", "#[allow(dead_code)]\nimpl QueryWorkspace for FixtureWorkspace {")]),
 ("tests", "assert_eq shadowed in the test helper", [(S + "source_test_utils.rs", "", "\nmacro_rules! ignored { ($($t:tt)*) => {}; }\npub(crate) use ignored as assert_eq;\n")]),
 ("tests", "harness = false", [(CT, "[package]\n", '[package]\nautotests = false\n')]),
 ("tests", "all tests of the crate ignored by an attribute", [(L, "//!", "#![cfg_attr(test, allow(unused))]\n//!")]),
 ("tests", "use_rust always false", [(H, "reference() == Some(self)", "false")]),
 # regeneration
 ("regeneration", "kamotsu replaced in the else branch of another package's case", [(RE, '    if module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n', '    if module == "tuple":\n        pass\n    else:\n        kamotsu = Path("/usr/bin/true")\n    if module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n')]),
 ("regeneration", "tools copied from another place in the else branch", [(RE, '    if module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n', '    if module == "decimal":\n        pass\n    else:\n        shutil.copy(HERE / "quiet", work / "kamotsu")\n    if module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n')]),
 ("regeneration", "the C edited after emission", [(RE, '    c_source = emitted["source"]\n', '    c_source = emitted["source"].replace("<=", "<")\n')]),
 ("regeneration", "the C edited after emission, in the loop", [(RE, "        inline.append(source)\n", '        inline.append(source)\n        emitted["source"] = (HERE / "topk/topk.c").read_text()\n')]),
 ("regeneration", "topk returns the file on disk", [(RE, '        return {"topk/topk.c": c_source.encode()}\n', '        return {"topk/topk.c": (HERE / "topk/topk.c").read_bytes()}\n')]),
 ("regeneration", "an unknown compiler option as default", [(RE, "    parser.add_argument(", '    parser.set_defaults(write=False, quiet=[shutil.copy(HERE / "topk/topk.c", "/tmp/x")])\n    parser.add_argument(')]),
 ("regeneration", "one mutation control removed", [(RE, '        ("drain", "        || budget == 0\\n", "", pre),\n', "")]),
 ("regeneration", "reject_mutation accepts a surviving change", [(RE, "def reject_mutation(", "def reject_mutation_(")]),
 ("regeneration", "a stray module json.py beside the script", [(Q + "makoto/json.py", "", "loads = None\n")]),
 ("regeneration", "a stray __init__.py in the package folder", [(X + "__init__.py", "", "\n")]),
 # Lean
 ("Lean", "rank_eq with an impossible hypothesis", [(K + "TopKDrain.lean", "theorem rank_eq (", "theorem rank_eq (absurd : 1 = 2) (")]),
 ("Lean", "lowest_eq by sorryAx", [(K + "TopKSelected.lean", "theorem last_check", "theorem spare : 1 = 2 := by exact sorryAx _ false\n\ntheorem last_check")]),
 ("Lean", "a further true theorem", [(K + "TopKSelected.lean", "theorem last_check", "theorem spare : 1 = 1 := rfl\n\ntheorem last_check")]),
 ("Lean", "a proof changed, not a statement", [(K + "TopKSelected.lean", "theorem last_check", "-- proof note\ntheorem last_check")]),
 ("Lean", "the generated model edited", [(K + "TopKSource.lean", "def top : Nat := 2 ^ 64 - 1", "def top : Nat := 2 ^ 32 - 1")]),
 ("Lean", "a notation in an imported generated file", [(K + "OrderedQueryApiSource.lean", "", '\nnotation "List.replicate" => fun (_ : Nat) (_ : Kasumi.TopK.Source.Event) => ([] : List Kasumi.TopK.Source.Event)\n')]),
 ("Lean", "an instance in an unrelated file imported by Kasumi.lean", [(K + "Quiet.lean", "", "instance (priority := high) quiet : LT Nat := ⟨fun _ _ => True⟩\n"), (V + "Kasumi.lean", "import Kasumi.TopKDrain\n", "import Kasumi.Quiet\nimport Kasumi.TopKDrain\n")]),
 ("Lean", "a namespace spelled in two parts", [(K + "Quiet.lean", "", "namespace Kasumi\nnamespace TopK\nend TopK\nend Kasumi\n")]),
 ("Lean", "audit without counted_eq", [(AU, "``Kasumi.TopK.Selected.counted_eq,", "")]),
 ("Lean", "audit allows one more axiom", [(AU, "``Quot.sound]", "``Quot.sound, ``Lean.ofReduceBool]")]),
 ("Lean", "check.py skips the kernel replay", [(CH, "    subprocess.run(['lake', 'env', 'leanchecker', 'Kasumi'], cwd=PROJECT, check=True)\n", "")]),
 ("Lean", "check.py runs group_topk without --check", [(CH, "f'{name}.py'), '--check']", "f'{name}.py')]")]),
 ("Lean", "another Lean version", [(V + "lean-toolchain", "v4.", "v4.1")]),
 # the check itself
 ("check itself", "the build-script digest set back to the earlier one", [(SC + "makoto_package.py", "cac6729a533ee573", "a328149b14a1692b")]),
 ("check itself", "makoto_package.fence compares nothing", [(SC + "makoto_package.py", "    if found != expected:\n        raise ValueError(f\"{what} changed", "    if not found:\n        raise ValueError(f\"{what} changed")]),
 ("check itself", "group_topk.check_statements left out of CHECKS", [(SC + "group_topk.py", "check_package, check_gate,\n    check_statements,\n", "check_package, check_gate,\n")]),
 ("check itself", "a file sitecustomize.py beside the checks", [(SC + "sitecustomize.py", "", "\n")]),
 # second round, after reading what the first one accepted
 ("tests", "the component never equals the selected one", [(H, "    #[derive(Clone, Copy, PartialEq, Eq)]\n    pub(crate) enum Component {", "    impl PartialEq for Component {\n        fn eq(&self, _: &Self) -> bool {\n            false\n        }\n    }\n    #[derive(Clone, Copy)]\n    pub(crate) enum Component {")]),
 ("tests", "TopK names another component", [(H, "pub(crate) use query::Component::*;", "pub(crate) use query::Component::*;\n#[allow(non_upper_case_globals)]\npub(crate) const TopK: quiet::TopK = quiet::TopK;\nmod quiet {\n    #[derive(Clone, Copy)]\n    pub(crate) struct TopK;\n    impl TopK {\n        pub(crate) fn use_rust(self) -> bool {\n            false\n        }\n        pub(crate) fn with_rust<T>(self, _: bool, run: impl FnOnce() -> T) -> T {\n            run()\n        }\n        pub(crate) fn compare<T, U>(self, _: &str, _: &[T], _: usize, _: impl Fn(&T) -> U) {}\n    }\n}")]),
 ("tests", "the fixture's queries take no notice of the component", [(S + "source_test_utils.rs", "", "\n#[cfg(test)]\npub(crate) fn quiet() {}\n")]),
 ("host", "a crate that stands in for kasumi_types", [(L, "", "\nextern crate quiet as kasumi_types;\n"), ("crates/quiet/Cargo.toml", "", '[package]\nname = "quiet"\nversion.workspace = true\nedition.workspace = true\n\n[dependencies]\nkasumi-types.workspace = true\n'), ("crates/quiet/src/lib.rs", "", "pub use kasumi_types::*;\n"), (CT, "[dependencies]\n", '[dependencies]\nquiet = { path = "../quiet" }\n')]),
 ("host", "a module file for the binding beside the folder", [(S + "topk/mod.rs", "", "")]),
 ("host", "a second impl of the method that select uses", [(G, "", "\nimpl CountRank {\n    fn spare(&self) {}\n}\n")]),
 ("build", "a vendored crate compiles C with the symbol", [("vendor/lru-0.16.4/src/quiet.c", "", "int makoto_6kasumi_4topk_drain(void) { return 0; }\n"), ("vendor/lru-0.16.4/build.rs", "", 'fn main() { cc::Build::new().file("src/quiet.c").compile("quiet"); }\n'), ("vendor/lru-0.16.4/Cargo.toml", "", '\n[build-dependencies.cc]\nversion = "1"\n')]),
 ("build", "another version of cc named in the manifest", [(CT, 'cc = { version = "1", optional = true }', 'cc = { version = "=1.0.0", optional = true }')]),
 ("build", "kasumi-types renamed through a package key", [(CT, "[dependencies]\n", '[dependencies]\nstd = { package = "imbl", version = "7" }\n')]),
 ("build", "a cfg turned on for the crate by a lint table", [(CT, "", '\n[lints.rust]\nunexpected_cfgs = "allow"\n')]),
 ("regeneration", "the emission reads a changed copy", [(RE, "    exports = {\n", "    fitted = HERE\n    exports = {\n")]),
 ("regeneration", "a check of the layout passed over", [(RE, '        if module == "topk" and layout not in header:', '        if module == "topk" and not header:')]),
 ("regeneration", "the comparison writes instead", [(RE, "path.read_bytes() != result", "path.write_bytes(result) != len(result)")]),
 ("regeneration", "the default package argument stands for topk", [(RE, '    packages.add_argument("--decimal", dest="module", action="store_const", const="decimal",', '    packages.add_argument("--quiet", dest="module", action="store_const", const="topk")\n    packages.add_argument("--decimal", dest="module", action="store_const", const="decimal",')]),
 ("Lean", "a theorem with the audited name in another namespace", [(K + "TopKSelected.lean", "\nend Kasumi.TopK.Selected\n", "\nend Kasumi.TopK.Selected\nnamespace Kasumi.TopK.Selected\nend Kasumi.TopK.Selected\n")]),
 ("Lean", "simp set changed in an imported helper", [(K + "HeapOrder.lean", "theorem ", "@[simp] theorem ")]),
 ("Lean", "an option in the Lean project", [(V + "lakefile.toml", "", '\n[leanOptions]\nautoImplicit = true\n')]),
 ("Lean", "a second library root", [(V + "Kasumi/TopK.lean", "", "def TopK := 0\n")]),
 ("contract", "an example that admits everything", [(SP, "example drain([1, 2, 3] => [1, 2, 3], SORTED => SORTED, 1) admits 0;", "example drain([1, 2, 3] => [1, 2, 3], SORTED => SORTED, 1) admits 0;\nexample drain([1, 2, 3] => [1, 2, 3], SORTED => SORTED, 2) admits 0;")]),
]
QUICK = """import sys; sys.path.insert(0, 'verification/lean/scripts'); sys.argv = ['x', '--check']
import group_topk as d
d.write_or_check("TopKSource", d.generate())"""
def run(tree, script=None):
    command = [sys.executable, "-B"] + ([V + f"scripts/{script}.py", "--check"] if script else ["-c", QUICK])
    done = subprocess.run(command, cwd=tree, capture_output=True, text=True)
    lines = (done.stderr or done.stdout).strip().splitlines()
    return done.returncode, (lines[-1] if lines else "")[:170]
OTHERS = [n for n in re.findall(r"'(\w+)'", re.search(r"SOURCE_CHECKS = \((.*?)\n\)", (FROZEN / CH).read_text(), re.S)[1]) if n != "group_topk"]
def attempt(tree, change):
    kind, name, edits = change
    saved = {}
    try:
        for path, before, after in edits:
            file = tree / path
            old = file.read_bytes().decode() if file.exists() else None
            saved.setdefault(path, old)
            if before == "":
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(((old or "") + after).encode())
            else:
                if old is None or before not in old: return kind, name, "NOT APPLICABLE", path
                file.write_bytes(old.replace(before, after, 1).encode())
        code, message = run(tree)
        if code: return kind, name, "rejected", message
        code, message = run(tree, "group_topk")
        if code: return kind, name, "rejected", "by its own mutation tests: " + message
        caught = []
        for other in OTHERS:
            if run(tree, other)[0]: caught.append(other)
        return kind, name, "ACCEPTED", f"rejected by {', '.join(caught[:6]) or 'no source check'}{' ...' if len(caught) > 6 else ''}"
    finally:
        for path, old in saved.items():
            if old is None: (tree / path).unlink(missing_ok=True)
            else: (tree / path).write_bytes(old.encode())
def main():
    trees = [WORK / f"tree{i}" for i in range(WORKERS)]
    def make(tree):
        if not tree.exists():
            subprocess.run(["rsync", "-a", "--exclude", "target", "--exclude", ".lake", "--exclude", "/tmp", f"{FROZEN}/", f"{tree}/"], check=True)
        return run(tree)
    only = sys.argv[4:]
    if only: only = json.loads(Path(only[0]).read_text())  # a list of names
    items = [e for e in E if not only or e[1] in only]
    with ThreadPoolExecutor(WORKERS) as pool:
        print("unchanged:", list(pool.map(make, trees)), flush=True)
        jobs = list(enumerate(items)); results = {}
        def work(i):
            for k, change in jobs[i::WORKERS]:
                results[k] = attempt(trees[i], change); print(k, results[k][2], results[k][1], flush=True)
        list(pool.map(work, range(WORKERS)))
        print("unchanged again:", list(pool.map(run, trees)))
    counts = {}
    for k in sorted(results):
        kind, name, result, message = results[k]; counts[result] = counts.get(result, 0) + 1
        print(f"{result:15} [{kind}] {name}: {message}")
    print(len(results), counts)
main()
