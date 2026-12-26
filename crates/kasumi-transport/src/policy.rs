//! TLS policies. Every connection requires hybrid key exchange. Connections
//! between Kasumi components also require ML-DSA-65 certificates and signatures.
use anyhow::{Result, ensure};
use rustls::{
    ServerConfig, SignatureScheme,
    crypto::{
        CryptoProvider, KeyProvider, WebPkiSupportedAlgorithms,
        aws_lc_rs::{
            self,
            cipher_suite::{TLS13_AES_256_GCM_SHA384, TLS13_CHACHA20_POLY1305_SHA256},
            kx_group::X25519MLKEM768,
        },
    },
    pki_types::PrivateKeyDer,
    sign::SigningKey,
};
use std::sync::{Arc, LazyLock};

/// For services outside Kasumi, such as S3, Transit and OAuth key sets. They
/// choose their own certificates, which may be classical. The key exchange may
/// not: offering a classical group as well would let the service select it.
pub fn external_tls_provider() -> CryptoProvider {
    CryptoProvider {
        kx_groups: vec![X25519MLKEM768],
        cipher_suites: vec![TLS13_AES_256_GCM_SHA384, TLS13_CHACHA20_POLY1305_SHA256],
        ..aws_lc_rs::default_provider()
    }
}

/// Kasumi accepts exactly one hybrid exchange and ML-DSA-65 for both TLS
/// handshake signatures and every certificate signature in the verified path.
pub fn hybrid_provider() -> CryptoProvider {
    let provider = external_tls_provider();
    let signature = provider
        .signature_verification_algorithms
        .mapping
        .iter()
        .find(|(scheme, _)| *scheme == SignatureScheme::ML_DSA_65)
        .expect("Kasumi requires ML-DSA-65 support");
    CryptoProvider {
        signature_verification_algorithms: WebPkiSupportedAlgorithms {
            all: signature.1,
            mapping: std::slice::from_ref(signature),
        },
        key_provider: &MlDsa65Keys,
        ..provider
    }
}

#[derive(Debug)]
struct MlDsa65Keys;

impl KeyProvider for MlDsa65Keys {
    fn load_private_key(
        &self,
        der: PrivateKeyDer<'static>,
    ) -> Result<Arc<dyn SigningKey>, rustls::Error> {
        let key = aws_lc_rs::sign::any_supported_type(&der)?;
        if key.choose_scheme(&[SignatureScheme::ML_DSA_65]).is_none() {
            return Err(rustls::Error::General(
                "Kasumi requires an ML-DSA-65 TLS key".into(),
            ));
        }
        Ok(key)
    }
}

pub(super) static LISTENER_PROVIDER: LazyLock<Arc<CryptoProvider>> =
    LazyLock::new(|| Arc::new(hybrid_provider()));

// Test services run through the same listener loop, but present their own
// certificates. This exception is exclusive to the external mock provider.
#[cfg(any(test, feature = "test-utils"))]
pub(super) static FIXTURE_PROVIDER: LazyLock<Arc<CryptoProvider>> =
    LazyLock::new(|| Arc::new(external_tls_provider()));

// The listener accepts raw rustls configurations on startup and on reload.
// Use only our immutable providers. A list of signature schemes alone does
// not constrain the provider that loads the listener's private key.
pub(super) fn check_provider(config: &ServerConfig) -> Result<()> {
    let provider = config.crypto_provider();
    let allowed = Arc::ptr_eq(provider, &LISTENER_PROVIDER);
    #[cfg(any(test, feature = "test-utils"))]
    let allowed = allowed || Arc::ptr_eq(provider, &FIXTURE_PROVIDER);
    ensure!(
        allowed,
        "listener requires the Kasumi provider with X25519MLKEM768, 256-bit TLS 1.3 cipher suites and ML-DSA-65"
    );
    ensure!(
        config.max_early_data_size == 0
            && config.send_tls13_tickets == 0
            && !config.session_storage.can_cache()
            && !config.ticketer.enabled(),
        "listener requires session resumption and early data to be disabled"
    );
    Ok(())
}
