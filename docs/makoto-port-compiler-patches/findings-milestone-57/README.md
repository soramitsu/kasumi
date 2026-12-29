# Reproducer of milestone 57

Compiler v3 (SHA-256 `f3491b6f…` and `688007d1…`), release C, Apple clang 21.0.0 with
`-O3` for ARM64. The [compiler notes](../../makoto-port-compiler-notes.md#finding-of-milestone-57)
discuss it.

[record](record/src/record.mkt) reads the seven words of a record whose place is bounded
by `at < count` and `count <= words.len() / 7`. All three functions pass, with 80
obligations and 9 examples.

| Function | Instructions | `udiv` |
| --- | ---: | ---: |
| `divided`, the bound as it is | 98 | 7 |
| `tested`, with `if base + 7 > words.len() { return 0; }` | 103 | 7 |
| `narrowed`, with the same test and `7 * (at as u32) as usize` | 38 | 0 |

Work on a copy, because the tools write `target` and `Kamotsu.lock` into the package:

```sh
kamotsu --package COPY/record check
makotoc emit-c --library-json --release COPY/record > record.json
python3 -c 'import json; print(json.load(open("record.json"))["source"])' > record.c
clang -O3 -std=c11 -S record.c
```
