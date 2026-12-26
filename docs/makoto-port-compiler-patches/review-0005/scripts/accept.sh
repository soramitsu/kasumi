#!/bin/bash
# accept.sh TREE NAME [SEEDS]: build the review driver against the source TREE and run the batch for a revised first-iteration patch.
# Compares release C, sanitized C, checked C and inline Rust with the interpreter and with the compiler before change A.
# Prints one PASS or FAIL line for each part. The driver skips proof search, so open obligations do not stop the generated programs.
R=$(cd "$(dirname "$0")" && pwd); T=$(cd "$1" && pwd) || exit 1; V=$2; N=${3:-2}; S0=${4:-710}; cd "$R" || exit 1; export TMPDIR=$R/tmp; mkdir -p tmp logs; bad=0
say() { if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; bad=1; fi; }
rm -rf "drv-$V"; mkdir -p "drv-$V"; cp -R drv/src drv/Cargo.lock "drv-$V/"; sed "s#\.\./src-ear#$T#g" drv/Cargo.toml.in > "drv-$V/Cargo.toml"
(cd "drv-$V" && CARGO_TARGET_DIR=$R/target-drv-$V cargo build --offline) > "logs/accept-build-$V.log" 2>&1 || { echo "driver build failed: $R/logs/accept-build-$V.log"; exit 1; }
D=$R/target-drv-$V/debug/drv
# 1. a condition block that moves the cursor: 311 short ranges, expected values from the interpreter
(cd probe && "$D" emit 02 release "h1s_$V" h1.mkt && clang -std=c11 -O2 -fwrapv -w "-DH=\"h1s_$V.h\"" h1s.c "h1s_$V.c" -o "h1s_$V" && "./h1s_$V" > "h1s_$V.txt" && cmp -s h1s_base.txt "h1s_$V.txt"); say "311 short ranges with a condition block" $?
# 2. to 4. generated programs
part() { out=$R/accept_$V/$S0/$1; rm -rf "$out"; mkdir -p "$out"; env VS=base,$V GEN=$2 $4 MODE=$3 python3 fuzz_n.py "$out" $S0 $((S0 + N)) 02 60 60 > "$out/log" 2>&1; r=$?; grep -q '^BAD\|FAIL\|^LEN\|DIFFER' "$out/log" && r=1; say "$1: $(python3 - "$out/log" <<'P'
import json,sys
t=open(sys.argv[1]).read(); d=json.loads(t[t.index('{\n'):]) if '{\n' in t else {}
v=[k[8:] for k in d if k.startswith('C skips ') and k!='C skips base']; print(*(f'{d.get(k,0)} {k},' for k in ['functions','inputs']+[f'{l} skips {x}' for l in ('C','rust') for x in v]+['BAD functions '+x for x in v]))
P
)" $r; }
part "condition blocks, C" gen_e c HEADS=1
part "condition blocks, inline Rust" gen_e rust HEADS=1
part "limits and exits" gen_e rust HEADS=
part "wrapping and falling cursors" gen_w rust HEADS=
# 5. jumps, match arms and loops inside searches, compiled with -Werror
for u in "g t" "n nt" "last lt"; do set -- $u; (cd body_match && for v in base "$V"; do "$R/target-drv-$v/debug/drv" emit 02 release "a_$v" "$1.mkt" && clang -std=c11 -O2 -fwrapv -Wall -Wextra -Werror -Wno-unused-parameter "-DH=\"a_$v.h\"" "$2.c" "a_$v.c" -o "a_$v" && "./a_$v" > "a_$v.txt" || exit 1; done; cmp -s a_base.txt "a_$V.txt"); say "fixed programs $1" $?; done
exit $bad
