// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { parse, supported } from "../../ui/json.js";
import { concerns, COVERS, FIXED, LEAST, level, limitChanges, limitProblems, losesAdmin, MOST, parseSize, policyChanges, policyProblem, sizeText } from "../../ui/review.js";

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
  for (const words of ["cannot write", "orders did not confirm a quorum", "store of bills is closed", "disk budget is 97%", "logs has used 80%", "Memory is 85%"]) assert.match(all, new RegExp(words));
  assert.doesNotMatch(all, /bills did not confirm/, "a closed store explains it");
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
});

test("a policy that Kasumi would refuse is not sent", () => {
  const grant = (principal, collection, ...actions) => ({ principal, collection, actions }), root = grant("root", null, "admin");
  assert.equal(policyProblem({ grants: [root, grant("ann", "bills", "read")] }), undefined);
  assert.match(policyProblem({ grants: [root, grant(" ", null, "read")] }), /no principal/);
  assert.match(policyProblem({ grants: [root, grant("ann", null)] }), /grant for ann allows nothing/);
  for (const grants of [[], [grant("root", "bills", "admin")], [grant("root", null, "read")]]) assert.match(policyProblem({ grants }), /Administer/);
  assert.equal(losesAdmin("root", { grants: [root] }, { grants: [grant("root", "bills", "admin"), grant("ann", null, "admin")] }), true);
  assert.equal(losesAdmin("root", { grants: [root] }, { grants: [grant("root", null, "read"), root] }), false);
  assert.equal(losesAdmin("ann", { grants: [root] }, { grants: [root] }), false);
});

test("limits differ by their exact number", { skip: !supported }, () => {
  const before = parse('{"a":9007199254740993,"history":{"b":1}}');
  assert.deepEqual(limitChanges(before, parse('{"a":9007199254740993,"history":{"b":1}}')), []);
  assert.equal(limitChanges(before, parse('{"a":9007199254740992,"history":{"b":1}}')).length, 1);
  assert.deepEqual(limitChanges(before, parse('{"a":9007199254740993,"history":{"b":2}}')), [[["history", "b"], 1, 2]]);
});

const LIMITS = { history: { max_feed_events: 100000, max_archive_segments: 4096 }, atomic: { max_transaction_bytes: 67108864, max_reserved_staging_bytes: 134217728 }, audit_retention: { hot_bytes: 67108864, archive_bytes: 68719476736 },
  max_document_bytes: 1048576, max_batch_bytes: 8388608, max_snapshot_bytes: 1610612736, max_target_resolution_bytes: 67108864, max_cursors: 128 };
test("limits that Kasumi would refuse are found by path", { skip: !supported }, () => {
  const problems = (edit, current = LIMITS) => { const limits = structuredClone(LIMITS); edit(limits); return Object.fromEntries(limitProblems(limits, current)); };
  assert.deepEqual(problems(() => {}), {});
  assert.deepEqual(problems((l) => { l.max_document_bytes = 2097152; }), { max_document_bytes: { most: "1048576" } });
  assert.deepEqual(problems((l) => { l.max_batch_bytes = 4096; }), { max_batch_bytes: { least: "1048576", of: "max_document_bytes" } });
  assert.deepEqual(problems((l) => { l.max_cursors = 0; l.audit_retention.hot_bytes = 1; }), { max_cursors: { least: "1" }, "audit_retention.hot_bytes": { least: "131072" } });
  assert.deepEqual(problems((l) => { l.max_snapshot_bytes = 2 ** 51; }), { max_snapshot_bytes: { most: String(2 ** 50) } });
  assert.deepEqual(problems((l) => { l.max_snapshot_bytes = 2 ** 51; }, { ...LIMITS, max_snapshot_bytes: 2 ** 51 }), {}, "a larger budget may stay");
  assert.deepEqual(limitProblems(parse('{"max_document_bytes":1048577}'), {}).size, 1);
});

test("the bounds are the ones that the engine checks", () => {
  const read = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), "utf8");
  const engine = read("kasumi-engine/src/state.rs"), body = engine.slice(engine.indexOf("fn validate_limits(")), check = body.slice(0, body.indexOf("\n}\n"));
  const path = (name) => name.replace(/^limits\./, ""), value = (digits, shift) => BigInt(digits.replaceAll("_", "")) << BigInt(shift ?? 0);
  const found = (sign) => [...check.matchAll(new RegExp(`\\b((?:limits|atomic)[.\\w]+) ${sign} \\(?([\\d_]+)(?: << (\\d+)\\))?`, "g"))].map(([, name, digits, shift]) => [path(name), value(digits, shift)]);
  assert.deepEqual(Object.fromEntries(found(">")), MOST);
  const { "audit_retention.hot_bytes": hot, "audit_retention.archive_bytes": archive, ...least } = LEAST;
  assert.deepEqual(Object.fromEntries(found("<")), least);
  assert.deepEqual(Object.fromEntries([...check.matchAll(/\b((?:limits|atomic)[.\w]+) < ((?:limits|atomic)[.\w]+)/g)].map(([, name, other]) => [path(name), path(other)])), COVERS);
  const audit = read("kasumi-types/src/audit.rs"), size = (name) => value(...new RegExp(`const ${name}: usize = (\\d+) << (\\d+);`).exec(audit).slice(1));
  assert.deepEqual([hot, archive], [2n * size("MAX_AUDIT_EVENT_BYTES"), size("MAX_AUDIT_SEGMENT_BYTES")]);
  for (const name of FIXED) assert.match(engine, new RegExp(`limits\\.${name} != state\\.limits\\.${name}`));
  assert.equal([...engine.matchAll(/if limits\.(\w+) != state\.limits\.\1/g)].length, FIXED.size);
});

test("a size is an exact number of bytes", () => {
  for (const [source, digits] of [["4096", "4096"], ["64 MiB", "67108864"], ["1.5gib", "1610612736"], [" 0 ", "0"], ["007", "7"], ["8 PiB", "9007199254740992"], ["9007199254740993", "9007199254740993"]]) assert.equal(parseSize(source), digits, source);
  // MB is not a size Kasumi shows, and a part of a byte is none at all.
  for (const source of ["", "abc", "-1", "64 MB", "0.1 KiB", "1e3", "1,000", "1.", "5 5"]) assert.equal(parseSize(source), undefined, source);
  for (const digits of ["0", "1", "1000", "1024", "1610612736", "1099511627776", "9007199254740993"]) assert.equal(parseSize(sizeText(digits)), digits);
  assert.equal(sizeText("1073741824"), "1 GiB");
  assert.equal(sizeText("1500"), "1500");
});
