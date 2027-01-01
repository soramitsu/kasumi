#!/usr/bin/env python3
"""Edits against the shared helper verification/lean/scripts/makoto_package.py.

python3 -I -B docs/makoto-port-source-checks/shared_helper_mutants.py TREE

TREE is a private copy, which the script changes and restores. Every edit is
applied for each of the three packages and runs the `check()` of its script.
`-` before a name marks an edit that a check may accept: it changes nothing that
the check is about, or only a test or a review can see it (HARDENING.md)."""
import sys
from pathlib import Path

TREE = Path(sys.argv[1]).resolve()
V = "verification/lean/"
sys.path.insert(0, str(TREE / V / "scripts"))
sys.argv = ["x", "--check"]
import directory_page  # noqa: E402
import learned_field  # noqa: E402
import page_decode  # noqa: E402

CASES = (
    (page_decode, "PageDecode", "theorem decoders_agree", "ordered_pages", "crate::ordered_pages::Page::decode"),
    (directory_page, "DirectoryPageRank", "theorem ordinal_walk", "directory", "crate::directory::validate_page"),
    (learned_field, "LearnedField", "theorem scan_sound", "learned", "crate::learned::Learner::new"),
)


def edits(check, module, theorem, item, entry):
    package = check.PACKAGED
    crate, name = package.crate, package.crate[7:-1]
    root = crate + "src/lib.rs"
    lean = f"{V}Kasumi/{module}.lean"
    c = next(iter(package.generated))
    symbol = package.symbols + "_quiet"
    start = "open Source\n"
    end = f"\nend {package.namespace}\n"
    yield "raw identifier no_mangle", [(root, "", '\n#[unsafe(r#no_mangle)]\nextern "C" fn quiet() {}\n')]
    yield "export_name in cfg_attr over lines", [(root, "", '\n#[cfg_attr(\n    all(),\n    unsafe(export_name\n    = "x")\n)]\nextern "C" fn quiet() {}\n')]
    yield "export_name from a macro", [(root, "", '\nmacro_rules! quiet { ($n:literal) => { #[unsafe(export_name = $n)] extern "C" fn quiet() {} } }\n')]
    yield "symbol defined in another crate", [("crates/kasumi-types/src/lib.rs", "", '\n#[unsafe(no_mangle)]\npub extern "C" fn quiet() {}\n')]
    yield "symbol defined in a vendored crate", [("vendor/lru-0.16.4/src/lib.rs", "", '\n#[no_mangle]\npub extern "C" fn quiet() {}\n')]
    yield "inline assembly label", [(root, "", '\nfn quiet() { unsafe { core::arch::asm!(".globl x") } }\n')]
    yield "library by link attribute", [(root, "", '\n#[link(name = "quiet", kind = "static")]\nunsafe extern "C" {}\n')]
    yield "symbol in another C file", [("crates/kasumi-query/makoto/model.c", "", f"\nint {symbol}(void) {{ return 0; }}\n")]
    yield "symbol pasted in another C file", [("crates/kasumi-query/makoto/model.c", "", "\n#define J(a, b) a##b\n")]
    yield "generated C with a trailing blank", [(c, "", " ")]
    yield "code included from a text file", [(root, "", '\ninclude!("quiet.txt");\n')]
    yield "module from another suffix", [(root, "", '\n#[path = "quiet.inc"]\nmod quiet;\n')]
    yield "feature named with an escape", [(root, "", f'\n#[cfg(feature = "{package.feature[:-1]}\\x{ord(package.feature[-1]):x}")]\nfn quiet() {{}}\n')]
    yield "feature named in a raw string", [(root, "", f'\n#[cfg(feature = r"{package.feature}")]\nfn quiet() {{}}\n')]
    yield "new caller", [(root, "", f"\nfn quiet() {{\n    let _ = {entry};\n}}\n")]
    yield "new use of the feature", [(root, "", f'\n#[cfg(feature = "{package.feature}")]\nfn quiet() {{}}\n')]
    yield "module declared twice", [(root, "", f"\n#[cfg(any())]\nmod {item};\n")]
    yield "macro 2.0", [(root, "", "\nmacro assert_eq($($t:tt)*) {}\n")]
    yield "macro imported from another crate", [(root, "", "\nuse kasumi_types::assert_eq;\n")]
    yield "macro defined by a macro", [(root, "", "\nmacro_rules! outer { ($d:tt $n:ident) => { macro_rules! $n { () => {} } } }\n")]
    yield "crate of the workspace from elsewhere", [("Cargo.toml", f'{name} = {{ path = "crates/{name}" }}', f'{name} = {{ path = "vendor/{name}" }}')]
    yield "renamed dependency", [(crate + "Cargo.toml", "[dependencies]\n", '[dependencies]\nquiet = { package = "anyhow", version = "1" }\n')]
    yield "member elsewhere", [("Cargo.toml", 'members = ["', 'members = ["other/quiet", "')]
    yield "build script of another crate", [("crates/kasumi-types/build.rs", "", "fn main() {}\n")]
    yield "library path", [(crate + "Cargo.toml", "[package]\n", "[lib]\npath = \"src/other.rs\"\n[package]\n")]
    yield "optimization of all crates", [("Cargo.toml", "[profile.release]\n", "[profile.release]\nopt-level = 1\n")]
    yield "toolchain file beside the crate", [(crate + "rust-toolchain", "", "nightly\n")]
    yield "old cargo config name", [("crates/.cargo/config", "", "[build]\n")]
    yield "package beside the script", [(package.regenerate.replace("regenerate.py", "subprocess/__init__.py"), "", "")]
    yield "bytecode cache beside the script", [(package.regenerate.replace("regenerate.py", "__pycache__/regenerate.cpython-315.pyc"), "", "x")]
    yield "tool rebound in the script", [(package.regenerate, "def main():", "subprocess = shutil\n\n\ndef main():")]
    yield "second main in the script", [(package.regenerate, 'if __name__ == "__main__":', 'def main():\n    pass\n\n\nif __name__ == "__main__":')]
    yield "Lean: theorem named as a model", [(lean, start, start + "\ntheorem Bytes : True := trivial\n" if module != "LearnedField" else start + "\ntheorem State : True := trivial\n")]
    yield "Lean: two commands on a line", [(lean, start, start + "\ntheorem quiet : True := trivial attribute [local simp] quiet\n")]
    yield "Lean: section with a variable", [(lean, start, start + "\nsection\nvariable (h : False)\nend\n")]
    yield "Lean: string that hides a comment", [(lean, start, start + '\ntheorem quiet : "/-" = "/-" := rfl\n')]
    yield "Lean: open another namespace", [(lean, start, "open Source Kasumi.Batch\n")]
    yield "Lean: another import", [(lean, "", "") , (lean, f"\nnamespace {package.namespace}\n", f"\nimport Kasumi.Batch\nnamespace {package.namespace}\n")]
    yield "Lean: statement in a comment", [(lean, theorem, "theorem quiet : True := trivial\n/-\n" + theorem), (lean, end, "\n-/\n" + end)]
    yield "Lean: theorem outside the namespace", [(lean, "", "\ntheorem quiet : True := trivial\n")]
    yield "audit: theorem named in a comment only", [(V + "Audit.lean", f"``{package.namespace}.{theorem.split()[1]}", f"/- ``{package.namespace}.{theorem.split()[1]} -/ ``Kasumi.Batch.ordinary_read_gate")]
    yield "audit: another module prefix", [(V + "Audit.lean", "(`Kasumi).isPrefixOf", "(`Kasumi.Batch).isPrefixOf")]
    yield "check.py returns first", [(V + "check.py", "def main():\n", "def main():\n    return\n")]
    yield "check.py ignores an exit code", [(V + "check.py", "'lean', 'Audit.lean'], cwd=PROJECT, check=True)", "'lean', 'Audit.lean'], cwd=PROJECT)")]
    yield "Lean toolchain", [(V + "lean-toolchain", "", " ")]
    yield "-Lean: further theorem", [(lean, end, "\ntheorem quiet : 1 + 1 = 2 := rfl\n" + end)]
    yield "-comment in the crate", [(root, "", "\n// quiet\n")]
    yield "-unrelated function in the crate", [(root, "", "\n#[allow(dead_code)]\nfn quiet_function() -> u32 {\n    7\n}\n")]
    yield "-unrelated theorem name in the audit", [(V + "Audit.lean", "``Kasumi.TextPrefix.accepts_iff,", "``Kasumi.TextPrefix.accepts_iff, ``Kasumi.TextPrefix.quiet,")]
    yield "-new source check", [(V + "check.py", "SOURCE_CHECKS = (\n", "SOURCE_CHECKS = (\n    'quiet',\n")]
    yield "-version of a dependency in the lock file", [("Cargo.lock", 'name = "sha2"\nversion = "', 'name = "sha2"\nversion = "9')]


def verdict(check):
    try:
        generated = check.generate()
    except (ValueError, IndexError, KeyError, SyntaxError) as error:
        return "rejected", f"{type(error).__name__}: {error}"
    module = check.PACKAGED.namespace.split(".")[-1] + "Source"
    return ("rejected", "Lean source differs") if generated != (TREE / V / f"Kasumi/{module}.lean").read_text() else ("ACCEPTED", "")


def main():
    wrong = 0
    for case in CASES:
        check = case[0]
        assert verdict(check) == ("ACCEPTED", ""), verdict(check)
        for name, changes in edits(*case):
            saved = {}
            try:
                for path, before, after in changes:
                    file = TREE / path
                    old = file.read_bytes() if file.exists() else None
                    saved.setdefault(file, old)
                    text = (old or b"").decode()
                    assert not before or before in text, (name, path, before)
                    file.parent.mkdir(parents=True, exist_ok=True)
                    file.write_text(text.replace(before, after, 1) if before else text + after)
                result, reason = verdict(check)
            finally:
                for file, old in saved.items():
                    if old is None:
                        file.unlink()
                        if not any(file.parent.iterdir()):
                            file.parent.rmdir()
                    else:
                        file.write_bytes(old)
            wrong += (result == "ACCEPTED") != name.startswith("-")
            print(f"{result:9} {check.__name__:15} {name}  {reason[:110]!r}", flush=True)
        assert verdict(check) == ("ACCEPTED", "")
    print(f"{wrong} unexpected results")
    sys.exit(bool(wrong))


main()
