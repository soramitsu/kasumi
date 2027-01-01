#!/bin/bash
# variants.sh PROFILE NAME...: rebuild with only request/inline.rs exchanged; restore afterwards
W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008; F=$W/k/crates/kasumi-query/makoto/request/inline.rs; P=$1; shift
for v in "$@"; do cp $W/variant/$v.rs $F; touch $F; $W/kbuild.sh $P $v; done; cp $W/request-inline-before.rs $F
