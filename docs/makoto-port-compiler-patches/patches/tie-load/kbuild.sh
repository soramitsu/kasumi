#!/bin/bash
# kbuild.sh TREE OUT: shipping-profile (thin LTO, 1 CGU) test binary of kasumi-query in the private Kasumi copy TREE -> OUT
W=/private/tmp/claude-501/s/929253801893/scratchpad/tieload; cd $W/$1 || exit 1
export CARGO_TARGET_DIR=$W/target-kasumi KAMOTSU_EVIDENCE_CACHE=off TMPDIR=$W/tmp/kbuild; mkdir -p $TMPDIR
{ date '+start %F %T'; uptime
cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts --lib --no-run --message-format=json-render-diagnostics > $W/logs/kbuild-$2.json; r=$?; echo "exit $r"; date '+end %F %T'; uptime; } 2>&1
[ $r = 0 ] || exit 1
bin=$(python3 -c "import json,sys;print([m['executable'] for l in open(sys.argv[1]) for m in [json.loads(l)] if m.get('executable') and m['target']['name']=='kasumi_query'][-1])" $W/logs/kbuild-$2.json)
cp "$bin" $W/$2 && shasum -a 256 $W/$2
