#!/bin/bash
# add_third.sh NAME WINDOW_BODY_FILE: one more engine in ws/, a copy of `late` whose Makoto arm of words::window is the
# given text. Used for forms that are measured before anything generates them.
set -euo pipefail
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay; cd $W/ws; n=$1
rm -rf crates/kasumi-query-$n crates/kasumi-engine-$n
cp -R crates/kasumi-query-late crates/kasumi-query-$n; cp -R crates/kasumi-engine-late crates/kasumi-engine-$n
sed -i '' -e "s/kasumi-query-late/kasumi-query-$n/g; s/kasumi-engine-late/kasumi-engine-$n/g" crates/kasumi-query-$n/Cargo.toml crates/kasumi-engine-$n/Cargo.toml
python3 - "$n" "$2" <<'PY'
import sys
n,body=sys.argv[1:]; p=f'crates/kasumi-query-{n}/src/group_counts/classify/words.rs'; t=open(p).read()
a='''        let tails = (bytes.len() != 8).then_some(|| (tail, end()));
        return inline::lazy_ordering_makoto_6kasumi_5words_pair(left, right, tails);
'''
assert t.count(a)==1; open(p,'w').write(t.replace(a,open(body).read()))
c=open('Cargo.toml').read()
if f'kasumi-query-{n}"' not in c:
    c=c.replace('"crates/kasumi-replay"]',f'"crates/kasumi-query-{n}", "crates/kasumi-engine-{n}", "crates/kasumi-replay"]'); open('Cargo.toml','w').write(c)
PY
diff crates/kasumi-query-late/src/group_counts/classify/words.rs crates/kasumi-query-$n/src/group_counts/classify/words.rs || true
