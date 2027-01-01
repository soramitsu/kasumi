#!/usr/bin/env python3
"""Read the explicit sort comparator, scalar discriminants, posting traversal and heapsort."""
from functools import cache
from publication import sequence
from query_api import FENCES as QUERY_FENCES
from rust_source import body, read, reviewed_body, tokens, write_or_check

FENCES = {
    ('kasumi-types/src/query', 'fn deserialize<', "impl<'de> Deserialize<'de> for Sort"): 'ae435214ded9de2a0f1b4ce10fdf4ba353e7f43102d0473f91734bf0fc3114e7',
<<<<<<< HEAD
    ('kasumi-query/src/lib', 'fn execute_in<', None): 'd3dd2040dbb6c9386c85bef8beacba5b6986e2472725c4347bd2a3e1ca0aacc3',
    ('kasumi-query/src/resident_order', 'fn rows<', None): '0140221327aafbcbe42d6bbe38b536ea8a9afe6bb9af46f5a6046b4a1026193f',
    ('kasumi-query/src/lib', 'fn order<', None): '7e53be8abafe1f9c721f0fd6278bdafe85302a11f43d64da826c8dc512527b89',
=======
    ('kasumi-query/src/lib', 'fn execute_in<', None): '464618904c0ad64c7355041df762dcbb890b51eaf4ca222dcb658a2946d40279',
    ('kasumi-query/src/lib', 'fn order<', None): '31872a4a938d4e752adce58d273152c5287721d3216610b7d52eaf99e247fb3f',
    ('kasumi-query/src/lib', 'fn posting_order<', None): '1266ba5a92c3e265bb0363a61a95779a3677ad0979fe12cb038fdd26899f7541',
    ('kasumi-query/src/scalar', 'fn indexed_inputs(', None): '5be0af05d95119be731ef011d12ff227f07f0a6a82d166261d07d077fa1e9f2a',
    ('kasumi-query/src/scalar', 'pub(crate) fn indexed_values(', None): '4ead75acd191cb03b8367988f60c5409bbbb2926fe59c90e9ea9036fdfe81a71',
>>>>>>> origin/master
    ('kasumi-query/src/scalar', 'pub(crate) fn scalar(', None): 'd1e5980e37da0b7401f3a4bbfdef6bb00efe8ffbeb7daf7657b83e70b53622e3',
    ('kasumi-query/src/scalar', 'pub(crate) enum Scalar', None): '3aae37d71223c10b1f6796980b61a464a69ac8771bf161b2521dfcef9d9e00d0',
    ('kasumi-query/src/cancellation', 'pub(crate) fn sort<', None): 'aa1440e934e8f9d4e769044c97f2e5946b59ffc05bf1fad7147a5ebe420c6621',
    ('kasumi-query/src/cancellation', 'fn sift<', None): '76b1a70b593d5d0fdd3bd2858050fc6472bf62aaed4dfc16898defeb1d6846b5',
}
@cache
def file(path):
    return read("crates/"+path+".rs")
def checked(path, decl, scope=None):
    raw = file(path)
    if scope:
        raw = body(raw, scope)
    reviewed_body(raw, decl, FENCES[path,decl,scope])
    return body(raw,decl)
def generate():
    q = "kasumi-query/src/"
    seq = checked("kasumi-types/src/query","fn deserialize<","impl<'de> Deserialize<'de> for Sort")
    sequence(seq,"key.strip_prefix('-')","Some(field) => (field, Direction::Desc)", "None => (key.as_str(), Direction::Asc)", "!field.starts_with('/')")
    shape = checked(q+"lib","fn execute_in<")
<<<<<<< HEAD
    sequence(shape,"request.sort.iter()", "let candidates = candidate_ids(memory)?", "if request.sort.is_empty() && scores.is_none()",
             "let (ordered, ordered_bytes, copies) = if candidates.len() > bound.rows",
             "matches!(resident_filter, Some(structured::Node::All))", "self.seek_projection.is_none()",
             "candidates.ptr_eq(&structured.ids)", "let [sort] = request.sort.as_slice()",
             "let Some(field) = structured.fields.get(&sort.field)",
             "source.definition().retention_class == CollectionRetentionClass::Operational",
             "resident_order::rows(field, sort.direction, candidates.len(), cancellation, memory,)?",
             "(rows, bytes, None) } else { order(", "for row in &ordered", "if page.is_full() {", ".get_mut(row.position)", "*id == row.id",
=======
    sequence(shape,"let kind = structured.field_kind(path, request.allow_scan)?",
             'return Err(invalid("sorting and grouping require scalar fields"))',
             "request.sort.iter().map(|sort| scalar_kind(&sort.field))", "let candidates = candidate_ids(memory)?",
             "if request.sort.is_empty() && scores.is_none()",
             "let (ordered, ordered_bytes, copies) = order(source, request, structured, &candidates, scores.as_ref(),",
             "for row in &ordered", "if page.is_full() {", ".get_mut(row.position)", "*id == row.id",
>>>>>>> origin/master
             "page.push_owned(row, *bytes)?", "page.push(document, row.score, memory)", "if !pushed", "if !pushed { break; } copied += 1", "Remaining::Ordered(ordered[copied..].iter())")
    # posting_order assumes a scalar partition. Only the dictionary reverses.
    sequence(checked(q+"resident_order","fn rows<"),
             "field.present.len().checked_add(missing) != Some(count)",
             "let mut postings = field.entries.values()",
             "Direction::Asc => postings.next(), Direction::Desc => postings.next_back(),",
             "for id in posting", "ordered.push(OrderedRow { id, score: None,",
             "if ordered.len() != count", "Ok((Some((ordered, bytes)), bytes))")
    sort = checked(q+"lib","fn order<")
    # On a valid scalar index each ID occurs in exactly one bucket. Traversing
    # the keys by direction and each bucket by increasing ID implements the
    # one-clause cmp in OrderedQueryApi. Filtering preserves this order.
    sequence(checked(q+"scalar","fn indexed_inputs("), "_ => None,", "let single = array.is_none().then_some(value)")
    sequence(checked(q+"scalar","pub(crate) fn indexed_values("), "indexed_inputs(value, kind)?", "scalar(part?, Some(kind))")
    structured = file(q+"structured")
    sequence(structured, "type IdSet = OrdSet<Arc<str>>;", "pub entries: OrdMap<Scalar, Posting>")
    sequence(body(structured, "impl Posting"), "Self::One(owner) => PostingIter::One(std::iter::once(owner))",
             "Self::Many(ids) => PostingIter::Many(ids.iter())")
    sequence(body(structured, "impl<'a> Iterator for PostingIter<'a>"), "Self::One(owner) => owner.next()", "Self::Many(ids) => ids.next()")
    sequence(body(structured, "impl<'a> IntoIterator for &'a Posting"), "fn into_iter(self) -> Self::IntoIter { self.iter() }")
    sequence(sort, "if let [sort] = request.sort.as_slice() && scores.is_none()", "structured.fields.get(&sort.field)",
             "posting_order(field, sort.direction, candidates, candidates.ptr_eq(&structured.ids), cancellation, )?",
             "return Ok((ordered, ordered_bytes, None))", "for (position, id) in candidates.iter().enumerate()")
    sequence(checked(q+"lib","fn posting_order<"), "let mut entries = field.entries.iter()",
             "if direction == Direction::Desc { entries.next_back() } else { entries.next() }",
             "for id in posting", "if whole || candidates.contains(id)", "if ordered.len() == candidates.len()",
             "ordered.push(OrderedRow { id, score: None,", "if ordered.len() != candidates.len()", "Ok(ordered)")
    sequence(sort,"for (position, id) in candidates.iter().enumerate()", "for (sort, kind) in request.sort.iter().zip(sort_kinds)", "scalar::query_scalar(",
             "allocation::pointer(&document.body, &sort.field)", "keys.push(key)", "ordered.push(OrderedRow", "cancellation::sort(",
             "left.keys.iter().zip(&right.keys).zip(&request.sort)", "let ordering = a.cmp(b)", "if order.direction == Direction::Desc",
             "ordering.reverse()", "if !ordering.is_eq()", "return ordering",
             "if request.sort.is_empty() { return rank::query_compare(left.score, left.id, right.score, right.id); }",
             "left.id.cmp(right.id)")
    sequence(checked(q+"scalar","pub(crate) fn scalar("), "return Ok(Scalar::Missing)", "return Ok(Scalar::Null)", "ScalarType::Decimal",
             "Ok(Scalar::Number(decimal(text)?))", "Ok(Scalar::String(", "Ok(Scalar::Number(decimal(n.as_str())?))", "Ok(Scalar::Boolean(*b))")
    variants = checked(q+"scalar","pub(crate) enum Scalar")
    names = [name for i,name in enumerate(variants) if i==0 or variants[i-1]==',']
    assert names == ['Missing', 'Null', 'Boolean', 'Number', 'String', 'UpperBound']
    seq = checked(q+"cancellation","pub(crate) fn sort<")
    sequence(seq, "token.check()?; for root in (0..items.len() / 2).rev()", "sift(items, root, items.len(), token, &compare)?",
             "for end in (1..items.len()).rev()", "items.swap(0, end)", "sift(items, 0, end, token, &compare)?", "sift(items, 0, end, token, &compare)?; } token.check()")
    sift = checked(q+"cancellation","fn sift<")
    sequence(sift, "let mut node = root", ".checked_mul(2)", ".and_then(|x| x.checked_add(1))", ".filter(|x| *x < end)", "let right = left + 1",
             "if right < end", "compare(&items[left], &items[right]).is_lt()", "if compare(&items[root], &items[node]).is_lt()", "break;",
             "items.swap(root, node)", "items.swap(root, node); node = (node - 1) / 2")
    # The two adapters feed their decoded requests into the same service. Fresh
    # snapshot, seek, cursor, and group decisions precede the sort branch.
    def request_body(path, decl, scope=None):
        raw = file(path)
        if scope:
            raw = body(raw, scope)
        reviewed_body(raw, decl, QUERY_FENCES[path, decl, scope])
        return body(raw, decl)
    sequence(shape, 'let selection = (!request.select.is_empty()).then(|| Selection::new(&request.select, "select"))',
             "PageWriter::new(selection.as_ref(), bound, candidates.len(), memory)?",
             ".then_some((selection.as_ref(), bound.bytes))", "page.push_owned(row, *bytes)?",
             "page.push(document, row.score, memory)")
    owned = request_body("kasumi-query/src/lib", "fn into_owned(self)", "impl BorrowedRow<'_>")
    sequence(owned, "id: self.document.id.clone()", "version: self.document.version", "body: match self.selection",
             "Some(selection) => selection.project(&self.document.body)", "None => self.document.body.clone()")
    rpc = request_body("kasumi-server/src/rpc", "async fn query(")
    sequence(rpc, "decode_json(&request.into_inner().query_json)", "database.query(&context, query)",
             "for row in &result.rows", "rows.push(QueryRow", "id: response_owner::clone_string(fence, &row.id)",
             "version: row.version", "body_json: response_owner::encode_json(&row.body, fence)",
             "revision: result.revision, rows,", ".release(&self.auth, &context)")
    mcp = request_body("kasumi-server/src/mcp", "async fn execute(")
    sequence(mcp, '"kasumi_query" =>', "let args: QueryRequest = arguments(args)?",
             "invocation.retain_output(db.query(&context, args).await?)?", 'output(invocation, result.as_ref()) } "kasumi_mutate"')
    inner = request_body("kasumi-engine/src/service", "async fn query_inner(")
    sequence(inner, "let seek = request.paging == Paging::Seek",
             "let continuation = request.cursor.as_ref().filter(|_| !seek)",
             "if let Some(token) = continuation", "full.copy_page(", "work.run()", "self.release(context")
    work = request_body("kasumi-engine/src/service", "fn run(mut self)", "impl QueryWork")
    sequence(work, "if self.request.paging == Paging::Seek", "return query_seek::seek_page(", ".execute_page(")
    assert body(file("kasumi-types/src/query"), "pub fn is_aggregate(") == tokens("!self.aggregate.is_empty()")
    sequence(shape, "let group_order = request.is_aggregate().then(|| GroupOrder::new(request))",
             "let scores = match &request.search", "None => None,", "if let Some(order) = group_order",
             "return Ok(((response, kept)", "if request.sort.is_empty() && scores.is_none()",
             "let (ordered, ordered_bytes, copies) =", "resident_order::rows(", "else { order(", "Remaining::Ordered")
    plan = """
inductive QueryPath where | continuation | seek | groups | candidates | ordered
  deriving DecidableEq, Repr

def queryPath (seek cursor aggregates sortEmpty scores : Bool) : QueryPath :=
  if cursor && !seek then .continuation else if seek then .seek
  else if aggregates then .groups else if sortEmpty && !scores then .candidates else .ordered
"""
    return ('-- Generated by scripts/ordered_query_api.py.\nnamespace Kasumi.OrderedQueryApi.Source\n'
            + ''.join(f'def {key[0].lower()+key[1:]}Rank : Nat := {i}\n' for i,key in enumerate(names[:-1]))
            + plan + 'end Kasumi.OrderedQueryApi.Source\n')
if __name__=="__main__":
    write_or_check("OrderedQueryApiSource",generate())
