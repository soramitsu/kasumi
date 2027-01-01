"""Check the reviewed kasumictl↔HTTP control flow and extract routes/decisions.

Source stamps bind the hand-translated control-flow projections to complete
Rust function bodies, including the I/O calls represented by uninterpreted
inputs in Lean. A stamp change requires reviewing the corresponding projection.
"""
import hashlib
import json

from rust_source import Cursor, body, read, tokens, write_or_check

SERVER = 'crates/kasumi-server/src/'
FILES = {
    'cli': SERVER + 'bin/kasumictl.rs', 'runtime': SERVER + 'runtime.rs',
    'obs': SERVER + 'observability.rs', 'admin': SERVER + 'administration.rs',
    'api': SERVER + 'api.rs', 'process': SERVER + 'process_runtime.rs',
    'profile': 'crates/kasumi-client/src/profile.rs', 'readiness': SERVER + 'readiness.rs',
    'disk': 'crates/kasumi-kv/src/disk_maintenance.rs',
}

# File, optional enclosing implementation, and exact function name.
REVIEWED = {
    'cli//main': '9f94f8ace01c2b0646c55baf61d72a7c0858ddbf850b6f412e7d2f47d91fb00b',
    'cli//async_main': '25ec60a090caba59e2afef8143f6f3d03dd47f09c70d9ae4c482ff103b000610',
    'cli//admin_client': '1e5f621ce6838b682a3b217757e11aaa9fabbdf0e5f806b99762e2b6d08b3250',
    'cli//run': '2729c5bc952ad3743aaba6c1c1ab23bc125736d5dc7fb63f34436a1ed762f3d8',
    'process//block_on': '5102c854391f4f139a7b5b07a1d0a31357c69f57e7218de9a2efd3bc17f57c3f',
    'profile/impl ClientProfile/administrative_member': '9c8d8fc60c0dab7dd437cf8440d24f76127c18b3b87add36c90aa9c7c05843a3',
    'runtime/impl AdminClientConfig/from_profile': 'a73957aee9f4a1bbdb81f23cb072567d9eee86240aa4d09f4cf9e72a823c4709',
    'runtime/impl AdminClientConfig/load': '97e900667be79a6c3fa27d9eb9fecd2253e80004a4e2fee43d251138d698cd09',
    'runtime/impl AdminClientConfig/validate': '3074a224d90777b6d702951c005efdfa22a9b4662d1d12d843b52f1c7fb1b24f',
    'runtime/impl AdminClientConfig/protected_http': '084b85f8c722fff20945701c49ed78aec0d6d81479be840d64c78bde145dc96a',
    'runtime//origin': '195e73109718a5f2efb29bf5163eb7251c87ee031451bbb618ec9b8b73530ce3',
    'obs/impl Service/observe': '0c9744d2827f749b51a49cd79590990c800c91791a835f65ce2f409797ea3208',
    'obs/impl Service/request_compaction': '00478b789b8b1dd4148f2c1e21e23f281716a870ecc9cbd4b76b82f98e3027f3',
    'obs/impl Service/authorized': 'a0bc43dea7668638ff0fd994c44b7ab2cd26be0999dde2e6b2af80aa5c2f0439',
    'obs/impl Service/response': '18d1bd71daef4b88f47ef8f5fb473674b8c5fb6d5d919a6bf63c6529b9eb36c5',
    'obs//compaction': '00046ec54c8f3890a6d5624db106b93f55347b6b2d62de4ac04b79bfc21e5c82',
    'obs/impl Failure/response': '358d611c242cf8b96bc60b9f48f496186f329cb586a5462feab9b0f26ac2b352',
    'obs/impl Failure/status': '3a88fcf2a3b9b72d6fcde8ecf1033d8014c845d7bebce1875ec5f8afc3b60bcf',
    'obs/impl Reason/as_str': '7acb68f26d5774092f71eeade7b1416c05ad31b0626dd0ac5f9a4ae1d8dbeb1b',
    'obs//persistent_ready': 'f14de07ff2f3389934f60990a986f02479bbd34374e284094437532200e741cf',
    'readiness/impl Status/ready': 'bffa0189cc6c6d41e48b9613135a87c44af427f72ff6ce2c60148f8b1bbd665a',
    'api//release_response': '3b3296c5241b2cc0dc5fb185d4748e0e383e3a5824ec2e9e3672ed6c06a305f0',
    'admin//request_storage_compaction': '478b3128538e584a272327564a802cf5d7f7b4ada25987b019d8c4435050d26d',
    'disk//request_compaction': 'a687f368377fc5c79c6108a48d491d2287707f9fffd890c8d81a94e790079670',
}


def fragments():
    return {name: read(path) for name, path in FILES.items()}


def at(items, syntax):
    needle = tokens(syntax)
    indexes = [i for i, t in enumerate(items)
               if t == needle[0] and items[i:i + len(needle)] == needle]
    if len(indexes) != 1:
        raise ValueError(f"expected one {syntax}")
    c = Cursor(items)
    c.pos = indexes[0] + len(needle)
    return c


def reviewed(files):
    for key, digest in REVIEWED.items():
        file, scope, name = key.split('/')
        src = body(files[file], scope) if scope else files[file]
        fragment = body(src, 'fn ' + name)
        actual = hashlib.sha256(json.dumps(fragment, separators=(',', ':')).encode()).hexdigest()
        if actual != digest:
            raise ValueError(f"review Kasumi.Observation against changed production function {key}")


def generate():
    src = fragments()
    reviewed(src)
    obs = src['obs']
    admin = body(src['runtime'], 'impl AdminClientConfig')
    cli = body(src['cli'], 'async fn run')
    c = at(cli, 'let (status, body) = admin_client(flag, path)?.request_compaction().await?;')
    c.expect('println!("{body}"); ensure!(status ==')
    ok = int(c.items[c.pos])
    c = at(cli, 'let (status, body) = admin_client(flag,path)?.observe(&format!("/{operation}")).await?;')
    c.expect('print!("{body}"); ensure!(status ==')
    if int(c.items[c.pos]) != ok:
        raise ValueError("compact and observations have different success statuses")
    observe = Cursor(body(admin, 'pub async fn observe'))
    observe.expect('ensure!(matches!(route,')
    get_paths = [observe.string()]
    while observe.take('|'):
        get_paths.append(observe.string())
    observe.expect('),')
    observe.string()
    observe.expect('); self.protected_http(reqwest::Method::GET,route).await')
    observe.done()
    compact = Cursor(body(admin, 'pub async fn request_compaction'))
    compact.expect('self.protected_http(reqwest::Method::POST,')
    compact_path = compact.string()
    compact.expect(').await')
    compact.done()
    services = Cursor(body(obs, 'pub(crate) fn router'))
    services.expect('Router::new()')
    mapping = []
    while services.take('.route('):
        path = services.string()
        services.expect(',')
        method = services.word()
        services.expect('(')
        handler = services.word()
        services.expect('))')
        if handler in {'health','ready','metrics'}:
            h = Cursor(body(obs, 'async fn '+handler))
            h.expect('service.response(request, Endpoint::')
            action = h.word().lower()
            h.expect(').await')
            h.done()
        elif handler == 'compaction':
            action = 'compact'
        elif handler == 'recovery_status':
            continue
        else:
            raise ValueError(f"review separate handler {handler}")
        mapping.append((path,method,action))
    services.expect('.with_state(Service{auth,management,telemetry,})')
    services.done()
    client = body(admin, 'async fn protected_http')
    # Observation.request models one direct request to the selected origin.
    at(client, '.https_only(true).no_proxy().redirect(reqwest::redirect::Policy::none())')
    c = at(client, 'const LIMIT:usize=1<<')
    bits = int(c.items[c.pos])
    c = at(obs, 'const MAX_RESPONSE_BYTES:usize=1<<')
    server_bits = int(c.items[c.pos])
    output = ['-- Generated by scripts/observation.py.', 'import Kasumi.ObservationTypes',
              '', 'namespace Kasumi.Observation', '', f'def limit : Nat := 2^{bits}',
              f'def serverLimit : Nat := 2^{server_bits}', f'def successStatus := {ok}', '',
              'def clientRoute : Command → Method × String']
    output += [f'  | .{json.loads(p)[1:]} => (.get, {p})' for p in get_paths]
    output += [f'  | .compact => (.post, {compact_path})', '',
               'def handler : Method → String → Option Command']
    output += [f'  | .{m}, {p} => some .{h}' for p,m,h in mapping]
    output += ['  | _, _ => none', '', 'end Kasumi.Observation', '']
    return '\n'.join(output)


if __name__ == '__main__':
    write_or_check('ObservationExtracted', generate())
