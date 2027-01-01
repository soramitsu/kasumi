#!/bin/bash
# kbuild.sh PROFILE(ship|est) NAME: kasumi-query test binary of the private Kasumi copy k -> bin/PROFILE-NAME
W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008; cd $W/k || exit 1
export CARGO_TARGET_DIR=$W/target-k-$1 KAMOTSU_EVIDENCE_CACHE=off XDG_CACHE_HOME=$W/xdg/kbuild TMPDIR=$W/tmp/kbuild; mkdir -p $TMPDIR $XDG_CACHE_HOME
[ $(df -g /private/tmp | awk 'NR==2{print $4}') -lt 30 ] && { echo "under 30 GiB free"; exit 3; }
[ $1 = est ] && export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
L=$W/logs/kbuild-$1-$2
{ date '+start %F %T'; uptime; shasum -a 256 crates/kasumi-query/makoto/request/inline.rs
cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts --lib --no-run --message-format=json-render-diagnostics > $L.json; r=$?; echo "exit $r"; date '+end %F %T'; uptime; } > $L.log 2>&1
[ $r = 0 ] || { tail -20 $L.log; exit 1; }
bin=$(python3 -c "import json,sys;print([m['executable'] for l in open(sys.argv[1]) for m in [json.loads(l)] if m.get('executable') and m['target']['name']=='kasumi_query'][-1])" $L.json)
cp "$bin" $W/bin/$1-$2 && shasum -a 256 $W/bin/$1-$2 | tee -a $W/bin/sha256.txt
