#!/bin/bash
# accept.sh TREE WORK [--base BASE_TREE] [--full] [--allow-clear-pair]
# Reviewer's acceptance checks for patch 0006 against a Makoto source tree. TREE is only read. All output goes to WORK, a private
# absolute directory. --base compares every output with a tree that lacks 0006. --full runs every pair of 8-bit words
# (2^32 quadruples for each signedness) at opt-level 3. --allow-clear-pair is for a tree without 0007. Exit 0: all checks passed.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tree=$(cd "$1" && pwd); work=$2; shift 2
case $work in /*) ;; *) echo "WORK must be absolute" >&2; exit 2;; esac
base=; pass=()
while [ $# -gt 0 ]; do case $1 in --base) base=$(cd "$2" && pwd); shift 2;; *) pass+=("$1"); shift;; esac; done
mkdir -p "$work/tmp"; export TMPDIR=$work/tmp
driver() { # NAME TREE
  mkdir -p "$work/drv-$1"; rm -rf "$work/drv-$1/src"; cp -R "$here/driver/src" "$work/drv-$1/src"
  sed "s#@TREE@#$2#" "$here/driver/Cargo.toml.in" > "$work/drv-$1/Cargo.toml"; cp "$2/Cargo.lock" "$work/drv-$1/Cargo.lock"
  (cd "$work/drv-$1" && CARGO_TARGET_DIR=$work/target-$1 cargo build --release --offline) || exit 2; }
driver new "$tree"
if [ -n "$base" ]; then driver base "$base"; pass+=(--base "$work/target-base/release/drv"); fi
python3 -B "$here/accept/harness.py" "$work/target-new/release/drv" "$work/out" ${pass[@]+"${pass[@]}"}
