#!/usr/bin/env python3
"""Extract the positive kasumid dispatch patterns. Unknown Rust syntax is an error."""
import argparse
import hashlib
import json
from pathlib import Path
import re

from rust_source import tokens

HERE = Path(__file__).resolve().parents[1]
SRC = HERE.parents[1] / "crates/kasumi-server/src"
OUT = HERE / "Kasumi/DaemonRoutes.lean"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def function(file, name):
    # rustfmt places the closing brace of a module-level function at column 1.
    source = (SRC / file).read_text()
    matches = re.findall(r"^[^\n]*\bfn " + name + r"\([^{};]*?\{\n(.*?)^\}$", source, re.M | re.S)
    require(len(matches) == 1, f"could not isolate {file}::{name}")
    return matches[0]


# The entry/exit policy in Daemon.lean is a manually reviewed control-flow
# projection. Refuse to apply that review to changed function bodies. These
# stamps must be updated only after reviewing the projection against the edit.
REVIEWED = {
    ("bin/kasumid.rs", "main"): "c9460a7d4231d68beb9ba335df63a5ac357c642c9a0dfaab274d54781a1f5b86",
    ("bin/kasumid.rs", "async_main"): "68b4292bb53ab85a31b0abaeee4a6a40152f7459158ce941889ce77557cf42b7",
    ("bin/kasumid.rs", "invoked"): "387a49fba8873426de23750f984458f8339eba018952e5d60a4b38fc50f0bcb9",
    ("bin/kasumid.rs", "serve"): "bc65ef2efe27fada87872c3b09117a2aea5aea1bd8057943e5b0b5f7f009a74a",
    ("serve_options.rs", "parse"): "44eb6198c2a084cea8d6d1633c674b538186497f4d78466d4c8e9b74f3fcbd12",
    ("serve_options.rs", "process_snapshot_archive"): "d9fa99b97872f59f319fd47f39bbe436a5486d0cf3b586f014ba1fbf46d921c1",
    ("process_drain.rs", "finish"): "c34056a8c81750589348190a3fa7553a3e7d571006bf91a713fe137db8b618c4",
    ("startup_progress.rs", "exit_with_retained_owners"): "a5a2fd4c2cad27eaf1b7132d8a061320f56604d708283d354ef4a9c40de339fb",
}


def check_entry_policy():
    for (file, name), digest in REVIEWED.items():
        require(hashlib.sha256(function(file, name).encode()).hexdigest() == digest,
                f"{file}::{name} changed; review Kasumi.Daemon.invoke/exitSuccess against Rust")


def words(text):
    return " ".join(text.split())


def split_arms(body, indent):
    # Require each outer arm to have the forms we translate. Inner expressions
    # are opaque except for dispatchers that inspect action in a nested match.
    lines = body.splitlines(keepends=True)
    starts = [i for i, line in enumerate(lines)
              if re.match(r"^" + " " * indent + r"""(?:\[|_|"|\()""", line)]
    require(starts and starts[0] == 0, "missing first match arm")
    for start, stop in zip(starts, starts[1:] + [len(lines)]):
        arm = "".join(lines[start:stop])
        pre, sep, post = arm.partition("=>")
        require(sep, f"missing match arrow: {pre}")
        # Catch unrecognized outer arm starts instead of silently including them in a body.
        for line in post.splitlines()[1:]:
            if len(line) - len(line.lstrip()) == indent:
                require(line.strip() in ("{", "}", "},", "),", ")?,"), f"unrecognized outer syntax: {line}")
        # A valid new arm on the same line or at an unusual indentation must
        # not disappear into the previous handler. An arm body may only have
        # additional match arrows inside balanced Rust delimiters.
        nesting = []
        closing = {"(": ")", "[": "]", "{": "}"}
        for tok in tokens(post):
            if tok in closing:
                nesting.append(closing[tok])
            elif tok in (")", "]", "}"):
                require(nesting and nesting.pop() == tok, "unbalanced dispatch arm")
            elif tok == "=>":
                require(nesting, "unexpected additional outer match arm")
        require(not nesting, "unterminated dispatch arm")
        yield words(pre), post.strip()


def inner_actions(body):
    head, sep, tail = body.partition("match action.as_str() {\n")
    require(sep, "unguarded action lacks a recognized nested match")
    indent = len(tail) - len(tail.lstrip())
    end = re.search(r"^" + " " * (indent - 4) + r"}", tail, re.M)
    require(end, "unclosed nested action match")
    actions = []
    nested = list(split_arms(tail[:end.start()], indent))
    require([p for p, _ in nested].count("_") == 1 and nested[-1][0] == "_", "nested match default must be last")
    for pattern, result in nested:
        if pattern == "_":
            require(result.startswith("anyhow::bail!("), "nested fallback admits another action")
        else:
            require(re.fullmatch(r'"[a-z-]+"( \| "[a-z-]+")*', pattern), pattern)
            actions.extend(re.findall(r'"([a-z-]+)"', pattern))
    return actions


def positive(pattern, body):
    if pattern == "_":
        require(body == "return Ok(false),", "unexpected dispatch default")
        return []
    if pattern in ("[command, ..]", "[]"):
        require(body.startswith("bail!("), "unexpected binary default")
        return []
    m = re.fullmatch(r'\[([^\]]+)\] if command == "([a-z-]+)"(.*)', pattern)
    require(m, f"unsupported command pattern: {pattern}")
    binding, command, guard = m.groups()
    fields = [s.strip() for s in binding.strip(" ,").split(",")]
    require(fields[0] == "command", pattern)
    if fields == ["command", ".."]:
        require(re.match(r'(?:\{\s*)?anyhow::bail!\(', body), "family fallback admits another action")
        return []
    flags = []
    arities = [("exactly", len(fields))]
    actions = [None]
    if fields[-1] == "rest @ ..":
        require(command == "init" and not guard and fields == ["command", "rest @ .."], pattern)
        arities = [("atLeast", 1)]
    elif fields[-1] == "control @ ..":
        require(guard.endswith(" && control.len() <= 1"), guard)
        guard = guard.removesuffix(" && control.len() <= 1")
        arities = [("exactly", len(fields) - 1), ("exactly", len(fields))]
    elif fields[-1] == "identity @ ..":
        suffix = " && (identity.is_empty() || identity.len() == 2)"
        require(guard.endswith(suffix), guard)
        guard = guard.removesuffix(suffix)
        arities = [("exactly", len(fields) - 1), ("exactly", len(fields) + 1)]
    else:
        require(all(re.fullmatch(r"[a-z_]+", field) for field in fields), pattern)
    if "action" in fields:
        require(fields[1] == "action", pattern)
        if guard:
            atom = r'action == "[a-z-]+"'
            require(re.fullmatch(r" && (?:" + atom + r"|\(" + atom + r"(?: \|\| " + atom +
                                 r")+\)|matches!\(\s*action\.as_str\(\),\s*\"[a-z-]+\"(?: \| \"[a-z-]+\")+\s*\))", guard), guard)
            actions = re.findall(r'"([a-z-]+)"', guard)
        else:
            actions = inner_actions(body)
    elif guard:
        chunks = re.findall(r' && ([a-z_]+) == "(--[a-z-]+)"', guard)
        require(guard == "".join(f' && {k} == "{v}"' for k, v in chunks), guard)
        flags = [(fields.index(k), v) for k, v in chunks]
    return [(command, action, arity, flags) for action in actions for arity in arities]


def collect():
    forms = []
    closed_families = set()
    closed_arities = set()
    modules = ["recovery_cli", "backup_cli", "audit_cli", "client_pins"]
    for name in modules + ["standalone_cli", "bin/kasumid"]:
        file = name + ".rs"
        body = function(file, "run" if name.startswith("bin/") else "command")
        if name == "client_pins":
            head, sep, rest = body.partition("    let output = match (action.as_str(), rest) {\n")
            prefix = ('let [command, action, configuration, rest @ ..] = arguments else { return Ok(false); }; '
                      'if command != "client-certificate" { return Ok(false); } let configuration = Path::new(configuration);')
            require(sep and words(head) == prefix, file)
            arms, sep, after = rest.partition("    };\n")
            require(sep and words(after) == 'println!("{}", serde_json::to_string_pretty(&output)?); Ok(true)', file)
            pins = list(split_arms(arms, 8))
            require([p for p, _ in pins].count("_") == 1 and pins[-1][0] == "_", file)
            require("client-certificate" not in closed_families, file)
            closed_families.add("client-certificate")
            for p, b in pins:
                if p == "_":
                    require(b.startswith("anyhow::bail!("), file)
                    continue
                m = re.fullmatch(r'\("([a-z-]+)", \[([a-z, ]*)\]\)', p)
                require(m, p)
                n = len(m[2].split(",")) if m[2] else 0
                forms.append(("client-certificate", m[1], ("exactly", 3 + n), []))
            continue
        head, sep, rest = body.partition("    match arguments {\n")
        arms, end, after = rest.rpartition("    }\n")
        require(sep and end, file)
        if name == "standalone_cli":
            expect = " ".join(f"if crate::{mod}::command(arguments).await? {{ return Ok(true); }}" for mod in modules)
        elif name == "bin/kasumid":
            expect = "if kasumi_server::standalone_cli::command(arguments).await? { return Ok(()); }"
        else:
            expect = ""
        require(words(head) == expect, f"dispatch delegation changed in {file}")
        require(after.strip() == ("" if name == "bin/kasumid" else "Ok(true)"), file)
        cases = list(split_arms(arms, 8))
        patterns = [p for p, _ in cases]
        if name == "bin/kasumid":
            require(patterns[-2:] == ["[command, ..]", "[]"] and
                    all(p not in ("[command, ..]", "[]", "_") for p in patterns[:-2]), file)
        else:
            require(patterns.count("_") == 1 and patterns[-1] == "_", file)
        for p, b in cases:
            routes = positive(p, b)
            for command, _, arity, _ in routes:
                require(command not in closed_families, f"shadowed command in {file}: {p}")
                for closed_command, length in closed_arities:
                    if command == closed_command:
                        overlap = arity[1] == length or (arity[0] == "atLeast" and arity[1] <= length)
                        require(not overlap, f"earlier inner wildcard shadows {p} in {file}")
            # An unguarded action arm matches its whole family at this arity:
            # the inner wildcard rejects unknown actions before later arms.
            if routes and "action" in p.partition(" if ")[0].split(", ") and "match action.as_str()" in b:
                if all(r[1] is not None for r in routes) and "action" not in p.partition(" if ")[2]:
                    for command, _, arity, _ in routes:
                        require(arity[0] == "exactly", f"unsupported variable wildcard family {p}")
                        closed_arities.add((command, arity[1]))
            closed = re.fullmatch(r'\[command, \.\.\] if command == "([a-z-]+)"', p)
            if closed:
                closed_families.add(closed[1])
            forms.extend(routes)
    return forms


def render(forms):
    rows = []
    for command, action, (kind, n), flags in forms:
        act = "some " + json.dumps(action) if action else "none"
        fs = ", ".join(f'({p}, "{s}")' for p, s in flags)
        rows.append(f'  ⟨"{command}", {act}, .{kind} {n}, [{fs}]⟩')
    return ("-- Generated by scripts/daemon_routes.py from the kasumid operator dispatchers.\n"
            "import Kasumi.DaemonSyntax\n\nnamespace Kasumi.Daemon\n\ndef operatorForms : List Form := [\n"
            + ",\n".join(rows) + "\n]\n\nend Kasumi.Daemon\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write", action="store_true", help="refresh generated Lean source")
    mode.add_argument("--check", action="store_true", help="check generated Lean source (default)")
    args = parser.parse_args()
    check_entry_policy()
    source = render(collect())
    if args.write:
        OUT.write_text(source)
    elif not OUT.exists() or OUT.read_text() != source:
        raise SystemExit("stale DaemonRoutes.lean; run daemon_routes.py --write and review the contract")
