// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { backupLeaders, elsewhere, sessionActions } from "../../ui/leaders.js";

const status = (node_id, leader, control_leader, more) => ({ mode: "replicated", node_id, leader, control_leader, raft_voters: [1, 2, 3], ...more });

test("a refusal never offers the node that refused", () => {
  const members = [{ node: 1 }, { node: 2 }, { node: null }];
  assert.equal(elsewhere(members, 2, 1), members[1]);
  assert.equal(elsewhere(members, 1, 1), undefined);
  assert.equal(elsewhere(members, 3, 1), undefined, "a node without an endpoint cannot be offered");
  for (const none of [null, undefined]) assert.equal(elsewhere(members, none, 1), undefined);
});

test("a backup needs one node that leads the tenant and Control", () => {
  assert.equal(backupLeaders(status(1, 1, 1)).state, "ready");
  assert.deepEqual(backupLeaders(status(1, 2, 2)), { state: "move", leader: 2, text: "Node 2 leads this tenant and Control." });
  assert.deepEqual(backupLeaders(status(1, 1, 2)), { state: "wait", text: "Node 1 leads this tenant and node 2 leads Control." });
  assert.equal(backupLeaders(status(3, 1, 2)).state, "wait");
  assert.equal(backupLeaders(status(1, null, 2)).text, "No leader of this tenant is known and node 2 leads Control.");
  assert.equal(backupLeaders(status(1, 1, null)).text, "Node 1 leads this tenant and no leader of Control is known.");
  assert.equal(backupLeaders(status(1, null, null)).state, "wait");
});

test("the rule is not applied where it does not hold", () => {
  assert.equal(backupLeaders(status(1, 1, 1, { mode: "standalone" })).state, "ready");
  assert.equal(backupLeaders(status(1, 1, 9)).state, "ready", "Control on nodes of its own");
});

test("a session whose state is not known can be sent again", () => {
  assert.deepEqual(sessionActions(undefined), []);
  assert.deepEqual(sessionActions("reading"), []);
  assert.deepEqual(sessionActions(Object.assign(new Error("not found"), { code: "NOT_FOUND" })), ["again"]);
  assert.deepEqual(sessionActions(Object.assign(new Error("lost"), { code: "UNAVAILABLE" })), ["again"]);
  assert.deepEqual(sessionActions({ outcome: null }), ["finish", "abort"]);
  assert.deepEqual(sessionActions({ outcome: { outcome: "complete" } }), ["verify"]);
  assert.deepEqual(sessionActions({ outcome: { outcome: "aborted" } }), ["cleanup"]);
});
