// A synthetic Pi-like block replay. Each block probes 7 new and 3 existing
// hash keys, the previous 7 inserts and 3 counters. One size groups the
// second writer. Repeat that size to compare two grouped implementations.
// node benchmarks/indexer-kv/block-writer.mjs ADDON [BLOCKS [OTHER_ADDON [GROUP_SIZE [FIRST_GROUP_SIZE]]]]
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {gunzipSync} from 'node:zlib';

const load = createRequire(import.meta.url);
const addons = [resolve(process.argv[2])];
if (process.argv[4]) addons.push(resolve(process.argv[4]));
const grouped = [process.argv[6] !== undefined, process.argv[5] !== undefined];
const groupSize = Number(process.argv[5] ?? 1);
assert(!grouped[1] || addons.length === 2, 'grouped replay requires a second addon');
assert(Number.isInteger(groupSize) && groupSize >= 1 && groupSize <= 64, 'expected a group size of 1–64');
assert(!grouped[0] || Number(process.argv[6]) === groupSize, 'both replay groups must have the same size');
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const fixture = new URL('fixtures/network-blocks-28280001-28284096.jsonl.gz', import.meta.url);
const raw = gunzipSync(readFileSync(fixture));
assert.equal(sha256(raw), '7dc977b532aafb42ae07c4c9aa006cc56bb90ae04110f66daef4ea7e342b43dd');
const stats = raw.toString().trimEnd().split('\n').map(line => JSON.parse(line).ops.map(
  ([, k, v]) => ({key: Buffer.from(k, 'hex'), value: Buffer.from(v, 'hex')})));
const blocks = Number(process.argv[3] ?? 128);
assert(Number.isInteger(blocks) && blocks >= 1 && blocks <= stats.length, 'expected 1–4096 blocks');

const batchSize = 512, seedRows = 256 * batchSize;
const keyAt = i => Buffer.from('d\0historyElements\0' + sha256(String(i)));
const rowAt = i => ({key: keyAt(i), value: stats[i % stats.length][0].value});
const seed = Array.from({length: seedRows}, (_, i) => rowAt(i));
const counters = stats[0].slice(-3).map(({key}) => ({key, value: Buffer.from([0])}));
let recent = [...seed.slice(-7), ...counters];
const plan = stats.slice(0, blocks).map((snapshot, i) => {
  const inserts = Array.from({length: 7}, (_, j) => rowAt(seedRows + i * 7 + j));
  const older = Array.from({length: 3}, (_, j) => seed[((i * 3 + j) * 7919) % seedRows]);
  const reads = [...inserts.map(({key}) => ({key})), ...older, ...recent];
  recent = [...inserts, ...snapshot.slice(-3)];
  return {reads, writes: [...inserts, ...snapshot], older};
});
// Reuse the same genuinely absent keys and final state on both sides of reopen.
const probes = plan.flatMap(({older}, i) => [
  ...Array.from({length: 7}, (_, j) => ({key: keyAt(-1 - i * 7 - j)})), ...older, ...recent,
]);
// Probe different missing keys in each phase so a repeated-key cache cannot
// explain a gain. Reserve the first 7 * blocks negative IDs for probes above.
const misses = offset => Array.from({length: 8192}, (_, i) => ({
  key: keyAt(-1 - blocks * 7 - offset - i),
}));
const learning = misses(0), warm = misses(learning.length);

function timed(fn, total = {wall: 0, cpu: 0}) {
  const cpu = process.cpuUsage(), start = process.hrtime.bigint();
  fn();
  total.wall += Number(process.hrtime.bigint() - start) / 1e6;
  const {user, system} = process.cpuUsage(cpu);
  total.cpu += (user + system) / 1000;
  return total;
}

const buffer = Buffer.alloc(4096);
function check(db, reads) {
  for (const {key, value} of reads) {
    const length = db.getInto(key, buffer);
    assert.equal(length, value?.length ?? null);
    if (value) assert(buffer.subarray(0, length).equals(value));
  }
}

function replayWindow({db, report, useGroup}, window, expected) {
  timed(() => {
    const view = useGroup ? db.beginReplay() : db;
    for (const [i, {reads, writes}] of window.entries()) {
      // Later blocks must see the previous inserts and counters before
      // the shared commit. Staging itself acknowledges nothing.
      timed(() => check(view, reads), report.reads);
      if (useGroup) {
        timed(() => assert.equal(view.stage(writes), undefined), report.staging);
      } else {
        timed(() => assert.equal(db.commit(writes), expected[i]), report.commits);
        report.durableCommitCalls++;
      }
    }
    if (useGroup) {
      timed(() => assert.deepEqual(view.commit(), expected), report.commits);
      report.durableCommitCalls++;
    }
  }, report.replay);
}

function verify(db) {
  const expected = new Map();
  for (const {key, value} of seed) expected.set(key.toString('hex'), value);
  for (const {writes} of plan) {
    for (const {key, value} of writes) expected.set(key.toString('hex'), value);
  }
  const count = expected.size;
  let start;
  for (;;) {
    const page = db.range({start, startExclusive: true, limit: 1024});
    for (const {key, value} of page) {
      const id = key.toString('hex');
      assert(value.equals(expected.get(id)));
      expected.delete(id);
    }
    if (page.length < 1024) break;
    start = page.at(-1).key;
  }
  assert.equal(expected.size, 0);
  return count;
}

const writers = [];
const root = mkdtempSync(join(tmpdir(), 'kasumi-block-writer-'));
try {
  for (const addon of addons) {
    const {LiveDatabase} = load(addon);
    const dir = join(root, String(writers.length));
    const useGroup = grouped[writers.length];
    const report = {addon: sha256(readFileSync(addon)), seedRows, batchSize, blocks, units: 'ms',
      useGroup, groupSize: useGroup ? groupSize : 1, durableCommitCalls: 0,
      seedCommits: {wall: 0, cpu: 0}, reads: {wall: 0, cpu: 0}, commits: {wall: 0, cpu: 0},
      replay: {wall: 0, cpu: 0}};
    if (useGroup) report.staging = {wall: 0, cpu: 0};
    writers.push({LiveDatabase, dir, report, useGroup, db: LiveDatabase.create(dir)});
  }
  // With two builds, interleave equal windows and alternate the first writer.
  // Each writer has its own WAL and waits for every durability barrier.
  const order = [...writers];
  let sequence = 0n;
  for (let i = 0; i < seed.length; i += batchSize) {
    const batch = seed.slice(i, i + batchSize);
    sequence++;
    for (const {db, report} of order) {
      timed(() => assert.equal(db.commit(batch), sequence), report.seedCommits);
    }
    order.reverse();
  }
  sequence++;
  for (const {db} of writers) assert.equal(db.commit(counters), sequence);
  for (let i = 0; i < blocks; i += groupSize) {
    const window = plan.slice(i, i + groupSize);
    const expected = window.map(() => ++sequence);
    for (const writer of order) replayWindow(writer, window, expected);
    order.reverse();
  }
  for (const writer of writers) {
    const {db, LiveDatabase, dir, report} = writer;
    assert.equal(report.durableCommitCalls, Math.ceil(blocks / report.groupSize));
    assert.equal(db.durableSequence(), sequence);
    // Sum the measured intervals only. The replay total also includes
    // opening each group, all reads and the per-block timing overhead.
    report.stageAndCommit = {
      wall: (report.staging?.wall ?? 0) + report.commits.wall,
      cpu: (report.staging?.cpu ?? 0) + report.commits.cpu,
    };
    report.beforeReopen = timed(() => check(db, probes));
    db.close();
    writer.db = LiveDatabase.open(dir);
    const reopened = writer.db;
    assert.equal(reopened.sequence(), sequence);
    report.afterReopen = timed(() => check(reopened, probes));
    report.learningMisses = timed(() => check(reopened, learning));
    report.warmMisses = timed(() => check(reopened, warm));
    check(reopened, probes);
    report.verified = verify(reopened);
  }
  const reports = writers.map(writer => writer.report);
  console.log(JSON.stringify(reports.length === 1 ? reports[0] : reports));
} finally {
  for (const {db} of writers) db.close();
  rmSync(root, {recursive: true});
}
