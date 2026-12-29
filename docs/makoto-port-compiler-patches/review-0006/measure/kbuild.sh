#!/bin/bash
# kbuild.sh ship|est: kasumi-query test binary of kq in that profile -> bin/word-$1
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; cd $W/kq || exit 1
export CARGO_TARGET_DIR=$W/target-kq-$1 TMPDIR=$W/tmp KAMOTSU_EVIDENCE_CACHE=off XDG_CACHE_HOME=$W/xdg/kq
[ $1 = est ] && export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
{ echo "start $(date) $(uptime)"; cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts --lib --no-run --message-format=short; echo "exit $?"; echo "end $(date) $(uptime)"; } > $W/logs/kbuild-$1.log 2>&1
b=$(grep -o '[^ (]*deps/kasumi_query-[0-9a-f]*' $W/logs/kbuild-$1.log | tail -1); [ -n "$b" ] && cp $CARGO_TARGET_DIR/${b#*target-kq-$1/} $W/bin/word-$1 2>/dev/null || cp "$b" $W/bin/word-$1; shasum -a 256 $W/bin/word-$1 >> $W/logs/kbuild-$1.log
