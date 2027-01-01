use crate::KasumiRecoveryClient;
use crate::{
    ClientError, KasumiClientConfig,
    installed_pool::{
        Dispatch::{ObservePhase, Once, Retry},
        InstalledPool, RoutedClient,
    },
};
use kasumi_transport::credentials::CredentialSource;
use kasumi_types::*;
use std::{collections::BTreeMap, sync::Arc, time::Duration};

#[derive(Clone)]
pub struct KasumiRecoveryPool {
    inner: InstalledPool<KasumiRecoveryClient>,
}
impl RoutedClient for KasumiRecoveryClient {
    type Context = ();
    async fn connect(
        config: &KasumiClientConfig,
        _context: Self::Context,
    ) -> std::result::Result<Self, ClientError> {
        KasumiRecoveryClient::connect(config).await
    }
    fn set_deadline(&mut self, deadline: tokio::time::Instant) {
        KasumiRecoveryClient::set_deadline(self, deadline);
    }
}
impl KasumiRecoveryPool {
    pub fn with_credential(self, credential: Arc<dyn CredentialSource>) -> Self {
        Self {
            inner: self.inner.with_credential(credential),
        }
    }
    pub fn new(
        endpoints: BTreeMap<u64, KasumiClientConfig>,
        credential: Arc<dyn CredentialSource>,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            inner: InstalledPool::new(endpoints, (), credential)?,
        })
    }
    pub async fn start(
        &mut self,
        request: &RecoveryStart,
        timeout: Duration,
    ) -> std::result::Result<RecoveryRecord, ClientError> {
        self.inner
            .request(timeout, Retry, request, |client, bearer, request| {
                Box::pin(client.start(bearer, request))
            })
            .await
    }
    pub async fn status(
        &mut self,
        request: &RecoveryStatusRequest,
        timeout: Duration,
    ) -> std::result::Result<RecoveryRecord, ClientError> {
        self.inner
            .request(timeout, Retry, request, |client, bearer, request| {
                Box::pin(client.status(bearer, request))
            })
            .await
    }
    pub async fn resume(
        &mut self,
        request: &RecoveryResume,
        timeout: Duration,
    ) -> std::result::Result<RecoveryRecord, ClientError> {
        crate::recovery::validate_resume(request)?;
        self.inner
            .request_with_probe(
                timeout,
                Once,
                request,
                |client, bearer, request| {
                    let status = RecoveryStatusRequest {
                        operation_id: request.operation_id,
                    };
                    Box::pin(async move { client.status(bearer, &status).await.map(|_| None) })
                },
                |client, bearer, request| Box::pin(client.resume(bearer, request)),
            )
            .await
    }
    pub async fn stop(
        &mut self,
        request: &RecoveryStop,
        timeout: Duration,
    ) -> std::result::Result<RecoveryRecord, ClientError> {
        self.inner
            .request(timeout, Retry, request, |client, bearer, request| {
                Box::pin(client.stop(bearer, request))
            })
            .await
    }
    pub async fn read_issuer_stop(
        &mut self,
        request: &RecoveryPhaseRequest,
        timeout: Duration,
    ) -> std::result::Result<RecoveryIssuerStop, ClientError> {
        self.inner
            .request(timeout, Retry, request, |client, bearer, request| {
                Box::pin(client.read_issuer_stop(bearer, request))
            })
            .await
    }
    pub async fn read_target_deletion(
        &mut self,
        query: &TargetDeletionQuery,
        timeout: Duration,
    ) -> std::result::Result<TargetDeletionStatus, ClientError> {
        self.inner
            .request(timeout, Retry, query, |client, bearer, query| {
                Box::pin(client.read_target_deletion(bearer, query))
            })
            .await
    }
    pub async fn read_phase(
        &mut self,
        request: &RecoveryPhaseRequest,
        timeout: Duration,
    ) -> std::result::Result<RecoveryPhaseRecord, ClientError> {
        self.inner
            .request(timeout, ObservePhase, request, |client, bearer, request| {
                Box::pin(client.read_phase(bearer, request))
            })
            .await
    }
}
