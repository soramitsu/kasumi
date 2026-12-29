import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  copyFileSync, cpSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync,
  writeFileSync,
} from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const addon = resolve(process.env.KASUMI_LIVE_ADDON ?? 'target/release/kasumi_live_node.node');
const { LiveDatabase, ReadOnlyLiveDatabase } = createRequire(import.meta.url)(addon);
const buf = (value) => Buffer.from(value);
const empty = Buffer.alloc(0);

function fixture(t) {
  const directory = mkdtempSync(join(tmpdir(), 'kasumi-live-node-'));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  return join(directory, 'db');
}

test('durable ordered binary batches, bounded ranges, snapshot inputs and exclusive reopen', (t) => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  t.after(() => db.close());
  assert.equal(db.sequence(), 0n);
  assert.throws(() => LiveDatabase.open(path));
  assert.equal(db.commit([
    { key: empty, value: empty },
    { key: buf([0]), value: buf([1]) },
    { key: buf([0, 255]), value: buf([2]) },
    { key: buf([255]), value: buf([3]) },
    { key: buf([0]) },
    { key: buf([0]), value: empty },
    { key: buf([254]) },
  ]), 1n);
  assert.deepEqual(db.get(empty), empty);
  assert.equal(db.get(buf([254])), null);
  const all = db.range({ limit: 4 });
  assert.deepEqual(all.map((row) => row.key), [empty, buf([0]), buf([0, 255]), buf([255])]);
  assert.deepEqual(all.map((row) => row.value), [empty, empty, buf([2]), buf([3])]);
  assert.deepEqual(db.range({ limit: 2, start: buf([0]), end: buf([255]), reverse: true }),
    [all[2], all[1]]);
  assert.deepEqual(db.range({ limit: 3, start: buf([0]), startExclusive: true, end: buf([255]), endInclusive: true }),
    [all[2], all[3]]);
  assert.deepEqual(db.range({ limit: 0 }), []);
  for (const limit of [-1, 1.5, 4097, NaN, Infinity]) assert.throws(() => db.range({ limit }));
  assert.throws(() => db.commit([{ key: buf([1]), value: buf('partial') }, { key: buf([2]), value: 'not binary' }]));
  assert.equal(db.get(buf([1])), null);
  assert.equal(db.sequence(), 1n);
  assert.throws(() => db.commit(Array(65_537)), /too many operations/);
  const original = buf('original');
  const entry = { get key() { original.fill(0xff); return buf('later'); }, value: empty };
  db.commit([{ key: buf('first'), value: original }, entry]);
  assert.deepEqual(db.get(buf('first')), buf('original'));
  db.checkpoint();
  db.close();
  db.close();
  assert.throws(() => db.get(empty), /closed/);
  const reopened = LiveDatabase.open(path);
  try {
    assert.equal(reopened.sequence(), 2n);
    assert.deepEqual(reopened.get(empty), empty);
    assert.deepEqual(reopened.get(buf('first')), buf('original'));
    assert.equal(reopened.commit([{ key: empty }]), 3n);
    assert.equal(reopened.get(empty), null);
  } finally {
    reopened.close();
  }
});

test('mutation snapshots precede proxy traps and later batch getters', (t) => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const key = Buffer.alloc(4096, 0xab);
  const original = Buffer.from(key);
  const value = buf('before');
  const first = new Proxy({key, value}, {
    has(target, name) {
      if (name === 'value') key.fill(0);
      return Reflect.has(target, name);
    },
  });
  const second = {get key() { value.fill(0); return empty; }, value: empty};
  assert.deepEqual(db.commitGroup([[first], [second]]), [1n, 2n]);
  assert.deepEqual(db.get(original), buf('before'));
  assert.equal(db.get(key), null);
  assert.deepEqual(db.get(empty), empty);
  assert.throws(() => db.commit([{key: original, value: undefined}]), /Buffer/);
  assert.throws(() => db.commit([{key: Buffer.alloc(4097)}]), /key exceeds/);
  assert.equal(db.sequence(), 2n);
  assert.equal(db.commit([{key: original}, {key: empty}]), 3n);
  assert.equal(db.get(original), null);
  assert.equal(db.get(empty), null);
});

test('acknowledged WAL survives SIGKILL without an orderly close or checkpoint', (t) => {
  const path = fixture(t);
  const worker = spawnSync(process.execPath, ['-e', `
    const { LiveDatabase } = require(process.argv[1]);
    const db = LiveDatabase.create(process.argv[2]);
    const seq = db.commit([{ key: Buffer.from([0,255]), value: Buffer.from([0,128]) }]);
    if (seq !== 1n) process.exit(91);
    process.kill(process.pid, 'SIGKILL');
  `, addon, path], { timeout: 30_000, encoding: 'utf8' });
  assert.ifError(worker.error);
  assert.equal(worker.signal, 'SIGKILL', worker.stderr);
  const recovered = LiveDatabase.open(path);
  try {
    assert.equal(recovered.sequence(), 1n);
    assert.deepEqual(recovered.get(buf([0, 255])), buf([0, 128]));
    assert.equal(recovered.commit([{ key: buf([1]), value: empty }]), 2n);
  } finally {
    recovered.close();
  }
});

test('interval durability acknowledges before the device, survives SIGKILL and syncs on demand', (t) => {
  const path = fixture(t);
  for (const options of [{ durability: 'fast' }, { durability: 'interval', syncIntervalMs: 0 },
    { durability: 'interval', syncIntervalMs: 600_001 }, { durability: 'interval', syncIntervalMs: 1.5 },
    { syncIntervalMs: 10 }, 'interval', { recovery: 'lenient' }, { cacheBytes: -1 }]) {
    assert.throws(() => LiveDatabase.create(path, undefined, undefined, options),
      /durability|syncIntervalMs|options|recovery|cacheBytes/);
  }
  const worker = spawnSync(process.execPath, ['-e', `
    const { LiveDatabase } = require(process.argv[1]);
    const db = LiveDatabase.create(process.argv[2], undefined, undefined, { durability: 'interval', syncIntervalMs: 600000 });
    for (let i = 1; i <= 50; i++) {
      if (db.commit([{ key: Buffer.from([i]), value: Buffer.alloc(i, i) }]) !== BigInt(i)) process.exit(91);
    }
    if (db.durableSequence() !== 0n) process.exit(92);
    process.kill(process.pid, 'SIGKILL');
  `, addon, path], { timeout: 30_000, encoding: 'utf8' });
  assert.ifError(worker.error);
  assert.equal(worker.signal, 'SIGKILL', worker.stderr);
  // The process died, the operating system kept every written frame.
  const db = LiveDatabase.open(path, { durability: 'interval', syncIntervalMs: 600_000 });
  try {
    assert.equal(db.sequence(), 50n);
    assert.deepEqual(db.get(buf([50])), Buffer.alloc(50, 50));
    assert.equal(db.commit([{ key: buf('more'), value: buf('x') }]), 51n);
    assert.equal(db.durableSequence() < 51n, true);
    assert.equal(db.sync(), 51n);
    assert.equal(db.durableSequence(), 51n);
    db.commit([{ key: buf('last'), value: buf('y') }]);
  } finally {
    db.close();
  }
  const reopened = LiveDatabase.open(path);
  try {
    assert.equal(reopened.sequence(), 52n);
    assert.equal(reopened.durableSequence(), 52n);
    assert.equal(reopened.sync(), 52n);
  } finally {
    reopened.close();
  }
});

test('a writer point-read cache returns what an uncached writer returns across flushes', (t) => {
  const plainPath = fixture(t), cachedPath = fixture(t);
  const plain = LiveDatabase.create(plainPath, 512 * 1024);
  const options = { cacheBytes: 1 << 20 };
  let cached = LiveDatabase.create(cachedPath, 512 * 1024, undefined, options);
  try {
    for (let round = 0; round < 3; round++) {
      if (round === 1) {
        cached.close();
        assert.throws(() => LiveDatabase.open(cachedPath, { cacheBytes: -1 }), /cacheBytes/);
        cached = LiveDatabase.open(cachedPath, options);
      }
      for (const db of [plain, cached]) {
        for (let n = 0; n < 1200; n++) {
          const key = buf(`k${String(n).padStart(5, '0')}`);
          db.commit([(n + round) % 9 === 0 ? { key } : { key, value: Buffer.alloc(100 + (n % 13) * 90, n ^ round) }]);
        }
        if (round === 1) db.checkpoint();
      }
      for (let n = 0; n < 1300; n += 7) {
        const key = buf(`k${String(n).padStart(5, '0')}`);
        assert.deepEqual(cached.get(key), plain.get(key));
      }
    }
  } finally {
    plain.close();
    cached.close();
  }
});

// Encode three real commits. The first is recoverable, the compressed second
// frame is damaged in each copy, and the third is valid but depends on it.
function recoveryFixture(t) {
  const source = fixture(t);
  const db = LiveDatabase.create(source);
  try {
    const wal = walName(source);
    const path = join(source, wal);
    db.commit([{ key: buf('kept'), value: buf('one') }]);
    const prefix = readFileSync(path);
    db.commit([{ key: buf('damaged'), value: Buffer.alloc(8192, 0xa1) }]);
    const secondEnd = statSync(path).size;
    db.commit([{ key: buf('later'), value: buf('three') }]);
    const bytes = readFileSync(path);
    return { prefix, secondEnd, bytes, copy(contents) {
      const dir = fixture(t);
      cpSync(source, dir, { recursive: true });
      writeFileSync(join(dir, wal), contents);
      return { dir, path: join(dir, wal) };
    } };
  } finally { db.close(); }
}

test('writer recovery under commit and interval durability keeps exactly the authorized prefix', (t) => {
  const { prefix, secondEnd, bytes, copy } = recoveryFixture(t);
  bytes[secondEnd - 1] ^= 1; // A wrong trailer byte on a complete frame.
  const kept = { key: buf('kept'), value: buf('one') };
  const appended = { key: buf('new'), value: buf('two') };
  for (const durability of ['commit', 'interval']) {
    for (const recovery of [undefined, 'strict', 'valid-prefix']) {
      const { dir, path } = copy(bytes);
      const options = recovery === undefined ? { durability } : { durability, recovery };
      if (recovery !== 'valid-prefix') {
        assert.throws(() => LiveDatabase.open(dir, options), /WAL payload checksum mismatch/);
        assert.deepEqual(readFileSync(path), bytes);
        continue;
      }
      const writer = LiveDatabase.open(dir, options);
      try {
        assert.deepEqual(readFileSync(path), prefix);
        assert.equal(writer.sequence(), 1n);
        assert.deepEqual(scanAll(writer), [kept]);
        assert.equal(writer.commit([appended]), 2n);
      } finally { writer.close(); }
      const reopened = LiveDatabase.open(dir);
      try {
        assert.equal(reopened.sequence(), 2n);
        assert.deepEqual(scanAll(reopened), [kept, appended]);
      } finally { reopened.close(); }
    }
  }
});

test('short WAL trailers and incomplete compressed payloads follow their reader and writer policies', (t) => {
  const { prefix, secondEnd, bytes, copy } = recoveryFixture(t);
  const short = bytes.subarray(0, secondEnd - 1);
  const wrongTrailer = Buffer.from(short);
  wrongTrailer[wrongTrailer.length - 1] ^= 1;
  // The stored length at frame offset 20 carries the compression flag. Cut
  // one byte before the end of that payload, then damage the available bytes.
  const lengthField = bytes.readUInt32LE(prefix.length + 20);
  assert.ok(lengthField >= 0x80000000);
  const payload = prefix.length + 40;
  const stored = lengthField - 0x80000000;
  assert.equal(payload + stored + 16, secondEnd);
  const compressed = Buffer.from(bytes.subarray(0, payload + stored - 1));
  compressed.fill(0, payload);
  for (const contents of [short, wrongTrailer, compressed]) {
    const { dir, path } = copy(contents);
    unchanged(dir, () => {
      assert.throws(() => ReadOnlyLiveDatabase.open(dir), /incomplete WAL/);
      const tolerant = () => ReadOnlyLiveDatabase.open(dir, { allowIncompleteTail: true });
      if (contents === wrongTrailer) {
        assert.throws(tolerant, /WAL tail checksum mismatch/);
      } else {
        const reader = tolerant();
        try {
          assert.equal(reader.sequence(), 1n);
          assert.deepEqual(scanAll(reader), [{ key: buf('kept'), value: buf('one') }]);
        } finally { reader.close(); }
      }
    });
    const writer = LiveDatabase.open(dir, { recovery: 'strict' });
    try {
      assert.equal(writer.sequence(), 1n);
      assert.deepEqual(readFileSync(path), prefix);
    } finally { writer.close(); }
  }
});

test('close reports a fenced writer and releases its lock in both durability modes', (t) => {
  for (const durability of ['commit', 'interval']) {
    const dir = fixture(t);
    const writer = LiveDatabase.create(dir, undefined, undefined, { durability });
    const kept = { key: buf('kept'), value: buf('one') };
    writer.commit([kept]);
    assert.equal(writer.sync(), 1n);
    // Occupy the next manifest's temporary name to fail checkpoint publication.
    const next = walName(dir).replace(/-wal-0-0$/, '-head-next');
    assert.ok(next.endsWith('-head-next'));
    const obstruction = join(dir, next);
    mkdirSync(obstruction);
    try {
      assert.throws(() => writer.checkpoint(), /Kasumi checkpoint: .*exist/i);
      assert.throws(() => writer.close(), /Kasumi close: .*requires reopen/);
      assert.throws(() => writer.get(kept.key), /closed/);
      writer.close();
    } finally { rmSync(obstruction, { recursive: true }); }
    const reopened = LiveDatabase.open(dir);
    try {
      assert.equal(reopened.sequence(), 1n);
      assert.deepEqual(reopened.get(kept.key), kept.value);
    } finally { reopened.close(); }
  }
});

test('direct read methods refuse foreign receivers and tolerate reentrant option getters', (t) => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  // A second copy of the addon wraps its own instances.
  const copy = join(tmpdir(), `kasumi-copy-${process.pid}-${Date.now()}.node`);
  copyFileSync(addon, copy);
  t.after(() => rmSync(copy, { force: true }));
  const other = createRequire(import.meta.url)(copy);
  const otherPath = fixture(t);
  const foreign = other.LiveDatabase.create(otherPath);
  try {
    db.commit([{ key: buf('a'), value: buf('1') }, { key: buf('b'), value: buf('2') }]);
    for (const method of ['get', 'getInto', 'rangePacked']) {
      const first = method === 'rangePacked' ? { limit: 1 } : buf('a');
      assert.throws(() => LiveDatabase.prototype[method].call({}, first, Buffer.alloc(4)), /incompatible receiver/);
      assert.throws(() => ReadOnlyLiveDatabase.prototype[method].call(db, first, Buffer.alloc(4)),
        /incompatible receiver/);
      assert.throws(() => LiveDatabase.prototype[method].call(foreign, first, Buffer.alloc(4)),
        /another copy of the addon/);
    }
    // A getter that calls back into the same handle runs before it is borrowed.
    let calls = 0;
    const options = { get limit() { calls++; assert.equal(db.sequence(), 1n); assert.deepEqual(db.get(buf('a')), buf('1')); return 10; } };
    const page = db.rangePacked(options);
    assert.equal(calls, 1);
    assert.equal(page.length, 2 * (8 + 2));
  } finally {
    foreign.close();
    db.close();
  }
});

test('close during object page construction leaves the handle open', (t) => {
  const path = fixture(t);
  const writer = LiveDatabase.create(path);
  const row = { key: buf('k'), value: buf('v') };
  writer.commit([row]);
  for (const open of [() => writer, () => ReadOnlyLiveDatabase.open(path)]) {
    const db = open();
    try {
      let message, page;
      // Setting the key on a freshly created JS row can invoke an inherited setter.
      Object.defineProperty(Object.prototype, 'key', {
        configurable: true,
        set(key) {
          try { db.close(); } catch (error) { message = error.message; }
          Object.defineProperty(this, 'key', { value: key, enumerable: true });
        },
      });
      try { page = db.range({ limit: 1 }); }
      finally { delete Object.prototype.key; }
      assert.match(message, /busy/);
      assert.deepEqual(page, [row]);
      assert.deepEqual(db.get(row.key), row.value);
    } finally { db.close(); }
  }
});

test('large eager ranges fail before returning a partial page, then bounded reads succeed', (t) => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const value = Buffer.alloc(32 << 20, 7);
  db.commit([{ key: buf('a'), value }]);
  db.commit([{ key: buf('b'), value }]);
  assert.throws(() => db.range({ limit: 2 }), /range exceeds 64 MiB/);
  assert.throws(() => db.rangePacked({ limit: 2 }), /range exceeds 64 MiB/);
  for (const reverse of [true, false]) {
    const [row] = db.range({ limit: 1, reverse });
    assert.deepEqual(row.key, buf(reverse ? 'b' : 'a'));
    assert.equal(row.value.length, value.length);
    assert.equal(row.value[0], 7);
  }
});

test('independent grouped blocks keep their sequence across abrupt exit and prevalidate the complete input', (t) => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  assert.deepEqual(db.commitGroup([]), []);
  assert.deepEqual(db.commitGroup([[{ key: empty, value: empty }], [], [{ key: buf('k'), value: buf('one') }]]),
    [1n, 2n, 3n]);
  assert.throws(() => db.commitGroup([[{ key: buf('k'), value: buf('bad') }], [{ key: buf('no'), value: 19 }]]));
  assert.throws(() => db.commitGroup(Array(65).fill([])), /too many batches/);
  assert.throws(() => db.commitGroup([[], [{ key: buf('a'), value: Buffer.alloc(512 << 10) }]]), /budget|byte limit/);
  assert.equal(db.sequence(), 3n);
  assert.deepEqual(db.get(buf('k')), buf('one'));
  db.close();
  const worker = spawnSync(process.execPath, ['-e', `
    const { LiveDatabase } = require(process.argv[1]);
    const db = LiveDatabase.open(process.argv[2]);
    const key = Buffer.from('k');
    const seq = db.commitGroup([[{key}], [], [{key, value:Buffer.from('latest')}]]);
    if (seq.join(',') !== '4,5,6') process.exit(92);
    process.kill(process.pid, 'SIGKILL');
  `, addon, path], { timeout: 30_000, encoding: 'utf8' });
  assert.ifError(worker.error);
  assert.equal(worker.signal, 'SIGKILL', worker.stderr);
  const recovered = LiveDatabase.open(path);
  try {
    assert.equal(recovered.sequence(), 6n);
    assert.deepEqual(recovered.get(buf('k')), buf('latest'));
    assert.deepEqual(recovered.get(empty), empty);
  } finally { recovered.close(); }
});

test('a custom write buffer is bounded before creation and survives reopen', (t) => {
  const path = fixture(t);
  for (const invalid of [-1, NaN, 2.5, 1024, (16 << 20) + 1]) {
    assert.throws(() => LiveDatabase.create(path, invalid), /write buffer/);
  }
  const db = LiveDatabase.create(path, 1 << 20);
  const key = buf('budget');
  const value = Buffer.alloc(700000, 9);
  try { db.commit([{key, value}]); } finally { db.close(); }
  const live = LiveDatabase.open(path);
  try { assert.deepEqual(live.get(key), value); } finally { live.close(); }
});

test('a block codec is chosen at creation, persisted, and makes compressible data smaller', (t) => {
  const root = fixture(t);
  assert.throws(() => LiveDatabase.create(`${root}-bad`, undefined, 'snappy'), /block codec/);
  // Hexadecimal text: LZ4 barely shortens it, Zstandard roughly halves it.
  const rows = [];
  for (let n = 0; n < 4000; n++) {
    let value = '';
    for (let word = 0; word < 12; word++) {
      value += Math.floor((Math.sin(n * 131 + word) + 1) * 2 ** 51).toString(16).padStart(13, '0');
    }
    rows.push({ key: buf(`account/${String(n).padStart(8, '0')}`), value: buf(value) });
  }
  const levelBytes = {};
  for (const codec of [undefined, 'lz4', 'zstd']) {
    const path = `${root}-${codec}`;
    const db = LiveDatabase.create(path, 1 << 20, codec);
    try {
      assert.equal(db.blockCodec(), codec ?? 'lz4');
      for (let at = 0; at < rows.length; at += 500) db.commit(rows.slice(at, at + 500));
      db.checkpoint();
    } finally { db.close(); }
    const live = LiveDatabase.open(path);
    try {
      assert.equal(live.blockCodec(), codec ?? 'lz4');
      assert.deepEqual(live.get(rows[3999].key), rows[3999].value);
      const page = live.range({ limit: 4096 });
      assert.equal(page.length, rows.length);
      assert.deepEqual(page[17], rows[17]);
    } finally { live.close(); }
    levelBytes[codec] = readdirSync(path)
      .filter((name) => name.includes('-run-'))
      .reduce((bytes, name) => bytes + statSync(join(path, name)).size, 0);
  }
  assert.equal(levelBytes.lz4, levelBytes.undefined);
  assert.ok(levelBytes.zstd * 3 < levelBytes.lz4 * 2, JSON.stringify(levelBytes));
});

test('scalar values and packed range pages retain independent bytes after close and reopen', (t) => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  const values = [empty, Buffer.alloc(4096, 0xff), Buffer.alloc(4097, 0x80)];
  db.commit(values.map((value, i) => ({ key: buf([i]), value })));
  const scalar = values.map((_, i) => db.get(buf([i])));
  const expectPage = (rows) => Buffer.concat(rows.flatMap(row => [row.key, row.value].flatMap(field => {
    const n = Buffer.alloc(4);
    n.writeUInt32BE(field.length);
    return [n, field];
  })));
  const options = { limit: 4, reverse: true, end: buf([2]), endInclusive: true };
  const page = db.rangePacked(options);
  const expected = expectPage(db.range(options));
  assert.deepEqual(page, expected);
  assert.deepEqual(db.rangePacked({limit: 0}), empty);
  assert.throws(() => db.rangePacked({limit: 4097}), /limit/);
  scalar[1][0] = 33;
  assert.deepEqual(db.get(buf([1])), values[1]);
  db.commit([{key: buf([2])}]);
  db.checkpoint();
  db.close();
  assert.deepEqual(page, expected);
  assert.deepEqual(scalar[2], values[2]);
  const reopened = LiveDatabase.open(path);
  try {
    assert.equal(reopened.get(buf([2])), null);
    assert.deepEqual(reopened.get(buf([1])), values[1]);
  } finally { reopened.close(); }
});

test('getInto disambiguates misses, empty and oversized values and permits overlapping binary inputs', (t) => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  db.commit([{ key: buf('a'), value: buf([1, 2, 3]) }, { key: empty, value: empty }]);
  const destination = Buffer.alloc(5, 0xee);
  assert.throws(() => db.getInto(buf('missing'), 'invalid'), /Buffer/);
  assert.equal(db.getInto(buf('missing'), destination), null);
  assert.deepEqual(destination, Buffer.alloc(5, 0xee));
  assert.equal(db.getInto(empty, destination), 0);
  assert.deepEqual(destination, Buffer.alloc(5, 0xee));
  assert.equal(db.getInto(buf('a'), destination.subarray(0, 2)), 3);
  assert.deepEqual(destination, Buffer.alloc(5, 0xee));
  destination[0] = 'a'.charCodeAt(0);
  assert.equal(db.getInto(destination.subarray(0, 1), destination), 3);
  assert.deepEqual(destination, buf([1, 2, 3, 0xee, 0xee]));
  destination.fill(0);
  assert.deepEqual(db.get(buf('a')), buf([1, 2, 3]));
  db.close();
  assert.throws(() => db.getInto(empty, destination), /closed/);
});

test('shared backing is rejected before native borrowing even with a shadowed buffer property', (t) => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const shared = Buffer.from(new SharedArrayBuffer(32));
  Object.defineProperty(shared, 'buffer', { value: new ArrayBuffer(32) });
  assert.throws(() => db.getInto(buf('missing'), shared), /private ArrayBuffer/);
  assert.throws(() => db.getInto(shared, Buffer.alloc(32)), /private ArrayBuffer/);
  assert.throws(() => db.get(shared), /private ArrayBuffer/);
  assert.throws(() => db.commit([{key: shared, value: buf('no')}]), /private ArrayBuffer/);
  assert.throws(() => db.commitGroup([[{key: buf('key'), value: shared}]]), /private ArrayBuffer/);
  assert.throws(() => db.range({limit: 4, start: shared}), /private ArrayBuffer/);
  assert.throws(() => db.rangePacked({limit: 4, end: shared}), /private ArrayBuffer/);
  assert.equal(db.sequence(), 0n);
  assert.equal(db.get(buf('key')), null);
});

// ---- Read-only handles ----

/** A deterministic generator, so a failing seed reproduces. */
function generator(seed) {
  let state = seed >>> 0 || 1;
  const next = () => {
    state ^= state << 13; state >>>= 0;
    state ^= state >>> 17;
    state ^= state << 5; state >>>= 0;
    return state;
  };
  return {
    below: (n) => next() % n,
    bytes: (n) => { const out = Buffer.alloc(n); for (let i = 0; i < n; i++) out[i] = next() & 0xff; return out; },
  };
}

/** Binary keys including the empty key, NUL and 0xff bytes, and a common prefix. */
function keyPool(rng, count) {
  const keys = [empty, buf([0]), buf([0, 0]), buf([0xff]), buf([0xff, 0xff, 0xff])];
  while (keys.length < count) {
    const kind = rng.below(3);
    keys.push(kind === 0 ? rng.bytes(1 + rng.below(6))
      : kind === 1 ? buf(`doc/${String(rng.below(100000)).padStart(6, '0')}`)
        : Buffer.concat([buf('idx\0'), rng.bytes(rng.below(12))]));
  }
  return keys;
}

function randomBatch(rng, keys, valueBytes) {
  const batch = [];
  for (let n = 1 + rng.below(16); n > 0; n--) {
    const key = keys[rng.below(keys.length)];
    batch.push(rng.below(5) === 0 ? { key } : { key, value: rng.bytes(rng.below(valueBytes)) });
  }
  return batch;
}

function applyBatch(model, batch) {
  for (const { key, value } of batch) {
    if (value === undefined) model.delete(key.toString('hex'));
    else model.set(key.toString('hex'), { key, value });
  }
}

const sortedRows = (model) => [...model.values()].sort((a, b) => Buffer.compare(a.key, b.key));

/** The rows a range must return, computed from the model alone. */
function expectedRange(sorted, options) {
  let rows = sorted.filter(({ key }) => {
    if (options.start !== undefined) {
      const order = Buffer.compare(key, options.start);
      if (order < 0 || (order === 0 && options.startExclusive)) return false;
    }
    if (options.end !== undefined) {
      const order = Buffer.compare(key, options.end);
      if (order > 0 || (order === 0 && !options.endInclusive)) return false;
    }
    return true;
  });
  if (options.reverse) rows = rows.reverse();
  return rows.slice(0, options.limit);
}

function pack(rows) {
  return Buffer.concat(rows.flatMap((row) => [row.key, row.value].flatMap((field) => {
    const length = Buffer.alloc(4);
    length.writeUInt32BE(field.length);
    return [length, field];
  })));
}

test('synchronous forward and reverse scans record peak RSS in fresh children', (t) => {
  const dir = fixture(t);
  const rows = Array.from({ length: 128 }, (_, i) => ({ key: buf([i]), value: Buffer.alloc(512, i) }));
  const db = LiveDatabase.create(dir);
  try { db.commit(rows); db.checkpoint(); } finally { db.close(); }
  const child = fileURLToPath(new URL('./fixtures/scan-rss.cjs', import.meta.url));
  const digest = (rows) => createHash('sha256').update(pack(rows)).digest('hex');
  for (const reverse of [false, true]) {
    const expected = reverse ? rows.slice().reverse() : rows;
    for (const method of ['range', 'rangePacked']) {
      const result = spawnSync(process.execPath, [child, addon, dir, method, String(reverse)], {
        encoding: 'utf8', timeout: 30_000,
      });
      assert.ifError(result.error);
      assert.equal(result.status, 0, result.stderr);
      const { passes, afterClose, beforeKiB, afterKiB } = JSON.parse(result.stdout);
      assert.deepEqual(passes, Array(3).fill(digest(expected)));
      assert.equal(afterClose, digest(expected.slice(0, 1)));
      assert.ok(beforeKiB > 0 && afterKiB >= beforeKiB);
      t.diagnostic(`${method} reverse=${reverse}: peak RSS before/after scans ${beforeKiB}/${afterKiB} KiB`);
    }
  }
});

/** Every row, read in pages that resume after the last key. */
function scanAll(db) {
  const rows = [];
  let start;
  for (;;) {
    const page = db.range({ limit: 4096, start, startExclusive: start !== undefined });
    rows.push(...page);
    if (page.length < 4096) return rows;
    start = page.at(-1).key;
  }
}

/** Names, types, modes, inodes, sizes, modification and change times and bytes under a directory. */
function inventory(root) {
  const entries = {};
  const visit = (path) => {
    const stat = lstatSync(path, { bigint: true });
    entries[path] = [stat.mode, stat.ino, stat.nlink, stat.size, stat.mtimeNs, stat.ctimeNs,
      stat.isFile() ? createHash('sha256').update(readFileSync(path)).digest('hex') : null];
    if (stat.isDirectory()) for (const name of readdirSync(path)) visit(join(path, name));
  };
  visit(root);
  return entries;
}

function unchanged(root, read) {
  const before = inventory(root);
  const result = read();
  assert.deepEqual(inventory(root), before, 'a read-only operation changed files');
  return result;
}

const walName = (directory) => {
  const names = readdirSync(directory).filter((name) => name.includes('-wal-'));
  assert.equal(names.length, 1);
  return names[0];
};

function thrown(call) {
  try {
    call();
  } catch (error) {
    return error.message;
  }
  assert.fail('expected an exception');
}

test('read-only handles return exactly what the writer returns for every bound, direction and limit', (t) => {
  const seed = Number(process.env.KASUMI_PARITY_SEED ?? 0x5eed);
  const rng = generator(seed);
  const root = fixture(t);
  mkdirSync(root);
  const path = join(root, 'db');
  const writer = LiveDatabase.create(path, 512 << 10);
  t.after(() => writer.close());
  const keys = keyPool(rng, 700);
  const model = new Map();
  for (let n = 0; n < 400; n++) {
    const batch = randomBatch(rng, keys, n % 50 === 0 ? 40000 : 1500);
    writer.commit(batch);
    applyBatch(model, batch);
    if (n === 150 || n === 320) writer.checkpoint();
  }
  // Both handles stay open on identical bytes: the reader opens a copy.
  const copy = join(root, 'copy');
  cpSync(path, copy, { recursive: true });
  const reader = ReadOnlyLiveDatabase.open(copy);
  t.after(() => reader.close());
  const sorted = sortedRows(model);
  assert.equal(reader.sequence(), writer.sequence());
  assert.deepEqual(scanAll(reader), sorted);

  unchanged(root, () => {
    const probes = [undefined, empty, buf([0]), buf([0xff, 0xff, 0xff, 0xff]), buf('doc/'), buf('idx\0')];
    for (let i = 0; i < 40; i++) probes.push(sorted[rng.below(sorted.length)].key);
    for (let i = 0; i < 10; i++) probes.push(rng.bytes(1 + rng.below(5)));
    const flags = [undefined, false, true];
    const limits = [0, 1, 2, 3, 17, 255, 4096];
    let checked = 0;
    const check = (options) => {
      const message = `seed ${seed} ${JSON.stringify(options)}`;
      const wanted = expectedRange(sorted, options);
      const rows = reader.range(options);
      assert.deepEqual(rows, writer.range(options), message);
      assert.deepEqual(rows, wanted, message);
      const page = reader.rangePacked(options);
      assert.deepEqual(page, writer.rangePacked(options), message);
      assert.deepEqual(page, pack(wanted), message);
      checked++;
    };
    // Every flag combination around fixed probes, then random mixtures.
    for (const start of probes.slice(0, 8)) {
      for (const end of probes.slice(0, 8)) {
        for (const startExclusive of flags) {
          for (const endInclusive of flags) {
            for (const reverse of flags) {
              check({ limit: limits[checked % limits.length], start, end, startExclusive, endInclusive, reverse });
            }
          }
        }
      }
    }
    for (let i = 0; i < 1500; i++) {
      check({
        limit: rng.below(4) === 0 ? rng.below(4097) : limits[rng.below(limits.length)],
        start: probes[rng.below(probes.length)],
        end: probes[rng.below(probes.length)],
        startExclusive: flags[rng.below(3)],
        endInclusive: flags[rng.below(3)],
        reverse: flags[rng.below(3)],
      });
    }
    assert.equal(checked, 8 * 8 * 27 + 1500);

    const destination = Buffer.alloc(2048);
    for (const key of [...keys, buf('absent'), rng.bytes(9)]) {
      const value = reader.get(key);
      assert.deepEqual(value, writer.get(key));
      assert.deepEqual(value, model.get(key.toString('hex'))?.value ?? null);
      for (const size of [0, 1, 2048]) {
        const mine = Buffer.alloc(size, 0xee);
        const theirs = Buffer.alloc(size, 0xee);
        assert.equal(reader.getInto(key, mine), writer.getInto(key, theirs));
        assert.deepEqual(mine, theirs);
      }
      assert.equal(reader.getInto(key, destination), value?.length ?? null);
    }

    // The same arguments are refused with the same messages.
    const shared = Buffer.from(new SharedArrayBuffer(8));
    const invalid = [
      (db) => db.range({ limit: -1 }), (db) => db.range({ limit: 1.5 }), (db) => db.range({ limit: 4097 }),
      (db) => db.range({ limit: NaN }), (db) => db.range({ limit: Infinity }), (db) => db.range({}),
      (db) => db.rangePacked({ limit: 4097 }), (db) => db.range({ limit: 1, start: 'text' }),
      (db) => db.range({ limit: 1, end: shared }), (db) => db.range({ limit: 1, start: Buffer.alloc(4097) }),
      (db) => db.range({ limit: 1, reverse: 'yes' }), (db) => db.get(shared), (db) => db.get(Buffer.alloc(4097)),
      (db) => db.get('text'), (db) => db.getInto(empty, 'text'), (db) => db.getInto(shared, destination),
    ];
    for (const call of invalid) assert.equal(thrown(() => call(reader)), thrown(() => call(writer)));
  });

  // A page above 64 MiB is refused the same way.
  const large = Buffer.alloc(32 << 20, 7);
  writer.commit([{ key: buf('large-a'), value: large }]);
  writer.commit([{ key: buf('large-b'), value: large }]);
  const bigCopy = join(root, 'big');
  cpSync(path, bigCopy, { recursive: true });
  const big = ReadOnlyLiveDatabase.open(bigCopy);
  try {
    const options = { limit: 2, start: buf('large-a'), end: buf('large-b'), endInclusive: true };
    assert.equal(thrown(() => big.range(options)), thrown(() => writer.range(options)));
    assert.equal(thrown(() => big.rangePacked(options)), thrown(() => writer.rangePacked(options)));
    assert.match(thrown(() => big.range(options)), /range exceeds 64 MiB/);
    assert.equal(big.get(buf('large-b')).length, large.length);
  } finally { big.close(); }

  reader.close();
  reader.close();
  for (const call of [() => reader.get(empty), () => reader.range({ limit: 1 }), () => reader.sequence()]) {
    assert.match(thrown(call), /closed/);
  }
});

test('read-only handles open as of any sequence from the checkpoint to the last complete frame', (t) => {
  const rng = generator(0xa5a5);
  const root = fixture(t);
  mkdirSync(root);
  const path = join(root, 'db');
  const writer = LiveDatabase.create(path, 512 << 10);
  const keys = keyPool(rng, 300);
  const log = [];
  for (let n = 0; n < 240; n++) {
    const batch = n % 41 === 40 ? [] : randomBatch(rng, keys, 6000);
    assert.equal(writer.commit(batch), BigInt(n + 1));
    log.push(batch);
    if (n === 100) writer.checkpoint();
  }
  writer.close();
  const latest = ReadOnlyLiveDatabase.open(path);
  const bounds = latest.sequenceBounds();
  latest.close();
  assert.equal(typeof bounds.checkpoint, 'bigint');
  assert.equal(bounds.last, 240n);
  assert(bounds.checkpoint > 101n && bounds.checkpoint < 238n, `${bounds.checkpoint}`);

  unchanged(root, () => {
    const model = new Map();
    for (let sequence = 1n; sequence <= bounds.last; sequence++) {
      applyBatch(model, log[Number(sequence) - 1]);
      if (sequence < bounds.checkpoint) continue;
      const view = ReadOnlyLiveDatabase.open(path, { throughSequence: sequence });
      try {
        assert.equal(view.sequence(), sequence);
        assert.deepEqual(view.sequenceBounds(), bounds);
        assert.deepEqual(scanAll(view), sortedRows(model), `as of ${sequence}`);
        const reverse = view.range({ limit: 4096, reverse: true });
        assert.deepEqual(reverse, sortedRows(model).reverse().slice(0, 4096));
      } finally { view.close(); }
    }
    for (const [throughSequence, pattern] of [
      [bounds.checkpoint - 1n, /below the checkpoint sequence/],
      [0n, /below the checkpoint sequence/],
      [bounds.last + 1n, /beyond the last complete WAL sequence/],
      [2n ** 64n - 1n, /beyond the last complete WAL sequence/],
      [5, /throughSequence must be a bigint/],
      ['5', /throughSequence must be a bigint/],
      [-1n, /from 0 through 2\^64 - 1/],
      [2n ** 64n, /from 0 through 2\^64 - 1/],
    ]) {
      assert.throws(() => ReadOnlyLiveDatabase.open(path, { throughSequence }), pattern);
    }
    assert.throws(() => ReadOnlyLiveDatabase.open(path, { allowIncompleteTail: 'yes' }));
    for (const options of [5n, 5, 'options', true]) {
      assert.throws(() => ReadOnlyLiveDatabase.open(path, options), /read-only options must be an object/);
    }
    for (const options of [undefined, null, {}, { allowIncompleteTail: true }, { throughSequence: undefined }]) {
      const view = ReadOnlyLiveDatabase.open(path, options);
      assert.equal(view.sequence(), 240n);
      view.close();
    }
  });
});

test('a copy that ends inside a WAL frame opens only on request, as recovery would read it', (t) => {
  const rng = generator(0x7a11);
  const root = fixture(t);
  mkdirSync(root);
  const path = join(root, 'db');
  const writer = LiveDatabase.create(path);
  t.after(() => writer.close());
  const keys = keyPool(rng, 100);
  const model = new Map();
  for (let n = 0; n < 30; n++) {
    const batch = randomBatch(rng, keys, 300);
    writer.commit(batch);
    applyBatch(model, batch);
    if (n === 19) writer.checkpoint();
  }
  const kept = writer.sequence();
  const wal = walName(path);
  const completeEnd = statSync(join(path, wal)).size;
  const last = writer.commit([{ key: buf('tail'), value: rng.bytes(5000) }, { key: keys[7] }]);
  const fullEnd = statSync(join(path, wal)).size;
  assert(fullEnd - completeEnd > 5000);
  const wanted = sortedRows(model);

  // A copier pins the manifest and immutable runs, then reads the log to its
  // current length while the writer is still open.
  const copyAt = (name, length) => {
    const copy = join(root, name);
    mkdirSync(copy);
    for (const file of readdirSync(path)) {
      if (file === wal) writeFileSync(join(copy, file), readFileSync(join(path, file)).subarray(0, length));
      else copyFileSync(join(path, file), join(copy, file));
    }
    return copy;
  };
  for (const extra of [1, 7, 39, 40, 41, 2000, fullEnd - completeEnd - 1]) {
    const copy = copyAt(`copy-${extra}`, completeEnd + extra);
    const rows = unchanged(root, () => {
      assert.throws(() => ReadOnlyLiveDatabase.open(copy), /incomplete WAL in read-only database/);
      assert.throws(() => ReadOnlyLiveDatabase.open(copy, { throughSequence: kept }), /incomplete WAL/);
      assert.throws(() => ReadOnlyLiveDatabase.open(copy, { throughSequence: last, allowIncompleteTail: true }),
        /beyond the last complete WAL sequence/);
      const view = ReadOnlyLiveDatabase.open(copy, { allowIncompleteTail: true });
      try {
        assert.equal(view.sequence(), kept);
        assert.deepEqual(view.sequenceBounds(), { checkpoint: 20n, last: kept });
        assert.equal(view.get(buf('tail')), null);
        const earlier = ReadOnlyLiveDatabase.open(copy, { throughSequence: 25n, allowIncompleteTail: true });
        assert.equal(earlier.sequence(), 25n);
        earlier.close();
        return scanAll(view);
      } finally { view.close(); }
    });
    assert.deepEqual(rows, wanted, `cut ${extra}`);
    // The writer's recovery, on another copy, keeps the same rows.
    const recovered = join(root, `recovered-${extra}`);
    cpSync(copy, recovered, { recursive: true });
    const repaired = LiveDatabase.open(recovered);
    try {
      assert.equal(repaired.sequence(), kept);
      assert.deepEqual(scanAll(repaired), rows);
    } finally { repaired.close(); }
  }
  const complete = copyAt('complete', fullEnd);
  for (const options of [undefined, { allowIncompleteTail: true }]) {
    const view = ReadOnlyLiveDatabase.open(complete, options);
    assert.equal(view.sequence(), last);
    view.close();
  }
  const foreign = join(root, 'foreign-tail');
  cpSync(complete, foreign, { recursive: true });
  writeFileSync(join(foreign, wal), Buffer.concat([readFileSync(join(path, wal)).subarray(0, completeEnd), buf('XXXX')]));
  assert.throws(() => ReadOnlyLiveDatabase.open(foreign, { allowIncompleteTail: true }), /unexpected bytes at WAL tail/);
});

test('copies taken while another process commits open through their last complete frame', async (t) => {
  const root = fixture(t);
  mkdirSync(root);
  const path = join(root, 'db');
  // Each commit records its own sequence and rewrites one of 50 keys, so any
  // sequence's complete state is known without the writer.
  const child = spawn(process.execPath, ['-e', `
    const { LiveDatabase } = require(process.argv[1]);
    const db = LiveDatabase.create(process.argv[2], 16 << 20);
    process.stdout.write('ready\\n');
    const until = Date.now() + Number(process.argv[3]);
    // Stay below the 16 MiB buffer so that no checkpoint replaces the files.
    for (let i = 1; i <= 1500 && Date.now() < until; i++) {
      const seq = Buffer.alloc(8);
      seq.writeBigUInt64BE(BigInt(i));
      const value = Buffer.alloc(200 + (i % 9) * 1500, i & 0xff);
      for (let j = 0; j < value.length; j += 7) value[j] = (i * j) & 0xff;
      db.commit([{ key: Buffer.from('seq'), value: seq }, { key: Buffer.from('k' + (i % 50)), value }]);
    }
    db.close();
  `, addon, path, '4000'], { stdio: ['ignore', 'pipe', 'inherit'] });
  const exited = new Promise((done) => child.on('exit', (code) => done(code)));
  t.after(() => child.kill('SIGKILL'));
  await Promise.race([new Promise((ready) => child.stdout.once('data', ready)), exited,
    new Promise((_, fail) => setTimeout(() => fail(new Error('writer start took over 60 s')), 60_000).unref())]);
  assert.equal(child.exitCode, null, 'the writer started');
  let copies = 0;
  let torn = 0;
  let running = true;
  exited.then(() => { running = false; });
  while (running) {
    const copy = join(root, `copy-${copies}`);
    mkdirSync(copy);
    // No checkpoint happens at this write volume, so the copy holds the
    // writer's own manifest and its log up to the length read.
    for (const file of readdirSync(path)) writeFileSync(join(copy, file), readFileSync(join(path, file)));
    try {
      ReadOnlyLiveDatabase.open(copy).close();
    } catch (error) {
      assert.match(error.message, /incomplete WAL/);
      torn++;
    }
    const view = ReadOnlyLiveDatabase.open(copy, { allowIncompleteTail: true });
    try {
      const sequence = view.sequence();
      if (sequence > 0n) assert.equal(view.get(buf('seq')).readBigUInt64BE(), sequence);
      for (let j = 0; j < 50; j++) {
        // The newest commit at or below the sequence that wrote key j.
        const i = Number(sequence) - ((Number(sequence) - j) % 50 + 50) % 50;
        const value = view.get(buf(`k${j}`));
        if (i <= 0) { assert.equal(value, null); continue; }
        assert.equal(value.length, 200 + (i % 9) * 1500, `key ${j} as of ${sequence}`);
        assert.equal(value[1], i & 0xff);
      }
    } finally { view.close(); }
    rmSync(copy, { recursive: true });
    copies++;
    await new Promise((next) => setImmediate(next));
  }
  assert.equal(await exited, 0);
  assert(copies > 0);
  t.diagnostic(`${copies} live copies, ${torn} ended inside a frame`);
});

test('a writer excludes read-only handles and they exclude a writer, but not each other', (t) => {
  const path = fixture(t);
  const writer = LiveDatabase.create(path);
  writer.commit([{ key: buf('a'), value: buf('1') }]);
  assert.throws(() => ReadOnlyLiveDatabase.open(path), /live database is open for writing/);
  writer.close();
  const first = ReadOnlyLiveDatabase.open(path);
  const second = ReadOnlyLiveDatabase.open(path, { throughSequence: 1n });
  assert.throws(() => LiveDatabase.open(path));
  assert.throws(() => LiveDatabase.create(path));
  assert.deepEqual(first.get(buf('a')), buf('1'));
  first.close();
  assert.throws(() => LiveDatabase.open(path));
  second.close();
  const reopened = LiveDatabase.open(path);
  try {
    assert.equal(reopened.commit([{ key: buf('a') }]), 2n);
  } finally { reopened.close(); }
  assert.throws(() => ReadOnlyLiveDatabase.open(join(path, 'missing')), /No such file|not found/i);
});

test('full pages continue across page boundaries exactly as the writer pages do', (t) => {
  const root = fixture(t);
  mkdirSync(root);
  const path = join(root, 'db');
  const writer = LiveDatabase.create(path, 512 << 10);
  t.after(() => writer.close());
  const rng = generator(0x9a6e);
  // 10,001 distinct small rows: two full pages and a remainder either way.
  const rows = [];
  for (let n = 0; n < 10_001; n++) rows.push({ key: buf(`page/${String(n).padStart(6, '0')}`), value: rng.bytes(rng.below(40)) });
  for (let at = 0; at < rows.length; at += 1000) writer.commit(rows.slice(at, at + 1000));
  writer.commit([{ key: rows[5000].key }]);
  rows.splice(5000, 1);
  const copy = join(root, 'copy');
  cpSync(path, copy, { recursive: true });
  const reader = ReadOnlyLiveDatabase.open(copy);
  t.after(() => reader.close());
  for (const reverse of [false, true]) {
    const wanted = reverse ? [...rows].reverse() : rows;
    for (const [name, page] of [['range', (db, o) => db.range(o)], ['rangePacked', (db, o) => db.rangePacked(o)]]) {
      const seen = [];
      let options = { limit: 4096, reverse };
      for (let n = 0; ; n++) {
        const mine = page(reader, options);
        assert.deepEqual(mine, page(writer, options), `${name} page ${n} reverse ${reverse}`);
        // Each page is exactly the next 4,096 expected rows, in its own encoding.
        const expected = wanted.slice(n * 4096, (n + 1) * 4096);
        assert.deepEqual(mine, name === 'range' ? expected : pack(expected), `${name} page ${n}`);
        seen.push(...expected);
        if (expected.length < 4096) break;
        const last = expected.at(-1).key;
        options = reverse ? { limit: 4096, reverse, end: last } : { limit: 4096, reverse, start: last, startExclusive: true };
      }
      assert.equal(seen.length, rows.length);
      assert.deepEqual(seen, wanted, `${name} reverse ${reverse}`);
    }
  }
});

test('a writer and read-only handles in different processes exclude each other', async (t) => {
  const path = fixture(t);
  const seed = LiveDatabase.create(path);
  seed.commit([{ key: buf('a'), value: buf('1') }]);
  seed.close();
  // A child process tries one open and reports how it ended. It must exit
  // normally and promptly either way.
  const attempt = (kind) => {
    const child = spawnSync(process.execPath, ['-e', `
      const addon = require(process.argv[1]);
      try { addon[process.argv[3]].open(process.argv[2]).close(); console.log('opened'); }
      catch (error) { console.log(error.message); }
    `, addon, path, kind], { timeout: 30_000, encoding: 'utf8' });
    assert.ifError(child.error);
    assert.equal(child.status, 0, child.stderr);
    return child.stdout.trim();
  };
  const holders = [];
  t.after(() => holders.forEach((child) => child.kill('SIGKILL')));
  const within = (promise, what) => Promise.race([promise, new Promise((_, fail) => {
    setTimeout(() => fail(new Error(`${what} took over 30 s`)), 30_000).unref();
  })]);
  // A child process that holds a handle until its stdin closes.
  const hold = async (kind) => {
    const child = spawn(process.execPath, ['-e', `
      const addon = require(process.argv[1]);
      const db = addon[process.argv[3]].open(process.argv[2]);
      console.log('held');
      process.stdin.on('end', () => { db.close(); process.exit(0); });
      process.stdin.resume();
    `, addon, path, kind], { stdio: ['pipe', 'pipe', 'inherit'] });
    holders.push(child);
    const exited = new Promise((done) => child.on('exit', (code, signal) => done(signal ?? code)));
    await within(Promise.race([new Promise((ready) => child.stdout.once('data', ready)), exited]), 'holder start');
    assert.equal(child.exitCode, null, 'the holder opened its handle');
    return async () => {
      child.stdin.end();
      assert.equal(await within(exited, 'holder exit'), 0);
    };
  };

  // Conflicting opens run in child processes with deadlines, so a lock that
  // blocked instead of failing could not hang this process.
  let release = await hold('LiveDatabase');
  assert.match(attempt('ReadOnlyLiveDatabase'), /live database is open for writing/);
  await release();
  release = await hold('ReadOnlyLiveDatabase');
  assert.match(attempt('LiveDatabase'), /Kasumi open: .*(would block|temporarily unavailable)/i);
  assert.equal(attempt('ReadOnlyLiveDatabase'), 'opened');
  const local = ReadOnlyLiveDatabase.open(path);
  assert.deepEqual(local.get(buf('a')), buf('1'));
  await release();
  // The local reader still excludes a writer in another process.
  assert.match(attempt('LiveDatabase'), /Kasumi open: .*(would block|temporarily unavailable)/i);
  local.close();
  assert.equal(attempt('LiveDatabase'), 'opened');
});

test('a retention cache changes no result, whatever its size', (t) => {
  const root = fixture(t);
  mkdirSync(root);
  const path = join(root, 'db');
  const writer = LiveDatabase.create(path);
  t.after(() => writer.close());
  const rng = generator(0xcace);
  const model = new Map();
  // About 24 MiB in several pieces of one level, then a log tail over it.
  for (let first = 0; first < 3000; first += 100) {
    const batch = [];
    for (let n = first; n < first + 100; n++) {
      const value = Buffer.alloc(8000, n % 251);
      rng.bytes(16).copy(value);
      batch.push({ key: buf(`row/${String(n).padStart(6, '0')}`), value });
    }
    writer.commit(batch);
    applyBatch(model, batch);
  }
  writer.checkpoint();
  for (let n = 0; n < 40; n++) {
    const batch = [];
    for (let k = 0; k < 20; k++) {
      const key = buf(`row/${String(rng.below(3100)).padStart(6, '0')}`);
      batch.push(rng.below(3) === 0 ? { key } : { key, value: rng.bytes(rng.below(3000)) });
    }
    writer.commit(batch);
    applyBatch(model, batch);
  }
  const copy = join(root, 'copy');
  cpSync(path, copy, { recursive: true });
  for (const cacheBytes of [-1, 1.5, NaN, Infinity, 2 ** 53, '1', 1n]) {
    assert.throws(() => ReadOnlyLiveDatabase.open(copy, { cacheBytes }));
  }
  const readers = [0, 6 << 20, 2 ** 30].map((cacheBytes) => ReadOnlyLiveDatabase.open(copy, { cacheBytes }));
  t.after(() => readers.forEach((reader) => reader.close()));
  const sorted = sortedRows(model);
  unchanged(root, () => {
    for (let round = 0; round < 2; round++) {
      for (let i = 0; i < 1500; i++) {
        const key = buf(`row/${String(rng.below(3100)).padStart(6, '0')}`);
        const wanted = writer.get(key);
        assert.deepEqual(wanted, model.get(key.toString('hex'))?.value ?? null);
        for (const reader of readers) assert.deepEqual(reader.get(key), wanted);
      }
      for (let i = 0; i < 60; i++) {
        const options = {
          limit: rng.below(300),
          start: sorted[rng.below(sorted.length)].key,
          reverse: rng.below(2) === 1,
          endInclusive: true,
          end: sorted[rng.below(sorted.length)].key,
        };
        const wanted = writer.rangePacked(options);
        for (const reader of readers) assert.deepEqual(reader.rangePacked(options), wanted);
      }
      for (const reader of readers) assert.deepEqual(scanAll(reader), sorted);
    }
  });
});

test('background merges retain strict automatic checkpoint and WAL recovery', (t) => {
  const path = fixture(t);
  let db = LiveDatabase.create(path, 512 * 1024, undefined, { cacheBytes: 1 << 20 });
  db.enableBackgroundMerges();
  const deleted = buf('deleted');
  for (let n = 1; n <= 25; n++) {
    const key = buf('key' + n);
    const seq = db.commit([{ key, value: Buffer.alloc(512 * 1024, n) },
      ...(n === 1 ? [{ key: deleted, value: key }] : n === 7 ? [{ key: deleted }] : [])]);
    assert.equal(db.durableSequence(), seq);
    assert.equal(readFileSync(join(path, 'MANIFEST')).readBigUInt64LE(16), seq);
    if (n === 11) {
      db.close();
      db = LiveDatabase.open(path);
      db.enableBackgroundMerges();
    }
  }
  db.commit([{key: buf('tail'), value: empty}]);
  db.close();
  db = LiveDatabase.open(path);
  assert.equal(db.sequence(), 26n);
  assert.deepEqual(db.get(buf('tail')), empty);
  assert.equal(db.get(deleted), null);
  for (let n = 1; n <= 25; n++) assert.deepEqual(db.get(buf('key' + n)), Buffer.alloc(512 * 1024, n));
  db.close();
  db = LiveDatabase.open(path, {durability: 'interval', syncIntervalMs: 1000});
  assert.throws(() => db.enableBackgroundMerges(), /per-commit/);
  db.close();
});
