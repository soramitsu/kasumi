#!/usr/bin/env python3
"""Extract fresh ordinary mutation candidate selection, including rollback."""
from mutation import Fragment, exactly, ident
from replay import ordered_prefix
from rust_source import body, read, write_or_check


def generate():
    src = read("crates/kasumi-engine/src/mutation_apply.rs")
    p, _ = ordered_prefix(src)
    p.take("""
      let owner = match scope {
        ApplyScope::Committed { .. } => previous.receipts.clone(),
        #[cfg(any(test, feature = "test-utils"))]
        ApplyScope::Fixture(disk) => previous.receipts.fixture_owner(disk, state)?,
      };
      kasumi_store::ScratchOperationFailure::ordinary(|| {
        let mut reserved = state.clone(); reserved.revision = revision;
        let permit = match Permit::prepare(&reserved, command, batch, applied, digest) {
          Ok(permit) => permit,
          Err(error) if error.code == ErrorCode::QuotaExceeded => {
            return self.prepare_mutation_observation(previous, command, revision, Err(error),);
          }
          Err(error) => return Err(error.into()),
        };
        reserved.mutation_receipt_head = permit.maximum_head.clone();
        let committed_audit = audit(command, &reserved, "committed");
        append_audit(&mut reserved, committed_audit.clone())?;
        let accounting = previous.snapshot_accounting.updated(state, &reserved, &BTreeMap::new(), &BTreeSet::new(),)?;
    """)
    pre = p.take("""
        if !crate::accounting::audit_fits(&reserved) || !accounting.fits(&reserved)? ||
             !lifecycle::completion_fits(&reserved, &accounting)? {
          return self.prepare_mutation_observation(previous, command, revision,
            Err(Error::new(ErrorCode::CAP_code, MESSAGE,)),);
        }
        drop(reserved);
        let mut next = state.clone(); next.revision = revision;
        apply.begin_mutation_change_tree(batch)?; let changed = batch_changes(batch);
        let attempt = (|| -> SourceResult<WriteReceipt> {
          let receipt = apply_batch(&mut next, batch, revision, command.timestamp_ms, &previous.indexes,
                                    previous.document_resolver(),)?;
          crate::application_structured::unique::validate_ordinary(previous, &next, &changed,
                           self.application_sources.get(), apply.prior_group_claims(),)?;
          crate::change_feed_state::append(state, &mut next, &changed)?;
          Ok(receipt)
        })();
        let attempt = match attempt {
          Err(ReadFailure::Source(error)) => return Err(error.0),
          Err(ReadFailure::Query(error)) if error.code == ErrorCode::Corruption => { return Err(error.into()); }
          Err(ReadFailure::Query(error)) => Err(error),
          Ok(receipt) => Ok(receipt),
        };
        if let Ok(receipt) = attempt.as_ref() {
          let outcome = Ok(receipt.clone());
          let pending = permit.finalize(&owner, &absent, &mut next, &outcome, applied)?;
          append_audit(&mut next, committed_audit)?;
          let accounting = previous.snapshot_accounting.updated(state, &next, &changed, &BTreeSet::new(),)?;
          if crate::accounting::audit_fits(&next) && accounting.fits(&next)? &&
             lifecycle::completion_fits(&next, &accounting)? {
            let indexes = Arc::new(crate::index_source::update_with_resolvers(
              &previous.indexes, state, &next, &changed, previous.document_resolver(),
              previous.document_resolver(), self.text_residency(),).map_err(crate::index_source::into_anyhow)?,);
    """)
    select_receipts = """
        let (receipts, receipt_publication) = match self.application_sources.get() {
          Some(roots) => pending.prepare_publication(roots)?,
          None => (pending.stage()?, None),
        };
    """
    p.take(select_receipts)
    def candidate(generation, indexes):
        p.take(f"""
            let candidate = Arc::new(Generation {{
              state: {generation}, receipts, backup_bindings: previous.backup_bindings.clone(),
              terminals: previous.terminals.clone(), target_resolutions: previous.target_resolutions.clone(),
              {indexes}, snapshot_accounting: accounting, application_selection: std::sync::OnceLock::new(),
              staged_documents: previous.staged_documents.clone(), document_sources: std::sync::OnceLock::new(),
              _read_reservations: vec![],
            }});
        """)
    candidate("next", "indexes")
    fail = p.take("""
            return Ok(PreparedCommand { receipt_publication, generation: Some(candidate), changed, outcome, });
          }
        }
        let error = match attempt {
          Err(error) => error, Ok(_) => Error::new(ErrorCode::CAP_budget, MESSAGE,),
        };
        drop(next); let mut rejected = state.clone(); rejected.revision = revision;
        let outcome = Err(error);
        let pending = permit.finalize(&owner, &absent, &mut rejected, &outcome, applied)?;
        let event = audit(command, &rejected, "rejected"); append_audit(&mut rejected, event)?;
        let accounting = previous.snapshot_accounting.updated(state, &rejected, &BTreeMap::new(), &BTreeSet::new(),)?;
        if !crate::accounting::audit_fits(&rejected) || !accounting.fits(&rejected)? ||
              !lifecycle::completion_fits(&rejected, &accounting)? {
          return Err(Error::new(ErrorCode::CAP_terminal, MESSAGE,).into());
        }
    """)
    p.take(select_receipts)
    candidate("rejected", "indexes: previous.indexes.clone()")
    p.take("Ok(PreparedCommand { receipt_publication, generation: Some(candidate), changed: ChangedIds::new(), outcome, }) })")
    p.end()

    # finalize and append_audit are the only mutable callers on the selected
    # document generations after the attempt has returned (Replay checks append_audit).
    exactly(body(body(src, "impl Permit"), "fn finalize("), """
        let mut receipt = self.template.clone(); receipt.outcome = outcome.clone();
        let pending = Pending::prepare(owner, state, Some((receipt, absent)), applied)?;
        let bytes = pending.head().encoded_bytes.checked_sub(owner.head().encoded_bytes)
            .ok_or_else(|| Error::new(ErrorCode::Corruption, MESSAGE))?;
        if bytes > self.maximum_row_bytes || pending.head().count != self.maximum_head.count ||
              pending.head().encoded_bytes > self.maximum_head.encoded_bytes {
          return Err(Error::new(ErrorCode::Corruption, MESSAGE,).into());
        }
        state.mutation_receipt_head = pending.head().clone(); Ok(pending)
    """)
    pending = body(read("crates/kasumi-engine/src/mutation_receipt.rs"), "impl Pending")
    Fragment(pending).take("""pub(crate) fn prepare(previous: &View, state: &TenantState,
                      receipt: Option<(StoredReceipt, &Absent)>, applied: &AppliedIdentity,) -> Result<Self> {""")

    return f"""-- Generated by scripts/atomic.py. Rebuild with --write.
import Kasumi.AtomicTypes
import Kasumi.ReplaySource

namespace Kasumi.Atomic.Source
open Kasumi.Replay.Source (fits)

def reject (previous : Docs) (g : Gates) (error : Rejection Error) : Selection Docs Receipt Error :=
  match g.rejected with
  | none => .fault .helper
  | some cap =>
    if !fits cap then .fault .{ident(fail['terminal'])}
    else if g.finishRejected then .candidate previous [] .rejected (.error error)
    else .fault .helper

def attempt (previous : Docs) (changed : Changes) (g : Gates) :
    Attempt Docs Receipt Error → Selection Docs Receipt Error
  | .source _ => .fault .source
  | .corrupt _ => .fault .corruption
  | .query _ error => reject previous g (.query error)
  | .complete docs receipt =>
    match g.accepted with
    | none => .fault .helper
    | some cap =>
      if fits cap then
        if g.finishAccepted then .candidate docs changed .committed (.ok receipt) else .fault .helper
      else reject previous g .{ident(fail['budget'])}

def fresh (previous : Docs) (changed : Changes) (g : Gates) (work : Attempt Docs Receipt Error) :
    Selection Docs Receipt Error :=
  match g.permit with
  | .outerFailure => .fault .helper
  | .quotaExceeded => .observe previous .quotaExceeded
  | .granted =>
    match g.reserve with
    | none => .fault .helper
    | some cap =>
      if !fits cap then .observe previous .{ident(pre['code'])}
      else if g.beginAttempt then attempt previous changed g work else .fault .helper

end Kasumi.Atomic.Source
"""


if __name__ == "__main__":
    write_or_check("AtomicSource", generate())
