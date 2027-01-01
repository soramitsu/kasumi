//! One native data channel shared by the request-local clones of an open identity.
use anyhow::Result;
use kasumi_client::KasumiClientConfig;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use tokio::sync::OnceCell;
use tonic::transport::Channel;

#[derive(Default)]
pub(crate) struct DataChannel {
    current: Mutex<Option<Arc<Entry>>>,
    #[cfg(all(test, unix, feature = "reuse-data-channel"))]
    always_connect: bool,
}

// Neither the credential digest nor the transport belongs in Identity's Debug.
impl std::fmt::Debug for DataChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DataChannel")
    }
}

pub(crate) struct Entry {
    key: [u8; 32],
    channel: OnceCell<Channel>,
}

impl DataChannel {
    pub(crate) async fn connect(
        &self,
        profile_sha256: &str,
        config: &KasumiClientConfig,
        bearer: &str,
    ) -> Result<(Channel, Option<Arc<Entry>>)> {
        let dial = || {
            kasumi_transport::grpc_channel(
                &config.endpoint,
                &config.identity,
                &config.trusted_ca_pem,
                config.server_certificate_pins.clone(),
            )
        };
        // A fresh handshake per call remains the default. An open HTTP/2
        // connection can outlive the certificates checked at establishment.
        if !cfg!(feature = "reuse-data-channel") {
            return Ok((dial().await?, None));
        }
        #[cfg(all(test, unix, feature = "reuse-data-channel"))]
        if self.always_connect {
            return Ok((dial().await?, None));
        }
        let Some(key) = Self::key(profile_sha256, config, bearer)? else {
            return Ok((dial().await?, None));
        };
        let entry = self.select(key);
        let channel = entry.channel.get_or_try_init(dial).await?.clone();
        Ok((channel, Some(entry)))
    }

    fn key(
        profile_sha256: &str,
        config: &KasumiClientConfig,
        bearer: &str,
    ) -> Result<Option<[u8; 32]>> {
        // Use exactly the snapshot grpc_channel will use. A leaf pin alone
        // would accept a replaced private key or a different chain. Building
        // the transport's config validates the freshly loaded key and CA.
        let tls = kasumi_transport::peer_client_config(
            &config.identity,
            &config.trusted_ca_pem,
            config.server_certificate_pins.clone(),
        )?;
        let Some(identity) = tls.client_auth_cert_resolver.resolve(&[], &[]) else {
            return Ok(None);
        };
        if identity.keys_match().is_err() {
            // A provider unable to prove the match needs a fresh handshake.
            return Ok(None);
        }

        // The SDK hashes the exact profile bytes, including the native
        // endpoint, server pin, paths, principal, family and resource. All
        // remaining inputs are fixed-width digests of the files it names.
        let mut key = Sha256::new();
        key.update(profile_sha256);
        key.update(Sha256::digest(bearer));
        key.update(Sha256::digest(&config.trusted_ca_pem));
        for cert in &identity.cert {
            key.update(kasumi_transport::certificate_digest(cert));
        }
        Ok(Some(key.finalize().into()))
    }

    fn select(&self, key: [u8; 32]) -> Arc<Entry> {
        // Share initialization, never the RPC or authorization metadata.
        // A late handshake can only fill its own entry after a rotation.
        let mut current = self.current.lock().unwrap();
        if let Some(entry) = &*current
            && entry.key == key
        {
            return entry.clone();
        }
        let entry = Arc::new(Entry {
            key,
            channel: OnceCell::new(),
        });
        *current = Some(entry.clone());
        entry
    }

    pub(crate) fn discard(&self, failed: &Arc<Entry>) {
        let mut current = self.current.lock().unwrap();
        if current
            .as_ref()
            .is_some_and(|entry| Arc::ptr_eq(entry, failed))
        {
            *current = None;
        }
    }
}

#[cfg(all(test, unix, feature = "reuse-data-channel"))]
#[path = "data_channel_tests.rs"]
mod tests;
