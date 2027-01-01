//! Bounded failover across operator-installed authority members. A peer response
//! never supplies a new URL or trust root. Retries retain the original opaque
//! lease attempt and each operation has one deadline across all connections.
use crate::{
    ClientError, KasumiAuthorityClient, KasumiClientConfig,
    installed_pool::{
        Connected, Connections, PoolKind, Reply, RoutedClient, attempt_slice, retryable,
    },
};
use kasumi_serving::{
    AuthorityCommand, AuthorityTrust, LeaseAttempt, LeaseDiscovery, ServingIdentity,
    SignedAuthorityReceipt, VerifiedLease,
};
use kasumi_transport::credentials::{CredentialSource, token};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::time::Instant;

#[derive(Clone)]
pub struct KasumiAuthorityPool {
    connections: Connections<KasumiAuthorityClient>,
    trust: AuthorityTrust,
    credential: Arc<dyn CredentialSource>,
    preferred: u64,
}
impl RoutedClient for KasumiAuthorityClient {
    type Context = AuthorityTrust;
    async fn connect(
        config: &KasumiClientConfig,
        trust: Self::Context,
    ) -> Result<Self, ClientError> {
        KasumiAuthorityClient::connect(config, trust).await
    }
    fn set_deadline(&mut self, deadline: Instant) {
        KasumiAuthorityClient::set_deadline(self, deadline);
    }
}
impl KasumiAuthorityPool {
    pub async fn observe_control_signer(
        &mut self,
        request: &kasumi_serving::ControlSignerRequest,
        timeout: Duration,
    ) -> Result<crate::CurrentControlSignerObservation, ClientError> {
        let anchor = kasumi_clock::EpochClock::system()?.observe()?;
        let reply = self
            .request(None, timeout, request, |client, token, request| {
                Box::pin(client.observe_control_signer_wire(token, request))
            })
            .await?;
        crate::CurrentControlSignerObservation::from_current_response(reply, anchor)
    }
    pub async fn maintenance(
        &mut self,
        request: &kasumi_serving::AuthorityMaintenanceRequest,
        timeout: Duration,
    ) -> Result<kasumi_serving::AuthorityMaintenanceResponse, ClientError> {
        request.validate()?;
        let member = match request {
            kasumi_serving::AuthorityMaintenanceRequest::MemberCatalog { query } => {
                Some(query.node_id)
            }
            _ => None,
        };
        self.request(member, timeout, request, |client, token, request| {
            Box::pin(client.maintenance(token, request))
        })
        .await
    }

    pub fn new(
        endpoints: BTreeMap<u64, KasumiClientConfig>,
        trust: AuthorityTrust,
        credential: Arc<dyn CredentialSource>,
    ) -> anyhow::Result<Self> {
        let preferred = PoolKind::Authority.validate(&endpoints)?;
        Ok(Self {
            preferred,
            connections: Connections::new(endpoints, trust.clone()),
            trust,
            credential,
        })
    }

    /// Reuse installed transport routes with an independently selected current
    /// credential source, for example separate node and administrative roles.
    pub fn with_credential(mut self, credential: Arc<dyn CredentialSource>) -> Self {
        self.credential = credential;
        self
    }

    async fn request<I: ?Sized, T>(
        &mut self,
        exact_member: Option<u64>,
        timeout: Duration,
        input: &I,
        dispatch: impl for<'a> Fn(&'a mut KasumiAuthorityClient, &'a str, &'a I) -> Reply<'a, T>,
    ) -> Result<T, ClientError> {
        self.request_before_deadline(exact_member, timeout, input, dispatch)
            .await?
            .ok_or_else(deadline)
    }

    async fn request_before_deadline<I: ?Sized, T>(
        &mut self,
        exact_member: Option<u64>,
        timeout: Duration,
        input: &I,
        dispatch: impl for<'a> Fn(&'a mut KasumiAuthorityClient, &'a str, &'a I) -> Reply<'a, T>,
    ) -> Result<Option<T>, ClientError> {
        if timeout.is_zero() {
            return Ok(None);
        }
        let Some(deadline_at) = Instant::now().checked_add(timeout) else {
            return Ok(None);
        };
        // One atomic credential snapshot belongs to this entire finite operation.
        // Renewal is observed by the next invocation, never by an endpoint retry.
        let bearer = token(self.credential.as_ref()).map_err(|_| ClientError::Authorization)?;
        let members = if let Some(member) = exact_member {
            if !self.connections.contains(member) {
                return Err(tonic::Status::invalid_argument(
                    "Authority catalog member is not enrolled",
                )
                .into());
            }
            vec![member]
        } else {
            self.connections.members_from(self.preferred)
        };
        loop {
            for (tried, member) in members.iter().enumerate() {
                let remaining = deadline_at.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Ok(None);
                }
                // An unreachable first member cannot monopolize the operation.
                let attempt_end = Instant::now() + attempt_slice(remaining, members.len() - tried);
                let Connected::Ready(client) = self.connections.client(*member, attempt_end).await
                else {
                    continue;
                };
                client.set_deadline(deadline_at);
                match tokio::time::timeout_at(attempt_end, dispatch(client, &bearer, input)).await {
                    Ok(Ok(reply)) => {
                        if exact_member.is_none() {
                            self.preferred = *member;
                        }
                        return Ok(Some(reply));
                    }
                    // The member answered, so its connection stays.
                    Ok(Err(error)) if retryable(&error) => {}
                    Err(_) => self.connections.discard(*member),
                    Ok(Err(error)) => return Err(error),
                }
            }
            let remaining = deadline_at.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            tokio::time::sleep(remaining.min(Duration::from_millis(25))).await;
        }
    }

    pub async fn acquire_lifecycle(
        &mut self,
        request: &kasumi_serving::LifecycleAttempt,
        timeout: Duration,
    ) -> Result<kasumi_serving::VerifiedLifecycleLease, ClientError> {
        self.request(None, timeout, request, |client, token, request| {
            Box::pin(client.acquire_lifecycle(token, request))
        })
        .await
    }
    /// A lifecycle acceptance or epoch stop is dispatched at most once in this
    /// invocation. After an ambiguous effect response, only an exact signed
    /// receipt can resolve the result; a missing receipt cannot authorize a
    /// second effect on another installed member.
    pub async fn execute_lifecycle(
        &mut self,
        request: &kasumi_serving::LifecycleAuthorityRequest,
        timeout: Duration,
    ) -> Result<kasumi_serving::SignedLifecycleAuthorityReceipt, ClientError> {
        if timeout.is_zero() {
            return Err(deadline());
        }
        let reference = request.reference();
        let partition = match request {
            kasumi_serving::LifecycleAuthorityRequest::AcceptIntent(signed) => {
                signed.observation.authority_partition.partition
            }
            kasumi_serving::LifecycleAuthorityRequest::StopEpoch(signed) => {
                signed.observation.stop.authority_partition.partition
            }
        };
        // A historical receipt does not bypass verification of this invocation's
        // installed Control proof. Fresh observation signatures are verification
        // input; the digest binds the immutable lifecycle command identity.
        self.trust
            .manifest()
            .verify_lifecycle_request(partition, request)?;
        let request_sha256 = request.digest()?;
        self.execute_once(
            timeout,
            &(request, reference),
            |client, token, (_, reference)| {
                Box::pin(client.read_lifecycle_receipt(token, reference))
            },
            |client, token, (request, _)| Box::pin(client.execute_lifecycle(token, request)),
            |receipt| {
                check_receipt(
                    receipt.receipt.request_sha256 == request_sha256,
                    "lifecycle issuer identity conflicts with committed receipt",
                )
            },
            unresolved_lifecycle,
        )
        .await
    }
    pub async fn read_lifecycle_receipt(
        &mut self,
        request: &kasumi_serving::LifecycleAuthorityReference,
        timeout: Duration,
    ) -> Result<Option<kasumi_serving::SignedLifecycleAuthorityReceipt>, ClientError> {
        self.request(None, timeout, request, |client, token, request| {
            Box::pin(client.read_lifecycle_receipt(token, request))
        })
        .await
    }
    pub async fn verify_control_stop(
        &mut self,
        request: &kasumi_types::ControlEpochStop,
        timeout: Duration,
    ) -> Result<kasumi_types::SignedControlEpochStop, ClientError> {
        self.request(None, timeout, request, |client, token, request| {
            Box::pin(client.verify_control_stop(token, request))
        })
        .await
    }
    pub async fn read_issuer_stop(
        &mut self,
        query: &kasumi_types::IssuerStopQuery,
        timeout: Duration,
    ) -> Result<Option<kasumi_types::IssuerStopStatus>, ClientError> {
        self.request(None, timeout, query, |client, token, query| {
            Box::pin(client.read_issuer_stop(token, query))
        })
        .await
    }

    pub async fn verify_target_stop(
        &mut self,
        request: &kasumi_serving::TargetStopReference,
        timeout: Duration,
    ) -> Result<kasumi_serving::VerifiedTargetStop, ClientError> {
        self.request(None, timeout, request, |client, token, request| {
            Box::pin(client.verify_target_stop(token, request))
        })
        .await
    }
    pub async fn discover_lease(
        &mut self,
        request: &LeaseDiscovery,
        timeout: Duration,
    ) -> Result<ServingIdentity, ClientError> {
        self.discover_lease_before_deadline(request, timeout)
            .await?
            .ok_or_else(deadline)
    }
    /// Returns `None` only when the installed pool exhausts its local time budget.
    /// Errors returned by an installed member or credential source remain errors.
    pub async fn discover_lease_before_deadline(
        &mut self,
        request: &LeaseDiscovery,
        timeout: Duration,
    ) -> Result<Option<ServingIdentity>, ClientError> {
        self.request_before_deadline(None, timeout, request, |client, token, request| {
            Box::pin(client.discover_lease(token, request))
        })
        .await
    }
    /// Only an authenticated exact closed observation is a fenced incarnation.
    /// A local timeout, transport failure or unrelated rejection remains separate.
    pub async fn discover_state_before_deadline(
        &mut self,
        request: &LeaseDiscovery,
        timeout: Duration,
    ) -> Result<Option<kasumi_serving::LeaseDiscoveryObservation>, ClientError> {
        self.request_before_deadline(None, timeout, request, |client, token, request| {
            Box::pin(client.discovery(token, request, true))
        })
        .await
    }
    pub async fn acquire_lease(
        &mut self,
        attempt: &LeaseAttempt,
        timeout: Duration,
    ) -> Result<VerifiedLease, ClientError> {
        self.acquire_lease_before_deadline(attempt, timeout)
            .await?
            .ok_or_else(deadline)
    }
    /// Returns `None` only when the installed pool exhausts its local time budget.
    /// Errors returned by an installed member or credential source remain errors.
    pub async fn acquire_lease_before_deadline(
        &mut self,
        attempt: &LeaseAttempt,
        timeout: Duration,
    ) -> Result<Option<VerifiedLease>, ClientError> {
        self.request_before_deadline(None, timeout, attempt, |client, token, attempt| {
            Box::pin(client.acquire_lease(token, attempt))
        })
        .await
    }
    /// The first polled Execute is the only effect dispatch in this invocation.
    /// Subsequent failover resolves only its exact signed receipt, even when an
    /// installed member currently reports absence. This remains true after a
    /// transport timeout or a non-success status from the attempted effect.
    pub async fn execute(
        &mut self,
        command: &AuthorityCommand,
        timeout: Duration,
    ) -> Result<SignedAuthorityReceipt, ClientError> {
        if timeout.is_zero() {
            return Err(deadline());
        }
        command.validate().map_err(|_| {
            ClientError::Transport(tonic::Status::invalid_argument("invalid authority command"))
        })?;
        self.execute_once(
            timeout,
            command,
            |client, token, command| {
                Box::pin(client.receipt(token, &command.tenant, command.command_id))
            },
            |client, token, command| Box::pin(client.execute(token, command)),
            |receipt| {
                check_receipt(
                    receipt.receipt.command == *command,
                    "authority command identity conflicts with committed receipt",
                )
            },
            unresolved_command,
        )
        .await
    }

    /// Both command types read their signed receipt before attempting an effect.
    /// Once the effect is consumed, only receipt reads may run on later members.
    async fn execute_once<I, T>(
        &mut self,
        timeout: Duration,
        input: &I,
        observe: impl for<'a> Fn(&'a mut KasumiAuthorityClient, &'a str, &'a I) -> Reply<'a, Option<T>>,
        effect: impl for<'a> FnOnce(&'a mut KasumiAuthorityClient, &'a str, &'a I) -> Reply<'a, T>,
        verify: impl FnOnce(&T) -> Result<(), ClientError>,
        unresolved: fn() -> ClientError,
    ) -> Result<T, ClientError> {
        let deadline_at = Instant::now().checked_add(timeout).ok_or_else(deadline)?;
        let bearer = token(self.credential.as_ref()).map_err(|_| ClientError::Authorization)?;
        let members = self.connections.members_from(self.preferred);
        let mut effect = Some(effect);
        'attempts: loop {
            for (tried, &member) in members.iter().enumerate() {
                let remaining = deadline_at.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break 'attempts;
                }
                let slice = attempt_slice(remaining, members.len() - tried);
                let attempt_end =
                    deadline_at.min(Instant::now().checked_add(slice).ok_or_else(deadline)?);
                let Connected::Ready(client) = self.connections.client(member, attempt_end).await
                else {
                    continue;
                };
                client.set_deadline(deadline_at);
                match tokio::time::timeout_at(attempt_end, observe(client, &bearer, input)).await {
                    Ok(Ok(Some(receipt))) => {
                        verify(&receipt)?;
                        self.preferred = member;
                        return Ok(receipt);
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) if retryable(&error) => continue,
                    Ok(Err(error)) => {
                        return Err(if effect.is_none() {
                            unresolved()
                        } else {
                            error
                        });
                    }
                    Err(_) => {
                        self.connections.discard(member);
                        continue;
                    }
                }
                if attempt_end <= Instant::now() {
                    continue;
                }
                // Take before polling because cancellation can hide a sent request.
                let Some(dispatch) = effect.take() else {
                    continue;
                };
                client.set_deadline(deadline_at);
                match tokio::time::timeout_at(attempt_end, dispatch(client, &bearer, input)).await {
                    Ok(Ok(receipt)) => {
                        self.preferred = member;
                        return Ok(receipt);
                    }
                    // The member answered, so its connection stays.
                    Ok(Err(_)) => {}
                    Err(_) => self.connections.discard(member),
                }
            }
            let remaining = deadline_at.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            tokio::time::sleep(remaining.min(Duration::from_millis(25))).await;
        }
        Err(if effect.is_none() {
            unresolved()
        } else {
            deadline()
        })
    }

    pub async fn receipt(
        &mut self,
        tenant: &str,
        command_id: uuid::Uuid,
        timeout: Duration,
    ) -> Result<Option<SignedAuthorityReceipt>, ClientError> {
        self.request(None, timeout, tenant, |client, token, tenant| {
            Box::pin(client.receipt(token, tenant, command_id))
        })
        .await
    }
}
fn check_receipt(matches: bool, conflict: &'static str) -> Result<(), ClientError> {
    if !matches {
        return Err(authority_outcome_status(
            tonic::Code::Aborted,
            kasumi_types::ErrorCode::Conflict,
            conflict,
        ));
    }
    Ok(())
}
fn authority_outcome_status(
    code: tonic::Code,
    error_code: kasumi_types::ErrorCode,
    message: &'static str,
) -> ClientError {
    let error = kasumi_types::Error::new(error_code, message);
    let details = serde_json::to_vec(&error).unwrap_or_default();
    tonic::Status::with_details(code, message, details.into()).into()
}
fn unresolved_command() -> ClientError {
    authority_outcome_status(
        tonic::Code::Unavailable,
        kasumi_types::ErrorCode::UnknownOutcome,
        "original authority command remains unresolved; read exact receipt",
    )
}
fn unresolved_lifecycle() -> ClientError {
    authority_outcome_status(
        tonic::Code::Unavailable,
        kasumi_types::ErrorCode::UnknownOutcome,
        "original lifecycle issuer effect remains unresolved; read exact receipt",
    )
}
/// The pool measured its own budget; no member reply produced this outcome.
fn deadline() -> ClientError {
    ClientError::LocalDeadline(crate::LocalDeadline::INSTALLED_AUTHORITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unresolved_command_has_the_authority_unknown_outcome_detail() {
        let ClientError::Transport(status) = unresolved_command() else {
            panic!("unresolved command needs a transport status");
        };
        assert_eq!(status.code(), tonic::Code::Unavailable);
        let error: kasumi_types::Error = serde_json::from_slice(status.details()).unwrap();
        assert_eq!(error.code, kasumi_types::ErrorCode::UnknownOutcome);
    }

    #[test]
    fn unresolved_lifecycle_has_the_authority_unknown_outcome_detail() {
        let ClientError::Transport(status) = unresolved_lifecycle() else {
            panic!("unresolved lifecycle effect needs a transport status");
        };
        assert_eq!(status.code(), tonic::Code::Unavailable);
        let error: kasumi_types::Error = serde_json::from_slice(status.details()).unwrap();
        assert_eq!(error.code, kasumi_types::ErrorCode::UnknownOutcome);
    }

    #[test]
    fn authorization_and_proof_errors_are_not_failover_signals() {
        for code in [
            tonic::Code::Aborted,
            tonic::Code::Unauthenticated,
            tonic::Code::PermissionDenied,
            tonic::Code::InvalidArgument,
            tonic::Code::FailedPrecondition,
        ] {
            assert!(!retryable(&ClientError::Transport(tonic::Status::new(
                code, "rejected"
            ))));
        }
        assert!(!retryable(&ClientError::Authorization));
        assert!(retryable(&ClientError::Transport(
            tonic::Status::unavailable("leader changed")
        )));
    }

    #[test]
    fn the_local_deadline_keeps_its_status_code_display_and_retry_class() {
        let local = deadline();
        let status = ClientError::Transport(tonic::Status::deadline_exceeded(
            "installed authority operation deadline elapsed",
        ));
        assert!(matches!(
            local,
            ClientError::LocalDeadline(reason) if reason == crate::LocalDeadline::INSTALLED_AUTHORITY
        ));
        assert_eq!(retryable(&local), retryable(&status));
        assert_eq!(local.grpc_code(), tonic::Code::DeadlineExceeded);
        assert_eq!(local.to_string(), status.to_string());
    }
}
