// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { supported } from "../../ui/json.js";

const events = new EventTarget();
globalThis.addEventListener = events.addEventListener.bind(events);
globalThis.dispatchEvent = events.dispatchEvent.bind(events);
globalThis.sessionStorage ??= { getItem: () => null };
const { read, write, activity } = await import("../../ui/api.js");

test("reads and writes send only routing fields and retain the refusing node", { skip: !supported }, async (t) => {
  const route = { instance: "demo", identity: "operator", node: 2 };
  const target = { ...route, tenant: "orders", principal: "admin", data: true };
  const before = activity.length;
  const sent = [];
  t.mock.method(globalThis, "fetch", async (path, { body }) => {
    sent.push([path, JSON.parse(body)]);
    return Response.json({ error: { code: "UNAVAILABLE", leader_node_id: 3 } }, { status: 503 });
  });
  for (const call of [read, write]) {
    await assert.rejects(call(target, "status"), { code: "UNAVAILABLE", node: 2, leader: 3 });
    assert.deepEqual(sent.at(-1), ["/api/call", { ...route, operation: "status", input: null }]);
  }
  assert.equal(activity.length, before + 1);
  assert.equal(activity[0].outcome, "not_applied");
});

test("a lost reply leaves a write's outcome unknown", async (t) => {
  t.mock.method(globalThis, "fetch", async () => { throw new Error("offline"); });
  await assert.rejects(write({ node: 1 }, "mutate"), { code: "CONSOLE_STOPPED", node: 1, outcome: "unknown" });
  assert.equal(activity[0].outcome, "unknown");
});
