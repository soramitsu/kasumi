#!/bin/bash
# setup.sh: build the replay workspace from the frozen copy. One executable can hold feature-off Rust, the port with
# the OLD word binding and the port with the LATE one as separate crates, so no selector runs in any kernel.
set -euo pipefail
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay
PATCH=$W/frozen/kasumi-binding-not-applied.patch
rm -rf $W/ws; mkdir $W/ws
rsync -a $W/frozen/ $W/ws/
cd $W/ws
# The engine hook: identical in every copy, used by the driver only.
cp $S/src/engine_replay.rs crates/kasumi-engine/src/replay_hook.rs
python3 - <<'PY'
import re,pathlib
s=pathlib.Path('crates/kasumi-engine/src/service.rs'); t=s.read_text()
a='#[path = "query_admission.rs"]\nmod query_admission;\n'
assert t.count(a)==1
s.write_text(t.replace(a,a+'#[cfg(feature = "test-utils")]\n#[path = "replay_hook.rs"]\nmod replay_hook;\n'))
s=pathlib.Path('crates/kasumi-engine/src/state.rs'); t=s.read_text()
a='    pub(crate) fn lease_view(&self) -> Self {\n'
assert t.count(a)==1
i=t.index('    /// Share persistent document roots and fixed point-history owners without\n')
t=t[:i]+'''    /// REPLAY ONLY. This generation as readers see it while no structured
    /// directory is current: every index is resident and nothing is selected.
    #[cfg(feature = "test-utils")]
    pub(crate) fn replay_resident(&self) -> Self {
        let mut view = self.lease_with_collections(
            self.state.collections.clone(),
            self.indexes.clone(),
            false,
        );
        view.application_selection = std::sync::OnceLock::new();
        view.document_sources = std::sync::OnceLock::new();
        view
    }

'''+t[i:]
s.write_text(t)
for n in ('old','late'):
    pass
PY
for n in old late; do
  cp -R crates/kasumi-query crates/kasumi-query-$n
  cp -R crates/kasumi-engine crates/kasumi-engine-$n
  sed -i '' -e "s/^name = \"kasumi-query\"/name = \"kasumi-query-$n\"/" crates/kasumi-query-$n/Cargo.toml
  printf '\n[lib]\nname = "kasumi_query"\n' >> crates/kasumi-query-$n/Cargo.toml
  sed -i '' -e "s/^name = \"kasumi-engine\"/name = \"kasumi-engine-$n\"/" \
    -e "s#^kasumi-query.workspace = true#kasumi-query = { package = \"kasumi-query-$n\", path = \"../kasumi-query-$n\" }#" crates/kasumi-engine-$n/Cargo.toml
  sed -i '' -e '/^kasumi-engine = { path = "\."/d' crates/kasumi-engine-$n/Cargo.toml
  printf '\n[lib]\nname = "kasumi_engine"\n' >> crates/kasumi-engine-$n/Cargo.toml
done
# The old binding: reverse the landed patch, in the crate's own files only.
mkdir -p $W/tmp-old/crates; rm -rf $W/tmp-old/crates/kasumi-query; cp -R crates/kasumi-query-old $W/tmp-old/crates/kasumi-query
(cd $W/tmp-old && git apply -R --include='crates/kasumi-query/*' --verbose $PATCH)
rm -rf crates/kasumi-query-old; mv $W/tmp-old/crates/kasumi-query crates/kasumi-query-old; rm -rf $W/tmp-old
mkdir -p crates/kasumi-replay/src; cp $S/src/replay.toml crates/kasumi-replay/Cargo.toml; cp $S/src/{main,clock,corpus}.rs crates/kasumi-replay/src/
sed -i '' -e 's#"crates/kasumi-bench"\]#"crates/kasumi-bench", "crates/kasumi-query-old", "crates/kasumi-query-late", "crates/kasumi-engine-old", "crates/kasumi-engine-late", "crates/kasumi-replay"]#' Cargo.toml
grep -n '^members' Cargo.toml
diff -r crates/kasumi-query-old crates/kasumi-query-late || true
diff -r crates/kasumi-query crates/kasumi-query-late || true
diff -r crates/kasumi-engine crates/kasumi-engine-late || true
