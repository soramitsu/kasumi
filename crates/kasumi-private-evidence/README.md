# Private evidence custody

`kasumi-private-evidence` retains original evidence bytes in one authenticated
Kasumi tenant. It creates deterministic append-only chunk IDs, verifies every
write by exact receipt resolution and point read, and publishes the manifest
last. Reads return bytes only after checking the manifest, every chunk digest,
all indices, and the complete SHA-256. An interrupted upload leaves orphan
chunks that can be retried with the same identity and bytes; it never exposes a
partially committed object as complete.

Construct each `EvidenceIdentity` with `EvidenceIdentity::new` from the exact
stage operation SHA-256 and one component purpose. Its version-8 UUID is
domain-separated and deterministic over that subject and the original Kasumi
tenant/incarnation/principal, so a lost reply cannot lead to a fresh ID.

Quota refusals are permanent mutation outcomes. Each numeric successor requires
a retained quota refusal for the preceding exact attempt. The client checks the
base and the 64th successor first. If the latter is absent, a binary search finds
the first unretained attempt. Scope and complete request digest are checked on
every resolved receipt. A committed receipt, a different refusal or an
unavailable resolution ends the search.

When the 64th successor was also refused for quota, one additional key is
available per observed tenant policy epoch. The key binds the complete original
batch digest and the epoch from its authenticated document readback. The older
receipts carry no epoch, so an upgraded client can use the observed epoch once
even if capacity is still exhausted. If that attempt is refused for quota, the
client returns `RetryLimitReached`. Retrying in the same epoch allocates no more
keys. A later policy change, such as raising the tenant's limit, permits one
fresh attempt.

All candidates use the same append-only document IDs, bytes and absent-only
preconditions. The tenant commits the batch atomically. Concurrent clients
spanning a policy change may issue different keys, but only one can create the
original documents. Readers restore the original through its deterministic
manifest and chunks. An unsuccessful dispatch resolves its own exact key before
reporting its outcome. Applications should back off on exhaustion or a deadline
and retain the original evidence identity.

Per exact batch, lookup takes at most eight logical receipt reads, with one more
if dispatch fails and requires resolution. For an exhausted numeric chain it
takes three (base, 64th successor, epoch key), plus the same possible resolution.
The refusal check also reads each document in the batch once. Component reads
before append and the final verification of stored bytes are separate.

The operator must install both definitions returned by
`collection_definitions(manifests, chunks)` in the intended tenant. They require
append-only operational retention and strict read audit. Grant only the
application's specific principal access to these collections. The signed
application runtime must pin the installed profile digest, tenant,
incarnation, principal, credential family, collection names and its explicit
`max_component_bytes`, plus both definition SHA-256 values from
`collection_definition_sha256`. `InstalledProfileBinding` consumes those values but
does not produce trust from the profile itself. Set tenant byte, document,
audit and mutation-receipt budgets for the expected number of retained
components before use. The separate deployment administrator must run native
`ReadSchema` and pass its authenticated result to
`verify_installed_collection_definitions`; data credentials cannot certify the
installed schema by naming it.

One component may be at most 256 MiB, split into 384 KiB original-byte chunks.
The application must name separate components and retain its own complete
proof-bundle manifest when more than one original wire is required. Kasumi
custody does not verify Iroha signatures, execution, finality, physical route,
or the completeness of a protocol-4 proof bundle. A caller must verify those
against independently authenticated anchors before acting on the bytes and
again after restoration.

The Iroha source currently permits a 256 MiB canonical executed block wire,
while its authenticated block-proof carrier refuses blocks over 32 MiB. A
single 192 KiB proof field cannot hold either general full-wire bound. This
crate can retain an original block wire as one component within its explicit
cap, but it does not relax Iroha's separate proof-carrier admission or claim
that every possible block has a first-release proof.
