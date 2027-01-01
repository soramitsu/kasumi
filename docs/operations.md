# Operating Kasumi

Linux is the server target. Use the locked source and dependency versions from
the release evidence. Check the [release gates](release-checklist.md) before
deployment. Validate the selected systemd units on the chosen distribution
before enabling them.

## Protected readiness coverage

The administrative TLS endpoints require the installed client identity and Control bearer. In the JSON returned by `/ready`, `readiness_coverage.membership_epoch` identifies the current topology version, installed-route generation and effective Raft membership generation. The `covered_epoch` field identifies the worker's last retained complete sweep. A null value means that no complete sweep is retained. A stale or partial sweep cannot establish readiness. Compare both full tuples together with `complete`, `fresh`, and the expected and examined group counts. The detail page contains up to 128 groups. A completed negative group probe counts as examined and contributes to the separate healthy-group count.

The corresponding protected Prometheus families use `kasumi_readiness_epoch_` and `kasumi_readiness_covered_epoch_` followed by `topology_version`, `installed_routes` or `actual_membership`. The protected JSON preserves the exact unsigned integer values across the full range.

The frozen native component probe retains the original HTTP replies and a committed recovery readback. Invoke `scripts/run_observability_probes.py` with `python3 -I -B -S`, an accepted `--evidence` directory, the native `--journal`, and a fresh `--attempt-id` and `--output`. Its journal entry is a component rehearsal. Final G11 acceptance additionally requires the installed three-member data, Control and authority groups, durable backup inventory, issuer and membership observations, and the full scenario roster.

## Build and configuration

```sh
cargo build --release --locked -p kasumi-server --bins
target/release/kasumid example-config --directory-policy /etc/kasumi/directory-policy.json --file-allocation-policy /etc/kasumi/file-allocation-policy.json > node.example.json
target/release/kasumictl example-config > client.example.json
```

Edit copies of these templates with operator-approved endpoints, identities,
failure domains and credential references. `check-config` validates structure
without contacting external services or reading secret files.
Startup then verifies credentials, decrypts persisted state, reconstructs
documents/indexes and establishes control metadata before opening data service.
A listening TLS endpoint alone is not evidence that a particular tenant has
quorum or can serve a fresh read.

Run as a dedicated unprivileged account. Place its database and generation
directories on a persistent local filesystem whose flush semantics and storage
hardware honor durability requests. Do not copy an open Kasumi database file as a logical
backup. Use the administrative backup operation. Do not run two processes
against the same writable database path or open a replica's files under a second
Raft identity.

For embedded shutdown, await `Database::shutdown()` before releasing the database
handle. It stops admission, drains Raft storage work and query/proposal jobs,
joins key-renewal monitors, seals resident state and clears cursors. Then drop all
caller-owned `Database`, `TenantStore` and `NodeStore` handles before reopening the
file. Previously returned document handles may remain with the trusted caller.
Server shutdown drains TLS connections before closing its databases. A caller
that cancels a shutdown future must await shutdown again to finish cleanup;
merely requesting Raft core shutdown is insufficient to release storage workers.

The Kasumi node backend synchronizes the owned file after transaction writes.
The host filesystem and device must honor those flush requests. These costs belong in durable
write measurements. They still depend on the filesystem/device honoring them.
See [the pinned Rust implementation](https://raw.githubusercontent.com/rust-lang/rust/1.97.1/library/std/src/sys/fs/unix.rs).

Choose one node unit for an installation. The release package and the
repository's deployment template use different configuration locations.

| Unit | Service account | Configuration | Startup |
| --- | --- | --- | --- |
| [Packaged node](../release/systemd/kasumid.service) | `kasumi` | `/var/lib/kasumi/installation/kasumi.json` | `Type=exec` |
| [Packaged authority](../release/systemd/kasumi-authority.service) | `kasumi-authority` | `/var/lib/kasumi-authority/authority.json` | `Type=exec` |
| [Deployment template](../deploy/kasumi.service) | `kasumi` | `/etc/kasumi/node.json` | `Type=notify` |

Install the executables under `/usr/local/bin`. For packaged units, wait for
protected readiness and check the intended tenant's quorum before admitting
traffic. A successful exec only establishes that the process started.
Keep configuration and credential files owned by the corresponding service
account and mode 0600. Configuration uses absolute
`token_file` paths, an exhaustive `bearer_files` map keyed by authority partition,
and one `credentials_file` JSON bundle for S3. Every authority partition needs
its own token file because JWT resources name one exact partition. Missing,
extra, duplicate or noncanonical partition keys are rejected; the old single
`bearer_file` authority setting is unsupported.
For a Control node to report an issuer's signer key inventory, install a
separate `catalog_bearer_files` map in that serving authority configuration.
Each entry names a private file containing an Authority-partition JWT with
the Read scope for a current Authority administrator. Use a separate file
from the node's serving token. The Control reader contacts and rechecks every
current voter and learner over its pinned endpoint. A missing credential,
unreachable member or changed inventory leaves that partition unreported.
For the Control members' own signer keys, each voter and learner answers
through its enrolled cluster connection. A signer page can contain fewer
entries than requested. Follow its continuation until the last page and
inspect the coverage field. A missing node report or changed membership
prevents a complete observation.
Publish renewed credentials using a new private file, sync it, atomically rename
it over the installed path and sync the parent directory. Every finite pooled
operation reads one fresh snapshot after anchoring its original deadline and
retains it across endpoint retries. The next operation reads renewed credentials;
missing or malformed replacements fail closed. Environment
variables and constructor-time secret snapshots are not supported. Certificate private keys
must be readable only by the service account and its trusted operator. The
unit confines persistent writes to `/var/lib/kasumi`; choose backup/generation
paths beneath it or explicitly adapt that allowlist.

The template disables process core files and service swap, drops capabilities,
and restricts filesystem writes. These are systemd settings; verify support and
effective values on the host. `kasumid`, `kasumi-authority` and `kasumictl`
also set their own core-file limit to zero before any command opens a key or a
profile, so a container or a manually started process leaves no core either; a core handler that ignores
the limit, and swap, remain host settings. Disable host plaintext swap and hibernation in
hardened deployments, including crash/kdump collectors that can capture memory.
`vm.swappiness=0` alone does not disable swap. The OS and embedding application
are trusted and previously released plaintext cannot be recalled.
Sources: [systemd execution settings](https://raw.githubusercontent.com/systemd/systemd/v259/man/systemd.exec.xml),
[systemd memory controls](https://raw.githubusercontent.com/systemd/systemd/v259/man/systemd.resource-control.xml),
[Linux swappiness semantics](https://docs.kernel.org/admin-guide/sysctl/vm.html#swappiness).

## Running kasumid

`kasumid serve <configuration.json> [options]` runs the node; `kasumid serve
--help` lists the options, which may appear in any order:

- `--local-snapshot-archive reference|embedded` (default `reference`). How a
  standalone group writes new snapshots. `reference` (format
  KASUMIL1) names the tenant audit archive chain the node already keeps under
  `tenant-audit-archives/`, so a snapshot holds only the tenant's logical state.
  `embedded` (KASUMID1) copies the whole chain into every snapshot. For a tenant
  with an 8 GB archive, each new snapshot includes that 8 GB. Startup reads the
  current snapshot in its stored form. The selected writer takes effect when
  the group next publishes a snapshot. Other kasumid commands, including
  recovery, key rotation and staging, keep each tenant's stored form. With
  `reference`, leave the files in `tenant-audit-archives/` in place. A reopen
  verifies the chain there and fails closed until any missing segment is restored.
- `--storage-compaction-growth-percent 101-200` (default 150). A compaction
  cycle starts once retained storage files reach this percentage of what the
  last cycle left. Lower values compact earlier and need less free disk at a
  cycle's peak; higher values rewrite less often.

Startup is visible. Each phase (`counting persistent files`, `opening the node
database`, `opening tenant <name> (i/n)`, `starting tenant <name>`, ...) is a
JSON `startup_phase` event with its elapsed time, `effective_admission` reports
the memory high-water mark the node enforces, and `storage_placement` reports the
free space on the persistent and scratch filesystems. Put
`scratch_disk.directory` on a separate volume. The daemon warns
(`scratch_shares_persistent_filesystem`) when both use the same filesystem.

Large standalone and replicated snapshots can write directly to encrypted
staging chunks. The engine reads one immutable generation twice, first to
measure and hash it and then to write it. The previous snapshot stays
selected until the length and both digests agree and publication commits.
Replicated snapshots embed their archive. A local standalone snapshot can
reference this node's archive.

On restart and during transfer the engine can read a verified snapshot
directly from its selected storage root. A slow reader can keep that root
and its chunks live even after a newer snapshot is published. An incoming
Raft snapshot uses a private encrypted prefix on persistent storage until
validation and installation. A retry must match any bytes already received.
On interrupted installation the receiver reclaims its private chunks on
close, with recovery on slot reuse or restart. Never remove snapshot chunks
or cleanup markers by hand.

Allow persistent space for the selected snapshot, concurrent incoming or
outgoing generations, and any retained roots. The receiver reserves a 4 MiB
buffer per active stream when the first bytes arrive. Size scratch for
detached copies, metadata, indexes and restore work. When whole backup
images do not fit, verification and restore can reread the authenticated
source. Keep the exact backup, historical keys and provider access available
through completion. Test with the intended provider and measure the cost of
these additional reads before setting recovery objectives.

Under systemd the
[unit template](../deploy/kasumi.service) uses `Type=notify`: `systemctl status
kasumi` shows the current phase, dependent units ordered `After=kasumi.service`
start only once the node serves (`READY=1`), and each phase may take up to 30
minutes before systemd fails the start.

A failed start logs `daemon_failed` with typed `failure_classes` (for example
`io_storage_full`, `json_syntax`, `io_address_in_use`) and a `diagnostic_path`:
a private (0600) file holding the full error chain. It is written to
`KASUMI_DIAGNOSTIC_DIRECTORY`, else systemd's `LogsDirectory=` (the template
uses `/var/log/kasumi`), else the temporary directory, which `PrivateTmp=yes`
discards when the unit stops; the release units and the template therefore
set `LogsDirectory=`. A panic in a serving daemon or a credential watcher
logs `panic` with only its thread and source location; the panic message,
which can quote an error or a value, goes to a private file in the same
directory, for at most 32 panics per process. A drain that fails or is
retried logs its completion and component names the same way, with the text
of its issues (which includes any joined worker's panic message) in a private
file. If a failed open or a shutdown drain keeps native
owners retained for 60 seconds, kasumid logs
`daemon_exit_with_retained_owners` and exits non-zero rather than staying
"active" while retrying; the store then recovers on the next start exactly as
after a crash.

Before any exit, `kasumid` and `kasumi-authority` (their offline commands
included) join every process-wide owner registry: cancelled or refused opens
and operator commands that are still closing their runtime, serving
supervisors, background workers and blocking children whose caller was
cancelled or timed out. A daemon that stops cleanly logs `daemon_stopped` and
then `process_drained`. An owner's failure found there is logged as
`process_drain_failed` with its registry name and makes the exit non-zero.
After the same 60 seconds the process logs `process_drain_retained` and
`daemon_exit_with_retained_owners` and exits non-zero.

Node status from the command line uses an admin client profile (`kasumictl
example-config` shows its shape) and exits non-zero unless the endpoint
answered 200:

```sh
kasumictl --config /etc/kasumi/admin-client.json health
kasumictl --config /etc/kasumi/admin-client.json ready
kasumictl --config /etc/kasumi/admin-client.json metrics
```

`kasumictl --config /etc/kasumi/admin-client.json compact` asks every node
database to start a compaction cycle at its next maintenance step, below the
growth threshold if need be, and clears a deferral backoff (otherwise a
capacity-rejected cycle waits up to hours or a restart). It prints which
databases accepted.

`kasumid credential inspect <profile>` prints, offline and without verifying
the token, when a profile's bearer expires and when its online recovery window
closes. `credential watch` renews each credential at a random point between 50%
and 70% of its remaining lifetime and retries every 3 to 8 seconds while the
daemon is unavailable, so credentials issued together do not renew in the same
second. A credential that expired while the daemon was down recovers online
when the daemon returns: the watcher presents it once more, and the daemon
renews the family if that credential is the family's latest, the family is
unrevoked, and the credential expired less than 24 hours ago. Each recovery is
audited as `key_administration` under the family's identity
([credential lifetime](credential-lifetime.md#online-recovery-of-credentials-that-expired-during-an-outage)
has the rules and threat model). A refused recovery stops the watcher with the
reason. For those profiles, stop kasumid and run
`kasumid recover-existing-credentials`. After upgrading kasumid, restart the
`credential watch` units so that they recover; each family becomes recoverable
once the new build has renewed it. An MCP credential (`profiles/mcp.json`)
cannot reach the administrative listener, so its unit names the Control
profile too: `kasumid credential watch profiles/mcp.json profiles/control.json`.

## Placement, networking and credentials

Local mode uses durable local commits without Raft and survives recoverable
local crashes with intact durable storage. Replicated mode has three voters per
tenant and a separate three-voter control group. Give each voter an independent power/storage/network
failure domain. Merely assigning different strings to three processes on one
host provides no such independence.

Replicated server groups use a 250 ms heartbeat interval, randomized elections
between 1.5 and 3 seconds, and a 30-second snapshot-install timeout. The replicated
benchmark uses the same explicit profile. Public reads still have a five-second
quorum deadline and writes have a ten-second response deadline; neither deadline
changes whether Raft has committed an operation. Election timing affects failure
detection and availability, and does not relax quorum or persistence requirements.
Within the read deadline, a failed quorum-confirmation round may be followed by
a fresh round when OpenRaft specifically reports insufficient quorum. A successful
fresh quorum and complete local application are still required. A changed term,
forwarding decision, fatal state, or key seal stops the barrier instead of using
an earlier confirmation. This is bounded server work and is included in measured
API latency.

### TLS compatibility

Every TLS connection requires TLS 1.3, the hybrid `X25519MLKEM768` group and
either AES-256-GCM or ChaCha20-Poly1305. Each connection performs a full
handshake. Check both ends of each connection, including TLS terminators.

- **Kasumi listeners and clients** require ML-DSA-65 keys and signatures
  throughout the certificate chain, including the CA. The only handshake
  signature scheme is `mldsa65`. This applies to native, administrative, MCP,
  authority and replication connections, including probes and credential
  watchers. Client admission, certificate pinning and bearer checks still apply.
- **Transit, S3 and OAuth JWKS** endpoints may use classical certificates
  and handshake signatures. They must still support the same TLS version,
  hybrid group and cipher suites. Verify Transit connectivity before restarting
  nodes because key access depends on it.

New standalone installations generate ML-DSA-65 certificates. An installation
with a classical CA needs a [coordinated migration](post-quantum.md#upgrade)
with downtime and a consistent offline recovery point. The stopped
`maintenance rotate-certificates` command retains the CA. Neither a leaf
rotation nor a binary swap upgrades a classical installation. The TLS change
leaves the XChaCha20-Poly1305 storage and backup formats unchanged.

For installation probes and local HTTPS fixtures, use Python 3.11+ linked with
[OpenSSL 3.5 or newer](https://docs.openssl.org/3.5/man3/SSL_CTX_set1_curves/)
with `X25519MLKEM768` and `mldsa65` enabled. Check the linked library with
`python3 -c 'import ssl; print(ssl.OPENSSL_VERSION)'`. Run each probe as a
fresh process with `python3 -I -B -S`. The probe loads a temporary
[OpenSSL configuration](https://docs.openssl.org/3.5/man5/config/#ssl-configuration)
before importing `ssl` or `hashlib`. It restricts the group, suites and
handshake signatures for Kasumi. The separate external-service fixture
may present a classical certificate. The probe leaves the host configuration
and child environments unchanged.

For generated standalone ECDSA installations, follow the
[stopped TLS upgrade](standalone.md#upgrading-a-generated-standalone-tls-root).
The command replaces the local root and generated identities under exclusive
ownership. It does not distribute trust to other hosts. Replicated deployments
and external issuers require their own coordinated PKI migration.

Restrict the peer listener to approved cluster peers, and native/admin
listeners to clients with the configured mTLS trust. MCP uses the separate
TLS 1.3 endpoint with verified OAuth. Tokens must match the configured issuer,
audience, algorithm, expiry, type and scopes; document permissions remain in
the tenant's policy. Do not forward tokens to an inferred peer URL. Map
authorized leader-node hints to the operator-configured endpoints.

Keep Transit reachable independently from a tenant's data plane. Give every
tenant a distinct wrapping key of a
[symmetric 256-bit type](post-quantum.md#data-at-rest) and protect control/security records with their
own keys. Replicas perform their own decrypt probes for all resident key
versions. A decrypt denial seals immediately; delayed probes cannot extend
the access lease beyond 60 seconds from their suspend-aware start time.
Renewing or replacing credentials never resurrects a sealed resident generation.
The runtime detaches and fully drains that instance, then retries fresh authority
admission for the exact installed incarnation. After valid Transit authorization
and serving authority return, it opens a new engine over the existing durable
state. Retained old database/store handles remain permanently closed. A retired
source reopens only its independent custody route.

SIGHUP reloads MCP, native and administrative TLS in `kasumid`, and native TLS
in `kasumi-authority`. Complete certificate/key/CA candidates are validated before
any replacement. Invalid candidates retain the previous listener generations and
record failure. Successful publication atomically changes each listener and
signals old connections to drain within its configured drain timeout. Standalone
MCP certificate changes first commit the new pin to Control topology. Install
corresponding new pins in client profiles before retiring the previous pins.
Replication identity changes use the separate membership workflow below.

Existing approved replication node identities,
including their complete peer-pin sets, are immutable through the current native
administrative API. Editing an existing pin in configuration makes startup fail
against durable control metadata; `approve_peer_pool` cannot change it. Do not
edit database records to bypass this check or assume that reissuing a certificate
with the same public key retains its pin: pins hash the entire leaf certificate.

For a replicated peer certificate replacement, configure a new operator-approved
node ID, endpoint and certificate pin in the bounded peer pool, approve that new
identity, add it as a learner and wait for catch-up. Replace one voter at a time
through the documented [membership workflow](administration.md#membership-replacement),
then publish each group's final control route. Tenant and control memberships
must be handled separately; preserve three independent final failure domains and
quorum throughout. This is member replacement, not in-place pin rotation. Retain
the old approved node entry in configuration; current topology approval does not
remove existing identities. Never restart two voters together during this work.

A tenant Transit wrapping-key rotation must retain decryption of every version
required by live stores and retained backups. Rewrapping current stores does not
rewrite old backup bundles. Data-key rotation/rewrapping uses the separately
audited administrative commands described in [administration](administration.md).

## Memory, work and retained metadata

Size replicas for resident documents, structured indexes, Tantivy writers and
readers, historical pages, receipts, audit records, and recovery/maintenance
workspace. Configure a node RSS high-water mark below the host or cgroup
memory ceiling, with headroom for committed materialization and the OS. The
shared governor rejects new work, cancels bounded query work and checks result
release under pressure. It does not change an already committed replicated
command's deterministic outcome. A replica that cannot materialize that command
must recover before serving again.

The [admission document](admission.md) describes defaults, estimates and their
limits. RSS sampling is not exact allocator accounting. A hard cgroup memory
ceiling can terminate a process if estimates or reserved headroom are exhausted;
keep it above the admission threshold. Set backup destination byte ceilings and
inflight byte budgets together: maintenance currently reserves four times the
destination limit. Prepared restore generations consume additional resident
memory and are capped per tenant.

Cursors expire after at most 60 seconds, and any failover/incarnation change
requires a new query. Each page checks current access. Mutation receipts are
permanent within the tenant's `max_mutation_receipt_bytes` budget and are
included in snapshots; once the budget is exhausted, new idempotency keys are
refused with `QUOTA_EXCEEDED`. Receipts are scoped to the authenticated
principal; changing principal does not resolve another user's operation.

Required tenant audits survive Raft log compaction as state, and separately
protected service records cover authentication and sealed-tenant events. They
exclude document bodies, query values and tokens. Strict successful-read
auditing persists authorization to release a particular revision; it does not
claim the client received the bytes. Audit quotas block associated successful
operations when exhausted, while denials remain enforced. Capacity must include
audit growth. Where tenant audit maintenance is installed, it starts at 75%
of the hot byte budget and drains toward 50%. The leader publishes a verified
archive segment before proposing a prune. Each replica verifies the hot prefix
and preserves the ciphertext before advancing its pruning position. If
publication fails, restore the archive destination and check the backlog,
worker failures and remaining archive capacity. Service audit archives have
a separate [export and prune procedure](standalone.md#pruning-exported-archives).
Do not delete storage records manually.

## Persistent storage on more than one filesystem

`persistent_disk.roots` may name directories on different filesystems. Each
root is one filesystem: startup refuses a root whose tree reaches into another
filesystem, and roots may not nest, not even when the inner directory is a
mount point. Mount the other filesystem outside every root and install it as
its own root. Kasumi keeps separate accounts for every filesystem that holds a
root:

- outstanding promises (reserved growth not yet allocated);
- the `min_free_bytes` floor, checked against a fresh free-space sample of that
  filesystem;
- the free space a reservation must find.

A reservation is charged to the filesystem of the root it writes in. A full `/`
then no longer refuses growth on a second volume, and the reverse holds too.
`max_bytes`, `maintenance_reserve_bytes` and the namespace limits stay one total
for the node. A file is never renamed from one filesystem to another; such a
publication is refused before it has any effect. One node's roots can span at
most eight filesystems. Each extra filesystem adds one device registration of a
few KiB to the installed metadata, so `admission` needs no change.

Kasumi identifies a filesystem by its device number, as it already does for
scratch. Filesystems that share one free-space pool behind different device
numbers, such as btrfs subvolumes of one pool, are accounted as separate
filesystems, each against the whole pool's free space. Their promises are then
not summed. Put such roots in one subvolume, or on filesystems with separate
space.

With several filesystems, protected health JSON lists them in
`persistent_disk.filesystems`: device, root labels, pending bytes (all owners
and this owner), floor, available, total, used and admission readiness. The
scalar `filesystem_*` fields, and their Prometheus gauges, then describe the
filesystem with the least headroom, so readiness covers every filesystem.

These can live on the second filesystem:

- The tenant audit archive cache, through `tenant_audit_cache`. It holds the
  immutable encrypted segments that the audit chains and by-reference
  snapshots depend on. Move an existing cache only with the procedure below.
- New filesystem backup destinations and external filesystem audit
  destinations, in directories beneath the new root. An existing backup
  destination is bound to its directory's device and inode. Enroll a new
  destination on the new filesystem (`kasumid enroll-backup-destination`)
  instead of moving its files.

`database_path`, `data/generations` and the scratch directory keep their
locations. A minimal configuration fragment:

```json
"persistent_disk": {
  "roots": {
    "backups": "/var/lib/kasumi/backups",
    "data": "/var/lib/kasumi/data",
    "volume": "/data/kasumi"
  }
},
"tenant_audit_cache": "/data/kasumi/tenant-audit-archives"
```

Only the changed keys are shown; every other `persistent_disk` field stays as
installed. Create each root before startup as a directory owned by the service
account with mode 0700. The systemd template confines writes to
`/var/lib/kasumi`, so add the new root to its `ReadWritePaths`.
`tenant_audit_cache` must be a normalized absolute path strictly inside an
installed root, outside `data/generations`, and apart from every other
configured database, archive and backup directory. Omit it for the default
location, which is `tenant-audit-archives` beside `node.kv`. It applies to
Control and to the tenants stored in `database_path`'s node. Tenants restored
into local generations keep their caches inside their generation directories.

### Moving the tenant audit archive cache

Each tenant store records which cache directory holds its archive. A
configuration that names another directory fails startup before creating that
directory. The error names both directories and the command below. Never copy,
move or delete the cache by hand: every reopen depends on it. The command needs
a standalone installation. For a replicated member, set `tenant_audit_cache` on
a new member before it first starts, and replace the old member through the
membership workflow. For a standalone node:

1. Stop `kasumid`.
2. Mount the second filesystem outside `/var/lib/kasumi/data`, and create its
   root with `install -d -m 0700 -o kasumi -g kasumi /data/kasumi`.
3. In `kasumi.json`, add the root (`"volume": "/data/kasumi"`) and
   `"tenant_audit_cache": "/data/kasumi/tenant-audit-archives"`. Keep every
   existing root. Run `kasumid check-config /var/lib/kasumi/kasumi.json`.
4. Run the move. Its second argument is the directory that holds the cache now;
   for a default installation that is the one beside `node.kv`:

   ```sh
   kasumid maintenance move-tenant-audit-cache /var/lib/kasumi/kasumi.json /var/lib/kasumi/data/tenant-audit-archives
   ```

5. Start `kasumid`.

The command needs the stopped installation's exclusive operator ownership. It
works in two steps and prints a JSON report:

1. It copies every object into the new directory through the same exact
   publication as a new segment: a staging name, file and directory sync, a
   create-only rename, and a full readback compared with the source digest.
   Every placement still names the old directory during this step. Then
   Control and every local tenant open as at startup. Each authenticates its
   whole archive chain in the new copy, from the head back to the stream's
   first segment, decrypting every segment. Only then does the command record
   the verified move in security storage. Verification reads each tenant's
   snapshot in its stored form.
2. It confirms that every source object still equals its copy. It then
   rewrites each store's placement to the new directory and deletes each source
   object while it still equals its copy. It also deletes the staging names of
   interrupted publications; their records are still in the hot audit set.
   Finally it removes the old directory and clears the record.

If the command is interrupted, run it again with the same arguments; it
resumes. If it reports that the source changed after verification, run it
again: it copies and verifies once more. After a completed move, the same
command reports `already_installed` and changes nothing. The new filesystem
needs room for a full copy, because the old directory is freed only at the end.
The node file's filesystem still needs its ordinary floor and a little more:
the command records its progress and audit events in the node's security
storage.
The command reads every object several times and opens every local tenant as
startup does, so plan for longer than one restart.

Before step 2 begins, reverting the configuration restores the original
installation. The unused copies stay in the new directory; a later move to it
reuses them, and a later move anywhere else discards the stale record. To move the cache back after a completed move, configure the old
location again (omit `tenant_audit_cache` for the default), make sure its parent
is still inside an installed root, and run the command with the new directory as
the source.

## Inspecting a tenant audit stream

Run `kasumid tenant-audit status <profile>` using the administrative endpoint of
a tenant or Control profile with a tenant-wide audit grant. The response binds
the tenant and incarnation, revision, retention budget, archive head, hot tail
and stream position. The existing `kasumid audit status <control-profile>`
reports the node's service-security audit stream.

Use `kasumid audit capacity CONTROL_PROFILE` to inspect the service audit store’s hot and archive budgets, maintenance reserve and pending publication.

Use `kasumid tenant-audit capacity PROFILE` to inspect hot and archive budgets
and a pending publication. For a chronological export, make an owner-only
request file with `{"cursor":null,"limit":64}` and run
`kasumid tenant-audit export PROFILE REQUEST_JSON`. Each response fixes the
exclusive end and numbers every event. To continue while `next_sequence`
is below `through_sequence`, supply the page fields except `records` as
`cursor` and keep the original ticket. The Rust client exposes this as
`page.cursor()`. Preserve completed pages before advancing.

For archive verification, run `kasumid tenant-audit verify PROFILE REQUEST_JSON`
with `{"cursor":null,"limit":4}`. Read each cache and destination result.
Pages follow the immutable predecessor chain from its captured head. Send
the returned cursor string in the next request. When neither copy verifies,
the continuation retries that object. A page can verify up to eight objects.
Both operations recheck the audit grant before releasing data. A changed
policy, expired cursor or restarted issuing database requires a fresh capture.

## Recovery procedures

Before reopening an offline volume, compare its incarnation and recovery point
with the independently retained deployment record. Kasumi verifies stored
authentication and consistency, but an older complete image can satisfy those
checks. The first release trusts installation storage and defers the external
anti-rollback witness. Preserve the original volume while resolving a mismatch
and follow the authorized backup recovery procedure before returning to service.

After one replica crashes, restart it with the same path, identity, deployment
binding and permitted key dependencies. It replays durable state and rebuilds
indexes before readiness. Leave the other two voters serving during recovery.
Test a fresh authorized point read/query and resolve any uncertain writes by
their existing idempotency keys. A successful read on the old isolated leader
must not be accepted as fresh data.

After a total restart, start the original voters with unchanged durable stores
and bootstrap identities. They recover persisted membership and elect leaders.
Do not rerun initialization with fewer voters or replace persisted permissions
from a new configuration file. Missing quorum stays unavailable until enough
original members recover, or an explicit backup recovery creates a new
incarnation. Keep source evidence intact while investigating.

For a failed disk/member, add an approved spare, wait for learner catch-up, then
change the three-voter membership and publish its final Control route.

For replicated backup recovery, check the [installed target approvals](control-recovery.md#installed-dispatch)
and follow the [coordinator procedure](administration.md#recovery-through-the-installed-coordinator).
Restore to empty target stores, verify target quorum and fence the source.
Planned recovery requires source retirement. Source-unavailable recovery
requires a complete issuer drain. After the issuer commits the single
activation winner, all three target voters must confirm it before Control
can publish the route. If publication fails, inspect the original operation
and current topology, resolve the mismatch and resume the same operation.
Never restart the retired source or start a competing activation.

`UNKNOWN_OUTCOME` means use the same principal, idempotency key and identical
batch to resolve/retry a mutation. Never issue a new key merely because a
response was lost. Mutation receipts are permanent within the tenant's byte
budget. Check the original tenant, incarnation and principal when resolving
the outcome. External backup/rotation effects also require
artifact/status inspection after a timeout.

### First-release storage format `KASUMI-KVROOT005`

The first release writes `KASUMI-KVROOT005` group roots. Development formats
`KASUMI-KVROOT001` through `KASUMI-KVROOT004` are rejected; no compatibility
reader or migration is included. This applies to tenant, Control, signer and
journal groups. Create fresh storage with the release build. Never edit root
slots or delete `.kvdir` or `.kvseg` files by hand: directory pages remain
referenced by the selected tree and pinned snapshots, and segments by the
replay anchor. ROOT005 persists an exact frozen evacuation worklist and a
finite Packing budget, so writes and reopen cannot restart completed work.

The new build reclaims storage on its own. Each group's persisted cycle moves
leaves out of old directory arenas and live values out of the old segments it
selects, and unlinks files no root or snapshot references, driven by every
write and by the node worker. Evacuation first surveys the live bytes of each
old segment and selects every segment at most half live, then the emptiest
others until the garbage left in the rest is at most 25% of the old live
bytes; the rest keep their values in place and stay referenced. `B` therefore
includes that kept garbage, and a cycle copies only the selected segments'
live values. Retained size oscillates between the last cycle's baseline `B`
and about `max(1.5B, B + 256 MiB)` under kasumid's default
`--storage-compaction-growth-percent 150` (`max(2B, ...)` at 200). Keep at
least `B` of free space, because evacuation copies before anything is freed
(with garbage spread evenly it can still select most segments). Compaction may
use the persistent disk's `maintenance_reserve_bytes`, which foreground writes
leave free; past it, or at the filesystem's free-space floor, it defers
(without failing writes). A cleanup unlink refused for lack of headroom is a
deferral too, retried on a later step. Watch `kasumi_storage_*` (and
`kasumi_local_group_storage_*` for a group with its own standalone-generation
database) and the health `storage` object ([observability](observability.md));
a growing `maintenance_deferrals_total{class="capacity"}` with a phase stuck in
`evacuating` means the disk needs headroom, and `kasumictl ... compact` retries
at once after you free some.

Compaction, cache warming, snapshot builds and journal purges are background
work on a database every tenant shares, and each of their steps keeps other
writes, and for part of it all reads, waiting. They yield to foreground
operations: after a step the node worker pauses at least four times as long as
the step kept the database, at most one second, whenever any transaction began,
read, committed or waited meanwhile, and a standalone group's snapshot build
and journal purge pause the same way between their commits (all snapshot
builds of a database share one such budget). While the worker keeps stepping,
writes skip the compaction step they otherwise run first; they run it again as
soon as the worker stops or cannot get the write gate. Background work then
uses about a fifth of the database's time, a foreground operation waits for at
most the step or commit in progress, and a cycle or a snapshot takes up to five
times as long while the node is busy; on a node nothing else uses they run at
full speed. Maintenance stops yielding while it is urgent: the census the cycle
was begun on found twice the bytes that begin a cycle (until Packing), or a
step of the active cycle was refused capacity and that cycle has not completed.
A group that is shutting down finishes its snapshot and purge without pauses
and does not wait for another tenant's. A purge of more than one chunk (a
journal backlog above 21845 entries) keeps its own group's journal, and so
that group's log reads, appends and applies, waiting through its pauses as
through its commits. The `kasumi_storage_*` background-work families
([observability](observability.md)) show the time each kind of work kept the
database and the time it yielded. A slow disk makes every step longer, and the
pause with it, but does not change the share.

For ciphertext/integrity errors, stop using the affected store and preserve it.
Restore an authenticated logical backup into a new incarnation or replace the
replica from healthy quorum state. Do not bypass authentication, discard
required key versions, or treat corrupted records as missing documents.

## Release validation and drills

Run the workspace checks and opt-in real-service compatibility tests described
in [compatibility](COMPATIBILITY.md). The Linux container recipe pins its Rust
base image; keep a warm target directory for each platform. Record the host,
kernel, source fingerprint, executable hashes, command, exit status and actual
test output with each release. The release benchmark scripts disclose dataset,
sample counts, authentication/durability layers and recovery measurement.

Before serving a production workload, repeat partition, full restart, member
replacement and backup/restore drills on its actual failure domains and storage.
Exercise warm-state Transit denial and restoration after wrapping-key rotation.
Check strict-read audit failure and node pressure using the same policies and
budgets as production. The repository's loopback/VM tests establish software
behavior; they do not measure a selected provider's network, storage or power
failure characteristics.

### Dedicated Control voter enrollment

For each dedicated Control voter, configure replicated mode and an empty
`tenants` array. Use the Control process's own database ID, TLS identity and
private storage. The top-level `replication` roster contains its Control peers
and the three original Control voters. Give the three voters distinct failure
domains. Install an audit placement for `__kasumi_control` and the configured
Control and service-security key providers.

Set `control.remote_data` to a topology object with `nodes` and `tenants`.
Supply each data node's HTTPS endpoint, failure domain and certificate pins.
Each tenant route specifies its incarnation, `"mode": "replicated"`, and three
data voter IDs. For an initially empty routing catalog, use an empty object for
each map. Data and Control node IDs, endpoints and TLS pins are separate.
Run `kasumid check-config` and then `kasumid provision-node` on each new
Control voter. Enrollment persists the shared routing catalog in Control genesis
and creates only the local Control and service-security stores. It needs no
tenant key providers. Data-only operation through a remote Control quorum still
requires qualification before deployment.

For Data voter replacement, also enroll each prospective voter in the Data transport pool and the Control catalog sources described below. The Data administrator changes the Raft membership. The Control administrator then publishes the tenant route using the installed incarnation and both voter sets. [Membership replacement](administration.md#membership-replacement)

#### Backup bindings on dedicated data and Control members

Before provisioning a new data-only member that will publish backups, configure
`remote_control.backup`. Give its `principal` a Control-resource credential
with the single `write` scope. In Control policy, grant that exact principal
`write` on `backup_bindings`. Set `bearer_file` to its private renewable
credential file. Its `tls` certificate and private key must present the
current leaf used by the data member's serving Authority client. Enroll its
current and planned replacement leaf hashes in `source_certificate_pins` on
both sides and in that data peer's installed roster. Each running client uses
the actual leaf that was loaded when the node opened. Use the existing
`remote_control.endpoints` and `server_ca` for the Control voters. Keep the
topology reader and backup writer credentials in separate files.

On each dedicated Control voter, configure `control.backup_sources` with
`tls`, `server_ca`, a private renewable `bearer_file`, `callback_principal`,
and a `members` map keyed by data node ID. For each data node, configure its
`admin.endpoint`, `admin.certificate_pins`, `writer_principal` and
`source_certificate_pins`. Each writer must identify one enrolled data member
in the committed topology. The callback credential names the Control resource
and has the single `read` scope. Enroll its principal and the SHA-256 leaf
pins of the Control callbacks as `callback_principal` and
`callback_certificate_pins` on each data member. The administrative listeners
must trust the corresponding client CAs and admit those client certificate pins.

Each Data voter that may verify a backup after a leadership change needs
access to the tenant wrapping keys used by the original writer, including
the required historical versions. With file keyrings, install the same
tenant provider identity and key versions on those voters. For a remote key
provider, grant each verifier access to that identity. Test this by stopping
the original writer, reopening the object store and running both `kasumid
backup status` and `kasumid backup verify` against the newly elected leader
with the original session UUID. The status reads the durable outcome. Verify
also opens the encrypted objects and returns the full original checkpoint.

For global signer and security audit key inventory, enroll a separate Control
reader on each dedicated Data voter. Set `remote_control.catalog_reader.principal`
and `client_certificate_pins` to its service identity and approved client leaf
hashes. Its `groups` map binds each local tenant name to its installed
incarnation UUID. Issue this principal a renewable, expiring bearer for the
exact Control resource with the single `audit` scope.

On each dedicated Control voter, set `control.catalog_sources` to the reader's
`principal`, `tls`, `client_certificate_pins`, private `bearer_file` and
`server_ca`. Its `members` map binds each enrolled Data node ID to its recorded
`verifier.node_id`, `verifier.installation_id`, `admin.endpoint` and
`admin.certificate_pins`. Its `groups` map binds each Data tenant to its
`incarnation` UUID and ascending `members` list, including learners. The administrative
listeners must accept the reader's mTLS identity. These service grants and
routes are part of the original node enrollment. A protected key inventory
reports missing coverage when a currently enrolled physical catalog cannot
be verified through the group's leader.

To include a Data member's installed target journal, set `target_journals` to
`true` in both `control.catalog_sources` and its `remote_control.catalog_reader`
grant at enrollment. Each journal must identify the enrolled Control root and
the physical verifier for its Data group. During inventory the member verifies
each retained checkpoint against its original source and reports unreadable
materializations in the returned coverage. Dedicated Control
voters authenticate their original encrypted enrollment and Control genesis
on each page to establish that their role excludes a target. A voter with a
missing enrollment, a different verifier or an unreported recovery target
leaves coverage incomplete.

Run `kasumid check-config` and provision with these routes on each new member.
Startup compares the configured delegation to the original encrypted enrollment.
Install rotating bearer values by atomic replacement of their original private
files. A session retry uses the original destination and session UUID, including
when Control selected the claim before the data member received the response.
Existing enrollments without a backup delegation retain their original coverage.
Remote bindings alone provide no proof of a tenant's complete key-retirement inventory.

### Historical wrapping keys for retained objects

The optional runtime field `tenant_historical_keys` maps a locally configured tenant or Control to its additional file or Transit key providers. The security audit uses its own `security_audit.historical_keys` list. Each list supplements that domain's installed primary. Historical providers need unwrap permission. New records and live catalogs continue to use the writable primary.

Startup opens the providers and binds their identities and TLS trust to the encrypted store before replay. Preserve this roster across restarts. A moved file keyring with the same identity or refreshed Transit credential can reopen the same roster. Omitting an enrolled roster or changing its resource or CA causes startup to fail. Standalone operator backups include configured historical file keyrings. External providers require their own key backup. Key retirement still requires a complete dependency inventory.


The private `kasumid key-retention read <profile> <request-json>` command accepts the
application or Control administrator profile for the requested scope. The initial
request includes an explicit null cursor and a limit from 1 to 256. To continue,
copy the returned cursor into the same request. The local report identifies each
installed application and custody catalog, exact wrapping versions, retained
tenant audit segments and authenticated history manifest and chunk objects.
A history object that cannot be authenticated appears by ID in the missing
dependencies. Each page checks the full selected history inventory. A rotation or membership change
expires the cursor. An incomplete report cannot authorize retiring a key.

Use `key-retention status` with the scope and a decimal `retirement_id` to
read the last accepted ordinal. On a fresh installation it is zero. For
`key-retention retire`, use the next ordinal as a decimal string, the exact
coverage digest, the provider and key reference, and the first version to
keep. Use the application profile for its tenant scope. A Control
administrator handles the Control scope and the `target_journal` scope
owned by the enrolled lifecycle Control. Retain the request until the decision is known. After an interrupted
request, repeat the identical request or read its status. To cancel an
undecided fence, submit the identical request with `key-retention abort`.
The replicated floor rejects later writes that depend on an older version.
The operator controls key removal at the provider. A completed scope record
covers only that scope. Check all other installations and scopes that use the
same provider key before changing it.

For the file provider, a format-1 keyring ordinarily retains every generation
from one through `active`. After confirming the completed retirement in every
scope sharing that provider, an operator can install a canonical keyring with
the same `id`, `domain` and `active`. Keep every original key from the approved
first retained generation through `active` and append the numeric field
`first_retained_version` after `versions`. For example, with `active` equal to
3 and a completed floor of 2, keep versions 2 and 3 and set
`first_retained_version` to 2. Install using the existing private-file
permissions and an atomic replacement. Subsequent rotations preserve this
floor. Existing rings that retain generation 1 use their original encoding.
