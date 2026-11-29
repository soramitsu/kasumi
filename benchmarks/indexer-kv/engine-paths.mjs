// Kasumi against RocksDB on the storage paths the indexer's own benchmark found
// slower: per-block writes at two stated durability levels, explicit
// maintenance, and full and partial scans, through the indexer's storage
// adapter and the RocksDB binding it replaced, on the real BLOCK fixture.
//
// node engine-paths.mjs --addon ADDON --rocks ROCKSDB_JS_PACKAGE --adapter KASUMI_STORAGE_JS
//   --work DIRECTORY [--scale 1] [--rounds 1] [--scans 8] [--warmup 2] [--interval-ms 1000]
//
// KASUMI_STORAGE_JS is a built `dist/src/repository/kasumi-storage.js` of the
// indexer; its msgpackr and ordered-binary encode both engines' keys and values.
// Every phase runs in a fresh child process on fresh databases. Reports one JSON
// document on stdout.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import {createRequire} from 'node:module';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {gunzipSync} from 'node:zlib';

const SELF = fileURLToPath(import.meta.url);
const FIXTURE = new URL('./fixtures/network-blocks-28280001-28284096.jsonl.gz', import.meta.url);
const FIXTURE_SHA256 = '7dc977b532aafb42ae07c4c9aa006cc56bb90ae04110f66daef4ea7e342b43dd';
const now = process.hrtime.bigint;
const cpu = () => { const u = process.threadCpuUsage(); return (u.user + u.system) * 1000; };
// The indexer's HIGH_KEY: above every key part it writes.
const HIGH_KEY = Buffer.from([0xff]);
const sha = data => createHash('sha256').update(data).digest('hex');

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i += 2) {
    assert(argv[i].startsWith('--'), `unexpected argument ${argv[i]}`);
    out[argv[i].slice(2)] = argv[i + 1];
  }
  return out;
}

function stats(samples) {
  const s = [...samples].sort((a, b) => a - b);
  const q = p => s[Math.min(s.length - 1, Math.max(0, Math.ceil(s.length * p) - 1))];
  return {n: s.length, median: q(0.5), p95: q(0.95), p99: q(0.99), min: s[0], max: s.at(-1),
    sum: s.reduce((a, b) => a + b, 0)};
}

function footprint(directory) {
  let allocated = 0, apparent = 0;
  for (const name of fs.readdirSync(directory, {recursive: true})) {
    const stat = fs.lstatSync(path.join(directory, name));
    if (stat.isFile()) { allocated += stat.blocks * 512; apparent += stat.size; }
  }
  return {allocated, apparent};
}

// ------------------------------------------------------------------ inputs

async function load(spec) {
  const adapter = await import(pathToFileURL(spec.adapter));
  const dep = createRequire(spec.adapter);
  const {fromBufferKey, toBufferKey} = dep('ordered-binary');
  const {unpack} = dep('msgpackr');
  const raw = gunzipSync(fs.readFileSync(FIXTURE));
  assert.equal(sha(raw), FIXTURE_SHA256);
  const base = raw.toString('utf8').trimEnd().split('\n').map(line => JSON.parse(line).ops);
  assert.equal(base.length, 4096);
  const blocks = base.map(ops => ops.map(([op, key, value]) => {
    assert.equal(op, 'put');
    const parts = fromBufferKey(Buffer.from(key, 'hex'));
    return {key: parts, raw: Buffer.from(toBufferKey(parts)), value: unpack(Buffer.from(value, 'hex'))};
  }));
  return {adapter, blocks, fromBufferKey, unpack};
}

function rocks(spec) {
  const {RocksDatabase} = createRequire(SELF)(spec.rocks);
  RocksDatabase.config({blockCacheSize: 8 << 20, writeBufferManagerSize: 16 << 20,
    writeBufferManagerAllowStall: false, writeBufferManagerCostToCache: false});
  return RocksDatabase;
}

// The indexer's RocksRepository options, as deployed.
const openRocks = (RocksDatabase, directory) =>
  RocksDatabase.open(directory, {parallelismThreads: 1, verificationTable: true});

function kasumiBinding(spec, durability) {
  const binding = createRequire(SELF)(spec.addon);
  if (durability === 'commit') return binding;
  const options = {durability: 'interval', syncIntervalMs: Number(spec['interval-ms'] ?? 1000)};
  return {...binding, LiveDatabase: {
    open: directory => binding.LiveDatabase.open(directory, options),
    create: directory => binding.LiveDatabase.create(directory, undefined, undefined, options),
  }};
}

// ------------------------------------------------------------------ phases

async function write(spec, {blocks, adapter}) {
  const directory = spec.directory;
  const report = {engine: spec.engine, blocks: blocks.length};
  let db;
  let start = now();
  if (spec.engine === 'rocksdb') {
    db = openRocks(rocks(spec), directory);
  } else {
    const binding = kasumiBinding(spec, spec.engine === 'kasumi-commit' ? 'commit' : 'interval');
    binding.LiveDatabase.create(directory).close();
    db = adapter.KasumiStorage.openExisting(directory, binding);
  }
  report.open_ms = Number(now() - start) / 1e6;
  const latencies = new Float64Array(blocks.length);
  const cpuStart = cpu();
  const all = now();
  for (let i = 0; i < blocks.length; i++) {
    const ops = blocks[i];
    const t = now();
    await db.transaction(async view => { for (const {key, value} of ops) await view.put(key, value); });
    latencies[i] = Number(now() - t) / 1e6;
  }
  report.total_ms = Number(now() - all) / 1e6;
  report.cpu_ms = (cpu() - cpuStart) / 1e6;
  report.per_block_ms = stats(latencies);
  if (spec.engine !== 'rocksdb') report.sequence = String(db.sequence());
  report.footprint_open = footprint(directory);
  start = now();
  db.close();
  report.close_ms = Number(now() - start) / 1e6;
  report.footprint_closed = footprint(directory);
  return report;
}

async function maintain(spec, {adapter}) {
  const directory = spec.directory;
  const report = {engine: spec.engine};
  let start = now();
  if (spec.engine === 'rocksdb') {
    const db = openRocks(rocks(spec), directory);
    report.open_ms = Number(now() - start) / 1e6;
    start = now();
    db.flushSync();
    db.compactSync();
    report.maintenance_ms = Number(now() - start) / 1e6;
    start = now();
    db.close();
  } else {
    const interval = spec.engine === 'kasumi-interval';
    const binding = kasumiBinding(spec, interval ? 'interval' : 'commit');
    const db = binding.LiveDatabase.open(directory);
    report.open_ms = Number(now() - start) / 1e6;
    start = now();
    db.checkpoint();
    report.maintenance_ms = Number(now() - start) / 1e6;
    if (interval) {
      // Measure a full sync separately from the checkpoint.
      start = now();
      db.sync();
      report.sync_ms = Number(now() - start) / 1e6;
    }
    start = now();
    db.close();
  }
  report.close_ms = Number(now() - start) / 1e6;
  report.footprint = footprint(directory);
  void adapter;
  return report;
}

async function read(spec, {adapter, blocks, fromBufferKey}) {
  const binding = kasumiBinding(spec, 'commit');
  const kasumi = adapter.KasumiStorage.openExisting(spec.kasumi, binding);
  const rocksDb = openRocks(rocks(spec), spec.rocksdb);
  const engines = {kasumi, rocksdb: rocksDb};
  const digest = db => {
    const hash = createHash('sha256');
    let rows = 0;
    for (const {key, value} of db.getRange()) { hash.update(JSON.stringify([key, value])); rows++; }
    return {rows, sha256: hash.digest('hex')};
  };
  const expected = digest(rocksDb);
  assert.deepEqual(digest(kasumi), expected, 'both engines hold the same rows');
  const interval = adapter.KasumiStorage.openExisting(spec.interval, binding);
  try {
    assert.deepEqual(digest(interval), expected, 'interval writer reproduces RocksDB state');
  } finally {
    interval.close();
  }
  const heights = blocks.map(ops => ops[0].key[2]);
  // The indexer's rangeForPrefix, forward.
  const prefix = (parts, options = {}) => ({start: parts, end: [...parts, HIGH_KEY], inclusiveEnd: true, ...options});
  const workloads = {
    // inspectCurrentSnapshot(db => db.getRange()): every row, decoded.
    raw_scan: db => { let n = 0; for (const entry of db.getRange()) { n++; if (entry.value === undefined) throw Error('value'); } return n; },
    // list('networkSnapshots'): one collection's documents.
    collection_scan: db => { let n = 0; for (const _ of db.getRange(prefix(['d', 'networkSnapshots']))) n++; return n; },
    // An index page and the documents it names, as the block queries read them.
    index_join: db => {
      let n = 0;
      for (const {key} of db.getRange(prefix(['x', 'networkSnapshots', 'y-b', 'BLOCK'], {values: false, limit: 512}))) {
        const id = key.at(-1);
        if (db.getSync(['d', 'networkSnapshots', id]) === undefined) throw Error('missing document');
        n++;
      }
      return n;
    },
    // Uniform document reads.
    point_reads: db => {
      let state = 0x12345;
      for (let i = 0; i < 4096; i++) {
        state ^= state << 13; state >>>= 0; state ^= state >>> 17; state ^= state << 5; state >>>= 0;
        if (db.getSync(['d', 'networkSnapshots', heights[state % heights.length]]) === undefined) throw Error('missing');
      }
      return 4096;
    },
  };
  const report = {rows: expected.rows, digest: expected.sha256, workloads: {}};
  const scans = Number(spec.scans ?? 8), warmup = Number(spec.warmup ?? 2);
  for (const [name, run] of Object.entries(workloads)) {
    const samples = {kasumi: {wall: [], cpu: []}, rocksdb: {wall: [], cpu: []}};
    for (let i = 0; i < warmup + scans; i++) {
      // Alternate which engine goes first.
      const order = i % 2 ? ['rocksdb', 'kasumi'] : ['kasumi', 'rocksdb'];
      for (const engine of order) {
        const c = cpu(), t = now();
        const rows = run(engines[engine]);
        const wall = Number(now() - t) / 1e6, used = (cpu() - c) / 1e6;
        assert(rows > 0);
        if (i >= warmup) { samples[engine].wall.push(wall); samples[engine].cpu.push(used); }
      }
    }
    report.workloads[name] = Object.fromEntries(Object.entries(samples).map(([engine, s]) =>
      [engine, {wall_ms: stats(s.wall), cpu_ms: stats(s.cpu)}]));
  }
  void fromBufferKey;
  kasumi.close();
  rocksDb.close();
  return report;
}

// ------------------------------------------------------------------ driver

async function child(phase, specFile) {
  const spec = JSON.parse(fs.readFileSync(specFile, 'utf8'));
  const inputs = await load(spec);
  const result = await {write, maintain, read}[phase](spec, inputs);
  result.loadavg = os.loadavg();
  process.stdout.write(JSON.stringify(result));
}

function run(phase, spec) {
  const file = path.join(spec.work, `spec-${process.pid}-${Math.random().toString(36).slice(2)}.json`);
  fs.writeFileSync(file, JSON.stringify(spec), {flag: 'wx'});
  const out = spawnSync(process.execPath, [SELF, '--child', phase, '--spec', file],
    {encoding: 'utf8', maxBuffer: 1 << 30, stdio: ['ignore', 'pipe', 'inherit']});
  fs.rmSync(file);
  if (out.status !== 0) throw Error(`${phase} child failed: ${out.status}`);
  return JSON.parse(out.stdout);
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.child) return child(args.child, args.spec);
  for (const name of ['addon', 'rocks', 'adapter', 'work']) assert(args[name], `--${name} is required`);
  assert.equal(Number(args.scale ?? 1), 1, 'only --scale 1 has verified document values and counters');
  const work = fs.mkdtempSync(path.join(path.resolve(args.work), 'engine-paths-'));
  const spec = {addon: path.resolve(args.addon), rocks: fs.realpathSync(args.rocks), adapter: fs.realpathSync(args.adapter),
    work, scale: Number(args.scale ?? 1), scans: args.scans, warmup: args.warmup, 'interval-ms': args['interval-ms']};
  const result = {
    script_sha256: sha(fs.readFileSync(SELF)), addon_sha256: sha(fs.readFileSync(spec.addon)),
    node: process.version, platform: `${os.platform()} ${os.arch()} ${os.release()}`, cpus: os.cpus()[0]?.model,
    rocksdb_js: JSON.parse(fs.readFileSync(path.join(spec.rocks, 'package.json'))).version,
    scale: spec.scale, interval_ms: Number(args['interval-ms'] ?? 1000), rounds: [],
  };
  const rounds = Number(args.rounds ?? 1);
  try {
    for (let round = 0; round < rounds; round++) {
      const dir = name => path.join(work, `${round}-${name}`);
      const writes = {};
      // Rotate the order so that no engine always runs first.
      const engines = ['kasumi-commit', 'kasumi-interval', 'rocksdb'];
      for (const engine of [...engines.slice(round % 3), ...engines.slice(0, round % 3)]) {
        writes[engine] = run('write', {...spec, engine, directory: dir(engine)});
        process.stderr.write(`round ${round + 1} write ${engine}: ${writes[engine].total_ms.toFixed(0)} ms\n`);
      }
      const readSpec = {...spec, kasumi: dir('kasumi-commit'), interval: dir('kasumi-interval'), rocksdb: dir('rocksdb')};
      const reads = run('read', readSpec);
      const maintenance = {
        kasumi: run('maintain', {...spec, engine: 'kasumi', directory: dir('kasumi-commit')}),
        'kasumi-interval': run('maintain', {...spec, engine: 'kasumi-interval', directory: dir('kasumi-interval')}),
        rocksdb: run('maintain', {...spec, engine: 'rocksdb', directory: dir('rocksdb')}),
      };
      const after = run('read', readSpec);
      assert.equal(after.digest, reads.digest, 'maintenance preserves the verified state');
      result.rounds.push({writes, reads, maintenance, reads_after_maintenance: after});
      process.stderr.write(`round ${round + 1} done\n`);
    }
  } finally {
    fs.rmSync(work, {recursive: true, force: true});
  }
  process.stdout.write(JSON.stringify(result, null, 1) + '\n');
}

await main();
