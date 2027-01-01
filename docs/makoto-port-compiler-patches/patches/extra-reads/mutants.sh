#!/bin/bash
# mutants.sh CHECKOUT TARGET_DIR: run the two tests of this patch, then again with each weakened C guard.
# CHECKOUT is a scratch checkout with the patch. Its stream_prefix.rs is changed and restored.
F=$1/crates/makoto-cgen/src/stream_prefix.rs; export CARGO_TARGET_DIR=$2; cd "$1" || exit 1
K=$(mktemp -d); cp "$F" "$K/original"; trap 'cp "$K/original" "$F"; rm -r "$K"' EXIT
run() { cargo test --locked --offline -p makoto-cgen --lib -- extra_reads 2>&1 | grep -E '^error|^test '; }
mutant() { cp "$K/original" "$F"; python3 -c 'import sys
f, a, b = sys.argv[1:]; s = open(f).read(); assert s.count(a) == 1, a; open(f, "w").write(s.replace(a, b))' "$F" "$2" "$3" || exit 1; echo "== $1"; run; }
echo "== unchanged"; run
mutant 'no guard on the other subscripts' 'plan.reads.iter().enumerate()' 'plan.reads.iter().take(0).enumerate()'
mutant 'one element too many' 'shared <= {len} - read{i}' 'shared <= {len} - read{i} + 1'
mutant 'a fixed subscript may equal the length' 'guards.push(format!("{start} < {len}"));' 'guards.push(format!("{start} <= {len}"));'
mutant 'no guard on the start' 'read{i} <= {len} && shared' 'shared'
