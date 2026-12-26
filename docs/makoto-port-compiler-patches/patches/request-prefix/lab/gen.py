# writes src/main.rs: every candidate form of the prefix entry against the Rust expression, one binary
W = {"u16": (2, 0x2f76), "u32": (4, 0x2f76616c), "u64": (8, 3420028085488415535)}
def cmp(t, n, k): return f"b.first_chunk::<{n}>().is_some_and(|h| *h == {k}{t}.to_be_bytes())"
V = {
 "never":  lambda t,n,k: f"#[inline(never)] fn matches(b: &[u8]) -> bool {{ {cmp(t,n,k)} }} !v0 || v1().is_some_and(matches)",
 "hint":   lambda t,n,k: f"#[inline] fn matches(b: &[u8]) -> bool {{ {cmp(t,n,k)} }} !v0 || v1().is_some_and(matches)",
 "plain":  lambda t,n,k: f"fn matches(b: &[u8]) -> bool {{ {cmp(t,n,k)} }} !v0 || v1().is_some_and(matches)",
 "always": lambda t,n,k: f"#[inline(always)] fn matches(b: &[u8]) -> bool {{ {cmp(t,n,k)} }} !v0 || v1().is_some_and(matches)",
 "direct": lambda t,n,k: f"!v0 || v1().is_some_and(|b| {cmp(t,n,k)})",
 "starts": lambda t,n,k: f"!v0 || v1().is_some_and(|b| b.starts_with(&{k}{t}.to_be_bytes()))",
 # the rarely taken part (absent, short) out of line and cold
 "coldmiss": lambda t,n,k: f"#[cold] #[inline(never)] fn miss() -> bool {{ false }} !v0 || match v1().and_then(|b| b.first_chunk::<{n}>()) {{ Some(h) => *h == {k}{t}.to_be_bytes(), None => miss() }}",
 # the comparison marked unlikely, so that the bypass falls through
 "coldcmp": lambda t,n,k: f"if !v0 {{ return true; }} ::core::hint::cold_path(); v1().is_some_and(|b| {cmp(t,n,k)})",
 # the bypass marked unlikely
 "coldpass": lambda t,n,k: f"if !v0 {{ ::core::hint::cold_path(); return true; }} v1().is_some_and(|b| {cmp(t,n,k)})",
 # no branch on the comparison of the flag with the word: word or zero, as the byte entry reads it
 "word":   lambda t,n,k: f"!v0 || v1().and_then(|b| b.first_chunk::<{n}>()).map_or(0, |h| {t}::from_be_bytes(*h)) == {k}{t}",
}
out = ["mod harness;", "use harness::compare;",
 "pub struct Key { pub field: String, pub descending: bool }",
 "pub struct Request { pub limit: Option<usize>, pub pad: [u64; 14], pub sort: Vec<Key>, pub tail: [u64; 19] }"]
for t,(n,k) in W.items():
    s = k.to_bytes(n, "big").decode()
    for v,f in V.items():
        out.append(f"#[inline(always)] fn p_{v}_{t}<'a>(v0: bool, v1: impl FnOnce() -> Option<&'a [u8]>) -> bool {{ {f(t,n,k)} }}")
        out.append(f"#[inline] fn r_{v}_{t}(r: &Request) -> bool {{ p_{v}_{t}(r.limit.is_some(), || r.sort.first().map(|k| k.field.as_bytes())) }}")
    out.append(f"#[inline] fn rust_{t}(r: &Request) -> bool {{ r.limit.is_none() || r.sort.first().is_some_and(|k| k.field.starts_with({s!r})) }}".replace("'", '"'))
out.append('''
fn count(rs: &[Request], f: impl Fn(&Request) -> bool) -> usize { rs.iter().filter(|r| f(r)).count() }
fn main() {
    let only: Vec<String> = std::env::args().skip(1).collect();
    let on = |s: &str| only.is_empty() || only.iter().any(|o| s.contains(o.as_str()));
    let key = |f: &str| Key { field: f.into(), descending: true };
    let mut x = 0x65da_243c_b428_f391u64;
    let mut next = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    let kinds: [(Option<usize>, Vec<&str>); 6] = [(None, vec!["/group/region"]), (Some(3), vec![]), (Some(3), vec!["/"]),
        (Some(3), vec!["/group/region"]), (Some(3), vec!["/values/rows"]), (Some(3), vec!["/group/region", "/values/rows"])];
    for (name, pick) in [("unlimited", 0), ("none", 1), ("short", 2), ("group", 3), ("value", 4), ("second", 5), ("mixed", 6), ("mostly", 7)] {
        let v: Vec<Request> = (0..256).map(|_| {
            let r = next() as usize >> 7;
            let (limit, fields) = &kinds[match pick { 6 => r % 5, 7 => if r % 8 == 0 { 4 } else { 0 }, p => p }];
            Request { limit: *limit, pad: [0; 14], sort: fields.iter().map(|f| key(f)).collect(), tail: [0; 19] }
        }).collect();
''')
for t in W:
    for v in V:
        reps = 128
        out.append(f'        if on("{t}_{v}_") {{ compare(&format!("{t}_{v}_{{name}}"), &v, {reps}, r_{v}_{t}, rust_{t});')
        out.append(f'          let g = std::slice::from_ref(&v); compare(&format!("{t}_{v}_{{name}}_count"), g, {reps}, |g| count(g, r_{v}_{t}), |g| count(g, rust_{t})); }}')
out.append("    }\n}")
open("src/main.rs", "w").write("\n".join(out) + "\n")
