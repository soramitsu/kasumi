// node benchmarks/indexer-kv/adaptive-replay.mjs PREVIOUS CURRENT [BLOCKS]
// Compare acknowledgement policies for an already available backlog. This
// includes the effect of waiting for fewer durable commits. To compare the
// same policy, use KASUMI_MANUAL_GROUPS=1 for manual sizing on PREVIOUS.
// Alternate KASUMI_ADAPTIVE_FIRST=1 between fresh Node processes.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {gunzipSync} from 'node:zlib';

const load = createRequire(import.meta.url);
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const fixture = new URL('fixtures/network-blocks-28280001-28284096.jsonl.gz', import.meta.url);
const raw = gunzipSync(readFileSync(fixture));
assert.equal(sha256(raw), '7dc977b532aafb42ae07c4c9aa006cc56bb90ae04110f66daef4ea7e342b43dd');
const stats = raw.toString().trimEnd().split('\n').map(line => JSON.parse(line).ops.map(
  ([, k, v]) => ({key: Buffer.from(k, 'hex'), value: Buffer.from(v, 'hex')})));
const blocks = Number(process.argv[4] ?? stats.length);
assert(Number.isInteger(blocks) && blocks > 0 && blocks <= stats.length, 'expected 1–4096 blocks');
const previous = process.env.KASUMI_MANUAL_GROUPS === '1' ? 'manual' : 'fixed8';
const runs = [[previous, resolve(process.argv[2])], ['tryStage', resolve(process.argv[3])]];
if (process.env.KASUMI_ADAPTIVE_FIRST === '1') runs.reverse();
const budget = 512 << 10;
const charge = ops => ops.reduce((n, op) => n + 256 + op.key.length + op.value.length, 128);

function workload(bursty) {
  const plan = stats.slice(0, blocks).map(ops => ops.slice());
  // Short and long gaps between bursts exercise both admission limits.
  let bursts = 0;
  for (let at = 29; bursty && at < blocks; at += bursts % 2 ? 96 : 30) {
    for (let n = 0; n < 800; n++) {
      plan[at].push({key: Buffer.from(`synthetic\0${at}\0${n}`), value: stats[(at + n) % stats.length][0].value});
    }
    bursts++;
  }
  // Independently predict each greedy group, including its closing reason.
  const groups = [], limits = {bytes: 0, frames: 0, tail: 0};
  let bytes = 0, count = 0, window = 0;
  const sizes = plan.map(charge);
  for (const [i, size] of sizes.entries()) {
    window += size - (sizes[i - 8] ?? 0);
    assert(window <= budget, 'every eight consecutive blocks must fit');
    if (count === 64 || bytes + size > budget) {
      limits[count === 64 ? 'frames' : 'bytes']++;
      groups.push(count);
      count = bytes = 0;
    }
    count++;
    bytes += size;
  }
  limits[count === 64 ? 'frames' : 'tail']++;
  groups.push(count);
  const rows = new Map();
  for (const ops of plan) for (const op of ops) rows.set(op.key.toString('hex'), op);
  const expected = [...rows.values()].sort((a, b) => Buffer.compare(a.key, b.key));
  return {plan, groups, limits, bursts, expected};
}

function replay(db, policy, plan) {
  const buffer = Buffer.alloc(4096), sizes = [];
  let group, count = 0, bytes = 0, sequence = 0n;
  function commit() {
    const sequences = group.commit();
    assert.equal(sequences.length, count);
    for (const actual of sequences) assert.equal(actual, ++sequence);
    assert.equal(db.durableSequence(), sequence);
    sizes.push(count);
    count = bytes = 0;
  }
  const cpu = process.cpuUsage(), start = process.hrtime.bigint();
  for (const [i, ops] of plan.entries()) {
    if (!count) group = db.beginReplay();
    // The preceding document, indexes and three changing counters must
    // agree with the trace even when its frame is still unpublished.
    if (i) for (const {key, value} of stats[i - 1]) {
      const n = group.getInto(key, buffer);
      assert.equal(n, value.length);
      assert(buffer.subarray(0, n).equals(value));
    }
    assert.equal(group.getInto(ops[0].key, buffer), null);
    if (policy === 'tryStage') {
      if (!group.tryStage(ops)) {
        assert(count > 0, 'a single block must fit');
        commit();
        group = db.beginReplay();
        assert.equal(group.tryStage(ops), true);
      }
    } else {
      const size = policy === 'manual' ? charge(ops) : 0;
      if (bytes + size > budget) {
        commit();
        group = db.beginReplay();
      }
      group.stage(ops);
      bytes += size;
    }
    count++;
    if (count === (policy === 'fixed8' ? 8 : 64)) commit();
  }
  if (count) commit();
  const wall = Number(process.hrtime.bigint() - start) / 1e6;
  const {user, system} = process.cpuUsage(cpu);
  return {wall, cpu: (user + system) / 1000, sizes};
}

function run(policy, addon, {plan, groups, expected}) {
  const {LiveDatabase, ReadOnlyLiveDatabase} = load(addon);
  const root = mkdtempSync(join(tmpdir(), 'kasumi-adaptive-'));
  try {
    const path = join(root, 'db');
    const db = LiveDatabase.create(path);
    let result;
    try { result = replay(db, policy, plan); } finally { db.close(); }
    const {wall, cpu, sizes} = result;
    if (policy !== 'fixed8') assert.deepEqual(sizes, groups);
    else assert.equal(sizes.length, Math.ceil(blocks / 8));
    const view = ReadOnlyLiveDatabase.open(path);
    try {
      assert.equal(view.sequence(), BigInt(blocks));
      for (let i = 0; i <= expected.length; i += 1024) {
        const page = view.range({start: expected[i - 1]?.key, startExclusive: true, limit: 1024});
        assert.deepEqual(page, expected.slice(i, i + 1024));
      }
    } finally { view.close(); }
    return {policy, addon: sha256(readFileSync(addon)), wall, cpu, durableCommitCalls: sizes.length,
      maxGroup: Math.max(...sizes), verified: expected.length};
  } finally { rmSync(root, {recursive: true}); }
}

const report = {blocks, units: 'ms', comparison: previous === 'fixed8' ? 'policy change' : 'same policy'};
for (const name of ['stats', 'bursty']) {
  const data = workload(name === 'bursty');
  report[name] = {bursts: data.bursts, adaptiveLimits: data.limits,
    runs: runs.map(([policy, addon]) => run(policy, addon, data))};
}
console.log(JSON.stringify(report));
