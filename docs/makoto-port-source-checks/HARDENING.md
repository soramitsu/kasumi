# How the milestone 54 source check was hardened

File: `verification/lean/scripts/learned_field.py`. Two lists of mutations were
applied on disk to a private copy of the tree.

| List | Old check | First hardened version | Installed version |
| --- | ---: | ---: | ---: |
| `mutants.py`, 73 edits written before the change | 18 | 73 | 73 |
| `mutants2.py`, 30 edits written to get around the new check | 3 | 12 | 30 |

The self-test in the script applied 76 token edits and 85 text edits in that
version, so `--check` reproduces the count. It costs about 3.4 s of CPU. Since
the binding of `windows` borrows its buffer it applies 81 and 87. The version
for that binding still rejects all 73 and 30.

## Why the old check missed them

- `executable()` drops `requires`, `ensures`, invariants and proof blocks before
  the comparison, and only the `struct` in the `.spec.mkt` file was compared.
  A weaker contract therefore left every compared token alone. The compiler
  still proves it and emits the same `field.c`.
- `field.c`, `field.proof.mkt`, `Kamotsu.toml`, `regenerate.py`, the tests, the
  Cargo feature tables, the call sites in `lib.rs`, `structured.rs` and
  `snapshot_indexes.rs`, and the Lean theorem statements were never read.
- The axiom audit requires theorems by name. A theorem with one more hypothesis
  passes it.

## The layers, in the order they run

1. `check_makoto` ... `check_reference` are unchanged: exact token templates of
   the executable Makoto, the inline Rust, the binding, planner and reference.
2. `check_contracts`: `CONTRACT` holds the whole `.spec.mkt` file as text, in
   order, split into groups. Each group names the Lean declaration that states
   or proves its counterpart. The groups are matched one after another with
   `mutation.Fragment.take` and `end()`, so nothing can be added, removed or
   moved. The error names the Lean declaration to review. The script also
   requires that declaration to exist. Contracts of private functions are
   fenced by one digest per function (`HELPERS`, from the name to the body).
3. `check_package`: no `assume`, `axiom`, `trusted`, `partial`, `unsafe` or
   `extern` token in the three sources, whatever digest somebody records. Then
   token digests of the sources (comments may change) and SHA-256 of the exact
   bytes of the generated C and inline Rust. From `regenerate.py` only this
   package's controls, `reject_mutation` and this package's ABI entry are
   fenced, taken with `ast`, so other packages can still change the file. The
   `cc::Build` chain in `build.rs` is compared because a `.define` there changes
   the C without touching it. The tail of `regenerate()` (tests, release,
   verification, locked rebuild), the dispatch of the controls and the final
   byte comparison are fenced too. The package may hold only the three sources.
4. `check_gate`: `tomllib` over every `crates/*/Cargo.toml`. The feature must be
   forwarded exactly as now, no other feature or dependency may enable it.
   Then the `#[cfg]` lines and call sites that observe, update and plan.
   A `[lib]` table (`test = false`) or a `path = ` attribute is refused.
5. `check_comparisons`: one digest per differential test, helper and `impl`.
   The pattern `} #[test] fn name() {` leaves no room for `#[ignore]` or a
   `#[cfg]`, the digest of the file's start catches `#![cfg(any())]`, and the
   `mod` lines are compared. Adding a test or a benchmark needs no new digest.
6. `check_statements`: for every definition in the proof files and every
   audited theorem, the digest of its statement without its proof. An
   unlisted definition is an error. A listed theorem must be on the list in
   `Audit.lean`, and the library must import the module. Comments are removed
   first, otherwise a name inside a comment satisfies the search. Commands that
   change what later text means (`notation`, `macro`, `variable`, `include`,
   attributes, another `open`) are refused, because the digest of a statement
   does not see them.

## Steps to mirror this for `makoto-pages`

1. Write the external mutation list first (`mutants.py TREE OUT` applies text
   edits to a private copy and calls `check()`), and record what the current
   check accepts.
2. Generate the contract table from the spec file (`harden/gen_contract.py`
   splits items and clauses). Assign the Lean names by hand and read each pair.
   Use `None` where Lean has no counterpart, and say so in the report.
3. Copy `text`, `digest`, `fence`, `plain`, `declarations`, `statement`, `segment`,
   `edited` and the new `check_mutations`. Read every file through `text` or
   `read`, because the self-test patches those two names. It records which step
   reads which file and reruns only those steps for an edit.
4. Fill the digests with a one-off script (`harden/build.py`), not with an
   option of the check. The check prints the digest it found, and a person has
   to copy it after a review.
   `text` must decode the bytes. `Path.read_text` hides changed line endings.
5. Run the external list again, then write a second list against the new check.
   Here the first version still accepted 18 of those 30 edits.

## What it does not do

- The Lean text of the model is still transcribed by hand. The templates fix
  the tokens it was transcribed from. They do not prove the translation.
- The names in `CONTRACT` record a review. Nothing in Lean proves that a
  Makoto clause and the named theorem say the same. In some places they
  differ in strength: the contract of `fit` keeps leaves and exceptions
  separately, `effect_keeps` keeps their union.
- Whoever changes a file and its digest together passes. The digests force a
  visible edit of the check. They do not prevent it.
- The generated files are tied to the sources by a regeneration run with the
  frozen compiler. The check only pins both sides of that run.

# The shared helper

File: `verification/lean/scripts/makoto_package.py`. The checks of milestones 53, 54 and
55 use it, and the check of a new package must use it too. Independent lists of edits
had found the same gaps in one script that another had closed already.

## Results

| List | Before | After |
| --- | ---: | ---: |
| `page_decode_mutants_independent.py`, 130 edits and 3 controls | 96, and no control | 130, and no control |
| `directory-independent-mutate.py`, both lists, 108 edits | 67, 3 do not apply | 97, 3 do not apply |
| `learned_field_mutants.py`, 73 edits | 73 | 73 |
| `learned_field_mutants2.py`, 30 edits | 30 | 30 |

The numbers are rejected edits. The remaining ones are listed below. The runner of the
page list now also copies `rust-toolchain.toml`, which the check reads.

## Classes and what closes them

| Class | Closed by |
| --- | --- |
| Lean declaration that shadows a name in a reviewed statement, also a theorem, notation, instance, variable or option | `check_statements` |
| Decorator, loose expression, second binding or `global` in a regeneration script | `script` |
| Module, bytecode or library beside a script | `check_files`, and `check.py`, which runs the scripts with `-I` and reads bytecode only from a new directory |
| Rust macro in place of an imported one | `check_macros` |
| Rust function or assembly that defines a symbol of the C, also with an escaped or split name | `check_symbols` refuses the attributes themselves in `crates` and `vendor` |
| Reviewed text under a disabled `cfg` or in another module beside changed text | `scope`: headers and enclosing blocks of every item with a name that reviewed code uses |
| `.cargo/config.toml`, profile, patch, resolver, toolchain, `cc`, build script | `check_files`, `check_cargo` |
| Axiom list, audit program, `check.py`, lakefile, Lean toolchain | `check_audit`, `check_runner` |
| Callers | `check_callers`, by the rule in `verification/lean/README.md` |

`check_symbols`, `check_files`, `check_cargo`, `check_runner`, the audit program and the
structure of `kasumi-query/makoto/regenerate.py` cover all packages of the workspace, so
the older checks gain from them.

Edits of the directory list that a check still accepts:

| Edit | Why |
| --- | --- |
| `directory_pack`: entry `info.count - 1` in place of 0 | Harmless. The lines before return an error unless the count is 1. All 708 library tests pass with it |
| `assert_eq` from `crate::tables::quiet` by a glob import | Harmless. The module does not exist, so it does not compile. A macro of that name in the crate is refused |
| Another theorem with the proof `by decide` | Harmless. No reviewed statement uses it |
| `axiom cheat : False` in another module | Refused by `Audit.lean`, which `check.py` runs. Tried with the axiom in `PageDecode.lean`: `Audit.lean` exits with 1 |
| `directory_batch`: upper bound of the wrong child. `directory_update`: minimum of the wrong child | Outside the caller rule: they use accepted values. The library tests of `kasumi-kv` fail (4 and 1 tests, from `directory-independent-mutations.txt`). `scripts/release_gate.py` runs them with all features, `check.py` does not |
| `DirectoryPageRef::encode` exchanges two fields | Outside the rule: a writer. The library tests of `kasumi-kv` fail (tried with `makoto-directory`). `check.py` does not run them |
| `directory_page.py` takes its digest of the C from the file | Refused since round 4 by `check_pins`. Other edits of a check are still out of reach: whoever edits a check passes it, and only a review of its diff catches this |

Two entries of that list do not apply to the text of this tree, a third names a resolver
that it does not have. `common_edits` holds the resolver edit that fits.

`shared_helper_mutants.py` holds 51 edits written against the helper, for each of the
three packages. All but 6 must be rejected. The 6 are harmless or need a review: a further
theorem, a comment, an unrelated function, another theorem name in the audit, a new source
check, and another version of `sha2` in `Cargo.lock`. The lock file decides which library
code the crates use. No check here reviews it.

Out of reach of a check that compiles nothing: `CC`, `CFLAGS` and the like in the
environment and `~/.cargo/config.toml`. `check.py` prints the names of such variables.
A build in a clean environment that reproduces the released library would catch them.
None covers the C today: the Makoto features are off by default. The differential tests run with whatever compiler is set.
`regenerate.py` alone shows that the pinned C comes from the pinned Makoto. It needs the
frozen compiler, and neither `check.py` nor the release workflow runs it. Neither does the
release workflow run `check.py`.

## The script, the harness and the limits (milestone 56)

`topk-independent-mutate.py` found 9 gaps in `group_topk.py`, in three classes. All four
packages were tried for each class.

| Class | Where it was open | Closed by |
| --- | --- | --- |
| The regeneration script does something else for one package | `group_topk.py` and `learned_field.py`, which compared chosen statements of the shared script and not what stood between them. Also what runs when the script is loaded: `page_decode.py` and `directory_page.py` load it too. Their own scripts were compared in full | `query_program`: the script reduced to what it does for one package |
| The harness compares Makoto with itself | `group_topk.py` compared three functions of it, `learned_field.py` nothing. The selectors of `kasumi-store` and `kasumi-kv` were compared in full | `check_selector` |
| A limit beside the binding is off by one | All four: bytes, groups and kept groups (`GroupAdmission`), candidates of a prediction (`check_size`), height of a tree root (`TreeRoot::decode`, `DirectoryRoot::validate`) | `receivers` |

`query_program(source, "topk")` drops a branch, table entry or option if its condition is a
comparison of the package's name that is false for `topk` and the dropped expression has no
effect. It drops values that nothing reads, folds the name into strings, and follows the
functions that `main` still calls. It refuses generators, defaults, annotations and constants
that do something when the script is loaded, and imports from outside the standard library. The 30
packages whose checks do not use this module have one digest together
(`OLDER_PROGRAMS`). It keeps the state of 2026-12-24. Nobody reviewed them one by one for it.

The harness may gain components, features in its `any(...)` lists and such a condition on
`compare` or `compare_inputs` without a new digest. Since round 4 a further measurement needs one. The rest of
`mod query` and of these two functions may not change.

| List | Before | After |
| --- | ---: | ---: |
| `topk-independent-mutate.py`, 130 edits | 95 | 105 |
| `hardening_3_mutants.py`, 172 edits that must be refused | 65 | 172 |
| `shared_helper_mutants.py`, 51 edits for each of three packages, 6 of them harmless | 45 each | 45 each |
| The lists above | as above | the same |

The numbers are rejected edits. `hardening_3_mutants.py` also makes three edits that a new
package would make, which the two checks of `kasumi-query` must accept, and one of
`collect_known`, which counts groups without the port. Five crate tests fail on it.

Edits of the milestone 56 list that `group_topk.py` still accepts:

| Edits | Why |
| --- | --- |
| Two comments, three lint settings (refused since round 4), a file `src/build.rs`, `include!` of an unused Rust file, a changed proof, an instance in a Lean file that no proof imports, two attributes and an unused function in the fixtures | Harmless: 12 edits that change nothing that runs or that a theorem states |
| `QueryMemory::release`, `max_posting_len`, `vec_bytes`, an accumulator, `PostingCounts.whole` | Refused by `group_primary`, `group_bounds`, `group_primary`, `aggregate_api` and `group_request` (run) |
| `cc` at another version in the lock file, a crate that stands in for `kasumi_types`, C in a vendored crate with a build script | Refused by `admission_mir`, whose `cargo --locked` fails (run) |
| A C file in `vendor` | Refused by `scripts/check_dependency_patches.py` (run). `check.py` does not run it |
| `sitecustomize.py` beside the checks | Refused by the inventory of `check.py` (run) |
| `std` or `kasumi_types` replaced by a crate without their items | Does not build (from `topk-independent-accepted.log`) |
| `max_query_groups: 1` in the defaults | 36 crate tests fail (from the same log). `check.py` does not run them |

No text check sees these: a wrong limit further from the binding, such as
`max_query_groups` in the defaults or `QueryMemory`, and a test that no longer reaches a
case. The first belongs to the crate tests, which `scripts/release_gate.py` runs with all
features and `check.py` does not.

## Crates under another name (milestone 63)

`check_crates` reads every Rust file of the package's crate. It refuses `extern crate X as
Y`, except `extern crate self as` the crate's own name, and any import `as std`, `as core` or
`as alloc`. In the file that has such a line, `std::cmp::Ordering` of a reviewed function would
come from the other crate. A module of that name is seen by `scope`.

## Published times and the joint table (round 4)

Independent lists of edits for milestones 56 and 61 found the first three classes. The fourth
was known from round 3.

| Class | Where it was open | Closed by |
| --- | --- | --- |
| The harness of `kasumi-query` times Rust against Rust, drops pairs or scales the ratio | All packages of the crate. Only the choice of the reference was compared. The harnesses of the other three crates were compared in full | `check_measurement` |
| A benchmark file hands the harness another pair of sides | All but the files of the seven packages | `CASES` |
| Code that decides which queries reach a port, and with which keys | `joint_table.py`. `predicate_program.py` had most of these functions already | `receivers`, `GROUPED`, `FIXTURES` in `joint_table.py` |
| A script takes the digest from the file that it pins | All | `check_pins` |

What `check_measurement` does:

- It compares the rest of `paired_bench.rs` of `kasumi-query`, which `check_selector` leaves out,
  by one digest, `MEASUREMENT`. The list of components and the features in `any(...)` stay free.
  Any other item needs a new digest, also a further measurement.
- It requires in each of the four harnesses the statements in `HARNESSES`: the clock of the
  thread, the timed loop, the alternating order, four pairs that are not counted, thirty that
  are, the port against Rust, the control against Rust, the ratio Rust to Makoto, and its median
  in the printed line. A new digest does not excuse a missing one.
- It compares every file that hands two sides to one of the four harnesses. `CASES` has their
  digests, or the name of the check that has the file in full. A file that is not listed stops
  the check. So do two equal sides, another name for the harness, and a file that takes the
  time of the thread or prints a `KERNEL` line by itself.
- It compares the two programs that time whole stores (`PROGRAMS`).

I read the two sides of all 264 pairs in the 138 files of `kasumi-query`: the first is always the
port and the second Rust. I did not read the helper functions behind them again. The digests of the older
packages record the state of 2026-12-24.

`check_cargo` now also refuses a `[lints]` table in the crate or the workspace, which could hide a
warning or set a `cfg`, a dependency of a crate on itself that turns a port on for its tests, and a
`[[test]]` table, which can run a test file without its tests or not at all. The scripts of
milestones 57, 61 and 63 refused such a table before. In `kasumi-kv` and `kasumi-store` none did.

`check_crates` now also refuses an attribute for a whole file (`#![...]`) under `src/`. With
`#![cfg(not(test))]` at the top of `lib.rs` the crate has no unit tests, and `cargo test` reports
success. `page_decode.py` accepted that for `kasumi-store`. The other checks refused it only where
the attribute happened to stand in the digest of the first item.

`check_pins` reads the script of every check that uses this module. It refuses a script that
computes a digest, replaces a function of the shared part, reads a file for a constant, or
compares with a value that a call returned.

### Digests that a later change must update

Run `python3 -B verification/lean/scripts/NAME.py --check` for the package, or any of the seven
for the shared part. It prints `... changed, its digest is now X`. Copy X after the review. The
check has no option that writes it.

| Digest | Changes with | Review before you copy it |
| --- | --- | --- |
| `MEASUREMENT` in `makoto_package.py` | Anything in `kasumi-query/src/paired_bench.rs` outside `mod query`, its imports, `compare` and `compare_inputs` | Read the whole diff of the harness. Time Rust against Rust with it: the ratio must be near 1. Published numbers taken with the old harness are no longer comparable. Say so beside them |
| `SELECTION` | The rest of that file, but not a new component or feature | As above, and that both sides reach their own code |
| `HARNESSES` | One of its statements. This is a change of the method | Only with the owner's rule for benchmarks, which it states |
| `HARNESS` or `SELECTOR` in `FILES` of `directory_page.py`, `page_decode.py` and `frozen_block.py` | The harness of `kasumi-kv`, `kasumi-store` or `kasumi-frozen-run` | As for `MEASUREMENT` |
| `CASES` | A benchmark file of one of the four crates, or a new one. The message has the digest and the path | For each pair: the first side runs the port and the second the Rust that a build without the feature runs. Both get the same input and do the same work, with the preparation on the same side of the clock. The printed name says what runs |
| `PROGRAMS` | `live-bench.rs` or `cold-lookup.rs` | That both builds run the same steps, and what the times include |
| `GROUPED` in `joint_table.py` | `execute_in` up to the end of the grouped queries | That the filter reaches the table exactly if no text search, no stored posting and no other owner of the IDs restricts the rows, and that errors keep their order |
| `RECEIVERS` in `joint_table.py` | A function on the way of a filter, a key, a document or a count | That both forms of the table still see the same input. The differential tests cannot tell, because both sides read it |
| `SCOPES` | A name that reviewed code uses is bound otherwise, or a new receiver uses more names | That the name still means the same. After a change that only adds receivers the digest changes without a change of the source |
| `FIXTURES` | The fixture of the unit tests | That it still updates an index instead of building a new one, and hands over deletions |
| `SEQUENCES_DIGEST` | `benchmarks/makoto-port/joint-sequences.sh` | That it still fails if a flag read or a reservation differs |

Whoever changes a file and its digest together still passes. That is by design: the digest
makes the change visible in the diff of the check, and the review of that diff is the
protection. The statements in `HARNESSES`, the equal sides and the limits that a script names
with `at` are the exceptions.

The control "another measurement in the harness" of `hardening_3_mutants.py` was accepted until
now. The harness is compared in full, so it is refused, and that list expects it.

### Results

| List | Edits | Refused before | Refused after |
| --- | ---: | ---: | ---: |
| `joint-independent-hostile.py` | 13 | 6 | 13 |
| `joint-independent-2-edits.py`, 2 of them harmless | 66 | 16 | 62 |
| The implementer's list for milestone 61 (not kept in the tree) | 65 | 52 | 53 |
| `topk-independent-mutate.py`, 1 does not apply | 130 | 107 | 109 |
| `predicate-independent-source-edits.py`, 2 do not apply | 110 | 91 | 91 |
| `blocks-independent-edits.py`, 2 harmless, 5 do not apply | 155 | 126 | 126 |
| `directory-independent-mutate.py`, both lists, 3 do not apply | 108 | 97 | 98 |
| `page_decode_mutants_independent.py` | 130 | 130 | 130 |
| `learned_field_mutants.py` and `learned_field_mutants2.py` | 73 and 30 | 73 and 30 | 73 and 30 |

`joint_table.py` still accepts four edits of the second list. The group budget one too high is refused
by `group_topk.py` (run). A further dev-dependency and another proof of a helper theorem are
harmless. A README that claims another statement passes, because no check reads documents. The 12
edits of the implementer's list are harmless: comments, a line of a README, unused functions, a
method that an inherent one hides, and another proof.

"Before" is the state of 2026-12-24, with the scripts of rounds 1 to 3 and of milestone 63. The nine
edits that the independent check of milestone 56 listed as open were refused by then already.

What the other lists still get past the source checks:

| List | Edits that pass | What stops them |
| --- | --- | --- |
| Milestone 56 | A C file or C code in a vendored crate | `scripts/check_dependency_patches.py`, run |
| | `QueryMemory::release` without effect, `vec_bytes`, `max_posting_len`, `PostingCounts.whole`, an accumulator that adds two | `group_primary.py` (the first two), `group_bounds.py`, `group_request.py`, `aggregate_api.py`, run |
| | Another version of `cc` in `Cargo.lock`, also in the list of 63. The list of 57 has the same edit for `bigdecimal`, under the name "cc version" | `admission_mir.py`, which calls Cargo with `--locked`. Run for all three |
| | A file `sitecustomize.py` beside the scripts | The inventory of `check.py`, run |
| | One group as the default limit | The tests of `kasumi-query`, run: 38 fail |
| | 10 more | No effect: comments, `allow` attributes, unused files and functions, another proof, an instance that no reviewed module imports |
| Milestone 57 | The size check off by one, four changes of the reservation, the text of numbers in the vendored `serde_json` | The tests of `kasumi-query`, run. `a_stopped_query_does_nothing_more` fails for each change of the reservation, 11 tests for the size check, `words_order_like_numbers` for the numbers |
| | A directory with the name of a test file | Cargo: "found duplicate test name", run |
| | 9 more | No effect, as above, and a README that claims more |
| Milestone 63 | A weaker `Partition` in the model and its generator | `lake build`, which stops in `FrozenBlockSearch.lean`, run |
| | `sorry` in a shared proof file | The axiom audit, which names the lemma, run. `lake build` alone accepts it |
| | `ast.py` and `hashlib.py` beside the scripts | The inventory of `check.py`, run |
| | Default features off in the node, and another 18 | No effect by reading, another edition for the crate, which does not compile (run), or a review of the check itself (a digest recorded in both places, a step left out of the script) |
| Milestone 55 | See the table for `makoto_package.py` above. The digest that the check takes from the file is refused now | |

"Run" means that I applied the edit to a copy and ran that check or test. The unchanged copy passed it.
`check.py` does not run the crate tests.

### What stays open

- `summarize.py` and the other programs in `benchmarks/makoto-port` turn the printed lines into the
  published tables. No check reads them, except `joint-sequences.sh`. A wrong table can still
  come from right lines.
- The harness measures what it is given. That the Rust side does no work that a build without the
  feature never does is a matter of reading.
- The engine lends the documents and the stored postings. Its sources are not compared here.
- A wrong sentence in a README passes.

## How a new package uses it

1. Give its script `text`, `read` and `listed` like `page_decode.py`. Read every file
   through them, because the self-test patches these names.
2. Fill a `Package`: the digests of the Makoto sources, the SHA-256 of the generated
   files, the manifests that forward the feature, the phrases that name the binding
   (`calls`), the files compared in full (`whole`), and the proof modules. A package of
   `kasumi-query` also gives its `module` in regenerate.py and its `component` in
   paired_bench.rs, and in `regeneration` the digests that `check_query_script` describes.
3. Run `callers(PACKAGED, text, listed())`. Put each function that it finds into
   `receivers`, or into `statements` if the function is long. Add the accessors and
   caches through which a result passes and the functions that limit the values on the way.
   Read each before you record its digest.
4. Call `check_package`, `check_surroundings`, `check_callers` and `check_statements`
   from the CHECKS of the script, and `self_test` with `EDITS | common_edits(...)`.
5. Add the build script to `BUILD_SCRIPTS` if the crate has none yet, and the script to
   `SOURCE_CHECKS`. A new name there needs no new digest. A change of the program of
   `check.py`, of the profiles or of the toolchain does.
6. Add each file that calls `compare` to `CASES`: the name of the script if its `whole` has the
   file, or the digest that the check prints. Digests stay literals in the scripts.
7. Write an outside list of edits, preferably by somebody else, and run it.

## Older checks

Forty-two of the other 118 scripts compare Makoto or generated text. They are
`packed_membership`, `aggregate_api`, `compound_unique`, `query_api`, `text_rank`, seven
`classifier_*` and 30 `group_*` scripts. This list comes from reading the scripts by
pattern. No edits were tried against them.

- Closed for them by the shared part: symbols defined in Rust, stray files in `makoto`
  directories, wrapped regeneration, Cargo, toolchain and audit settings, `check.py`.
- Open in all of them: Lean shadows and weaker statements in their proof modules, because
  only the audit's theorem names are required. Edits of the generated C, except where a
  script compares it. Changed callers beyond the fragments that they match. Differential
  tests that no longer compare.
- Open in those that match a fragment by its tokens without its attributes: the text kept
  under a disabled `cfg` beside changed text, and local macros with other names than those
  that `learned_field.py` guards in `kasumi-query`.
- Forty of the 42 do not read the `.spec.mkt` file, so a weaker contract passes them.

The other 76 scripts compare Rust with Lean and involve no generated code. They are open
to Lean shadows, disabled `cfg` pairs, shadowed macros and changes outside the pinned
bodies. Moving a script to `check_statements`, `scope` and `check_callers` closes these.
