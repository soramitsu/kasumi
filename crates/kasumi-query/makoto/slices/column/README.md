# Point lookup on a raw unsigned column

[Keycolumn](src/keycolumn.mkt) accepts two unsorted slices of 32-bit keys in ID order. Each request returns a complete bitmap, including duplicate matches. The [general selector](../online/README.md) accepts four-wide rows and handles ranges and multiple predicates. The [measurements](../../../../../benchmarks/learned-scan/slices/race/packed/README.md) include the cost of extracting a column from those rows.

Add a Kamotsu dependency named `keycolumn` pointing to this directory. Use `adaptive` when the number of future lookups is unknown and the first answer matters. Keep the same buffers across calls.

~~~makoto
let left = [17u32, 8, 17];
let right = [3u32, 17];
let mut shape = [0u32; 2];
let mut a = [0u16; 58192];
let mut b = [0u16; 58192];
let mut mask = [0u64; 1];
let mut work = [0u64; 2];
let ok = keycolumn::adaptive(&left, &right, 17, &mut shape, &mut a, &mut b, &mut mask, &mut work);
// On success mask[0] is 21. IDs 0, 2 and 4 match.
let next = keycolumn::adaptive(&left, &right, 3, &mut shape, &mut a, &mut b, &mut mask, &mut work);
// On success mask[0] is 8. The same buffers now contain chains.
~~~

| Function | Each of two tables | First request | Later requests |
|---|---|---|---|
| `lookup` | Empty `u16` slice | Scan | Scan |
| `lookup` | 50,000 × `u16` | Scan and save tags | Filter on tags |
| `capture` then `probe` | 50,000 × `u16` | Choose and save one half of each key | Read the same tags and verify matching positions |
| `adaptive` | 58,192 × `u16` | Scan and save tags | Convert tags to links once, then walk chains |
| `tiles` | 58,192 × `u16` | Scan and save tags | Convert tags to block masks once, then check candidate blocks |
| `lookup` | 58,192 × `u16` | Build chains with folded keys | Walk chains |
| `packed` | 14,548 × `u64` | Build packed chains and walk the first pair | Walk chains |
| `fused` | 14,548 × `u64` | Build packed chains and emit the first bitmap in one pass | Walk chains |

An isolated scan computes the minimum unsigned XOR with the requested key in each full block of 512. A zero minimum proves a hit. The selector revisits positive blocks to set all matching bits. The tag scan uses blocks of 256 and saves the low 16 bits of each key inside the same loop. Both handle a partial block directly. A later tag lookup checks the original key only at positions where the tag matches. It still reads every tag.

### Keeping the first index read-only

Use `capture` once for each new dataset. It always rebuilds both banks and returns the first complete bitmap. Use `probe` with the same immutable data, shape and tables for each subsequent request. Each call needs its own output bitmap and counters.

~~~makoto
let left = [65536u32, 131072, 65536];
let right = [3u32, 4];
let mut shape = [0u32; 2];
let mut a = [0u16; 50000];
let mut b = [0u16; 50000];
let mut mask = [0u64; 1];
let mut work = [0u64; 2];
let ok = keycolumn::capture(&left, &right, 65536, &mut shape, &mut a, &mut b, &mut mask, &mut work);
// On success mask[0] is 5 and work[1] is 5.
let next = keycolumn::probe(&left, &right, 3, &shape, &a, &b, &mut mask, &mut work);
// On success mask[0] is 8 and work[1] is 0.
~~~

Each bank samples up to 32 keys, counts the bit positions that vary in each half and keeps the half with more variation. A tie favors the low half. The sample is part of the first scan. A poor sample can increase collisions. Every candidate is checked against the full 32-bit value, including duplicates.

A probe tests groups of 256 tags. Within a positive group it forms a 16-bit mask for every 16 positions, then checks the original keys at the set bits. It handles a partial group directly. This [comparison](../../../../../benchmarks/learned-scan/slices/race/ready/README.md) includes the cost of scanning all tags on every subsequent query. For 32 random queries the packed method was faster overall.

### Converting tags or building chains

On the second `adaptive` request, the low 13 bits of each saved tag select a bucket. The tag becomes the previous head of that bucket. Conversion never needs a second scan of the raw keys. The rest of the table holds 8,192 heads.

To avoid bucket heads altogether, use `keycolumn::tiles` on both calls in the example above. It saves the same tags on the first request. On request two it works backward through each bank in pages of 4,096 tags. For each possible 12-bit suffix, a 16-bit mask identifies which 256-key blocks might contain it. Each page writes to the next page in the same table. This order preserves unread tags, including a partial last page. All later probes read just one mask per page and check the full keys in the indicated blocks. Duplicates are preserved. If every key has the same suffix, one query can visit every block.

The [block-mask experiment](../../../../../benchmarks/learned-scan/slices/race/block-masks/README.md) compares this method with repeated tag scans, `adaptive` and `packed`. Both `tiles` and `adaptive` keep the first lookup cheap. For the measured random keys, `adaptive` costs less over the full sequence.

Both `packed` and `fused` use the same buckets and write four predecessors per word on the first request. With two empty tables both perform an isolated scan. With full tables, `fused` compares each key as it inserts it. This eliminates the initial chain walk. The first call charges all keys to `work[1]` and leaves `work[0]` at zero. Later calls share the same reader. The [timed comparison](../../../../../benchmarks/learned-scan/slices/race/packed/README.md) favors `packed` for 32 random lookups.

If the low bits vary little, consider `lookup` with 58,192 entries. It folds the upper and lower halves of the key with XOR before choosing the bucket. Every chain uses one-based IDs local to each bank. Every candidate is checked against the original value. In the worst case all keys share one bucket.

## Caller responsibilities

* Keep the two slices immutable, including the split. Each slice holds at most 50,000 keys. Provide at least one key overall. Start with zeroed shape. Reset it whenever the data, method or backing tables change. Switching between `packed` and `fused` with the same tables is safe without a reset. Shape records bank lengths and index state, and cannot detect changed keys of the same length. Tables can contain arbitrary data before construction.
* Provide exactly `ceil(total / 64)` output words. A successful call overwrites each word, including zero padding. Bit `id % 64` of word `id / 64` names a row. The first ID of the second slice equals the length of the first.
* The tag-only tables cost 200,000 bytes together. Each chain layout and `tiles` use 232,768 bytes in total. Adaptive conversion and packed construction each use a temporary 16 KiB head array per bank, one bank at a time. The block masks need no temporary array.
* `work[0]` counts raw predicate visits outside construction. Scans and block masks charge both visits to a positive full block. A tag build charges the extra visit to each positive full block. Later tag filters and chains charge exact candidate checks. `work[1]` counts the keys used to build the tables and, for `adaptive` and `tiles`, the tags converted on the next request. These counters exclude tag comparisons, clearing and output processing. Timings include them.
* On false, discard the result and reset shape before retrying. The [checks](checks/src/main.mkt) compare answers and counters with a raw oracle and cover collisions, changed splits, stale state, conversion and broken predecessors.
