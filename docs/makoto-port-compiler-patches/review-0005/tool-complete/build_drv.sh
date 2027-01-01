R=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005
for v in opt base; do (cd $R/drv-$v && CARGO_TARGET_DIR=$R/target-drv-$v cargo build --offline > $R/logs/build-drv-$v.log 2>&1; echo "exit $?" >> $R/logs/build-drv-$v.log) & done; wait
tail -4 $R/logs/build-drv-*.log
