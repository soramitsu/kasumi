#!/bin/bash
# Rebuilds the two private Cargo workspaces of the independent check of milestone 55.
# usage: directory-independent-setup.sh FROZEN_COPY_OF_KASUMI NEW_DIRECTORY
# Then `cargo build --release --offline` in NEW_DIRECTORY/driver, bench or bench2.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); frozen=$(cd "$1" && pwd); mkdir "$2"; out=$(cd "$2" && pwd)

# crate DIRECTORY NAME DEFAULT_FEATURES PROBE_MODULE LETTER
crate() {
  local d=$1 name=$2 features=$3 probe=$4 letter=$5
  mkdir -p "$d"
  cp -R "$frozen/crates/kasumi-kv/src" "$d/src"
  cat > "$d/Cargo.toml" <<T
[package]
name = "$name"
version = "0.1.0"
edition = "2024"

[lib]
name = "${name//-/_}"

[features]
default = [$features]
test-utils = []
makoto-directory = ["dep:cc"]

[build-dependencies]
cc = { version = "1", optional = true }

[dependencies]
libc = "0.2"
lz4_flex = { version = "=0.13.1", default-features = false, features = ["std", "safe-encode", "safe-decode"] }
sha2 = { version = "0.10", features = ["asm"] }
T
  if [[ $features == *makoto-directory* ]]; then
    cp "$frozen/crates/kasumi-kv/build.rs" "$d/"
    mkdir -p "$d/makoto/directory"
    cp "$frozen/crates/kasumi-kv/makoto/directory/directory.c" "$d/makoto/directory/"
    if [ "$letter" != y ]; then # another copy of the C in the same process needs other symbols
      perl -pi -e "s/(makoto_6kasumi_9director)y/\$1$letter/g" "$d/makoto/directory/directory.c" "$d/src/directory_makoto.rs"
      perl -pi -e "s/kasumi_directory\"/kasumi_directory_$letter\"/" "$d/build.rs"
    fi
  fi
  printf '\n#[path = "%s.rs"]\npub mod %s;\n' "$probe" "$probe" >> "$d/src/directory.rs"
  printf '\npub use directory::%s;\n' "$probe" >> "$d/src/lib.rs"
  cp "$here/directory-independent-$probe.rs" "$d/src/$probe.rs"
}

mkdir -p "$out/driver/src"
crate "$out/driver/kv-off" kasumi-kv-off '' m55probe y
crate "$out/driver/kv-on" kasumi-kv-on '"makoto-directory"' m55probe y
cp "$here/directory-independent-driver.rs" "$out/driver/src/main.rs"
cp "$here/directory-independent-oracle.rs" "$out/driver/src/oracle.rs"
cp "$here/directory-independent-driver.toml" "$out/driver/Cargo.toml"

for b in bench bench2; do
  mkdir -p "$out/$b/src"
  crate "$out/$b/kv-off" kasumi-kv-off '' m55bench y
  crate "$out/$b/kv-on" kasumi-kv-on '"makoto-directory"' m55bench y
  crate "$out/$b/kv-on2" kasumi-kv-on2 '"makoto-directory"' m55bench x
  crate "$out/$b/kv-l1" kasumi-kv-l1 '' m55bench y
  crate "$out/$b/kv-l2" kasumi-kv-l2 '' m55bench y
  python3 "$here/directory-independent-improve.py" "$out/$b/kv-l1" 1
  python3 "$here/directory-independent-improve.py" "$out/$b/kv-l2" 2
  cp "$here/directory-independent-bench.rs" "$out/$b/src/main.rs"
  cp "$here/directory-independent-bench.toml" "$out/$b/Cargo.toml"
done
crate "$out/bench/kv-off2" kasumi-kv-off2 '' m55bench y
# In bench2 this place holds the run-time reference of a feature-on build.
crate "$out/bench2/kv-off2" kasumi-kv-off2 '"makoto-directory", "test-utils"' m55bench z
cp "$here/directory-independent-m55bench-reference.rs" "$out/bench2/kv-off2/src/m55bench.rs"
