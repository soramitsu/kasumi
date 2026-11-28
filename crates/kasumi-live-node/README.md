# Kasumi live database for Node.js

The addon supports Linux and macOS and opens the native Kasumi live database on a local filesystem. One `LiveDatabase` handle holds its exclusive writer lock; [`ReadOnlyLiveDatabase`](#reading-without-writing) handles read a stopped database or a copy of a running one. Each successful commit durably appends one ordered batch. Calls run synchronously, so an indexer can own the database from a dedicated Node.js worker.

## Build and load

From the Kasumi workspace root, build the native library for the same operating system and architecture as Node.js. The binding uses Node-API level 6.

```sh
cargo build --locked --release -p kasumi-live-node
# macOS
cp target/release/libkasumi_live_node.dylib target/release/kasumi_live_node.node
# Linux
# cp target/release/libkasumi_live_node.so target/release/kasumi_live_node.node
node --test crates/kasumi-live-node/tests/live.mjs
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

Pages from `rangePacked`, rows from `range` and values above 4 KiB from `get`
are external Buffers. Node frees their memory only once the event loop runs
after they become unreachable, so a long synchronous loop of scans holds every
page it read: about the logical size of the rows scanned. A long scan should
yield, for example `await new Promise((next) => setImmediate(next))` every 16
pages, so that Node can release pages that are no longer referenced; a full
scan of a 92 MiB database then stayed near 100 MiB instead of growing by the
size of each pass. Node decides when it collects, so this is not a hard
bound. This applies to `LiveDatabase` and `ReadOnlyLiveDatabase` alike.

A batch accepts up to 65,536 operations and 64 MiB of encoded data. Each key can occupy up to 4 KiB, each value up to 32 MiB. An error after a physical write may leave the complete batch recoverable. Close and reopen the database, then inspect the recovered sequence and data before retrying. Closing releases the lock and can be repeated.

For independent blocks already available together, `commitGroup([ops1, ops2, ...])` returns a `bigint[]` of consecutive sequences after a shared WAL flush. Each block retains its own atomic frame. A crash before acknowledgement may leave any complete prefix recoverable. Reopen and inspect `sequence()` before resuming intake. An empty group returns `[]`; empty blocks within a group advance the sequence.

A group accepts up to 64 blocks. Multi-block groups share a 512 KiB budget counting 128 bytes per frame, 256 bytes per operation, and all key and value bytes. A single-block group accepts the ordinary batch limits. Checkpoints can require additional synchronization when a group reaches the checkpoint threshold.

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
  before it: the state `LiveDatabase.open` would recover. The partial frame
  stays in the file. Without the option such a WAL throws `incomplete WAL in
  read-only database`. Bytes that cannot begin the next frame throw either
  way. With the option the cut frame must also be able to become a valid
  frame: header fields within bounds as far as they go, checksum bytes that
  agree with what they cover, an uncompressed payload whose operations are
  valid as far as they go, and a payload that decodes once it is complete.
  Writer recovery does not check those; it discards the cut frame either
  way.
- `cacheBytes` (a non-negative integer, default 0) keeps up to that many
  bytes of whole pieces (about 4 MiB of rows each) with their authenticated
  index and every block decoded from them, including rows above the 32 KiB
  block size, for later reads. The budget is shared among the levels by file
  size; each level also holds the one piece it is reading, and sets it aside
  before opening another. Pieces leave least recently used first, and a
  piece larger than its level's share is not kept. Without it the handle
  keeps the writer's small cache, so most random point reads of a large
  database read, authenticate and decompress a 32 KiB block again. A
  read-only view never changes, so nothing in the cache is invalidated, and
  no result depends on its size.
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
