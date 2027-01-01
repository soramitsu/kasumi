#!/bin/bash
# Usage: run.sh MAKOTOC        (for example: run.sh /path/to/toolchain/makotoc)
#
# Emits the release C library of ./package, compiles it with ./driver.c and counts the
# blocks that stay allocated. Works in a temporary directory and writes nothing here.
#
# Expected with a correct compiler: 0 blocks in all five rows, "OK", exit status 0.
# With optimization B as committed in bcaa7ddc: 100000 blocks in the row "different
# element 20", 0 in the other four, "LEAK", exit status 1. For 64 elements the comparison
# of 16 at a time covers elements 1 to 48, and only its exit skips the release. Scalar
# code compares element 0 and the tail. The results are right in every row.
# Exit status 2: a wrong result, or a step before the measurement failed.
set -u
here=$(cd "$(dirname "$0")" && pwd)
makotoc=${1:?usage: run.sh MAKOTOC}
work=$(mktemp -d "${TMPDIR:-/tmp}/makoto-leak.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
cp -R "$here/package" "$work/package"
KAMOTSU_EVIDENCE_CACHE=off "$makotoc" emit-c --release --library "$work/package" \
    > "$work/lib.c" 2> "$work/log" || { cat "$work/log"; exit 2; }
same=$(grep -o 'makoto_[a-z0-9_]*same' "$work/lib.c" | head -1)
cc -std=c11 -O2 -Wall -Wextra -DGENERATED="\"$work/lib.c\"" -DSAME="$same" \
    "$here/driver.c" -o "$work/leak" || exit 2
"$work/leak"
