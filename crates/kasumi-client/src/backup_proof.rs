use crate::{ClientError, KasumiAdminClient, authorized, encode, proto};
use kasumi_types::{
    AbortBackupSession, BackupCleanupResult, BackupSessionRequest, BackupSessionStatus,
    CleanupBackupSession, CreateBackupCheckpoint, FullBackupCheckpoint, VerifyBackupCheckpoint,
};
use serde::Serialize;
use std::time::Duration;
use tonic::Request;
use uuid::Uuid;

fn invalid(error: impl std::fmt::Display) -> ClientError {
    ClientError::Json(<serde_json::Error as serde::de::Error>::custom(error))
}

fn backup_request<T>(bearer: &str, message: T) -> Result<Request<T>, ClientError> {
    let mut wire = authorized(bearer, message)?;
    wire.set_timeout(Duration::from_secs(300));
    Ok(wire)
}

fn session_request(
    bearer: &str,
    request: &impl Serialize,
) -> Result<Request<proto::BackupSessionJsonRequest>, ClientError> {
    backup_request(
        bearer,
        proto::BackupSessionJsonRequest {
            request_json: encode(request)?,
        },
    )
}

fn session_status(
    response: proto::BackupSessionJsonResponse,
    expected_id: Uuid,
) -> Result<BackupSessionStatus, ClientError> {
    let status: BackupSessionStatus = serde_json::from_slice(&response.response_json)?;
    if status.intent.session_id != expected_id {
        return Err(invalid(
            "backup session identity differs from original request",
        ));
    }
    Ok(status)
}

impl KasumiAdminClient {
    pub async fn backup_session_status(
        &mut self,
        bearer: &str,
        request: &BackupSessionRequest,
    ) -> Result<BackupSessionStatus, ClientError> {
        let wire = session_request(bearer, request)?;
        let response = self.inner.backup_session_status(wire).await?.into_inner();
        session_status(response, request.session_id)
    }

    pub async fn abort_backup_session(
        &mut self,
        bearer: &str,
        request: &AbortBackupSession,
    ) -> Result<BackupSessionStatus, ClientError> {
        let wire = session_request(bearer, request)?;
        let response = self.inner.abort_backup_session(wire).await?.into_inner();
        session_status(response, request.session_id)
    }

    pub async fn cleanup_backup_session(
        &mut self,
        bearer: &str,
        request: &CleanupBackupSession,
    ) -> Result<BackupCleanupResult, ClientError> {
        let wire = session_request(bearer, request)?;
        let response = self.inner.cleanup_backup_session(wire).await?.into_inner();
        let result: BackupCleanupResult = serde_json::from_slice(&response.response_json)?;
        if result.session_id != request.session_id
            || result.deleted_objects > request.max_objects as u64
        {
            return Err(invalid(
                "backup cleanup result differs from original request",
            ));
        }
        Ok(result)
    }

    /// Returns a proof only from this authenticated, pinned-mTLS administrative channel.
    pub async fn create_backup_checkpoint(
        &mut self,
        bearer: &str,
        request: &CreateBackupCheckpoint,
    ) -> Result<VerifiedBackupCheckpoint, ClientError> {
        let wire = backup_request(
            bearer,
            proto::CreateBackupCheckpointRequest {
                request_json: encode(request)?,
            },
        )?;
        let response = self
            .inner
            .create_backup_checkpoint(wire)
            .await?
            .into_inner();
        VerifiedBackupCheckpoint::from_response(response, request.session_id)
    }

    /// Returns a proof only from this authenticated, pinned-mTLS administrative channel.
    pub async fn verify_backup_checkpoint(
        &mut self,
        bearer: &str,
        request: &VerifyBackupCheckpoint,
    ) -> Result<VerifiedBackupCheckpoint, ClientError> {
        let wire = backup_request(
            bearer,
            proto::VerifyBackupCheckpointRequest {
                request_json: encode(request)?,
            },
        )?;
        let response = self
            .inner
            .verify_backup_checkpoint(wire)
            .await?
            .into_inner();
        VerifiedBackupCheckpoint::from_response(response, request.backup_id)
    }
}

/// Constructed only after Kasumi verifies a complete encrypted backup graph.
/// This is immutable evidence of that authorized operation, not a serving lease.
///
/// Untrusted serialized observations cannot construct a verified proof:
/// ```compile_fail
/// let _: kasumi_client::VerifiedBackupCheckpoint = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Debug, Clone)]
pub struct VerifiedBackupCheckpoint {
    checkpoint: FullBackupCheckpoint,
}
impl VerifiedBackupCheckpoint {
    fn from_response(
        response: proto::BackupCheckpointResponse,
        expected_id: Uuid,
    ) -> Result<Self, ClientError> {
        let checkpoint: FullBackupCheckpoint = serde_json::from_slice(&response.response_json)?;
        checkpoint.validate().map_err(invalid)?;
        if checkpoint.backup_id != expected_id {
            return Err(invalid(
                "backup checkpoint identity differs from original request",
            ));
        }
        Ok(Self { checkpoint })
    }
    pub fn checkpoint(&self) -> &FullBackupCheckpoint {
        &self.checkpoint
    }
    pub fn tenant(&self) -> &str {
        &self.checkpoint.tenant
    }
    pub fn source_incarnation(&self) -> &str {
        &self.checkpoint.source_incarnation
    }
    pub fn revision(&self) -> u64 {
        self.checkpoint.revision
    }
    pub fn resident_sha256(&self) -> &str {
        &self.checkpoint.resident_sha256
    }
    pub fn backup_id(&self) -> uuid::Uuid {
        self.checkpoint.backup_id
    }
    pub fn manifest_ciphertext_sha256(&self) -> &str {
        &self.checkpoint.manifest_ciphertext_sha256
    }
    pub fn key_lineage_digest(&self) -> &str {
        &self.checkpoint.key_lineage_digest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_proof_requires_valid_fields_and_the_requested_id() {
        let id = Uuid::new_v4();
        let mut checkpoint = FullBackupCheckpoint {
            tenant: "tenant".into(),
            source_incarnation: "source".into(),
            revision: 17,
            resident_sha256: "a".repeat(64),
            backup_id: id,
            manifest_ciphertext_sha256: "b".repeat(64),
            key_lineage_digest: "c".repeat(64),
        };
        let decode = |value: &FullBackupCheckpoint, expected| {
            let response = proto::BackupCheckpointResponse {
                response_json: encode(value).unwrap(),
            };
            VerifiedBackupCheckpoint::from_response(response, expected)
        };
        assert_eq!(decode(&checkpoint, id).unwrap().checkpoint(), &checkpoint);
        assert!(matches!(
            decode(&checkpoint, Uuid::new_v4()),
            Err(ClientError::Json(_))
        ));
        checkpoint.resident_sha256.clear();
        assert!(matches!(decode(&checkpoint, id), Err(ClientError::Json(_))));
    }
}
