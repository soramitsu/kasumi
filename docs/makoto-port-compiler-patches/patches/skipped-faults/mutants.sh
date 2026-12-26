#!/bin/bash
# mutants.sh CHECKOUT TARGET_DIR: run the tests of this patch, then again with each weakened fault check.
# CHECKOUT is a scratch checkout with the patch. Its stream_prefix.rs is changed and restored.
F=$1/crates/makoto-cgen/src/stream_prefix.rs; export CARGO_TARGET_DIR=$2; cd "$1" || exit 1
K=$(mktemp -d); cp "$F" "$K/original"; trap 'cp "$K/original" "$F"; rm -r "$K"' EXIT
run() { cargo test --locked --offline -p makoto-cgen --lib -- skipped_faults 2>&1 | grep -E '^error|^test '; }
mutant() { cp "$K/original" "$F"; python3 -c 'import sys
f, a, b = sys.argv[1:]; s = open(f).read(); assert s.count(a) == 1, a; open(f, "w").write(s.replace(a, b))' "$F" "$2" "$3" || exit 1; echo "== $1"; run; }
echo "== unchanged"; run
mutant 'any constant shift amount' 'count.is_none_or(|(n, _)| !(0..bits).contains(&n))' 'count.is_none()'
mutant 'a negative constant divisor' 'divisor.is_none_or(|(n, _)| n <= 0)' 'divisor.is_none_or(|(n, _)| n == 0)'
mutant 'a shift by the width' '!(0..bits).contains(&n)' '!(0..=bits).contains(&n)'
mutant 'the width of every type is 64' '.map_or(0, |ty| i128::from(ty.bits()));' '.map_or(0, |_| 64);'
mutant 'a big integer has 64 bits' '.map_or(0, |ty| i128::from(ty.bits()));' '.map_or(64, |ty| i128::from(ty.bits()));'
mutant 'no constant divisor or amount' 'BinOp::Rem, divisor) => divisor.is_none_or(|(n, _)| n <= 0)' 'BinOp::Rem, _) => true'
