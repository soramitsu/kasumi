# Query and validation contract

`QueryIndexes::build` constructs immutable per-collection structured indexes and RAM
Tantivy readers. Publish its result with the corresponding document generation.
`execute` accepts that same generation and returns all bounded, ordered rows; the
tenant engine owns authorization, revision assignment, and snapshot pagination.

## Structured queries

The query language is specified in [docs/query-language.md](../../docs/query-language.md).
Field paths are JSON Pointers. Declared indexes maintain ordered scalar postings
and a separate presence set. On a resident collection, `exists: false` reads
the posting for absent fields directly. Nulls and empty arrays are present.
Document fields used in filters, sorts, grouping or aggregates need a declared
index unless the query sets `allow_scan: true`. A collection-wide query walks
the resident ID set and remains candidate-budget limited.

Filters normalize to one test per operator, and a field's lower and upper bounds
form a single range walked once in index order. Conjuncts run cheapest first:
equality, membership and presence estimates come from posting sizes, ranges are
counted up to a small budget, and scans and complements run last over the
surviving candidates only. Against the complete collection an index posting is
shared in O(1) rather than copied, and a small exclusion is removed from a
shared copy. `ne` and `nin` are complements, so they match absent fields.
Filters allow at most 16 levels and 256 conditions; `in`/`nin` at most 256
values. `contains` targets declared string/number arrays, with non-null elements.
A scanned value that is not a comparable scalar does not match.

Scalars sort as absent, null, Boolean, number, then string. Declared scalar types
do not coerce: `number` is an exact JSON number; `decimal` is an exact decimal
string. Numeric input is limited to 100 digits, 256 bytes, and exponent ±1000.
Array values cannot be used as sort or group keys. Stable ID order breaks row ties;
text search defaults to descending BM25 score unless explicit field sorting is used.

`select` returns the selected members in their original nesting, omitting absent
values: `select: ["/profile/name"]` yields `{"profile":{"name":"Ada"}}`. Paths
cannot repeat or contain one another; a path through an array is absent. An
empty selection returns the complete body. Each row is read once: one source
loan computes its sort keys and copies its (selected) body.

Aggregate queries return only groups, never rows. Every entry is
`{"group": {...}, "values": {"alias": value}}` with group keys in their original
nesting; missing group keys are omitted and therefore remain distinct from
explicit null. To return the five highest totals, name the sum `revenue` and
set `"sort": ["-/values/revenue"], "limit": 5`. Group fields also work as
sort keys, such as `/group/region`. Ascending group-key order breaks ties and
is the default order. Omitting `limit` returns all groups.

`count` of `*` counts rows (from the candidate set alone, without
reading documents, when there is no grouping, and from the group field's
postings when every aggregate counts rows grouped by one indexed scalar field
and that costs less than reading the candidates); `count` of a field counts
non-null present values. `sum`, `min`, `max`, and `avg` require numeric values
and skip absent/null inputs. Results keep the field's declared type: exact JSON
numbers for `number` (and scanned) fields, decimal strings for `decimal`
fields; count is a JSON integer. Empty sum is zero; empty min/max/average are
null. Average requires scale 0–1000 and uses integer arithmetic for one final
half-even rounding. Values sort as returned: numerically, averages after their
rounding, null first. Group cardinality and serialized result bytes are explicitly
bounded by tenant limits. A group-ordered limit holds only the groups it can
return. Value-ordered queries count every matching group toward the group
budget. When the index proves those groups fit, a limited count-ranked query
can keep just the best groups encountered so far.

For selective grouped counts with few distinct group values, the planner can
look up each matching ID in the group postings. It can also build a temporary
hash set of matching IDs and scan the group postings once. It uses posting
sizes to compare these costs with ordered intersections and document reads.
For a narrow equality or range on a resident scalar index, several matches can
share one filter value. After reading the first document's group, Kasumi can
count subsequent IDs from that filter value by checking the group's posting.
It reads another document whenever an ID belongs to a different group. If
none of the first eight documents identifies the group of a subsequent ID,
the remaining reads proceed in document ID order.
When the filter requires a particular value for the group field itself, the
only possible group's count is the number of matching IDs.

`execute_page` copies only the first page: at most `limit` rows and
`max_result_bytes`. A row that cannot fit alone returns `RESOURCE_EXHAUSTED`;
select fewer fields or increase the byte limit. Unsorted queries can page
directly in ID order. For a broad query sorted on one indexed scalar, the
planner can walk the index in result order without reading documents for
their sort keys. Descending sorts still break ties by ascending ID. More
selective and multi-field sorts read the matching documents' sort keys.
The caller receives those remaining rows in result order (the engine pins them
for its cursor) and `copy_page` later copies each continuation page from them.
`execute` is the complete form for embedded use: every row, bounded by
`max_cursor_bytes`.

## Full text

`unicode_v1` uses NFKC, Unicode word splitting, and lowercase. `english_v1` adds
English stemming for terms and phrases; prefix/fuzzy use unstemmed surface tokens.
`japanese_v1` uses Lindera's embedded IPADIC segmentation with NFKC and lowercase.
Dependency versions are fixed by the workspace lockfile; changing tokenization
requires a new analyzer version and index rebuild.

Terms are conjunctive within each indexed field, with alternative fields ranked
by their best score. Phrase queries preserve positions. Prefix expands only the
last token. Fuzzy supports edit distance 0–2, including adjacent transpositions.
English/Unicode fuzzy terms require three characters for nonzero distance.
Single-character Japanese tokens stay exact; Japanese fuzzy also tests whole
whitespace-separated compounds, because a typo can change morphological splitting.

Query text is limited to 4096 bytes and 64 tokens. Each expansion has at most 64
terms, with 256 expanded terms across the entire query. Planned term-document
postings cannot exceed eight times the query candidate limit. Matches are counted
while driving Tantivy scorers, rather than relying on a top-k output limit.
Document text has at most 65,536 tokens across all declared fields/indexes, with
240 bytes per token. These deterministic limits run during validation, before
consensus application materializes an index. Writers commit, finish merges, and
explicitly reload the reader before a generation can be published.

## Schemas and uniqueness

Validators compile JSON Schema 2020-12 with exact-number support and a non-
backtracking regex engine. Documents must be objects. Schemas are at most 256 KiB;
documents/schemas are limited to 48 nesting levels and 20,000 JSON nodes. References
are local fragments only; `$id` rebasing is not supported. A custom retriever
unconditionally rejects external resources, and network/file features are disabled.
No executable extensions are registered. Validator errors mask instance values.

Unique indexes compare compound typed keys exactly. Missing components do not
participate; explicit null does. Unique arrays and unique text indexes are rejected.

## Incremental publication and cost

`QueryIndexes::update` accepts the previous and staged collections plus every
changed document ID from ordered application. It reuses unchanged collections and
updates only changed keys in persistent ordered maps/sets. Compound unique-index
checks similarly remove all old keys before checking the entire staged batch, so
atomic key swaps work. The engine can call `validate_unique_changes` to reject
conflicts deterministically before materializing a new generation.

Text updates reopen the same RAM index, delete/add changed documents, commit, and
capture a freshly reloaded reader. Historical generations keep their own searchers
and persistent row maps. Changes to unrelated document fields retain the text
reader directly. The writer and its worker buffers are released between applies.
Stale update branches are rejected; a failed writer corridor requires recovery.
New or changed index definitions rebuild before publication. A changed collection
without supplied delta IDs falls back to a full rebuild.

These mechanisms are tested against full rebuilds and retained snapshots, including
successive text commits. They are not evidence of the final write-throughput or
million-document capacity targets: the release benchmark must measure writer
creation, commit/reload, memory, and replica-application costs.
