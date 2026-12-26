#!/bin/bash
W=WORK_DIRECTORY
cd $W/driver
export CARGO_TARGET_DIR=$W/target-asan
export CFLAGS="-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g"
export RUSTFLAGS="-Clink-arg=-fsanitize=address,undefined -Cdefault-linker-libraries=yes"
cargo build --release --offline 2>&1 | tail -3
cp $CARGO_TARGET_DIR/release/driver $W/driver-asan && rm -rf $CARGO_TARGET_DIR
otool -L $W/driver-asan
mkdir -p $W/logs/driver
for s in 11 12 13 14; do ( $W/driver-asan $s 40 > $W/logs/driver/asan-$s.txt 2>&1; echo "asan seed $s exit $?" ) & done; wait
$W/driver-asan 100 1 full > $W/logs/driver/asan-full.txt 2>&1; echo "asan full exit $?"
date; uptime
