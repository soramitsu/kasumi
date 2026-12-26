//! In-memory acceptance checks. No local profiles, stored keys or network.
use kasumi_transport::{
    ClientAuthentication, TlsIdentity, hybrid_provider, mcp_client_config, peer_client_config,
    server_config,
};
use rcgen::{BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair};
use rustls::{
    CipherSuite, ClientConfig, NamedGroup, ProtocolVersion, RootCertStore, ServerConfig,
    crypto::{CryptoProvider, aws_lc_rs},
    pki_types::ServerName,
};
use std::{collections::BTreeSet, sync::Arc};
use tokio_rustls::{TlsAcceptor, TlsConnector};

#[tokio::test]
async fn native_admin_and_mcp_require_hybrid_before_any_application_bytes() {
    let key = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
    let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let root = ca.self_signed(&key).unwrap();
    let ca_pem = root.pem();
    let trusted_ca_pem = ca_pem.as_bytes();
    let issuer = Issuer::new(ca, key);
    let leaf = |usage| {
        let mut params = CertificateParams::new(vec!["localhost".to_owned()]).unwrap();
        params.extended_key_usages = vec![usage];
        let key = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
        let cert = params.signed_by(&key, &issuer).unwrap();
        let identity =
            TlsIdentity::from_pem(cert.pem().as_bytes(), key.serialize_pem().as_bytes()).unwrap();
        (identity, cert, key)
    };
    let (server_id, server_cert, server_key) = leaf(ExtendedKeyUsagePurpose::ServerAuth);
    let (client_id, cert, key) = leaf(ExtendedKeyUsagePurpose::ClientAuth);
    let admitted = BTreeSet::from([client_id.certificate_pin()]);
    let pinned =
        |pin| peer_client_config(&client_id, trusted_ca_pem, BTreeSet::from([pin])).unwrap();
    // Give each negative client a valid, admitted identity and a trusted CA.
    // A failed negotiation must be attributable to the TLS policy.
    let probe = |provider: CryptoProvider| {
        let mut roots = RootCertStore::empty();
        roots.add(root.der().clone()).unwrap();
        let mut client = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_root_certificates(roots)
            .with_client_auth_cert(
                vec![cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .unwrap();
        client.alpn_protocols = vec![b"h2".to_vec()];
        client
    };
    let mcp = || mcp_client_config(trusted_ca_pem, None).unwrap();
    let oauth = server_config(&server_id, ClientAuthentication::OAuth).unwrap();
    let web = mcp();
    assert_eq!(web.alpn_protocols, [b"http/1.1".to_vec()]);
    check(&oauth, web, true).await;
    // A valid CA, DNS name and leaf pin must not allow a weaker server.
    let mut classical = hybrid_provider();
    classical.kx_groups = vec![aws_lc_rs::kx_group::X25519];
    let mut aes128 = hybrid_provider();
    aes128.cipher_suites = vec![aws_lc_rs::cipher_suite::TLS13_AES_128_GCM_SHA256];
    for provider in [classical.clone(), aes128.clone()] {
        let mut weak = ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![server_cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(server_key.serialize_der()).into(),
            )
            .unwrap();
        weak.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        let weak = Arc::new(weak);
        check(&weak, pinned(server_id.certificate_pin()), false).await;
        check(&weak, mcp(), false).await;
    }
    for authentication in [
        ClientAuthentication::Admitted {
            trusted_ca_pem,
            admitted: &admitted,
        },
        ClientAuthentication::Required { trusted_ca_pem },
        ClientAuthentication::OAuth,
    ] {
        let server = server_config(&server_id, authentication).unwrap();
        assert_eq!(server.send_tls13_tickets, 0);
        assert_eq!(server.max_early_data_size, 0);
        let client = pinned(server_id.certificate_pin());
        assert!(!client.enable_early_data);
        assert_eq!(client.alpn_protocols, [b"h2".to_vec()]);
        check(&server, client, true).await;
        check(&server, pinned([0; 32]), false).await;
        let mut signatures = hybrid_provider();
        // Keep the valid ML-DSA certificate chain, but advertise only
        // classical handshake signatures.
        let ecdsa = aws_lc_rs::default_provider()
            .signature_verification_algorithms
            .mapping
            .iter()
            .find(|(scheme, _)| *scheme == rustls::SignatureScheme::ECDSA_NISTP256_SHA256)
            .unwrap();
        signatures.signature_verification_algorithms.mapping = std::slice::from_ref(ecdsa);
        check(&server, probe(signatures), false).await;
        check(&server, probe(classical.clone()), false).await;
        check(&server, probe(aes128.clone()), false).await;
        for suite in [
            aws_lc_rs::cipher_suite::TLS13_AES_256_GCM_SHA384,
            aws_lc_rs::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        ] {
            let mut offered = hybrid_provider();
            offered.cipher_suites = vec![suite];
            check(&server, probe(offered), true).await;
        }
    }
}

async fn check(server: &Arc<ServerConfig>, client: ClientConfig, success: bool) {
    let (a, b) = tokio::io::duplex(64 * 1024);
    let expected_alpn = client.alpn_protocols[0].clone();
    let connector = TlsConnector::from(Arc::new(client));
    let acceptor = TlsAcceptor::from(server.clone());
    let name = ServerName::try_from("localhost").unwrap();
    let (connected, accepted) = tokio::join!(connector.connect(name, a), acceptor.accept(b));
    if !success {
        assert!(connected.is_err() && accepted.is_err());
        return;
    }
    let conn = accepted.unwrap();
    let peer = connected.unwrap();
    assert_eq!(
        peer.get_ref().1.alpn_protocol(),
        Some(expected_alpn.as_slice())
    );
    let tls = conn.get_ref().1;
    assert_eq!(tls.protocol_version(), Some(ProtocolVersion::TLSv1_3));
    assert_eq!(
        tls.negotiated_key_exchange_group().unwrap().name(),
        NamedGroup::X25519MLKEM768
    );
    assert!(matches!(
        tls.negotiated_cipher_suite().unwrap().suite(),
        CipherSuite::TLS13_AES_256_GCM_SHA384 | CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
    ));
}

#[test]
fn private_keys_leaf_and_trust_roots_are_ml_dsa_65_only() {
    let provider = hybrid_provider();
    assert_eq!(provider.signature_verification_algorithms.all.len(), 1);
    assert_eq!(
        provider
            .signature_verification_algorithms
            .supported_schemes(),
        vec![rustls::SignatureScheme::ML_DSA_65]
    );
    for alg in [
        &rcgen::PKCS_ECDSA_P256_SHA256,
        &rcgen::PKCS_ED25519,
        &rcgen::PKCS_ML_DSA_44,
        &rcgen::PKCS_ML_DSA_87,
        &rcgen::PKCS_ML_DSA_65,
    ] {
        let accepted = alg == &rcgen::PKCS_ML_DSA_65;
        let key = KeyPair::generate_for(alg).unwrap();
        let der = rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into();
        assert_eq!(
            provider.key_provider.load_private_key(der).is_ok(),
            accepted
        );
        let cert = CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let pem = cert.pem();
        let tls = TlsIdentity::from_pem(pem.as_bytes(), key.serialize_pem().as_bytes()).unwrap();
        assert_eq!(
            server_config(&tls, ClientAuthentication::OAuth).is_ok(),
            accepted
        );
        let seed = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
        let local = CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .self_signed(&seed)
            .unwrap();
        let local_id =
            TlsIdentity::from_pem(local.pem().as_bytes(), seed.serialize_pem().as_bytes()).unwrap();
        assert_eq!(
            peer_client_config(
                &local_id,
                pem.as_bytes(),
                BTreeSet::from([tls.certificate_pin()])
            )
            .is_ok(),
            accepted
        );
        assert_eq!(
            server_config(
                &local_id,
                ClientAuthentication::Required {
                    trusted_ca_pem: pem.as_bytes()
                }
            )
            .is_ok(),
            accepted
        );
    }
}
