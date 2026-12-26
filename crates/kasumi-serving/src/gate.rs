use crate::{LeasePurpose, ServingIdentity, VerifiedLease};
use anyhow::{Result, ensure};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::sync::watch;

const EXPIRED: &str = "serving generation fenced or expired";

struct GateState {
    lease: VerifiedLease,
    closed: bool,
}
/// Once any access observes expiry or clock regression, this gate is permanently
/// closed. Renewal cannot revive captured results or a failed state machine.
pub struct ServingGate {
    state: Mutex<GateState>,
    closed: watch::Sender<bool>,
    identity: ServingIdentity,
    authority_digest: String,
}
impl ServingGate {
    pub fn new(lease: VerifiedLease) -> Result<Arc<Self>> {
        lease.check()?;
        let identity = lease.identity().clone();
        let authority_digest = lease.boot.trust.digest().to_owned();
        Ok(Arc::new(Self {
            state: Mutex::new(GateState {
                lease,
                closed: false,
            }),
            closed: watch::channel(false).0,
            identity,
            authority_digest,
        }))
    }
    // Check and use the same lease under one lock. An invalid replacement
    // must not close the gate while its installed lease remains live.
    fn checked_state(
        &self,
        expired: &'static str,
    ) -> Result<(MutexGuard<'_, GateState>, Duration)> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("serving gate poisoned"))?;
        if !state.closed
            && let Ok(remaining) = state.lease.remaining()
        {
            return Ok((state, remaining));
        }
        state.closed = true;
        self.closed.send_replace(true);
        anyhow::bail!(expired)
    }
    fn current(&self) -> Result<MutexGuard<'_, GateState>> {
        self.checked_state(EXPIRED).map(|(state, _)| state)
    }
    pub fn requires_lifecycle(&self) -> Result<bool> {
        let (state, _) = self.checked_state("serving gate expired")?;
        Ok(!state
            .lease
            .boot
            .trust
            .manifest()
            .lifecycle_controls
            .is_empty())
    }
    pub(super) fn purpose(&self) -> Result<LeasePurpose> {
        Ok(self.current()?.lease.signed.claims.request.purpose)
    }
    pub fn is_prepared(&self) -> Result<bool> {
        Ok(self.purpose()? == LeasePurpose::RestorePreparation)
    }
    pub fn authority(&self) -> Result<crate::AuthorityTrust> {
        Ok(self.current()?.lease.boot.trust.clone())
    }
    pub fn identity(&self) -> &ServingIdentity {
        &self.identity
    }
    pub fn authority_digest(&self) -> &str {
        &self.authority_digest
    }
    pub fn activation_digest(&self) -> Result<String> {
        Ok(self.current()?.lease.activation_digest().into())
    }
    pub fn recovery_checkpoint(&self) -> Result<Option<kasumi_types::FullBackupCheckpoint>> {
        Ok(self
            .current()?
            .lease
            .signed
            .claims
            .recovery_checkpoint
            .clone())
    }
    pub fn notifications(&self) -> watch::Receiver<bool> {
        self.closed.subscribe()
    }
    pub fn check_serving(&self) -> Result<()> {
        ensure!(
            self.purpose()? == LeasePurpose::Serving,
            "restore preparation cannot serve tenant traffic"
        );
        Ok(())
    }
    /// Promotion consumes a fresh issuer-verified active-incarnation lease for
    /// the exact same prepared target and original process. It cannot revive a
    /// gate that observed expiry; such a replica must reopen under a fresh boot.
    pub fn promote_prepared(&self, lease: VerifiedLease) -> Result<()> {
        let (mut state, _) = self.checked_state("expired prepared generation requires reopen")?;
        lease.check()?;
        ensure!(
            state.lease.signed.claims.request.purpose == LeasePurpose::RestorePreparation
                && lease.signed.claims.request.purpose == LeasePurpose::Serving
                && lease.identity() == &self.identity
                && lease.boot.id == state.lease.boot.id
                && lease.boot.trust.digest() == self.authority_digest
                && lease.signed.claims.recovery_checkpoint
                    == state.lease.signed.claims.recovery_checkpoint,
            "active lease does not match exact prepared target"
        );
        state.lease = lease;
        Ok(())
    }
    pub fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
        }
        self.closed.send_replace(true);
    }
    pub fn check(&self) -> Result<()> {
        self.current().map(drop)
    }
    /// Read renewal headroom from the verified deadline, including the shorter
    /// credential lifetime. Failure permanently closes this exact generation.
    pub fn remaining(&self) -> Result<Duration> {
        self.checked_state(EXPIRED).map(|(_, remaining)| remaining)
    }
    pub fn renew(&self, lease: VerifiedLease) -> Result<()> {
        let (mut state, _) = self.checked_state("renewal cannot revive an expired generation")?;
        lease.check()?;
        ensure!(
            lease.identity() == &self.identity
                && lease.boot.id == state.lease.boot.id
                && lease.boot.trust.digest() == self.authority_digest
                && lease.activation_digest() == state.lease.activation_digest()
                && lease.signed.claims.request.purpose == state.lease.signed.claims.request.purpose,
            "renewal installation, boot or activation differs"
        );
        ensure!(
            lease.start >= state.lease.start && lease.deadline >= state.lease.deadline,
            "stale renewal attempt"
        );
        state.lease = lease;
        Ok(())
    }
    pub fn capture(self: &Arc<Self>) -> Result<ServingFence> {
        self.check_serving()?;
        Ok(ServingFence(self.clone()))
    }
}
#[derive(Clone)]
pub struct ServingFence(Arc<ServingGate>);
impl ServingFence {
    pub fn check(&self) -> Result<()> {
        self.0.check_serving()
    }
}
