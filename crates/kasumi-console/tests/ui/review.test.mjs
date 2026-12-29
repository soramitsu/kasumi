// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { parse, supported } from "../../ui/json.js";
import { concerns, level, limitChanges, parseSize, policyChanges, policyProblem, sizeText } from "../../ui/review.js";

test("a healthy report raises nothing, and neither does an empty one", { skip: !supported }, () => {
  assert.deepEqual(concerns({}), []);
  assert.deepEqual(concerns({ memory_admission: { used_bytes: 7, high_water_bytes: 10 }, groups: [{ tenant: "a", quorum: true, store_available: true }, { tenant: "b" }], service_audit: { persistence_failed: false } }), []);
});

test("concerns name their subject, worst first", { skip: !supported }, () => {
  const found = concerns({
    memory_admission: { used_bytes: 85, high_water_bytes: 100 }, persistent_disk: { charged_bytes: 97, max_bytes: 100 },
    groups: [{ tenant: "orders", quorum: false }, { tenant: "bills", store_available: false, quorum: false }, { tenant: "logs", quorum: true, capacity: { logical_bytes: 80, logical_budget_bytes: 100 } }],
    service_audit: { persistence_failed: true },
  });
  assert.deepEqual(found.map(([state]) => state), ["bad", "bad", "bad", "bad", "wait", "wait"]);
  const all = found.map(([, words]) => words).join("\n");
  for (const words of ["cannot write", "orders has no quorum", "store of bills is closed", "disk budget is 97%", "logs has used 80%", "Memory is 85%"]) assert.match(all, new RegExp(words));
  assert.doesNotMatch(all, /bills has no quorum/, "a closed store explains it");
});

test("a level needs a limit", () => {
  assert.equal(level(95, 100).state, "critical");
  for (const [used, limit] of [[5, 0], [NaN, 10], [5, NaN]]) assert.equal(level(used, limit).state, "normal");
});

test("a policy change says who gains and loses what", () => {
  const grant = (principal, collection, ...actions) => ({ principal, collection, actions });
  const before = { grants: [grant("ann", null, "read", "write"), grant("bob", "bills", "read"), grant("cat", null, "audit")] };
  assert.deepEqual(policyChanges(before, { grants: [grant("ann", null, "read", "admin"), grant("bob", null, "read"), grant("cat", null, "audit")] }), [
    { principal: "ann", collection: null, gains: ["admin"], loses: ["write"] },
    { principal: "bob", collection: "bills", gains: [], loses: ["read"] },
    { principal: "bob", collection: null, gains: ["read"], loses: [] },
  ]);
  // Two grants for one place are worth their union.
  assert.deepEqual(policyChanges(before, { grants: [grant("cat", null, "audit"), grant("ann", null, "write"), grant("ann", null, "read"), grant("bob", "bills", "read")] }), []);
  assert.equal(policyProblem(before), undefined);
  assert.match(policyProblem({ grants: [grant(" ", null, "read")] }), /no principal/);
});

test("limits differ by their exact number", { skip: !supported }, () => {
  const before = parse('{"a":9007199254740993,"history":{"b":1}}');
  assert.deepEqual(limitChanges(before, parse('{"a":9007199254740993,"history":{"b":1}}')), []);
  assert.equal(limitChanges(before, parse('{"a":9007199254740992,"history":{"b":1}}')).length, 1);
  assert.deepEqual(limitChanges(before, parse('{"a":9007199254740993,"history":{"b":2}}')), [[["history", "b"], 1, 2]]);
});

test("a size is an exact number of bytes", () => {
  for (const [source, digits] of [["4096", "4096"], ["64 MiB", "67108864"], ["1.5gib", "1610612736"], [" 0 ", "0"], ["007", "7"], ["8 PiB", "9007199254740992"], ["9007199254740993", "9007199254740993"]]) assert.equal(parseSize(source), digits, source);
  // MB is not a size Kasumi shows, and a part of a byte is none at all.
  for (const source of ["", "abc", "-1", "64 MB", "0.1 KiB", "1e3", "1,000", "1.", "5 5"]) assert.equal(parseSize(source), undefined, source);
  for (const digits of ["0", "1", "1000", "1024", "1610612736", "1099511627776", "9007199254740993"]) assert.equal(parseSize(sizeText(digits)), digits);
  assert.equal(sizeText("1073741824"), "1 GiB");
  assert.equal(sizeText("1500"), "1500");
});
