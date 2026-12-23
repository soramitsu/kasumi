// node --test crates/kasumi-console/tests/ui/
import assert from "node:assert/strict";
import test from "node:test";
import { canonical, copy, diff, number, parse, print, supported, text } from "../../ui/json.js";

test("numbers keep their exact text", { skip: !supported }, () => {
  const source = '{"a":12345678901234567890,"b":1.10,"c":1e3,"d":-0,"e":42,"f":[0.1]}';
  assert.equal(print(parse(source), 0), source);
  assert.equal(print(copy(parse(source)), 0), source);
  assert.equal(parse(source).e, 42);
  assert.equal(text(parse(source).b), "1.10");
  assert.equal(number(parse(source).c), 1000);
  assert.ok(Number.isNaN(number(null)) && Number.isNaN(number(undefined)));
});

test("equal values compare equal in any member order", { skip: !supported }, () => {
  assert.equal(canonical(parse('{"a":[1,{"x":1.0,"y":null}],"b":2}')), canonical(parse('{"b":2,"a":[1,{"y":null,"x":1.0}]}')));
  assert.notEqual(canonical(parse('{"a":1.0}')), canonical(parse('{"a":1}')));
});

test("a diff rebuilds both sides", () => {
  const cases = [["a\nb\nc", "a\nx\nc"], ["", "a"], ["a\nb", "a\nb"], ["1\n2\n3\n4", "0\n1\n3\n4\n5"], ["a\na\na", "a\na"]];
  for (const [before, after] of cases) {
    const lines = diff(before, after);
    const side = (without) => lines.filter(([mark]) => mark !== without).map(([, line]) => line).join("\n");
    assert.equal(side("+"), before);
    assert.equal(side("-"), after);
  }
  assert.equal(diff("a\nb\nc", "a\nx\nc").filter(([mark]) => mark !== " ").length, 2);
});
