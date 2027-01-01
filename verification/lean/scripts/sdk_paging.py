#!/usr/bin/env python3
"""Check the SDK query loop, preparation, literal revision check, and pooled read routing."""
from rust_source import body, read, reviewed_body, tokens, write_or_check
from publication import sequence

FILES = {
    'engine': 'crates/kasumi-engine/src/service.rs',
    'resources': 'crates/kasumi-client/src/snapshot_decode/resources.rs',

    "sdk": "crates/kasumi-client/src/kasumi.rs",
    "pool": "crates/kasumi-client/src/data_pool.rs",
    "connections": "crates/kasumi-client/src/installed_pool.rs",
    "literal": "crates/kasumi-client/src/literal_decode/mod.rs",
    "wire": "crates/kasumi-client/src/literal_decode/wire.rs",
    "types": "crates/kasumi-types/src/query.rs",
}
FRAGMENTS = {
    ('pool', 'fn retryable('): ['ClientError::Transport(status) => status.code()', 'ClientError::DecodeRejected { code, .. } => *code', '_ => return false', 'tonic::Code::Unavailable | tonic::Code::DeadlineExceeded | tonic::Code::Unknown | tonic::Code::Cancelled'],
    ('resources', 'pub(crate) fn normalize('): ['ClientError::Transport(status) => (status.code()', 'ClientError::InvalidResponse(reason) => (tonic::Code::DataLoss, reason)'],
    ('engine', 'fn copy_page('): ['rows: self.request.page_size()', 'bytes: max_result_bytes', 'let rows = source.copy_page(', '&self.rows.rows[offset.min(self.rows.rows.len())..]', 'revision, rows, aggregates: Vec::new(), cursor: None'],
    ('engine', 'async fn query_inner('): ['if let Some(token) = continuation', 'full.copy_page(offset, revision, max_result_bytes, token, worker_deadline)?', 'let next = offset + page.rows.len()', 'if !seek && offset < full.rows.rows.len() { let bytes = full.rows.bytes', 'page.cursor = Some(token)'],

    ("sdk", "pub async fn query("): ["self.bearer()?", "self.options()?", "QueryPage::new(query.clone(), response)"],
    ("sdk", "pub async fn next_page("): ["let Some(cursor) = page.response.cursor.as_deref()", "return Ok(None)",
        "let options = self.options()?", "let call = options.admit()?", "prepare_query_page(&page.query, cursor, page.response.revision, &call,)",
        "query_prepared(&self.bearer()?, prepared, call)", "Ok(Some(QueryPage::new(page.query.clone(), response)))"],
    ("sdk", "pub async fn query_all("): ["if query.is_aggregate()", "return Err(ClientError::DecodeRejected",
        "let mut page = self.query(query).await?", "let mut rows = Vec::new()", "loop {",
        "let next = self.next_page(&page).await?", "rows.append(&mut page.response.rows)",
        "Some(next) => page = next", "None => return Ok(rows)"],
    ("pool", "pub async fn query("): ["let call = options.admit()?", "if query.cursor.is_some()", "prepare_query(query, None, &call)?",
        "query_request(None, prepared.clone(), call, options)", "installation: self.installation, member, prepared, response"],
    ("pool", "pub async fn next_query_page("): ["let call = options.admit()?", "self.require_installation(page.installation)",
        'invalid("query has no next page")', "prepare_query_page(page.prepared.query(), cursor, page.response.revision, &call,)",
        "query_request(Some(page.member), prepared.clone(), call, options)", "installation: self.installation, member, prepared, response"],
    ("pool", "fn require_installation("): ["self.installation != expected", 'invalid_argument("historical snapshot belongs to another endpoint pool",'],
    ("pool", "async fn query_request("): ["self.request_until(member, Resend::Read, options.deadline, &prepared,", "first.take().map_or_else(|| options.admit(), Ok)",
        "let prepared = prepared.clone()", "client.query_prepared(token, prepared, call?)"],
    ("connections", "fn members_from("): ["self.endpoints.keys().copied().collect()",
        "members.iter().position(|id| *id == preferred).unwrap()", "members.rotate_left(index)"],
    ("pool", "async fn request_until<"): ["if timeout.is_zero()", "let bearer = token(self.credential.as_ref())",
        "if let Some(member) = pinned", "if !self.connections.contains(member)", "vec![member]",
        "self.connections.members_from(self.preferred)", "loop {",
        "for (tried, member) in members.iter().enumerate()", "if remaining.is_zero() { return Err(settle(uncertain, deadline())); } let attempt_end", "Connected::Ready(client)",
        "client.set_deadline(end)", "timeout_at(attempt_end, dispatch(client, &bearer, input)).await",
        "if Instant::now() >= end && resend != Resend::Write",
        "return Ok((*member, reply))", "retryable(&error) && replay", "Err(_) if replay", "Ok(Err(error)) => return Err",
        "if pinned.is_none()", "members.rotate_left(1)"],
    ("literal", "pub(crate) fn prepare_query("): ["snapshot_decode::encode(request, call)?", ".is_some_and(|limit| limit > call.limits.max_rows)",
        "request: request.clone()", "revision,"],
    ("literal", "pub(crate) fn prepare_query_page("): ["snapshot_decode::encode(&BorrowedQuery::new(request, Some(cursor)), call)?",
        "if request.page_size() == 0 || request.page_size() > call.limits.max_rows", "let mut original = request.clone()",
        "original.cursor = Some(cursor.to_owned())", "request: original", "revision: Some(revision)"],
    ("literal", "pub async fn query("): ["let call = options.admit()?", "self.query_prepared(bearer, prepare_query(request, None, &call)?, call)"],
    ("wire", "pub(super) fn query("): ['invalid("aggregate query returned a cursor")', "let revision = revision.unwrap_or(0)",
        "if expected_revision.is_some_and(|expected| expected != revision)", 'invalid("query pagination changed its original revision")',
        "let mut result = QueryResponse", "row.version > revision || !ids.insert(row.id)",
        "result.rows.push(QueryRow", "call.check()?; Ok(result)"],
}
HASHES = {
    ('pool', 'fn retryable('): '747261e672d43781c1e32ea2e2205d542d04a81700a956dc61a5a116a303a080',
    ('resources', 'pub(crate) fn normalize('): '2a197cbc588584762e9dd7034bf7f47951a0e87760ed3d64e6740a1bfdfee016',
    ('engine', 'fn copy_page('): '03e310443392edbec437a92beb05129f829415c762f5d00ed6d75f789ae070d4',
    ('engine', 'async fn query_inner('): '7b8db762271b8b876071bea4dfb332c9b1d66b1f26d2ccd9304c7fd72d64613d',

    ('sdk', 'pub async fn query('): '8d9d000e4b2cdfa71a698cb258d8307c06f7c06e6f4ef0a85ee628c7ea614ab4',
    ('sdk', 'pub async fn next_page('): '7eefe7b45b784d64d976a65872430b2385f98d8be11015c7e6af6906b6a244e2',
    ('sdk', 'pub async fn query_all('): '71d432d0ee0b37d347ffc542f4a946d042d9efc510899a56e34db9c2b4479568',
    ('pool', 'pub async fn query('): 'a642005e386d6b9944c13cd68cdbc3a84e8bda42893f5502b1435b7404ef99f7',
    ('pool', 'pub async fn next_query_page('): '0b7dc85e6e1cc9b23b595bbfb3b18c729fe2a0d1d756ed64c88b6b039bf75ef6',
    ('pool', 'fn require_installation('): 'd0f6c1b22de9784c021c21829a2b17cf2f2c243c4083bd421a5a6889348639af',
    ('pool', 'async fn query_request('): '36db12780b80a9841a52e387f9a8d1a57453afbc5a3ad2dfcef421503c4563ce',
    ('connections', 'fn members_from('): '208921f805fa4eca9123af17026667f2a1515ec1b45f03a06760dba1d908082d',
    ('pool', 'async fn request_until<'): '2fb6beb5e0117726ed7ff2b72b2ec1b6a438059767f97da6813d0562a9a4ebb0',
    ('literal', 'pub(crate) fn prepare_query('): '721c109bef4091adb474e3e7574296050abbbed30ea163177eb5bcc1325564b2',
    ('literal', 'pub(crate) fn prepare_query_page('): '2f92a7953d5cadb3819e2d3af90e3884431159e237cdb0e91532c17cd8203095',
    ('literal', 'pub async fn query('): '7af45f722ee9a25e9241eb6bb3f901fbc992f7553bfe5f6b24d8b8bb04286408',
    ('wire', 'pub(super) fn query('): '39ff935a30f005871267a57e2987beb3c6eff89f383b2bc6c65b81c6e6bec23c',
}
def generate():
    files = {name: read(path) for name, path in FILES.items()}
    for (name, decl), snippets in FRAGMENTS.items():
        reviewed_body(files[name], decl, HASHES[name, decl])
        sequence(body(files[name], decl), *snippets)
    borrow = body(files['literal'], "impl<'a> BorrowedQuery<'a>")
    fields = body(borrow, 'pub(crate) fn new(')
    complete = """Self { collection: &request.collection, filter: &request.filter,
             search: request.search.as_ref(), sort: &request.sort, select: &request.select,
             group_by: &request.group_by, aggregate: &request.aggregate, limit: request.limit,
             cursor, paging: request.paging, allow_scan: request.allow_scan, }"""
    assert fields == tokens(complete)
    data = files['types']
    i = data.index('DEFAULT_LIMIT') + 4
    assert data[i-3:i] == tokens(': usize =') and data[i].isdigit()
    default_limit = data[i]
    return f"""-- Generated by scripts/sdk_paging.py from QueryRequest and the SDK guards.
namespace Kasumi.SdkPaging.Source
def defaultLimit : Nat := {default_limit}
def firstOver (resultLimit : Option Nat) (maxRows : Nat) :=
  resultLimit.any (fun limit => decide (maxRows < limit))
def continuationOver (pageSize maxRows : Nat) := pageSize == 0 || decide (maxRows < pageSize)
def changed (expected : Option UInt64) (actual : UInt64) := expected.any (fun e => e != actual)
end Kasumi.SdkPaging.Source
"""
if __name__ == "__main__":
    write_or_check("SdkPagingSource", generate())
