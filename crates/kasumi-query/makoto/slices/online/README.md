# Online numeric range selection in native Makoto

The [selector](src/online.mkt) learns a layout from the snapshot and the predicates it actually receives. The [benchmark](../../../../../benchmarks/learned-scan/slices/race/fused/README.md) starts it empty on every 16- or 32-query pass. Separate diagnostics measure the first lookup, reuse with a smaller workspace and the cost of consuming complete result bitmaps. [Reproduction](../../../../../benchmarks/learned-scan/slices/race/reproduce.md) includes native builds, checks and timing.

For input already stored as a single contiguous field, [keycolumn](../column/README.md) provides a separate point API. The [column comparison](../../../../../benchmarks/learned-scan/slices/race/packed/README.md) measures collecting the first answer while writing packed links, including the cost of converting from rows.

## Use

Declare `online` as a Kamotsu path dependency. It has the [same call shape](src/online.spec.mkt) as the [bit-sliced library](../README.md). Zero the state on upgrade. Older directories lack the second level of bounds and can use a different layout for the same snapshot shape.

~~~makoto
let rows = [[8u32, 4, 0, 0], [2, 5, 0, 0], [7, 8, 0, 0]];
let mut state = [[0u32; 40]; 4];
let mut pool = [[0u64; 1563]; 16];
let mut mask = [0u64; 1];
let mut work = [0u64; 4];
let q = [7u32, 8, 4, 8, 0, 0, 0, 0];
let ok = online::select(&rows, &rows[0..0], 2, q, &mut state, &mut pool, &mut mask, &mut work);
// On success mask[0] == 5. IDs 0 and 2 qualify.
~~~

* Use an immutable snapshot with 1–100,000 dense, live IDs. Each bank holds up to 50,000 rows. Concatenate the banks in ID order. Each of the first `n` fields (1–4) must have a complete unsigned 32-bit value. Supply paired inclusive bounds. Use the full unsigned range for an unrestricted field. An inverted range gives an empty result.
* Keep state and pool together under exclusive access. Start with all-zero state. Reset it on any change to values, order, visibility, field definitions or backing storage. The shape check detects changes in total row count, `n` or pool capacity. It cannot detect replacement data of the same shape. On false, discard output, reset state and use an exact fallback.
* Supply 0–128 pool slots and exactly `ceil(row_count / 64)` output words. Bit `id % 64` in word `id / 64` is membership. Padding is zeroed. Counters in order are rows visited for predicates, extra visits for sampling and building, occupied slots, and evicted slots. Each field pass counts separately. The 96 sample pairs cost 192 visits even if some IDs repeat.
* Each slot reserves 12,504 bytes. The directory takes 640 bytes. Forty slots reserve 500,800 bytes including the directory. A seven-bit packed field occupies eight slots. Four fit in 32. A single 15-bit field occupies 16 slots. The result and temporary buffers are separate. Point construction uses an 8 KiB table of bucket heads. Packed selection uses a 12,504-byte temporary result.

## What the index learns

**A single lookup without workspace.** For one equality query on one field, an empty pool (`&mut pool[0..0]`) selects a scan with no sampling or construction. Each full block of 256 rows within a bank reduces all key comparisons to one flag. A negative flag skips the block. A positive flag triggers a second visit to those 256 rows to set every matching bit. The last partial block of each bank uses only the scalar pass. The first work counter includes both visits, so a dense result can cost up to twice the row count. This option saves work on an isolated, sparse lookup and retains no directory for the next key. Use fresh state when changing pool capacity.

The first nonempty restriction triggers sampling when at least two slots are available. Ninety-six evenly spaced rows are paired with rows 64–159 IDs away, wrapping at the end. A specialized one-field call uses the same 192 visits. For each field the median minimum and maximum of three interleaved samples estimate a typical span. Samples only guide the layout and scale. No sampled bound can exclude a row.

**Nearby values.** If every field has at least 72 of 96 pairs differing by at most one twelfth of its sampled span, build exact min/max boxes for 256 consecutive IDs at a time. For one or two fields, combine every sixteen boxes into a second level in the same slot. A disjoint group skips up to 4,096 IDs. The last group can be partial. Forming these bounds reads only the leaf boxes. For the remaining groups, reject disjoint boxes, fill complete words for contained boxes, and inspect the original values of partially covered boxes. The layout occupies one or two slots. A poor locality estimate increases the number of partial boxes. This choice persists for the snapshot.

**Repeated equality.** On one clustered field, the second slot can hold up to twelve recent point results. For a complete 64-row word in one bank, the filter builds two independent 32-bit masks and joins them in ID order. Split words and tails use the general predicate loop. Only cache results whose possible blocks span at most 128 bitmap words. Keep the entire span, including gaps, and record the exact key, start and length. On a hit, clear the output and copy that span. Rejection of every outside block proves the omitted bits are zero. Insert in FIFO order. Replacing an entry reuses its slice within the same slot, so the slot eviction counter stays zero. This optimization depends on immutable values and snapshot visibility.

**Scattered values.** Build one field when a query first restricts it, up to all four on a single call. Reserve a group of eight slots per field, taking free slots first and then the longest-idle unrestricted field. If all resident fields are needed, the remaining predicates are checked on raw candidates. Unrestricted and empty requests skip learning. With no applicable index the same verification step can check the full snapshot.

**Points and ranges on one scattered field.** For a sampled span from 128 through 32,766 and at least 16 slots, center a 15-bit window on the sampled interval, keeping the base nonnegative. One build stores every offset from this base, clamped to the inclusive range 0 through 32,767. Each word holds four offsets with a spare comparison bit per offset. Sixteen interleaved planes produce 64 membership bits at a time. Interior keys are exact. If a query touches a saturated endpoint, recheck the matching endpoint candidates against their original values. The same 16 slots serve both equality and ranges. This saves a rebuild on mixed workloads at the cost of reading all sixteen planes on a point query.

**Wide scattered equality with 8–17 slots.** If the first restriction on one scattered field is a point and the sampled span is at least 32,767, the scan can save 16-bit fingerprints. It needs one slot per 6,252 rows, rounded up. If they fit, the first scan checks the exact key in blocks of up to 256 rows and stores four low halves of keys per word. Later point queries scan these words for the requested low half. Only positive blocks require full comparisons against the original rows. Collisions and padding may cause extra visits. All matching IDs survive, including duplicates. Block boundaries follow global IDs so the bank split can move between queries. The build counter charges the initial scan and sample once. The predicate counter charges every row revisited in a positive block.

**Wide scattered equality with at least 18 slots.** Under the same conditions the selector builds links. After writing each page it visits just the new portion of the requested bucket's chain to collect matches into the first result. The first call needs no separate probe after the build. Later point queries advance the two banks' chains together and verify the original values of the candidates. With a nineteenth slot, the selector also saves the exact first answer, even for a miss. Repeating that key then needs only a bitmap copy. Empty and unrestricted requests preserve either layout and any cached answer.

The selector counts distinct low 12-bit values in its existing 192 sample visits. At least 176 distinct values trigger direct routing by those bits. Otherwise the selector uses the high 12 bits of the key multiplied by 2,654,435,761 modulo 2³². The choice is fixed for both banks. Poor sampling can lengthen a chain, including up to the entire field for a pathological distribution. The exact comparison handles collisions in either layout.

Each bank has 4,096 bucket heads in one slot and eight slots of predecessor links. A link holds the bank-local ID plus one in 16 bits, with zero marking the end. Four links fit in a word and 6,252 in a slot. Sixteen ordered inserts write four words, preserving all duplicates even when adjacent rows share a bucket. The stored split preserves global IDs when callers later divide the same ordered rows differently.

A proper range releases all occupied link or fingerprint slots and builds seven-bit packed keys. Both actions are recorded. Subsequent point queries reuse packed keys. When neither point layout fits, the selector uses the ordinary packed or raw path from the start.

## Why the packed comparison is exact

The projection subtracts a nonnegative base with saturation at zero, shifts right until the typical span fits in seven bits and clamps to 127. A nonzero base is used only when it buys precision. The map is monotone over the full unsigned domain, including both clipped tails. For a range [a,b], the endpoint bins and all bins between them are possible. The left bin is certain at the lower end if a is zero or its predecessor maps to a different bin. The analogous test uses the successor of b unless b is already maximal.

A word packs eight keys, one per byte. A key x lies in the half-open bin range [lo,end) exactly when both x+128−lo and 127+end−x have their high bits set. Both expressions stay in [0,255], so there is no carry or borrow across byte boundaries. Eight interleaved words put the comparison bits directly into ID order with shifts and ORs.

Intersect all possible masks. If every restricted axis was represented exactly, return immediately. When all fields have a nonempty certain interior, compute its intersection for one or two active fields. For three or four, first count possible IDs. More than four per bitmap word on average triggers the second pass. This threshold trades another pass over packed words for fewer scattered source reads. Verify every remaining possible ID against all original predicates, including missing fields and partially covered endpoint bins.

## Validation and limits

The [oracle suite](checks/src/main.mkt) compares output words to raw predicates, tests stale pools, seams, clipped tails and transitions, and exercises every capacity from 0 through 128. The [specification](src/online.spec.mkt) constrains successful calls and shape. Makoto's proof replay covers generated obligations. Exact membership is checked empirically against raw values.

This is a standalone numeric selector. It assumes exclusive snapshot access and implements inclusive range conjunctions only. It does not change Kasumi's server planner or handle sparse visibility, deletes, arbitrary JSON or text search.
