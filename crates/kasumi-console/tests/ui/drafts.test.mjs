// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";

let said = 0;
globalThis.dispatchEvent = () => { said++; };
const { any, draft, has, keep } = await import("../../ui/drafts.js");

test("an edit is kept until it is saved or dropped", () => {
  assert.equal(any(), false);
  keep("i/operator/collections/bills", "text");
  assert.equal(draft("i/operator/collections/bills"), "text");
  assert.ok(any() && has("i/operator/collections") && has("i/operator/collections/bills"));
  assert.ok(!has("i/operator/coll") && !has("i/other/collections"), "only whole names match");
  keep("i/operator/collections/bills", "more");
  assert.equal(said, 1, "typing on does not redraw the frame");
  keep("i/operator/collections/bills", undefined);
  assert.equal(any(), false);
  assert.equal(said, 2);
});
