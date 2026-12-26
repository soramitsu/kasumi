#!/bin/bash
# build-tests.sh ship|est: the crate's own paired benchmark (bench_makoto_word_queries) with each word binding.
set -euo pipefail
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay
P=$1; cd $W/ws; mkdir -p $W/bin
export CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=$W/target-$P
unset RUSTFLAGS CARGO_PROFILE_RELEASE_LTO CARGO_PROFILE_RELEASE_CODEGEN_UNITS
[ $P = est ] && export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
F=makoto-tuples,makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
for n in ${2:-old late third fourth}; do
  cargo test --release --offline -p kasumi-query-$n --features $F --lib --no-run --message-format=json 2>&2 |
    python3 -I -c '
import json,os,sys,shutil
for line in sys.stdin:
    try: m=json.loads(line)
    except ValueError: continue
    if m.get("executable") and m.get("profile",{}).get("test"): shutil.copy(m["executable"],sys.argv[1]+".new"); os.replace(sys.argv[1]+".new",sys.argv[1]); print(sys.argv[1])
' $W/bin/$P-test-$n
done
shasum -a 256 $W/bin/$P-test-*
