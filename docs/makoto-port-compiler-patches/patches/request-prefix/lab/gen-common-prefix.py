# the two outlined mismatch helpers of the common-prefix form: suffix (n > 48) and bounded, each never or hint
s = open("/private/tmp/claude-501/s/929253801893/scratchpad/patch0008/k/crates/kasumi-query/makoto/offset/inline.rs").read()
i = s.index("pub fn makoto_6kasumi_6offset_common"); i = s.rindex("#[inline(always)]", 0, i)
t = s[i:]; assert t.count("#[inline(never)]") == 2
a, b, c = t.split("#[inline(never)]")
out = ["mod harness;", "use harness::compare;"]
F = {"nn": ("never","never"), "hn": ("hint","never"), "nh": ("never","hint"), "hh": ("hint","hint")}
A = {"never": "#[inline(never)]", "hint": "#[inline]"}
for k, (x, y) in F.items(): out.append(f"mod {k} {{ {a}{A[x]}{b}{A[y]}{c} }}")
out.append('''
fn common(a: &[u8], b: &[u8]) -> usize { a.iter().zip(b).take_while(|(x, y)| x == y).count() }
fn bounded(a: &[u8], b: &[u8], n: usize) -> usize { common(&a[..n.min(a.len())], b) }
fn main() {
    let mut x = 0x65da_243c_b428_f391u64;
    let mut next = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    // (length, positions of the first difference: from, to; equal when from == length)
    for (name, n, lo, hi) in [("eq8", 8, 8, 8), ("eq24", 24, 24, 24), ("eq64", 64, 64, 64), ("d0", 24, 0, 1), ("d4", 24, 0, 8), ("d12", 24, 8, 16),
        ("d20", 24, 16, 24), ("long4", 64, 0, 16), ("long20", 64, 16, 24), ("long40", 64, 16, 64), ("long200", 256, 16, 256), ("any", 40, 0, 41)] {
        let v: Vec<(Vec<u8>, Vec<u8>, usize)> = (0..256).map(|_| {
            let a: Vec<u8> = (0..n).map(|_| next() as u8).collect(); let mut b = a.clone();
            let at = if lo == hi { lo } else { lo + (next() as usize >> 9) % (hi - lo) };
            if at < n { b[at] ^= 1 << (next() % 8); }
            (a, b, n)
        }).collect();
''')
for k in F:
    out.append(f'        compare(&format!("common_{k}_{{name}}"), &v, 64, |(a, b, _)| {k}::makoto_6kasumi_6offset_common(a, b), |(a, b, _)| common(a, b));')
    out.append(f'        compare(&format!("bounded_{k}_{{name}}"), &v, 64, |(a, b, n)| {k}::bounded_makoto_6kasumi_6offset_common(a, b, *n), |(a, b, n)| bounded(a, b, *n));')
    # a caller narrowing one shared prefix over a run of keys
    out.append(f'        let run = std::slice::from_ref(&v); compare(&format!("narrow_{k}_{{name}}"), run, 64, |r| r.iter().fold(n, |m, (a, b, _)| m.max(1).min({k}::bounded_makoto_6kasumi_6offset_common(a, b, m) + 1)), |r| r.iter().fold(n, |m, (a, b, _)| m.max(1).min(bounded(a, b, m) + 1)));')
out.append("    }\n}")
open("src/main.rs", "w").write("\n".join(out) + "\n")
