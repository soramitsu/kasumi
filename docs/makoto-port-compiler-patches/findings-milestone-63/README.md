# Reproducers of milestone 63

Compiler v3 (SHA-256 `f3491b6f…` and `688007d1…`), release C, Apple clang 21.0.0 with
`-O3` for ARM64. The [compiler notes](../../makoto-port-compiler-notes.md#findings-of-milestone-63)
discuss them.

| Package | Checks | Shows |
| --- | --- | --- |
| [within](within/src/within.mkt) | Yes | A byte loop that copies from an earlier part of the slice that it writes becomes `memcpy` or `memmove`, as a copy between two slices does. The call is made for every length, and the fallback with two `udiv` stays. |
| [stores](stores/src/stores.mkt) | No, by design | One function with sixteen stores and a contract over all of them reaches a proof limit. Ten stores pass and twelve do not. |
| [reread](reread/src/reread.mkt) | Yes | Four bytes are tested as a number and then copied. If both read the same 64-bit place, clang makes four loads and four stores. If the copy takes a 32-bit sum, it makes one load for each and one store. |

Work on a copy, because the tools write `target` and `Kamotsu.lock` into the package:

```sh
kamotsu --package COPY/within check
makotoc emit-c --library-json --release COPY/within > within.json
python3 -c 'import json; print(json.load(open("within.json"))["source"])' > within.c
clang -O3 -std=c11 -S within.c
```
