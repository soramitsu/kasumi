# Reproducers of milestone 61

Compilers v3 (SHA-256 `f3491b6f…` and `688007d1…`) and v6 (`2da471c2…` and `7ba32075…`), with
the same results. Release C, Apple clang 21.0.0 with `-O3` for ARM64.

| File | Checks | Shows |
| --- | --- | --- |
| [nested](nested/src/nested.mkt) | No, by design | A row of zeros written to an array has a zero at place 3. After the same write to an element of a slice of arrays, the contract about that element stays open. In larger trials only the equality of the whole element with a value was provable, so a table of rows cannot state what a change did to its words. |
| [folds](folds/src/folds.mkt) | Yes | One column of a table is added to a list of sums. With the table as a slice of rows (`rows`), clang adds in pairs. With one slice of words, it adds one count at a time: `flat` keeps a `udiv` for a position past the end, `checked` tests the position first and has no `udiv`, `joined` has all limits in one condition. None of the four has inline Rust, since that supports neither slices nor arrays of words. |
| [flags.c](flags/flags.c) | C by hand | Limits joined by "or" are emitted in `uint8_t` variables. With them clang loses the bounds of the loop and adds one count at a time. The same limits in one C condition give additions in pairs. |
| [width](width/src/width.mkt) | Yes | The compiler emits the loop that halves a word as a count of leading zeros. With a `ghost let` in the loop (`ghosted`), the release C keeps the loop. |

| Function | `add.2d` | `udiv` | `clz` |
| --- | ---: | ---: | ---: |
| `folds::rows` | 32 | 0 | 0 |
| `folds::flat` | 0 | 1 | 0 |
| `folds::checked` | 0 | 0 | 0 |
| `folds::joined` | 0 | 0 | 0 |
| `branches` in `flags.c` | 32 | 0 | |
| `flags` in `flags.c` | 0 | 0 | |
| `width::plain` | | | 1 |
| `width::ghosted` | | | 0 |

The [joint count table](../../../crates/kasumi-query/makoto/joint/README.md) therefore reads
its table as a slice of rows where it adds a class, and as one slice of words where it
changes it. A fold over rows is inline Rust with 19 scalar parameters. In C, it would
store and load nine sums for each row.

Makoto has no operation that counts trailing zeros. The port takes the highest member of a
mask, where Rust takes the lowest.

Work on a copy, because the tools write `target` and `Kamotsu.lock` into the package:

```sh
kamotsu --package COPY/folds check
makotoc emit-c --library-json --release --inline-rust COPY/folds > folds.json
python3 -c 'import json; e = json.load(open("folds.json")); print(e["source"]); assert not e["rust_inline"]' > folds.c
clang -O3 -std=c11 -S folds.c
```
