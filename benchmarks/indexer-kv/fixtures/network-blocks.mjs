import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {sha256} from '../checks.mjs';

const fixture = new URL('./network-blocks-28280001-28284096.jsonl.gz', import.meta.url);
export const TRACE_SHA256 = '7dc977b532aafb42ae07c4c9aa006cc56bb90ae04110f66daef4ea7e342b43dd';
export const BLOCK_COUNT = 4096;

export function readBlockOps(count = BLOCK_COUNT) {
  const raw = gunzipSync(readFileSync(fixture));
  assert.equal(sha256(raw), TRACE_SHA256);
  const lines = raw.toString('utf8').trimEnd().split('\n');
  assert.equal(lines.length, BLOCK_COUNT);
  return lines.slice(0, count).map(line => JSON.parse(line).ops);
}

export function readBlockBatches(count) {
  return readBlockOps(count).map(ops => ops.map(([action, key, value]) => {
    assert.equal(action, 'put');
    return {key: Buffer.from(key, 'hex'), value: Buffer.from(value, 'hex')};
  }));
}

// Synthetic history workloads only need the primary document from each block.
export function readBlockValues() {
  return readBlockOps().map(ops => Buffer.from(ops[0][2], 'hex'));
}
