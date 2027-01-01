# Kasumi live database for Node.js

The addon supports Linux and macOS and opens the native Kasumi live database on a local filesystem. One `LiveDatabase` handle holds its exclusive writer lock; [`ReadOnlyLiveDatabase`](#reading-without-writing) handles read a stopped database or a copy of a running one. Each successful commit durably appends one ordered batch, unless the writer was opened with [interval durability](#interval-durability). Calls run synchronously, so an indexer can own the database from a dedicated Node.js worker.

## Build and load

From the Kasumi workspace root, build the native library for the same operating system and architecture as Node.js. The binding uses Node-API level 8 (Node.js 12.22, 14.17, 15.12, 16 and later).

```sh
cargo build --locked --release -p kasumi-live-node
# macOS
cp target/release/libkasumi_live_node.dylib target/release/kasumi_live_node.node
# Linux
# cp target/release/libkasumi_live_node.so target/release/kasumi_live_node.node
node --test crates/kasumi-live-node/tests/live.mjs crates/kasumi-live-node/tests/replay.mjs
```

Load the unpacked file by its absolute path with CommonJS `require`, or use `createRequire(import.meta.url)` in an ES module. The test also accepts an absolute addon path through `KASUMI_LIVE_ADDON`.

```js
const { LiveDatabase } = require('/absolute/path/to/kasumi_live_node.node');
const db = LiveDatabase.create('/absolute/path/to/new-database');
try {
  const key = Buffer.from([0x00, 0xff]);
  const sequence = db.commit([{ key, value: Buffer.alloc(0) }]);
  const value = db.get(key);
  const rows = db.range({ start: key, limit: 100, reverse: true });
  db.commit([{ key }]);
  db.checkpoint();
} finally {
  db.close();
}
```

On macOS, a release build can produce an addon the loader refuses with
`mis-aligned LINKEDIT string pool`: Xcode's `strip`, which a release build
runs by default, can leave the symbol string table unaligned. Build with
`--config 'profile.release.strip="none"'` added to the command above if
`require` fails that way. Linux builds are unaffected.

New directories use a 4 MiB write buffer budget by default. Pass a byte count as
`LiveDatabase.create(path, bytes)` (512 KiB through 16 MiB) to trade memory,
WAL size and recovery time for less frequent inline merge work. The budget
survives reopen and does not change when a commit becomes durable.

Pass `"zstd"` as a third argument, `LiveDatabase.create(path, bytes, "zstd")`,
to write Zstandard blocks instead of LZ4 (`undefined` for `bytes` keeps the
default buffer). The database is smaller on disk, by about half for text that
LZ4 cannot shorten, and takes more CPU to write and to read blocks that are
not cached. The choice is persisted, `blockCodec()` returns `"lz4"` or
`"zstd"`, and a Zstandard database needs this version of the addon or later.
See the [engine notes](../kasumi-frozen-run/README.md#smaller-files-with-zstandard-blocks)
for measurements and the format.

Use `LiveDatabase.open(path)` to reopen an existing database. Both `sequence()` and `commit(ops)` return a JavaScript `bigint`. A mutation with a Buffer value inserts or replaces that key; omitting the value deletes it. Duplicate keys follow array order. A read returns a Buffer or `null` for a missing key. All binary inputs require ordinary ArrayBuffer backing. Copy shared data into a private Buffer before calling the addon. Zero-length keys and values round-trip. An empty batch advances the sequence.

`range({ limit, start?, end?, startExclusive?, endInclusive?, reverse? })` returns an array of `{key, value}`. Buffer bounds describe ascending lexicographic key space in both directions. The default includes `start` and excludes `end`. The limit must be an integer from 0 through 4,096. A result above 64 MiB of combined key and value bytes throws. Use a smaller limit and resume a forward page with `startExclusive: true` on its last key, or a reverse page with `end` on its last key.

`getInto(key, destination)` returns the stored byte length or `null` when the key is absent. It copies a complete value into the destination when it fits, leaving the remainder untouched. A short destination stays unchanged so callers can retry with a larger Buffer. Consumers that reuse the destination must copy any decoded binary fields they retain.

For bulk iteration, `rangePacked(options)` applies the same bounds and returns one stable Buffer. Each row contains a four-byte unsigned big-endian key length, the key, a four-byte unsigned big-endian value length, and the value. An empty page has zero bytes. The 64 MiB limit includes the length fields. Returned point values and pages retain their contents across subsequent reads, commits and close.

Every Buffer a read returns, from `get`, `range` or `rangePacked`, is a copy
that V8 owns, so the garbage collector reclaims it as soon as it is
unreachable. A long synchronous loop of scans therefore holds only the pages
it still references; it need not yield to the event loop for memory to be
freed.

A batch accepts up to 65,536 operations and 64 MiB of encoded data. Each key can occupy up to 4 KiB, each value up to 32 MiB. An error after a physical write may leave the complete batch recoverable. Close and reopen the database, then inspect the recovered sequence and data before retrying. Closing releases the lock and can be repeated.

For independent blocks already available together, `commitGroup([ops1, ops2, ...])` returns a `bigint[]` of consecutive sequences. With per-commit durability one shared WAL flush covers the group before it returns; with interval durability the group is scheduled for the next synchronization like any commit. Each block retains its own atomic frame. A crash before acknowledgement may leave any complete prefix recoverable. Reopen and inspect `sequence()` before resuming intake. An empty group returns `[]`; empty blocks within a group advance the sequence.

A group accepts up to 64 blocks. Multi-block groups share a 512 KiB budget counting 128 bytes per frame, 256 bytes per operation, and all key and value bytes. A single-block group accepts the ordinary batch limits. Checkpoints can require additional synchronization when a group reaches the checkpoint threshold.

`get`, `getInto` and `rangePacked` are installed as direct Node-API functions
on the writer and read-only database prototypes. They take and return exactly what the declared
methods do, and they check that the receiver is an instance of the class,
but they skip the per-call borrow bookkeeping of the generated glue, which
cost about as much as a cached point read.

## Replaying blocks that depend on earlier writes

For catch-up with multiple blocks ready, `db.beginReplay()` creates a
private view. Each `stage(ops)` snapshots one block and returns
`undefined`. The next block can read all preceding changes using `get`,
`getInto`, `range` or `rangePacked`. The parent database still sees its
committed state. Use this mode with per-commit durability.

```js
function replayWindow(db, blocks, buildOperations) {
  const group = db.beginReplay();
  try {
    for (const block of blocks) {
      // Read counters, indexes and earlier documents through group.
      const ops = buildOperations(block, group);
      group.stage(ops);
    }
    return group.commit(); // one durable bigint sequence per block
  } finally {
    group.abort(); // discards any unfinished work, harmless after commit
  }
}
```

Each group accepts up to 64 blocks and 512 KiB including 128 bytes per
block, 256 per operation and the full key and value lengths. The limit
also applies to a single stage. A rejected stage leaves earlier stages
intact. Use a smaller window if needed and the ordinary `db.commit(ops)`
for a single large block. A competing commit invalidates an open group.
Explicitly closing the parent releases its lock and invalidates the view.
An unfinished group keeps a reference to the writer until it is committed,
aborted or collected.

**Only publish progress or notify subscribers after `group.commit()`
succeeds.** The call writes one atomic WAL frame per block and shares one
WAL sync across the frames. Checkpoints can add synchronization. An
empty group returns `[]`. An empty stage advances the sequence once.
If interrupted during commit, a complete prefix may survive. After a
write error, reopen and check the recovered sequence before rebuilding
the remaining work. A group ends on any commit attempt, including a
failed one.

### Filling groups with uneven blocks

`group.tryStage(ops)` stages a block and returns `true` when it fits. It
returns `false` for a valid batch over either group limit, leaving the
group unchanged. Invalid batches and stale views still throw. Validation
can temporarily copy up to the ordinary batch limit. Use stable inputs
when retrying a block, since retrying reads its properties again.

The following synchronous loop assumes exclusive use of the writer.
`buildOperations` reads through its second argument. Only use this when
the caller can wait for a full group or the end of the input.

```js
function replayAvailable(db, blocks, buildOperations, acknowledge) {
  let group = db.beginReplay();
  try {
    for (const block of blocks) {
      const ops = buildOperations(block, group);
      if (group.tryStage(ops)) continue;
      const done = group.commit();
      if (done.length) acknowledge(done);
      group = db.beginReplay();
      if (!group.tryStage(ops)) {
        group.abort();
        acknowledge([db.commit(ops)]); // one large block
        group = db.beginReplay();
      }
    }
    const done = group.commit();
    if (done.length) acknowledge(done);
  } finally {
    group.abort();
  }
}
```

## Interval durability

By default each commit returns only after its WAL frame is durable against
power loss: `F_FULLFSYNC` on macOS, `pwritev2(RWF_SYNC)` or `fsync` on Linux.
A writer opened with `{ durability: "interval" }` instead returns once the
frame is written, which a process crash does not lose. A background thread
targets a WAL sync start `syncIntervalMs` after the oldest outstanding write
(default 1000 ms, range 1–600000 ms). Scheduling and an earlier sync still
in progress can delay the start.

```js
const options = { durability: 'interval', syncIntervalMs: 1000 };
const db = LiveDatabase.open(path, options);   // or create(path, bytes, codec, options)
db.commit(ops);                // returns the appended sequence
db.durableSequence();          // last sequence confirmed durable
db.sync();                     // make everything durable now; returns the sequence
db.close();                    // syncs, then releases the lock
```

On macOS, flushes and checkpoints order the new files and manifest on the
device and become durable with the next full sync. A sync failure freezes
the confirmed sequence and fences the handle. Reopen it to recover.
`close()` synchronizes first (with either durability it reports a fenced
handle) and returns that error after closing.

After a power loss the WAL can end in frames that never reached the device,
and a default open refuses it. Open with `{ recovery: "valid-prefix" }` to
keep the longest prefix of valid frames and discard the rest; this also
recovers an unacknowledged append torn inside its payload. Recovery cannot
tell such a tail from damage to frames that were durable, so it is never
implied by `durability`. Neither option is stored in the database.

`{ cacheBytes }` gives a writer's point reads the cache described for
[read-only handles](#reading-without-writing). A flush can keep entries
for unchanged levels within the budget. A full merge clears the cache.

With any cache setting, the writer can skip levels that definitely lack a
key using [in-memory Bloom filters](../kasumi-frozen-run/README.md#looking-up-new-keys-during-ingestion).
It builds them during ordinary flushes and merges. They use up to 48 MiB
of bits plus boundary keys and metadata per writer, outside `cacheBytes`.
Reopening starts without these filters for existing levels. On repeated
misses in an unfiltered block, the ordinary reader can learn a smaller
filter from its verified keys. These use up to 17 KiB per retained piece
on 64-bit systems and require no scan at open.

## Reading without writing

`ReadOnlyLiveDatabase` reads a stopped database, or a copy of a running one,
and never writes. It creates no file or lock file, and never initializes an
interrupted creation, truncates a torn WAL frame, reclaims stale files or
syncs anything. Its reads are the `LiveDatabase` reads: `get`, `getInto`,
`range` and `rangePacked` take the same arguments, apply the same limits
(4,096 rows and 64 MiB per page), bounds and reverse order, and throw the
same errors.

```js
const { ReadOnlyLiveDatabase } = require('/absolute/path/to/kasumi_live_node.node');
const db = ReadOnlyLiveDatabase.open('/absolute/path/to/database-copy', {
  allowIncompleteTail: true,   // default false
  throughSequence: 28288670n,  // default: the last complete frame
  cacheBytes: 512 * 2 ** 20,   // default 0
});
try {
  const { checkpoint, last } = db.sequenceBounds(); // bigints
  const sequence = db.sequence();                   // bigint
  const page = db.rangePacked({ limit: 4096, reverse: true });
} finally {
  db.close();
}
```

- `throughSequence` (a `bigint`) opens the database as it was after that
  commit by replaying the WAL no further. It must lie between the checkpoint
  sequence and the last complete frame, which `sequenceBounds()` reports.
  Commits at or below the checkpoint are merged into immutable levels and
  cannot be separated. A sequence outside that range throws, naming the
  range. Later frames are still read and authenticated, so a damaged log
  fails either way.
- `allowIncompleteTail` accepts a WAL that ends inside a frame, as a copy
  made while the writer was appending can, and reads the complete frames
  before it. The partial frame stays in the file. Without the option such a
  WAL throws `incomplete WAL in read-only database`. The reader checks
  available header fields and checksum bytes, and checks the operations in
  an uncompressed prefix. It skips the bytes of an incomplete compressed
  payload. It validates a complete payload even when the trailer is short.
  A strict writer can truncate a recognizable short frame with a damaged
  partial trailer. A complete corrupt frame requires explicit
  `recovery: "valid-prefix"` to discard.
- `cacheBytes` (a non-negative safe integer that fits the platform's address
  size, default 0) budgets the piece tables, block directories, slot tables
  and compressed blocks used by `get` and `getInto`. A block hit avoids file
  I/O and authentication for that block. It decompresses the chunk containing
  the key (typically about 2 KiB). A filtered bulk level also hashes the
  lookup key, and an empty value can require a second lookup in a tombstone
  run. A second-chance clock evicts blocks, then directories and their blocks.
  The optional cache's working buffers come in addition to its budget; the
  allocation test bounds the cache's peak at the budget plus 384 KiB. The ordinary level reader handles scans, blocks above 64 KiB,
  and lookups whose metadata does not fit. Its own buffers, including space
  for an oversized row, and the JavaScript result are separate. Budgets
  below 64 KiB disable the optional cache. If the piece tables would exceed
  half the budget, the handle releases the cache and uses the ordinary reader.
- `sequence()` is the sequence the handle holds: `throughSequence`, or the
  last complete frame.

Opening takes a shared advisory `flock` on the database directory's
read-only descriptor. A `LiveDatabase` holds that lock exclusively for its
whole life, so `ReadOnlyLiveDatabase.open` throws `live database is open for
writing` while a writer has the directory, and `LiveDatabase.open` or
`create` throws while any read-only handle has it. Read-only handles do not
exclude each other. `close()` releases the lock and can be repeated. The lock
is advisory: a process that copies the files does not take it.

The process needs no write permission anywhere. It needs search (`x`)
permission on every directory above the database, read and search (`r-x`)
permission on the database directory itself, and read permission on
`MANIFEST`, the level files it selects and its WAL. It does not need read
permission on the parent directory, so another user can read a database
whose parent is a root-owned `0755` directory. A writer creates the database
directory `0700` and its files `0600`, so another user can read it only after
an operator grants that access, for example through a group. Each file must
be a regular file with a single link. Reads may update access times as the
mount's `atime` policy decides.

### Background merges

A writer using per-commit durability can call `db.enableBackgroundMerges()`
after opening or creating a database. The setting lasts for that handle.
One worker prepares a larger run from consecutive immutable tiers. Commits
still synchronously flush the smaller tiers, publish through the same manifest
and acknowledge only durable writes. The next carry through both lower tiers
waits if preparation has yet to finish. Explicit checkpoints and close also
join the worker. Reopening discards any unpublished output. Ordinary readers
and writers can reopen these databases without enabling background merges.
