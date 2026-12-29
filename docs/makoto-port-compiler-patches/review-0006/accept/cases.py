"""Reviewer's programs for patch 0006. The package is "r". No Kasumi name occurs here."""
INTS = ["u8", "u16", "u32", "u64", "usize", "u128", "i8", "i16", "i32", "i64", "i128"]
RESULTS = ["u8", "u16", "u32", "u64", "usize", "u128"]

RANK = "if x < y {{ {0} }} else if x == y {{ {1} }} else {{ {2} }}"

def order(name, ty, res, bias, head="fn"):
    return f"{head} {name}(x: {ty}, y: {ty}) -> {res} {{ {RANK.format(bias - 1, bias, bias + 1)} }}\n"

def pair(name, rank, ty, res, head="pub fn"):
    return (f"{head} {name}(a: {ty}, b: {ty}, c: {ty}, d: {ty}) -> {res} "
            f"{{ if a == c {{ {rank}(b, d) }} else {{ {rank}(a, c) }} }}\n")

def positives():
    """(name, ty, res, bias) for every word type, unsigned rank type and accepted bias."""
    return [(f"q{i}_{ty}_{res}_{bias}", ty, res, bias)
            for i, (ty, res, bias) in enumerate((t, r, b) for t in INTS for r in RESULTS for b in (1, 2))]

def positive_source():
    s = "fn main() {}\n"
    for name, ty, res, bias in positives():
        s += order("k_" + name, ty, res, bias) + pair(name, "k_" + name, ty, res)
    return s

B = "fn main() {}\n"
K = order("rank", "u64", "u8", 1)
K2 = order("rank2", "u64", "u8", 1)
def p(body, params="a: u64, b: u64, c: u64, d: u64", ret="u8", head="pub fn", tail=""):
    return f"{head} pair({params}) -> {ret} {tail} {{ {body} }}\n"
GOOD = "if a == c { rank(b, d) } else { rank(a, c) }"

# name -> source. None of these may have a `lazy_ordering_` entry.
NEAR = {
    "two_comparators": K + K2 + p("if a == c { rank(b, d) } else { rank2(a, c) }"),
    "two_comparators_other": K + K2 + p("if a == c { rank2(b, d) } else { rank(a, c) }"),
    "swapped_tie": K + p("if a == c { rank(d, b) } else { rank(a, c) }"),
    "swapped_first": K + p("if a == c { rank(b, d) } else { rank(c, a) }"),
    "swapped_both": K + p("if a == c { rank(d, b) } else { rank(c, a) }"),
    "swapped_test": K + p("if c == a { rank(b, d) } else { rank(a, c) }"),
    "negated_test": K + p("if a != c { rank(a, c) } else { rank(b, d) }"),
    "negated_test_wrong": K + p("if a != c { rank(b, d) } else { rank(a, c) }"),
    "arms_exchanged": K + p("if a == c { rank(a, c) } else { rank(b, d) }"),
    "less_test": K + p("if a <= c { rank(b, d) } else { rank(a, c) }"),
    "tails_first": K + p("if b == d { rank(a, c) } else { rank(b, d) }"),
    "tails_guard": K + p("if b == d { rank(b, d) } else { rank(a, c) }"),
    "mixed_guard": K + p("if a == d { rank(b, d) } else { rank(a, c) }"),
    "same_side_guard": K + p("if a == b { rank(b, d) } else { rank(a, c) }"),
    "tail_in_test": K + p("if a == c && b != d { rank(b, d) } else { rank(a, c) }"),
    "tail_in_other_arm": K + p("if a == c { rank(b, d) } else { if b == d { rank(a, c) } else { rank(c, a) } }"),
    "tail_result_other_arm": K + p("if a == c { rank(b, d) } else { if d == 7 { 1 } else { rank(a, c) } }"),
    "tail_before": K + p("let z = b ^ d; if z == 3 { return 1; } " + GOOD),
    "tail_divides_before": K + p("if d == 0 { return 0; } let z = b / d; if z == 3 { return 1; } " + GOOD),
    "tail_after": K + p("let r = " + GOOD + "; if b == d { 1 } else { r }"),
    "crossed": K + p("if a == d { rank(b, c) } else { rank(a, d) }"),
    "one_tail": K + p("if a == c { rank(b, b) } else { rank(a, c) }"),
    "constant_tail": K + p("if a == c { rank(b, 0) } else { rank(a, c) }"),
    "changed_tail": K + p("if a == c { rank(b, d ^ 1) } else { rank(a, c) }"),
    "changed_first": K + p("if a == c { rank(b, d) } else { rank(a ^ 1, c) }"),
    "interleaved": K + p(GOOD, params="a: u64, c: u64, b: u64, d: u64"),
    "five_words": K + p(GOOD, params="a: u64, b: u64, c: u64, d: u64, e: u64"),
    "three_level": K + p("if a == c { if b == d { rank(e, f) } else { rank(b, d) } } else { rank(a, c) }",
                         params="a: u64, b: u64, e: u64, c: u64, d: u64, f: u64"),
    "narrow_tails": K + p("if a == c { rank(b as u64, d as u64) } else { rank(a, c) }",
                          params="a: u64, b: u32, c: u64, d: u32"),
    "narrow_heads": K + p("if a == c { rank(b, d) } else { rank(a as u64, c as u64) }",
                          params="a: u32, b: u64, c: u32, d: u64"),
    "requires_pair": K + p(GOOD, tail="requires a <= c"),
    "requires_rank": f"fn rank(x: u64, y: u64) -> u8 requires x < 100 {{ {RANK.format(0, 1, 2)} }}\n"
                     + p("if a >= 100 || b >= 100 { return 0; } " + GOOD),
    # The front end does not prove these, so the exact pair reaches the emitter.
    "requires_rank_exact": f"fn rank(x: u64, y: u64) -> u8 requires x < 9 {{ {RANK.format(0, 1, 2)} }}\n" + p(GOOD),
    "requires_rank_true": f"fn rank(x: u64, y: u64) -> u8 requires x >= 0 {{ {RANK.format(0, 1, 2)} }}\n" + p(GOOD),
    "effect_rank": f"fn rank(x: u64, y: u64) -> u8 uses io {{ println(); {RANK.format(0, 1, 2)} }}\n"
                   + p(GOOD, tail="uses io").replace("fn pair", "fn pair"),
    "effect_rank_declared": f"fn rank(x: u64, y: u64) -> u8 uses io {{ {RANK.format(0, 1, 2)} }}\n"
                            + p(GOOD, tail="uses io"),
    "effect_pair": K + p("print_uint(b); " + GOOD, tail="uses io"),
    "partial_rank": f"partial fn rank(x: u64, y: u64) -> u8 {{ {RANK.format(0, 1, 2)} }}\n"
                    + p(GOOD, head="pub partial fn"),
    "partial_pair": K + p(GOOD, head="pub partial fn"),
    "clear_rank": f"#[clear_registers] fn rank(x: u64, y: u64) -> u8 {{ {RANK.format(0, 1, 2)} }}\n" + p(GOOD),
    "recursive_rank": f"fn rank(x: u64, y: u64) -> u8 decreases y {{ if y > 9 {{ return rank(x, y - 1); }} {RANK.format(0, 1, 2)} }}\n" + p(GOOD),
    "signed_result": f"fn rank(x: u64, y: u64) -> i8 {{ {RANK.format(0, 1, 2)} }}\n" + p(GOOD, ret="i8"),
    "minus_one": f"fn rank(x: u64, y: u64) -> i8 {{ if x < y {{ -1 }} else if x == y {{ 0 }} else {{ 1 }} }}\n" + p(GOOD, ret="i8"),
    "folded_rank": "fn rank(x: u8, y: u8) -> u8 { let m = if x < 128 { 127 - x } else { x }; let n = if y < 128 { 127 - y } else { y };"
                   f" {RANK.format(0, 1, 2).replace('x', 'm').replace('y', 'n')} }}\n" + p(GOOD, params="a: u8, b: u8, c: u8, d: u8"),
    "greater_first": f"fn rank(x: u64, y: u64) -> u8 {{ if x > y {{ 2 }} else if x == y {{ 1 }} else {{ 0 }} }}\n" + p(GOOD),
    "descending": f"fn rank(x: u64, y: u64) -> u8 {{ if x > y {{ 0 }} else if x == y {{ 1 }} else {{ 2 }} }}\n" + p(GOOD),
    "less_equal": f"fn rank(x: u64, y: u64) -> u8 {{ if x <= y {{ 0 }} else if x == y {{ 1 }} else {{ 2 }} }}\n" + p(GOOD),
    "two_way": f"fn rank(x: u64, y: u64) -> u8 {{ if x < y {{ 0 }} else {{ 1 }} }}\n" + p(GOOD),
    "boolean": f"fn rank(x: u64, y: u64) -> bool {{ x < y }}\n" + p(GOOD, ret="bool"),
    "rank_of_masked": f"fn rank(x: u64, y: u64) -> u8 {{ let y = y & 255; {RANK.format(0, 1, 2)} }}\n" + p(GOOD),
    "slices": K + p("if a == c { rank(b[0], d[0]) } else { rank(a, c) }".replace("rank(b[0], d[0])", "if b.len() > 0 && d.len() > 0 { rank(b[0], d[0]) } else { 1 }"),
                    params="a: u64, b: &[u64], c: u64, d: &[u64]"),
    "out_parameter": K + p("out = b; " + GOOD, params="a: u64, b: u64, c: u64, d: u64, out: &mut u64"),
    "assertion": K + p("let t = a == c; if t { let r = rank(b, d); return r; } rank(a, c)"),
    "single_word": order("pair", "u64", "u8", 1, "pub fn"),
    "private_pair": K + pair("hidden", "rank", "u64", "u8", "fn") + "pub fn pair(a: u64, b: u64) -> u8 { hidden(a, b, b, a) }\n",
    "nested_ranks": K + K2.replace("rank2", "outer") + p("if a == c { rank(b, d) } else { outer(a, c) }"),
}
# Every other assignment of the tags 0..2, repeated tags and other biases.
import itertools
for t in itertools.product(range(4), repeat=3):
    if t not in ((0, 1, 2), (1, 2, 3)):
        NEAR["tags_%d%d%d" % t] = f"fn rank(x: u64, y: u64) -> u8 {{ {RANK.format(*t)} }}\n" + p(GOOD)
NEAR["tags_345"] = f"fn rank(x: u64, y: u64) -> u8 {{ {RANK.format(3, 4, 5)} }}\n" + p(GOOD)
NEAR = {k: B + v for k, v in NEAR.items()}

# Programs that must keep the entry: what the recognition may not depend on.
STILL = {
    "public_rank": order("rank", "u64", "u8", 1, "pub fn") + p(GOOD),
    "other_names": order("zebra", "u32", "u16", 2) + pair("quagga", "zebra", "u32", "u16"),
    "contract": K + p(GOOD, tail="ensures result <= 2").replace(" ensures", "\n    ensures"),
    "shared_rank": K + p(GOOD) + pair("second", "rank", "u64", "u8"),
    "inline_rank": "#[inline(always)] " + K + p(GOOD),
}
STILL = {k: B + v for k, v in STILL.items()}
# The attribute on the exported pair itself. The base already gives it inline bodies.
CLEAR_PAIR = B + K + "#[clear_registers]\n" + p(GOOD)
TRAIT_JSON = '{"trait_name":"t","method":"m"}'
