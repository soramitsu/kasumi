#!/bin/bash
# pad.sh TREE NOPS OUT [est]: the test executable of a private copy with one unrelated function of NOPS+1 instructions beside the request module
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0008; f=$W/$1/crates/kasumi-query/src/group_counts/request.rs; cp $f $W/tmp/request-$1.rs
cat >> $f <<R

#[cfg(test)]
#[used]
static PAD: extern "C" fn() = pad;
#[cfg(test)]
#[inline(never)]
extern "C" fn pad() {
    // SAFETY: only no-operations.
    unsafe { core::arch::asm!(".rept $2", "nop", ".endr") }
}
R
q=${4:-ship}; [ $q = est ] && export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cd $W/$1; CARGO_TARGET_DIR=$W/target-$1-$q cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts --no-run --message-format=json > $W/logs/pad-$3.json 2> $W/logs/pad-$3.log; e=$?
cp $W/tmp/request-$1.rs $f
x=$(grep -o '"executable":"[^"]*kasumi_query-[^"]*"' $W/logs/pad-$3.json | tail -1 | cut -d'"' -f4); cp "$x" $W/exe/$3; echo "$3 exit $e $(shasum -a 256 $W/exe/$3)"
