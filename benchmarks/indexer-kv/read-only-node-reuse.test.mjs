// read-only-node.mjs must never delete a directory it was asked to reuse, and
// must remove a directory it created itself.
//
// KASUMI_LIVE_ADDON=/abs/kasumi_live_node.node ROCKSDB_JS=/abs/node_modules/@harperfast/rocksdb-js \
//   node --test benchmarks/indexer-kv/read-only-node-reuse.test.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./read-only-node.mjs', import.meta.url));
const addon = process.env.KASUMI_LIVE_ADDON;
const rocks = process.env.ROCKSDB_JS;
const skip = addon && rocks ? false : 'set KASUMI_LIVE_ADDON and ROCKSDB_JS';
const ROWS = '2000';
const small = { READ_ONLY_POINTS: '200', READ_ONLY_WARMUP: '200', READ_ONLY_SCANS: '1' };

function run(workdir, env) {
  return spawnSync(process.execPath, [script, addon, rocks, workdir, ROWS, '1'], {
    encoding: 'utf8',
    env: { ...process.env, READ_ONLY_REUSE: '', KEEP_WORKDIR: '', ...small, ...env },
  });
}

function scratch(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'read-only-reuse-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  return root;
}

test('a directory the script creates is removed, and one kept with KEEP_WORKDIR is reusable', { skip }, (t) => {
  const root = scratch(t);
  const fresh = path.join(root, 'fresh');
  const created = run(fresh, {});
  assert.equal(created.status, 0, created.stderr);
  // Keep the generated workload compatible with existing read-only builds.
  const { build } = JSON.parse(created.stdout);
  assert.equal(build.logical_bytes, 1_031_083);
  assert.equal(build.state_sha256, '6bcf366385e0f7a3a1f6b6b1a872b320d432f472bb21793a3c62fbc236200889');
  assert.equal(fs.existsSync(fresh), false, 'a fresh work directory was left behind');

  const kept = path.join(root, 'kept');
  const built = run(kept, { KEEP_WORKDIR: '1' });
  assert.equal(built.status, 0, built.stderr);
  assert.ok(fs.existsSync(path.join(kept, 'build.json')));
  fs.writeFileSync(path.join(kept, 'sentinel'), 'keep me');
  const reused = run(kept, { READ_ONLY_REUSE: '1' });
  assert.equal(reused.status, 0, reused.stderr);
  assert.equal(JSON.parse(reused.stdout).build.rows, Number(ROWS));
  assert.equal(fs.readFileSync(path.join(kept, 'sentinel'), 'utf8'), 'keep me', 'successful reuse deleted the directory');
});

test('a reused directory survives an invalid manifest, a row-count mismatch and a failed reader', { skip }, (t) => {
  const root = scratch(t);
  const cases = {
    'invalid build.json': (dir) => fs.writeFileSync(path.join(dir, 'build.json'), '{not json'),
    'row-count mismatch': (dir) => fs.writeFileSync(path.join(dir, 'build.json'), JSON.stringify({ rows: 7 })),
    // A well-formed manifest whose databases are missing: every reader fails.
    'failed reader': (dir) => fs.writeFileSync(path.join(dir, 'build.json'),
      JSON.stringify({ rows: Number(ROWS), state_sha256: '00'.repeat(32) })),
  };
  for (const [name, prepare] of Object.entries(cases)) {
    const dir = path.join(root, name.replaceAll(' ', '-'));
    fs.mkdirSync(dir);
    prepare(dir);
    fs.writeFileSync(path.join(dir, 'sentinel'), name);
    const result = run(dir, { READ_ONLY_REUSE: '1' });
    assert.notEqual(result.status, 0, `${name}: the script succeeded`);
    assert.equal(fs.readFileSync(path.join(dir, 'sentinel'), 'utf8'), name, `${name}: the reused directory was deleted`);
  }
});
