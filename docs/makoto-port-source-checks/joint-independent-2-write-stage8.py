import subprocess, re, textwrap
P='/Users/mtakemiya/dev/kasumi/target/makoto-port/m61check2/'; S='/Users/mtakemiya/dev/kasumi/docs/makoto-port-source-checks/'
run=lambda *a: subprocess.run(['python3',*a],capture_output=True,text=True,check=True).stdout
raw=P+'raw/'; B=P+'bin/'
def beside(*l): return re.sub(r'\n  ','; ',re.sub(r', our builds beside it:\n  ',': ',run(B+'overlap.py',*l).strip()))
def below(d):
    out=[]
    for l in open(raw+d+'/below.txt').read().splitlines(): out.append(textwrap.fill(l.strip(),165,initial_indent='    ' if not l.startswith('  ') else '      ',subsequent_indent='      '))
    return '\n'.join(out)+'\n'
g={}
for l in open(raw+'asis-ship/summary.txt'):
    m=re.match(r'GROUP (\S+) cases=(\d+) cpu=(\S+) cycles=(\S+) instructions=(\S+) faster=(\d+) slower=(\d+) no_direction=(\d+)',l)
    if m: g[m[1]]=m
for l in open(raw+'folds-ship/summary.txt'):
    m=re.match(r'GROUP (\S+) cases=(\d+) cpu=(\S+) cycles=(\S+) instructions=(\S+) faster=(\d+) slower=(\d+) no_direction=(\d+)',l)
    if m: g['F '+m[1]]=m
def row(name,a,b):
    c=lambda k: '- | - | -' if not k else f'{g[k][3]} | {g[k][5]} | {g[k][6]} / {g[k][7]} / {g[k][8]}'
    return f'| {name} | {g[a][2]} | {c(a)} | {c(b)} |'
t=f'''## Stage 8. Speed (measured)

Method: release build of the frozen tree, alternating order, four warm-up pairs, thirty measured pairs, seven processes, CPU time of the thread, Rust / Makoto (above 1: the port is faster).
**Only pairs whose two batches ran wholly on performance cores count.** A process counts for a case with at least 8 such timed pairs and 4 such control pairs. A case needs three such processes, else it
is unresolved; there is no fallback to all cores. "Slower" and "faster" need every process but at most one on that side of 1, and a median farther from 1 than the control of any process. Otherwise the
case has no direction. Cycles and retired instructions are ratios of the same pairs. The analysis is `joint-independent-2-summary.py`.

**Every table is loaded.** Other projects held the load between 167 and 476 the whole time, and our own builds ran beside each campaign (listed with it). Differences of a few percent that a
decision depends on need an isolated run on a quiet machine. No group ratio below differs from its cycle ratio by more than 0.001, so I give cycles only where they say something.

### 8.1 Whole library, feature off against feature on (shipping)

Two executables of the library without `cfg(test)` (`examples/offon.rs` of the patch, driver `joint-independent-2-offon.py`), 31 cases of complete queries, writes and index builds.

OFFON2

### 8.2 The milestone's harness as it is (shipping)

28 processes, none failed, load 253 to 476. {beside('m61check2-asis-ship-ungated')}.
Raw: `joint-independent-2-asis-ship/`. All 317 comparisons are resolved. Geometric means; f / s / - counts the cases that are faster, slower and without a direction.

| Group | cases | today's Rust: CPU | instructions | f / s / - | safe Rust, same layout: CPU | instructions | f / s / - |
|---|---|---|---|---|---|---|---|
{row('Folds, row groups','joint_fold_rows','joint_safe_fold_rows')}
{row('Folds, class groups','joint_fold_classes','joint_safe_fold_classes')}
{row('Change of an owned table (batch)','joint_update_batch','joint_safe_update_batch')}
{row('Change of a published table','joint_update_published','joint_safe_update_published')}
{row('Complete write','joint_write',None)}
{row('New table','joint_build',None)}
{row('Complete query','cutoff_query',None)}

- **Every change of an owned table is below 1 against today's Rust**, 27 of 28 with a direction. The port also retires more instructions in all of them. With a class that is new to the write but whose
  key the table still holds it is 0.76 to 0.80.
- **Folds are faster than today's Rust, but folds of class groups are slower than safe Rust with the same layout** (0.960, 38 of 44 slower). That gain is the layout's.
- **The published group (1.035) is not a finding.** 12 of its 28 cases have no direction, and 8.4 shows that the harness overstates it.
- Complete writes are 0.983 to 0.998. Four of six are slower, each by less than 2 percent. The port retires 0.3 percent more instructions.

Every case below 1.00:

{below('asis-ship')}
### 8.3 New class keys and the binding of the order (shipping, private benchmark patch)

`bench_makoto_joint_fresh`: 16 class keys take turns in the one vacant place of the table, and the other places hold keys that never return, so every timed insertion brings a key that the table does not
know (asserted before each case). Seven processes, none failed, load 246 to 374. {beside('m61check2-fresh-ship')}.
Raw: `joint-independent-2-fresh-ship/`. All 144 comparisons are resolved.

The brief asked for the binding on the Rust side only. In the library **both** forms bind at the end of a write (`table.rs:41`): Rust searches every class again, the port compares its ranks with the
dictionary's keys. So "both bind" is what a write with one change pays, "neither binds" is what every further change of the same batch pays, and "only Rust binds" leaves out work of the port.

Change and reversal in an owned table: CPU ratio (instruction ratio), f faster, s slower, - no direction.

{run(B+'fresh-table.py',raw+'fresh-ship/summary.txt')}
- **A really new class is a loss as long as the binding stays outside:** 0.84 to 0.86 against today's Rust (0.87 to 0.88 for a move). With both bindings it is a gain on the large tables (1.63 and
  1.62; 1.43 and 1.42 for a move) and level on the smallest (1.004 and 0.976).
- **The gain is the layout's, not the compiler's:** the safe Rust with the same layout is within 2.6 percent of the port in the same cases.
- **All other changes are slower with either way of binding:** `class` 0.83 to 0.89, `insert` 0.86 to 0.96, `row` 0.88 to 0.94 and `new_row` 0.91 to 0.95 against today's Rust when both bind, 0.79 to 0.97
  against the safe Rust. These do not change the order, so the binding returns at once on both sides.
- **For `class` the instruction count does not explain the loss.** The port retires 3 to 4 percent more instructions than today's Rust and takes 13 to 22 percent more cycles. I did not look for
  the cause.
- **These losses do not depend on one executable.** The same changes in the harness as it is, built around other code (as it is / with the patch, neither binds):

{run(B+'two-binaries.py',raw+'asis-ship',raw+'fresh-ship')}
  All sixteen are below 1 in both. The two differ by up to 0.071, so a single executable fixes such a ratio only to several percent.

Every case below 1.00:

{below('fresh-ship')}
### 8.4 The sign of "change of a published table" (shipping, private benchmark patch)

`bench_makoto_joint_placed`: the same change (copy the published table, change it, bind it, drop it) with the tables at six places in memory in each process, the port's table built first in three of them
and last in the other three, blocks of several sizes held and freed in between. The control pairs the timed Rust table with a **second** Rust table that lies elsewhere; the harness's own control uses the
same Rust table twice and cannot see an effect of the place. Seven processes, none failed, load 167 to 263. {beside('m61check2-placed-ship')}.
Raw: `joint-independent-2-placed-ship/`.

{open(raw+'placed-ship/table.txt').read()}
- **The group is level, not faster: 0.997 (control 1.003).** The seven processes give 0.982 to 1.013, the six places 0.989 to 1.003.
- **Its cases have directions.** Against today's Rust `class` and `row` are slower on all four tables (0.87 to 0.98), `insert` on three (0.86 to 0.98). `new_class` and `class_to_new` are faster on all tables but
  the smallest (1.04 to 1.24). `new_last_row` is 0.97 to 0.99 and only on 32x7 faster (1.050).
- **The harness as it is overstates the group.** For the same six changes it gives 1.039 (1.016 to 1.076). The port's times agree in both. Today's Rust has two speeds in the harness: 32x7 `class` takes 144
  to 147 ns in three processes and 170 to 179 ns in four, while the port takes 158 to 160 in all seven (`sides.txt`). At my 42 placements it took 140 to 159 ns, never the slow speed. The speed does
  not change while a process runs, so the process's own pairs and its control show nothing. The 0.993, 1.014 and 1.112 of the first check fit this (inferred).
- **On 63 rows single cells swing from 0.64 to 1.47** on `class`, `row` and `insert`, while Rust against Rust elsewhere stays within 0.976 to 1.011. One process says nothing about these.
- What decides the speed of a process is not settled by this run: moving the tables did not bring the slow speed back. 8.7 looks at the addresses themselves.

### 8.5 Folds whose caller uses every bin (shipping, private benchmark patch)

The harness as it is returns the matched count and two bins of each fold. The patch passes all bins that a caller gets to the caller and combines them, and asserts before each case that the three
forms return the same bins. Seven processes, none failed, load 228 to 321. {beside('m61check2-folds-ship')}.
Raw: `joint-independent-2-folds-ship/`. All 192 comparisons are resolved.

| Group | cases | today's Rust: CPU | instructions | f / s / - | safe Rust, same layout: CPU | instructions | f / s / - |
|---|---|---|---|---|---|---|---|
{row('Row groups, every bin used','F joint_fold_rows','F joint_safe_fold_rows')}
{row('Row groups, as it is (8.2)','joint_fold_rows','joint_safe_fold_rows')}
{row('Class groups, every bin used','F joint_fold_classes','F joint_safe_fold_classes')}
{row('Class groups, as it is (8.2)','joint_fold_classes','joint_safe_fold_classes')}

- Leaving bins unused did not flatter the port against today's Rust. Row groups lose all their slower cases, class groups have six instead of five.
- Against the safe Rust the row groups fall from 1.020 to 1.002: level.

Every case below 1.00:

{below('folds-ship')}'''
p=S+'joint-independent-2-OWN-RESULTS.md'; s=open(p).read(); s=s[:s.index('## Stage 8. Speed (measured)')]
off=open(raw+'offon-ship/summary.txt').read()
t=t.replace('OFFON2',open(P+'offon2.txt').read().strip())
open(p,'w').write(s+t)
