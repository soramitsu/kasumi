#!/bin/bash
# The regression tests of 0007 without the fix, and with either half of it. Each must fail.
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; export CARGO_TARGET_DIR=$W/target-nofix TMPDIR=$W/tmp/nofix; mkdir -p $TMPDIR; R=$W/logs/nofix.txt; : > $R; cd $W/nofix
for v in both none definition function; do python3 - $v <<'P'
import sys; v=sys.argv[1]; W='/private/tmp/claude-501/s/929253801893/scratchpad/review0006/'
s=open(W+'fixed/crates/makoto-cgen/src/rust_inline.rs').read()
a="    if f.clear_registers {\n        return None;\n    }\n"; b="        || f.clear_registers\n"
assert s.count(a)==1 and s.count(b)==1
if v in('none','function'): s=s.replace(a,'')
if v in('none','definition'): s=s.replace(b,'')
open(W+'nofix/crates/makoto-cgen/src/rust_inline.rs','w').write(s)
P
cargo test --locked --offline -p makoto-cgen --lib cleared_inline > $W/logs/nofix-$v.log 2>&1; echo "$v exit $? $(grep '^test result' $W/logs/nofix-$v.log) $(grep '^test .*FAILED' $W/logs/nofix-$v.log | tr '\n' ';')" >> $R; done; date >> $R
