// Read-only scan throughput and point-read latency: Kasumi's ReadOnlyLiveDatabase
// without and with its point-read cache, a writable LiveDatabase handle on the same
// directory, and RocksDB opened read-only with the indexer's block cache.
//
// node read-only-node.mjs ADDON ROCKSDB_JS_PACKAGE WORKDIR [ROWS] [ROUNDS] > result.json
//
// Environment: READ_ONLY_POINTS (200000 timed point reads), READ_ONLY_WARMUP (300000
// untimed point reads first), READ_ONLY_SCANS (3 timed
// full scans per scan kind), ROCKS_BLOCK_CACHE_MB (512, the indexer's default) and
// KASUMI_CACHE_MB (512, the read-only handle's cacheBytes). Use four rounds so that
// every handle kind runs in every position.
//
// WORKDIR must not exist. The script builds both databases there from the same
// generated rows, then runs every read in a fresh process per handle and round,
// rotating the order. It removes WORKDIR at the end unless KEEP_WORKDIR=1; with
// READ_ONLY_REUSE=1 an existing build is read again and its directory is always preserved.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(import.meta.url);
const now = process.hrtime.bigint;
const elapsed = (start) => Number(now() - start);
const POINTS = Number(process.env.READ_ONLY_POINTS ?? 200_000);
const WARMUP = Number(process.env.READ_ONLY_WARMUP ?? 300_000);
const SCANS = Number(process.env.READ_ONLY_SCANS ?? 3);
const ROCKS_CACHE_MB = Number(process.env.ROCKS_BLOCK_CACHE_MB ?? 512);
const KASUMI_CACHE_MB = Number(process.env.KASUMI_CACHE_MB ?? 512);
const PAGE = 4096;

// ---- Deterministic indexer-shaped rows ----
// 60% documents ('d\0collection\0id', 100..1500-byte values, about 40% of each
// value is repeated field structure) and 40% index entries ('x\0...', values
// of at most 16 bytes). Row i is a pure function of i, so every process
// regenerates the same keys and values without a fixture.
const POOL = (() => {
  const pool = Buffer.alloc(16 << 20);
  let s = 0x9e3779b9;
  for (let i = 0; i < pool.length; i += 4) {
    s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0;
    pool.writeUInt32LE(s, i);
  }
  return pool;
})();
const COLLECTIONS = ['accounts', 'assets', 'historyElements', 'networkSnapshots', 'poolXYKs'];
const FIELDS = Buffer.from('\x8a\xa2id\xa9blockHeight\xa9timestamp\xa6amount\xa5price\xa6volume\xa7address');
const mix = (i) => Math.imul(i ^ (i >>> 15), 0x2c1b3c6d) >>> 0;

function row(i) {
  const h = mix(i + 1);
  const collection = COLLECTIONS[i % COLLECTIONS.length];
  const id = h.toString(16).padStart(8, '0') + i.toString(36);
  if (i % 5 < 3) {
    const length = 100 + (mix(h) % 1400);
    const value = Buffer.alloc(length);
    const structured = Math.floor(length * 0.4);
    for (let at = 0; at < structured; at += FIELDS.length) FIELDS.copy(value, at, 0, Math.min(FIELDS.length, structured - at));
    POOL.copy(value, structured, h % (POOL.length - length), (h % (POOL.length - length)) + length - structured);
    return { key: Buffer.from(`d\0${collection}\0${id}`), value };
  }
  const stamp = Buffer.alloc(8);
  stamp.writeBigUInt64BE(BigInt(1_700_000_000_000 + (h % 100_000_000)));
  const key = Buffer.concat([Buffer.from(`x\0${collection}\0timestamp\0`), stamp, Buffer.from(`\0${id}`)]);
  return { key, value: POOL.subarray(h % 1024, (h % 1024) + (h % 17)) };
}

function footprint(directory) {
  let allocated = 0;
  let apparent = 0;
  let files = 0;
  for (const name of fs.readdirSync(directory, { recursive: true })) {
    const stat = fs.lstatSync(path.join(directory, name));
    if (!stat.isFile()) continue;
    allocated += stat.blocks * 512;
    apparent += stat.size;
    files++;
  }
  return { allocated, apparent, files };
}

function timings(samples) {
  const ordered = Float64Array.from(samples).sort();
  const rank = (q) => ordered[Math.ceil(ordered.length * q) - 1];
  return {
    count: ordered.length,
    mean_ns: Math.round(ordered.reduce((sum, x) => sum + x, 0) / ordered.length),
    p50_ns: rank(0.5), p95_ns: rank(0.95), p99_ns: rank(0.99), max_ns: ordered.at(-1),
  };
}

function rocks(packageRoot) {
  const pkg = JSON.parse(fs.readFileSync(path.join(packageRoot, 'package.json'), 'utf8'));
  assert.equal(pkg.name, '@harperfast/rocksdb-js');
  const { RocksDatabase } = createRequire(import.meta.url)(packageRoot);
  RocksDatabase.config({ blockCacheSize: ROCKS_CACHE_MB << 20 });
  return { RocksDatabase, version: pkg.version, rocksdb: pkg.rocksdb?.version };
}

const rocksOptions = { encoding: 'binary', keyEncoding: 'binary' };

// ---- Build phase: identical rows into both engines, each fully compacted ----
function build(addon, packageRoot, workdir, rows) {
  const { LiveDatabase } = createRequire(import.meta.url)(addon);
  const { RocksDatabase } = rocks(packageRoot);
  const report = { rows };
  const digest = createHash('sha256');
  let logical = 0;
  let start = now();
  const kasumi = LiveDatabase.create(path.join(workdir, 'kasumi'));
  try {
    for (let first = 0; first < rows; first += 2048) {
      const batch = [];
      for (let i = first; i < Math.min(rows, first + 2048); i++) batch.push(row(i));
      kasumi.commit(batch);
    }
    kasumi.checkpoint();
  } finally { kasumi.close(); }
  report.kasumi_build_ns = elapsed(start);
  start = now();
  fs.mkdirSync(path.join(workdir, 'rocksdb'), { mode: 0o700 });
  const db = RocksDatabase.open(path.join(workdir, 'rocksdb'), rocksOptions);
  try {
    for (let first = 0; first < rows; first += 1024) {
      db.transactionSync((tx) => {
        for (let i = first; i < Math.min(rows, first + 1024); i++) {
          const { key, value } = row(i);
          tx.putSync(key, value);
        }
      });
    }
    db.flushSync();
    db.compactSync();
  } finally { db.close(); }
  report.rocksdb_build_ns = elapsed(start);
  // The expected ordered state digest, independent of either engine.
  const keys = [];
  for (let i = 0; i < rows; i++) keys.push(i);
  const all = keys.map((i) => row(i)).sort((a, b) => Buffer.compare(a.key, b.key));
  for (const { key, value } of all) {
    logical += key.length + value.length;
    for (const field of [key, value]) {
      const length = Buffer.alloc(4);
      length.writeUInt32BE(field.length);
      digest.update(length).update(field);
    }
  }
  report.logical_bytes = logical;
  report.state_sha256 = digest.digest('hex');
  report.kasumi_footprint = footprint(path.join(workdir, 'kasumi'));
  report.rocksdb_footprint = footprint(path.join(workdir, 'rocksdb'));
  return report;
}

// ---- Read phase: one handle kind in a fresh process ----
function scanKasumiPacked(db, verify = false) {
  const digest = verify ? createHash('sha256') : null;
  let rows = 0;
  let bytes = 0;
  let start;
  for (;;) {
    const page = db.rangePacked({ limit: PAGE, start, startExclusive: start !== undefined });
    let at = 0;
    let count = 0;
    let lastKey;
    while (at < page.length) {
      const keyLength = page.readUInt32BE(at);
      lastKey = page.subarray(at + 4, at + 4 + keyLength);
      at += 4 + keyLength;
      const valueLength = page.readUInt32BE(at);
      at += 4 + valueLength;
      bytes += keyLength + valueLength;
      count++;
    }
    digest?.update(page);
    rows += count;
    if (count < PAGE) return { rows, bytes, digest: digest?.digest('hex') };
    start = lastKey;
  }
}

function scanKasumiRows(db) {
  let rows = 0;
  let bytes = 0;
  let start;
  for (;;) {
    const page = db.range({ limit: PAGE, start, startExclusive: start !== undefined });
    for (const { key, value } of page) bytes += key.length + value.length;
    rows += page.length;
    if (page.length < PAGE) return { rows, bytes };
    start = page.at(-1).key;
  }
}

function scanRocks(db) {
  const digest = createHash('sha256');
  let rows = 0;
  let bytes = 0;
  for (const { key, value } of db.getRange()) {
    for (const field of [key, value]) {
      const length = Buffer.alloc(4);
      length.writeUInt32BE(field.length);
      digest.update(length).update(field);
    }
    bytes += key.length + value.length;
    rows++;
  }
  return { rows, bytes, digest: digest.digest('hex') };
}

function scanRocksPlain(db) {
  let rows = 0;
  let bytes = 0;
  for (const { key, value } of db.getRange()) {
    bytes += key.length + value.length;
    rows++;
  }
  return { rows, bytes };
}

function read(kind, addon, packageRoot, workdir, rows, expected) {
  const report = { kind, pid: process.pid, loadavg_start: os.loadavg() };
  let start = now();
  let db;
  let get;
  let scans;
  if (kind === 'rocksdb-readonly') {
    const { RocksDatabase } = rocks(packageRoot);
    db = RocksDatabase.open(path.join(workdir, 'rocksdb'), { ...rocksOptions, readOnly: true });
    get = (key) => db.getSync(key);
    scans = { rows_objects: scanRocksPlain };
    report.block_cache_mb = ROCKS_CACHE_MB;
  } else {
    const { LiveDatabase, ReadOnlyLiveDatabase } = createRequire(import.meta.url)(addon);
    if (kind === 'kasumi-writable') db = LiveDatabase.open(path.join(workdir, 'kasumi'));
    else {
      const cacheBytes = kind === 'kasumi-readonly-cache' ? KASUMI_CACHE_MB * 2 ** 20 : 0;
      db = ReadOnlyLiveDatabase.open(path.join(workdir, 'kasumi'), { cacheBytes });
      report.cache_bytes = cacheBytes;
    }
    get = (key) => db.get(key);
    scans = { packed: scanKasumiPacked, rows_objects: scanKasumiRows };
  }
  report.open_ns = elapsed(start);
  try {
    // The first, verified scan also warms the OS page cache for this handle.
    start = now();
    // Packed pages are exactly the length-framed rows the digest covers.
    const first = kind === 'rocksdb-readonly' ? scanRocks(db) : scanKasumiPacked(db, true);
    report.first_scan_ns = elapsed(start);
    assert.equal(first.rows, rows);
    assert.equal(first.digest, expected);
    report.scans = {};
    for (const [name, scan] of Object.entries(scans)) {
      const samples = [];
      let result;
      for (let n = 0; n < SCANS; n++) {
        start = now();
        result = scan(db);
        samples.push(elapsed(start));
        assert.equal(result.rows, rows);
      }
      const best = Math.min(...samples);
      report.scans[name] = {
        samples_ns: samples, rows: result.rows, bytes: result.bytes,
        median_rows_per_s: Math.round(result.rows / (samples.slice().sort((a, b) => a - b)[samples.length >> 1] / 1e9)),
        best_rows_per_s: Math.round(result.rows / (best / 1e9)),
        median_mib_per_s: +(result.bytes / 2 ** 20 / (samples.slice().sort((a, b) => a - b)[samples.length >> 1] / 1e9)).toFixed(1),
      };
    }
    // Uniform point reads of present keys, plus 10% absent keys, after a warm-up.
    let state = 0x1234567;
    const pick = () => { state ^= state << 13; state >>>= 0; state ^= state >>> 17; state ^= state << 5; state >>>= 0; return state; };
    const keys = [];
    const values = [];
    for (let n = 0; n < POINTS; n++) {
      if (n % 10 === 9) { keys.push(Buffer.from(`d\0accounts\0absent-${n}`)); values.push(null); continue; }
      const { key, value } = row(pick() % rows);
      keys.push(key);
      values.push(value);
    }
    // A long warm-up: a read-only service serves for hours, so its steady
    // state is what counts. The keys are drawn like the timed ones.
    for (let n = 0; n < WARMUP; n++) get(row(pick() % rows).key);
    const samples = new Float64Array(POINTS);
    let checked = 0;
    for (let n = 0; n < POINTS; n++) {
      const t = now();
      const value = get(keys[n]);
      samples[n] = Number(now() - t);
      if (values[n] === null) assert.equal(value ?? null, null);
      else if (n % 97 === 0) { assert(value.equals(values[n])); checked++; }
      else assert.equal(value.length, values[n].length);
    }
    report.points = { ...timings(samples), value_checks: checked, absent_fraction: 0.1 };
  } finally {
    start = now();
    db.close();
    report.close_ns = elapsed(start);
  }
  report.max_rss_bytes = process.resourceUsage().maxRSS * 1024;
  report.loadavg_end = os.loadavg();
  return report;
}

const [phase, ...args] = process.argv.slice(2);
if (phase === '--read') {
  const [kind, addon, packageRoot, workdir, rows, expected] = args;
  process.stdout.write(JSON.stringify(read(kind, addon, packageRoot, workdir, Number(rows), expected)));
} else {
  const [addonArg, packageArg, workdirArg, rowsArg = '1200000', roundsArg = '3'] = [phase, ...args];
  if (!addonArg || !packageArg || !workdirArg) {
    throw Error('usage: read-only-node.mjs ADDON ROCKSDB_JS_PACKAGE WORKDIR [ROWS] [ROUNDS]');
  }
  const addon = path.resolve(addonArg);
  const packageRoot = fs.realpathSync(packageArg);
  const workdir = path.resolve(workdirArg);
  const rows = Number(rowsArg);
  const rounds = Number(roundsArg);
  const reuse = process.env.READ_ONLY_REUSE === '1' && fs.existsSync(path.join(workdir, 'build.json'));
  const { version, rocksdb } = rocks(packageRoot);
  const result = {
    script_sha256: createHash('sha256').update(fs.readFileSync(script)).digest('hex'),
    addon_sha256: createHash('sha256').update(fs.readFileSync(addon)).digest('hex'),
    rocksdb_js: version, rocksdb,
    node: process.version, platform: `${os.platform()} ${os.release()} ${os.arch()}`,
    cpu: os.cpus()[0]?.model, cpus: os.cpus().length, memory_bytes: os.totalmem(),
    points: POINTS, warmup: WARMUP, scans_per_round: SCANS, page_rows: PAGE, rocksdb_block_cache_mb: ROCKS_CACHE_MB,
    kasumi_cache_mb: KASUMI_CACHE_MB,
    started: new Date().toISOString(),
  };
  if (!reuse) fs.mkdirSync(workdir, { mode: 0o700 });
  try {
    if (reuse) {
      result.build = JSON.parse(fs.readFileSync(path.join(workdir, 'build.json'), 'utf8'));
      assert.equal(result.build.rows, rows);
    } else {
      result.build = build(addon, packageRoot, workdir, rows);
      fs.writeFileSync(path.join(workdir, 'build.json'), JSON.stringify(result.build));
    }
    const kinds = ['kasumi-readonly', 'kasumi-readonly-cache', 'kasumi-writable', 'rocksdb-readonly'];
    result.rounds = [];
    for (let round = 0; round < rounds; round++) {
      const order = kinds.map((_, i) => kinds[(i + round) % kinds.length]);
      const reports = [];
      for (const kind of order) {
        const child = spawnSync(process.execPath, [script, '--read', kind, addon, packageRoot, workdir,
          String(rows), result.build.state_sha256], { encoding: 'utf8', maxBuffer: 64 << 20 });
        if (child.status !== 0) throw Error(`${kind} reader failed: ${child.stderr}`);
        reports.push(JSON.parse(child.stdout));
      }
      result.rounds.push({ order, reports });
      process.stderr.write(`round ${round + 1}/${rounds} done\n`);
    }
    // Medians across rounds for the summary.
    const median = (xs) => xs.slice().sort((a, b) => a - b)[xs.length >> 1];
    result.summary = Object.fromEntries(kinds.map((kind) => {
      const reports = result.rounds.map((r) => r.reports.find((x) => x.kind === kind));
      const scans = Object.fromEntries(Object.keys(reports[0].scans).map((name) => [name, {
        median_rows_per_s: median(reports.map((r) => r.scans[name].median_rows_per_s)),
        median_mib_per_s: median(reports.map((r) => r.scans[name].median_mib_per_s)),
      }]));
      return [kind, {
        open_ns: median(reports.map((r) => r.open_ns)),
        scans,
        point_p50_ns: median(reports.map((r) => r.points.p50_ns)),
        point_p95_ns: median(reports.map((r) => r.points.p95_ns)),
        point_p99_ns: median(reports.map((r) => r.points.p99_ns)),
        point_mean_ns: median(reports.map((r) => r.points.mean_ns)),
        max_rss_bytes: median(reports.map((r) => r.max_rss_bytes)),
      }];
    }));
    result.finished = new Date().toISOString();
  } finally {
    if (!reuse && process.env.KEEP_WORKDIR !== '1') fs.rmSync(workdir, { recursive: true, force: true });
  }
  process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
}
