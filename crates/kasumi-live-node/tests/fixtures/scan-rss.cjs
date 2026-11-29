// Invoked by live.mjs for one combination of page encoding and scan direction.
const { createHash } = require('node:crypto');
const [addon, directory, method, direction] = process.argv.slice(2);
const { ReadOnlyLiveDatabase } = require(addon);
const db = ReadOnlyLiveDatabase.open(directory);
const reverse = direction === 'true';
const length = Buffer.alloc(4);

function hashPage(hash, page) {
  if (Buffer.isBuffer(page)) {
    hash.update(page);
    return;
  }
  for (const { key, value } of page) {
    for (const field of [key, value]) {
      length.writeUInt32BE(field.length);
      hash.update(length).update(field);
    }
  }
}

function scan() {
  const hash = createHash('sha256');
  // Sixteen adjacent eight-key ranges cover the fixture. Using known bounds
  // lets every page become unreachable before the next synchronous call.
  for (let i = 0; i < 16; i++) {
    const first = (reverse ? 15 - i : i) * 8;
    hashPage(hash, db[method]({
      start: Buffer.from([first]), end: Buffer.from([first + 8]), limit: 8, reverse,
    }));
  }
  return hash.digest('hex');
}

const beforeKiB = process.resourceUsage().maxRSS;
const passes = [scan(), scan(), scan()];
const afterKiB = process.resourceUsage().maxRSS;
// Sample memory before retaining a page specifically to check its lifetime.
const retained = db[method]({ limit: 1, reverse });
db.close();
const hash = createHash('sha256');
hashPage(hash, retained);
console.log(JSON.stringify({ passes, afterClose: hash.digest('hex'), beforeKiB, afterKiB }));
