// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { supported } from "../../ui/json.js";

globalThis.addEventListener = () => {};
globalThis.matchMedia = () => ({ matches: true });
globalThis.sessionStorage ??= { getItem: () => null };
const { audit } = await import("../../ui/views.js");

// Keep the controls and count the rows built by the real table renderer.
function page() {
  const buttons = [], bodies = [];
  let filter, only, connected = true, failures = 0, dialogs = 0;
  function createElement(tag) {
    const node = {
      value: "", children: [], style: { setProperty() {} }, classList: { add() {}, remove() {} },
      get isConnected() { return connected; },
      setAttribute() {},
      addEventListener(name, fn) { this[name] = fn; },
      append(...items) { this.children.push(...items); },
      prepend(...items) { this.children.unshift(...items); failures++; },
      replaceChildren(...items) { this.children = items; },
      showModal() { dialogs++; },
    };
    if (tag === "button") buttons.push(node);
    // The switch is made before the search field.
    if (tag === "input") { only = filter; filter = node; }
    if (tag === "tbody") bodies.push(node);
    return node;
  }
  globalThis.document = { createElement, createElementNS: (_, tag) => createElement(tag), body: createElement("body") };
  return {
    button: (label) => buttons.find((b) => b.children.includes(label)),
    search(value) { filter.value = value; filter.input(); },
    only(checked) { only.change({ target: { checked } }); },
    row: () => bodies.at(-1).children[0],
    leave() { connected = false; },
    failures: () => failures,
    dialogs: () => dialogs,
    tables: () => bodies.length,
    sequences: () => bodies.at(-1).children.map((row) => row.children[0].children[0]),
  };
}

test("a bulk audit read renders one table and searches only as far back as needed", { skip: !supported }, async (t) => {
  const ui = page();
  let calls = 0;
  t.mock.method(globalThis, "fetch", async (_, { body }) => {
    const { operation, input } = JSON.parse(body);
    if (operation === "tenant_audit_capacity") return Response.json({ result: { capacity: {} } });
    const start = input.cursor?.next_sequence ?? 0;
    calls++;
    const records = Array.from({ length: input.limit }, (_, i) => ({
      sequence: start + i, event: { timestamp_ms: 0, principal: "Alice", action: "read", outcome: "ok" },
    }));
    return Response.json({ result: { records, next_sequence: start + records.length, through_sequence: 10500 } });
  });
  await audit.load({ tenant: () => ({}) });
  const load = ui.button("Load up to 10,000");
  const loading = load.click({ currentTarget: load });
  assert.ok(ui.button("Load more").disabled);
  await loading;
  assert.equal(calls, 21);
  assert.equal(ui.tables(), 2);
  const latest = Array.from({ length: 500 }, (_, i) => String(10499 - i));
  assert.deepEqual(ui.sequences(), latest);

  const stringify = JSON.stringify;
  let printed = 0;
  t.mock.method(JSON, "stringify", (value, ...args) => {
    if (value?.sequence !== undefined) printed++;
    return stringify(value, ...args);
  });
  ui.search("ALICE");
  assert.deepEqual(ui.sequences(), latest);
  assert.equal(printed, 501);
  ui.search('"sequence":11,');
  assert.deepEqual(ui.sequences(), ["11"]);
  ui.search("missing");
  assert.deepEqual(ui.sequences(), []);
  assert.equal(printed, 10500);
  ui.search("");
  assert.deepEqual(ui.sequences(), latest);

  // The key that opens a record must not go on to press the dialog's own button.
  const row = ui.row();
  let used = 0;
  const press = (key) => row.keydown({ key, target: row, currentTarget: row, preventDefault() { used++; } });
  press("Tab");
  assert.deepEqual([used, ui.dialogs()], [0, 0]);
  press("Enter");
  assert.deepEqual([used, ui.dialogs()], [1, 1]);
});

test("only records of work that did not go as it should can be shown", { skip: !supported }, async (t) => {
  const ui = page(), outcomes = ["authorized_release", "rejected", "committed", "denied", "started", "failed", "completed", "unknown", "succeeded", "something_new"];
  t.mock.method(globalThis, "fetch", async (_, { body }) => {
    if (JSON.parse(body).operation === "tenant_audit_capacity") return Response.json({ result: { capacity: {} } });
    const records = outcomes.map((outcome, sequence) => ({ sequence, event: { timestamp_ms: 0, principal: "Alice", action: "read", outcome } }));
    return Response.json({ result: { records, next_sequence: 10, through_sequence: 10 } });
  });
  await audit.load({ tenant: () => ({}) });
  assert.equal(ui.sequences().length, 10);
  ui.only(true);
  assert.deepEqual(ui.sequences(), ["9", "7", "5", "3", "1"]);
  ui.only(false);
  assert.equal(ui.sequences().length, 10);
});

test("a failed page leaves earlier records visible and navigation stops the batch", { skip: !supported }, async (t) => {
  const ui = page(), cursors = [];
  t.mock.method(globalThis, "fetch", async (_, { body }) => {
    const { operation, input } = JSON.parse(body);
    if (operation === "service_audit_capacity") return Response.json({ result: {} });
    const sequence = input.cursor?.next_sequence ?? 0;
    cursors.push(sequence);
    if (cursors.length === 3) return Response.json({ error: { code: "FORBIDDEN" } }, { status: 403 });
    const records = [{ sequence, timestamp_ms: 0, event: { kind: "read", outcome: "ok" } }];
    return Response.json({ result: { records, next_sequence: sequence + 1, through_sequence: 100 } });
  });
  await audit.load({ control: () => ({}), members: () => [] }, "service");
  const load = ui.button("Load up to 10,000");
  await load.click({ currentTarget: load });
  assert.deepEqual(ui.sequences(), ["1", "0"]);
  assert.equal(ui.failures(), 1);
  assert.equal(load.disabled, false);
  const retry = load.click({ currentTarget: load });
  ui.leave();
  await retry;
  assert.deepEqual(cursors, [0, 1, 2, 2]);
  assert.equal(ui.tables(), 2);
});
