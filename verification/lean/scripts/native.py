"""Translate protobuf unary signatures, concrete Rust trait impls, and router registrations."""
import re

from rust_source import ROOT, Cursor, body, read, tokens, write_or_check


FILES = {
    "Data": "rpc", "Admin": "rpc", "Authority": "rpc_authority",
    "LifecycleControl": "rpc_lifecycle", "RecoveryControl": "rpc_recovery",
    "TargetRecovery": "rpc_target",
}
SERVER = "crates/kasumi-server/src/"


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def position(items, phrase):
    needle = tokens(phrase)
    hits = [i for i, token in enumerate(items)
            if token == needle[0] and items[i:i + len(needle)] == needle]
    require(len(hits) == 1, f"expected one {phrase}, got {len(hits)}")
    return hits[0]


def through(c, pattern):
    """Read only the immutable setup statements preceding a route registration."""
    start = c.pos
    c.pos += position(c.items[start:], pattern)
    return c.items[start:c.pos]


def proto_signatures():
    proto = read("crates/kasumi-client/proto/kasumi.proto")
    position(proto, "package kasumi.v1;")
    services = [proto[i + 1] for i, token in enumerate(proto) if token == "service"]
    require(set(services) == {"Kasumi" + s for s in FILES}, "review protobuf service registrations")
    result = []
    for name in services:
        c = Cursor(body(proto, f"service {name}"))
        while c.take("rpc"):
            method = c.word()
            c.expect("(")
            request = c.word()
            c.expect(") returns (")
            response = c.word()
            c.expect(");")
            result.append((name[6:], snake(method), request, response))
        c.done()
    return result


def handlers():
    result = []
    for name, filename in FILES.items():
        src = read(SERVER + filename + ".rs")
        service = f"Kasumi{name}"
        module = snake(service) + "_server"
        impl = body(src, f"impl {module}::{service} for Native{name}")
        c = Cursor(impl)
        while c.take("async fn"):
            method = c.word()
            c.expect("(&self,")
            c.word()
            c.expect(": Request<")
            c.take("kasumi_client::proto::")
            request = c.word()
            c.expect(">")
            c.take(",")
            c.expect(") -> Result<Response<")
            c.take("kasumi_client::proto::")
            response = c.word()
            c.expect(">, Status> {")
            depth = 1
            while depth:
                depth += (impl[c.pos] == "{") - (impl[c.pos] == "}")
                c.pos += 1
            result.append((name, method, request, response))
        c.done()
        # Each mounted Native adapter must wrap the generated server of the same name.
        constructor = Cursor(body(body(src, "impl Native" + name), "fn service"))
        if name == "Data":
            constructor.expect("response_owner::AdmittedService::new(")
        constructor.expect(f"{module}::{service}Server::new(self).max_decoding_message_size(")
        size = through(constructor, ").max_encoding_message_size(")
        constructor.expect(").max_encoding_message_size(")
        size += constructor.items[constructor.pos:]
        require(all(token in {"MAX_REQUEST_BYTES", "MAX_RESPONSE_BYTES", "<", "+", "(", ")", ","}
                    or token.isdigit() for token in size), f"unrecognized service constructor {name}")
    return result


def registrations():
    runtime = read(SERVER + "runtime.rs")
    c = Cursor(runtime)
    through(c, "let native = tonic::service::Routes::new")
    c.expect("let native = tonic::service::Routes::new(native_data_service(registry.clone(), auth.clone()),)"
             ".into_axum_router().layer(request_admission.clone());")
    rpc = read(SERVER + "rpc.rs")
    adapter = Cursor(body(rpc, "fn native_data_service"))
    adapter.expect("NativeData::new(registry, auth).service()")
    adapter.done()
    wrapper = read(SERVER + "response_owner.rs")
    position(wrapper, "tonic::server::NamedService for AdmittedService<S> { const NAME: &'static str = S::NAME; }")
    # The named data/admin router variables pass through setup code before their
    # binding. Disallow aliases, reassignment, or extra registrations there.
    setup = through(c, "let mut admin = tonic::service::Routes::new")
    require("native" not in setup and "add_service" not in setup, "review native router setup")
    position(setup, "let mut native_admin = NativeAdmin::new")
    c.expect("let mut admin = tonic::service::Routes::new(native_admin.service());")
    routes = [("Data", "data", "true"), ("Admin", "admin", "true")]
    c.expect("if let Some(signer) = lifecycle_signer {")
    c.expect('let control = runtime.control.as_ref().context("lifecycle signer requires a hosted Control group")?.database.clone();')
    c.expect("let mut lifecycle_rpc = crate::rpc::")
    lifecycle = c.word().removeprefix("Native")
    c.expect("::new(control.clone(), signer.clone(), auth.clone())?;")
    c.expect("if config.hosted_control()?.lifecycle.as_ref().is_some_and(|lifecycle| lifecycle.recovery.is_some()) {")
    c.expect("let coordinator = crate::recovery_runtime::ControlRecoveryCoordinator::new(&config, control.clone(), signer.clone(), runtime.authority_trusts.clone())?;")
    c.expect("let writer_network:Arc<dyn kasumi_engine::TargetWriterNetwork>=coordinator.clone();")
    c.expect("control.install_target_writer_network(Arc::downgrade(&writer_network))?;")
    c.expect("lifecycle_rpc = lifecycle_rpc.with_writer_callbacks(coordinator.clone());")
    c.expect("admin = admin.add_service(crate::rpc::")
    recovery = c.word().removeprefix("Native")
    c.expect("::new(coordinator,auth.clone()).service()); }")
    c.expect("admin = admin.add_service(lifecycle_rpc.service()); }")
    c.expect("if let Some(target)=&runtime.target_recovery { admin=admin.add_service(crate::rpc::")
    target = c.word().removeprefix("Native")
    c.expect("::new(target.clone(), auth.clone()).service()); }")
    routes += [(lifecycle, "admin", "p.lifecycleSigner"),
               (recovery, "admin", "p.lifecycleSigner && p.recovery"),
               (target, "admin", "p.target")]
    c.expect("let admin = admin.into_axum_router().layer(request_admission).merge(crate::observability::router(auth.clone(), administration, runtime.telemetry.clone()));")
    # Observability is plain HTTP; the claim here concerns tonic registrations.
    setup = through(c, "runtime.data_listeners = vec![")
    require("add_service" not in setup, "unexpected extra service registrations")
    require(setup.count("native") == setup.count("admin") == 1, "review intervening router setup")
    position(setup, "config.native.clone()")
    position(setup, "config.admin.clone()")
    c.expect("runtime.data_listeners = vec![BoundListener { listener: mcp_socket, tls: mcp_tls, router: mcp, },"
             "BoundListener { listener: native_socket, tls: native_tls, router: native, },"
             "BoundListener { listener: admin_socket, tls: admin_tls, router: admin, }, ];")
    for name in ["native", "admin"]:
        position(runtime, f"let {name}_socket = TcpListener::bind(config.{name}.listen).await?;")

    authority = read(SERVER + "authority_runtime.rs")
    c = Cursor(authority)
    through(c, "let router = tonic::service::Routes::new(")
    c.expect("let router = tonic::service::Routes::new(")
    authority_adapter = c.word().removeprefix("Native")
    c.expect("::new(self.authority.clone(), self.auth.clone()).with_signer_verifier(self.signer_verifier.clone())"
             ".with_operational_signer_file(self.config.operational_signer_file.clone()).service(),)"
             ".into_axum_router().layer(axum::middleware::from_fn_with_state("
             "crate::request_admission::RequestAdmission::native(self.admission.clone(), self.auth.clone(),),"
             "crate::request_admission::admit,));")
    c.expect('tasks.spawn_listener(tls::serve_tls(self.native.take().expect("native listener starts once"),'
             'self.native_tls.clone(), router, tls::ListenerLimits::default(), self.audit.clone(), stopped,));')
    position(authority, "let native = TcpListener::bind(config.native.listen).await?;")
    position(authority, "native: Some(native),")
    routes.append((authority_adapter, "authority", "true"))
    require(sorted(s for s, _, _ in routes) == sorted(FILES), "unknown or multiply registered service")
    return routes


def generate():
    proto = proto_signatures()
    rust = handlers()
    routes = registrations()
    lines = ["-- Generated by scripts/native.py.", "import Kasumi.NativeTypes", "", "namespace Kasumi.Native", ""]
    for label, records in [("protocol", proto), ("implementation", rust)]:
        lines.append(f"def {label} : List Signature := [")
        rows = [f'  ⟨.{s}, "{m}", "{q}", "{r}"⟩' for s, m, q, r in sorted(records)]
        lines += [",\n".join(rows) + "]", ""]
    lines += ["def registered (p : Placement) : Service → Option Endpoint"]
    for service, endpoint, cond in routes:
        ret = "some ." + endpoint
        if cond != "true":
            ret = f"if {cond} then {ret} else none"
        lines.append(f"  | .{service} => {ret}")
    lines.extend(["", "end Kasumi.Native", ""])
    return "\n".join(lines)


if __name__ == '__main__':
    write_or_check("NativeExtracted", generate())
