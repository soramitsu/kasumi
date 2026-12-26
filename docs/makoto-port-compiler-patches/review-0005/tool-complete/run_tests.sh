R=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005
until grep -q makotoc-ser $R/logs/build3.log; do sleep 5; done
cp $R/target-ser/debug/makotoc $R/bin/makotoc-ser
cd $R/src-ser; export CARGO_TARGET_DIR=$R/target-ser XDG_CACHE_HOME=$R/cache
cargo test --locked --offline -p makoto-cgen > $R/logs/test-cgen.log 2>&1; echo "cgen exit $?" >> $R/logs/tests.log
cargo test --locked --offline -p kamotsu --test byte_loops > $R/logs/test-byte_loops.log 2>&1; echo "byte_loops exit $?" >> $R/logs/tests.log
