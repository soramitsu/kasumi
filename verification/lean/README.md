# Kasumi command proofs

Run the complete check from the repository root.

```sh
python3 verification/lean/check.py
```

The check uses Python 3.11 or later, Cargo from the repository toolchain, and
Lean 4.30.0 with Lake. The proof library uses the bundled Lean libraries. The MIR checks use the pinned 64-bit Rust toolchain and cached Cargo dependencies for an offline build of kasumi-types. The dispatch check also builds kasumi-client and reads the generated Tonic Rust from Cargo’s active output directory.
Cargo enumerates the workspace binaries offline. The Python checks read Rust
and protobuf source, compare the extracted decisions with the checked-in Lean
modules, and reject unsupported changes to the fragments they recognize.
Lake builds the proofs. The audit checks that every proof module was imported,
the named contracts exist, and their transitive theorem dependencies use only
Lean's standard logical axioms. Finally, `leanchecker` replays the library's
compiled declarations in the kernel. A standalone `lake build` runs only the
build portion.

## Proved command properties

Each row describes the theorem's observation point. A successful route selection
can still lead to a handler error.

| Surface | Checked contract | Proof |
| --- | --- | --- |
| `kasumictl` | Inventory of 32 command spellings, including help aliases and session. Profile data/admin routing for arbitrary trailing arguments, failure exit-code separation, and the exact database error codes classified as uncertain for writes. | [Client](Kasumi/Client.lean) |
| `kasumid` | The 66 positive operator argument forms agree with the reviewed grammar and are disjoint for arbitrary argv. The 4 top-level serve/help spellings are disjoint from those forms. Entry and exit checks cover logging, core limits, archive mode and process drain. | [Daemon](Kasumi/Daemon.lean) |
| `kasumi-authority` | Exact accepted argument lists for help, configuration checking, provisioning and serving. A failed configuration load prevents provisioning. Serving requires signals and a completed runtime open. | [Authority](Kasumi/Authority.lean) |
| `kasumi-live-transfer` on Unix | Export option rejection, ordinary import codec selection, positive filtered import counts, verification argument binding, and the exact trailer acceptance condition on decoded counts, digest and end of input. | [Transfer](Kasumi/Transfer.lean) |
| Five `kasumi-bench` binaries | Embedded and loopback workload bounds, compare workload dispatch, capacity modes, network write prerequisites, and the mutation count in each prefix of a configured network workload. | [Benchmark](Kasumi/Benchmark.lean) |
| Native gRPC | All 99 unary RPC signatures in the six protobuf services agree with the concrete Rust implementations. Service-qualified method names are unique. Endpoint registration follows the hosted lifecycle, recovery and target configuration. | [Native](Kasumi/Native.lean) |
| MCP | All five registrations agree with their argument types, database methods and read-only hints. Discovery lists exactly the tools for the supplied scopes, including write scope for receipt lookup. | [MCP](Kasumi/Mcp.lean) |
| Management | For all 13 command variants, preparation performs the specified checks in order. Post-execution encoding or release failure yields an unknown outcome for mutations and preserves the original error for status. | [Management](Kasumi/Management.lean) |
| Ordered engine | All 24 operation tags obey the revision/retirement routing rule. Only `Mutate` takes the ordinary mutation receipt path. The installed Control guard implements the per-operation lifecycle policy. The tenant, credential expiry, purpose and incarnation checks agree with their admission specification. | [Ordered](Kasumi/Ordered.lean), [Admission](Kasumi/Admission.lean) |
| Document writes | For put, patch and delete, successful per-target execution has the specified body, version, collection epoch and optional receipt entry. Proofs cover append-only mode, absent or stale versions, missing patch targets, and seven SDK builder forms. | [Mutation](Kasumi/Mutation.lean) |
| JSON merge patch | For arbitrary target and patch trees, successful object patches agree with the unbounded JSON Merge Patch specification. The depth check rejects over-nested object patches. Unmentioned members retain their previous values. Objects correspond to Rust maps by lookup on unique keys. | [Merge patch](Kasumi/MergePatch.lean), [RFC 7396 §2](https://www.rfc-editor.org/rfc/rfc7396.html#section-2) |
| Batch read dependencies | For all five assertion kinds, the ordinary read gate accepts exactly when every supplied assertion passes its name and prior-snapshot checks, addresses are unique and the list has at most 512 entries. Time boundaries are inclusive. Document version lookup accounts for archived IDs. | [Batch](Kasumi/Batch.lean) |
| Receipt replay | An authorized receipt miss can reach fresh preparation. A validated retained row preserves documents, indexes and receipt rows. Matching digests reuse the stored outcome and differing digests conflict. Audit capacity can mask the response. | [Replay](Kasumi/Replay.lean) |
| Fresh mutation batches | A returned rejection candidate retains the prior documents and has an empty change set. A returned success candidate selects the entire validated attempt. Source and invariant faults can terminate preparation. | [Atomicity](Kasumi/Atomic.lean) |
| Publication | For ordinary singles and standalone groups, reader visibility requires publisher confirmation and all route-specific checks. Frozen owners and refused callbacks preserve the visible generation. The guard releases after the visible swap on normal return. | [Publication](Kasumi/Publication.lean) |
| Logical-ID paging | With strictly ordered live and archived row keys, the row-backed page is the first `limit` distinct keys of their union strictly after the cursor. | [Query](Kasumi/Query.lean) |

## API behavior

[The command index](Kasumi/ApiContracts.lean) links each of the 99 native RPCs
and five MCP tools to a specific theorem. Lean checks the index against both
registrations. Each declaration states its inputs, observations and assumptions.

### A counterexample to the query guide

On a collection with no indexes, store one document named `row` with body
`{"o":{"n":1},"a":[1,2],"n":1.25}`. Use `"allow_scan":true` in each query.
The guide specifies that explicit `eq` accepts an object or array. The public
Rust query engine produced the following results with default limits.

| Filter | Result from the engine |
| --- | --- |
| `{"/n":{"eq":1.25}}` | One matching row, `row` |
| `{"/o":{"eq":{"n":1}}}` | `INVALID_ARGUMENT` |
| `{"/a":{"eq":[1,2]}}` | `INVALID_ARGUMENT` |

Lean proves that both operands match their stored fields and that the
source-checked equality validator rejects them before the scan. The MCP
schema also excludes both types. These witnesses disprove conformance to the
whole-object and whole-array equality rule in the current guide.
[Query guide](../../docs/query-language.md#filters) ·
[Counterexample](Kasumi/QueryEquality.lean) · [MCP schema](../../crates/kasumi-server/src/mcp.rs)

Run the same queries against the Rust engine from the repository root. An
offline build of `kasumi-query` requires its Cargo dependencies and the
Lindera IPADIC dictionary in the local build cache.

```sh
python3 verification/lean/query_equality.py
```

### Shared API behavior

The bounded SDK has 12 call sites that supply their own path to Tonic.
Their paths select the intended methods on the mounted server. For calls that
send a `ReadSnapshotRequest` to another RPC, Lean checks that the outgoing
message and the declared request use the same field number and wire shape.
For the eight JSON response paths the literal reader checks the length and
returns the complete original JSON bytes within the configured budget.
[Bounded SDK routes](Kasumi/SdkRoutes.lean), [JSON envelope](Kasumi/SdkJsonEnvelope.lean)

For all five MCP tools, the modern JSON-RPC envelope preserves the selected
handler's structured value, error flag and request ID. The server's counting
writer accepts exactly those completed envelopes at or below 16 MiB for any
sequence of serializer writes. This assumes the supplied compact JSON bytes for
the value. [MCP envelope](Kasumi/McpEnvelope.lean)

Every successful stateless seek continuation reports the first page's revision,
and every returned row is at or below that revision. A changed binding expires
the cursor when the old and new digests differ. This covers the SDK's revision
check across arbitrarily many successful pages. [Seek continuation](Kasumi/SeekContinuation.lean)

The offline differential check compares 594 canonical request encodings, 594
response encodings and 594 noncanonical request decodings against the generated
Rust Prost types. The cases include length boundaries, nested records, oneof
alternatives, floating-point bit patterns, duplicate fields, reordered fields
and unknown length-delimited fields. The MCP check compares 16 envelopes with
the server’s rmcp and Serde dependencies, including escaped and numeric request
IDs, explicit null values and both result flags.

```sh
python3 verification/lean/compare_wire.py
python3 verification/lean/compare_wire.py --mcp
```

| API | Observable property and assumptions |
| --- | --- |
| Data ReadSnapshot | Point results preserve request order and query pages must have no remaining rows. A bounded read returns a time within both bounds and revalidates point versions, collection epochs and authority epochs. A later mutation that retains a changed point dependency fails its read gate. Query execution, physical reads and resource checks are external. [Snapshot read](Kasumi/SnapshotReadApi.lean) |
| Admin ControlSignerMaintenance | Stage and activate eligibility, receipt replay, signer generation and previous-key retention are checked. The local compare-and-persist step and handoff can fail after acceptance. Physical persistence and crypto are inputs. [Control signer](Kasumi/ControlSignerApi.lean) |
| Admin private operations | Eight RPCs cover catalog release, backup owner and scope, pinned inventory pages, key-retention coverage, and retirement fence and abort history. Authenticated object reads, external confirmations, durable decisions and crypto are inputs. [Private administration](Kasumi/PrivateAdminApi.lean) |
| Admin custody and source retirement | Seven RPCs cover receipt reconstruction, self-removal with a lost acknowledgement, and which orderings of abort and retirement can seal the source. State is observed at the specified quorum and release checks. [Custody](Kasumi/CustodyApi.lean) |
| Admin ActivateSchema, SchemaActivationStatus, ArchiveHistory | Activation replay preserves data. A deterministic failure rolls back the proposed schema changes and records rejection. Archive publication preserves document IDs and versions over validated prefix intervals. Index validation, encoding, durable writes and reads are external. [Schema](Kasumi/SchemaHistoryApi.lean), [history archival](Kasumi/SchemaHistoryApiArchive.lean) |
| HTTP GET /recovery/{operation_id} | Authorization precedes UUID parsing. A successful read returns the requested ID and selected record's phase, revision, pending flag and terminal flag. The final checks require a serving node, live audit store and the original Control fence. [Recovery observation](Kasumi/RecoveryHttp.lean) |
| Admin CreateBackupCheckpoint, VerifyBackupCheckpoint, BackupSessionStatus, AbortBackupSession, CleanupBackupSession | The selected claim governs readback. An already published root goes through completion before abort can win. Creation compares six published-root fields to verified graph readback. A cleanup result reports the returned page of an aborted session. Authenticated destination reads, graph verification and physical deletion are inputs. [Backups](Kasumi/BackupApi.lean) |
| Data AdmitMutationCapacity | A released result attests to the batch digest and exact generation epochs. The admitted operations have distinct targets, pass current checks on immutable history and include only complete puts or deletes. Encoded sizes, schema validation and durable audit are inputs. [Capacity admission](Kasumi/CapacityApi.lean) |
| Data staged transactions | Begin and Append check outer bounds before target names and preserve the first operation error. Finalize flattens admitted chunks in order. Its multi-operation writer agrees with the ordinary document and epoch updates while omitting per-target receipt entries. Index validation selects the new state or leaves the old documents in place for a recorded rejection. The proof assumes the specified manifest, digest, row, quota and resource checks. Physical publication remains open. [Staged transactions](Kasumi/StagedApi.lean), [multi-operation finalization](Kasumi/StagedFinalize.lean) |
| Authority commands beyond leases | The 13 methods have contracts for selected authority state, lifetime, status or service errors. Execution and later lookup agree on a permanent receipt. Host writes, consensus, signing and parts of signer maintenance remain open. [Authority](Kasumi/AuthorityApi.lean) |
| Admin audit commands | Six security audit methods and four tenant audit methods have contracts for current metadata, backlog, retained history, scoped cursors or prune replay. Cryptographic chain verification, object deletion and durable commit are external. [Audit](Kasumi/AuditApi.lean) |
| Canonical native request and response | The response codecs cover all 32 top-level reply messages, including optional, repeated and oneof fields. For each of the 99 signatures a client/server frame exchange preserves the decoded handler result. Collections instantiates the handler with tenant routing, permission filtering and ordered serialized definitions. Get instantiates it for absent and returned documents, including their ID, version and body. The generated Tonic client paths and server unary dispatch select the same registered implementation for every signature. General handler effects, compression, HTTP/2 trailers and network delivery remain open. [Generated dispatch](Kasumi/TonicDispatch.lean), [exchange](Kasumi/ApiExchange.lean), [responses](Kasumi/ResponseWire.lean) |
| Compiled Rust query defaults | Lean interprets the MIR emitted for QueryRequest::is_aggregate, page_size and result_limit. These results use the actual compiler control flow and trust the stated Rust and standard-library semantics, including the 64-bit target. [MIR refinement](Kasumi/MirApi.lean) |
| Query projections | The field-selection trie, missing branches, selected rows and page boundaries have proofs for fresh default-ID scans. Scalar encoding, physical sources and admission are inputs. [Projection](Kasumi/QueryProjection.lean) |
| Count and average | A count over an admitted group counts every row for a fieldless count and only present, nonnull fields for a field count. The decimal average coefficient rounds to the nearest integer at the requested scale, including negative halfway cases. A successful short long-division path agrees with the arbitrary-precision result, including exact early returns. Group enumeration, decimal input parsing and serialization remain external. [Aggregate arithmetic](Kasumi/AggregateApi.lean) |
| Explicit query sorting | For either registered Query adapter, a fresh unranked snapshot with explicit scalar sort keys returns the ordered prefix when it fits. An omitted selection keeps the full bodies, and a valid field selection projects them. For any candidate count, the normal-return Floyd heapsort preserves all matches and orders them by each requested direction, then by document ID. Byte-limited pages retain the remaining ordered suffix. The model takes resolved scalar keys, measured row bytes and physical source rows as inputs. [Ordered query](Kasumi/OrderedQueryApi.lean), [Heap restoration](Kasumi/HeapOrder.lean), [Heap extraction](Kasumi/OrderedQueryApiDrain.lean) |
| Replicated read barrier | The vendored majority loop requires a strict majority in each voting configuration. Two accepted rounds sharing a configuration must share a real voter. A released indexed read has applied through the requested index in the sampled term. This does not cover elections, replication of the logs, or progress. [Quorum reads](Kasumi/QuorumRead.lean) |
| MCP discovery | The supported version, tools capability, private discovery result and scope-filtered tool list follow the server settings and vendored handler. The declared MCP version rejects the legacy ping and initialize methods at their modeled handlers. [Protocol](Kasumi/McpProtocol.lean) |
| All 99 native requests | For every typed request fitting its supplied decode limit and the 32-bit frame length, decoding its canonical uncompressed protobuf/gRPC encoding returns the original arguments. The theorem handles all five request shapes, default-field omission, UTF-8, varint lengths and the big-endian frame. A separate decoder proves last-value semantics for repeated singular fields, reordering of independent fields and skipping unknown length-delimited fields numbered 3 or higher. [Request bytes](Kasumi/RequestWire.lean), [merged fields](Kasumi/RequestMerge.lean) |
| LifecycleControl | The seven methods have proofs for command dispatch, selected status, retained intent/change, scoped signatures, topology release or target writer observations. Signatures, quorum and I/O are external. [Lifecycle](Kasumi/LifecycleApi.lean) |
| All mounted native RPCs and all five MCP tools | An absent, duplicate, opaque or malformed bearer is rejected before body admission or dispatch. Native gRPC emits Unauthenticated. MCP challenges the caller with HTTP 401 after origin validation, or refuses an invalid origin with HTTP 403. A declared native body above the route-specific limit is refused after authentication. The SDK classifies that refusal as transient and a missing bearer as nontransient, with or without structured status details. For the two public OAuth discovery GET paths, the logical response fields and external-provider condition are exact. [Ingress](Kasumi/ApiEntry.lean), [SDK status](Kasumi/IngressExchange.lean) |
| Data ReadChangeFeed and ReadRestoreLineage | Feed selection checks the cursor identity, head and retention floor. Page construction preserves event order and scope, and stops before an oversized event. Lineage projection preserves stored checkpoint order and commitments. Successful release requires an acyclic chain and matching authorization samples. Physical enumeration, measured sizes and hashing are external. [History reads](Kasumi/HistoryApi.lean) |
| Embedded local open and shutdown | Reopening requires matching installed metadata. Only the initializing path can publish a new deployment binding and genesis. A shutdown that still owns a proposal, backup producer or consensus group stops before releasing the underlying stores. Subsequent attempts retain already recorded issues. Storage effects, scheduling and successful child termination remain external. [Bootstrap](Kasumi/EmbeddedOpen.lean), [shutdown](Kasumi/EmbeddedShutdown.lean) |
| Embedded Database::get_shared | A selected live or archived document keeps its original data and admission owner. A stored document keeps its existing owner and other documents carry the point history and charge. An authoritative miss bypasses materialization. Both routes recheck release and credential liveness. Arc reference counting and successful storage reads are assumptions. [Shared Get](Kasumi/SharedGet.lean) |
| Data Get and MCP get | Under the specified routing, authorization, storage and release checks, a missing collection is an error and an absent document is a successful empty result. Live and archived lookups preserve ID and version. [Get](Kasumi/Get.lean) |
| Data Collections and MCP collections | Both decoded responses give the same ordered definitions permitted by the grants. Every returned definition passes the post-audit epoch check. [Collections](Kasumi/Collections.lean) |
| Data Query and MCP query | A fresh, default-ID-order full-document scan matches its filter and returns the correct count- and byte-bounded prefix and pinned suffix. The proof covers inline data with the scalar and Boolean predicates specified in the module. The decimal fast path represents signed plain spellings of up to 18 digits exactly. Fractional equality, membership and range tests use rational order, and a half-open range pages the matching inline rows in order. The BigDecimal slow path, complete aggregate execution, physical hydration and general cursor lifetime remain open. A separate projection proof covers field selection. [Query API](Kasumi/QueryApi.lean), [decimal predicates](Kasumi/QueryDecimal.lean) |
| Native Query, SDK row decoding | For a canonical response, the bounded SDK checks IDs, versions, finite score bits, cursor, row count and decode budgets. A default-order scan returns the selected bodies and pinned suffix. For a ranked search, the copied prefix is maximal under the count and byte limits. The suffix keeps the remaining order when a page stops early. The hypotheses cover parsing, serialization, transport delivery and release. [Scan exchange](Kasumi/QuerySdkScan.lean) · [Ranked exchange](Kasumi/QuerySdkRank.lean) |
| Prefix text search | For a fresh full-document row query with default ordering and no structured filter, the native SDK receives the byte-bounded prefix of the ranked matches. The directory proof constructs the candidate list from scorer events, stored row identities and the selected generation’s live versions and bodies. It assumes coherent postings, correct enumeration and scores from Tantivy, successful reads and the applicable admission checks. All earlier terms and a word starting with the final prefix must occur in one field. Expansion permits 64 distinct spellings per slot and 256 distinct slot/spelling pairs over the query. At the expansion and packing stages, a positive row limit requires expansion to fit and the first ranked match, if present, to fit the byte budget. Posting work and the candidate cap are additional checks before delivery. Rust's binary32 comparison orders the supplied scores, and document IDs break ties. [Directory query through the SDK](Kasumi/ScoredPrefixExchange.lean) · [Expansion and packing](Kasumi/PrefixExchange.lean) · [Dictionary membership](Kasumi/PrefixDictionary.lean) · [Score ordering](Kasumi/TextRank.lean) |
| Text search posting budget | Before scoring, each planned occurrence contributes its document frequency across all shards. Repeated query terms are charged each time. Lean proves the exact inclusive threshold of eight times the candidate cap, including 64-bit saturation, for successful frequency reads. [Posting-work proof](Kasumi/TextPostings.lean) |
| Text search scorer output | A successful result maps each eligible ID to the score returned for its current, live document. Deleted rows and stale versions are skipped. A duplicate eligible ID produces `UNAVAILABLE` below capacity. At capacity, the next eligible row produces `RESOURCE_EXHAUSTED`. [Scorer collection](Kasumi/TextMatches.lean) |
| Data OpenSnapshotLease, CloseSnapshotLease, ReadSnapshotPage, ScanSnapshotPage | The lease table prunes expired entries, enforces identity and scope, and binds reads to a pinned generation. Closing is idempotent for the authorized caller. Physical reads, barriers and output handoff are external. [Snapshot leases](Kasumi/SnapshotApi.lean) |
| Admin CreateCredential, RenewCredential, RecoverCredential, RevokeCredential, CredentialStatus | Issuing and replaying preserve the original family specification and signing generation. Revocation is idempotent. A fresh recovery requires the latest issuance in the time window. The projection assumes a canonical ledger, atomic successful writes where indicated, and the named cryptographic and audit effects. [Credentials](Kasumi/CredentialsApi.lean) |
| TargetRecovery | The five handlers have proofs for packet and receipt binding, deletion, start and history reads, and release checks. The underlying remote execution and physical deletion are external. [Target recovery](Kasumi/TargetApi.lean) |
| Data Receipt and MCP receipt | A successful point read at the selected receipt head distinguishes missing, rejected and committed outcomes. An ahead-of-head row is invisible. Release rechecks write permission on every original collection. Principal/key equality assumes no digest collision with the requested pair. [Receipt](Kasumi/ReceiptApi.lean), [SDK resolution](Kasumi/SdkReceiptExchange.lean) |
| Data Mutate and MCP mutate | For an ordinary batch of any admitted length, publication installs the specified document values and collection epochs. Untouched keys retain their old values. Every distinct target has a receipt entry at the applying revision, including an absent delete. A rejected batch discards the private prefix. The two adapters can lose the acknowledgement after commitment. The proofs take successful external schema, resource, storage and publication checks as inputs. [Batch writer](Kasumi/BatchWriteApi.lean), [native mutation through SDK validation](Kasumi/MutationExchange.lean) |
| SDK next_page and query_all | Completed pagination concatenates the verified pages in order and checks each continuation revision. Failure and waiting for another page are separate outcomes. A pooled page must belong to the same pool and routes back to the originating member. The deadline and RPC outcomes are inputs. [SDK paging](Kasumi/SdkPaging.lean), [pool affinity](Kasumi/SdkPagingPool.lean) |
| SDK receipt and document decoding | A missing receipt, a stored rejection, and a stored commit remain distinct through the native frame exchange and SDK validator. A commit requires the original scope, digest and exact target paths. The name validator and target extraction are checked against rustc MIR for all strings and mutation variants. The Get and Collections server replies feed the SDK literal parser on their actual response payloads. A Get miss returns an absent document, a present document must match the requested ID, and Collections decodes the permitted definitions in server order under its shared budget. [SDK resolution](Kasumi/SdkReceiptExchange.lean), [compiled name and target decisions](Kasumi/ReceiptMir.lean), [SDK read exchange](Kasumi/SdkReadExchange.lean) |
| Admin ReadPolicyLimits and ReadSchema | A released policy/limits snapshot contains the seven fields from the sampled generation, with tenant, incarnation, size, audit and epoch conditions. Schema readback preserves requested absent names and checks each selected name after the barrier. [Administrative reads](Kasumi/AdminRead.lean) |
| Admin SetSuspended native exchange | For an authorized ordinary installation, the request bit determines the stored flag. The SDK receives a nonzero revision and an empty version map after publication and handoff. Theorems also cover a revoked grant, pending restore and a lost acknowledgement. [Administration exchange](Kasumi/AdminExchange.lean) |
| Native gRPC errors | Structured status details preserve all 16 Kasumi codes and the bounded message. The SDK falls back to the transport code when details are absent. Losing details changes retry classification for QuotaExceeded and AuditUnavailable. The proof also covers callback metadata. [Status exchange](Kasumi/GrpcError.lean) |
| Admin CreateCollection, ReplaceCollection, SetPolicy, SetLimits and SetSuspended | State and epoch transitions, unchanged documents and withheld acknowledgement after commitment. Validator, proposal and persistence outcomes are external inputs. [Administrative writes](Kasumi/AdminWrite.lean) |
| Admin Manage | All 13 typed payloads reach their selected executor. Selected concrete transitions cover key rotation and voter publication. [Management API](Kasumi/ManagementApi.lean) |
| Authority DiscoverLease and AcquireLease | A signed claim carries the exact request, revision and term. Credential lifetime is capped by both the manifest limit and remaining validity. A stopped target cannot produce a lease view. Opt-in permanent fence observations are distinguished from a serving identity. This assumes valid installed state, the specified state reads, signing and release effects. [Authority leases](Kasumi/AuthorityLease.lean) |
| RecoveryControl | The seven handlers have proofs for dispatch or response behavior. Status and Stop include the journal transition, replay, term/epoch checks and sampled observations. Distributed recovery progress and execution of remote effects remain open. [Recovery](Kasumi/RecoveryApi.lean) |
| Protected HTTP health, readiness, metrics and compaction | Status, release and body handling, including the compaction report when individual database requests are refused. [HTTP observations](Kasumi/Observation.lean) |
| Resident unique indexes | For a single-field unique constraint in one changed collection, the two passes release old keys before claiming new ones. A key swap succeeds. A duplicate between final documents, including an unaffected document, conflicts. A missing original posting for a required owner is corruption. For an admitted ordinary write, the resident fallback returns the private candidate and receipt or the named uniqueness conflict. Staged finalization commits or rolls back according to this check when its other gates pass. The final-key proofs assume an accurate prior index, scalar interpretation and repeatable document deltas. [Ordinary mutation](Kasumi/UniqueOrdinary.lean) · [Staged validation](Kasumi/UniqueIndex.lean) |
| Resident compound unique indexes | An admitted ordinary or staged batch accepts exactly when the final tuples are unique under the selected constraint. Field order, missing components, explicit nulls, swaps and collisions are covered. The short-key directory accepts encoded tuples up to and including 720 bytes. Larger tuples use the overflow map. The proof assumes coherent prior postings, a complete change journal, successful reads and canonical scalar encodings. [Write decisions](Kasumi/CompoundUnique.lean) · [Tuple encoding length](Kasumi/CompoundUniqueWidth.lean) |
| Local write durability | For one nonempty native transaction without rollover or a concurrent writer, a crash at any byte of the 204-byte commit frame recovers the old or new generation under the documented persistence and torn-write assumptions. If one predecessor copy is damaged, the restoration barrier preserves the only intact copy until its mirror is durable. An acknowledged transaction recovers the successor and leaves both copies intact. [Durability](Kasumi/Durable.lean), [root restoration](Kasumi/RootRecovery.lean) |

## Proof boundary

The kernel checks the Lean theorems. Correspondence with Rust relies on
reviewed source projections and Python extractors. Some extractors translate
decision tables. Others recognize a specific Rust control-flow fragment and
check it against a manually written model. A few effectful callers are pinned
by digest so that changes require renewed review. Regenerating extracted
source calls for reviewing the changed semantics and rebuilding the proofs.

The database proofs distinguish receipt lookup, preparation of a candidate,
publisher confirmation, and reader visibility. The MIR proofs interpret the compiler
output for three query methods, mutation target extraction, the name validator and
the timestamp decision for ordered command admission. Credential expiry at the
sampled timestamp is a typed refusal for every 64-bit timestamp and expiry
pair. [Compiled admission](Kasumi/AdmissionMir.lean). Other models use the source correspondence
described above. They treat returned I/O,
authorization, schema-validation and resource-check results as inputs where
the relevant module abstracts those calls. The query proof assumes ordered
source keys. The patch proof compares logical object contents and leaves byte
serialization outside its specification.

End-to-end command correctness remains open. In particular, the suite leaves
Rust compilation, full handler effects, the rest of query evaluation, general filesystem
durability across crashes, network behavior, cryptography, and distributed Raft
safety and liveness outside its theorems. The repository's integration and
release tests exercise real implementations at several of those boundaries.
