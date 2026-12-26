//! Atomic publication of fully validated listener TLS generations.
use crate::{ClientAuthentication, TlsIdentity, policy::check_provider, server_config};
use anyhow::{Context, Result};
use rustls::ServerConfig;
use std::sync::{Arc, RwLock};

/// Handshakes capture one immutable generation. Certificate, key, CA roots and
/// protocol settings are replaced together; existing connections retain the
/// configuration under which they authenticated until their normal drain.
/// Build each generation with [server_config]. The first snapshot and all
/// replacements reject other providers, resumption and early data.
#[derive(Clone)]
pub struct ReloadableServerConfig {
    current: Arc<RwLock<(u64, Arc<ServerConfig>)>>,
    changed: tokio::sync::watch::Sender<u64>,
}
impl From<Arc<ServerConfig>> for ReloadableServerConfig {
    fn from(config: Arc<ServerConfig>) -> Self {
        Self::new(config)
    }
}
impl ReloadableServerConfig {
    pub fn new(config: Arc<ServerConfig>) -> Self {
        Self {
            current: Arc::new(RwLock::new((1, config))),
            changed: tokio::sync::watch::channel(1).0,
        }
    }
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changed.subscribe()
    }
    pub fn snapshot_generation(&self) -> Result<(u64, Arc<ServerConfig>)> {
        let current = self
            .current
            .read()
            .map_err(|_| anyhow::anyhow!("TLS configuration lock poisoned"))?;
        check_provider(&current.1)?;
        Ok(current.clone())
    }
    pub fn snapshot(&self) -> Result<Arc<ServerConfig>> {
        Ok(self.snapshot_generation()?.1)
    }
    pub fn generation(&self) -> Result<u64> {
        Ok(self
            .current
            .read()
            .map_err(|_| anyhow::anyhow!("TLS configuration lock poisoned"))?
            .0)
    }
    pub fn replace(&self, config: Arc<ServerConfig>) -> Result<u64> {
        check_provider(&config)?;
        let mut current = self
            .current
            .write()
            .map_err(|_| anyhow::anyhow!("TLS configuration lock poisoned"))?;
        let generation = current
            .0
            .checked_add(1)
            .context("TLS generation overflow")?;
        *current = (generation, config);
        self.changed.send_replace(generation);
        Ok(generation)
    }
    /// A malformed certificate, mismatched key, or invalid CA cannot replace
    /// any part of the active configuration.
    pub fn replace_from_pem(
        &self,
        certificates: &[u8],
        private_key: &[u8],
        authentication: ClientAuthentication<'_>,
    ) -> Result<u64> {
        let identity = TlsIdentity::from_pem(certificates, private_key)?;
        self.replace(server_config(&identity, authentication)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{external_tls_provider, hybrid_provider};

    fn make_identity() -> rcgen::CertifiedKey<rcgen::KeyPair> {
        let signing_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
        let cert = rcgen::CertificateParams::new(vec!["localhost".to_string()])
            .unwrap()
            .self_signed(&signing_key)
            .unwrap();
        rcgen::CertifiedKey { cert, signing_key }
    }

    #[test]
    fn raw_listener_config_cannot_enable_a_classical_or_aes128_fallback() {
        use rustls::crypto::aws_lc_rs;

        let cert = make_identity();
        let identity = TlsIdentity::from_pem(
            cert.cert.pem().as_bytes(),
            cert.signing_key.serialize_pem().as_bytes(),
        )
        .unwrap();
        let original = server_config(&identity, ClientAuthentication::OAuth).unwrap();
        let reload = ReloadableServerConfig::new(original.clone());
        let mut classical = hybrid_provider();
        classical.kx_groups.push(aws_lc_rs::kx_group::X25519);
        let mut aes128 = hybrid_provider();
        aes128
            .cipher_suites
            .push(aws_lc_rs::cipher_suite::TLS13_AES_128_GCM_SHA256);
        let mut signatures = hybrid_provider();
        signatures.signature_verification_algorithms =
            external_tls_provider().signature_verification_algorithms;
        for provider in [classical, aes128, signatures] {
            let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    identity.certificates.clone(),
                    identity.private_key.clone_key(),
                )
                .unwrap();
            // Make every setting except the provider compliant.
            config.send_tls13_tickets = 0;
            config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
            let config = Arc::new(config);
            assert!(
                ReloadableServerConfig::new(config.clone())
                    .snapshot_generation()
                    .is_err()
            );
            assert!(reload.replace(config).is_err());
            assert_eq!(reload.generation().unwrap(), 1);
            assert!(Arc::ptr_eq(&reload.snapshot().unwrap(), &original));
        }
    }

    #[test]
    fn changing_session_settings_cannot_bypass_listener_policy() {
        let cert = make_identity();
        let identity = TlsIdentity::from_pem(
            cert.cert.pem().as_bytes(),
            cert.signing_key.serialize_pem().as_bytes(),
        )
        .unwrap();
        let original = server_config(&identity, ClientAuthentication::OAuth).unwrap();
        let reload = ReloadableServerConfig::new(original.clone());
        let mut tickets = (*original).clone();
        tickets.send_tls13_tickets = 2;
        let mut sessions = (*original).clone();
        sessions.session_storage = rustls::server::ServerSessionMemoryCache::new(256);
        let mut early = (*original).clone();
        early.max_early_data_size = 1;
        for config in [tickets, sessions, early] {
            let config = Arc::new(config);
            assert!(
                ReloadableServerConfig::new(config.clone())
                    .snapshot()
                    .is_err()
            );
            assert!(reload.replace(config).is_err());
            assert_eq!(reload.generation().unwrap(), 1);
            assert!(Arc::ptr_eq(&reload.snapshot().unwrap(), &original));
        }
    }

    #[test]
    fn failed_replacement_preserves_complete_previous_generation() {
        let first = make_identity();
        let second = make_identity();
        let identity = TlsIdentity::from_pem(
            first.cert.pem().as_bytes(),
            first.signing_key.serialize_pem().as_bytes(),
        )
        .unwrap();
        let original = server_config(&identity, ClientAuthentication::OAuth).unwrap();
        let reload = ReloadableServerConfig::new(original.clone());
        assert!(
            reload
                .replace_from_pem(
                    second.cert.pem().as_bytes(),
                    first.signing_key.serialize_pem().as_bytes(),
                    ClientAuthentication::OAuth
                )
                .is_err()
        );
        assert_eq!(reload.generation().unwrap(), 1);
        assert!(Arc::ptr_eq(&reload.snapshot().unwrap(), &original));
        assert_eq!(
            reload
                .replace_from_pem(
                    second.cert.pem().as_bytes(),
                    second.signing_key.serialize_pem().as_bytes(),
                    ClientAuthentication::OAuth
                )
                .unwrap(),
            2
        );
        assert!(!Arc::ptr_eq(&reload.snapshot().unwrap(), &original));
        assert!(
            reload
                .replace_from_pem(b"invalid", b"invalid", ClientAuthentication::OAuth)
                .is_err()
        );
        assert_eq!(reload.generation().unwrap(), 2);
    }
}
