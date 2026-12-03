import Kasumi.McpTerminalSource
import Kasumi.McpEnvelope

/-! HTTP handoff of a finite sequence of MCP response frames. A successful
handoff returns the bytes owned by the server when it performs its final
authorization check. Poll scheduling, middleware I/O, allocation, the audit
operation and network delivery are external. -/
namespace Kasumi.McpTerminal
open Source (Bytes Code Frame Headers)

/-- Independent specification of the bytes in a complete frame stream.
Trailers contribute no data. A failed poll makes the stream incomplete. -/
def contents : List Frame → Option Bytes
  | [] => some []
  | .data bs :: rest => (contents rest).map (bs ++ ·)
  | .trailer :: rest => contents rest
  | .fault :: _ => none

theorem collect_exact (cap expected : Nat) (frames : List Frame) (acc out : Bytes)
    (within : acc.length ≤ expected) (bound : expected ≤ cap) :
    Source.collect cap expected acc frames = .ok out ↔
      ∃ payload, contents frames = some payload ∧ out = acc ++ payload ∧ out.length = expected := by
  induction frames generalizing acc with
  | nil =>
    simp only [Source.collect,contents,Option.some.injEq,List.append_nil,exists_eq_left']
    by_cases size : acc.length = expected <;> simp [size] <;> grind
  | cons f rest ih =>
    cases f with
    | fault => simp [Source.collect,contents]
    | trailer => exact ih acc within
    | data bs =>
      simp only [Source.collect,contents,Option.map_eq_some_iff]
      by_cases enough : bs.length ≤ expected - acc.length
      · have fits : bs.length ≤ cap - acc.length := by omega
        rw [if_neg (by omega),if_neg (by omega),ih (acc ++ bs) (by simp; omega)]
        constructor
        · rintro ⟨tail,got,rfl,size⟩
          exact ⟨bs ++ tail,⟨tail,got,rfl⟩,List.append_assoc ..,size⟩
        · rintro ⟨_,⟨tail,got,rfl⟩,rfl,size⟩
          exact ⟨tail,got,(List.append_assoc ..).symm,size⟩
      · constructor
        · split <;> simp [Nat.lt_of_not_ge enough]
        · rintro ⟨_,⟨tail,_,rfl⟩,rfl,size⟩
          simp only [List.length_append] at size
          omega

def headersFit (h : Headers) (len : Nat) : Prop :=
  (∀ m ∈ h.media, m ≠ none ∧ m ≠ some "text/event-stream") ∧
  ∃ n, h.hint = some n ∧ len = n.toNat ∧ len ≤ McpProtocol.maxResponseBytes ∧
    (h.declared = [] ∨ h.declared = [some n])

theorem start_exact (h : Headers) (n : Nat) : Source.start h = .ok n ↔ headersFit h n := by
  let stream := fun (m : Option String) => m.isNone || m == some "text/event-stream"
  by_cases noStream : h.media.any stream = false
  · have mediaOk : ∀ m ∈ h.media, m ≠ none ∧ m ≠ some "text/event-stream" := by
      simpa [stream] using noStream
    change h.media.any (fun m => m.isNone || m == some "text/event-stream") = false at noStream
    unfold headersFit
    rw [and_iff_right mediaOk]
    cases hint : h.hint with
    | none => simp [Source.start,noStream,hint]
    | some len =>
      by_cases room : len.toNat ≤ McpProtocol.maxResponseBytes
      · by_cases decl : h.declared = [] ∨ h.declared = [some len]
        · simp [Source.start,noStream,hint,Nat.not_lt.mpr room,decl] <;> omega
        · simp [Source.start,noStream,hint,Nat.not_lt.mpr room,decl]
      · simp [Source.start,noStream,hint,Nat.lt_of_not_ge room]; omega
  · have invalid : ¬ (∀ m ∈ h.media, m ≠ none ∧ m ≠ some "text/event-stream") := by simpa [stream] using noStream
    cases mark : h.media.any stream with
    | false => exact (noStream mark).elim
    | true =>
      change h.media.any (fun m => m.isNone || m == some "text/event-stream") = true at mark
      simp [Source.start,headersFit,mark,invalid]

structure Gates where
  source : Except Code Bool
  fence : Except Code Bool
  withheld : Except Code (Option Code)
  failedTransport : Bool
  reserve : Nat → Except Code Unit
  /-- Audited result of the retained fence check, or the credential's live check. -/
  finalCheck : Bool → Except Code Unit

private def next (u : Except Code Unit) (r : Except Code α) : Except Code α :=
  u >>= fun _ => r

private def requireOk (ok : Bool) : Except Code Unit := if ok then .ok () else .error .Unavailable

private def withheld : Option Code → Except Code Unit
  | none => .ok ()
  | some e => .error e

/-- Source and fence ownership are acquired in their middleware order. A reply
without a database fence must pass the original credential's live check. -/
def handoff (g : Gates) (h : Headers) (frames : List Frame) : Except Code Bytes :=
  g.source >>= fun source => g.fence >>= fun fence => g.withheld >>= fun held =>
    next (withheld held) <| next (requireOk (!g.failedTransport)) <|
    Source.start h >>= fun n =>
      next (if fence then g.reserve n else .ok ()) <|
      Source.collect McpProtocol.maxResponseBytes n [] frames >>= fun result =>
        next (g.finalCheck fence) <| next (requireOk (!source || fence)) (.ok result)

structure Admitted (g : Gates) (h : Headers) (n : Nat) (source fence : Bool) : Prop where
  gotSource : g.source = .ok source
  gotFence : g.fence = .ok fence
  clear : g.withheld = .ok none
  transport : g.failedTransport = false
  headers : headersFit h n
  reserved : fence = true → g.reserve n = .ok ()
  live : g.finalCheck fence = .ok ()
  owned : source = true → fence = true

private theorem bind_exact (x : Except Code α) (f : α → Except Code β) (b : β) :
    (x >>= f) = .ok b ↔ ∃ a, x = .ok a ∧ f a = .ok b := by
  cases x <;> simp [bind, Except.bind]

private theorem next_exact (x : Except Code Unit) (y : Except Code α) (a : α) :
    next x y = .ok a ↔ x = .ok () ∧ y = .ok a := by
  cases x with
  | error => simp [next, bind, Except.bind]
  | ok u => cases u; simp [next, bind, Except.bind]

private theorem required (b : Bool) : requireOk b = .ok () ↔ b = true := by cases b <;> simp [requireOk]
private theorem holds (held : Option Code) : withheld held = .ok () ↔ held = none := by
  cases held <;> simp [withheld]

private theorem reserved (b : Bool) (r : Except Code Unit) :
    (if b then r else .ok ()) = .ok () ↔ (b = true → r = .ok ()) := by cases b <;> simp

/-- This iff includes the actual byte copy, all terminal checks, custody of
the source owner and exact HTTP length. No proposed response is a premise. -/
theorem handoff_exact (g : Gates) (h : Headers) (frames : List Frame) (out : Bytes) :
    handoff g h frames = .ok out ↔ contents frames = some out ∧
      ∃ source fence, Admitted g h out.length source fence := by
  simp only [handoff,bind_exact,next_exact,required,holds,reserved,Except.ok.injEq,
    Bool.not_eq_true',Bool.or_eq_true, start_exact]
  constructor
  · rintro ⟨source,hs,fence,hf,held,hw,rfl,marker,n,headers,reserve,b,copied,live,owned,rfl⟩
    obtain ⟨p,hp,rfl,size⟩ := (collect_exact _ n frames [] b (Nat.zero_le _)
      headers.2.choose_spec.2.2.1).mp copied
    subst n
    exact ⟨hp,source,fence,⟨hs,hf,hw,marker,headers,reserve,live,by cases source <;> simp_all⟩⟩
  · rintro ⟨content,source,fence,a⟩
    have cap := a.headers.2.choose_spec.2.2.1
    have copied := (collect_exact _ out.length frames [] out (Nat.zero_le _) cap).mpr ⟨out,content,rfl,rfl⟩
    exact ⟨source,a.gotSource,fence,a.gotFence,none,a.clear,rfl,a.transport,
      out.length,a.headers,a.reserved,out,copied,a.live,by cases source <;> simp_all [a.owned],rfl⟩

/-- The original fence or credential is checked after the complete copy.
A refusal at this step suppresses all body bytes. -/
theorem final_refusal (g : Gates) (h : Headers) (frames : List Frame) (out : Bytes)
    (source fence : Bool) (hs : g.source = .ok source) (hf : g.fence = .ok fence)
    (hw : g.withheld = .ok none) (marker : g.failedTransport = false)
    (headers : headersFit h out.length) (reserve : fence = true → g.reserve out.length = .ok ())
    (stream : contents frames = some out) (e : Code) (refused : g.finalCheck fence = .error e) :
    handoff g h frames = .error e := by
  have start := (start_exact h out.length).mpr headers
  have copy := (collect_exact _ out.length frames [] out (Nat.zero_le _) headers.2.choose_spec.2.2.1).mpr
    ⟨out,stream,rfl,rfl⟩
  cases fence <;> simp_all [handoff,next,requireOk,withheld,bind,Except.bind]

end Kasumi.McpTerminal
