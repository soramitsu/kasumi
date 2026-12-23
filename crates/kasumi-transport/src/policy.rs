//! TLS policy shared by listeners, peer connections and external HTTPS.
use anyhow::{Result, ensure};
use rustls::{
    ServerConfig,
    crypto::{CryptoProvider, aws_lc_rs},
};
use std::sync::{Arc, LazyLock};

/// Use an explicit provider even when an embedding application installed its own.
/// Offering a classical group alongside the hybrid would allow a peer to select it.
pub fn tls_provider() -> Arc<CryptoProvider> {
    static PROVIDER: LazyLock<Arc<CryptoProvider>> = LazyLock::new(|| {
        Arc::new(CryptoProvider {
            kx_groups: vec![aws_lc_rs::kx_group::X25519MLKEM768],
            cipher_suites: vec![
                aws_lc_rs::cipher_suite::TLS13_AES_256_GCM_SHA384,
                aws_lc_rs::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
            ],
            ..aws_lc_rs::default_provider()
        })
    });
    PROVIDER.clone()
}

// Callers can supply raw rustls configs to the listener or to replace().
// Reject a provider that permits any fallback before starting a handshake.
pub(super) fn check_provider(config: &ServerConfig) -> Result<()> {
    let provider = config.crypto_provider();
    let required = tls_provider();
    if Arc::ptr_eq(provider, &required) {
        return Ok(());
    }
    ensure!(
        matches!(provider.kx_groups.as_slice(), [group] if group.name() == rustls::NamedGroup::X25519MLKEM768)
            && provider.cipher_suites.iter().all(|suite| required
                .cipher_suites
                .iter()
                .any(|allowed| allowed.suite() == suite.suite())),
        "listener requires X25519MLKEM768 and 256-bit TLS 1.3 cipher suites"
    );
    Ok(())
}
