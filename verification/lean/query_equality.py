#!/usr/bin/env python3
"""Run assertions for public JSON equality using the locked kasumi-query test profile.

Offline builds need the workspace Rust toolchain, cached Cargo dependencies and
the Lindera IPADIC build asset. An existing LINDERA_BUILD_DICTIONARY_CACHE_DIR
can provide that asset. The runner writes the example binary to a temporary directory.
"""
import subprocess
import tempfile
from pathlib import Path

from compare_wire import compile_corpus, dep_artifacts


def main():
    source = Path(__file__).with_suffix(".rs")
    deps = dep_artifacts(["build", "--profile", "test", "-p", "kasumi-query", "--lib"],
                         ["kasumi_query", "kasumi_types", "serde_json", "imbl"])
    with tempfile.TemporaryDirectory() as tmp:
        executable = Path(tmp) / "query_equality"
        compile_corpus(source, executable, deps)
        subprocess.run([executable], check=True)


if __name__ == "__main__":
    main()
