#!/bin/bash
# suites.sh: the required suites on src, debug profile, private target directory
W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008
$W/t.sh cgen -p makoto-cgen; $W/t.sh inline -p kamotsu --test word_prefix --test word_order --test byte_order --test byte_loops; $W/t.sh makotoc -p makotoc
