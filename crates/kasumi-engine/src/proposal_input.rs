//! One private owner for newly constructed topology JSON and its exact grant.
//! Generic command input and encoded Raft bytes keep their existing accounting;
//! this module neither adopts a caller DTO nor claims to close those corridors.
use crate::admission::{NodeAdmission, Reservation};
use kasumi_query::QueryCancellation;
use kasumi_types::{control_topology::ControlTopology, *};
use serde_json::Value;
use std::{mem::size_of, sync::Arc};

struct TopologyCredit {
    node: Arc<NodeAdmission>,
    _reservation: Reservation,
}
// Field order is part of the custody contract, including an unpolled future.
// Neither owner exposes owned payload/grant extraction or a public adopter.
pub(crate) struct OperationInput {
    pub(super) operation: Operation,
    topology: Option<TopologyCredit>,
    waiting: Option<Reservation>,
}
pub(super) struct ProposalCommand {
    pub(super) command: Command,
    _topology: Option<TopologyCredit>,
    _waiting: Option<Reservation>,
}

impl OperationInput {
    pub(super) fn ordinary(operation: Operation) -> Self {
        Self {
            operation,
            topology: None,
            waiting: None,
        }
    }
    pub(super) fn check_admission(&self, destination: &NodeAdmission) -> Result<()> {
        if self
            .topology
            .as_ref()
            .is_some_and(|credit| !credit.node.shares_memory(destination))
        {
            return Err(Error::new(
                ErrorCode::InvalidArgument,
                "topology input belongs to another node",
            ));
        }
        Ok(())
    }
    pub(super) fn into_command(self, context: RequestContext) -> ProposalCommand {
        let Self {
            operation,
            topology,
            waiting,
        } = self;
        ProposalCommand {
            command: Command {
                context,
                // Longest stamp for preflight; trusted ordered admission later
                // replaces it without expanding the accepted wire size.
                timestamp_ms: u64::MAX,
                operation,
            },
            _topology: topology,
            _waiting: waiting,
        }
    }

    /// Hold an undispatched mutation's actual input capacities while waiting
    /// for an existing proposal slot. It consumes bytes/ledger space, never an
    /// active execution slot. The input always retires before this grant.
    pub(super) fn admit_waiting_mutation(
        &mut self,
        node: &Arc<NodeAdmission>,
        context: &RequestContext,
    ) -> Result<bool> {
        let Operation::Mutate(batch) = &self.operation else {
            return Ok(false);
        };
        let bytes = waiting_mutation_bytes(context, batch)?;
        self.waiting = Some(node.reserve_waiting(bytes, None)?);
        Ok(true)
    }
    /// Synchronous concrete producer. The caller's source DTO dies before this
    /// returns. Its new JSON/key/batch backing is preclaimed and never separated
    /// from the returned owner, including submission denial and cancellation.
    pub(crate) fn topology(
        node: &Arc<NodeAdmission>,
        topology: ControlTopology,
        expected: Precondition,
        key: &str,
    ) -> Result<Self> {
        let quote = quote(&topology, key.len())?;
        let mut reservation = node.reserve(quote.peak, None)?;
        let cancellation = QueryCancellation::default();
        node.check_release(&cancellation)?;
        topology.validate()?;
        if matches!(expected, Precondition::Any) {
            return Err(Error::new(
                ErrorCode::InvalidArgument,
                "control updates require an explicit CAS precondition",
            ));
        }
        node.check_release(&cancellation)?;
        // to_value borrows the consumed argument internally and destroys it
        // before returning. It does not transfer source Strings into the Value.
        let body = serde_json::to_value(topology).map_err(|_| {
            Error::new(
                ErrorCode::InvalidArgument,
                "control topology encoding failed",
            )
        })?;
        let operation = Operation::Mutate(MutationBatch {
            read_set: Vec::new(),
            idempotency_key: key.to_owned(),
            operations: vec![Mutation::Put {
                collection: "topology".into(),
                id: "current".into(),
                body,
                expected,
            }],
        });
        // operation was constructed after reservation: on a failed final check
        // it is destroyed before that grant, just as in the returned owner.
        node.check_release(&cancellation)?;
        drop(cancellation);
        reservation.retain(quote.retained);
        Ok(Self {
            operation,
            topology: Some(TopologyCredit {
                node: node.clone(),
                _reservation: reservation,
            }),
            waiting: None,
        })
    }
}

pub(super) fn retained_string_bytes(value: &String) -> Result<u64> {
    kasumi_query::vec_bytes::<u8>(value.capacity())
}
pub(super) fn retained_json_bytes(body: &Value, depth: usize) -> Result<u64> {
    if depth > 128 {
        return Err(overflow());
    }
    match body {
        Value::String(text) => retained_string_bytes(text),
        Value::Array(values) => values.iter().try_fold(
            kasumi_query::vec_bytes::<Value>(values.capacity())?,
            |total, item| add(total, retained_json_bytes(item, depth + 1)?),
        ),
        Value::Object(values) => values.iter().try_fold(
            // Removing the last entry may retain an empty BTree root.
            tree::<String, Value>(values.len().max(1))?,
            |total, (key, item)| {
                add(
                    add(total, retained_string_bytes(key)?)?,
                    retained_json_bytes(item, depth + 1)?,
                )
            },
        ),
        Value::Number(number) => {
            let length = crate::accounting::encoded_len(number).map_err(|_| overflow())?;
            add(mul(count(length)?, 2)?, 64)
        }
        _ => Ok(0),
    }
}

fn waiting_mutation_bytes(context: &RequestContext, batch: &MutationBatch) -> Result<u64> {
    // Fixed request/future/cancellation backing and the four-action scope tree.
    let mut bytes = 16 << 10;
    for text in [
        &context.principal,
        &context.tenant,
        &context.request_id,
        &batch.idempotency_key,
    ] {
        bytes = add(bytes, retained_string_bytes(text)?)?;
    }
    bytes = add(
        bytes,
        kasumi_query::vec_bytes::<ReadAssertion>(batch.read_set.capacity())?,
    )?;
    bytes = add(
        bytes,
        kasumi_query::vec_bytes::<Mutation>(batch.operations.capacity())?,
    )?;
    for assertion in &batch.read_set {
        match assertion {
            ReadAssertion::Snapshot { incarnation, .. } => {
                bytes = add(bytes, retained_string_bytes(incarnation)?)?
            }
            ReadAssertion::Document { collection, id, .. } => {
                bytes = add(
                    add(bytes, retained_string_bytes(collection)?)?,
                    retained_string_bytes(id)?,
                )?;
            }
            ReadAssertion::Collection { collection, .. } => {
                bytes = add(bytes, retained_string_bytes(collection)?)?
            }
            ReadAssertion::Before { .. } | ReadAssertion::NotBefore { .. } => {}
        }
    }
    for mutation in &batch.operations {
        let (collection, id, body) = match mutation {
            Mutation::Put {
                collection,
                id,
                body,
                ..
            } => (collection, id, Some(body)),
            Mutation::Patch {
                collection,
                id,
                patch,
                ..
            } => (collection, id, Some(patch)),
            Mutation::Delete { collection, id, .. } => (collection, id, None),
        };
        bytes = add(
            add(bytes, retained_string_bytes(collection)?)?,
            retained_string_bytes(id)?,
        )?;
        if let Some(body) = body {
            bytes = add(bytes, retained_json_bytes(body, 0)?)?;
        }
    }
    Ok(bytes)
}

/// Replicas decode every committed command with serde_json's default
/// recursion limit, which refuses a 128th nested container.
pub(super) const MAX_COMMAND_NESTING: usize = 127;

/// Refuse an encoded command that replicas could not decode. Admission bounds
/// are looser than that limit, and an undecodable entry would commit and then
/// stop apply, and so the tenant, on every replica.
pub(super) fn check_command_nesting(mut bytes: &[u8]) -> Result<()> {
    let mut depth = 0usize;
    while let Some((&byte, rest)) = bytes.split_first() {
        bytes = rest;
        match byte {
<<<<<<< HEAD
            b'"' => bytes = after_string(bytes),
=======
            b'"' => {
                // This is already serialized JSON. Handle escapes and short
                // strings directly, switching to a bulk search after a run
                // of ordinary bytes. Only quotes and backslashes matter.
                let mut run = 0;
                while let Some((&byte, rest)) = bytes.split_first() {
                    bytes = rest;
                    match byte {
                        b'"' => break,
                        b'\\' => {
                            bytes = bytes.get(1..).unwrap_or_default();
                            run = 0;
                        }
                        _ => {
                            run += 1;
                            if run == 16 {
                                let skip =
                                    memchr::memchr2(b'"', b'\\', bytes).unwrap_or(bytes.len());
                                bytes = &bytes[skip..];
                            }
                        }
                    }
                }
            }
>>>>>>> origin/master
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_COMMAND_NESTING {
                    return Err(Error::new(
                        ErrorCode::InvalidArgument,
                        "JSON exceeds the depth or node-count limit",
                    ));
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

// The opening quote was consumed. This is only a depth check: a truncated
// string or escape still hides the rest of the input, leaving syntax to serde.
fn after_string(mut bytes: &[u8]) -> &[u8] {
    let mut plain = 0;
    while let Some((&byte, rest)) = bytes.split_first() {
        bytes = rest;
        match byte {
            b'"' => break,
            b'\\' => {
                bytes = bytes.get(1..).unwrap_or_default();
                plain = 0;
            }
            _ => {
                // Avoid a search per short key or escape. After a plain run,
                // skip directly to the next byte that can change string state.
                plain += 1;
                if plain == 16 {
                    let skip = memchr::memchr2(b'"', b'\\', bytes).unwrap_or(bytes.len());
                    bytes = &bytes[skip..];
                }
            }
        }
    }
    bytes
}

fn overflow() -> Error {
    Error::new(
        ErrorCode::ResourceExhausted,
        "topology input workspace overflow",
    )
}
fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or_else(overflow)
}
fn mul(a: u64, b: u64) -> Result<u64> {
    a.checked_mul(b).ok_or_else(overflow)
}
fn count(n: usize) -> Result<u64> {
    u64::try_from(n).map_err(|_| overflow())
}
fn backing(n: usize) -> Result<u64> {
    heap_quote::allocation(count(n)?).ok_or_else(overflow)
}
pub(super) fn tree<K, V>(entries: usize) -> Result<u64> {
    heap_quote::btree::<K, V>(entries).ok_or_else(overflow)
}
fn vector<T>(entries: usize) -> Result<u64> {
    if entries == 0 {
        return Ok(0);
    }
    // Exact serializer hints normally allocate once. Also cover RawVec's
    // minimum/growth capacity and overlapping old/new buffers conservatively.
    let n = size_of::<T>()
        .checked_mul(entries.max(4))
        .and_then(|n| n.checked_mul(2))
        .ok_or_else(overflow)?;
    mul(backing(n)?, 2)
}
struct Quote {
    retained: u64,
    peak: u64,
}
fn quote(topology: &ControlTopology, key_bytes: usize) -> Result<Quote> {
    let mut total = add(tree::<String, Value>(2)?, mul(backing(16)?, 2)?)?;
    total = add(total, tree::<String, Value>(topology.nodes.len())?)?;
    let mut pins = 0usize;
    let mut url = 0;
    for node in topology.nodes.values() {
        total = add(total, backing(20)?)?; // u64 object key
        total = add(
            total,
            add(tree::<String, Value>(3)?, mul(backing(32)?, 3)?)?,
        )?;
        total = add(
            total,
            add(
                backing(node.endpoint.len())?,
                backing(node.failure_domain.len())?,
            )?,
        )?;
        total = add(total, vector::<Value>(node.certificate_pins.len())?)?;
        pins = pins
            .checked_add(node.certificate_pins.len())
            .ok_or_else(overflow)?;
        for pin in &node.certificate_pins {
            total = add(total, backing(pin.len())?)?;
        }
        url = url.max(ControlTopology::endpoint_workspace_bytes(&node.endpoint)?);
    }
    total = add(total, tree::<String, Value>(topology.tenants.len())?)?;
    let mut voters = 0;
    for (tenant, route) in &topology.tenants {
        total = add(
            total,
            add(backing(tenant.len())?, backing(route.incarnation.len())?)?,
        )?;
        // Three keys plus DeploymentMode's new JSON String.
        total = add(
            total,
            add(tree::<String, Value>(3)?, mul(backing(16)?, 4)?)?,
        )?;
        total = add(total, vector::<Value>(route.voters.len())?)?;
        // serde_json arbitrary_precision retains each numeric lexeme.
        total = add(total, mul(count(route.voters.len())?, backing(20)?)?)?;
        voters = voters.max(route.voters.len());
    }
    total = add(total, add(backing(key_bytes)?, mul(backing(8)?, 2)?)?)?;
    total = add(total, backing(size_of::<Mutation>())?)?;
    // Fixed owner/capture backing in addition to the existing generic proposal
    // budget; no source DTO, response or arbitrary diagnostic heap is adopted.
    total = add(
        total,
        mul(
            backing(size_of::<OperationInput>() + size_of::<ProposalCommand>())?,
            2,
        )?,
    )?;
    let validation = add(
        tree::<&String, ()>(pins)?,
        url.max(add(tree::<&String, ()>(voters)?, backing(36)?)?),
    )?;
    let cancellation = backing(
        QueryCancellation::shared_state_bytes()
            .checked_add(2 * size_of::<usize>())
            .ok_or_else(overflow)?,
    )?;
    let fixed = add(cancellation, add(backing(Error::MAX_MESSAGE_BYTES)?, 4096)?)?;
    Ok(Quote {
        retained: total,
        peak: add(add(total, validation)?, fixed)?,
    })
}

#[cfg(test)]
#[path = "proposal_input_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn retained_for_test(topology: &ControlTopology, key: &str) -> u64 {
    quote(topology, key.len()).unwrap().retained
}
#[cfg(test)]
pub(super) fn observe_topology_charge_for_test(
    input: &ProposalCommand,
) -> impl Fn() -> Option<(u64, bool)> + use<> {
    input
        ._topology
        .as_ref()
        .expect("topology input")
        ._reservation
        .observe_fixture_charge()
}

#[cfg(test)]
pub(super) fn payload_address_for_test(input: &ProposalCommand) -> usize {
    let Operation::Mutate(batch) = &input.command.operation else {
        panic!("topology input")
    };
    let Mutation::Put { body, .. } = &batch.operations[0] else {
        panic!("topology put")
    };
    body["nodes"]["1"]["endpoint"].as_str().unwrap().as_ptr() as usize
}
