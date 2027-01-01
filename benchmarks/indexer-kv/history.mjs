// Exercise a writer's previous-document probes across multiple automatic flushes.
// Synthetic hash keys, with payload lengths and compression drawn from the Stats trace.
import assert from 'node:assert/strict';
import {mkdtempSync, rmSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {compactedRunSha256, fileSha256, sha256, verifyRows} from './checks.mjs';
import {readBlockValues} from './fixtures/network-blocks.mjs';

const addon = resolve(process.argv[2]);
const {LiveDatabase} = createRequire(import.meta.url)(addon);
const values = readBlockValues();
const keyAt = i => Buffer.from('d\0history\0' + sha256(String(i)));
const batchSize = 512;
const batches = Array.from({length: 256}, (_, batch) =>
  Array.from({length: batchSize}, (_, offset) => {
    const i = batch * batchSize + offset;
    return {key: keyAt(i), value: values[i % values.length]};
  }));
const buffer = Buffer.alloc(4096);
function measure() {
  const cpu = process.cpuUsage();
  const start = process.hrtime.bigint();
  return () => {
    const wall = Number(process.hrtime.bigint() - start) / 1e6;
    const {user, system} = process.cpuUsage(cpu);
    return {wall, cpu: (user + system) / 1000};
  };
}

const report = {addon: fileSha256(addon), batches: batches.length, batchSize, units: 'ms'};
function exerciseWriter(db) {
  const commits = {wall: 0, cpu: 0};
  const ingest = measure();
  for (const batch of batches) {
    for (const {key} of batch) assert.equal(db.getInto(key, buffer), null);
    const commit = measure();
    db.commit(batch);
    const {wall, cpu} = commit();
    commits.wall += wall;
    commits.cpu += cpu;
  }
  report.readThenCommit = ingest();
  report.commits = commits;
  assert.equal(db.durableSequence(), BigInt(batches.length));
  // Mix hot and cold pieces. Check exact values, including older levels.
  const misses = Array.from({length: 8192}, (_, i) => keyAt(-1 - i));
  const hits = misses.map((_, i) => batches[i % batches.length][Math.floor(i / batches.length)]);
  const absent = measure();
  for (const key of misses) assert.equal(db.getInto(key, buffer), null);
  report.absent = absent();
  const present = measure();
  for (const {key, value} of hits) {
    assert.equal(db.getInto(key, buffer), value.length);
    assert(buffer.subarray(0, value.length).equals(value));
  }
  report.present = present();
  const compact = measure();
  db.checkpoint();
  report.checkpoint = compact();
}

const dir = mkdtempSync(join(tmpdir(), 'kasumi-history-'));
try {
  const db = LiveDatabase.create(dir);
  try {
    exerciseWriter(db);
  } finally {
    db.close();
  }
  report.runSha256 = compactedRunSha256(dir);
  const reopened = LiveDatabase.open(dir);
  try {
    assert.equal(reopened.sequence(), BigInt(batches.length));
    const expected = batches.flat().sort((a, b) => Buffer.compare(a.key, b.key));
    report.verified = verifyRows(reopened, expected);
  } finally {
    reopened.close();
  }
  console.log(JSON.stringify(report));
} finally {
  rmSync(dir, {recursive: true});
}
