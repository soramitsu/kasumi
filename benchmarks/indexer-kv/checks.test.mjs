import assert from 'node:assert/strict';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import test from 'node:test';
import {footprint, liveBounds, livePages, rowsAfterPuts, rowsSha256, sha256, verifyRows} from './checks.mjs';
import {readBlockBatches, readBlockValues} from './fixtures/network-blocks.mjs';
import {prepareNativeInput} from './native-live-input.mjs';

test('a trace prefix keeps both documents and only the latest counters', () => {
  const batches = readBlockBatches(2);
  const [first, second] = batches;
  assert.deepEqual(batches.map(batch => batch[0].value), readBlockValues().slice(0, 2));
  const expected = [...first.slice(0, 4), ...second].sort((a, b) => Buffer.compare(a.key, b.key));
  assert.deepEqual(rowsAfterPuts(batches), expected);
});

test('the state digest includes a big-endian length for each field, even an empty value', () => {
  const rows = [{key: Buffer.from([0, 255]), value: Buffer.alloc(0)}];
  assert.equal(rowsSha256(rows), sha256(Buffer.from('0000000200ff00000000', 'hex')));
});

test('native input preserves every operation and frames final rows like the state digest', t => {
  const root = mkdtempSync(join(tmpdir(), 'kasumi-trace-'));
  t.after(() => rmSync(root, {recursive: true}));
  const blocks = [{ops: [['put', 'ff', 'ba'], ['put', '00', 'ab']]},
    {ops: [['del', 'ff'], ['put', '00', '']]}];
  const rows = [{key: Buffer.from([0]), value: Buffer.alloc(0)}];
  const files = prepareNativeInput(blocks, rows.values(), root);
  assert.equal(readFileSync(files.batches, 'hex'),
    '00000002' + '50' + '00000001ff00000001ba' + '50' + '000000010000000001ab' +
    '00000002' + '44' + '00000001ff' + '50' + '000000010000000000');
  assert.equal(sha256(readFileSync(files.rows)), rowsSha256(rows));
  assert.throws(() => prepareNativeInput(blocks, rows, root), {code: 'EEXIST'});
});

test('footprints count nested files, separate SST bytes and never follow symlinks', t => {
  const root = mkdtempSync(join(tmpdir(), 'kasumi-footprint-'));
  t.after(() => rmSync(root, {recursive: true}));
  mkdirSync(join(root, 'data'));
  const sst = join(root, 'data', '1.sst'), log = join(root, 'db.log');
  writeFileSync(sst, 'abc');
  writeFileSync(log, 'xy');
  const allocated = statSync(sst).blocks * 512;
  const total = {allocated: allocated + statSync(log).blocks * 512, apparent: 5, files: 2};
  assert.deepEqual(footprint(root, {includeSst: true}),
    {...total, sst_allocated: allocated, sst_apparent: 3, sst_files: 1});
  symlinkSync(sst, join(root, 'alias.sst'));
  assert.throws(() => footprint(root), assert.AssertionError);
  assert.deepEqual(footprint(root, {ignoreNonFiles: true}), total);
});

test('live scans resume exclusively in either direction and respect the remaining limit', () => {
  const calls = [];
  const pages = [[1, 2], [3], [5, 4], [3]];
  const db = {range(options) {
    calls.push(options);
    return pages.shift().map(key => ({key}));
  }};
  const scan = options => [...livePages(db, liveBounds(options), 2)].flat().map(row => row.key);
  assert.deepEqual(scan({start:1, end:5, inclusiveEnd:true, limit:3}), [1, 2, 3]);
  assert.deepEqual(scan({start:5, end:1, reverse:true, limit:3}), [5, 4, 3]);
  assert.deepEqual(scan({limit:0}), []);
  const forward = {start:1, end:5, reverse:false, startExclusive:false, endInclusive:true};
  const reverse = {start:1, end:5, reverse:true, startExclusive:true, endInclusive:true};
  assert.deepEqual(calls, [
    {...forward, limit:2}, {...forward, start:2, startExclusive:true, limit:1},
    {...reverse, limit:2}, {...reverse, end:4, endInclusive:false, limit:1},
  ]);
});

test('reopened scans must match every page and end at the expected row', () => {
  const rows = Array.from({length: 1025}, (_, i) => ({key: Buffer.from([i >> 8, i & 255])}));
  const db = {range({start, startExclusive, limit}) {
    assert(startExclusive);
    const offset = start ? start.readUInt16BE() + 1 : 0;
    return rows.slice(offset, offset + limit);
  }};
  assert.equal(verifyRows(db, rows), rows.length);
  assert.throws(() => verifyRows(db, rows.slice(0, 1024)), assert.AssertionError);
  assert.throws(() => verifyRows(db, [...rows, {key: Buffer.from([4, 1])}]), assert.AssertionError);
});
