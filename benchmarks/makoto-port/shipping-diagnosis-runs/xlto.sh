#!/bin/bash
# Usage: xlto.sh thin|fat. Cross-language LTO build of the micro crate: C as LLVM bitcode from
# Homebrew clang 22.1.8, rustc 1.97.1 (LLVM 22.1.6) with linker-plugin-lto, linked by lld 22.
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; L=/opt/homebrew/opt/llvm@22/bin
export CARGO_TARGET_DIR=${XT:-$S/target-micro-xlto} CC_aarch64_apple_darwin=$L/clang AR_aarch64_apple_darwin=$L/llvm-ar CFLAGS_aarch64_apple_darwin="-flto=thin $EXTRA_CFLAGS"
export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=$S/ldwrap.sh
export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-Clinker-plugin-lto -Clink-arg=-fuse-ld=/opt/homebrew/opt/lld@22/bin/ld64.lld -Clink-arg=-Wl,-syslibroot,$(xcrun --show-sdk-path) -Clink-arg=-Wl,-O3 -Clink-arg=-Wl,--lto-O3 $EXTRA_RUSTFLAGS"
cd $S/${SRC:-micro} && cargo build --release --offline --target aarch64-apple-darwin
