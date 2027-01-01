#!/usr/bin/env python3
"""Extract native no-roll foreground KV commit barriers and reopen decisions.

The reviewed bodies bind branch control flow not handled by this small
translator. The emitted write/fence program orders its nodes by Rust call
positions, expanding the call graph from Core::commit.
"""
from functools import cache
from mutation import exactly
from publication import at, sequence
from rust_source import body, read, reviewed_body, write_or_check

# Token digests of the reviewed effectful callers and recovery parser.
REVIEWS = {
    ('segment', 'pub(crate) fn validate_directory_anchor(', None): "1a60157130e747a554c9ee0a64974dc25b8bfb6825a918e51975d08d905d4af1",
    ('segment', 'fn read_body(', None): "7b378ae8ab19791415cc910e714f8d828ff76b3a6e53b7d9338e85096922fc59",
    ('tables', 'fn publish( &mut self, created:', None): "0a6d47fdeddaf7e4a4afdf1bb581a36ccfc8c65957a415eb2e23d1916e123ef7",
    ('tables', 'fn commit_inner_with_writer(', None): "061a8d767a0a90393213fbc4c8951191240682957e75c526a097bb191bd51028",
    ('tables', 'pub fn commit(mut self)', None): "722255ff50cd0c8c1b139654da9ba7245ce0fc309ac0f19f7890e61dd229be86",
    ('core', 'pub fn commit(', None): "a2c84b8ca7905fb2f7b377d27323bd2b0149401ee28c9cfd4399f6f00c37076a",
    ('core', 'fn run_admission<T>(', 'impl Shared'): "5959d56fcc41e7e902ac3faf19c5f18ca69e2a0cd8cf9dd9099fa266eea6abf6",
    ('core', 'fn check_owner(', 'impl Shared'): "0b64dbf2069d3535019a40b12550436a8648b5d5a1206faad503aba9f1a0c173",
    ('disk_state', "pub(crate) fn plan_commit<'a>(", None): "c6cbd19b4e562648527862403f0e34afaf838f214544f6fcb7144e5f0d73161f",
    ('disk_state', "fn preflight_commit<'a>(", None): "027bcd65a7822827fdf915fecd7e6d458d1034be8a356846d2be4161713b6480",
    ('disk_state', 'pub(crate) fn stage(', None): "d07d4cfae8248c69e673eebc2b4119b0760ed479b79ad2f5253645cb61c7bc55",
    ('disk_state', 'pub(crate) fn restore_writer(', None): "d833209b70aecbfb19083217f2426dfea7ec14e52f068f38e7174f157846b324",
    ('disk_state', 'fn finish_operation<T>(', None): "fbe38fd4acaafe7ea9212ea30e2d6c9c7e780592fcf98ab6927958eee5076881",
    ('disk_state', 'fn prepare_staged(', None): "3c6b675a0882342c3477c8e3e16479b83eefc1fa0ec0251de6a205638a290cdc",
    ('directory_paths', 'pub(crate) fn try_set_paths(', None): "73c457dcb4c9f31217ce5b20ce85319604a31b492930d1b084768ba0d3ed26e9",
    ('directory_paths', 'fn apply(', None): "7811eeb36a9c627d6e8efd5e268e2515ecac6fb001f4cb3725bd14c6c985a0bd",
    ('directory_paths', 'fn plan(', None): "fef6654626e14f1ed6cb47bf705249cd6cd34f36fd4545162ab09346e46e4058",
    ('directory_paths', 'fn plan_leaf(', None): "1fe8eb9b63a0cd627a53a4469e98a93f5430cf78241f04f4e83e1d8ac39f2701",
    ('directory_paths', 'fn copy(', None): "eef11d2b5d2dfb0fadc260e745cf6955082ee6ece5a1aaf87073449966c5f149",
    ('directory_paths', 'fn edit_leaf(', None): "fc2e26c8bb7ee9cf92c9fc8540f96d7ca37caa82b4f85e5009a0e7b9da970a1d",
    ('segment', 'fn write_operations(', None): "95b5dd2f5ffdc75d10eb5321f028e200775be8e31061a03d4ad6ff24f499fab4",
    ('segment', 'fn write_commit(', None): "0f40b58161e8001d1183d7f26157b092dd79d6ab7df1ff2ad2e403cbc46282f9",
    ('directory_update', 'pub(crate) fn finish(&mut self, root:', None): "2d5b9cc3553f3dc17a9dc7226024b51d9353cc8dcc65c47f9688bddcc9096f32",
    ('root', 'fn publish(', None): "a425dd025c59ed8d8ea544bf93ecf96daa7f373bf8a6fd91ffb87aeedaf33c8a",
    ('segment', 'pub(crate) fn prepare_batch(', None): "970a000df582c16c92f1e821c9f1371f95873a720adbd5171378cb5645042f73",
    ('segment', 'pub(crate) fn finish_batch(', None): "c7fbba9f33ad0b77f95fc0041da544bad98477ca41c77d37e9058a41e27023ed",
    ('disk_state', 'pub(crate) fn publish_root(', None): "3f68f29feec99c6b0e652d4df1499b19a1c44fc6868a2439420eece57c753a1c",
    ('disk_state', 'fn publish_staged(', None): "8ee7efa40ff5c12ded65d0ad9ea407ac83905ff9aa88e02cbac9216cba0c056a",
    ('root', 'pub(crate) fn publish_root(', None): "3c6c01e7e91daf5db5ec093a09451126134ebcc41189dfbc7f8d9e6dfd1d34f9",
    ('arena', 'fn sync_pages_ordered(', None): "685e695637ed897cae1d5f37549f930fa1e4cd43315c90b258aa6f5a64e65260",
    ('arena', 'fn sync_active(', None): "c167af77879c950cf1ae8854fc756175e97dbb4e27d01b009186a94c2bcddbd0",
    ('arena', 'fn flush(', None): "54becc39d2c6ebe944d8e0036036f34606fb0dab819a060a8c7224fb94c04d2c",
    ('arena', 'pub(crate) fn with_write_batch<T>(', None): "5e4e87bb619195fb40c3cae12b74284983b4350c47912b21ae8f32fd7966406e",
    ('disk_opening', 'pub(crate) fn open(', None): "527dd0e2fad292ef96f8b3e5bbefe36dfaba494cc7565f0a8304137d19a22755",
    ('root', 'pub(crate) fn select_root(', None): "039f46ac190b57dbd248bae07eded5e621f2d01a835c0cb114b99fdb6618cc4c",
    ('root', 'fn read_selection(', None): "b09a1fed88974186be77c9dda3a83d69332a70ed23906e192a29dfb70bda6330",
    ('root', 'fn select_root_images(', None): "581eef6f16bcd696d260d9eea8dd224ab15dd65a9fed4ffdca6a2778649ff201",
    ('root', 'fn decode_slot(', None): "4accebd599b4c69ecde72b61c8f4cb457f852c95be7d83091f26f636d0c647c0",
    ('segment', 'fn record(', "impl Replay<'_>"): "988aac27b266d209e609e67149cd7af5944f694301b1f676070cff8d4362443c",
    ('segment', 'fn commit(', "impl Replay<'_>"): "e2b3ee932c42b78456a3c858afb9314c0b2e22f90b6bfdc542363714ac43d059",
    ('segment', 'pub(crate) fn replay_roots(', None): "5d044886b5f2a85ca9c3503b32271343c70f5b9c20e25e17a8ec5a780b885dce",
    ('segment', 'fn replay_with_policy(', None): "2da342af3de9acc93976982724cc3f4c9cee057573399abbb2a5a0e18e4d1cb2",
    ('segment', 'fn check_interrupted_write(', None): "7078980d0d1aac0e96d5d6283b5b5c7ed64f1eb5cf9cd5845117371641f34982",
}


def generate():
    cached_read = cache(read)
    def load(file, decl, scope=None):
        raw = cached_read("crates/kasumi-kv/src/" + file + ".rs")
        if scope:
            raw = body(raw, scope)
        reviewed_body(raw, decl, REVIEWS[file, decl, scope])
        return body(raw, decl)

    def ordered(src, parts):
        return [event for _, block in sorted((at(src, expr), events) for expr, events in parts)
                for event in block]

    core = load("core", "pub fn commit(")
    # The gate spans planning, detached private I/O, cursor return, root
    # publication and adoption. Only the detached step emits batch effects.
    sequence(core, "let _gate = self.gate()?", ".plan_commit(operations)",
             "planned.stage()", "self.shared.lock_state()", "disk.restore_writer(staged)",
             "self.check_owner()", "return Err(unknown(error))", "prepared.publish_root()",
             ".complete_commit(prepared, operations)")
    # The prepublication check fences an admission unwind before returning
    # an unknown outcome. It introduces no new storage effects.
    exactly(body(cached_read("crates/kasumi-kv/src/core.rs"), "pub(crate) fn check_owner("),
            "self.shared.run_admission(|| self.shared.check_owner())")
    sequence(load("core", "fn run_admission<T>(", "impl Shared"),
             "catch_unwind(", "work()?", "CoreError::panicked(", "self.fence()")
    sequence(load("core", "fn check_owner(", "impl Shared"),
             "self.fenced.load(", "self.admission.check_owner()", "self.fence()")
    sequence(load("disk_state", "pub(crate) fn plan_commit<'a>("),
             ".preflight_commit(operations, &mut stage)", "std::mem::replace(&mut self.writer",
             "Ok(PrivateCommit { writer, plan })")
    sequence(load("disk_state", "fn preflight_commit<'a>("),
             "DirectoryWriteWorkspace::for_tree_edits(", "let witness = self.selection_witness()", "self.prepare_cache_publication(operations.len())",
             "self.writer.transaction_space(", "PendingPages::for_transaction(operations.len(), workspace_bytes - values_bytes)",
             "Ok(CommitPlan {", "page_batch, _workspace,")
    sequence(load("disk_state", "pub(crate) fn stage("), "owner.check()?",
             ".prepare_staged(&mut self.writer, &mut stage)", "owner.check().map_err(CoreError::into_unknown_commit)",
             "owner.finish_operation(self.writer.is_fenced(), result)")
    sequence(load("disk_state", "fn finish_operation<T>("), "if writer_fenced ||",
             "self.failed.store(true, Ordering::Release)")
    exactly(load("disk_state", "pub(crate) fn restore_writer("),
            "self.writer = staged.writer; staged.result")
    prep = load("disk_state", "fn prepare_staged(")
    sequence(prep, "reserve_transaction(", "writer.prepare_batch(", "mutator.finish(root)",
             "writer.finish_batch(", ".stage_install(witness.source, commit)")
    # Plan the entire run before appending. A verified delete miss can
    # share a changed leaf, but cannot make a leaf count as superseded.
    # On refusal, discard the observations before retrying a fitting
    # prefix. The ordinary editor handles only the unsupported run.
    sequence(prep, "mutator.try_set_paths(", "std::ops::ControlFlow::Continue(next)",
             "end_step(true)?", "applied = path_end", "std::ops::ControlFlow::Break(leaf) => { end_step(false)?",
             "ordinary_end = applied + leaf.end", "path_end = applied + leaf.start",
             "if leaf.start == 0", "while applied < ordinary_end", "mutator.try_set_leaf_batch(",
             "mutator.set(", "mutator.finish(root)", ".finish_batch(")
    sequence(load("directory_paths", "pub(crate) fn try_set_paths("),
             "self.validate_edit_batch(", "paths.apply(reference, self.buffers, previous)")
    sequence(load("directory_paths", "fn apply("), "if let Some(refused) = self.plan(",
             "return Ok(std::ops::ControlFlow::Break(refused))", "self.copy(",
             "Ok(std::ops::ControlFlow::Continue(DirectoryRoot {")
    sequence(load("directory_paths", "fn plan("), "self.load(", "if run.start == 0",
             "self.first_path[usize::from(info.level)] = Some((reference, info))",
             "let fits = self.plan_leaf(", "return Ok((!fits).then_some(run))", "first = Some(route)",
             "self.plan(route.reference, route.span, start..end, below, previous)?",
             "return Ok(Some(refused))", "if let Some(route) = first",
             "return self.plan(route.reference, route.span, 0..route.end, below, previous)", "Ok(None)")
    sequence(load("directory_paths", "fn plan_leaf("),
             "if old.is_none() && edit.value.is_none() && self.allow_missed_deletes",
             "previous[index] = None", "continue", "changed = true", "Ok(changed)")
    # The leaf edit skips misses. Recursive copies append children before
    # their parent, and the outer finish supplies the page barrier.
    sequence(load("directory_paths", "fn edit_leaf("),
             "if let Some(value) = edit.value", "else if start != end", "info.count -= 1")
    sequence(load("directory_paths", "fn copy("), "match self.first_path[usize::from(span.level)]",
             "if run.start == 0 && reference == old => info", "_ => self.load(page, reference, span)?",
             "self.edit_leaf(", "self.copy(", "self.editor.append_rewritten_page(page)?")
    operations = load("segment", "fn write_operations(")
    finish = load("segment", "fn write_commit(")
    directory = load("directory_update", "pub(crate) fn finish(&mut self, root:")
    root = load("root", "fn publish(")
    # Normalize the even/odd generation choice to first and mirror. Starting
    # with two intact equal copies excludes the optional restoration prefix.
    exactly(body(read("crates/kasumi-kv/src/root.rs"), "fn for_generation("),
            "if generation.is_multiple_of(2) { Self::A } else { Self::B }")
    at(root, "!mirrored && slot == first")
    at(root, "if !is_successor(previous, next)")
    # RootRecovery inserts these two callbacks before the first successor write
    # when that write would overwrite the only intact predecessor copy.
    exactly(body(root, "if restore"),
            "backend.write_root(first.other(), &previous.encode()?)?; backend.sync_root()?;")
    sequence(root, "let first = RootSlot::for_generation(next.generation)",
             "if superblock == *previous", "!mirrored && slot == first", "if restore",
             "backend.write_root(first, &bytes)", "backend.sync_root_ordered()",
             "backend.write_root(first.other(), &bytes)", "backend.sync_root().map_err")
    ops_program = ordered(operations, [
        ("self.flush(backend)?", [".write .ops"]),
        ("backend.sync_ordered(GroupFile::segment(active))?", [".barrier .ops"]),
    ])
    sequence(operations, "ops.update(header)", "ops.update(&record.inline)", "ops.update(record.value)",
             "self.stage(backend, &header)?", "self.stage(backend, &record.inline)?", "self.stage(backend, record.value)?")
    at(directory, "self.backend.sync_pages_ordered()")
    # A page write can cover a contiguous run of private pages. The arena
    # must drain the last run before the existing no-roll pages barrier.
    sequence(prep, "self.arena.with_write_batch(page_batch", "mutator.finish(root)", ".finish_batch(")
    sequence(load("arena", "pub(crate) fn with_write_batch<T>("),
             "writer.pending = pending", "let result = edit()", "drop(scope)")
    sequence(load("arena", "fn flush("), "arena.backend.write(", "self.bytes.clear()")
    sequence(load("arena", "fn sync_active("), "pending.flush(self, active)?", "self.backend.sync_ordered(file)?")
    log_program = ordered(finish, [
        ("backend.write(file, self.end, &record)?", [".write .directory"]),
        ("backend.sync_ordered(file)?", [".barrier .directory"]),
        (".write(file, self.end, &commit)", [".write .marker"]),
        ("backend.sync_ordered(file).map_err(CoreError::unknown_io)?", [".barrier .marker"]),
    ])
    prepare_program = ordered(prep, [
        (".prepare_batch(self.owner.backend.as_ref(), operations, &mut roll)", ops_program),
        ("let mut root = witness.source;", [".write .pages"]),
        ("mutator.finish(root)", [".barrier .pages"]),
        (".finish_batch(self.owner.backend.as_ref(), prepared, root, &mut roll)?", log_program),
    ])
    root_program = ordered(root, [
        (".write_root(first, &bytes)", [".write .first"]),
        ("backend.sync_root_ordered().map_err", [".barrier .first"]),
        (".write_root(first.other(), &bytes)", [".write .mirror"]),
        ("backend.sync_root().map_err", [".fullSync"]),
    ])
    program = ordered(core, [("planned.stage()", prepare_program),
                             ("prepared.publish_root()", root_program)])
    # Connect each call edge to the method whose effects were expanded.
    for file, decl, expr in [
        ("segment", "pub(crate) fn prepare_batch(", "self.write_operations(backend, operations, roll, values, start)"),
        ("segment", "pub(crate) fn finish_batch(", "self.write_commit("),
        ("disk_state", "pub(crate) fn publish_root(", "self.owner.publish_staged(&self.root)"),
        ("disk_state", "fn publish_staged(", "publish_root(self.backend.as_ref(), &staged.previous, &staged.next)"),
        ("root", "pub(crate) fn publish_root(", "publish(backend, previous, next)"),
        ("arena", "fn sync_pages_ordered(", "self.sync_active(true)"),
        ("arena", "fn sync_active(", ".sync_ordered(")
    ]:
        at(load(file, decl), expr)

    state_open = load("disk_opening", "pub(crate) fn open(")
    sequence(state_open, "select_root(", "let mut selected = superblock.directory()",
             "validate_directory_anchor(backend.as_ref(), group_id, selected, &start)?",
             "let end = replay_roots(", "selected = batch.directory_root", "end.discard_tail(",
             "if selected.generation != start.batch_seq", "state.selected = selected")
    sequence(load("root", "pub(crate) fn select_root("), "backend.sync_root()?", "read_selection(backend)")
    sequence(load("root", "fn read_selection("), "backend.read_root(RootSlot::A", "backend.read_root(RootSlot::B",
             "select_root_images(&a, &b)")
    select = load("root", "fn select_root_images(")
    sequence(select, "decode_slot(a)?", "decode_slot(b)?", "if a.group_id != b.group_id",
             "if a.generation == b.generation", "if a != b", "return selected(a, RootSlot::A, true)",
             "if a.generation > b.generation", "RootSlot::for_generation(newer.generation) != newer_slot",
             "if !is_successor(&older, &newer)", "selected(newer, newer_slot, false)")
    at(select, "(SlotImage::Valid(valid), SlotImage::Invalid) => selected(valid, RootSlot::A, false)")
    at(select, "(SlotImage::Invalid, SlotImage::Valid(valid)) => selected(valid, RootSlot::B, false)")
    at(select, '(SlotImage::Invalid, SlotImage::Invalid | SlotImage::Unwritten) => Err(')
    at(load("root", "fn decode_slot("), "le_u32(&bytes[CHECKSUM_AT..]) != crc32c(&bytes[..CHECKSUM_AT])")
    replay = load("segment", "fn record(", "impl Replay<'_>")
    sequence(replay, "if reader.remaining() < RECORD_HEADER_BYTES as u64", "decode_record_header(",
             "if u64::from(head.body_len) > reader.remaining()", "if head.kind == RecordKind::Commit",
             "if crc32c(&body) != head.body_crc", "self.commit(", "return Ok(Scanned::Commit)")
    checks = load("segment", "fn commit(", "impl Replay<'_>")
    sequence(checks, ".filter(|pending| pending.batch_seq == batch_seq)", "if pending.op_count != body.op_count as usize",
             "if ops_sha256 != body.ops_sha256", "if directory_root.encode()? != body.directory",
             "if chain != body.chain_sha256", "visit(ReplayedBatch")
    at(load("segment", "pub(crate) fn replay_roots("), "directory_root: batch.directory_root")
    scanner = load("segment", "fn replay_with_policy(")
    sequence(scanner, "replay.record(&mut reader", "Scanned::Commit => resume = reader.pos()",
             "replay.check_torn_tail(file, segment_id, at, len)?", "end.torn_at = Some(at)")
    tail = load("segment", "fn check_interrupted_write(")
    sequence(tail, "if head.kind == RecordKind::Commit || end > len", "self.pending_commit(position)",
             "if is_commit", ".zip(written)", "byte != 0 && byte != written", "return Ok(())")
    anchor = load("segment", "pub(crate) fn validate_directory_anchor(")
    sequence(anchor, "root.generation != start.batch_seq", "checked_sub(COMMIT_RECORD_BYTES as u64)",
             "head.kind == RecordKind::Commit && head.batch_seq == start.batch_seq",
             "if head.body_crc != crc32c(body)", "if commit.directory != encoded || commit.chain_sha256 != start.chain")
    payload = load("segment", "fn read_body(")
    sequence(payload, "reader.read_exact(&mut inline)?", "ops.update(&inline)",
             "reader.read_exact(&mut chunk[..take])?", "ops.update(&chunk[..take])")
    at(replay, "pending.ops.update(header);")
    at(load("tables", "fn publish( &mut self, created:"), "self.inner.core.commit(&operations)")
    at(load("tables", "fn commit_inner_with_writer("), "self.publish(created, writes)")
    at(load("tables", "pub fn commit(mut self)"), "self.commit_inner()")
    node = cached_read("crates/kasumi-store/src/node_file/segment_group.rs")
    exactly(body(node, "fn root_offset("), """
        let index = match slot {RootSlot::A => 0, RootSlot::B => 1,};
        (HEADER_BYTES + index * ROOT_SLOT_BYTES) as u64
    """)
    for nm, effect in [("write_root", "write_all_at(bytes, root_offset(slot))"),
                       ("sync_root", "root.sync_all()"), ("sync_root_ordered", "root.sync_ordered()"),
                       ("sync_ordered", "handle.sync_ordered()")]:
        at(body(node, "pub(crate) fn " + nm + "("), effect)
    # The actual checksum, codec and small commit-record lengths are fixed.
    src = read("crates/kasumi-kv/src/segment.rs")
    for expr in ["const RECORD_HEADER_BYTES: usize = 36;", "const COMMIT_BODY_BYTES: usize = 72 + DIRECTORY_ROOT_BYTES;",
                 "const COMMIT_RECORD_BYTES: usize = RECORD_HEADER_BYTES + COMMIT_BODY_BYTES;"]:
        at(src, expr)
    at(read("crates/kasumi-kv/src/directory.rs"), "const DIRECTORY_ROOT_BYTES: usize = 96;")
    return f"""-- Generated by scripts/durable.py from native commit and reopen.
namespace Kasumi.Durable

inductive Region where | ops | pages | directory | marker | first | mirror deriving DecidableEq, Repr
inductive Action where | write (r : Region) | barrier (r : Region) | fullSync deriving DecidableEq, Repr
inductive Image where | prior | torn | complete deriving DecidableEq, Repr
inductive Generation where | prior | next deriving DecidableEq, Repr

namespace Source
def program : List Action := [{", ".join(program)}]
def commitBytes : Nat := 36 + (72 + 96)

/-- The no-roll tail ends at a prefix of the one canonical commit frame.
    Replay first needs its complete header, then its complete body. -/
def scanMarker (present : Nat) : Image :=
  if present = 0 then .prior
  else if present < 36 then .torn
  else if 72 + 96 > present - 36 then .torn
  else .complete

/-- Decoded recovery anchor for a valid adjacent successor of an existing
    mirrored root. first is the parity-selected slot for the successor. -/
def anchor : Image → Image → Option Generation
  | .prior, .prior | .prior, .torn | .torn, .prior => some .prior
  | .complete, .complete | .complete, .prior | .complete, .torn | .torn, .complete => some .next
  | .prior, .complete | .torn, .torn => none

/-- The fields recovered from log replay and the last complete commit body. -/
structure Binding where
  seq : UInt64
  count : Nat
  opsDigest : List UInt8
  encodedRoot : List UInt8
  chain : List UInt8
  deriving DecidableEq

def confirms (pending record : Binding) : Bool :=
  pending.seq == record.seq && pending.count == record.count &&
  pending.opsDigest == record.opsDigest && pending.encodedRoot == record.encodedRoot &&
  pending.chain == record.chain

/-- An encoded operation contributes its header, inline prefix and value to
    the writer's stream. Recovery reads the same body in bounded chunks.
    hash denotes SHA-256 on the concatenated bytes, independent of chunking. -/
structure OpBytes where
  header : List UInt8
  inlineBytes : List UInt8
  value : List UInt8

structure Input where
  seq : UInt64
  root : List UInt8
  ops : List OpBytes

abbrev Chain := UInt64 → Nat → List UInt8 → List UInt8 → List UInt8
abbrev Hash := List UInt8 → List UInt8

def writer (hash : Hash) (chain : Chain) (batch : Input) : Binding :=
  let sum := hash (batch.ops.flatMap (fun o => (o.header ++ o.inlineBytes) ++ o.value))
  ⟨batch.seq, batch.ops.length, sum, batch.root, chain batch.seq batch.ops.length sum batch.root⟩

def reader (hash : Hash) (chain : Chain) (batch : Input) : Binding :=
  let sum := hash (batch.ops.flatMap (fun o => o.header ++ (o.inlineBytes ++ o.value)))
  ⟨batch.seq, batch.ops.length, sum, batch.root, chain batch.seq batch.ops.length sum batch.root⟩

/-- Old anchors scan forward; a new anchor verifies the immediately preceding
    commit record against the sequence, root and chain in the selected slot. -/
def reopen (media : Region → Image) (pending record selected : Binding) : Option Generation := do
  let start ← anchor (media .first) (media .mirror)
  match start with
  | .prior =>
    if media .marker = .complete then
      if media .ops = .complete && media .directory = .complete && confirms pending record
        then some .next else none
    else some .prior
  | .next =>
    if media .marker = .complete && record.seq == selected.seq &&
        record.encodedRoot == selected.encodedRoot && record.chain == selected.chain
      then some .next else none

end Source
end Kasumi.Durable
"""


if __name__ == "__main__":
    write_or_check("DurableSource", generate())
