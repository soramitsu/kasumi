# kasumi-store

Encrypted records shared by local execution and Raft persistence. A successful
batch uses immediate durability and the Kasumi key-value engine's atomic commit.
Record namespaces, user keys, and values are encrypted with XChaCha20-Poly1305 before storage;
physical keys use a tenant-bound HMAC. Nonces come from OS randomness and never
reuse Raft indexes. The catalog retains only tenant identity, key identifiers,
and wrapped key material.

`TenantStore::open` opens one shared store per tenant and starts a 20-second
fresh-decrypt renewal task plus a one-second expiry watcher. Different tenant
opens have separate gates. Consumers holding resident plaintext must subscribe
to `seal_notifications()` and check `check_access()` before releasing results.
The 60-second lease uses Linux CLOCK_BOOTTIME or macOS mach_continuous_time and
is measured from probe start. Every retained key is freshly decrypted on each
probe. Probe failure currently seals conservatively, including transient errors
and the five-second timeout. A late probe cannot undo an explicit seal.

Sealing blocks admission before waiting for an in-flight disk operation, sends
an eviction notification, and zeroizes owned cached keys. An operation committed
during lease expiry reports an unknown outcome. Explicit `refresh_lease` can
restore key access, but the engine must independently recover resident state
before admitting traffic. Previously returned plaintext belongs to the caller.

The Transit adapter requires an HTTPS origin, [hybrid TLS 1.3](../../docs/operations.md#tls-compatibility), server trust, runtime-only
credentials, and a configured per-tenant wrapping key. It supports Vault/OpenBao
`datakey/plaintext`, `decrypt`, and `rewrap`, including derivation context and
namespace headers. It disables redirects and bounds response bodies to 64 KiB.
The wrapping key must be symmetric: an RSA-wrapped data key is refused at creation,
because it would lose the [post-quantum protection of stored data](../../docs/post-quantum.md#data-at-rest).
Rewrap verifies that the unwrapped data-key bytes did not change before publishing
a replacement catalog. Old backup objects retain their original wrapping versions.

## Logical backups

`encrypt_backup(revision, snapshot)` encrypts one logical engine snapshot, with
an authenticated format/UUID/source-tenant/revision/size manifest, retained wrapped
key dependencies, and an internal SHA-256 digest. It never restores raw Raft
identity. `EncryptedBackup::from_bytes` bounds parsing; its metadata remains
untrusted until `decrypt(source_tenant, provider)` authenticates the manifest and
freshly decrypts all referenced keys. Importers also compare the requested backup
UUID with `id()` before restoring into a new suspended database incarnation.

`FilesystemBackupDestination` publishes create-only files using file fsync,
no-clobber persistence, and parent-directory fsync. `S3BackupDestination` uses
the same hybrid TLS policy, SigV4 signed payloads and session credentials, signed If-None-Match for
create-only publication, bounded GET bodies, and no redirects. Callers must gate
result release again after awaiting either destination. Individual backup objects have a 32 MiB plaintext cap (`MAX_BACKUP_OBJECT_BYTES`);
aggregate backups use paged manifests and bounded chunks without a 2 GiB format
ceiling. `EncryptedSpool` and `SnapshotImage` provide encrypted scratch storage
and immutable streaming readers. Store records have a 32 MiB cap and transaction
batches a 64 MiB cap. See [streaming snapshots](../../docs/streaming-snapshots.md).

## Verification

Run `cargo test -p kasumi-store` and
`cargo clippy -p kasumi-store --all-targets --features test-utils -- -D warnings`.
Tests cover atomic reopen, every injected commit/fdatasync failure position,
all-or-nothing key-catalog replacement, expiry during fsync, corrupted/swapped
ciphertext, missing backup dependencies, filesystem roundtrip, rotation, bounded
suspend-aware leases, concurrent delayed probes and seals, and a background
expiry with no incoming request.

Transit tests use a local TLS 1.3 compatibility server with authenticated wrapping,
fresh decrypts, context/namespace assertions, and denial, timeout, redirect,
TLS 1.2, classical-only TLS 1.3, untrusted CA, malformed-key, and oversized-response failures. S3 signing
matches the [published AWS test vector](https://docs.aws.amazon.com/AmazonS3/latest/developerguide/sig-v4-header-based-auth.html)
and a local TLS fixture checks create-only PUT/GET, signed session credentials,
body bounds, and rejected signatures. These fixtures are supplemented by actual
OpenBao 2.6.2 and MinIO tests; see [service evidence](../../docs/COMPATIBILITY.md).
Vault and externally operated S3 deployment interoperability remain unverified.
The failure backend models synchronized bytes surviving power loss. Physical
power-cut validation of the selected filesystem/device stack remains an operator
deployment responsibility and is not established by these software tests.

`test-utils` exposes `LocalKeyProvider`, `ManualClock`, `FaultBackend`, and
`NodeStore::open_with_backend` for engine and Raft fault tests. The test key
provider is not available in a default production build or selectable by server
configuration.

## Native directory format

`NodeStore::create_new` and `NodeStore::initialize_owned_empty` use fixed
16 KiB directory pages when passed a `NodeStorageConfig`. To create a group
with packed directory pages, pass creation options derived from that config.

```rust
let options = config.with_directory_page_format(kasumi_store::DirectoryPageFormat::Lz4);
let node = NodeStore::create_new(path, node_store_id, persistent_disk, scratch_disk, options)?;
```

`NodeStore::open_existing` takes the usual `NodeStorageConfig` and reads the
format from the group's root. Existing fixed groups retain their layout.
Moving them to packed pages requires copying logical data into a new packed
group. Use a packed-capable reader for that group.

The codec applies to the native key directory. Encrypted record payloads
remain in value-log segments. Compressed directory pages occupy their stored
length on disk and their full 16 KiB in the shared page/value cache. Packed
groups admit reusable codec memory at open and reserve for worst-case raw
pages on write. Maintenance reclaims whole arenas once the current root and
all pinned snapshots release them. See the [native format and cache details](../kasumi-kv/README.md).

## Independent application and custody storage

Engine and Raft openers require `Arc<TenantStorageSet>`. Explicit fresh enrollment
uses `TenantStorageSet::initialize_catalogs(node, tenant, application_provider,
custody_provider, access)`. Existing installations use `TenantStorageSet::open_existing`
with the same arguments. Missing or partial catalogs fail; no API chooses creation
from their absence. Join `NodeStore::drain_initializers` before releasing physical
ownership after any attempted catalog acquisition. Both providers are explicit. The installed catalogs must have distinct identities,
wrapping policies and actual key bytes. Their immutable encrypted binding prevents
a substituted application/control pair. The same node transaction can publish
application and custody records together, retaining both key-access guards through
fsync and reporting an unknown outcome if access expires after commitment.

`CustodyStore::open(node, tenant, custody_provider)` opens only an already installed
control domain. It inspects wrapped application catalog identity without creating
an application provider or decrypting application keys. It grants no application
data authority. Native tenant and control configuration therefore requires a
separate `custody_keys` setting. Test embeddings can explicitly use
`test_utils::initialize_custody_fixture(application_store, distinct_test_provider)`
for fresh custody, or `test_utils::open_existing_custody_fixture` for its strict
authenticated reopen. Single-domain fixture calls likewise distinguish
`initialize_catalog_fixture` from `open_existing_fixture`. These features are
unavailable to native configuration.

Production `TenantStore::initialize_catalog` and `TenantStore::open_existing`
accept only service audit, signer trust and target journal storage purposes.
Fresh initialization rejects live owners, existing catalogs and orphan physical
rows. Its acknowledged initializer retains new owners and failed outcomes through
cancellation; strict existing opens preserve borrowed owners and never seed keys
or metadata. See [singleton ownership](../../docs/explicit-singleton-catalogs.md).


## Actual S3 interoperability

An opt-in test runs the official MinIO release `RELEASE.2025-09-07T16-13-09Z`,
pinned to registry manifest
`sha256:14cea493d9a34af32f524e538b8346cf79f3321eff8e708c1e2960462bd8936e`.
The tag/digest was pulled from the official `minio/minio` Docker repository,
which no longer serves it. Any mirror works if the digest is the same: pull it by
digest, then `docker tag` it as `minio/minio` so that the test finds it.
The standalone test starts two successive containers with 512 MiB, one CPU, a read-only root, dropped capabilities and TLS on loopback. Both use the same private data directory. The replacement starts with a new root credential.

Set `KASUMI_MINIO_DOCKER_HOST` to an explicitly approved local Unix socket,
`KASUMI_MINIO_DOCKER_CONFIG` to an isolated Docker client directory, and
`KASUMI_MINIO_WORKDIR` to a temporary directory shared with that VM. Pre-pull the
exact pinned image through that same explicit socket/config, then run:

```
cargo test -p kasumi-store --lib actual_minio -- --ignored
```

The test passed against the real MinIO server: signed bucket creation,
authenticated encrypted upload/download/decryption, exact number and Japanese
payload preservation, create-only overwrite rejection, unknown-object rejection,
wrong-credential rejection, untrusted-CA rejection, and bounded download. The current fixture also checks that the previous secret fails after a restart and the same destination can reload its new secret and decrypt the original encrypted object. The release record must include that run on the selected Linux host.
The normal suite also covers a published SigV4 reference vector and TLS fixtures.

Database creation synchronizes the database directory entry after its durable initial
transaction. Newly created directory ancestors are also synchronized, including
filesystem backup roots. This closes the first-write namespace durability gap;
actual power-loss guarantees still require the documented filesystem/device stack.
