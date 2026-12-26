# Post-quantum security

Someone can record encrypted traffic today and decrypt it once a large quantum
computer exists. Kasumi protects the confidentiality of its connections and
stored data against that attack:

- Every Kasumi TLS connection uses TLS 1.3 with `X25519MLKEM768`. An attacker
  must break both X25519 and [ML-KEM-768](https://csrc.nist.gov/pubs/fips/203/final)
  to recover the traffic keys. There is no classical fallback.
- Stored data and backups use 256-bit symmetric encryption, which has no known
  practical quantum attack.

Signatures are a separate problem. Kasumi still issues classical certificates
and tokens. Forging one requires a quantum computer at the time of the
connection, so recorded traffic is not at risk. See
[what remains classical](#what-remains-classical) and the
[migration plan](#moving-to-post-quantum-signatures).

Kasumi has no FIPS 140 validation. It uses
[AWS-LC](https://github.com/aws/aws-lc-rs) through rustls and implements no
cryptographic primitives itself.

## Connections that require hybrid key exchange

One policy in [`kasumi-transport`](../crates/kasumi-transport/src/policy.rs)
permits a single key exchange group and two cipher suites,
`TLS_AES_256_GCM_SHA384` and `TLS_CHACHA20_POLY1305_SHA256`. Session resumption
and early data are off.

| Connection | Configuration | The peer is authenticated by |
| --- | --- | --- |
| Native data, administration and authority listeners | `server_config` | Client certificate, then bearer token |
| MCP listener | `server_config` | Bearer token |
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

- Listeners reject any configuration whose provider permits another group or
  suite, both at startup and on certificate reload.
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

The storage and backup formats are unchanged. This version reads data and
backups written by earlier versions, and none need conversion.

The local keyring, the operator key backup and installed private keys are
plaintext files that only the owner can read. Post-quantum encryption does not
protect them from someone who can read the host's files.

## What remains classical

| Signature | Algorithm | Where it is verified |
| --- | --- | --- |
| Certificates that Kasumi generates | ECDSA P-256 | TLS handshakes |
| Local access tokens | Ed25519 | Every API request |
| Installation, authority and recovery records | Ed25519 | Enrollment, serving and recovery |
| External OAuth tokens | RS, PS, ES or EdDSA, as configured | Every API request |
| Certificates of Transit, S3 and OAuth providers | Chosen by the provider | TLS handshakes |

An attacker with a quantum computer could forge these signatures from that
point on. Certificate pins limit this for native and replication connections:
a forged CA signature does not produce the pinned certificate, although the
key inside the pinned certificate is itself classical. Pins do not cover
Transit, S3, OAuth or MCP connections.

## Before you upgrade

Both ends of each connection must support `X25519MLKEM768`. Earlier Kasumi
versions offer only classical groups, so they cannot talk to this version in
either direction.

1. **Check every external service and TLS proxy.** With OpenSSL 3.5 or newer,
   run this from the network where Kasumi runs:

   ```sh
   openssl s_client -connect HOST:443 -servername HOST -tls1_3 \
     -groups X25519MLKEM768 -brief </dev/null
   ```

   `Negotiated TLS1.3 group: X25519MLKEM768` means the service is compatible.
   A `handshake failure` alert means that it is not. Test Transit first: a node
   that cannot reach it cannot open its data.

2. **Update the clients.** Rebuild applications against this version of the
   Rust SDK. MCP clients, monitoring and load balancers need a TLS library with
   hybrid support. Examples are OpenSSL 3.5, Go 1.24 and rustls with AWS-LC.

3. **Check the probe interpreter.** The installation probes need Python 3.11 or
   newer linked with OpenSSL 3.5 or newer. See
   [operations](operations.md#tls-compatibility).

### External services observed

These results came from a client that offered only `X25519MLKEM768`, from one
location, on 2026-12-22. Providers change their endpoints without notice, so
repeat the check above for your own.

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
The [compatibility record](COMPATIBILITY.md) lists the servers that passed a
full integration test.

If an OAuth provider refuses the handshake, serve a copy of its key set from an
HTTPS host you control that supports the hybrid group. Point `jwks_uri` at that
host and set its CA in `trusted_ca_pem`. Keep `issuer` unchanged. The key set is
public, but whoever controls the copy can admit tokens, so protect it like the
provider and refresh it often enough to follow key rotation. For S3, use a
compatible provider or a filesystem destination.

## Upgrade

Follow the normal [release checklist](release-checklist.md). In addition:

1. Take a backup and verify it. In a replicated installation, ask a voter that
   leads both the tenant and Control. Earlier versions stop the voter for a
   restart when another voter leads Control. This version refuses the backup,
   names the leader and keeps serving. See
   [Control leadership](backup-sessions.md#control-leadership).
2. Schedule downtime for clients. Update them together with the server.
3. For a replicated installation, prefer to stop all voters, replace the
   binaries and start them together. If you replace one voter at a time, old
   and new voters cannot reach each other. A three-voter group keeps its quorum
   while the first voter is replaced and loses it while the second restarts.
   Wait for each new voter to start before you touch the next one.
4. [Verify the connections](#verify-an-installation).
5. Replace the keys that crossed the network under classical TLS. Transit
   returns data keys inside its TLS responses. Someone who recorded those
   sessions could recover the keys later.
   - Run [`rotate_data_key`](administration.md) for each tenant on every
     replica. It acts on the addressed replica, which must lead the group at that
     moment. New writes then use a key that was never sent classically.
     [Move the leadership](#move-leadership-between-voters) to reach each one.
   - Take new backups. Retire old ones according to your retention policy.
   - Rotate long-lived bearer tokens and S3 credentials.

Rotation protects data written afterwards. It cannot protect traffic that
someone has already recorded.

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

This change does not alter stored data, so the TLS policy alone does not
prevent a rollback. Check the release notes for other format changes first.
Return the servers and clients to the previous version together. Their
connections are then classical again, so repeat step 5 after the next upgrade.
No setting enables classical key exchange in this version.

### Rehearsal

On 2026-12-23 three authority and three data voters went through this upgrade
and rollback on one macOS arm64 host, between `157bed2a` and `060ee7e5`. They
used release binaries, OpenBao for Transit and an ECDSA P-256 CA.

- **Mixed group:** with one new data voter beside two old ones, the old pair kept
  accepting writes. The new voter stayed cut off until it ran the old version
  again, and then caught up.
- **Upgrade:** all six processes were serving 3.6 seconds after the first one
  started. All 18 listeners accepted both hybrid cipher suites and refused a
  classical client. The older backup still verified.
- **Key rotation:** the Control and tenant data keys were rotated on each data
  voter, and each voter then returned every document exactly.
- **Rollback:** the old version read all documents on each voter, including
  those written after the upgrade, and verified the backups from both versions.

The rehearsal used 600 documents and no client traffic during the switch.

## Verify an installation

Run these commands against a live listener. Both permitted suites must connect:

```sh
for suite in TLS_AES_256_GCM_SHA384 TLS_CHACHA20_POLY1305_SHA256; do
  openssl s_client -connect HOST:PORT -tls1_3 -groups X25519MLKEM768 \
    -ciphersuites "$suite" -CAfile ca.pem -verify_return_error -brief </dev/null
done
```

A classical client must be refused with a `handshake failure` alert:

```sh
openssl s_client -connect HOST:PORT -tls1_3 -groups X25519:P-256:P-384 \
  -CAfile ca.pem -brief </dev/null
```

Add `-cert` and `-key` for native and administrative listeners. Without a
client certificate they complete the key exchange and then close the
connection. To capture the group from traffic, look for `supported_groups` and
`key_share` value `0x11ec` in the ClientHello and ServerHello.

From a source checkout, these tests cover the policy:

```sh
cargo test --locked -p kasumi-transport
cargo test --locked -p kasumi-server --test tls_listener --test cluster_transport
python3 -m unittest discover -s scripts -p test_probe_tls.py
```

## Troubleshooting

| Symptom | Likely cause | What to do |
| --- | --- | --- |
| Kasumi gets a `HandshakeFailure` alert from a server | The server has no hybrid support | Run the OpenSSL check above. Update the server or its TLS proxy |
| A client gets a `HandshakeFailure` alert from Kasumi | The client offers only classical groups, or only AES-128 | Update the client, or enable one of the two 256-bit suites |
| The security audit shows `Rejected` handshakes from one address | Any failed handshake. The audit does not record the reason. If the server also logs `TLS client refused: it does not offer X25519MLKEM768`, at least one client is classical. That line appears at most once a minute | Run the OpenSSL check from that host |
| Handshakes time out, while small test connections work | A firewall or proxy drops a ClientHello that spans two packets. Hybrid key shares make it about 1.5 KB | Update or bypass the device. Confirm with a packet capture on both sides |
| Tenants stay sealed after the upgrade | Transit refused the handshake | Check Transit and any proxy in front of it |
| `Transit wrapping key is asymmetric` | New data keys would be wrapped with RSA | Configure a symmetric key, as described under [data at rest](#data-at-rest) |
| `inherited AWS-LC build settings are unsupported` | A release build found `AWS_LC_*` variables | Unset them |
| `Kasumi probes need Python linked with OpenSSL 3.5 or newer` | The interpreter uses an older OpenSSL | Use another interpreter. Linking a newer OpenSSL on the host is not enough |

## Moving to post-quantum signatures

NIST standardized [ML-DSA in FIPS 204](https://csrc.nist.gov/pubs/fips/204/final).
The parts of Kasumi are at different stages.

| Part | Standard | Support in Kasumi's libraries | Status |
| --- | --- | --- | --- |
| X.509 certificates | [RFC 9881](https://www.rfc-editor.org/rfc/rfc9881) | rustls 0.23.46 and rustls-webpki verify and present ML-DSA-44, 65 and 87 | Works with your own CA |
| TLS 1.3 signature schemes | [draft-ietf-tls-mldsa](https://datatracker.ietf.org/doc/draft-ietf-tls-mldsa/), approved and awaiting publication | Same as above | Works |
| Certificates generated by Kasumi | RFC 9881 | rcgen 0.14 marks ML-DSA as unstable | Waiting for a stable API |
| Access tokens | [RFC 9964](https://www.rfc-editor.org/rfc/rfc9964) | jsonwebtoken 10.3 has no ML-DSA | Waiting for library support |
| Installation and recovery records | None needed | AWS-LC signs with ML-DSA | Needs a versioned Kasumi format |

### Certificates

ML-DSA certificates already work with listeners, clients, replication and pins.
Tests cover mutual TLS with ML-DSA-65, mixed ECDSA and ML-DSA nodes under one
trust bundle, and removal of the old CA
([`ml_dsa.rs`](../crates/kasumi-transport/tests/ml_dsa.rs)). These tests use
Kasumi's TLS library at both ends.

On 2026-12-23 OpenSSL 4.1.1 also completed mutual TLS with a Kasumi TLS
configuration. OpenSSL had issued both ML-DSA-65 certificates from its own
ML-DSA-65 CA, and Kasumi loaded the private key in each PKCS#8 form that OpenSSL
writes: seed, expanded key or both.

On the same day a complete standalone installation ran on macOS arm64 with all
six of its certificates issued by an OpenSSL ML-DSA-65 CA. It loaded 129
documents, renewed a credential, created and verified a backup, restarted and
restored. All three listeners signed with ML-DSA-65, and the restored database
refused the old credential. Kasumi has no command that installs certificates from
your own CA into a standalone installation. The test exchanged the files of an
interrupted `rotate-certificates` before Kasumi resumed it, which is not a
supported procedure.

Several CAs can issue such certificates. [OpenBao 2.7](https://openbao.org/community/release-notes/2-7-0/)
added ML-DSA to its PKI engine, and OpenSSL 3.5 supports it on the command line.
Public CAs do not issue them for general use, so they suit private trust only.

To migrate an installation whose certificates come from your own CA:

1. Confirm that every client's TLS library accepts ML-DSA. An older library
   fails the handshake even when it supports hybrid key exchange.
2. Create the ML-DSA CA. Distribute a trust bundle that contains both CAs, and
   reload every listener and client.
3. Replace the listener and client certificates, and install the new pins
   before you retire the old ones. Replication identities are fixed, so replace
   those members through the
   [membership workflow](administration.md#membership-replacement).
4. Remove the old CA from the bundle once no peer uses it. The migration only
   protects against forgery after this step.

ML-DSA-65 is the suggested parameter set, which matches the security category of
ML-KEM-768. Its public key is 1,952 bytes and its signature 3,309 bytes. By
estimate, each side of a mutual handshake then sends about 8.4 KB more with one
certificate signed directly by the root. That is negligible for pooled
connections. It can exceed an initial TCP window and add a round trip on distant
links.

`kasumid init` and `rotate-certificates` will keep issuing ECDSA P-256 until
rcgen offers ML-DSA in its stable API.

### Tokens and signed records

These need new formats, and changing them early would break compatibility for
little gain. The plan is:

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

An ML-DSA-65 token is about 4.4 KB larger after Base64 encoding. Check the
header limits of every proxy first, since 8 KB is a common default. External
OAuth depends on the identity provider: Kasumi can accept ML-DSA tokens only
after the provider issues them and jsonwebtoken verifies them.

Revisit this plan when any of these happens: rcgen stabilizes ML-DSA,
jsonwebtoken supports RFC 9964, or the
[JOSE composite signature draft](https://datatracker.ietf.org/doc/draft-ietf-jose-pq-composite-sigs/)
becomes an RFC.

## Measured cost

Hybrid key exchange adds about 40–50 µs of CPU time and 2.3 KB of traffic to
each new connection. It adds nothing to requests on an open connection.

All figures use an optimized build and ECDSA P-256 certificates at both ends.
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

The next figures use the shipped listener and native client over loopback on
macOS. Other work kept the host busy, with a load average between 120 and 155.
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

Hybrid key exchange did not measurably change Raft re-election. The next figures
come from the [rehearsal group](#rehearsal) on the same host. They run from the
signal to the tenant leader until any voter acknowledged a new write:

| Tenant leader | Rounds | Median | Range |
|---|---|---|---|
| SIGTERM, started again at once | 8 | 3.9 s | 3.2–6.6 s |
| SIGKILL, kept stopped | 10 | 6.1 s | 5.5–6.8 s |

A stopped leader costs more because its lease and an election timeout must
expire first: 4.5–6 seconds with the shipped settings. A separate comparison
alternated this version with `157bed2a`, which uses classical TLS, under a load
average of 120–375. It allowed 0.4 seconds per write and gave up on a round after
30 seconds:

| Tenant leader | Version | Rounds | No write in 30 s | Median of the others |
|---|---|---|---|---|
| Started again at once | Classical | 16 | 1 | 4.7 s |
| Started again at once | Hybrid | 16 | 1 | 4.3 s |
| Kept stopped | Classical | 30 | 11 | 7.7 s |
| Kept stopped | Hybrid | 30 | 10 | 7.9 s |

Nothing was measured across a real network, on Linux x86-64 or on separate Linux
hardware. Raft re-election was measured only on macOS. Measure your own host with:

```sh
cargo run --release --locked -p kasumi-server --example tls_cost
```

## Platforms and builds

Release targets are Linux x86-64, Linux arm64 and macOS arm64. AWS-LC is
compiled from source and linked statically, so the binaries need no TLS library
on the host. Building needs a C compiler. Linux builds use the
[validation image](../scripts/linux-validation.Dockerfile), which also builds
the OpenSSL 3.5 libraries for the Python probes. Those libraries are used only
by the probes and are not part of a release.

On 2026-12-23 the Linux arm64 and macOS arm64 release binaries served live
standalone installations. All three listeners accepted hybrid clients and
refused classical ones. On Linux x86-64 only the image's OpenSSL libraries and
Python probes were tested, under emulation. The x86-64 server was not built.
