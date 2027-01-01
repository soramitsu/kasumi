#!/usr/bin/env python3
"""Extract Rust's early retained receipt return and observation preparation."""
from mutation import Fragment, exactly, ident
from rust_source import body, read, reviewed_body, write_or_check


def check_collection_authorizer(engine):
    # The only repeated decision is a success on the same immutable inputs.
    # Revisit this assumption if the policy checks acquire any live dependencies.
    reviewed_body(read("crates/kasumi-engine/src/state.rs"), "fn authorize_state(",
                  "7e0de79eb3975d1132e95373a986cfe33897600f18c9773115128c94f0fc0a64")
    reviewed_body(read("crates/kasumi-types/src/lib.rs"), "pub fn allows(",
                  "6c52faef3cba6bed13b02d7ff637e8da6da7be635ad82d108ef0739fe111b1ed")
    exactly(body(engine, "fn collection_authorizer"), """
        let mut last = None;
        #[cfg(test)] let full_scan = policy_tests::FULL_SCAN.get();
        move |collection| {
          #[cfg(test)] if full_scan { last = None; }
          if last == Some(collection) { return authorize_resource(state, context); }
          authorize_state(state, context, Some(collection), action)?;
          last = Some(collection); Ok(())
        }
    """)


def ordered_prefix(engine):
    check_collection_authorizer(engine)
    p = Fragment(body(engine, "fn prepare_mutation_ordered("))
    p.take("""
        let previous = apply.current(); let revision = applied.revision; let state = &previous.state;
        let authorization = (|| {
          if command.context.tenant != state.tenant {
            return Err(Error::new(ErrorCode::Forbidden, MESSAGE));
          }
          command.context.authorization.check_admitted_at(command.timestamp_ms)?;
          authorize_resource(state, &command.context)?; lifecycle::guard(state, &command.operation)?;
          let mut authorize_write = collection_authorizer(state, &command.context, Action::Write);
          for mutation in &batch.operations { authorize_write(mutation.target().0)?; }
          let mut authorize_read = collection_authorizer(state, &command.context, Action::Read);
          for assertion in &batch.read_set {
            if let ReadAssertion::Document { collection, .. } | ReadAssertion::Collection { collection, .. }
                 = assertion {
              authorize_read(collection)?;
            }
          }
          validate_name(&command.context.principal)?; validate_name(&batch.idempotency_key)?;
          if batch.operations.is_empty() || batch.operations.len() > 256 {
            return Err(Error::new(ErrorCode::InvalidArgument, MESSAGE,));
          }
          for mutation in &batch.operations {
            let (collection, id) = mutation.target(); validate_name(collection)?; validate_name(id)?;
          }
          Ok(())
        })();
        if let Err(error) = authorization {
          return self.prepare_mutation_observation(previous, command, revision, Err(error)).map_err(Into::into);
        }
        let (key, digest, batch_bytes, lookup) = kasumi_store::ScratchOperationFailure::ordinary(|| {
          let key = staged_digest(&(&command.context.principal, &batch.idempotency_key))?.0;
          let (digest, batch_bytes) = staged_digest(batch)?; let lookup = previous.receipts.lookup(&key)?;
          if let Lookup::Found(row) = &lookup { row.validate(state)?; }
          Ok((key, digest, batch_bytes, lookup))
        })?;
    """)
    found = p.take("""
        let absent = match lookup {
          Lookup::Absent(absent) => absent,
          Lookup::Found(row) => {
            let result = if row.receipt.request_digest CAP_op digest {
              row.receipt.outcome
            } else {
              Err(Error::new(ErrorCode::CAP_error, MESSAGE,))
            };
            return self.prepare_mutation_observation(previous, command, revision, result).map_err(Into::into);
          }
        };
    """)
    return p, found


def generate():
    engine = read("crates/kasumi-engine/src/mutation_apply.rs")
    state = read("crates/kasumi-engine/src/state.rs")
    types = read("crates/kasumi-types/src/lib.rs")
    exactly(body(body(types, "impl MutationBatch"), "pub fn digest("),
            "staged_digest(self).map(|(digest, _)| digest)")
    p, found = ordered_prefix(engine)
    # The remaining Rust is the fresh-identity continuation. It cannot execute
    # after either return above, and its internal behavior is outside this module.
    p.take("let owner = match scope {")
    observe = exactly(body(engine, "fn prepare_mutation_observation("), """
        let mut next = previous.state.clone(); next.revision = revision;
        let event = audit(command, &next, if outcome.is_ok() { "committed" } else { "rejected" },);
        append_audit(&mut next, event)?;
        let accounting = previous.snapshot_accounting.updated(
          &previous.state, &next, &BTreeMap::new(), &BTreeSet::new(),)?;
        let accounting = if crate::accounting::audit_fits(&next) && accounting.fits(&next)? &&
            lifecycle::completion_fits(&next, &accounting)? {
          accounting
        } else {
          next = previous.state.clone(); next.revision = revision;
          outcome = Err(Error::new(ErrorCode::CAP_error, MESSAGE,));
          let event = audit(command, &next, "rejected"); append_audit(&mut next, event)?;
          let rejected = previous.snapshot_accounting.updated(&previous.state, &next,
              &BTreeMap::new(), &BTreeSet::new(),)?;
          if crate::accounting::audit_fits(&next) && rejected.fits(&next)? &&
            lifecycle::completion_fits(&next, &rejected)? {
            rejected
          } else {
            next = previous.state.clone(); next.revision = revision;
            previous.snapshot_accounting.clone()
          }
        };
        let candidate = Arc::new(Generation {
          state: next, receipts: previous.receipts.clone(), backup_bindings: previous.backup_bindings.clone(),
          terminals: previous.terminals.clone(), target_resolutions: previous.target_resolutions.clone(),
          indexes: previous.indexes.clone(), snapshot_accounting: accounting,
          application_selection: std::sync::OnceLock::new(), staged_documents: previous.staged_documents.clone(),
          document_sources: std::sync::OnceLock::new(), _read_reservations: vec![],
        });
        Ok(PreparedCommand {
          receipt_publication: None, generation: Some(candidate), changed: ChangedIds::new(), outcome,
        })
    """)
    # append_audit is the only other method receiving &mut next in the observer.
    exactly(body(state, "fn append_audit("), """
        let (next, hot) = audit_append_totals(state.audit_retention.next_sequence,
                                               state.audit_retention.hot_bytes, &event,)?;
        state.audits.push_back(event); state.audit_retention.next_sequence = next;
        state.audit_retention.hot_bytes = hot; Ok(())
    """)
    comparison = {"==": "=", "!=": "≠"}[found["op"]]
    return f"""-- Generated by scripts/replay.py. Rebuild with --write.
import Kasumi.ReplayTypes

namespace Kasumi.Replay.Source

def fits (c : Capacity) : Bool := c.audit && c.snapshot && c.completion

def observe (documents : Documents) (rows : Rows) (indexes : Indexes) (revision : UInt64)
    (primary fallback : Capacity) (outcome : Outcome Receipt OtherError) :
    Prepared Receipt OtherError Documents Rows Indexes :=
  let event := match outcome with | .ok _ => Audit.committed | .error _ => Audit.rejected
  let (delivered, audit) := if fits primary then (outcome, some event) else
    (.error .{ident(observe['error'])}, if fits fallback then some .rejected else none)
  ⟨delivered, documents, rows, indexes, revision, audit, [], false⟩

/-- The found row has passed validation. All fallible helpers along the chosen
    path have returned successfully; an outer replica error produces no candidate. -/
def prepare (documents : Documents) (rows : Rows) (indexes : Indexes) (revision : UInt64)
    (primary fallback : Capacity) (authorizationError : Option (Failure OtherError))
    (suppliedDigest : String) (lookup : Option (Row Receipt OtherError)) :
    Route Receipt OtherError Documents Rows Indexes :=
  match authorizationError with
  | some e => .observation (observe documents rows indexes revision primary fallback (.error e))
  | none =>
    match lookup with
    | none => .fresh
    | some row =>
      let result := if row.digest {comparison} suppliedDigest then row.outcome else .error .{ident(found['error'])}
      .observation (observe documents rows indexes revision primary fallback result)

end Kasumi.Replay.Source
"""


if __name__ == "__main__":
    write_or_check("ReplaySource", generate())
