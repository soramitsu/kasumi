#!/usr/bin/env python3
"""Review stage handlers, extract admission bounds and ordered Append guards."""
from functools import cache
from publication import at, sequence, ordered_stages
from rust_source import body, read, reviewed_body, tokens, write_or_check

FENCES = {
    ('kasumi-server/src/rpc', 'async fn begin_staged_transaction('): 'aed8c748491bdb04353ef8e97afa149d1ec4560e717f707f8959ba4e1f5fc1db',
    ('kasumi-engine/src/service', 'pub async fn begin_staged_transaction('): '714609b95b915cd2d6f00ebe5e07784d66dc5568e84a970e5f2c877e29e9e174',
    ('kasumi-server/src/rpc', 'async fn append_staged_chunk('): '1ec86ee3da130bc32f5b2d238c07844735c43f3ae10a7c521e54cb0ec4a5093d',
    ('kasumi-engine/src/service', 'pub async fn append_staged_chunk('): 'a46cd7166d2f0d131199b4b01911e8c8ba6030cec0d9c322d554ae9f58e04ff0',
    ('kasumi-server/src/rpc', 'async fn finalize_staged_transaction('): '80ce678c8c1eb5117ee6853a88886b4ee9de03127f957a12b2e8c888dd54556a',
    ('kasumi-engine/src/service', 'pub async fn finalize_staged_transaction('): '8bcb2c7cb6fa157ab8916e5d5de520dc70be0745703c4bc67f05f145d69198da',
    ('kasumi-server/src/rpc', 'async fn stop_staged_transaction('): '0f22f13977467e62658a80292821fdf7233f115c858d484ae2dc39924b40d49e',
    ('kasumi-engine/src/service', 'pub async fn stop_staged_transaction('): '5b756157a0c0db1288a9d4a4b9e5f2ca812dc532a27f9b4d60e938b3f40b6582',
    ('kasumi-server/src/rpc', 'async fn staged_transaction_status('): '32fa07ae58c21779bcbdc8d4aa4014d4c1d12bbed17f330695d416a263b362a9',
    ('kasumi-engine/src/service', 'pub async fn staged_transaction_status('): '493e9f0a118ed4fd5834e8bcd749c64354a7aae8b9c390baee52c5d231d57fae',
    ('kasumi-engine/src/service', 'async fn stop_staged_transaction_inner('): '3536ed2d268db476db8d90d23547c5c96a621719bced6b194a2c651680ad4729',
    ('kasumi-engine/src/service', 'fn staged_stop_acknowledgement('): '53ba01f3d60f19927444b37287a7345eaf3120ac03cf4d2f3e4d14ebd5473cea',
    ('kasumi-engine/src/service', 'async fn staged_transaction_status_inner('): '213aa7a354d61da30a195918f57364a3f85859d0f42752ebc54c3c08046fb70f',
    ('kasumi-engine/src/staged_reads', 'pub(super) async fn read_staged_identity('): 'aa6aab65de7818107b7d2cbe8d52d26e1b54e4a579d4ecd60b6d7810603310fc',
    ('kasumi-engine/src/state', 'fn apply_operation('): '32ae25d83df98c96f4b13f3112f561b339e7f241e3e6358f77e528aa2ac366ed',
    ('kasumi-engine/src/staging', 'pub(crate) fn identity('): 'a38b8a212a8a96efcff0387e2539fcd95de412f704890ef71ee432a2b5754562',
    ('kasumi-engine/src/staging', 'pub(crate) fn authorize_scope('): '5dbe1d0429cd4b58c0470af75fb1a161ff70c4d3095d0caca50298e687715423',
    ('kasumi-engine/src/staging', 'fn validate_scope_lineage('): '6ab39ef7fd15d2f96362c4bdd1c4f34735a6632076486ae0da204d63266c8cd0',
    ('kasumi-engine/src/staging', 'pub(crate) fn authorize_begin('): '5179834907e8efabadc0ff0a2796c2e2f7d9c8e78c94ad8dcbdc5df0fe5d44d1',
    ('kasumi-engine/src/staging', 'fn require_current_creation('): 'dc2e9de39b5304c86568bd40646436a288c5b8c1e41692e5fe9df17b1e808c7c',
    ('kasumi-engine/src/staging', 'fn require_upload_incarnation('): '05d5386d833cdf6ff3fbc2618a77172836b2ab533d45498f5f69c01991282db0',
    ('kasumi-engine/src/staging', 'pub(crate) fn authorize_upload('): 'c8b0f35889dc04b746fa1d0cbe91bd2c8916d16af366413b06b17bea186a44bc',
    ('kasumi-engine/src/staging', 'pub(crate) fn authorize_stop('): '826f68d3f8ac4601f67feba55b530c005c55dea60eb8078e450670c26f5dc9e8',
    ('kasumi-engine/src/staging', 'pub(crate) fn authorize_stop_envelope('): 'c04454d231f8ef7d160f7ab7dc551fe2e5ba1f47c496852a5671553155117602',
    ('kasumi-engine/src/staging', 'pub(crate) fn validate_admission('): '7551dd5c50a1cb22ab00055797a3fbf992c742462ee6a10af3b7a54619cac618',
    ('kasumi-engine/src/staging', 'pub(crate) fn lookup'): '170b58e8162eba18729795527c8ff164799b109fb9b7092edc862966d7496f43',
    ('kasumi-engine/src/staging', 'fn expire_active('): '01dae616c11b3afcc67ab53841cd873e6c0e4603fbcc9f5c50639bb0b4df57b9',
    ('kasumi-engine/src/staging', 'fn clear_payload('): '94bc8b2d7ed88a8bc1ff2dc66581d67b9a675c21082375047fba80ef0743bd86',
    ('kasumi-engine/src/staging', 'fn terminal('): 'e5c51382f606e337ada97ea6ae97d2fe4b85aaeafd12ec971322c8c8e5deaf9a',
    ('kasumi-engine/src/staging', 'fn validate_complete('): '51c147180ae9090767b0ada1cc8d61fd4da03559cc1e8441f84cd9e754fe8737',
    ('kasumi-engine/src/staging', 'pub(crate) fn replace_record('): '9272b3dcb55bad4934567a4a84f134370d7f6d0b478e6642ed92f1e06c22acf2',
    ('kasumi-engine/src/staging', 'pub(super) fn validate_budget('): '3458869d0701802b637f34673e260c335bcbf09dcf0035b5dc1911e1d7c944e6',
    ('kasumi-types/src/atomic', 'pub fn resolved('): '2039375efab442efa42d297933ba77776f3f3d0933e16156b60618723fe48ff9',
    ('kasumi-types/src/atomic', 'pub fn status('): 'b02d91ae9292f99ca8c195cd4d95ff8240f9c82ac3db805795cdd35d5d5d2cf9',
    ('kasumi-types/src/atomic', 'pub fn reference('): 'c17a7dae01473e2fc7148c2d81b56886f3e26a1fa3a79fcfc3569aa9c62924d4',
    ('kasumi-engine/src/state', 'fn prepare_command_ordered('): 'ad4b9ae4ec88514cc4cff9df99d108241643db1e9e0ccdaa87beca91d4f8cae2',
    ('kasumi-engine/src/state', 'fn prepare_resource_rejection('): '482037a4f1c0e2593634b21c35e2b1d50542ee099d47d1c0d4ec3d488d6f450c',
    ('kasumi-engine/src/staged_terminal', 'pub(crate) fn prepare('): 'c440558499b333916243cd2e957141a2a7ff6ce7ec2ac9153e534383bdaa4363',
    ('kasumi-engine/src/staging', 'pub(super) fn apply('): 'd8346b3d1eff0d4daefdb5ab4ab8b38561a12679c20a5d0b30a591c5cbe7bb16',
    ('kasumi-engine/src/staging', 'pub(super) fn validate_manifest('): '9c698ba5ef47f8c693cf5d166bed0258efba87963b98d5282d3c3bef57397b37',
    ('kasumi-engine/src/staging', 'pub(super) fn validate_chunk('): '1ee2acd814ae4b6be04156dd258bce4d03457eea2349d452b24d7ee2a94123de',
}

@cache
def file(path):
    return read(f"crates/{path}.rs")

def checked(path, decl):
    source = file(path)
    reviewed_body(source, decl, FENCES[path, decl])
    return body(source, decl)

def numeric(source, prefix):
    start = at(source, prefix) + len(tokens(prefix))
    first = source[start]
    assert first.isdigit()
    suffix = source[start + 1]
    return int(first + (suffix.replace('_', '') if suffix.startswith('_') and suffix[1:].replace('_','').isdigit() else ''))

def generate():
    service, types = "kasumi-engine/src/service", "kasumi-types/src/atomic"
    engine = "kasumi-engine/src/staging"
    rpc = "kasumi-server/src/rpc"
    handlers = [("begin_staged_transaction", "BeginStaged"), ("append_staged_chunk", "AppendStaged"),
                ("finalize_staged_transaction", "FinalizeStaged"), ("stop_staged_transaction", "StopStaged"),
                ("staged_transaction_status", None)]
    for name, op in handlers:
        r = checked(rpc, f"async fn {name}(")
        sequence(r, "verified(&self.auth, &request)", "decode_json(&request.into_inner().request_json)",
                 "routed(&self.registry", f".{name}(", "release_response(")
        if op == "StopStaged":
            sequence(r, "encode_json(&result)", "release_response(",
                     "map_err(|_| status(kasumi_types::Error::new(kasumi_types::ErrorCode::UnknownOutcome")
        s = checked(service, f"pub async fn {name}(")
        if op and op != "StopStaged":
            sequence(s, f"Operation::{op}(", "self.audit_write_result(")
        else:
            at(s, f".{name}_inner(")
    sequence(checked(service, "async fn stop_staged_transaction_inner("), ".staged_stop_response_fence(",
             "Operation::StopStaged(request)", ".staged_transaction_status(", "fence.check()", "map_err(staged_stop_acknowledgement)")
    at(checked(service, "fn staged_stop_acknowledgement("), "ErrorCode::UnknownOutcome")
    sequence(checked(service, "async fn staged_transaction_status_inner("), "self.barrier()",
             ".read_staged_identity(", "staging::lookup(", ".release_event(", "staging::authorize_scope(&current.state",
             "staging::authorize_manifest(&current.state", "if current.state.policy_epoch != policy_epoch", "Ok(status)")
    sequence(checked("kasumi-engine/src/staged_reads", "pub(super) async fn read_staged_identity("),
             "let selected = generation.state.staged_transactions.get(&key)", "selected.map(StagedTransaction::status)",
             ".get_charged(&key", "row.validate(&state)", "stage.as_ref().map(StagedTransaction::status)")
    at(checked("kasumi-engine/src/state", "fn apply_operation("),
       "Operation::BeginStaged(_) | Operation::AppendStaged(_) | Operation::FinalizeStaged(_) | Operation::StopStaged(_) => staging::apply(")
    for decl, checks in [
        ("pub(crate) fn identity(", ["staged_digest(&(principal, transaction_id))"]),
        ("pub(crate) fn authorize_scope(", ["scope.tenant != context.tenant", "scope.principal != context.principal", "validate_scope_lineage("]),
        ("fn validate_scope_lineage(", ["scope.incarnation != state.incarnation", "link.checkpoint.source_incarnation == scope.incarnation"]),
        ("pub(crate) fn authorize_begin(", ["stage.scope != request.scope", "require_upload_incarnation(", "require_current_creation("]),
        ("fn require_current_creation(", ["scope.incarnation != state.incarnation"]),
        ("fn require_upload_incarnation(", ["stage.is_active() && stage.scope.incarnation != state.incarnation"]),
        ("pub(crate) fn authorize_upload(", ["require_upload_incarnation(state, lookup(state, context, reference)?)"]),
        ("pub(crate) fn authorize_stop(", ["stage.scope != request.original.scope", "require_current_creation(", "authorize_stop_envelope("]),
        ("pub(crate) fn authorize_stop_envelope(", ["authorize_scope(", "request.original.ttl_ms == 0", "validate_manifest(", "authorize_manifest("]),
        ("pub(crate) fn validate_admission(", ["assertions.len() > state.limits.atomic.max_read_assertions", "ReadAssertion::Snapshot", "ReadAssertion::Before", "validate_read_assertions("]),
        ("pub(crate) fn lookup", ["!valid_digest(", "identity(&context.principal", "authorize_manifest(", "transaction.scope != reference.scope", "transaction.manifest_digest != reference.manifest_digest"]),
        ("fn expire_active(", ["expires <= now", "clear_payload(", "StagedOutcome::Expired", "replace_record("]),
        ("fn clear_payload(", ["transaction.chunks.clear()", "transaction.uploaded_payload_bytes = 0", "transaction.uploaded_read_assertions = 0"]),
        ("fn terminal(", ["clear_payload(", "StagedOutcome::Finished"]),
        ("fn validate_complete(", ["for (index, chunk) in &stage.chunks", "stage.manifest.chunk_digests.get(*index) != Some(&digest)", "ErrorCode::Corruption", "bytes != stage.manifest.encoded_chunk_bytes", "writes != stage.manifest.write_collections", "ErrorCode::Conflict"]),
        ("pub(crate) fn replace_record(", ["ErrorCode::QuotaExceeded", "state.active_staged_transactions.insert(", "state.staged_transactions.insert("]),
        ("pub(super) fn validate_budget(", ["limits.atomic.max_permanent_staged_bytes", "limits.atomic.max_active_transactions", "limits.atomic.max_reserved_staging_bytes"]),
    ]:
        sequence(checked(engine, decl), *checks)
    sequence(checked(types, "pub fn resolved("), "Self::Uploading => None", "Some(outcome.clone())", "Self::Aborted", "Self::Expired")
    sequence(checked(types, "pub fn status("), "scope: self.scope.clone()", "manifest_digest: self.manifest_digest.clone()",
             "received_chunks: self.chunks.keys().copied().collect()", "expires_at_ms: self.expires_at_ms", "outcome: self.outcome.clone()")
    sequence(checked(types, "pub fn reference("), "scope: self.scope.clone()", "transaction_id: self.transaction_id.clone()", "manifest_digest: staged_digest(&self.manifest)?.0")
    outer = checked("kasumi-engine/src/state", "fn prepare_command_ordered(")
    sequence(outer, "let mut next = previous.state.clone()", "terminal_owner.get(&key)", "row.validate(&previous.state)",
             "apply_operation(", "error.code == ErrorCode::Corruption", "Err(ReadFailure::Source(error))",
             "if !crate::accounting::audit_fits(&next)", "Pending::prepare(", "staging::validate_budget(&next",
             "stage_terminals(terminal_pending", "state: next, indexes")
    reject = checked("kasumi-engine/src/state", "fn prepare_resource_rejection(")
    sequence(reject, "if let Operation::FinalizeStaged(reference)", ".is_some_and(StagedTransaction::is_active)",
             "terminals.pending.get(&key)", "&& !completed.is_active()", "completed.outcome = StagedOutcome::Finished",
             "outcome: Err(error.clone())", "staging::replace_record(", "Pending::prepare(",
             "rejected.audit_retention.hot_bytes <= rejected.limits.audit_retention.hot_bytes", "accounting.fits(&rejected)",
             "lifecycle::completion_fits(&rejected", "outcome: Err(error),", "ErrorCode::AuditUnavailable")
    terminal = checked("kasumi-engine/src/staged_terminal", "pub(crate) fn prepare(")
    sequence(terminal, ".filter(|(_, stage)| !stage.is_active())", "if let Some(existing) = previous.get(&key)?",
             "staged_digest(&existing.stage)? == staged_digest(&stage)?", "continue;", "row.validate(next)?",
             "advance(&mut head, &row)?", "rows.push(row)")
    s = checked(engine, "pub(super) fn apply(")
    sequence(s, "authorize_stop(state", "validate_admission(", "expire_active(state", "if request.ttl_ms == 0",
             "existing.manifest_digest != manifest_digest || existing.ttl_ms != request.ttl_ms",
             "existing.outcome.resolved().unwrap_or_else", ".checked_add(request.ttl_ms)", "validate_budget(&staged")
    pos = at(s, "let stage = lookup(state, &command.context, &request.transaction)?")
    end = at(s, "let stage = lookup(state, &command.context, reference)?.clone()")
    append = s[pos:end]
    guards = ordered_stages(append, [
        ("if request.index >= stage.manifest.chunk_digests.len()", "index"),
        ("validate_chunk(&request.chunk, &state.limits)?", "shape"),
        ("if stage.manifest.chunk_digests[request.index] != digest", "digest"),
        ("for mutation in &request.chunk.operations", "writes"),
        ("for assertion in &request.chunk.read_set", "reads"),
    ])
    sequence(append, "for assertion in &request.chunk.read_set", "stage.outcome.resolved()", "stage.chunks.contains_key(",
             ".checked_add(bytes)", "if uploaded > stage.manifest.encoded_chunk_bytes", "stage.uploaded_operations = operations",
             ".insert(request.index", "replace_record(")
    sequence(s[end:], "stage.outcome.resolved()", "stage.chunks.len() != stage.manifest.chunk_digests.len()",
             "let mut staged = state.clone()", "validate_complete(&stage)", "validate_read_assertions(", "apply_mutations(",
             "validate_changes_with_resolvers(", "Err(ReadFailure::Source(error)) =>", "error.code == ErrorCode::Corruption",
             "if outcome.is_err()", "terminal(&mut completed", "*state = staged", "if !stage.is_active()", "clear_payload(&mut stage)",
             "stage.outcome = StagedOutcome::Aborted", "expires_at_ms: None")
    manifest = checked(engine, "pub(super) fn validate_manifest(")
    chunk = checked(engine, "pub(super) fn validate_chunk(")
    sequence(manifest, "manifest.read_collections.len() > limits.max_collections",
             'ErrorCode::ResourceExhausted, "staged manifest outside bounds"',
             ".chain(&manifest.write_collections)", "validate_name(collection)?")
    sequence(chunk, "encoded_len(chunk)? > limits.max_batch_bytes",
             'ErrorCode::ResourceExhausted, "staged chunk exceeds request limits"',
             "for mutation in &chunk.operations", "validate_name(mutation.target().0)?",
             "validate_name(mutation.target().1)?",
             "Mutation::Put { body: value, .. } | Mutation::Patch { patch: value, .. }",
             "encoded_len(value)? > limits.max_document_bytes",
             'ErrorCode::ResourceExhausted, "staged document exceeds byte limit"')
    validate_name = body(read("crates/kasumi-types/src/lib.rs"), "pub fn validate_name(")
    sequence(validate_name, "value.is_empty() || value.len() > 256 || value.chars().any(|c| c.is_control())",
             "ErrorCode::InvalidArgument")
    ttl = numeric(s, "if request.ttl_ms == 0 || request.ttl_ms >")
    nread = numeric(chunk, "chunk.read_set.len() >")
    ncollections = numeric(manifest, "manifest.write_collections.is_empty() || manifest.write_collections.len() >")
    nchunks = numeric(file(types), "pub const MAX_STAGED_CHUNKS: usize =")
    return f"""-- Extracted by scripts/staged_api.py.
namespace Kasumi.StagedApi.Source
def maxTtl : Nat := {ttl}
def maxChunkAssertions : Nat := {nread}
def maxCollections : Nat := {ncollections}
def maxChunks : Nat := {nchunks}
inductive AppendGuard where | index | shape | digest | writes | reads
  deriving DecidableEq
def appendGuards : List AppendGuard := [{", ".join("." + name for name in guards)}]
end Kasumi.StagedApi.Source
"""

if __name__ == "__main__":
    write_or_check("StagedApiSource", generate())
