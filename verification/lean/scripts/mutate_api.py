#!/usr/bin/env python3
"""Check native and MCP mutation handoff through the ordinary ordered writer."""
from mutation import exactly
from publication import at, sequence
from rust_source import body, read, reviewed_body, write_or_check

FENCES = {
    ('kasumi-server/src/rpc', 'async fn mutate(', None): "e9cdcecb99beaa7ca17516b68299e8ac2b73db10904a4755e6a8be32c700d63f",
    ('kasumi-server/src/response_owner', 'async fn release(', 'impl PreparedMutationReply'): "448a8a5eccaf601dfec58a5e3b2989678d31320d2af407bea5197b83185a40c4",
    ('kasumi-server/src/mcp', 'async fn execute(', None): "4bb023a3028b2411f1f4fdd9018aa3fca0a4d4ce33aba4140f8502fac4bb805f",
    ('kasumi-server/src/mcp', 'async fn call_tool(', None): "d92e9b640b78fee84d0d0bc800bdd7dcbf4ee596b73dda8fdc125c56012166d8",
    ('kasumi-server/src/mcp', 'async fn authenticate(', None): "c1888602ec426660ac21e18d2ee4ef0dc05cfcf85036387cccf933cc90930b71",
    ('kasumi-server/src/mcp', 'fn release_error(', None): "a5dc28b542693d4ad981f2dac2507a698e24bec7ad9f7968720b0790f62b4076",
    ('kasumi-engine/src/service', 'pub async fn mutate(', None): "b86f5e5383ff1e15dbe9b7e111336197a15b1945ed765894a4069bfc91942144",
    ('kasumi-engine/src/service', 'async fn submit(', None): "4cb028ce82127d695793edaf3d3b1dc06b1bc6ff45809ae70d2412de5419cb08",
    ('kasumi-engine/src/service', 'async fn submit_input(', None): "eb843aa084800c45b63f1984e1b7d458f7f4fc931fb53042852010afdec9e08d",
    ('kasumi-engine/src/service', 'async fn submit_input_observed(', None): "124bb965386e1b59e55596aa2a86d8d8c4ea10322ea7dbf3116cf5bbf787907b",
    ('kasumi-engine/src/service', 'async fn release_submitted_response(', None): "158157655f173eea2989ebb70e35c04fc40b4bc7c3e280b4a1ae631e1685b121",
    ('kasumi-engine/src/service', 'async fn audit_write_result<T>', None): "109b3e1b2a333bdafd531fac06c64cf2051e13e10f6012015d3d6b05b9d1b9f3",
    ('kasumi-engine/src/proposal_jobs', 'pub(super) async fn wait(', None): "3f34a4b8ea26b53d1ba6da66d006edd7429e2de91188879eb177a2027d869230",
    ('kasumi-engine/src/state', 'fn prepare_command_ordered(', None): "ad4b9ae4ec88514cc4cff9df99d108241643db1e9e0ccdaa87beca91d4f8cae2",
}


def generate():
    def checked(path, decl, scope=None):
        src = read("crates/" + path + ".rs")
        if scope:
            src = body(src, scope)
        reviewed_body(src, decl, FENCES[path, decl, scope])
        return body(src, decl)

    native = checked("kasumi-server/src/rpc", "async fn mutate(")
    sequence(native, "verified(&self.auth, &request)", "decode_json(&request.into_inner().batch_json)",
             "routed(&self.registry, &self.auth, &context)", "database.admitted_response_fence(&context)",
             "response_owner::PreparedMutationReply::prepare(fence, &batch)",
             "database.mutate(context.clone(), batch)", "reply.release(result, &self.auth, &context)")
    release = checked("kasumi-server/src/response_owner", "async fn release(", "impl PreparedMutationReply")
    sequence(release, "ErrorCode::UnknownOutcome", "if value.versions.len() > self.quote.entries",
             "if paths > self.quote.path_allocations", "if message.encoded_len() > self.quote.encoded_bytes",
             "auth.audit_result(context, self.fence.check())", "Ok(response)")
    # The public SDK compares its encoded targets to the engine's BTreeMap keys.
    engine_path = body(read("crates/kasumi-engine/src/state.rs"), "fn document_path(")
    sdk_path = body(read("crates/kasumi-client/src/mutation_receipt.rs"), "fn canonical_target_path(")
    if engine_path != sdk_path:
        raise ValueError("engine and SDK escaped target path definitions differ")
    exactly(body(read("crates/kasumi-client/src/lib.rs"), "pub async fn mutate("), """
        let response = self.inner.mutate(self.authorized(bearer, proto::MutateRequest {
            batch_json: encode(batch)?, }, )?).await?.into_inner();
        mutation_receipt::verify_committed_write_receipt(batch, response)
    """)
    sequence(release, "for (target_path, revision) in value.versions",
             "versions.push(crate::rpc::proto::VersionEntry { target_path, revision, })",
             "let message = crate::rpc::proto::WriteReceipt { revision: value.revision, contract: kasumi_client::NATIVE_WRITE_RECEIPT_CONTRACT.into(), versions, }",
             "let mut response = tonic::Response::new(message)")
    mcp = checked("kasumi-server/src/mcp", "async fn execute(")
    sequence(mcp, '"kasumi_mutate" =>', "let args: MutationBatch = arguments(args)?",
             ".mutation_dispatched.store(true, Ordering::Release)", "db.mutate(context, args).await?",
             ".map_err(|error| invocation.release_error(error))")
    sequence(checked("kasumi-server/src/mcp", "async fn call_tool("), "verified(&context)?",
             "self.registry.database(&identity)", "db.owned_response_fence(&identity)",
             "self.execute(&db, &request.name", "bounded_tool_result(value, false", "self.auth.audit_result(&identity, result)")
    sequence(checked("kasumi-server/src/mcp", "async fn authenticate("), "next.run(request).await",
             "owned.materialize().await", "Some(fence) => fence.check()", "if let Err(error) = release",
             "match owned.into_response()")
    at(checked("kasumi-server/src/mcp", "fn release_error("),
       "if self.mutation_dispatched.load(Ordering::Acquire) { Error::new(ErrorCode::UnknownOutcome,")
    service = "kasumi-engine/src/service"
    exactly(checked(service, "pub async fn mutate("), """
        let result = self.submit(context.clone(), Operation::Mutate(batch)).await;
        self.audit_write_result(&context, result).await
    """)
    at(checked(service, "async fn submit("), "self.submit_input(context, proposal_input::OperationInput::ordinary(operation))")
    at(checked(service, "async fn submit_input("), "self.submit_input_observed(context, input, |_| {})")
    submit = checked(service, "async fn submit_input_observed(")
    sequence(submit, "input.check_admission(self.admission())?", "let proposal = self.proposals.start(",
             "admitted(proposal.admitted())", "let response = proposal.wait(", "self.release_submitted_response(")
    release = checked(service, "async fn release_submitted_response(")
    sequence(release, "serde_json::from_slice::<Result<WriteReceipt>>(response)", "if result.is_ok()",
             "self.access().map_err", "self.audit_write_result(context, result)")
    sequence(checked(service, "async fn audit_write_result<T>"), "let committed = result.is_ok()",
             "self.audit_result(context, result)", "result.map_err(credential_acknowledgement)")
    wait = checked("kasumi-engine/src/proposal_jobs", "pub(super) async fn wait(")
    at(wait, "tokio::time::timeout(timeout,")
    if wait.count("UnknownOutcome") != 3:
        raise ValueError("proposal deadline/worker-loss classification changed")
    ordered = checked("kasumi-engine/src/state", "fn prepare_command_ordered(")
    sequence(ordered, "if revision <= previous.state.revision", "if previous.state.retired",
             "if let Operation::Mutate(batch) = &command.operation",
             "return self.prepare_mutation_ordered(apply, command, batch, applied, scope)")
    return '''-- Generated by scripts/mutate_api.py from both adapters' mutation response paths.
namespace Kasumi.MutateApi

inductive Adapter where | native | mcp deriving DecidableEq, Repr

/-- Individual guards run in Rust and are abstracted here by their result.
    The initial MCP adapter guards include parsing before mutation_dispatched.
    The native reply quote is required before the database call. -/
structure Entry where
  authenticated : Bool
  parsed : Bool
  routed : Bool
  fence : Bool
  nativeQuote : Bool
  servicePreflight : Bool

inductive Delivery (Receipt : Type) where
  | receipt (value : Receipt)
  | rejection
  | unknown
  | unconfirmed

namespace Source
def entersDatabase (a : Adapter) (e : Entry) : Bool :=
  e.authenticated && e.parsed && e.routed && e.fence && (a == .mcp || e.nativeQuote)

/-- This projection classifies the mutation reply independently of whether
    the ordered candidate contains document changes. A failed MCP final
    release can withhold a definite database rejection after dispatch. -/
def release (a : Adapter) (value : Option Receipt) (observed : Bool)
    (effectRelease adapterRelease : Bool) : Delivery Receipt :=
  if !observed then .unknown
  else match value with
    | some r => if effectRelease && adapterRelease then .receipt r else .unknown
    | none => if a == .mcp && !adapterRelease then .unknown else .rejection

end Source
end Kasumi.MutateApi
'''


if __name__ == "__main__":
    write_or_check("MutateApiSource", generate())
