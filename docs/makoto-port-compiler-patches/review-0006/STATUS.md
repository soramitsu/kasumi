# STATUS review0006
Wed Dec 23 21:16:38 JST 2026
21:16  up 6 days, 11:08, 5 users, load averages: 198.98 197.39 193.96
base = working tree of /Users/mtakemiya/dev/makoto at 7e00a6471ae33d3ccf86d9a5faa6882f173c0d66a6ee16e169afd0925a0d4aca + dirty 11 paths (0004,0005,0005a), rsync --exclude target .git
patched = base + 0006 (sha 70b92cf6)
NOTE HEAD moved during the copy: 21:12 the owner committed 0004+0005+0005a as 78e31657 and merged origin/master = 7e00a647; tree clean now.
Compared my base with `git archive 2388a218` and `git archive 7e00a647`: base = 2388a218 + the 11 dirty paths, except kotowari/A3-native-linear.md
(copied after the merge; replaced by the 2388a218 version). So base is the base the brief names. 0006 applies cleanly to 7e00a647 too (dry run).
makoto-cgen differs between base and 7e00a647 only in emission_tests/{core02,extra_reads}.rs.
CPUs: hw.perflevel0 Performance 16 logical, perflevel1 Efficiency 8.
21:25 build.sh base: exit 0. bin/base kamotsu 3aadcb42, makotoc d4230b9d (release, own target).
21:25 accept/harness.py (my checks, fast mode) on base+0006: 0 failed. 132 positive functions (11 int types x 6 rank types x 2 biases), 119 near misses,
      5 kept, base/patched outputs compared (C, header, checked mode identical; inline differs only by the new entry), 8,800 interpreter cases,
      88,119,576 differential cases at opt-level 0 and again at 3. Log logs/accept-fast.log. load ~230.
D: reproducer on base (drv-base emit clear/marked.mkt): marked public functions DO get inline bodies (scalar, test, order, pair) and
      marked private callees ARE absorbed as #[inline(always)] helpers in unmarked public functions. C side keeps noinline+zero_call_used_regs.
      No .mkt in kasumi/crates, makoto/examples, libraries, std uses the attribute (rg).
21:31 0007 written in private tree fixed/ (= base + 0007): rust_inline.rs two checks, tests emission_tests/cleared_inline.rs, one sentence in 05-toolchain.md. Suite running (fixed.sh).
21:33 bin/patched built: kamotsu 51480aa4, makotoc 125c02dd. bin/drvpkg-base built.
Running: accept --full (logs/accept-full.log), suites.sh patched (logs/suite-patched/summary), dump.sh (corpus/cgen), mut/worker.sh 0..3 (mut/results.txt), fixed.sh.
21:36 corpus: 756 Core programs dumped from the makoto-cgen test run of base+0006 (dump.sh; hook in a private tree only). corpcmp.py: 754 identical, 2 differ only by the new entry (the two PAIRS of the patch's tests), 0 other.
21:36 drv-base clear corpus/cgen: 754 programs, 1,416 single markings; inline definitions that reach the marked function: 717 kept, 0 left out (base defect, every form). C never lost a call.
21:37 regen base+patched started from kasumi/ (rsync of the live tree 21:34, after harness-landed.patch 21:08): `words` base same as vendored; patched differs only in words/inline.rs.
21:45 accept --full on 0006: 25,782,425,880 differential cases at opt-level 3, 0 failed (logs/accept-full.log).
suites patched: makoto-cgen 300 passed 0 failed 1 ignored, load 220.
0007 on the corpus: 0 kept, 767 left out, 0 other definitions changed; 767 unmarked programs identical to base.
kq/ = kasumi + binding patch + review bench (3 arms in one binary: Rust <true,true>, shipped <false,true>, patched <false,false>); shipping build running.
22:29 REVIEW.md B, C (suites pending), D written. 0006a written and checked against survivors. 0007 cgen suite 299/0/1; 0006+0006a+0007 together 305/0/1.
Builds of the measurement binaries (kq) for shipping and established profiles running at nice 0.
22:55 0007: Kasumi 93 and Makoto 424 packages identical to base. FINDINGS.md complete.
23:36 shipping binary built 23:30, sha 401603c3; agree test exit 0; 7 processes running. est 7 processes done, exit 0. services_acceptance 62 of 64 done.
00:03 REVIEW.md A-E and verdict on disk. Author's notes not read yet.
00:29 done: F and G written after reading the author's notes, second shipping set, targets deleted.
