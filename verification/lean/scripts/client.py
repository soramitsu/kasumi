#!/usr/bin/env python3
"""Extract the kasumictl routing vocabulary and database-error/status match tables.

Only the small Rust constructs below are translated. A different selector or
pattern requires review. Command bodies, OS strings, and I/O are not translated.
"""

import json
import re
from rust_source import ROOT, Cursor, body as rust_body, tokens, write_or_check


def require(ok, message):
    if not ok:
        raise ValueError(message)


def source(path):
    return (ROOT / path).read_text().partition("#[cfg(test)]\nmod tests")[0]


def section(text, pattern):
    matches = re.findall(pattern, text, re.MULTILINE | re.DOTALL)
    require(len(matches) == 1, f"expected one Rust fragment: {pattern}")
    return matches[0]


def function(text, name):
    return section(text, rf"^\s*(?:pub )?(?:async )?(?:const )?fn {name}\b[^{{]*\{{(.*?)^\s*\}}(?=\n\s*\n|\n\}})")


def check(actual, expected):
    require(tokens(actual) == tokens(expected), f"unsupported Rust: {actual[:160]}")


def names(text, separator):
    word = r'"([a-z0-9-]+)"'
    require(re.fullmatch(rf"\s*{word}(?:\s*{separator}\s*{word})*\s*,?\s*", text),
            f"expected a list of command words: {text}")
    return re.findall(word, text)


def constant(text, name):
    size, body = section(text, rf"^const {name}: \[&str; (\d+)\] = \[(.*?)\];")
    result = names(body, ",")
    require(len(result) == int(size), f"invalid Rust array size for {name}")
    return result


def variants(text, name):
    body = section(text, rf"^pub enum {name} \{{(.*?)^\}}")
    words = tokens(body)
    require(words[1::2] == [","] * len(words[::2]), f"unsupported {name}")
    require(all(w.isidentifier() for w in words[::2]), f"unsupported {name} variant")
    return words[::2]


def lean_list(items):
    return "[" + ", ".join(map(json.dumps, items)) + "]"


def lean_enum(name, cases):
    return f"inductive {name} where\n" + "".join(f"  | {c}\n" for c in cases) + \
        "  deriving DecidableEq, Repr\n"


def error_tables(data, types):
    classes = variants(data, "ErrorClass")
    codes = variants(types, "ErrorCode")
    status = section(data, r"pub const fn exit_code\(self\) -> u8 \{\s*match self \{(.*?)\}\s*\}")
    pairs = re.findall(r"Self::(\w+)\s*=>\s*(\d+)\s*,", status)
    check(status, "".join(f"Self::{c} => {n}," for c, n in pairs))
    require(sorted(c for c, _ in pairs) == sorted(classes), "non-exhaustive exit codes")
    output = [lean_enum("ErrorClass", classes), lean_enum("DatabaseCode", codes)]
    output.append("def exitCode : ErrorClass → Nat\n" +
                  "\n".join(f"  | .{c} => {n}" for c, n in pairs) + "\n")

    arms = section(data, r"fn database_class\(code: ErrorCode, write: bool\) -> ErrorClass \{\s*match code \{(.*?)\n    \}\n\}")
    pattern = re.compile(r"""
        \s*(?P<patterns>ErrorCode::\w+(?:\s*\|\s*ErrorCode::\w+)*)
        \s*(?P<guard>if\s+write)?\s*=>\s*
        (?:\{\s*ErrorClass::(?P<block>\w+)\s*\}\s*,?|ErrorClass::(?P<expr>\w+)\s*,)
        """, re.VERBOSE)
    table = {}
    while arms.strip():
        arm = pattern.match(arms)
        require(arm, f"unsupported database_class match arm: {arms[:100]}")
        result = arm["block"] or arm["expr"]
        require(result in classes, "unknown ErrorClass")
        for code in re.findall(r"ErrorCode::(\w+)", arm['patterns']):
            require(code in codes, "unknown ErrorCode")
            for write in ([True] if arm["guard"] else [True, False]):
                # Rust selects the first matching arm.
                table.setdefault((code, write), result)
        arms = arms[arm.end():]
    require(len(table) == len(codes) * 2, "non-exhaustive database_class")
    rows = ["def databaseClass : DatabaseCode → Bool → ErrorClass"]
    for code in codes:
        read, write = (table[code, w] for w in (False, True))
        if read == write:
            rows.append(f"  | .{code}, _ => .{read}")
        else:
            rows += [f"  | .{code}, false => .{read}", f"  | .{code}, true => .{write}"]
    output.append("\n".join(rows) + "\n")
    return output


def client_tables(cli, data):
    check(function(cli, "selects_profile_administration"), """
        matches!(arguments, [flag, _, operation, ..] if flag == "--profile"
          && operation.to_str().is_some_and(|operation| ADMINISTRATIVE_OPERATIONS.contains(&operation)))
    """)
    check(function(data, "selects_data"), "OPTIONS.iter().any(|option| first == *option)")
    guard = section(cli, r"\blet arguments = std::env::args_os\(\).skip\(1\).collect::<Vec<_>>\(\);\s*if (.*?)\n    let Some\(arguments\)")
    check(guard, """
        !selects_profile_administration(&arguments) &&
        arguments.first().is_some_and(|first| kasumi_server::data_cli::selects_data(first)) {
          let status = kasumi_server::data_cli::run(arguments, &mut std::io::stdout().lock()).await;
          return std::process::ExitCode::from(status);
        }
    """)
    front, remaining = cli.split("async fn run(arguments: &[String]) -> Result<()> {", 1)
    pre, remaining = remaining.split("let [flag, path, operation, rest @ ..] = arguments else", 1)
    # Inspect every outer guard. Inner handler blocks are opaque, and do not
    # determine which spelling enters the handler. Quoted braces are tokens.
    prefix = tokens(pre)
    guards = []
    while prefix:
        require(prefix[0] == "if", "new statement in administrative dispatch prefix")
        start = prefix.index("{")
        depth = 1
        i = start + 1
        while depth:
            depth += (prefix[i] == "{") - (prefix[i] == "}")
            i += 1
        guards.append(" ".join(prefix[1:start]))
        prefix = prefix[i:]
    offline = []
    admin = []
    for guard in guards:
        if match := re.fullmatch(r'matches ! \( arguments \. first \( \) \. map \( String :: as_str \) , Some \( (.*?) \) \)', guard):
            offline.extend(names(match[1], r"\|"))
        elif match := re.fullmatch(r'let \[ operation , path \] = arguments && operation == ("[\w-]+")|arguments == \[ ("[\w-]+") \]', guard):
            offline.append(json.loads(match[1] or match[2]))
        else:
            match = re.fullmatch(r'let \[ flag , path , operation(?: , id)? \] = arguments && matches ! \( flag \. as_str \( \) , "--config" \| "--profile" \) && (?:operation == ("[\w-]+")|matches ! \( operation \. as_str \( \) , (.*?) \))', guard)
            require(match, f"unknown administrative dispatch guard: {guard}")
            admin.extend(names(match[1] or match[2], r"\|"))

    # Consume the full interval between the special-case handlers and the
    # fallback payload match, so a newly inserted command cannot be missed.
    c = Cursor(tokens(remaining))
    c.expect('{ bail!("{USAGE}"); }; ensure!(matches!(flag.as_str(), "--config" | "--profile"),'
             ' "first argument must be --config or --profile"); if operation ==')
    config_only = c.string()
    c.expect('{ensure!(flag == "--config",')
    c.string()
    c.expect(');')
    depth = 1
    while depth:
        depth += (c.items[c.pos] == "{") - (c.items[c.pos] == "}")
        c.pos += 1
    c.expect('let payload = match (operation.as_str(), rest) {')
    payload = section(remaining, r"let payload = match \(operation.as_str\(\), rest\) \{(.*?)\n    \};")
    files, empty = section(payload, r'^\s*\(\s*(.*?)\s*,\s*\[file\],\s*\)\s*=>\s*Some\(read_json\(file\)\?\),\s*\((.*?), \[\]\) => None,\s*_ => bail!\("unsupported administrative command or argument count"\),\s*$')
    admin.extend(names(files, r"\|") + names(empty, r"\|"))

    # The outer match in parse_command uses literal alternatives, terminated by
    # a rejecting wildcard. Skip each handler by balancing its block.
    body = section(data, r"fn parse_command\(arguments: &\[String\], input: &JsonInput\) -> Result<DataCommand> \{(.*?)^\}")
    prefix, arms = body.split("match command.as_str() {", 1)
    check(prefix, 'let Some((command, rest)) = arguments.split_first() else { bail!("missing command\\n{USAGE}"); };')
    arm = tokens(arms)
    data_names = []
    while arm[0] != "other":
        i = arm.index("=>")
        data_names.extend(names(" ".join(arm[:i]), r"\|"))
        arm = arm[i + 1:]
        if arm[0] == "{":
            i = 1
            depth = 1
            while depth:
                depth += (arm[i] == "{") - (arm[i] == "}")
                i += 1
            arm = arm[i:]
        else:
            # Only the two existing delegation calls are supported.
            if arm[0] == "parse_query":
                expr = tokens("parse_query(rest, input),")
            else:
                expr = tokens("parse_write(command, rest, input),")
            require(arm[:len(expr)] == expr, "unsupported data dispatch arm")
            arm = arm[len(expr):]
    check(" ".join(arm), 'other => bail!("unknown data command `{other}`\\n{USAGE}"), }')

    c = Cursor(rust_body(tokens(data), "pub async fn run"))
    c.expect("if let Some(words) = arguments.iter().map(|argument| argument.to_str().map(str::to_owned))"
             ".collect::<Option<Vec<_>>>() && let Ok((options, rest)) = parse_options(&words)"
             " && matches!(rest, [command] if command ==")
    session = c.string()
    c.expect(") { return serve(options, tokio::io::stdin(), out).await; }")
    c.expect("let (document, status) = match invoke(arguments).await { Ok(document) => (document, 0),"
             " Err(failure) => (failure.document(), failure.class.exit_code()), };")
    c.expect('let printed = out.write_all(&document).and_then(|()| out.write_all(b"\\n"))'
             '.and_then(|()| out.flush()); if printed.is_err() {return ErrorClass::Internal.exit_code();} status')
    c.done()
    groups = {
        "profileAdmin": constant(front, "ADMINISTRATIVE_OPERATIONS"),
        "dataOptions": constant(data, "OPTIONS"),
        "offlineNames": sorted(offline),
        "adminNames": sorted(admin),
        "configOnlyNames": [json.loads(config_only)],
        "dataNames": sorted(data_names + [json.loads(session)]),
    }
    return [f"def {name} : List String :=\n  {lean_list(items)}\n" for name, items in groups.items()]


def generated():
    server = "crates/kasumi-server/src/"
    cli = source(server + "bin/kasumictl.rs")
    data = source(server + "data_cli.rs")
    types = source("crates/kasumi-types/src/lib.rs")
    decls = client_tables(cli, data) + error_tables(data, types)
    return ("-- Generated by scripts/client.py from Kasumi Rust sources.\n"
            "namespace Kasumi.Client.Rust\n\n" + "\n".join(decls) +
            "\nend Kasumi.Client.Rust\n")


if __name__ == "__main__":
    write_or_check("ClientExtracted", generated())
