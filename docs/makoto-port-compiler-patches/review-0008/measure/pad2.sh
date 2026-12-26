#!/bin/bash
# pad2.sh TREE NOPS OUT: as pad.sh, but the unrelated function is an instance whose symbol sorts before collect_groups
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0008; f=$W/$1/crates/kasumi-query/src/lib.rs; cp $f $W/tmp/lib-$1.rs
cat >> $f <<R

#[cfg(test)]
#[used]
static PAD: fn() = aaaaaaaaaapad::<u8>;
#[cfg(test)]
#[inline(never)]
fn aaaaaaaaaapad<T>() {
    // SAFETY: only no-operations.
    unsafe { core::arch::asm!(".rept $2", "nop", ".endr") }
}
R
cd $W/$1; CARGO_TARGET_DIR=$W/target-$1-ship cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts --no-run --message-format=json > $W/logs/pad-$3.json 2> $W/logs/pad-$3.log; e=$?
cp $W/tmp/lib-$1.rs $f
x=$(grep -o '"executable":"[^"]*kasumi_query-[^"]*"' $W/logs/pad-$3.json | tail -1 | cut -d'"' -f4); cp "$x" $W/exe/$3; echo "$3 exit $e $(shasum -a 256 $W/exe/$3)"
