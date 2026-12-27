import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {lstatSync, readdirSync, readFileSync} from 'node:fs';
import {join} from 'node:path';

export const sha256 = data => createHash('sha256').update(data).digest('hex');
export const fileSha256 = path => sha256(readFileSync(path));

export function driverHashes(...names) {
  return Object.fromEntries(names.map(name => [name, fileSha256(new URL(name, import.meta.url))]));
}

export function footprint(directory, {ignoreNonFiles = false, includeSst = false} = {}) {
  const total = {allocated: 0, apparent: 0, files: 0};
  if (includeSst) Object.assign(total, {sst_allocated: 0, sst_apparent: 0, sst_files: 0});
  for (const name of readdirSync(directory, {recursive: true})) {
    const stat = lstatSync(join(directory, name));
    if (!stat.isFile()) {
      assert(ignoreNonFiles || stat.isDirectory(), 'expected a regular file: ' + name);
      continue;
    }
    total.allocated += stat.blocks * 512;
    total.apparent += stat.size;
    total.files++;
    if (includeSst && name.endsWith('.sst')) {
      total.sst_allocated += stat.blocks * 512;
      total.sst_apparent += stat.size;
      total.sst_files++;
    }
  }
  return total;
}

// Match the native benchmarks' length-prefixed binary key/value format.
export function hashRow(hash, key, value) {
  for (const bytes of [key, value]) {
    const length = Buffer.alloc(4);
    length.writeUInt32BE(bytes.length);
    hash.update(length).update(bytes);
  }
}

export function rowsSha256(rows) {
  const hash = createHash('sha256');
  for (const {key, value} of rows) hashRow(hash, key, value);
  return hash.digest('hex');
}

export function compactedRunSha256(directory) {
  const runs = readdirSync(directory).filter(name => name.includes('-run-'));
  assert.equal(runs.length, 1);
  return fileSha256(join(directory, runs[0]));
}

// The last put wins for repeated keys such as the three snapshot counters.
export function rowsAfterPuts(batches) {
  const rows = new Map();
  for (const batch of batches) {
    for (const row of batch) rows.set(row.key.toString('hex'), row);
  }
  return [...rows.values()].sort((a, b) => Buffer.compare(a.key, b.key));
}

// RocksDB names bounds in traversal order. The live binding always takes lower then upper.
export function liveBounds({start, end, reverse = false, exclusiveStart = false, inclusiveEnd = false, limit} = {}) {
  return reverse
    ? {reverse, start:end, end:start, startExclusive:!inclusiveEnd, endInclusive:!exclusiveStart, limit}
    : {reverse, start, end, startExclusive:exclusiveStart, endInclusive:inclusiveEnd, limit};
}

// Resume strictly past the last key while keeping the opposite bound fixed.
export function* livePages(db, {limit = Infinity, ...bounds}, pageSize = 256) {
  while (limit > 0) {
    const count = Math.min(limit, pageSize);
    const page = db.range({...bounds, limit:count});
    yield page;
    if (page.length < count) return;
    limit -= count;
    const last = page.at(-1).key;
    if (bounds.reverse) { bounds.end = last; bounds.endInclusive = false; }
    else { bounds.start = last; bounds.startExclusive = true; }
  }
}

export function verifyRows(db, expected) {
  const limit = 1024;
  let start;
  for (let i = 0; i < expected.length; i += limit) {
    const page = db.range({start, startExclusive: true, limit});
    assert.deepEqual(page, expected.slice(i, i + limit));
    start = page.at(-1).key;
  }
  assert.deepEqual(db.range({start, startExclusive: true, limit: 1}), []);
  return expected.length;
}
