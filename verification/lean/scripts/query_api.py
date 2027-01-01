#!/usr/bin/env python3
"""Extract the normalized unindexed scan, default row order, and API result path.

The Lean projection covers the default scan and Rust short-decimal parser.
Check the optional dispatches separately. Completeness of learned windows
and arithmetic equivalence of generated code are outside this projection.
"""
from functools import cache
from publication import at, sequence
from mutation import exactly
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check

FENCES = {
    ('kasumi-query/src/structured', 'pub(crate) fn fallback_candidates<', None): "c9b8fe488ebeccbfdf6bf3e7b25887a19245ad5ec5633ba3112f10d098486719",
    ('kasumi-query/src/learned', 'pub(super) fn candidates<', "impl Prediction<'_>"): "b90f1184a4a9b6bfa238162053d696d7cab23415cce65c0b2fd50c7ddd10648d",
    ('kasumi-query/makoto/decimal/inline', 'pub fn makoto_6kasumi_7decimal_short_parts(', None): "34b39e26f159fbb819d1807bbb7ad42de3b9f1bc7a5be4fbc77531fe0ec85c7c",
    ('kasumi-query/src/page', 'fn bytes_with(', None): "5373a5df31fbc9c1068ee8206d171dabc8711d3129f7521c239473e644f2fbb8",
    ('kasumi-query/src/page', 'pub(crate) fn push_with_cursor_bytes<', None): "9d2164997dd362090fe5be24bd0f0b25dc3f13ed7463bb61556a218e00380f35",
    ('kasumi-query/src/page', 'pub(crate) fn is_full(', None): "0a9853aa067d6871303f856d7df53fa9996e260a52a2e7043f21daeb15cdf0f4",
    ('kasumi-query/src/lib', 'fn into_owned(self)', "impl BorrowedRow<'_>"): "ddff905216e06908b69ee94a58b3cf078083e6962642b5c4b07ab6f78db959ec",
    ('kasumi-query/src/structured', 'fn plan_filter<', None): "2c14372fb9197f237fcd45dbf1268c329d392338ba2d25fc3f18a0153ff7b954",
    ('kasumi-query/src/structured', 'fn plan_condition<', None): "8790c2e4601cada1d35b868f6bde748173f46f9ef8f51fa061179456a4834d9f",
    ('kasumi-query/src/structured', 'fn prepare(', "impl<'a> Scan<'a>"): "3fe6e30ad12b391295d16d50ac77c4772ee096d9eeb3ac3b838b8291479c2095",
    ('kasumi-query/src/structured', 'fn evaluate(', "impl<'a> Scan<'a>"): "e382163780cf6b960e76a220906039aeb4c0453ffe28ee384ff9547767371d52",
    ('kasumi-query/src/structured', 'fn evaluate(', 'impl PreparedTest'): "5b3f2c37afd1fc21827085963eb5a2e99f5beaa607542a9fbd078bc6f984e828",
    ('kasumi-query/src/structured', 'pub(crate) fn candidates<', None): "8bb9e48032d12ad317b785fd8eb852c213348bafcc7db01c0bc9058cb57bc982",

    ('kasumi-engine/src/service', 'pub async fn query(', None): "59b282d43b34ebc4137375673cc783dcf0f882c8c5d698b699cdff57fd64b9e0",
    ('kasumi-engine/src/service', 'async fn query_inner(', None): "7b8db762271b8b876071bea4dfb332c9b1d66b1f26d2ccd9304c7fd72d64613d",
    ('kasumi-engine/src/service', 'fn run(mut self)', 'impl QueryWork'): "a0234901f9e618919f64f12bc53b675b6ac77fd73d8b6ccc24015c2168ed35e7",
    ('kasumi-query/src/lib', 'pub fn execute_page<', None): "4b94551f8df52bb49c85dd5f9db10460425bbe94ee4666afacecd27881dfb55a",
<<<<<<< HEAD
    ('kasumi-query/src/lib', 'fn execute_in<', None): "d3dd2040dbb6c9386c85bef8beacba5b6986e2472725c4347bd2a3e1ca0aacc3",
=======
    ('kasumi-query/src/lib', 'fn execute_in<', None): "464618904c0ad64c7355041df762dcbb890b51eaf4ca222dcb658a2946d40279",
>>>>>>> origin/master
    ('kasumi-client/src/literal_decode/mod', 'fn prepare_query(', None): "721c109bef4091adb474e3e7574296050abbbed30ea163177eb5bcc1325564b2",
    ('kasumi-server/src/rpc', 'async fn query(', None): "8ea96387580d8edc5b1649e3231372354175abca5331f544c80af3d4c5b99f69",
    ('kasumi-server/src/mcp', 'async fn execute(', None): "4bb023a3028b2411f1f4fdd9018aa3fca0a4d4ce33aba4140f8502fac4bb805f",
}


def default_scan_source(raw, decl):
    # Only this exact leading statement is absent in the default build.
    # The entire remaining body must still pass its original review fence.
    optional = """
        #[cfg(feature = "learned-scan")]
        if allow_scan && restricted.is_none()
            && let Some(prediction) = self.learned.plan(filter, cap)
            && let Some(scan) = Scan::prepare(filter, &self.structured.fields)?
            && let Some(ids) = prediction.candidates(self, source, cap, cancellation, memory, |body| {
                scan.evaluate(body, cancellation)
            })?
        { return Ok(ids); }
    """
    prefix = Cursor(body(raw, decl))
    prefix.expect(optional)
    start = at(raw, optional)
    return raw[:start] + raw[start + prefix.pos:]


def default_candidates_source(raw):
    # Only these three statements are absent in the default build. The rest
    # must still pass its original review fence. `predicate_program` checks them.
    for optional, count in (
        ('#[cfg(feature = "makoto-predicate")] let scan = predicate::Filter::new(&scan, universe.len());', 1),
        ('#[cfg(feature = "makoto-predicate")] let prepared = predicate::Test::new(&prepared, universe.len());', 2),
    ):
        words = tokens(optional)
        found = [i for i in range(len(raw)) if raw[i:i + len(words)] == words]
        if len(found) != count:
            raise ValueError(f"expected {count} of {optional!r}, found {len(found)}")
        for i in reversed(found):
            raw = raw[:i] + raw[i + len(words):]
    return raw


def generate():
    fetch = cache(read)
    def checked(path, decl, scope=None):
        raw = fetch("crates/" + path + ".rs")
        if scope:
            raw = body(raw, scope)
        if decl == "pub(crate) fn fallback_candidates<":
            raw = default_scan_source(raw, decl)
        if decl == "pub(crate) fn candidates<":
            raw = default_candidates_source(raw)
        reviewed_body(raw, decl, FENCES[path, decl, scope])
        return body(raw, decl)

    sdk = checked("kasumi-client/src/literal_decode/mod", "fn prepare_query(")
    sequence(sdk, "snapshot_decode::encode(request, call)?", 'path: "/kasumi.v1.KasumiData/Query"')
    rpc = checked("kasumi-server/src/rpc", "async fn query(")
    sequence(rpc, "verified(&self.auth, &request)", "decode_json(&request.into_inner().query_json)",
             "database.query(&context, query)", "for row in &result.rows", "id: response_owner::clone_string",
             "version: row.version", "body_json: response_owner::encode_json(&row.body",
             "revision: result.revision", ".release(&self.auth, &context)")
    sequence(checked("kasumi-server/src/mcp", "async fn execute("), '"kasumi_query" =>',
             "let args: QueryRequest = arguments(args)?", "db.query(&context, args)", 'output(invocation, result.as_ref()) } "kasumi_mutate"')
    service = "kasumi-engine/src/service"
    at(checked(service, "pub async fn query("), "self.query_inner(context, request)")
    inner = checked(service, "async fn query_inner(")
    sequence(inner, "self.barrier()", "let generation = self.engine.generation()?",
             "let revision = state.revision", "work.run()", "page.revision = revision", "self.release(context",
             "page.cursor = Some(token)")
    work = checked(service, "fn run(mut self)", "impl QueryWork")
    sequence(work, "if self.request.paging == Paging::Seek", "rows: self.request.page_size()",
             "let source = reads.source(&self.request.collection)?", ".execute_page(",
             "pin_rows(remaining, generation, &self.request, reads, limits.max_cursor_bytes, cancellation, memory,)")
    lib = "kasumi-query/src/lib"
    at(checked(lib, "pub fn execute_page<"), "self.execute_in(")
    execute = checked(lib, "fn execute_in<")
    sequence(execute, "structured::plan(&request.filter)", "structured.validate(&filter, request.allow_scan)",
             "indexes.fallback_candidates(", "let candidates = candidate_ids(memory)?",
             "if request.sort.is_empty() && scores.is_none()", "let mut ids = candidates.iter().peekable()",
             "if page.is_full() || !document_source::with_live", "page.push(document, None, memory)", "ids.next()", "retain(remaining, memory)? } else")
    row = checked(lib, "fn into_owned(self)", "impl BorrowedRow<'_>")
    at(row, "None => self.document.body.clone()")
    at(row, "version: self.document.version")
    structured = "kasumi-query/src/structured"
    normalize = checked(structured, "fn plan_filter<")
    sequence(normalize, "for (path, condition) in &filter.fields", "for nested in &filter.and",
             "if !filter.or.is_empty()", "if let Some(negated) = &filter.not", "0 => Node::All")
    plan = checked(structured, "fn plan_condition<")
    sequence(plan, "if let Some(value) = &condition.eq", "if let Some(value) = &condition.ne",
             "let lower = match", "let upper = match", "(&condition.r#in, false)",
             "if let Some(exists) = condition.exists", "if let Some(value) = &condition.contains")
    for decl, scope, calls in [
        ("fn prepare(", "impl<'a> Scan<'a>", ["Self::Leaf(path, PreparedTest::new(test, None)?)"]),
        ("fn evaluate(", "impl<'a> Scan<'a>", ["Self::All => Ok(true)", "crate::allocation::pointer(document, path)",
                                          "Ok(!child.evaluate(document, cancellation)?)", "Self::And(children)", "Self::Or(children)"]),
        ("fn evaluate(", "impl PreparedTest", ["actual.is_some() == *exists", "let Some(Value::Array(elements)) = actual",
                                          "if actual.is_none()", "Self::Eq(expected) => actual == *expected",
                                          "Self::In(expected) => expected.contains(&actual)", "matches!(actual, Scalar::Missing | Scalar::Null)",
                                          "std::mem::discriminant(key) != std::mem::discriminant(&actual)",
                                          "(lower.as_ref(), upper.as_ref()).contains(&actual)"]),
        ("pub(crate) fn candidates<", None, ["let Some(scan) = Scan::prepare", "scan.evaluate(&document.body",
                                          "return Ok(selected); } let policy = posting::BooleanPolicy::current();",
                                          "match node { Node::All =>",
                                          "Node::All =>", "Node::Leaf { path, test } =>", "match self.fields.get(*path)"]),
        # GroupPrimary proves the universe, admission and resident decisions.
        ("pub(crate) fn fallback_candidates<", None, ["let policy = primary::Policy::current();",
                                                    "let choice = policy.universe(restricted.is_some(), self.logical_ids.is_some());",
                                                    "let universe = match (choice, restricted, &self.logical_ids) {",
                                                    "(primary::Universe::Restricted, Some(ids), _) => ids",
                                                    "(primary::Universe::Resident, None, None) => &self.structured.ids",
                                                    "(primary::Universe::Directory, None, Some(logical)) =>",
                                                    "logical.visit_selected(", "match policy.insert(last, id, selected.len(), cap) {",
                                                    "self.structured.candidates( source, filter, universe,",
                                                    "policy.resident(universe.ptr_eq(&self.structured.ids), universe.len())"]),
    ]:
        cursor = checked(structured, decl, scope)
        for expr in calls:
            at(cursor, expr)
    # Both sources of predicted IDs go through the same checked visitor.
    at(fetch("crates/kasumi-query/src/lib.rs"), '#[cfg(feature = "learned-scan")] mod learned;')
    prediction = checked("kasumi-query/src/learned", "pub(super) fn candidates<", "impl Prediction<'_>")
    sequence(prediction, "let mut visit =", "check_size(visited, cap)?",
             "if document_source::with_live(source, id, version, cancellation, |document| { matches(&document.body) })?",
             "selected.insert(owned)", "visit(id, Some(id), None)?", "source.visit_primary_window(",
             "visit(id, None, Some(version))", "return Ok(None)", "Ok(Some(selected))")
    scalar = fetch("crates/kasumi-query/src/scalar.rs")
    at(scalar, """
        #[cfg(feature = "makoto-decimal")] mod makoto;
        #[cfg(feature = "makoto-decimal")] use makoto::limits;
        #[cfg(feature = "makoto-decimal")] pub(crate) use makoto::short_parts;
        #[cfg(not(feature = "makoto-decimal"))] use rust_limits as limits;
        #[cfg(not(feature = "makoto-decimal"))] pub(crate) use rust_short_parts as short_parts;
    """)
    binding = fetch("crates/kasumi-query/src/scalar/makoto.rs")
    at(binding, 'mod inline { include!("../../makoto/decimal/inline.rs"); }')
    exactly(body(binding, "pub(crate) fn short_parts("), """
        let (mut coefficient, mut scale) = (0, 0);
        (inline::makoto_6kasumi_7decimal_short_parts(text.as_bytes(), &mut coefficient, &mut scale)
            == 1).then_some((coefficient, scale))
    """)
    checked("kasumi-query/makoto/decimal/inline",
            "pub fn makoto_6kasumi_7decimal_short_parts(")
    at(scalar, """#[cfg(any(test, not(feature = "makoto-decimal")))]
                  pub(crate) fn rust_short_parts(text: &str) -> Option<(i64, i64)>""")
    exactly(body(scalar, "pub(crate) fn rust_short_parts("), """
        let (negative, unsigned) = match text.as_bytes() {
            [b'-', rest @ ..] => (true, rest), bytes => (false, bytes), };
        let mut coefficient = 0i64; let mut digits = 0; let mut whole_digits = 0;
        let mut scale = 0i64; let mut point = false;
        for &byte in unsigned { match byte {
          b'0'..=b'9' if digits < 18 => {
            coefficient = coefficient * 10 + i64::from(byte - b'0');
            digits += 1; if point { scale += 1; } else { whole_digits += 1; } }
          b'.' if !point => point = true, _ => return None, } }
        if whole_digits == 0 || (point && scale == 0) { return None; }
        if coefficient == 0 { return Some((0, 0)); }
        while coefficient % 10 == 0 { coefficient /= 10; scale -= 1; }
        if negative { coefficient = -coefficient; }
        Some((coefficient, scale))""")
    exactly(body(scalar, "fn short_decimal("), """
        let (coefficient, scale) = short_parts(text)?;
        Some(BigDecimal::new(BigInt::from(coefficient), scale))""")
    exactly(body(scalar, "pub(crate) fn decimal("), """
        match short_decimal(text) { Some(number) => Ok(number), None => parse_decimal(text), }""")
    at(body(scalar, "pub(crate) fn scalar("),
       "(Some(ScalarType::Number | ScalarType::NumberArray) | None, Value::Number(n)) => { Ok(Scalar::Number(decimal(n.as_str())?)) }")
    at(body(scalar, "pub(crate) fn scalar("),
       "(Some(ScalarType::Decimal), Value::String(text)) => Ok(Scalar::Number(decimal(text)?))")
    structure = fetch("crates/kasumi-query/src/structured.rs")
    exactly(body(structure, "fn scanned_scalar("), "scalar(value, kind).ok()")
    prepared = body(body(structure, "impl PreparedTest"), "fn new(")
    sequence(prepared, "Self::Eq(scalar(Some(value), kind)?)", "Self::Contains(scalar(Some(value), kind)?)",
             ".map(|v| scalar(Some(v), kind))", "lower: scalar_bound(*lower, kind)?",
             "upper: scalar_bound(*upper, kind)?")
    exactly(body(structure, "fn scalar_bound("), """Ok(match bound {
        Bound::Included(value) => Bound::Included(scalar(Some(value), kind)?),
        Bound::Excluded(value) => Bound::Excluded(scalar(Some(value), kind)?),
        Bound::Unbounded => Bound::Unbounded, })""")
    page = "kasumi-query/src/page"
    b = checked(page, "fn bytes_with(")
    sequence(b, ".saturating_add(row_bytes)", ".saturating_add(usize::from(!self.rows.is_empty()))",
             "if bytes <= self.bound.bytes", "if self.rows.is_empty()", "Ok(None)")
    at(checked(page, "pub(crate) fn push_with_cursor_bytes<"), "self.rows.push(row.into_owned())")
    at(checked(page, "pub(crate) fn is_full("), "self.rows.len() >= self.limit")
    return """-- Generated by scripts/query_api.py from the normalized default-order scan path.
import Std

namespace Kasumi.QueryApi
inductive Scalar where
  | null | bool (v : Bool) | number (v : Rat) | string (v : String)
  deriving DecidableEq
inductive Field where
  | missing | scalar (v : Scalar) | object | array (values : List (Option Scalar))
inductive Bound where | open | inclusive (v : Scalar) | exclusive (v : Scalar)
inductive Test where
  | equal (v : Scalar) | among (v : List Scalar) | exists_ (v : Bool)
  | contains (v : Scalar) | range (low high : Bound)
inductive Filter where
  | all | leaf (path : String) (test : Test) | neg (child : Filter)
  | both (left right : Filter) | either (left right : Filter)

namespace Source
def compatible (a b : Scalar) : Bool := match a, b with
  | .number _, .number _ | .string _, .string _ | .bool _, .bool _ => true
  | _, _ => false

def cmp (a b : Scalar) : Ordering := match a, b with
  | .number x, .number y => compareOfLessAndEq x y
  | .string x, .string y => compare x y
  | .bool x, .bool y => compare x y
  | _, _ => .eq

def inside (low : Bool) (actual : Scalar) : Bound → Bool
  | .open => true
  | .inclusive v => compatible actual v &&
      (if low then cmp actual v != .lt else cmp actual v != .gt)
  | .exclusive v => compatible actual v &&
      (if low then cmp actual v == .gt else cmp actual v == .lt)

def leaf (actual : Field) (test : Test) : Bool :=
  match test, actual with
  | .exists_ b, .missing => !b
  | .exists_ b, _ => b
  | .contains v, .array xs => xs.any (fun x => x == some v)
  | .equal v, .scalar x => x == v
  | .among vs, .scalar x => vs.contains x
  | .range _ _, .scalar .null => false
  | .range low high, .scalar x => inside true x low && inside false x high
  | _, _ => false

def scan (pointer : String → Field) : Filter → Bool
  | .all => true
  | .leaf path test => leaf (pointer path) test
  | .neg f => !(scan pointer f)
  | .both l r => scan pointer l && scan pointer r
  | .either l r => scan pointer l || scan pointer r

structure Row (Body : Type) where
  id : String
  version : UInt64
  body : Body
  deriving DecidableEq

/-- For admitted pages the checked usize bounds cannot overflow. budget is
    the space left after the response envelope and cursor placeholder. -/
def pack (bytes : Row Body → Nat) (first : Bool) (budget : Nat) :
    Nat → List (Row Body) → Option (List (Row Body) × List (Row Body))
  | 0, rows => some ([], rows)
  | _ + 1, [] => some ([], [])
  | n + 1, x :: xs =>
    let size := bytes x + (if first then 0 else 1)
    if size > budget then (if first then none else some ([], x :: xs))
    else (pack bytes false (budget - size) n xs).map fun (copied, rest) => (x :: copied, rest)

def query (pointer : Body → String → Field) (f : Filter) (rows : List (Row Body))
    (bytes : Row Body → Nat) (budget limit : Nat) :=
  pack bytes true budget limit (rows.filter (fun r => scan (pointer r.body) f))

end Source
end Kasumi.QueryApi
"""


if __name__ == "__main__":
    write_or_check("QueryApiSource", generate())
