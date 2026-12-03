namespace Kasumi.Authority

inductive Command where
  | help
  | check (path : String)
  | provision (path : String)
  | serve (path : String)
  deriving DecidableEq, Repr

/-- Observable calls inside the authority's command handler. Console messages
    and acquiring the TLS reload handle are omitted. -/
inductive Call where
  | signals
  | load (path : String)
  | provision (path : String)
  | openRuntime (path : String)
  | serve (path : String)
  deriving DecidableEq, Repr

end Kasumi.Authority
