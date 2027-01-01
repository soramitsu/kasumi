// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { fieldsOf, fromRows, pointer, toRows } from "../../ui/filter.js";
import { canonical, parse, print, supported } from "../../ui/json.js";

const fields = fieldsOf({
  indexes: [
    { name: "status", fields: [{ path: "/status", kind: "string" }] },
    { name: "amount", fields: [{ path: "/amount", kind: "number" }, { path: "/price", kind: "decimal" }] },
    { name: "text", text: { analyzer: "japanese_v1" }, fields: [{ path: "/note", kind: "string" }] },
  ],
  schema: { properties: { status: { type: "string" }, note: { type: "string" }, paid: { type: "boolean" }, tags: { type: "array", items: { type: "string" } },
    customer: { type: "object", properties: { "a/b": { type: "integer" } } }, any: {} } },
});
const row = (field, op, value = "") => ({ field, op, value });

test("fields come from the indexes first, then the schema", () => {
  assert.deepEqual([...fields.keys()].slice(0, 3), ["/status", "/amount", "/price"]);
  assert.deepEqual(fields.get("/customer/a~1b"), { type: "number", indexed: false });
  assert.deepEqual(fields.get("/tags"), { type: "text", indexed: false });
  assert.equal(fields.get("/note").indexed, false, "a full-text index does not serve filters");
  assert.equal(pointer("a/b", "c~d"), "/a~1b/c~0d");
});

test("a value takes the type of its field", { skip: !supported }, () => {
  const filter = (...rows) => print(fromRows(rows, fields), 0);
  assert.equal(filter(row("/status", "eq", "10")), '{"/status":"10"}');
  assert.equal(filter(row("/price", "eq", "1.10")), '{"/price":"1.10"}', "decimals are compared as strings");
  assert.equal(filter(row("/amount", "gte", "12345678901234567890")), '{"/amount":{"gte":12345678901234567890}}');
  assert.equal(filter(row("/paid", "eq", "true")), '{"/paid":true}');
  assert.equal(filter(row("/any", "eq", "10")), '{"/any":10}');
  assert.equal(filter(row("/any", "eq", '"10"')), '{"/any":"10"}');
  assert.equal(filter(row("/any", "eq", "ten")), '{"/any":"ten"}');
  assert.equal(filter(row("status", "in", "open, paid")), '{"/status":{"in":["open","paid"]}}', "the leading / may be left out");
  assert.equal(filter(row("/note", "missing"), row("/tags", "exists")), '{"/note":{"exists":false},"/tags":{"exists":true}}');
  assert.equal(filter(row("", "eq", "")), "{}", "an untouched row says nothing");
});

test("conditions on one field join, and those that cannot are kept apart", { skip: !supported }, () => {
  assert.equal(canonical(fromRows([row("/amount", "gte", "1"), row("/amount", "lt", "9")], fields)), canonical({ "/amount": { gte: 1, lt: 9 } }));
  assert.equal(canonical(fromRows([row("/tags", "contains", "a"), row("/tags", "contains", "b")], fields)), canonical({ "/tags": { contains: "a" }, and: [{ "/tags": { contains: "b" } }] }));
  // Kasumi refuses gt and gte in one condition.
  assert.equal(canonical(fromRows([row("/amount", "gt", "1"), row("/amount", "gte", "2")], fields)), canonical({ "/amount": { gt: 1 }, and: [{ "/amount": { gte: 2 } }] }));
});

test("a row that cannot be sent says which one and why", { skip: !supported }, () => {
  for (const [bad, message] of [[row("/amount", "eq", "ten"), /numbers/], [row("/paid", "eq", "yes"), /true or false/], [row("/status", "eq", ""), /Enter a value/],
    [row("/status", "in", "a,,b"), /Enter a value/], [row("", "eq", "x"), /Choose a field/], [row("/any", "eq", '{"a":1}'), /as JSON/]]) {
    assert.throws(() => fromRows([row("/status", "eq", "open"), bad], fields), (error) => error.row === 1 && message.test(error.message), print(bad));
  }
});

test("a filter becomes rows only when they mean exactly the same", { skip: !supported }, () => {
  for (const source of ["{}", '{"/status":"open"}', '{"/amount":{"gte":1.10,"lt":1e3}}', '{"/any":"10","/paid":null}', '{"/status":{"in":["a","b"]}}', '{"/note":{"exists":false}}',
    '{"/tags":{"contains":"a"},"and":[{"/tags":{"contains":"b"}}]}']) {
    const rows = toRows(parse(source), fields);
    assert.ok(rows, source);
    assert.equal(canonical(fromRows(rows, fields)), canonical(parse(source)));
  }
  for (const source of ['{"or":[{"/status":"a"}]}', '{"not":{"/status":"a"}}', '{"/status":{"in":["a, b"]}}', '{"/status":""}', '{"/status":" a"}', '{"/status":10}', '{"/status":null}',
    '{"/any":{"eq":{"a":1}}}', '{"/status":{"near":"a"}}', '{"/status":{"missing":"a"}}', '{"/status":{}}', '{"and":[{"/status":"a"},{"/paid":true}]}', '{"/status":{"in":"a"}}', "[]", '{"and":1}']) {
    assert.equal(toRows(parse(source), fields), undefined, source);
  }
});
