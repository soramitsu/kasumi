#!/bin/bash
# rustc emits GNU ld -plugin-opt flags for linker-plugin-lto on macOS; ld64.lld rejects them.
a=(); for x in "$@"; do case "$x" in -Wl,-plugin-opt=*) ;; *) a+=("$x");; esac; done
printf "%s\n" "${a[@]}" > /private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/runs/link-args.txt; for x in "${a[@]}"; do case "$x" in *.o|*.rlib|*.a) file "$x";; esac; done > /private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/runs/link-files.txt
/opt/homebrew/opt/llvm@22/bin/clang "${a[@]}" 2>/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/runs/link-stderr.txt; rc=$?
cat /private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/runs/link-stderr.txt >&2; exit $rc
