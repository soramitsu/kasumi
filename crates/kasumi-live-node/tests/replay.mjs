import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';

const addon = resolve(process.env.KASUMI_LIVE_ADDON ?? 'target/release/kasumi_live_node.node');
const { LiveDatabase, ReadOnlyLiveDatabase } = createRequire(import.meta.url)(addon);
const buf = value => Buffer.from(value);
const put = (key, value) => ({ key: buf(key), value: buf(value) });
const del = key => ({ key: buf(key) });

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'kasumi-replay-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  return join(root, 'db');
}

function checkPage(group, options, expected) {
  assert.deepEqual(group.range(options), expected);
  const packed = Buffer.concat(expected.flatMap(({key, value}) => [key, value].flatMap(field => {
    const size = Buffer.alloc(4);
    size.writeUInt32BE(field.length);
    return [size, field];
  })));
  assert.deepEqual(group.rangePacked(options), packed);
}

function disabled(group) {
  assert.throws(() => group.get(buf('a')));
  assert.throws(() => group.getInto(buf('a'), Buffer.alloc(4)));
  assert.throws(() => group.range({ limit: 1 }));
  assert.throws(() => group.rangePacked({ limit: 1 }));
  assert.throws(() => group.stage([]));
  assert.throws(() => group.tryStage([]));
  assert.throws(() => group.commit());
}

test('dependent blocks read their own writes over checkpoint and WAL rows until commit', t => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const base = [put('a', 'old'), put('c', 'old'), put('e', 'old'), put('g', 'kept')];
  db.commit(base);
  db.checkpoint();
  const tail = put('h', 'tail');
  db.commit([tail]);
  const group = db.beginReplay();
  const d = put('d', 'new'), f = put('f', '');
  assert.equal(group.stage([del('a'), del('c'), put('d', 'temp'), d, f]), undefined);
  assert.equal(group.get(buf('a')), null);
  assert.deepEqual(group.get(buf('g')), base[3].value);
  assert.deepEqual(group.get(buf('h')), tail.value);
  const dst = Buffer.alloc(4, 0xff);
  assert.equal(group.getInto(buf('c'), dst), null);
  assert.equal(group.getInto(buf('f'), dst), 0);
  assert.equal(group.getInto(buf('d'), dst.subarray(0, 2)), 3);
  assert.deepEqual(dst, Buffer.alloc(4, 0xff));
  assert.equal(group.getInto(buf('d'), dst), 3);
  assert.deepEqual(dst, Buffer.concat([d.value, buf([0xff])]));
  // Deletions must not consume the page limit, even before the first live row.
  checkPage(group, { limit: 3 }, [d, base[2], f]);
  const a = put('a', group.get(d.key)), e = put('e', 'replacement');
  group.stage([a, del('d'), e, del('h')]);
  group.stage([]);
  const final = [a, e, f, base[3]];
  checkPage(group, { limit: 10 }, final);
  checkPage(group, { limit: 3, reverse: true }, [base[3], f, e]);
  checkPage(group, { limit: 3, start: a.key, startExclusive: true, end: f.key }, [e]);
  checkPage(group, { limit: 3, start: e.key, end: f.key, endInclusive: true, reverse: true }, [f, e]);
  checkPage(group, { limit: 0 }, []);
  assert.equal(db.sequence(), 2n);
  assert.equal(db.get(f.key), null);
  checkPage(db, { limit: 10 }, [...base, tail]);
  assert.deepEqual(group.commit(), [3n, 4n, 5n]);
  assert.equal(db.durableSequence(), 5n);
  checkPage(db, { limit: 10 }, final);
  disabled(group);
});

test('stage snapshots private buffers before getters and rejects a whole malformed block', t => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const group = db.beginReplay();
  const key = buf('key'), value = buf('value'), other = buf('other');
  group.stage([
    { key, get value() { key.fill(0); return value; } },
    { get key() { value.fill(0); return other; }, value: Buffer.alloc(0) },
  ]);
  other.fill(0);
  const shared = Buffer.from(new SharedArrayBuffer(4));
  Object.defineProperty(shared, 'buffer', { value: new ArrayBuffer(4) });
  for (const invalid of [{key: shared}, {key, value: shared}, {key, value: undefined}]) {
    assert.throws(() => group.stage([del('key'), invalid]));
  }
  assert.throws(() => group.get(shared));
  assert.throws(() => group.getInto(buf('key'), shared));
  assert.throws(() => group.range({ start: shared, limit: 1 }));
  assert.throws(() => group.rangePacked({ limit: 4097 }));
  group.get(buf('key')).fill(0);
  checkPage(group, { limit: 10 }, [put('key', 'value'), put('other', '')]);
  assert.deepEqual(group.commit(), [1n]);
});

test('abort is repeatable and leaves every database file unchanged', t => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  t.after(() => db.close());
  db.commit([put('a', 'base')]);
  const contents = () => readdirSync(path).sort().map(name => [name, readFileSync(join(path, name))]);
  const before = contents();
  const group = db.beginReplay();
  group.stage([del('a'), put('b', 'staged')]);
  assert.equal(group.abort(), undefined);
  assert.equal(group.abort(), undefined);
  disabled(group);
  assert.deepEqual(contents(), before);
  assert.equal(db.durableSequence(), 1n);
  checkPage(db, { limit: 2 }, [put('a', 'base')]);
});

test('a changed sequence invalidates a replay and interval writers refuse replay', t => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const group = db.beginReplay();
  group.stage([put('a', 'stale')]);
  assert.equal(db.commit([put('a', 'parent')]), 1n);
  disabled(group);
  // Commit must check the sequence even without an intervening overlay read.
  const direct = db.beginReplay();
  direct.stage([del('a')]);
  assert.equal(db.commit([]), 2n);
  assert.throws(() => direct.commit());
  assert.deepEqual(db.get(buf('a')), buf('parent'));
  assert.equal(db.sequence(), 2n);
  const interval = LiveDatabase.create(fixture(t), undefined, undefined, { durability: 'interval' });
  t.after(() => interval.close());
  assert.throws(() => interval.beginReplay());
  assert.equal(interval.sequence(), 0n);
});

test('only accepted stages consume the byte and block budgets, including a singleton', t => {
  const db = LiveDatabase.create(fixture(t));
  t.after(() => db.close());
  const key = buf('k');
  for (const frames of [1, 2]) {
    const group = db.beginReplay();
    if (frames === 2) group.stage([]);
    const size = (512 << 10) - 128 * frames - 256 - key.length;
    assert.throws(() => group.stage([{ key, value: Buffer.alloc(size + 1) }]));
    group.stage([{ key, value: Buffer.alloc(size, frames) }]);
    assert.throws(() => group.stage([]));
    assert.equal(group.tryStage([]), false);
    assert.deepEqual(group.commit(), frames === 1 ? [1n] : [2n, 3n]);
    assert.deepEqual(db.get(key), Buffer.alloc(size, frames));
  }
  const full = db.beginReplay();
  for (let i = 0; i < 64; i++) full.stage([]);
  assert.throws(() => full.stage([del('k')]));
  assert.deepEqual(full.commit(), Array.from({ length: 64 }, (_, i) => BigInt(i + 4)));
  assert.equal(db.durableSequence(), 67n);
  assert.notEqual(db.get(key), null);
});

test('tryStage packs uneven blocks, rejects invalid input and never commits implicitly', t => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  t.after(() => db.close());
  const key = buf('k');
  const group = db.beginReplay();
  const first = [{key, value: Buffer.alloc(300 << 10, 1)}];
  const next = [{key, value: Buffer.alloc(250 << 10, 2)}];
  assert.equal(group.tryStage(first), true);
  first[0].value.fill(9);
  assert.equal(group.tryStage(next), false);
  assert.equal(group.get(key)[0], 1);
  assert.equal(group.tryStage([del('k'), {key, value: Buffer.alloc(513 << 10)}]), false);
  assert.throws(() => group.tryStage([...next, { key: Buffer.alloc(4097) }]));
  assert.throws(() => group.tryStage([{key, value: undefined}]));
  assert.equal(group.tryStage([put('copy', group.get(key).subarray(0, 1))]), true);
  assert.equal(db.sequence(), 0n);
  assert.equal(db.get(key), null);
  assert.deepEqual(group.commit(), [1n, 2n]);
  assert.deepEqual(db.get(buf('copy')), buf([1]));
  const full = db.beginReplay();
  assert.equal(full.tryStage(next), true);
  for (let i = 1; i < 64; i++) assert.equal(full.tryStage([]), true);
  assert.equal(full.tryStage([del('k')]), false);
  assert.throws(() => full.tryStage([{key, value: 1}]));
  assert.deepEqual(full.get(key), next[0].value);
  assert.equal(db.durableSequence(), 2n);
  assert.deepEqual(full.commit(), Array.from({length: 64}, (_, i) => BigInt(3 + i)));
  const large = [{key, value: Buffer.alloc(600 << 10, 3)}];
  const empty = db.beginReplay();
  assert.equal(empty.tryStage(large), false);
  assert.deepEqual(empty.commit(), []);
  assert.equal(db.commit(large), 67n);
  db.close();
  const reopened = LiveDatabase.open(path);
  t.after(() => reopened.close());
  assert.equal(reopened.sequence(), 67n);
  assert.deepEqual(reopened.get(key), large[0].value);
});

test('SIGKILL before commit leaves no stages, after commit preserves every block sequence', t => {
  for (const phase of ['before', 'after']) {
    const path = fixture(t);
    const child = spawnSync(process.execPath, ['-e', `
      const assert = require('node:assert/strict');
      const { LiveDatabase } = require(process.argv[1]);
      const db = LiveDatabase.create(process.argv[2]);
      const key = Buffer.from('key');
      db.commit([{ key, value: Buffer.from('base') }]);
      db.checkpoint();
      const group = db.beginReplay();
      group.stage([{ key, value: Buffer.from('second') }]);
      group.stage([{ key: Buffer.from('copy'), value: group.get(key) }, { key }]);
      if (process.argv[3] === 'after') assert.deepEqual(group.commit(), [2n, 3n]);
      process.kill(process.pid, 'SIGKILL');
    `, addon, path, phase], { timeout: 30_000, encoding: 'utf8' });
    assert.ifError(child.error);
    assert.equal(child.signal, 'SIGKILL', child.stderr);
    const last = phase === 'before' ? 1n : 3n;
    const states = [put('key', 'base'), put('key', 'second'), put('copy', 'second')];
    for (let at = 1n; at <= last; at++) {
      const reader = ReadOnlyLiveDatabase.open(path, { throughSequence: at });
      try {
        assert.deepEqual(reader.sequenceBounds(), { checkpoint: 1n, last });
        assert.equal(reader.sequence(), at);
        checkPage(reader, { limit: 2 }, [states[Number(at) - 1]]);
      } finally { reader.close(); }
    }
    const writer = LiveDatabase.open(path);
    try {
      assert.equal(writer.durableSequence(), last);
      assert.equal(writer.commit([]), last + 1n);
    } finally { writer.close(); }
  }
});

test('a getter cannot publish or discard a partial stage and closing the parent invalidates all views', t => {
  const path = fixture(t);
  const db = LiveDatabase.create(path);
  t.after(() => db.close());
  const group = db.beginReplay();
  group.stage([put('a', 'staged')]);
  group.stage([{get key() {
    assert.throws(() => group.commit(), /busy/);
    assert.throws(() => group.abort(), /busy/);
    assert.throws(() => group.stage([]), /busy/);
    return buf('b');
  }, value: buf('pending')}]);
  assert.equal(db.sequence(), 0n);
  assert.deepEqual(group.get(buf('b')), buf('pending'));
  for (const method of ['range', 'rangePacked']) {
    group[method]({get limit() {
      assert.throws(() => group.commit(), /busy/);
      assert.throws(() => group.abort(), /busy/);
      return 1;
    }});
  }
  db.close();
  disabled(group);
  const reopened = LiveDatabase.open(path);
  t.after(() => reopened.close());
  assert.equal(reopened.sequence(), 0n);
  assert.deepEqual(reopened.range({limit: 3}), []);
});
