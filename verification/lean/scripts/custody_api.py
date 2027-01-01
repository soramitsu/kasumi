"""Source checks for the native retired custody and planned retirement API proofs."""
from rust_source import Cursor, body, read, reviewed_body, write_or_check

METHODS = {
    'ReadCustody': ('RetirementReference', 'CustodyStatusResponse'),
    'ExecuteCustody': ('CustodyCommandRequest', 'CustodyReceiptResponse'),
    'ReadCustodyReceipt': ('CustodyCommandRequest', 'CustodyReceiptResponse'),
    'AbortRetirement': ('RetireSourceRequest', 'RetirementStatusResponse'),
    'RetireSource': ('RetireSourceRequest', 'RetirementReceiptResponse'),
    'RetirementStatus': ('RetirementReference', 'RetirementStatusResponse'),
    'VerifyRetirementReceipt': ('RetirementReference', 'RetirementReceiptResponse'),
}


def generate():
    for path, declarations in REVIEWED.items():
        src = read(path)
        for decl, digest in declarations:
            reviewed_body(src, decl, digest)
    c = Cursor(body(read('crates/kasumi-client/proto/kasumi.proto'), 'service KasumiAdmin'))
    found = {}
    while c.take('rpc'):
        name = c.word()
        c.expect('(')
        request = c.word()
        c.expect(') returns (')
        reply = c.word()
        c.expect(');')
        if 'Custody' in name or 'Retire' in name and name not in ('RetireKeyVersions', 'AbortKeyRetirement', 'KeyRetirementStatus'):
            if name in found:
                raise ValueError('duplicate custody or retirement RPC')
            found[name] = (request, reply)
    c.done()
    if found != METHODS:
        raise ValueError('review custody and source retirement method coverage')
    c = Cursor(body(read('crates/kasumi-types/src/custody.rs'), 'pub enum CustodyAction'))
    c.expect('ReplaceAdministrators(BTreeSet<String>), SetLimits(CustodyLimits),')
    c.done()
    return MODEL.replace('@METHODS@', ' | '.join(found))


REVIEWED = {
    'crates/kasumi-server/src/rpc.rs': [
        ('async fn read_custody', '7d6452ddffb62de2c68b312be42afbeea301e3e498b98047602059b7e778a5a9'),
        ('async fn execute_custody', '844ef2a926014b1eedc14c798c5b2d43e6ad09a501a7699da66ad28cb8215de2'),
        ('async fn read_custody_receipt', '860429c9da13d22fab305ed1b846a5f67649ce5dc38946e7edd9f446d62363e9'),
        ('async fn abort_retirement', '2b8bd8decca24a1231f2b60bb6cd8ea6f162a16ae15d3a64acf63c0ff5d5ff8d'),
        ('async fn retire_source', '293d0388801403b12f07d7d055cd9e90059e0b8676460f10517940e178c1d389'),
        ('async fn retirement_status', '78407e859d30eb048032e7fd97a30b962b740d021a04b292b1353b2a5fc5b38a'),
        ('async fn verify_retirement_receipt', '16bac97e468bdf34bcc178c5ddaa30755b81cdd5334ca0dc76b300d09d9ad934'),
    ],
    'crates/kasumi-server/src/rpc_retirement.rs': [
        ('async fn read_custody_rpc', '2eb98b074580e4c7d705baebc207c07382b746bd406c2f89104f08cc61e74fee'),
        ('async fn execute_custody_rpc', '1b84fe23b45c3650ddcb7f4cbe9726efbb963a1a6ebbd810bff8f86649bab0f2'),
        ('async fn read_custody_receipt_rpc', '4f9b0c019874045c7a2abe5504c1298221baeee7536dc51ecc01fd7278b7070c'),
        ('async fn abort_retirement_rpc', 'bd4aaa1636f1da4ba77ff2ad276afc4dce390ecf3bed632e017ef6eda9d2518f'),
        ('async fn retire_source_rpc', '1a6cc7444c314918e7d4b86147940752cf01951d014d24d41cb1c094d91c7b98'),
        ('async fn retirement_status_rpc', 'f94d9b2c94760a199e81823db51acc7fc7860da6fe671367d21982c7417f6b9a'),
        ('async fn verify_retirement_receipt_rpc', '80800c82dc31040cb8dca32696606ed57a1119862a0a4cd3936b5623e4ff7559'),
        ('async fn retirement_source', '369a14dd2285d24c7fbcdce77f186f9fc50ce9587248e2c61a1de9bd40759063'),
    ],
    'crates/kasumi-server/src/api.rs': [
        ('pub fn retirement_source', '528b6f1d4f67aef701961dc85e427a6fb9ef562e7c1225ba28209e51cebbfc35'),
    ],
    'crates/kasumi-engine/src/retirement_source.rs': [
        ('impl InstalledRetirementSource', '8f853901a8acb8b862581af77a17af9f8f7afb0cd18301d2cb4db2955dca4609'),
    ],
    'crates/kasumi-engine/src/retirement_state.rs': [
        ('fn identity', 'd9595cc5032f53d34e2ad20880d158b0f41f78c8556d774fe752eb5aa3e67362'),
        ("fn lookup<'a>", 'd7bdf0cc7e6f7fad85baa9247922c929624715b01952ff394979dc4a116a863c'),
        ('fn admit', '98c28500d19801bd834b5c06848c83245850fd0575497658e23f30d0e6880e46'),
        ('pub(super) fn apply', '955e46e15ec1cf0d1b8b510d1137599c6d8def0535e2e6d0e7c258aff2c9630b'),
        ('pub(super) fn abort', '399ff970e7be4ff833cc289a1c4012c1eaf08e5d0d5f78d648d71604335f39a3'),
        ('fn decision', 'aab8a6e35a6974a75ed9126bd34198dfd7a97119dbebe3aab0cf5092fb79b9b1'),
        ('pub(super) fn store', '65e280f1e223a137387c18e376b0f4887c55a95282118b938c4606f6e2231a2c'),
        ('fn reject_budget', '37f18114c1013e24770c627d2d821f670a63d33066160a69bd01ac0eec743a41'),
    ],
    'crates/kasumi-engine/src/retirement_service.rs': [
        ('fn retire_source', '5359856e1c0ea429cecfd6b093aa1a42dcc65a691291372ef3132948db71645b'),
        ('fn retire_source_inner', '5c3786fec04d239c46610cd4e931ca8a2e3dc2ae2ede6492b948bc161318d831'),
        ('fn retirement_status_inner', '2c8ec8a4848c9d04c5d489874a9a5bc1512c55595eab18414fe1b314e3539c6c'),
        ('fn verify_retirement_receipt', 'fce3a996cf47a38ec74b68b67491960263d55fbb12016de27fb07a364f43f629'),
        ('fn abort_retirement', 'fa4df18a4d1232c6664cc068f9a9f1536c4189421804ad9ae8434baeb51f5112'),
        ('fn retirement_resolution_response_fence', 'ed7d788bb43305bda8eac100a55a0bc8a8e54de43cfd07973eae1c009201df8e'),
    ],
    'crates/kasumi-engine/src/custody_service.rs': [
        ('impl CustodyProposalWork', '89157308bc5858e86b49cfa8ad6654f2679ed55c80cd6be1880491b56cd88fe5'),
        ('impl CustodyResponseFence', '4b484ce16ac83f0d55886f0b0416903d8c2d0cf33060e996cb7a8bf6166425a9'),
        ('fn authorize_observation', 'c669ea0fc67c542f35ad012b8835170b1a568b1efa060ffc70033c4a32e0bdcb'),
        ('fn execute_inner', '7f14042ba70651545793e9196b5fc3a3d35be344d587c232f73e67c9863552d7'),
        ('pub async fn receipt', 'fa57a5869b2f5f43cb96fc72f663c28376e70b4348e1f6cd118361a04f4b4baa'),
        ('fn observe_retirement', 'ccafc37842227a8c611622bf5c1fb947021b1465e0ea70efa585c6d6a64da6fc'),
        ('pub async fn status', '50d08c97457347366717820f37c6ec81db2982ba274a3c8005275ac4415aa25f'),
        ('fn verify_retirement_receipt', 'dac00d81b1c948c316516c09c4dabbcc57cec5144f1186b3791eb1c496450646'),
        ('fn accepted_retirement_invocation', '3f54dfcd28c2938761dfb3a0576a5045a78733e8f990c02548762bf7e2ca72c2'),
        ('fn retirement_response_fence', '9c04d551985af6231c3a03c240944f8f05d5e3b9006282678a295ff85c395c38'),
    ],
    'crates/kasumi-raft/src/custody_state.rs': [
        ('pub fn new', '588b6a7522092d73d2e0dd1962324945e4823f8f8eec023df1027a6a6c775d79'),
        ('pub fn authorize', '63f394d14399bb4f3b2c876bd4a1a1811c748c76c670940f6665e19802476782'),
        ('pub fn apply', '1c9ab65cb84201b92e7afd702378aed81c891a0215bc04d0c18f050b5adbc027'),
        ('fn increment', '647de50f257f1f44e23d666e9204b1354c9b0eafb500ab185693aa9f9e15af36'),
        ('pub fn validate', '665325fcca70aa53ef9b901862b0743204d60305f4e5f518dfe7ba6c31c7559d'),
    ],
    'crates/kasumi-raft/src/custody_tables.rs': [
        ('pub(crate) fn apply', '0e5435f1e56edec59e58ee2b1ba34dcf1d48d048c0d5f825095e7e372f75cff1'),
        ('pub(crate) fn receipt', '39a00d74d890c7685f7d7cdc5698829144f86a6edb220501c011494b6b8eb658'),
        ('fn transition_writes', 'bee6c1f6f06a61b333a0dfa85912d4cc675bcefd4a4504fbd3a45f501fd415bf'),
    ],
    'crates/kasumi-raft/src/control.rs': [
        ('fn prepare_applied_at', '1a19a28029d4efe70c8f9e1d6ac73bc7e2b1465e5a8fb406328889bb0dd1683d'),
        ('fn apply_custody', '1c5a1bcf56366dfd0860078fd933eacc071343801e34c372f77a544b0db3b8c5'),
    ],
    'crates/kasumi-types/src/canonical_json.rs': [
        ('fn sha256(', '7dd5340ec14c61d0703f63a497efe2e681ec236bb0a063377ffc66013d79e0ce'),
        ('fn digest_and_len(', '5da6952925b67576636132e62dcf5de8e677a1e6ea5b5853f12a2135e71484b2'),
        ('fn measure(', '6965de4716c2723e51cc9a54270770c4a4329cebc1ae835986cbe864a6c3ab23'),
    ],
    'crates/kasumi-types/src/custody.rs': [
        ('pub enum CustodyAction', '527ae8903d5ec1b71a24dbfc65630c8cb79292bcbee497adb7abc07c5791ec4f'),
        ('impl CustodyRequest', 'be1bbc595c6f48f391a62059d1396304f1adf3d7c91deaf47eac935a7e52aed0'),
        ('impl CustodyReceipt', 'f44a2fbf3e7095a9011822addbb91ba66474fd33e7095ded51df00e8a5092a16'),
    ],
}

MODEL = '''-- Generated by scripts/custody_api.py.
namespace Kasumi.CustodyApi
inductive Method where | @METHODS@ deriving DecidableEq
abbrev U := UInt64
def umax : U := 18446744073709551615

structure Ref where
  source : String
  id : String
  digest : String
  deriving DecidableEq

def route (installed : String → String → Option Owner) (tenant source : String) (live validName : Bool) :=
  if live && validName && !tenant.startsWith "__kasumi_" then installed tenant source else none

structure View (Limits : Type) where
  origin : Ref
  tenant : String
  revision : U
  epoch : U
  administrators : List String
  limits : Limits
  deriving DecidableEq

inductive Action (Limits : Type) where | replaceAdmins (new_ : List String) | setLimits (new_ : Limits)
structure Req (Limits : Type) where
  reference : Ref
  id : String
  digest : String
  epoch : U
  deadline : U
  action : Action Limits

inductive Outcome where | ok | expired | stale deriving DecidableEq
structure Receipt where
  id : String
  digest : String
  actor : String
  revision : U
  time : U
  previousEpoch : U
  epoch : U
  outcome : Outcome
  deriving DecidableEq
structure Event where
  actor : String
  requestId : String
  id : String
  digest : String
  revision : U
  time : U
  epoch : U
  replay : Bool
  accepted : Bool
  deriving DecidableEq

def admin (v : View L) (tenant principal : String) (resource names scope : Bool) :=
  resource && names && scope && tenant == v.tenant && v.administrators.contains principal

/-- The applied point view has already checked trusted admission, command
    validity and current authorization. The fit check includes the candidate
    policy, receipt and additional audit, including on replay. -/
structure Applied (L : Type) where
  view : View L
  receipt : Receipt
  event : Event
  deriving DecidableEq

def changed (v : View L) (act : Action L) : View L :=
  match act with
  | .replaceAdmins xs => {v with administrators := xs, epoch := v.epoch+1}
  | .setLimits l => {v with limits := l, epoch := v.epoch+1}

def event (q : Req L) (actor reqId : String) (time revision epoch : U) (replay : Bool) (r : Receipt) : Event :=
  ⟨actor,reqId,q.id,q.digest,revision,time,epoch,replay,r.outcome == .ok⟩

def applyCustody (v : View L) (q : Req L) (old : Option Receipt) (actor reqId : String)
    (time rev : U) (admitted : Bool) (fits : Applied L → Bool) : Option (Applied L) := do
  guard (admitted && q.reference == v.origin && decide (v.revision < rev))
  let base := {v with revision := rev}
  let candidate ← (match old with
    | some prev =>
      if prev.digest == q.digest then some (Applied.mk base prev (event q actor reqId time rev v.epoch true prev))
      else none
    | none =>
      let outcome := if time > q.deadline then Outcome.expired else if q.epoch != v.epoch then .stale else .ok
      let after := if outcome == .ok then changed base q.action else base
      let receipt := Receipt.mk q.id q.digest actor rev time v.epoch after.epoch outcome
      if outcome == .ok && v.epoch == umax then none
      else some (Applied.mk after receipt (event q actor reqId time rev after.epoch false receipt)))
  if fits candidate then some candidate else none

def readCustody (view : View L) (ref : Ref) (auditBarrierAndRelease : Bool) :=
  if view.origin == ref && auditBarrierAndRelease then
    some (view.origin,view.revision,view.epoch,view.administrators,view.limits) else none

def receiptRead (view : View L) (q : Req L) (stored : Option Receipt) (access checked : Bool) : Option (Option Receipt) :=
  if !access || q.reference != view.origin then none else
    match stored with
    | none => some none
    | some r => if checked && r.id == q.id && r.digest == q.digest &&
        decide (r.revision ≤ view.revision) && decide (r.epoch ≤ view.epoch) then some (some r) else none

structure Retirement (C : Type) where
  tenant : String
  actor : String
  reference : Ref
  target : String
  revision : U
  epoch : U
  admitted : U
  checkpoint : C
  closure : String
  deriving DecidableEq

inductive Verdict (C : Type) where | retired (r : Retirement C) | permanentError (e : String) deriving DecidableEq
structure Stored (C : Type) where
  actor : String
  digest : String
  revision : U
  outcome : Verdict C
  deriving DecidableEq

structure Source (C : Type) where
  tenant : String
  incarnation : String
  epoch : U
  retired : Bool
  suspended : Bool
  records : String → String → Option (Stored C)

def lookup (s : Source C) (q : Ref) (authorized : Bool) : Option (Option (Stored C)) :=
  if !authorized || s.incarnation != q.source then none else
    match s.records q.source q.id with
    | none => some none
    | some row => if row.digest == q.digest then some (some row) else none

def decideRetirement (s : Source C) (q : Ref) (target actor : String) (revision now deadline checkpointRev previous : U)
    (checkpoint : C) (observation : Option (U × String)) (closure : String)
    (restorePending : Bool) (valid : Bool) : Option (Retirement C) :=
  if valid && decide (now ≤ deadline) && !restorePending && decide (checkpointRev ≤ previous) &&
    observation == some (previous,closure) && s.epoch != umax then
    some ⟨s.tenant,actor,q,target,revision,s.epoch+1,now,checkpoint,closure⟩ else none

def addRecord (s : Source C) (q : Ref) (row : Stored C) : Source C :=
  {s with records := fun src id => if src == q.source && id == q.id then some row else s.records src id}

/-- Stored business rejections and aborts keep the application live. On
    successful first retirement both suspension and retirement are set. -/
def publish (s : Source C) (q : Ref) (row : Stored C) : Source C :=
  let next := addRecord s q row
  match row.outcome with
  | .retired r => {next with epoch := r.epoch, retired := true, suspended := true}
  | .permanentError _ => next

/-- After lookup, a retained identity wins before fresh quotas and the closed
    source test. The supplied verdict is either the checked retirement result
    or the permanent Conflict for AbortRetirement. -/
def resolve (s : Source C) (q : Ref) (actor : String) (rev : U) (authorized freshAllowed : Bool)
    (outcome : Verdict C) : Option (Source C × Stored C) := do
  let old ← lookup s q authorized
  match old with
  | some prev => return (s,prev)
  | none =>
    if !s.retired && freshAllowed then
      let row := Stored.mk actor q.digest rev outcome
      return (publish s q row,row)
    else none

def abort (s : Source C) (q : Ref) (actor : String) (rev : U) (authorized fresh : Bool) :=
  resolve s q actor rev authorized fresh (.permanentError "retirement permanently stopped")

structure RetirementStatus (C : Type) where
  tenant : String
  actor : String
  reference : Ref
  revision : U
  outcome : Verdict C
  deriving DecidableEq

def servingStatus (s : Source C) (q : Ref) (auth : Bool) : Option (Option (RetirementStatus C)) :=
  (lookup s q auth).map (Option.map fun row => ⟨s.tenant,row.actor,q,row.revision,row.outcome⟩)

def retiredStatus (origin : Ref) (r : Retirement C) (q : Ref) (released : Bool) : Option (RetirementStatus C) :=
  if origin == q && released then some ⟨r.tenant,r.actor,q,r.revision,.retired r⟩ else none

def verified : Option (RetirementStatus C) → Option (Retirement C)
  | some ⟨_,_,_,_,.retired r⟩ => some r
  | _ => none

def custodyFence (oldEpoch freshEpoch : U) (live resource admitted : Bool) :=
  live && resource && admitted && oldEpoch == freshEpoch

/-- Fresh custody starts at policy epoch one, even if the application retired
    at a different epoch. The immutable boundary remains the original receipt. -/
def initialView (q : Ref) (r : Retirement C) (admins : List String) (defaultLimits : L) : View L :=
  ⟨q,r.tenant,r.revision,1,admins,defaultLimits⟩

inductive BatchWrite (L : Type) where
  | cursor | head (v : View L) | audit (index : U) (e : Event) | receipt (r : Receipt)
  deriving DecidableEq

/-- After cursor, encoding, quota and history validation, the resulting batch
    is handed once to write_batch. On a domain error the cursor still advances. -/
def batch (auditCount : U) (result : Option (Applied L)) : List (BatchWrite L) :=
  match result with
  | none => [.cursor]
  | some out =>
    let common := [.cursor,.head out.view,.audit (auditCount-1) out.event]
    if out.event.replay then common else common ++ [.receipt out.receipt]

def postCommit (v : View L) (tenant actor : String) (live resource names scope : Bool)
    (finalEpoch : U) (auditedAndReleased : Bool) :=
  admin v tenant actor resource names scope && live && finalEpoch == v.epoch && auditedAndReleased

def acceptedMethod : Method → Bool
  | .ExecuteCustody | .RetireSource | .AbortRetirement => true
  | .ReadCustody | .ReadCustodyReceipt | .RetirementStatus | .VerifyRetirementReceipt => false

end Kasumi.CustodyApi
'''

if __name__ == '__main__':
    write_or_check('CustodyApiSource', generate())
