#!/usr/bin/env python3
"""Check schema activation, administrative status and archive RPC/application paths."""
from functools import cache
from publication import at, sequence, ordered_stages
from rust_source import body, read, reviewed_body, tokens, write_or_check

FENCES = {
    ('kasumi-server/src/rpc', 'async fn activate_schema('): '05851e770ff5211640016a4cc0a30853ebf19cf9d19f1dfe1d5f68874daf3b4f',
    ('kasumi-server/src/rpc', 'async fn schema_activation_status('): 'cc62ae4c658840c41897bab74cc5a8aa9cf28b614cdac3573fa311f7d840df11',
    ('kasumi-server/src/rpc', 'async fn archive_history('): '6d6fce74cdea90fc75e4f4c3638800b0f56ae6712ceac6d12b5e9c3291f60c2f',
    ('kasumi-engine/src/schema_service', 'fn schema_acknowledgement('): 'caf61b7e5b07df5927df8881bb099f8a59049c3097937f69d83d31db8a5a599a',
    ('kasumi-server/src/api', 'pub(crate) async fn release_response<'): '3b3296c5241b2cc0dc5fb185d4748e0e383e3a5824ec2e9e3672ed6c06a305f0',
    ('kasumi-server/src/api', 'pub(crate) fn committed_release<'): '0abc8f978d27572ac55e633df689d65ed1b6b8fec894d89f72c78b4d5726a213',
    ('kasumi-engine/src/schema_service', 'pub async fn activate_schema('): '29f50cde4b2dea38886d7e7e257ef93e0a38eed04f4e9c32682dd701a6b64240',
    ('kasumi-engine/src/schema_service', 'pub fn schema_activation_response_fence('): '15d8c663049b88f9e881306ce1292c587075e04b0805f7748e6dd1aa6197bb6c',
    ('kasumi-engine/src/schema_service', 'async fn schema_activation_status_inner('): '489a916abb3055d957f6ec0eb540f0f78ce55340e3096e032f2b002e2aa59e2f',
    ('kasumi-engine/src/schema_service', 'pub async fn schema_activation_status('): 'f11407a39155cd7694c0ba1dab4c7fb9c83827d77477e99bfc80a39ac92390ec',
    ('kasumi-engine/src/schema_activation', 'pub(crate) fn lookup'): 'f0a66546b8c8229dbb6313b7eb0bd6b90666c603c17b76f608dd7e1093240d73',
    ('kasumi-engine/src/schema_activation', 'fn identity('): 'cfb5822f0848f3252f6c5ab79e4623f5501d4e79a1d3ea5023679ab81b15e1ec',
    ('kasumi-types/src/schema', 'pub fn reference('): '84e66da36ddadb2307eedee093155de69cd2bd213fd5364c07ab3a9ac300ebc4',
    ('kasumi-engine/src/schema_activation', 'pub(super) fn apply('): '603e3bb9b3718b57eb8fc3263241d97f0eb7bb4752a87bbd6c81e52d88f562f0',
    ('kasumi-engine/src/schema_activation', 'fn activate('): '37fd37a82535db17edf72dab252b30a4d68f4af6ebe78100df9e1329065af6c2',
    ('kasumi-engine/src/schema_activation', 'pub(crate) fn prepare_collection('): 'a49c65d6434783f7ce0f302a265ef9851b4a4e756f12cb1963d51f8bcdb03c21',
    ('kasumi-engine/src/schema_activation', 'pub(super) fn reject_budget('): '97aa64cf446e5bfdc77e46e8ddd6ce7c2ebdf1ba74f71f0d2225c9ebf3c81059',
    ('kasumi-engine/src/schema_activation', 'pub(crate) fn validate_admission('): 'dde5c6f68e541b1ec4788bbd242032f81465644ada25efcb5466ccb79b8028c1',
    ('kasumi-engine/src/state', 'fn prepare_command_ordered('): 'ad4b9ae4ec88514cc4cff9df99d108241643db1e9e0ccdaa87beca91d4f8cae2',
    ('kasumi-engine/src/state', 'fn apply_operation('): '32ae25d83df98c96f4b13f3112f561b339e7f241e3e6358f77e528aa2ac366ed',
    ('kasumi-engine/src/history_export', 'async fn archive_history_inner('): '028930fe19ec863cc023f066a3db591cfc88a0be2fb351f86fb43432a989e20e',
    ('kasumi-engine/src/history_state', 'pub(crate) fn validate_manifest('): '5bdafd270c3ad1dba2320aa4370568303ad761e7c4c4c0d315f20d46cd3be3f7',
    ('kasumi-engine/src/history_export', 'async fn export_history_chunk('): '40ab6fc72bd8cb274ead49588a193b1f837a99b95841f721f3eb302557b78727',
    ('kasumi-engine/src/history_export', 'async fn publish_history_object_inner('): '93cbaf6fe3f2b59cc59f5755ae419b7133103e30546382aedf1d26ad29471196',
    ('kasumi-engine/src/history_state', 'pub(crate) fn publish('): '03446e55eea638635d7a3b4e487f5320dbe59edd12803c682b0d94b8f8d360b6',
}

@cache
def file(path):
    return read(f"crates/{path}.rs")

def checked(path, decl):
    raw = file(path)
    reviewed_body(raw, decl, FENCES[path, decl])
    return body(raw, decl)

def constant(path, name):
    raw = file(path)
    key = f"pub const {name}: usize ="
    i = at(raw, key) + len(tokens(key))
    expr = "".join(raw[i:raw.index(';', i)]).replace('_','')
    a, *shift = expr.split('<<')
    return int(a) << (int(shift[0]) if shift else 0)

def generate():
    schema = "kasumi-engine/src/schema_activation"
    ss = "kasumi-engine/src/schema_service"
    history = "kasumi-engine/src/history_state"
    hx = "kasumi-engine/src/history_export"
    for name, fence in [("activate_schema","schema_activation_response_fence"),("schema_activation_status","schema_status_response_fence"),("archive_history","response_fence")]:
        row = checked("kasumi-server/src/rpc", f"async fn {name}(")
        sequence(row, "verified(&self.auth", "decode_json(", f".{name}(", "release_response(")
        at(row, f"database.{fence}(")
    sequence(checked(ss, "fn schema_acknowledgement("), "ErrorCode::Conflict | ErrorCode::Unauthorized", "ErrorCode::UnknownOutcome", "else { error }")
    sequence(checked("kasumi-server/src/api","pub(crate) async fn release_response<"), "fence.check()", "if mutation", "committed_release(release)?", "Ok(response)")
    at(checked("kasumi-server/src/api","pub(crate) fn committed_release<"), "ErrorCode::UnknownOutcome")
    sequence(checked(ss,"pub async fn activate_schema("), "Operation::ActivateSchema(","self.audit_result(", "self.audit_write_result(")
    sequence(checked(ss,"pub fn schema_activation_response_fence("), "request.reference()", "ReadAssertion::Before", "schema_read_response_fence(", "schema::lookup(", "fence.check()")
    sequence(checked(ss,"async fn schema_activation_status_inner("), "self.barrier()", "schema::validate_admission(", "let record = crate::state::schema::lookup(",
             "request_digest: record.request_digest.clone()", "outcome: record.outcome.clone()", "self.release_collections(", "schema::lookup( &self.engine", "Ok(status)")
    sequence(checked(ss,"pub async fn schema_activation_status("), "self.schema_status_response_fence(", "self.schema_activation_status_inner(", "self.audit_result(", "fence.check()?")
    sequence(checked(schema,"pub(crate) fn lookup"), "authorize_discovery_state(", "!valid_digest(", "identity(&context.principal", "for collection in &record.collections",
             "for collection in &record.read_collections", "record.request_digest != reference.request_digest", "Ok(record)")
    sequence(checked(schema, "fn identity("), "validate_name(principal)", "validate_name(activation_id)", "staged_digest(&(principal, activation_id))")
    at(checked("kasumi-types/src/schema", "pub fn reference("), "request_digest: staged_digest(self)?.0")
    inner = checked(schema,"pub(super) fn apply(")
    sequence(inner, "authorize(state", "identity(&context.principal", "request.reference()", "state.schema_activations.contains_key(&key)", "lookup(state, context, &reference)?.outcome.clone()",
             "request.changes.is_empty()", "if !collections.insert(", "let mut next = state.clone()", "validate_admission(&next", "activate(&mut next",
             "Err(ReadFailure::Source(error)) =>", "if !changed", "let record = StoredSchemaActivation", ".checked_add(PERMANENT_OUTCOME_HEADROOM)",
             "store(&mut next, key, record)?", "*state = next")
    activate = checked(schema,"fn activate(")
    sequence(activate,"state.incarnation != request.expected_incarnation", "state.schema_epoch != request.expected_schema_epoch", "for change in &request.changes",
             "collection.data_epoch != *expected_data_epoch", "prepare_collection(", ".insert(definition.name.clone(), collection)", "validate_metadata_budget(",
             "state.schema_epoch = next_policy_epoch(", "state.policy_epoch = next_policy_epoch(")
    sequence(checked(schema,"pub(crate) fn prepare_collection("), "if definition.retention_class", "collection.definition.retention_class != definition.retention_class",
             "!collection.archived_documents.is_empty()", "if create && current.is_some()", "if !create && current.is_none()", "collection.definition.write_mode == CollectionWriteMode::AppendOnly",
             "let documents = current", "data_epoch: current.map_or(0, |collection| collection.data_epoch)", "validate_collection(&source)")
    sequence(checked(schema,"pub(super) fn reject_budget("), "!previous.schema_activations.contains_key(", "next.schema_activations.get(", "record.outcome = Err(error.clone())", "store(rejected, key, record)")
    at(checked(schema,"pub(crate) fn validate_admission("), "MAX_SCHEMA_READ_ASSERTIONS")
    ordered = checked("kasumi-engine/src/state","fn prepare_command_ordered(")
    sequence(ordered,"apply_operation(", "error.code == ErrorCode::Corruption", "Err(ReadFailure::Source(error))", "if !crate::accounting::audit_fits(&next)")
    sequence(checked("kasumi-engine/src/state","fn apply_operation("), "Operation::PublishHistoryArchive(request)", "history::publish(state",
             "Operation::ActivateSchema(request) => schema::apply(")
    exported = checked(hx,"async fn archive_history_inner(")
    sequence(exported, "state.history_archives.get(&request.archive_id)", "manifest.collection != request.collection", "manifest.cutoff_revision != request.cutoff_revision",
             "manifest.destination != request.destination", "revision: existing.published_revision", "self.archive_flights.claim(&request)", "if selected_count == 0",
             "let object_ids = ArchiveObjectIds::new(", "if !chunk.documents.is_empty()", "validate_manifest(&manifest)", ".publish_history_object_inner(",
             ".submit_input_observed(", "Operation::PublishHistoryArchive(")
    sequence(checked(history,"pub(crate) fn validate_manifest("), "manifest.chunks.is_empty()", "let mut previous", "if chunk.first_id > chunk.last_id",
             "previous.is_some_and(|id| id >= chunk.first_id.as_str())", "!object_ids.insert(&chunk.object_id)", "previous = Some(&chunk.last_id)", "count != manifest.document_count")
    sequence(checked(hx, "async fn export_history_chunk("), "let plaintext_sha256 = hex::encode(Sha256::digest(&bytes))",
             ".publish_history_object_inner(", "Some(MAX_ARCHIVE_CHUNK_BYTES)", "ciphertext_sha256: published.ciphertext_sha256")
    obj = checked(hx,"async fn publish_history_object_inner(")
    sequence(obj, "require_unfenced_catalog(", "let expected_plaintext = hex::encode(Sha256::digest(&plaintext))", ".encrypt_backup_with_id(",
             "destination.put(", "if let Some(role_bytes) = adopt_within", "destination.get(id, limit)", ".decrypt_backup_object_and_visit_keys(",
             "if let Some(version) = fenced", "if hex::encode(Sha256::digest(&verified.snapshot)) != expected_plaintext", "ciphertext_sha256: verified.ciphertext_sha256")
    published = checked(history,"pub(crate) fn publish(")
    sequence(published,"validate_manifest(manifest)", "state.history_archives.get(&manifest.archive_id)", "existing.manifest != *manifest",
             "existing.manifest_object_id != request.manifest_object_id", "existing.manifest_ciphertext_sha256 != request.manifest_ciphertext_sha256",
             "revision: existing.published_revision", "manifest.source_incarnation != state.incarnation", "request.expected_schema_epoch != state.schema_epoch",
             "request.expected_policy_epoch != state.policy_epoch", "manifest.cutoff_revision > state.revision", "history_archives.len() >= state.limits.history.max_archive_segments",
             "collection.definition.retention_class !=", "index.text.is_some()", "document.version() <= manifest.cutoff_revision", "eligible.len() != manifest.document_count",
             "if source_bytes > MAX_ARCHIVE_SOURCE_BYTES", "for (index, descriptor) in manifest.chunks.iter().enumerate()", ".range(descriptor.first_id.clone()..=descriptor.last_id.clone())",
             "documents.len() != descriptor.document_count", "let measured = staged_digest(&chunk)", "digest != descriptor.plaintext_sha256", "version: document.version",
             "if moved.len() != eligible.len()", "let mut staged = state.clone()", "collection.archived_documents.contains_key(&id)", ".insert(id.clone(), Arc::new(reference))",
             "collection.documents.remove(&id)", "published_revision: revision", "*state = staged")
    cutoff_start = at(published, ".filter(|(_, document)| document.version()") + len(tokens(".filter(|(_, document)| document.version()"))
    cutoff_op = {"<=": "≤"}[published[cutoff_start]]
    closed = tokens("descriptor.first_id.clone()..=descriptor.last_id.clone()")
    assert published[at(published, ".range(") + 3:][:len(closed)] == closed
    steps = ordered_stages(activate, [("validate_metadata_budget(", "metadata"), ("state.schema_epoch = next_policy_epoch(","schema"), ("state.policy_epoch = next_policy_epoch(","policy")])
    bounds = [(n,constant("kasumi-types/src/schema",r)) for n,r in [('maxChanges','MAX_SCHEMA_CHANGESET_COLLECTIONS'),('maxReads','MAX_SCHEMA_READ_ASSERTIONS'),('maxBytes','MAX_SCHEMA_CHANGESET_BYTES')]]
    return ('-- Generated by scripts/schema_history_api.py.\nnamespace Kasumi.SchemaHistoryApi.Source\n'
            + ''.join(f'def {n} : Nat := {v}\n' for n,v in bounds) +
            f'def eligibleAt (version cutoff : UInt64) : Bool := version {cutoff_op} cutoff\n' +
            'def closedInterval (first last id : String) : Bool := decide (first ≤ id ∧ id ≤ last)\n' +
            'inductive Finish where | metadata | schema | policy\n  deriving DecidableEq\n'
            + 'def finishing : List Finish := [' + ', '.join('.'+s for s in steps) + ']\nend Kasumi.SchemaHistoryApi.Source\n')

if __name__ == "__main__":
    write_or_check("SchemaHistoryApiSource",generate())
