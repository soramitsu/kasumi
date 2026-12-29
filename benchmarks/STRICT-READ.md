# Cost of audited reads and writes

A read of a collection with `strict_read_audit` is answered only after its own
audit record is durable. Every such read is therefore a small write as well,
and its cost depends on the store it shares with every other tenant of the
node. The published benchmarks run without that audit; this one measures it.

`strict-read/run.py` installs one standalone node through the production
initialization, enrolls many tenants on it, and drives some of them through the
native authenticated interface, each request with its own audit:

```sh
cargo build --release -p kasumi-server --bin kasumid --bin kasumictl \
  --features kasumi-store/sync-trace
cargo build --release -p kasumi-bench --features network --bin kasumi-bench-compare
python3 benchmarks/strict-read/run.py prepare --kasumi-bin target/release \
  --driver target/release/kasumi-bench-compare --work /path/on/the/device/node
python3 benchmarks/strict-read/run.py measure --kasumi-bin target/release \
  --driver target/release/kasumi-bench-compare --work /path/on/the/device/node \
  --output benchmarks/results/strict-read
```

`sync-trace` makes the server print, for each second, its commits, its
synchronizations and the directory pages and log bytes it moved. It adds a few
atomic counters and belongs in measurements only. A server built without it can
be measured too; those columns are then missing.

## What it runs

| Workload | One operation |
| --- | --- |
| `idle` | nothing, for the length of a case: the node's own work, per case instead of per operation |
| `point-read` | one document by its identifier |
| `batch-read` | a snapshot of `--batch-size` documents |
| `range-scan` | one page of `--scan-limit` documents through an index |
| `point-write` | one document replaced |
| `sequence` | 69 calls one after another: 30 snapshots of `--snapshot-documents`, 16 of `--batch-size`, 6 index pages and 17 writes |

`sequence` has the shape of one business transaction of a real service, whose
calls each wait for the one before. Its latency is what a user of that service
sees, and it does not improve with throughput.

## What decides the cost

- `--tenants`: every open tenant keeps the storage view that it last published,
  so the store has at least that many live roots.
- `--cache-bytes`: the native cache. A store larger than its cache is the
  normal state of a node in service, and the default here models that with a
  small cache instead of a large store. `--keys` moves the same ratio.
- `commands_before` in every result: commands run on this node before the case,
  hence the length of its audit history.

Repeat a case after more commands, with more tenants, more collections and more
documents: figures per command that rise with any of them show work that one
command should not do.

## Reading the results

Counts per command (commits, synchronizations, pages, bytes, and on macOS the
instructions executed) do not depend on how busy the machine is. Latencies do.
Every line records the load average before and after its case. To compare two
builds, alternate them on one node under two labels, several times, and let the
tool pair the runs:

```sh
python3 benchmarks/strict-read/run.py compare --output benchmarks/results/strict-read \
  --before old --after new
```

It prints the median of each figure and of its ratio, with the smallest and the
largest ratio. Quote milliseconds only from an otherwise idle machine. On macOS
a full flush of the device costs milliseconds, which a server's NVMe device does
not, so the number of synchronizations matters more there than on Linux.
