// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { COMMANDS, backupLeaders, commandLeader, elsewhere, sessionActions, survivor } from "../../ui/leaders.js";

const status = (node_id, leader, control_leader, more) => ({ mode: "replicated", node_id, leader, control_leader, raft_voters: [1, 2, 3], ...more });

test("a refusal never offers the node that refused", () => {
  const members = [{ node: 1 }, { node: 2 }, { node: null }];
  assert.equal(elsewhere(members, 2, 1), members[1]);
  assert.equal(elsewhere(members, 1, 1), undefined);
  assert.equal(elsewhere(members, 3, 1), undefined, "a node without an endpoint cannot be offered");
  for (const none of [null, undefined]) assert.equal(elsewhere(members, none, 1), undefined);
});

test("when the chosen node does not answer, the others say who leads", async () => {
  const asked = [], says = (answers) => async (node) => { asked.push(node); if (answers[node] instanceof Error) throw answers[node]; return answers[node]; };
  assert.equal(await survivor([1, 2, 3], 1, says({ 2: 3, 3: 3 })), 3);
  assert.deepEqual(asked, [2, 3], "the lost node is not asked again");
  assert.equal(await survivor([1, 2, 3], 1, says({ 2: 1, 3: 2 })), 2, "a node that has not noticed yet does not count");
  assert.equal(await survivor([1, 2, 3], 1, says({ 2: new Error("down"), 3: 3 })), 3);
  assert.equal(await survivor([1, 2, 3], 1, says({ 2: null, 3: 1 })), null, "during an election");
  assert.equal(await survivor([1], 1, says({})), null, "a standalone instance has nobody to ask");
  assert.equal(await survivor([], null, says({})), null, "an administrative client file names no node");
});

test("a node that hangs does not hold up the others' answer", async () => {
  assert.equal(await survivor([1, 2, 3], 1, (node) => node === 2 ? new Promise(() => {}) : Promise.resolve(3)), 3);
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

test("a cluster command is sent to the leader it needs", () => {
  const split = status(3, 2, 1);
  assert.equal(commandLeader("add_learner", split), 2);
  assert.equal(commandLeader("change_membership", split), 2);
  // Published with the tenant's identity, but written by Control's leader.
  assert.equal(commandLeader("publish_membership", split), 1);
  assert.equal(commandLeader("activate_tenant", split), 1);
  assert.equal(commandLeader("publish_membership", status(3, 2, null)), null);
});

test("a command that belongs on several nodes, or on a fixed one, names no leader", () => {
  for (const name of ["prepare_tenant", "initialize_tenant"]) assert.equal(commandLeader(name, status(3, 2, 1)), null);
});

test("every cluster command has initial fields and a destination", () => {
  for (const [name, command] of Object.entries(COMMANDS)) {
    assert.ok(command.to, name);
    assert.ok(Object.keys(command.fields).length, name);
  }
});
