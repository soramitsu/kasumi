"""Reviewer's mutants of patch 0006. (id, file, before, after, expectation) with expectation:
K behavioural change, must be killed; E equivalent for every caller; S changes shape or cost only (inline attribute, lint)."""
SO, RI = "crates/makoto-cgen/src/scalar_order.rs", "crates/makoto-cgen/src/rust_inline.rs"
CMP = 'code.line("let order = v0.cmp(&v2);");'
NONE = 'code.line("let Some(tails) = tails else { return order; };");'
NE = 'code.line("if order.is_ne() { return order; }");'
CALL = 'code.line("let (v1, v3) = tails();");'
LAST = 'code.line("v1.cmp(&v3)");'
SIG = "tails: Option<impl FnOnce() -> ({t}, {t})>) -> ::core::cmp::Ordering"
M = [
 ("m01-first-reversed", SO, CMP, CMP.replace("v0.cmp(&v2)", "v2.cmp(&v0)"), "K"),
 ("m02-last-reversed", SO, LAST, LAST.replace("v1.cmp(&v3)", "v3.cmp(&v1)"), "K"),
 ("m03-return-on-equal", SO, NE, NE.replace("is_ne", "is_eq"), "K"),
 ("m04-only-less-returns", SO, NE, NE.replace("is_ne", "is_lt"), "K"),
 ("m05-only-greater-returns", SO, NE, NE.replace("is_ne", "is_gt"), "K"),
 ("m06-always-call", SO, NE, "", "K"),
 ("m07-call-before-test", SO, NE + "\n        " + CALL, CALL + "\n        " + NE, "K"),
 ("m08-none-is-equal", SO, NONE, NONE.replace("return order", "return ::core::cmp::Ordering::Equal"), "K"),
 ("m09-none-reversed", SO, NONE, NONE.replace("return order", "return order.reverse()"), "K"),
 ("m10-tails-exchanged", SO, CALL, CALL.replace("(v1, v3)", "(v3, v1)"), "K"),
 ("m11-call-twice", SO, (SIG, CALL), (SIG.replace("impl FnOnce", "impl Fn"), 'code.line("tails(); let (v1, v3) = tails();");'), "K"),
 ("m12-fn-bound", SO, SIG, SIG.replace("impl FnOnce", "impl Fn"), "K"),
 ("m13-fnmut-bound", SO, (SIG, NONE), (SIG.replace("impl FnOnce", "impl FnMut"), NONE.replace("Some(tails)", "Some(mut tails)")), "K"),
 ("m14-first-as-u64", SO, CMP, CMP.replace("v0.cmp(&v2)", "(v0 as u64).cmp(&(v2 as u64))"), "K"),
 ("m15-last-as-u64", SO, LAST, LAST.replace("v1.cmp(&v3)", "(v1 as u64).cmp(&(v3 as u64))"), "K"),
 ("m16-last-as-i64", SO, LAST, LAST.replace("v1.cmp(&v3)", "(v1 as i64).cmp(&(v3 as i64))"), "K"),
 ("m17-last-as-i128", SO, LAST, LAST.replace("v1.cmp(&v3)", "(v1 as i128).cmp(&(v3 as i128))"), "K"),
 ("m18-first-as-u128", SO, CMP, CMP.replace("v0.cmp(&v2)", "(v0 as u128).cmp(&(v2 as u128))"), "K"),
 ("m19-last-by-difference", SO, LAST, LAST.replace("v1.cmp(&v3)", "v1.wrapping_sub(v3).cmp(&0)"), "K"),
 ("m20-parameters-exchanged", SO, "pub fn lazy_ordering_{name}(v0: {t}, v2: {t},", "pub fn lazy_ordering_{name}(v2: {t}, v0: {t},", "K"),
 ("m21-zero-tie-is-equal", SO, NE, NE.replace("order.is_ne()", "order.is_ne() || v0 == 0"), "K"),
 ("m22-max-tie-is-equal", SO, NE, NE.replace("order.is_ne()", "order.is_ne() || v0 == {t}::MAX").replace('code.line("', 'code.line(format!("').replace("{ return order; }", "{{ return order; }}").replace('");', '"));'), "K"),
 ("m23-tie-test-truncated", SO, NE, NE.replace("order.is_ne()", "v0 as u32 != v2 as u32"), "K"),
 ("m24-near-words-tie", SO, NE, NE.replace("order.is_ne()", "v0 ^ v2 > 1"), "K"),
 ("m25-forget-closure", SO, NE, NE.replace("{ return order; }", "{ ::core::mem::forget(tails); return order; }"), "K"),
 ("m26-other-name", SO, "pub fn lazy_ordering_{name}", "pub fn late_ordering_{name}", "K"),
 ("m27-no-wide-words", SO, "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {", "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        if self.input.is_wide() { return; }", "K"),
 ("m28-no-narrow-words", SO, "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {", "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        if self.input.bits() < 32 { return; }", "K"),
 ("m29-no-signed-words", SO, "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {", "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        if self.input.signed() { return; }", "K"),
 ("m30-wide-as-u64", SO, "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        let t = self.input.name();", "pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        let t = if self.input == IntTy::U128 { \"u64\" } else { self.input.name() };", "K"),
 ("m31-wide-last-truncated", SO, LAST, 'code.line(if self.input.is_wide() { "(v1 as u64).cmp(&(v3 as u64))" } else { "v1.cmp(&v3)" });', "K"),
 ("m32-i128-order-unsigned", SO, CMP, 'code.line(if self.input == IntTy::I128 { "let order = (v0 as u128).cmp(&(v2 as u128));" } else { "let order = v0.cmp(&v2);" });', "K"),
 ("m33-usize-last-reversed", SO, LAST, 'code.line(if self.input == IntTy::Usize { "v3.cmp(&v1)" } else { "v1.cmp(&v3)" });', "K"),
 ("m34-i8-last-reversed", SO, LAST, 'code.line(if self.input == IntTy::I8 { "v3.cmp(&v1)" } else { "v1.cmp(&v3)" });', "K"),
 ("m35-u16-always-calls", SO, NE, 'if self.input != IntTy::U16 { code.line("if order.is_ne() { return order; }"); }', "K"),
 ("m36-for-one-word-too", RI, "        order.emit_ordering(&mut code, name);", "        order.emit_ordering(&mut code, name);\n        order.emit_lazy_tail(&mut code, name);", "K"),
 ("m37-not-emitted", RI, "        order.emit_lazy_tail(&mut code, name);\n", "", "K"),
 ("m38-only-lazy", RI, "        order.emit_optional_tail(&mut code, name);\n", "", "K"),
 ("m39-folded-keys", SO, "(!order.reverse_low && f.locals[0].ty", "(f.locals[0].ty", "K"),
 ("m40-any-second-comparator", SO, "    if rank_call(different, [LocalId(0), LocalId(2)], LocalId(7))? != id {\n        return None;\n    }", "    rank_call(different, [LocalId(0), LocalId(2)], LocalId(7))?;", "K"),
 ("m41-cleared-comparator", SO, "        || cmp.clear_registers\n", "", "K"),
 ("m42-effect-comparator", SO, "        || !cmp.effects.is_empty()\n", "", "K"),
 ("m43-contract-comparator", SO, "        || cmp.trait_contract.is_some()\n", "", "K"),
 ("m44-required-comparator", SO, "        || !cmp.requires.is_empty()\n", "", "K"),
 ("m45-partial-comparator", SO, "    if cmp.partial\n        || cmp.clear", "    if cmp.clear", "K"),
 ("m46-tie-arguments-unordered", SO, "        && actual.as_slice() == args.map(|arg| Arg::Value(Copy(arg)))", "        && args.iter().all(|&arg| actual.contains(&Arg::Value(Copy(arg))))", "K"),
 ("m47-any-comparison-guard", SO, "        || binary(eq, BinOp::Eq, Copy(LocalId(0)), Copy(LocalId(2)))? != LocalId(4)", "        || [BinOp::Eq, BinOp::Le].into_iter().find_map(|op| binary(eq, op, Copy(LocalId(0)), Copy(LocalId(2))))? != LocalId(4)", "K"),
 ("m48-guard-on-any-words", SO, "        || binary(eq, BinOp::Eq, Copy(LocalId(0)), Copy(LocalId(2)))? != LocalId(4)", "        || [(0, 2), (1, 3)].into_iter().find_map(|(x, y)| binary(eq, BinOp::Eq, Copy(LocalId(x)), Copy(LocalId(y))))? != LocalId(4)", "K"),
 ("m49-first-arm-any-order", SO, "    if rank_call(different, [LocalId(0), LocalId(2)], LocalId(7))? != id {", "    if rank_call(different, [LocalId(0), LocalId(2)], LocalId(7)).or_else(|| rank_call(different, [LocalId(2), LocalId(0)], LocalId(7)))? != id {", "K"),
 ("e01-then", SO, LAST, LAST.replace("v1.cmp(&v3)", "order.then(v1.cmp(&v3))"), "E"),
 ("e02-equality-test", SO, NE, NE.replace("order.is_ne()", "v0 != v2"), "E"),
 ("e03-recursion-check", SO, "        || !cmp.decreases.is_empty()\n", "", "E"),
 ("e04-return-type-check", SO, " && f.ret == cmp.ret)", ")", "E"),
 ("e05-before-selecting", RI, "        order.emit_optional_tail(&mut code, name);\n        order.emit_lazy_tail(&mut code, name);", "        order.emit_lazy_tail(&mut code, name);\n        order.emit_optional_tail(&mut code, name);", "E"),
 ("s01-no-inline", SO, 'pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        let t = self.input.name();\n        code.line("#[inline(always)]");', 'pub(super) fn emit_lazy_tail(&self, code: &mut Code, name: &str) {\n        let t = self.input.name();', "S"),
 ("s02-no-lint-allowance", SO, '        code.line("#[allow(dead_code)]");\n        code.begin(&format!(\n            "pub fn lazy_', '        code.begin(&format!(\n            "pub fn lazy_', "S"),
]
def apply(tree, m):
    import pathlib
    _, file, before, after, _ = m
    path = pathlib.Path(tree) / file; text = path.read_text()
    for b, a in zip(*((before, after) if isinstance(before, tuple) else ((before,), (after,)))):
        # The lazy entry's lines are unique in the file except where the anchor says otherwise.
        start = text.index("pub(super) fn emit_lazy_tail") if file == SO and ("v0.cmp" in b or "tails" in b or "v1.cmp" in b or "is_ne" in b) and "emit_lazy_tail" not in b else 0
        assert text.count(b, start) == 1, (m[0], text.count(b, start), b)
        i = text.index(b, start); text = text[:i] + a + text[i + len(b):]
    path.write_text(text)
if __name__ == "__main__":
    import shutil, sys, tempfile, pathlib
    src = pathlib.Path(sys.argv[1])
    for m in M:
        with tempfile.TemporaryDirectory() as t:
            d = pathlib.Path(t) / "crates/makoto-cgen/src"; d.mkdir(parents=True)
            for f in ("scalar_order.rs", "rust_inline.rs"): shutil.copy(src / "crates/makoto-cgen/src" / f, d / f)
            before = [(d / f).read_text() for f in ("scalar_order.rs", "rust_inline.rs")]
            apply(t, m); assert before != [(d / f).read_text() for f in ("scalar_order.rs", "rust_inline.rs")], m[0]
    print(len(M), "mutants apply:", {k: sum(m[4] == k for m in M) for k in "KES"})
