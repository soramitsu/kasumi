"""Extract selected argument and workload decisions from every benchmark binary."""
import re
import tomllib

from rust_source import ROOT, Cursor, body, read, tokens, write_or_check


def at(items, syntax):
    needle = tokens(syntax)
    hits = [i for i, t in enumerate(items)
            if t == needle[0] and items[i:i + len(needle)] == needle]
    if len(hits) != 1:
        raise ValueError(f"expected exactly one benchmark fragment {syntax}")
    c = Cursor(items)
    c.pos = hits[0] + len(needle)
    return c


def number(c):
    # The shared lexer represents 1_000 as the adjacent tokens 1 and _000.
    match = c.items[c.pos]
    c.pos += 1
    if re.fullmatch(r"_[0-9_]+", c.items[c.pos]):
        match += c.items[c.pos]
        c.pos += 1
    if not re.fullmatch(r"[0-9][0-9_]*", match):
        raise ValueError(f"expected a decimal integer at {match}")
    return int(match.replace("_", ""))


def dimensions(embedded, loopback):
    c = at(body(embedded, "fn parse"), "ensure!(options.documents > 0 && options.documents <=")
    embedded_docs = number(c)
    c.expect("&& options.operations > 0 && options.operations <=")
    embedded_ops = number(c)
    c.expect(', "invalid document/operation count");')
    c.expect('ensure!(!options.tenants.is_empty() && options.tenants.iter().all(|n| *n > 0 && *n <= options.documents && *n <=')
    embedded_tenants = number(c)
    c.expect('), "tenant counts must be 1..min(documents,1000)");')
    at(body(embedded, "fn main"), "let options = Options::parse()?;")
    c = at(body(loopback, "fn main"), "ensure!(documents > 0 && documents <=")
    loop_docs = number(c)
    c.expect("&& operations > 0 && operations <=")
    loop_ops = number(c)
    c.expect("&& tenants.iter().all(|n| *n > 0 && *n <=")
    loop_tenants = number(c)
    c.expect('&& *n <= documents), "invalid counts"); for tenant_count in tenants {')
    return [
        "def embeddedBounds (d o : Nat) (ts : List Nat) : Prop :=",
        f"  0 < d ∧ d ≤ {embedded_docs} ∧ 0 < o ∧ o ≤ {embedded_ops} ∧ ts ≠ [] ∧",
        f"  ∀ t ∈ ts, 0 < t ∧ t ≤ d ∧ t ≤ {embedded_tenants}", "",
        "def loopbackBounds (d o : Nat) (ts : List Nat) : Prop :=",
        f"  0 < d ∧ d ≤ {loop_docs} ∧ 0 < o ∧ o ≤ {loop_ops} ∧",
        f"  ∀ t ∈ ts, 0 < t ∧ t ≤ {loop_tenants} ∧ t ≤ d", "",
    ]


def compare(source):
    c = Cursor(body(body(source, "impl Workload"), "fn parse"))
    c.expect("Ok(match value {")
    parsed = []
    while c.items[c.pos].startswith('"'):
        word = c.string()
        c.expect("=> Self::")
        parsed.append((word, c.word()))
        c.expect(",")
    c.expect('other => bail!("unknown workload {other}\\n{USAGE}"), })')
    c.done()
    c = at(body(source, "fn main"), "runtime.block_on(async move {match options.workload {")
    arms = {}
    while c.take("Workload::"):
        name = c.word()
        c.expect("=>")
        arms[name] = c.word()
        c.expect("(options).await,")
    c.expect("_ =>")
    default = c.word()
    c.expect("(options).await, } })?;")
    at(body(source, "fn main"), "let options = parse_options()?;")
    at(body(source, "fn parse_options"), 'let workload = Workload::parse(&take("workload").context(USAGE)?)?;')
    return ["def compareHandler : String → Option String"] + [
        f'  | {w} => some "{arms.get(k, default)}"' for w, k in parsed
    ] + ["  | _ => none", ""]


def capacity(source):
    c = Cursor(body(source, "fn main"))
    c.expect("let args = std::env::args().skip(1).collect::<Vec<_>>();"
             "let [configuration,mode,output,flags @ ..] = args.as_slice() else {anyhow::bail!(")
    c.string()
    c.expect("); }; ensure!((mode ==")
    load = c.string()
    c.expect("&& (flags == [")
    consent = c.string()
    c.expect('] || (flags.len() == 3 && flags[..2] == [')
    second = c.string()
    c.expect(",")
    after = c.string()
    c.expect("]))) || (matches!(mode.as_str(),")
    first_read = c.string()
    c.expect("|")
    other_read = c.string()
    c.expect(") && flags.is_empty()) || (mode ==")
    resolve = c.string()
    c.expect("&& flags.len() == 1),")
    c.string()
    c.expect("); let path = Path::new(configuration).canonicalize()?;")
    return ["def capacityArgs (mode : String) (flags : List String) : Bool :=",
            f"  (mode == {load} && (flags == [{consent}] ||",
            f"    (flags.length == 3 && flags.take 2 == [{second}, {after}]))) ||",
            f"  ((mode == {first_read} || mode == {other_read}) && flags.isEmpty) ||",
            f"  (mode == {resolve} && flags.length == 1)", ""]


def network(source):
    run = body(source, "fn run")
    c = Cursor(run)
    c.expect("validate(&config)?;")
    c = at(body(source, "fn validate"), "ensure!(!config.targets.is_empty() && config.targets.len() <= 10000 && config.operations > 0 && config.operations <=")
    bound = number(c)
    c.expect(',')
    c = at(run, "let writes = allow_writes && targets.iter().all(|target| target.mutation_body.is_some()); for (name,percent) in [")
    percentages = []
    while c.take("("):
        c.string()
        c.expect(",")
        percentages.append(number(c))
        c.expect("),")
    c.expect("] { if percent > 0 && !writes {continue;} result.phase=name.into(); checkpoint(&result)?;"
             "let mut samples=Samples::new(name, config.operations); for operation in 0..config.operations {"
             "let target=&targets[operation % targets.len()]; let started=Instant::now();"
             "let outcome=if (operation+1)*percent/100 > operation*percent/100 {"
             'client.mutate(target,&format!("{run_id}-{percent}-{operation}")).await } else {client.get(target).await};')
    return [f"def networkPercents : List Nat := {percentages}", f"def maxNetworkOps : Nat := {bound}",
            "def networkMutates (consent allBodies : Bool) (pct i : Nat) : Bool :=",
            "  !(pct > 0 && !(consent && allBodies)) && ((i+1)*pct/100 > i*pct/100)", ""]


def generate():
    root = ROOT / "crates/kasumi-bench"
    bins = {r["name"]: r["path"] for r in tomllib.loads((root / "Cargo.toml").read_text())["bin"]}
    names = ["kasumi-bench" + suffix for suffix in ["", "-loopback", "-capacity", "-network", "-compare"]]
    if set(bins) != set(names):
        raise ValueError("review benchmark binary coverage")
    implicit = {str(p.relative_to(root)) for p in (root / "src/bin").glob("*.rs")}
    if not implicit <= set(bins.values()):
        raise ValueError("unreviewed implicit Cargo binary")
    embedded, loopback, cap, net, comp = [read("crates/kasumi-bench/" + bins[n]) for n in names]
    decls = dimensions(embedded, loopback) + compare(comp) + capacity(cap) + network(net)
    return "\n".join(["-- Generated by scripts/benchmark.py.", "namespace Kasumi.Benchmark", "",
                      *decls, "end Kasumi.Benchmark", ""])


if __name__ == '__main__':
    write_or_check("BenchmarkExtracted", generate())
