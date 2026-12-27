use crate::{ClientError, KasumiAdminClient, authorized, encode, proto};
use serde::{Serialize, de::DeserializeOwned};

fn credential_request(
    bearer: &str,
    request: &impl Serialize,
) -> Result<tonic::Request<proto::CredentialJsonRequest>, ClientError> {
    authorized(
        bearer,
        proto::CredentialJsonRequest {
            request_json: encode(request)?,
        },
    )
}

fn decode<T: DeserializeOwned>(
    response: tonic::Response<proto::CredentialJsonResponse>,
) -> Result<T, ClientError> {
    Ok(serde_json::from_slice(&response.get_ref().response_json)?)
}

impl KasumiAdminClient {
    pub async fn create_credential(
        &mut self,
        bearer: &str,
        request: &kasumi_types::CreateCredential,
    ) -> Result<kasumi_types::IssuedCredential, ClientError> {
        let wire = credential_request(bearer, request)?;
        decode(self.inner.create_credential(wire).await?)
    }
    pub async fn renew_credential(
        &mut self,
        bearer: &str,
        request: &kasumi_types::RenewCredential,
    ) -> Result<kasumi_types::IssuedCredential, ClientError> {
        let wire = credential_request(bearer, request)?;
        decode(self.inner.renew_credential(wire).await?)
    }
    /// Renew `request`'s family from its expired latest credential, within
    /// the fixed window after it expired (docs/credential-lifetime.md). Retry
    /// an uncertain outcome with the same `request`: it replays the issuance.
    pub async fn recover_credential(
        &mut self,
        expired_bearer: &str,
        request: &kasumi_types::RenewCredential,
    ) -> Result<kasumi_types::IssuedCredential, ClientError> {
        let wire = credential_request(expired_bearer, request)?;
        decode(self.inner.recover_credential(wire).await?)
    }
    pub async fn revoke_credential(
        &mut self,
        bearer: &str,
        request: &kasumi_types::CredentialReference,
    ) -> Result<kasumi_types::CredentialStatus, ClientError> {
        let wire = credential_request(bearer, request)?;
        decode(self.inner.revoke_credential(wire).await?)
    }
    pub async fn credential_status(
        &mut self,
        bearer: &str,
        request: &kasumi_types::CredentialReference,
    ) -> Result<kasumi_types::CredentialStatus, ClientError> {
        let wire = credential_request(bearer, request)?;
        decode(self.inner.credential_status(wire).await?)
    }
}
