// Materialize the exact puts, deletes and final rows for the native RocksDB control.
import fs from 'node:fs';
import path from 'node:path';

function u32(value) {
  const buffer = Buffer.alloc(4);
  buffer.writeUInt32BE(value);
  return buffer;
}

export function prepareNativeInput(blocks, orderedRows, directory) {
  const batchFile = path.join(directory, 'rocks-live-batches.bin');
  const rowsFile = path.join(directory, 'rocks-live-rows.bin');
  const encoded = [];
  const put = Buffer.from('P'), del = Buffer.from('D');
  const field = bytes => encoded.push(u32(bytes.length), bytes);
  for (const {ops} of blocks) {
    encoded.push(u32(ops.length));
    for (const [action, hexKey, hexValue] of ops) {
      encoded.push(action === 'put' ? put : del);
      field(Buffer.from(hexKey, 'hex'));
      if (action === 'put') field(Buffer.from(hexValue, 'hex'));
    }
  }
  fs.writeFileSync(batchFile, Buffer.concat(encoded), {flag:'wx'});
  encoded.length = 0;
  for (const {key, value} of orderedRows) {
    field(key);
    field(value);
  }
  fs.writeFileSync(rowsFile, Buffer.concat(encoded), {flag:'wx'});
  return {rows:rowsFile, batches:batchFile};
}
