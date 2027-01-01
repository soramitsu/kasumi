# Post-quantum security

Kasumi uses TLS 1.3 with hybrid `X25519MLKEM768` key exchange. Combining
X25519 with [ML-KEM-768](https://csrc.nist.gov/pubs/fips/203/final) protects
against an attacker who records traffic now and later gains the ability to
break classical key exchange. There is no fallback to a classical group.

Kasumi also requires [ML-DSA-65](https://csrc.nist.gov/pubs/fips/204/final)
for its TLS certificate keys, certificate signatures and handshake signatures.
This includes installation CAs, servers and clients. New standalone
installations issue these certificates automatically. A classical standalone
installation needs [offline CA replacement](#standalone-with-a-classical-ca).
For a [replicated cluster with classical identities](#replicated-installations),
keep the existing quorum running. This release has no supported migration
for that configuration.

External HTTPS providers may use classical signatures. Local access tokens
and signed application records still use Ed25519. See
[what remains classical](#what-remains-classical).

Kasumi has no FIPS 140 validation. It uses
[AWS-LC](https://github.com/aws/aws-lc-rs) through rustls and implements no
cryptographic primitives itself.

## Connections that require hybrid key exchange

Both providers in [`kasumi-transport`](../crates/kasumi-transport/src/policy.rs)
allow only `X25519MLKEM768` and the suites `TLS_AES_256_GCM_SHA384` and
`TLS_CHACHA20_POLY1305_SHA256`. Session resumption and early data are off.

- `hybrid_provider` requires the `mldsa65` handshake signature scheme on
  connections to Kasumi. This includes MCP, where the server presents a
  certificate and the client presents a bearer token.
- `external_tls_provider` allows other signature algorithms for Transit,
  S3 and OAuth key sets. The TLS version, key exchange and cipher suites
  stay the same.

| Connection | Configuration | The peer is authenticated by |
| --- | --- | --- |
| Native data, administration and authority listeners | `server_config` | Client certificate, then bearer token |
| MCP listener | `server_config` | Bearer token |
| Rust MCP client | `mcp_client_config` | Installed CA and hostname |
| Rust SDK, CLI, [admin console](admin-console.md), enrollment, recovery and lifecycle clients | `grpc_channel` | CA, hostname and pinned server certificate |
| Raft replication and snapshots | `peer_client_config` | CA, hostname and pinned certificates at both ends |
| Administrative HTTP and observability | `peer_client_config` | CA, hostname and pinned server certificate |
| Transit key service | `https_client_config` | Configured CA and hostname |
| S3 backup destinations | `https_client_config` | Public or configured CA and hostname |
| OAuth key sets (JWKS) | `https_client_config` | Public or configured CA and hostname |
| Python installation and smoke probes | [`probe_tls.py`](../scripts/probe_tls.py) | Installed CA and hostname |

The admin console serves its own page to the browser over plain HTTP, on
`127.0.0.1` only. That traffic never leaves the operator's machine.

Several checks keep other TLS settings out:

- At startup and on certificate reload, listeners check the provider's
  key exchange, cipher suites and handshake signature schemes.
- `reqwest` is built without a default TLS provider, so a client that omits
  the policy cannot be constructed.
- `tonic` is built without TLS support, and the generated clients have no
  `connect` method.
- [`clippy.toml`](../clippy.toml) rejects the constructors that would bypass
  the policy, and the release gate treats that as an error.
- Release builds compile the AWS-LC source pinned in `Cargo.lock`. They stop if
  the environment contains `AWS_LC_SYS_*` settings that could replace it.

## Data at rest

| Material | Protection | Quantum exposure |
| --- | --- | --- |
| Records, logs, snapshots, spools, audit archives and backups | XChaCha20-Poly1305 with 256-bit data keys | None known in practice |
| Index and lookup hashes | HMAC-SHA-256 with a 256-bit key | None known in practice |
| Data keys under a local keyring | XChaCha20-Poly1305 with 256-bit wrapping keys | None known in practice |
| Data keys under Transit | The Transit key that you create | Depends on its type |

**Use a symmetric 256-bit Transit key.** `aes256-gcm96` is the Transit default,
and `chacha20-poly1305` and `xchacha20-poly1305` also qualify. Transit can wrap
data keys with RSA too, and a future quantum computer could unwrap those.
Kasumi refuses an RSA-wrapped key when it creates new data keys. Data that
already depends on one still opens. To move off it, configure a symmetric
Transit key, rotate the data keys and replace the retained backups. Kasumi
cannot tell `aes128-gcm96` from `aes256-gcm96` by the wrapped key, so check the
type yourself:

```sh
bao read -field=type transit/keys/<key-name>
```

The TLS policy leaves storage and backup encryption formats unchanged.
[Persisted format compatibility](COMPATIBILITY.md#deployed-persisted-formats)
is separate from TLS identity compatibility.

The local keyring, the operator key backup and installed private keys are
plaintext files that only the owner can read. Post-quantum encryption does not
protect them from someone who can read the host's files.

## What remains classical

| Signature | Algorithm | Where it is verified |
| --- | --- | --- |
| Local access tokens | Ed25519 | Every API request |
| Installation, authority and recovery records | Ed25519 | Enrollment, serving and recovery |
| External OAuth tokens | RS, PS, ES or EdDSA, as configured | Every API request |
| Certificates of Transit, S3 and OAuth providers | Chosen by the provider | TLS handshakes |

An attacker able to forge a token signature could impersonate its issuer.
TLS protects the connection while application authorization still depends on
the issuer, the credential and the current policy. The [signature migration
plan](#moving-to-post-quantum-signatures) covers tokens and stored records.

## Before you upgrade

Check the entire path, including proxies, from the network where Kasumi runs.

1. **Check Transit first.** A node that cannot reach its key service may stay
   sealed. Repeat for each S3 and JWKS endpoint. Substitute the service's DNS
   name and the CA bundle trusted by Kasumi.

   ```sh
   openssl s_client -connect HOST:443 -servername HOST -verify_hostname HOST \
     -CAfile ca.pem -verify_return_error -tls1_3 -groups X25519MLKEM768 \
     -ciphersuites TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256 \
     -brief </dev/null
   ```

   Require a verified connection with `X25519MLKEM768` and an allowed suite.
   Exercise the actual operation with the candidate client too. These external
   services may present classical certificates.
2. **Inventory Kasumi clients and identities.** Include all voters, authority
   processes, SDKs, `kasumictl`, the admin console, credential watchers,
   monitoring, MCP clients and TLS proxies. Check support for hybrid exchange
   *and* ML-DSA-65 certificate chains and handshake signatures. A client that
   offers the right group but lacks `mldsa65` cannot connect. Rebuild
   applications against the matching Rust SDK.
3. **Check the probe interpreter.** Use Python 3.11 or newer linked with
   OpenSSL 3.5 or newer with both capabilities enabled. See
   [operations](operations.md#tls-compatibility).

### External services observed

On 2026-12-22 an earlier client offered only `X25519MLKEM768` from one
location. These observations cover key exchange only. Providers change
their endpoints without notice, so repeat the check above for your own.

| Service | Hybrid handshake |
| --- | --- |
| Amazon S3 in `us-east-1`, `eu-west-1`, `ap-northeast-1` and `us-west-2` (dual-stack) | Accepted |
| Google Cloud Storage (`storage.googleapis.com`) | Accepted |
| Google, GitLab.com, Auth0 and Amazon Cognito sign-in hosts | Accepted |
| Microsoft Entra ID (`login.microsoftonline.com`) | **Refused** |
| GitHub Actions tokens (`token.actions.githubusercontent.com`) | **Refused** |
| Wasabi (`s3.wasabisys.com`) | **Refused** |
| Backblaze B2 (`s3.us-west-004.backblazeb2.com`) | **Refused** |

AWS documents hybrid support for S3
[except on Multi-Region Access Points](https://docs.aws.amazon.com/AmazonS3/latest/userguide/UsingEncryptionInTransit.PQ-TLS.html).
A handshake result does not test signing, permissions or durability.
The [compatibility record](COMPATIBILITY.md) lists historical provider
integration runs and the clients used.

If an OAuth provider refuses the handshake, serve a copy of its key set from an
HTTPS host you control that supports the hybrid group. Point `jwks_uri` at that
host and set its CA in `trusted_ca_pem`. Keep `issuer` unchanged. The key set is
public, but whoever controls the copy can admit tokens, so protect it like the
provider and refresh it often enough to follow key rotation. For S3, use a
compatible provider or a filesystem destination.

## Upgrade

Follow the [release checklist](release-checklist.md) and rehearse the change
on an isolated copy before touching the deployment. Plan **downtime** when
moving from classical TLS identities. A classical node cannot authenticate
to an ML-DSA-only node, even if both implement hybrid key exchange.
For [replicated installations](#replicated-installations), check the
peer identity constraints **before** stopping any processes.

### Prepare the recovery point

Use these steps only for a supported upgrade path. Stop here if any
replicated group still uses classical identities.

1. Inventory all CA files, keys, certificate pins, client allowlists, profiles,
   credential bindings and external copies. Record the installation identity
   and current incarnation independently.
2. Drain application writes. Take and verify a backup. With colocated
   voters, select a voter that leads both the tenant and Control. Some older
   versions stopped a voter when another voter led Control. See
   [Control leadership](backup-sessions.md#control-leadership). With dedicated
   groups, use the tenant leader and verify the
   [remote Control backup binding](operations.md#backup-bindings-on-dedicated-data-and-control-members).
3. Stop clients, credential watchers and daemons. Resolve any pending
   certificate rotation or local recovery with the old version first.
   Record the final recovery point. Preserve a consistent offline copy of
   the whole installation, including all data volumes, security and Control
   stores, configuration, operator keys, TLS material and profiles. Keep the
   old binaries and external key dependencies available. A tenant backup
   alone cannot restore this state.

### Standalone with a classical CA

The steps below assume the [default standalone layout](standalone.md#operator-maintenance).
Check that the native and administrative listeners and installed profiles
refer to `tls/ca.pem`. Handle any custom paths and externally managed
identities separately. Leave the old leaf certificates and keys in place
until rotation finishes. The command needs them to match existing bindings.

1. With everything stopped, install a matching **ML-DSA-65** CA certificate
   at `tls/ca.pem` and its unencrypted PKCS#8 PEM private key at
   `operator/ca-key.pem`. Use owner-only files and keep the TLS CA separate
   from the application signer. Verify the pair and CA signing usage before
   proceeding. This operator step is outside the rotation journal. If
   interrupted, finish installing and verifying the pair before rotation.
2. With the **new** binary, run the stopped rotation under that CA.

   ```sh
   kasumid maintenance rotate-certificates /var/lib/kasumi/kasumi.json
   ```

   The command retains the installed CA. It issues new listener and generated
   client certificates, updates admission and pins, commits the local Control
   topology change and moves eligible installed native credential bindings.
   An interrupted rotation must resume with the same CA and command. Do not
   start the server or exchange files in a pending generation.
3. Update copied profiles, trust bundles, pins, scrape configuration and any
   independently verified profile digests. Replace separately managed client
   certificates, enroll them where required and provision matching credentials.
   Rotation preserves existing expiry and revocation. Keep application traffic
   stopped while you start the new server, restart credential watchers and
   [verify the installation](#verify-an-installation). Refresh the separate
   operator key backup after the CA change.

### Replicated installations

**Keep a classical cluster in service.** Neither staged voter replacement
nor a coordinated restart with new certificates provides a supported
ECDSA-to-ML-DSA-65 migration. The [successful replicated rehearsal](#rehearsal)
started with ML-DSA-65 peers. The standalone stopped rotation command cannot
move a replicated cluster.

Use clients compatible with the running cluster to inventory three separate
approvals before scheduling an upgrade. A leaf pin hashes the entire
certificate, so reissuing it with the same key changes its identity.

- **Data and Control replication.** Compare each group's applied voters
  with its approved routes, failure domains and peer pins.
  `kasumictl --profile <profile> manage <request.json>` with
  `{"operation":"status"}` reports local committed state. The
  [membership workflow](administration.md#membership-replacement) requires
  a compatible learner to catch up before promotion. An ML-DSA-only learner
  cannot authenticate to ECDSA-only peers. `approve_peer_pool` preserves
  every existing approved node and its full pin set. On a dedicated
  Control voter, check both the
  [local replication pool](../crates/kasumi-server/src/administration_topology.rs)
  and the separate
  [remote Data catalog](control-recovery.md#installed-dispatch) for each
  target before planning recovery.
- **Authority replication.** Use
  `kasumictl --config <authority-client.json> authority-maintenance <request.json>`
  with `{"kind":"configuration"}` to read the operational membership.
  The [Authority service](../crates/kasumi-authority/src/maintenance_service.rs)
  checks installed members against committed identities. `enroll_learner`,
  `replace_voters` and `revoke_member` change the Authority group. They
  cannot reissue a tenant's serving identity.
- **Tenant serving leases.** Even if a replacement peer already has both
  leaf pins approved for replication, the [Data service](../crates/kasumi-server/src/serving_runtime.rs)
  presents one exact TLS leaf to Authority. Each enrolled `NodeIdentity`
  binds the node ID, physical verifier, principal and leaf digest. The
  [enrollment protocol](../crates/kasumi-types/src/authority_protocol.rs)
  rejects duplicate node IDs. The [issuer](../crates/kasumi-authority/src/state.rs)
  checks that exact identity on lease acquisition and rejects a second
  enrollment for an existing tenant. A listener reload, bearer renewal or
  signer rotation cannot replace that binding.

[Control recovery](control-recovery.md) can activate a new tenant incarnation.
It requires an authenticated Control quorum, an independent issuer quorum
and approved targets. It cannot repair a loss of trust among the voters
needed to authorize recovery. Never edit persisted topology, reduce quorum
or reactivate a fenced source to complete a migration.

#### Evidence required for a future transition

A migration needs an authenticated way to authorize each replacement
identity while the old quorums can still act. It must bind the old and new
identities, preserve the voter sets or use normal quorum changes, and
prevent stale leases or replay from restoring an old identity. Include
verifier and callback routes, backup access and credential bindings.

Rehearse on an isolated ECDSA installation with three Data, three Control
and three Authority processes. Interrupt each durable transition, exercise
leader loss and prove the pre-commit rollback and post-commit recovery
paths. After cold restart, verify fresh leases, denied old identities,
acknowledged writes and receipts, audit continuity and backup restoration.
The candidate binaries must enforce the hybrid exchange and ML-DSA-65
policy throughout the exercise.

### After the switch

Verify readiness, leadership, authenticated operations and backup access
before reopening traffic. Rotate credentials and keys that crossed the
network under classical key exchange. For example, Transit returns data keys
inside TLS responses.

- Run [`rotate_data_key`](administration.md) for each tenant on every replica.
  The addressed replica must lead its group. [Move leadership](#move-leadership-between-voters)
  as needed.
- Take new backups. Retire old ones according to the retention policy.
- Rotate long-lived bearer tokens and S3 credentials.

Rotation can protect later writes. It cannot protect traffic someone has
already recorded.

### Move leadership between voters

No command transfers leadership. Control and each tenant elect their own
leaders, so check `leader` and `control_leader` in the
[status](administration.md) after each step.

1. Stop the voter that leads. Keep it stopped until another voter leads. A
   leader that restarts quickly resumes its leadership.
2. Start it again and wait until it has caught up.
3. If the voter you want does not win, restart the followers one at a time and
   repeat. Each process draws its election timeout once, when it starts, so a
   voter that drew a long one keeps losing until it restarts.

### Roll back

Keep traffic stopped until you decide whether to proceed. A binary downgrade
alone leaves the new CA, listener pins, client bindings and persisted topology
in place. Restoring only the old TLS files also leaves inconsistent state.

If the upgrade fails before reopening, stop all new processes and preserve
the failed state and audit evidence. Check the independently recorded
incarnation, recovery point, key dependencies and any external effects.
Use the [recovery procedures](operations.md#recovery-procedures) to restore
the complete coordinated pre-upgrade state, including the matching clients
and binaries, only if that point is still authoritative. Verify access,
credentials and data before reopening. If writes, revocations, membership
changes or retirement may have occurred since that point, do not rewind
to it. Resolve uncertain outcomes and use authorized recovery instead.

Returning to classical TLS restores its exposure. Repeat key rotation after
the next upgrade. No setting enables classical key exchange or classical
Kasumi certificates in this version.

### Rehearsal

**Standalone CA replacement, 2026-12-26.** On one macOS arm64 host,
development builds of `a9b35efb` and `ad6c9e31` used hybrid key exchange
throughout. The original installation used ECDSA P-256. With the service
stopped, the operator replaced the CA and rotated three listener identities
and three client identities to ML-DSA-65. The trial verified the original
data and backup before any new writes. Restoring the offline recovery point
brought the old server back with its original credential bindings and the
same enrolled backup directory.

A second upgrade preserved all 32 documents, their versions and receipts.
After data key rotation, restoring the original backup recovered all 32
document bodies, excluded a later write and rejected the old credential.
Across five launches, the three listeners completed 30 handshakes with
`X25519MLKEM768`, one per allowed suite per listener on each launch.

**Replicated installation, 2026-12-26.** The same builds ran three authority
and three data voters on one macOS arm64 host with OpenBao Transit. All
peers already used ML-DSA-65. All 18 listeners accepted both suites before
the upgrade, after it and after rollback (108 handshakes). Each data voter
led Control and the tenant for key rotation. Each returned all 400 documents
after upgrade. After rollback both versions' backups verified, and each
voter returned all 600 documents, including the 200 added during rollback.

**Release binaries, 2026-12-26.** Repeating the standalone and replicated
rehearsals with `cf790d11` release binaries produced the same document,
backup and handshake results. On the first replicated rollback, storage
refused writes for capacity and one old voter exited during shutdown. The
repeat with the same binaries and more free disk space passed. The logs
did not identify which capacity limit was reached.

The 2026-12-27 macOS arm64 run with `68ddd81d` release binaries passed
both rehearsals. It verified 32 documents and 30 handshakes on the
standalone installation, then 108 handshakes, six key rotations and
600 documents through each leader on the replicated installation.

A separate cluster started with ECDSA identities. The new authority refused
the old certificates, then refused ML-DSA-65 replacements that did not match
the configured pin. Changing all three pins in the configuration left them
different from the authenticated, committed membership. Startup did not
complete or return a specific membership error within 60 seconds. No
classical cluster migration was demonstrated.

**Historical result, 2026-12-23.** Three authority and three data voters
ran an upgrade and rollback between `157bed2a` and `060ee7e5` on one macOS
arm64 host. Both builds used an ECDSA P-256 CA. This exercised a change in
key exchange only. It provides no evidence for replacing a classical CA or
migrating immutable peer pins to ML-DSA-65. The run used release binaries
and OpenBao for Transit.

- With one upgraded data voter beside two old ones, the old pair kept
  accepting writes. The upgraded voter stayed cut off until it ran the old
  version again and then caught up.
- After the switch all six processes were serving 3.6 seconds after the first
  one started. All 18 listeners accepted both hybrid cipher suites and refused
  a classical key exchange. The older backup still verified.
- After Control and tenant data key rotation on each data voter, each voter
  returned every document exactly.
- On rollback the old version read all documents on each voter, including
  those written after the upgrade, and verified the backups from both versions.

The rehearsal used 600 documents and no client traffic during the switch.

## Verify an installation

Use OpenSSL with `X25519MLKEM768` and `mldsa65` enabled. Substitute a DNS
name covered by the certificate, the listener port and the real file paths.
The example uses a client certificate for mutual TLS. Omit `-cert` and `-key`
on MCP. Both permitted suites should connect.

```sh
for suite in TLS_AES_256_GCM_SHA384 TLS_CHACHA20_POLY1305_SHA256; do
  openssl s_client -connect HOST:PORT -servername HOST -verify_hostname HOST \
    -tls1_3 -groups X25519MLKEM768 -sigalgs mldsa65 -ciphersuites "$suite" \
    -CAfile ca.pem -cert client.pem -key client-key.pem \
    -verify_return_error -brief </dev/null
done
```

Check the negotiated group, signature scheme and cipher suite. Repeat each
check with just one change at a time. Each of the following offers must fail.

| Replace the option | With |
| --- | --- |
| `-groups` | `X25519` |
| `-sigalgs` | `ecdsa_secp256r1_sha256` |
| `-ciphersuites` | `TLS_AES_128_GCM_SHA256` |

An OpenSSL handshake alone cannot confirm certificate pins, client admission
or credential bindings. Verify each profile with its actual client. Check
protected readiness, an authorized read, credential renewal and backup
verification. Confirm that a superseded certificate is refused, that MCP
works with its own bearer and that peers report the expected leaders and
membership before admitting writes.

From a source checkout, these tests cover the policy:

```sh
cargo test --locked -p kasumi-transport
cargo test --locked -p kasumi-server --test tls_listener --test cluster_transport
python3 -m unittest discover -s scripts -p test_probe_tls.py
```

## Troubleshooting

| Symptom | Likely cause | What to do |
| --- | --- | --- |
| Kasumi gets a `HandshakeFailure` alert from an external service | The service or proxy may lack a required group or suite | Run the external-service check above from the node |
| A client gets a `HandshakeFailure` alert from Kasumi | Missing `X25519MLKEM768`, `mldsa65` or an allowed suite | Check all three capabilities in the actual client library |
| A Kasumi certificate or key is refused | A classical key or certificate remains, a CA and key differ, or an old pin remains | Verify all CA and leaf keys and signatures, profiles and admission lists |
| The security audit shows `Rejected` handshakes from one address | Any failed handshake. The audit does not record the reason. If the server also logs `TLS client refused: it does not offer X25519MLKEM768`, at least one client is classical. That line appears at most once a minute | Run the OpenSSL check from that host |
| Handshakes time out, while small test connections work | A firewall or proxy drops a ClientHello that spans two packets. Hybrid key shares make it about 1.5 KB | Update or bypass the device. Confirm with a packet capture on both sides |
| Tenants stay sealed after the upgrade | Transit refused the handshake | Check Transit and any proxy in front of it |
| `Transit wrapping key is asymmetric` | New data keys would be wrapped with RSA | Configure a symmetric key, as described under [data at rest](#data-at-rest) |
| `inherited AWS-LC build settings are unsupported` | A release build found `AWS_LC_*` variables | Unset them |
| `Kasumi probes need Python linked with OpenSSL 3.5 or newer` | The interpreter uses an older OpenSSL | Use another interpreter. Linking a newer OpenSSL on the host is not enough |

## Moving to post-quantum signatures

### Certificates

Kasumi requires ML-DSA-65 for TLS. A mixed classical and ML-DSA trust bundle
cannot bridge the two policies. See the [standalone migration](#standalone-with-a-classical-ca)
and [replicated limitations](#replicated-installations).

**Historical interoperability observations, 2026-12-23.** Before Kasumi
required ML-DSA-65, OpenSSL 4.1.1 completed mutual TLS with a Kasumi TLS
configuration. OpenSSL issued both certificates from its own ML-DSA-65 CA.
That build accepted PKCS#8 keys containing a seed, an expanded key or both.

The same day, an experimental standalone installation on macOS arm64 used
six OpenSSL-issued ML-DSA-65 certificates. It loaded 129 documents, renewed
a credential, created and verified a backup, restarted and restored. The
restored database refused the old credential. The experiment replaced files
in a pending generation, which is unsupported. It did not exercise the
current stopped rotation procedure.

### Tokens and signed records

The following is a proposal for future versions. The TLS change does not
migrate access tokens, installation records or recovery records.

1. **Verify first.** Release a version that accepts the new algorithm next to
   Ed25519, but does not issue it. Bind each key identifier to one algorithm, so
   that a token cannot select its own.
2. **Sign both ways for stored records.** Give installation, authority and
   recovery records a new format version with an Ed25519 and an ML-DSA
   signature, and require both. Old readers must reject the new version instead
   of ignoring the second signature.
3. **Switch the issuer** after every node and verifier runs the first version.
   Rotate the signer and keep the old verification keys until the last old token
   expires. Local tokens live for at most one hour.
4. **Stop accepting Ed25519** for new records and tokens. Keep it only to read
   history that was countersigned before the cutoff.

An ML-DSA-65 signature would add about 4.4 KB after Base64 encoding. Check
the header limits of every proxy first. External OAuth would also require
support in the identity provider and token verifier.

## Measured cost

### ML-DSA-65 on Linux arm64

On 2026-12-27 (JST), two runs of the optimized `tls_cost` example from
`68ddd81d` used a six-CPU Linux arm64 VM on an Apple M1 Ultra. Each run
interleaved 2,000 mutually authenticated handshakes per group in memory.
Both ends used ML-DSA-65. The example uses X25519 alone as an in-memory
comparison. Kasumi listeners require `X25519MLKEM768`.

| Per handshake | X25519, runs 1 and 2 | X25519MLKEM768, runs 1 and 2 |
|---|---|---|
| Median client CPU | 211.2 and 209.4 µs | 235.1 and 232.1 µs |
| Median server CPU | 207.8 and 207.6 µs | 220.8 and 220.6 µs |
| Median combined CPU | 434.9 and 431.8 µs | 470.5 and 466.2 µs |
| Sent by the client | 9,118 bytes | 10,302 bytes |
| Sent by the server | 9,122 bytes | 10,210 bytes |

Hybrid exchange added 35.6 and 34.4 µs to median combined CPU time and
2,272 bytes to the handshake. With 1,000 idle connections, the two ends
together used 47.6 KiB of Rust heap per connection with either group.

The native client and server also ran over loopback in the VM. The guest
one-minute load average was 1.3 at the start and 1.2 at the end. The host
load average was about 74, so these latencies include scheduling delays.

| Operation | Median, run 1 | Median, run 2 |
|---|---|---|
| Connect | 2.44 ms | 1.94 ms |
| Connect and send one request | 3.59 ms | 2.91 ms |
| Request on an open connection | 0.45 ms | 0.32 ms |
| First answer after a listener restart | 1.06 ms | 0.98 ms |
| 100 clients connecting at once, all answered | 42.34 ms | 43.17 ms |

### Earlier ECDSA measurements

**Historical measurements, 2026-12-23 to 2026-12-25.** The optimized builds
below used ECDSA P-256 certificates at both ends. They measured the extra
cost of hybrid key exchange before ML-DSA-65 became mandatory. The handshake
figures exclude the cost of ML-DSA-65 keys, certificates and signatures.
In those runs hybrid exchange added about 40–50 µs of CPU time and 2.3 KB of
traffic per new connection.

Each run timed 2,000 mutually authenticated handshakes per group in memory. The
first table comes from two runs on 2026-12-23 on a 20-CPU Apple M1 Ultra with
macOS:

| Per handshake | X25519 | X25519MLKEM768 | Change |
|---|---|---|---|
| Client CPU, median | 184–186 µs | 214–218 µs | About +31 µs |
| Server CPU, median | 175–176 µs | 192–194 µs | About +18 µs |
| Sent by the client | 779 bytes | 1,963 bytes | +1,184 bytes |
| Sent by the server | 783 bytes | 1,870 bytes | +1,087 bytes |
| Rust heap per idle connection, both ends | 13.6 KiB | 13.6 KiB | None |

The second table comes from three runs on 2026-12-25 on Linux arm64, in a virtual
machine with 6 CPUs on the same host:

| Per handshake | X25519 | X25519MLKEM768 | Change |
|---|---|---|---|
| Client CPU, median | 169–172 µs | 193–199 µs | +24 to +28 µs |
| Server CPU, median | 167–170 µs | 180–185 µs | +13 to +15 µs |
| Sent by the client | 778–780 bytes | 1,962–1,964 bytes | +1,183 to +1,184 bytes |
| Sent by the server | 783–784 bytes | 1,871–1,872 bytes | +1,087 to +1,089 bytes |
| Rust heap per idle connection, both ends | 13.6 KiB | 13.6 KiB | None |

No Kasumi listener accepts X25519 alone. The benchmark builds that
configuration only for this comparison.

The next figures used that build's listener and native client over loopback
on macOS. Other work kept the host busy, with a load average between 120 and 155.
Elapsed times are therefore inflated and only show the order of magnitude:

| Operation | Median, run 1 | Median, run 2 |
|---|---|---|
| Connect | 3.9 ms | 1.3 ms |
| Connect and send one request | 7.6 ms | 2.3 ms |
| Request on an open connection | 1.1 ms | 0.3 ms |
| First answer after a listener restart | 3.8 ms | 4.5 ms |
| 100 clients connecting at once, all answered | 37 ms | 65 ms |
| CPU for those 100 clients, both ends | 118 ms | 110 ms |

The same operations in the Linux arm64 virtual machine, with a host load average
of about 23 at the start of each run:

| Operation | Median, run 1 | Median, run 2 | Median, run 3 |
|---|---|---|---|
| Connect | 1.9 ms | 0.6 ms | 0.7 ms |
| Connect and send one request | 3.1 ms | 1.0 ms | 1.1 ms |
| Request on an open connection | 0.6 ms | 0.1 ms | 0.2 ms |
| First answer after a listener restart | 1.5 ms | 1.3 ms | 1.0 ms |
| 100 clients connecting at once, all answered | 26 ms | 20 ms | 19 ms |
| CPU for those 100 clients, both ends | 125 ms | 103 ms | 99 ms |

The restart figure covers a pooled client channel, not a Raft election. Kasumi
does not resume TLS sessions, so every reconnection pays for a full handshake.

In that comparison, hybrid key exchange did not measurably change Raft
re-election. The next figures come from the [rehearsal group](#rehearsal).
They run from the signal to the tenant leader until any voter acknowledged
a new write.

| Tenant leader | Rounds | Median | Range |
|---|---|---|---|
| SIGTERM, started again at once | 8 | 3.9 s | 3.2–6.6 s |
| SIGKILL, kept stopped | 10 | 6.1 s | 5.5–6.8 s |

With those settings a stopped leader's lease and election timeout took
4.5–6 seconds to expire. A separate comparison alternated the earlier
hybrid build with `157bed2a`, which uses classical TLS, under a load
average of 120–375. It allowed 0.4 seconds per write and gave up on a round after
30 seconds:

| Tenant leader | Version | Rounds | No write in 30 s | Median of the others |
|---|---|---|---|---|
| Started again at once | Classical | 16 | 1 | 4.7 s |
| Started again at once | Hybrid | 16 | 1 | 4.3 s |
| Kept stopped | Classical | 30 | 11 | 7.7 s |
| Kept stopped | Hybrid | 30 | 10 | 7.9 s |

The performance measurements cover memory and loopback on a single physical
host. They exclude real network links and Linux x86-64. Raft re-election
was measured only on macOS. To measure connection
cost with the current ML-DSA-65 identities on your own host, run

```sh
cargo run --release --locked -p kasumi-server --example tls_cost
```

## Platforms and builds

Release targets are Linux x86-64, Linux arm64 and macOS arm64. AWS-LC is
compiled from source and linked statically, so the binaries need no TLS library
on the host. Building needs a C compiler. Linux builds use the
[validation image](../scripts/linux-validation.Dockerfile), which also builds
the OpenSSL 3.5 libraries for the Python probes. The probes and test certificate
generator use those libraries. Kasumi release binaries do not need them.

On 2026-12-27 (JST), Linux arm64 and cross-compiled Linux x86-64 release
binaries from `68ddd81d` ran in isolated containers in an arm64 VM. The
x86-64 run used QEMU user-mode emulation. All three binaries on each target
returned help successfully. The standalone server and CLI passed authenticated
readiness, the MCP probe over mutual TLS, document readback and filesystem
backup verification before and after restart. This exercise did not run an
authority group on Linux or establish native x86-64 operation.

Two clean arm64 builds used different source and Cargo home paths, the same
locked inputs and the release path remapping flags. Each build generated its
own dictionary from the verified IPADIC archive. Direct byte comparisons and
SHA-256 hashes agreed for `kasumid`, `kasumi-authority` and `kasumictl`.
Both builds used the same validation image in the same VM.

On 2026-12-23, before the ML-DSA-65 requirement, Linux arm64 and macOS
arm64 release binaries served live standalone installations. All three
listeners accepted hybrid exchange and refused classical exchange. On Linux
x86-64 that run exercised only the image's OpenSSL libraries and Python probes
under emulation. It did not build the x86-64 server.
