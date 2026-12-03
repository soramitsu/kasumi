"""Extract the MCP tool registration list, discovery filter and database calls."""

from rust_source import Cursor, body, read, reviewed_body, write_or_check

# Each template consumes a complete handler, including the error path. A changed
# database method is extracted separately from its MCP registration name.
HANDLERS = {
    "EmptyArguments": (
        'let _: EmptyArguments = arguments(args)?; output(invocation, &db.',
        '(&context).await?)',
    ),
    "GetArguments": (
        'let args: GetArguments = arguments(args)?; validate_name(&args.collection)?; '
        'validate_name(&args.id)?; match db.',
        '(&context, &args.collection, &args.id).await? { Some(document) => { '
        'let result = invocation.retain_output(document)?; output(invocation, result.as_ref()) } '
        'None => output(invocation, &Value::Null), }',
    ),
    "QueryRequest": (
        'let args: QueryRequest = arguments(args)?; let result = invocation.retain_output(db.',
        '(&context, args).await?)?; output(invocation, result.as_ref())',
    ),
    "MutationBatch": (
        'let args: MutationBatch = arguments(args)?; invocation.mutation_dispatched.store(true, Ordering::Release); '
        'output(invocation, &db.',
        '(context, args).await?).map_err(|error| invocation.release_error(error))',
    ),
    "ReceiptArguments": (
        'let args: ReceiptArguments = arguments(args)?; validate_name(&args.idempotency_key)?; output(invocation, &db.',
        '(&context, &args.idempotency_key).await?,)',
    ),
}


def routes(rust):
    c = Cursor(body(rust, 'fn execute'))
    c.expect('let context = invocation.context.clone(); match name {')
    arms = []
    while not c.take('_'):
        name = c.string()
        c.expect('=> {')
        for arg, (prefix, suffix) in HANDLERS.items():
            if c.take(prefix):
                method = c.word()
                c.expect(suffix)
                c.expect('}')
                arms.append(f'  | {name} => some (.{arg}, .{method})')
                break
        else:
            raise ValueError(f"unsupported MCP handler for {name}")
    c.expect('=> Err(Error::new(ErrorCode::InvalidArgument, "unknown tool")), }')
    c.done()
    return arms


def catalog(rust):
    # The schema-building expressions precede the final tool vector. Only this
    # returned vector determines the registered names and read-only hints.
    v = body(rust, 'fn tools')
    indexes = [i for i in range(len(v)) if v[i:i + 4] == ['vec', '!', '[', 'make_tool']]
    if len(indexes) != 1:
        raise ValueError('expected exactly one MCP registration vector')
    if any(t in ('return', 'make_tool') for t in v[:indexes[0]]):
        raise ValueError('unexpected early return or registration')
    c = Cursor(v[indexes[0]:])
    c.expect('vec![')
    entries = []
    while c.take('make_tool('):
        name = c.string()
        c.expect(',')
        c.string()  # Description
        c.expect(',')
        if c.take('object(json!('):
            # Inline schemas contain JSON macros. Skip exactly one balanced
            # argument; the following literal Bool is the annotation.
            depth = 2
            while depth:
                item = c.items[c.pos]
                c.pos += 1
                depth += (item == '(') - (item == ')')
        else:
            c.word()
        c.expect(',')
        flag = c.word()
        if flag not in ('true', 'false'):
            raise ValueError('unknown read-only annotation')
        c.expect('),')
        entries.append(f'({name}, {flag})')
    c.expect('] })')
    c.done()
    builder = Cursor(body(rust, 'fn make_tool'))
    builder.expect('let mut tool = Tool::new(name, description, schema.as_object().expect(')
    builder.string()
    builder.expect(').clone(),); let mut annotations = ToolAnnotations::default();')
    builder.expect('annotations.read_only_hint = Some(read_only); annotations.destructive_hint = Some(!read_only);')
    builder.expect('annotations.idempotent_hint = Some(true); annotations.open_world_hint = Some(false);')
    builder.expect('tool.annotations = Some(annotations); tool')
    builder.done()
    return entries


def scopes(rust):
    c = Cursor(body(rust, 'fn list_tools'))
    c.expect('let context = verified(&context)?.context; if request.is_some_and(|request| request.cursor.is_some()) {')
    c.expect('return Err(ErrorData::invalid_params("tool catalog has no pagination cursor", None,)); }')
    c.expect('let result = ListToolsResult { tools: tools().iter().filter(|tool| { context.scopes.contains(&if matches!(tool.name.as_ref(),')
    names = [c.string()]
    while c.take('|'):
        names.append(c.string())
    c.expect(') { Action::Write } else { Action::Read }) }).cloned().collect(), ..Default::default() }; Ok(result)')
    c.done()
    return names


def generate():
    rust = read('crates/kasumi-server/src/mcp.rs')
    # call_tool checks catalog membership and passes the received name and
    # authenticated invocation to execute after obtaining the response fence.
    reviewed_body(rust, 'fn call_tool', 'd92e9b640b78fee84d0d0bc800bdd7dcbf4ee596b73dda8fdc125c56012166d8')
    c = Cursor(body(rust, 'fn get_tool'))
    c.expect('tools().iter().find(|tool| tool.name == name).cloned()')
    c.done()
    return '\n'.join([
        '-- Generated by scripts/mcp.py from the MCP server.',
        'namespace Kasumi.Mcp', '',
        'inductive Args where', '  | ' + ' | '.join(HANDLERS), '  deriving DecidableEq, Repr', '',
        'inductive Method where', '  | get | query | collections | mutate | operation_receipt',
        '  deriving DecidableEq, Repr', '',
        'def dispatch : String → Option (Args × Method)', *routes(rust), '  | _ => none', '',
        'def registered : List (String × Bool) :=', '  [' + ',\n   '.join(catalog(rust)) + ']', '',
        'def discover (read write : Bool) : List String :=',
        '  (registered.filter (fun (name, _) => if name ∈ [' + ', '.join(scopes(rust)) +
        '] then write else read)).map Prod.fst', '', 'end Kasumi.Mcp', '',
    ])


if __name__ == '__main__':
    write_or_check('McpExtracted', generate())
