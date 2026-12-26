// node benchmarks/indexer-kv/compaction.mjs ADDON_A ADDON_B [lz4|zstd] [rows]
// Time only explicit checkpoints after a small change to a large, compacted run.
import assert from 'node:assert/strict';
import {mkdtempSync, rmSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {compactedRunSha256, fileSha256, sha256, verifyRows} from './checks.mjs';
import {readBlockValues} from './fixtures/network-blocks.mjs';

const load = createRequire(import.meta.url);
const values = readBlockValues();
const codec = process.argv[4] ?? 'lz4';
const rows = Number(process.argv[5] ?? 262144);
const rounds = 6, batchSize = 8192;
assert(['lz4', 'zstd'].includes(codec), 'expected lz4 or zstd');
assert(Number.isSafeInteger(rows) && rows >= rounds * 2, 'expected at least 12 rows');
const perKind = Math.min(64, Math.floor(rows / (rounds * 2)));
const rowAt = i => ({key: Buffer.from('d\0historyElements\0' + sha256(String(i))), value: values[i % values.length]});
const expected = Array.from({length: rows}, (_, i) => rowAt(i));

// Each round touches disjoint seed positions. Replace each deleted entry
// in the reference array with its fresh counterpart to keep the size fixed.
function delta(round) {
  const ops = [];
  for (let j = 0; j < perKind; j++) {
    const i = round * perKind + j;
    const cut = 2 * i, update = cut + 1;
    ops.push({key: expected[cut].key});
    expected[cut] = rowAt(rows + i);
    expected[update] = {key: expected[update].key, value: values[(update + 1) % values.length]};
    ops.push(expected[update], expected[cut]);
  }
  return ops;
}

function checkpoint(db) {
  const cpu = process.cpuUsage(), start = process.hrtime.bigint();
  db.checkpoint();
  const wall = Number(process.hrtime.bigint() - start) / 1e6;
  const {user, system} = process.cpuUsage(cpu);
  return {wall, cpu: (user + system) / 1000};
}

function matchingRun(writers) {
  const hashes = writers.map(({dir}) => compactedRunSha256(dir));
  assert.equal(hashes[0], hashes[1], 'compacted level bytes differ');
  return hashes[0];
}

const report = {codec, rows, batchSize, perRound: {deletes: perKind, updates: perKind, inserts: perKind},
  addons: {}, units: 'ms', rounds: []};
const root = mkdtempSync(join(tmpdir(), 'kasumi-compaction-'));
try {
  const writers = ['a', 'b'].map((id, i) => {
    const addon = resolve(process.argv[2 + i]);
    report.addons[id] = fileSha256(addon);
    return {id, dir: join(root, id), LiveDatabase: load(addon).LiveDatabase};
  });
  let sequence = BigInt(Math.ceil(rows / batchSize));
  for (const {dir, LiveDatabase} of writers) {
    const db = LiveDatabase.create(dir, undefined, codec);
    try {
      for (let i = 0; i < rows; i += batchSize) db.commit(expected.slice(i, i + batchSize));
      db.checkpoint();
      assert.equal(db.durableSequence(), sequence);
    } finally {
      db.close();
    }
  }
  report.seedRunSha256 = matchingRun(writers);
  for (let round = 0; round < rounds; round++) {
    const changes = delta(round);
    const sample = {order: writers.map(writer => writer.id)};
    sequence++;
    for (const {id, dir, LiveDatabase} of writers) {
      const db = LiveDatabase.open(dir);
      try {
        assert.equal(db.blockCodec(), codec);
        assert.equal(db.commit(changes), sequence);
        sample[id] = checkpoint(db);
        assert.equal(db.durableSequence(), sequence);
      } finally {
        db.close();
      }
    }
    sample.runSha256 = matchingRun(writers);
    report.rounds.push(sample);
    writers.reverse();
  }
  expected.sort((a, b) => Buffer.compare(a.key, b.key));
  for (const {dir, LiveDatabase} of writers) {
    const db = LiveDatabase.open(dir);
    try {
      assert.equal(db.sequence(), sequence);
      verifyRows(db, expected);
    } finally {
      db.close();
    }
  }
  report.verifiedPerBuild = expected.length;
  console.log(JSON.stringify(report));
} finally {
  rmSync(root, {recursive: true});
}
