"""Check the RecoveryControl API and extract its stop, status and observation rules."""
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check


def expect_body(source, decl, fragment):
    c = Cursor(body(source, decl))
    c.expect(fragment)
    c.done()


def generate():
    state = read('crates/kasumi-engine/src/recovery_state.rs')
    service = read('crates/kasumi-engine/src/recovery_service.rs')
    proto = read('crates/kasumi-client/proto/kasumi.proto')
    methods = Cursor(body(proto, 'service KasumiRecoveryControl'))
    names = []
    while methods.take('rpc'):
        names.append(methods.word())
        methods.expect('(ControlJsonRequest) returns (ControlJsonResponse);')
    methods.done()
    phase = Cursor(body(read('crates/kasumi-types/src/recovery.rs'), 'pub enum RecoveryPhase'))
    phases = []
    while phase.pos < len(phase.items):
        phases.append(phase.word())
        phase.expect(',')
    # The only return on exact replay precedes the write-back at the end of
    # apply; preserve this distinction in the database state projection.
    apply = body(state, 'pub(crate) fn apply(')
    match = tokens('match &command.mutation { RecoveryMutation::Stop { command_id, .. } => {')
    loc = [i for i in range(len(apply)) if apply[i:i+len(match)] == match]
    if len(loc) != 1:
        raise ValueError('expected a single stop arm')
    c = Cursor(apply[loc[0]+len(match):])
    c.expect('if command_id.is_nil(){return Err(conflict("nil recovery stop identity").into());}'
             'if let Some(existing)=operation.stop_request {if existing != *command_id {'
             'return Err(conflict("permanent recovery stop identity differs").into());}'
             'return Ok(operation);}'
             'if let Some(id)=operation.pending_phase && !phase(state,&operation,id)?.effect_attempts.is_empty(){'
             'return Err(conflict("resolve the begun remote recovery effect before stopping").into(),);}'
             'operation.stop_request=Some(*command_id);if operation.activation.is_none(){operation.pending_phase=None;'
             'operation.phase=if operation.activation_attempt.is_some(){RecoveryPhase::StopActivation}else{RecoveryPhase::StopTarget};}'
             '} RecoveryMutation::Prepare')
    tail = tokens('operation.updated_revision=state.revision;operation.validate()?;'
                  'state.recovery_control.operations.insert(operation_id.to_string(),operation.clone());Ok(operation)')
    if apply[-len(tail):] != tail:
        raise ValueError('unexpected recovery publication')
    expect_body(state, 'fn error(code:', 'Error::new(code,message)')
    expect_body(state, 'fn conflict(message:', 'error(ErrorCode::Conflict,message)')
    expect_body(state, "fn phase<'a>", '''
        state.recovery_control.phases.get(&phase_key(operation.request.operation_id,id))
          .filter(|phase|phase.operation_id==operation.request.operation_id)
          .ok_or_else(||error(ErrorCode::Corruption,"recovery phase reference missing"))''')
    expect_body(service, 'async fn release_recovery_observation(', '''
       if self.control_observation_barrier(context,access).await? != term {return Err(error(
          ErrorCode::Unavailable,"recovery response quorum term changed",));}
       self.engine.authorize_release(context,None,Action::Admin,epoch)?;
       context.authorization.check_live()?; self.access()''')
    files={}
    for path, decl, digest in REVIEWED:
        if path not in files:
            files[path] = read(path)
        reviewed_body(files[path], decl, digest)
    return MODEL.replace('@METHODS@',' | '.join(names)).replace('@PHASES@',' | '.join(phases))


REVIEWED = [
    ('crates/kasumi-engine/src/recovery_state.rs', 'pub(crate) fn apply(', '163d08e70a1df3d10678166d9b189fa29023c8e5c948a28344ec4c1e30d3676b'),
    ('crates/kasumi-engine/src/recovery_state.rs', 'fn replayed_start', '62db9e4d62ffe3b1f14e864241f0410aaaaa85c46c17b12c669d55aa2d324737'),
    ('crates/kasumi-engine/src/recovery_state.rs', 'fn phase_key', '8e234e0ab54f0c280dd88b9872df272c7c17ab59e7b80b1dfc96c8dc8fdb5478'),
    ('crates/kasumi-engine/src/recovery_service.rs', 'fn recovery_status', '8295b7da10915e5f4e524db2b47fbea2b313869746294ccec590b7d6602dcfa1'),
    ('crates/kasumi-engine/src/recovery_service.rs', 'fn recovery_phase', 'd25f4581a10e3c048f60bb6381024528f82312392996c5293657d1df464c72b6'),
    ('crates/kasumi-engine/src/recovery_service.rs', 'fn observe_callback_recovery_phase', '6d0aaaddaa73c54d83150bb36308ec552d80ae537129d62cdd685a8d6a6f7c2f'),
    ('crates/kasumi-engine/src/recovery_service.rs', 'fn recovery_control', 'bf6c43ced4f856cdeba77254ec4ea865cf05c3c3b3291b44e94a1d8f72a6e48c'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn start', '555516bd014aeda954f652fb15f14a6065d72f0c442d1aa168df642a7306042d'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn stop', 'b2c88aa13f51b18bda2c36028cdc3a48f74e0f315ef3a0f3cc74f09d0bcabb38'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn resume', '014e7a43b345f46814c5c331984b65ab907335eac44cf758d9512952a6030a63'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn status', '9628bd376ee09eabf52fda41db9a5cba98193ab86c33969cc36fa8c6d8b4bbc7'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn read_phase', '463c89744c95d7d4512c0ddaccf63cc56084706ebe826e3fc74f520f8854b8dd'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn read_issuer_stop', '86621ca155bff6b598b1d62a15815af09959a4163efef1d1bcf2baf16a293654'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn read_target_deletion', 'fb3c98867ff653da412807105b36f9ac1fb0a67d6a47bb230c7f0bbfe23e77e4'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn context', 'f42b4d41d26958abe8bc100053a69a773c1a999e0ecad1701b1aa5236ef37689'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn response', 'b4431f38bf0923f217e074eaa4a8ae8419f52577aaf405a975f8cb5507894aff'),
    ('crates/kasumi-server/src/rpc_recovery.rs', 'fn encode', 'c7313d6478bdac094b3304d313e246cbec0bd6227c477f57f7a4867d36002dd3'),
    ('crates/kasumi-server/src/recovery_runtime.rs', 'fn start', '1aa34353389480a03996932d9b670b763727e93567ec4b78e5d84c14c454e8c8'),
    ('crates/kasumi-server/src/recovery_runtime.rs', 'fn resume', 'e8034763ae0aa868d68d10bda8d3d3bd54b2d17302d359ee1dab67d43feebcdb'),
    ('crates/kasumi-server/src/recovery_runtime.rs', 'fn issuer_stop_status', '03e8c9065fa85d53a7d27e861cf32196a59b381054f31eea6a05d5aa4cdda484'),
    ('crates/kasumi-server/src/recovery_runtime.rs', 'fn target_deletion_status', '9f5fa2d7eebd543e890d4e3d428ae37b806331470eba40f032d5b55136f693cc'),
    ('crates/kasumi-types/src/recovery.rs', 'fn terminal', '636daed679dbf93532453e622c2a27267aa0438ebb6c5b139ce0b00159bc465b'),
]

MODEL = '''-- Generated by scripts/recovery_api.py.
namespace Kasumi.RecoveryApi

abbrev Id := BitVec 128
inductive Method where | @METHODS@ deriving DecidableEq, Repr
inductive Phase where | @PHASES@ deriving DecidableEq, Repr

/-- All remaining fields of the durable record (including its full original request). -/
structure Record (Rest : Type) where
  operation : Id
  stopId : Option Id
  pending : Option Id
  activation : Option Id
  activationAttempt : Option Id
  phase : Phase
  revision : UInt64
  rest : Rest
  deriving DecidableEq

structure Journal (A : Type) where
  operations : Id → Option (Record A)
  /-- The phase lookup has verified the phase's operation binding. None
      denotes a missing or foreign phase. The Bool indicates a begun effect. -/
  pendingEffects : Id → Id → Option Bool

inductive StopResult (A : Type) where
  | missing | conflict | corruptPhase | invalidRecord
  | replay (record : Record A)
  | update (record : Record A)

def stopUpdate (old : Record A) (id : Id) (revision : UInt64) : Record A :=
  if old.activation.isNone then
    {old with stopId := some id, revision, pending := none,
              phase := if old.activationAttempt.isSome then .StopActivation else .StopTarget}
  else {old with stopId := some id, revision}

def stop (j : Journal A) (operation id : Id) (revision : UInt64) (valid : Record A → Bool) : StopResult A :=
  match j.operations operation with
  | none => .missing
  | some old =>
    if id = 0 then .conflict
    else match old.stopId with
      | some existing => if existing = id then .replay old else .conflict
      | none =>
        let effects := match old.pending with
          | none => some false
          | some phase => j.pendingEffects old.operation phase
        match effects with
        | none => .corruptPhase
        | some true => .conflict
        | some false =>
          let next := stopUpdate old id revision
          if valid next then .update next else .invalidRecord

def store (j : Journal A) (op : Id) : StopResult A → Id → Option (Record A)
  | .update row => fun k => if k = op then some row else j.operations k
  | _ => j.operations

def status (j : Journal A) (operation : Id) : Option (Record A) := j.operations operation

def resumeBudget (steps : UInt16) := decide (1 ≤ steps ∧ steps ≤ 16)
def terminal : Phase → Bool | .Finished | .Stopped => true | _ => false

/-- Same identity and request equality as the replayed_start path. -/
inductive StartLookup (R : Type) where | fresh | conflict | retained (r : R)

def replayedStart [DecidableEq Req] (request : Req) (prior : Option (Req × R)) : StartLookup R :=
  match prior with
  | none => .fresh
  | some (oldRequest, r) => if oldRequest = request then .retained r else .conflict

/-- A status proof captures its quorum term and policy epoch at observation.
    Per-release checks include all remaining database authorization / access
    predicates, plus credential liveness. -/
structure Release where
  term : UInt64
  epoch : UInt64
  admin : Bool
  live : Bool
  accessible : Bool

def releaseOK (term epoch : UInt64) (r : Release) : Bool :=
  r.term == term && r.epoch == epoch && r.admin && r.live && r.accessible

inductive Reply (T E : Type) where
  | ok (value : T)
  | error (original : E)
  | unknown | changed
  deriving DecidableEq

/-- The native response wrapper remaps errors only after its status proof
    was obtained. Earlier typed command failures propagate through the RPC. -/
def statusReply (method : Method) (encoded : Except E Bytes) : Reply Bytes E :=
  match encoded with
  | .ok value => .ok value
  | .error failure => match method with
    | .Start | .Resume | .Stop => .unknown
    | _ => .error failure

/-- Two sampled observations, assuming both reads, encoding and ancillary
    checks succeeded. An intervening change followed by a reversal is
    observationally indistinguishable. -/
def twice [DecidableEq T] (encode : T → Bytes) (initial final : T) : Reply Bytes E :=
  if final = initial then .ok (encode initial) else .changed

/-- A read-only point observation samples the retained row after the first
    barrier. Its self-release and the three facade releases sample authority
    again; they do not demand that the retained row stay the latest one. -/
def statusRead (j : Journal A) (op : Id) (term epoch : UInt64)
    (initial : Release) (preEncode audited final : Release) (encode : Record A → Bytes) :
    Option Bytes := do
  let record ← status j op
  guard ([initial, preEncode, audited, final].all (releaseOK term epoch))
  pure (encode record)

def phaseRead (record : T) (term epoch : UInt64) (audited final : Release)
    (callback : Option Bool) (encode : T → Bytes) : Option Bytes := do
  guard (releaseOK term epoch audited && releaseOK term epoch final && callback.getD true)
  pure (encode record)

def observedRead [DecidableEq T] (withLiveness : Bool) (live : Bool) (encode : T → Bytes)
    (initial final : T) : Option (Reply Bytes E) := do
  if final != initial then pure .changed
  else
    guard (!withLiveness || live)
    pure (.ok (encode initial))

end Kasumi.RecoveryApi
'''
if __name__ == '__main__':
    write_or_check('RecoveryApiSource', generate())
