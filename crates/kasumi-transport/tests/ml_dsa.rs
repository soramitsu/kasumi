//! ML-DSA-65 certificate issuance, enrollment and authority rotation.
use kasumi_transport::{
    CertificatePin, ClientAuthentication, TlsIdentity, admissible_client_pin, peer_client_config,
    server_config,
};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use rustls::{NamedGroup, pki_types::ServerName};
use std::{collections::BTreeSet, sync::Arc};

struct Authority {
    pem: String,
    issuer: Issuer<'static, KeyPair>,
}

struct Leaf {
    certificate: String,
    identity: TlsIdentity,
}

impl Authority {
    fn new(name: &str, algorithm: &'static rcgen::SignatureAlgorithm) -> Self {
        let mut parameters = CertificateParams::new(Vec::<String>::new()).unwrap();
        parameters.distinguished_name.push(DnType::CommonName, name);
        parameters.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        parameters.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        let key = KeyPair::generate_for(algorithm).unwrap();
        Self {
            pem: parameters.self_signed(&key).unwrap().pem(),
            issuer: Issuer::new(parameters, key),
        }
    }

    fn leaf(&self, usage: ExtendedKeyUsagePurpose) -> Leaf {
        self.issue(usage, self.issuer.key().algorithm())
    }

    fn issue(
        &self,
        usage: ExtendedKeyUsagePurpose,
        algorithm: &'static rcgen::SignatureAlgorithm,
    ) -> Leaf {
        let mut parameters = CertificateParams::new(vec!["localhost".into()]).unwrap();
        parameters.extended_key_usages = vec![usage];
        parameters.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        let key = KeyPair::generate_for(algorithm).unwrap();
        let certificate = parameters.signed_by(&key, &self.issuer).unwrap().pem();
        Leaf {
            identity: TlsIdentity::from_pem(certificate.as_bytes(), key.serialize_pem().as_bytes())
                .unwrap(),
            certificate,
        }
    }
}

/// One mutually authenticated handshake with a pinned server and an admitted
/// client. Both ends must finish it before either result counts.
async fn connect(
    trusted: &str,
    server: &Leaf,
    server_pin: CertificatePin,
    client: &Leaf,
    admitted: &BTreeSet<CertificatePin>,
) -> std::io::Result<()> {
    let server = server_config(
        &server.identity,
        ClientAuthentication::Admitted {
            trusted_ca_pem: trusted.as_bytes(),
            admitted,
        },
    )
    .unwrap();
    let client = peer_client_config(
        &client.identity,
        trusted.as_bytes(),
        BTreeSet::from([server_pin]),
    )
    .unwrap();
    let (client_stream, server_stream) = tokio::io::duplex(64 << 10);
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
    let acceptor = tokio_rustls::TlsAcceptor::from(server);
    let (connected, accepted) = tokio::join!(
        connector.connect(ServerName::try_from("localhost").unwrap(), client_stream),
        acceptor.accept(server_stream)
    );
    let (connected, accepted) = (connected?, accepted?);
    let ends: [&rustls::CommonState; 2] = [connected.get_ref().1, accepted.get_ref().1];
    for end in ends {
        let group = end.negotiated_key_exchange_group().unwrap();
        assert_eq!(group.name(), NamedGroup::X25519MLKEM768);
    }
    Ok(())
}

#[tokio::test]
async fn nodes_can_rotate_between_two_ml_dsa_65_authorities() {
    let old = Authority::new("old authority", &rcgen::PKCS_ML_DSA_65);
    let new = Authority::new("new authority", &rcgen::PKCS_ML_DSA_65);
    let both = format!("{}{}", old.pem, new.pem);
    let servers = [&old, &new].map(|ca| ca.leaf(ExtendedKeyUsagePurpose::ServerAuth));
    let clients = [&old, &new].map(|ca| ca.leaf(ExtendedKeyUsagePurpose::ClientAuth));
    // Enrollment derives the pin that the listener then admits.
    let admitted = clients
        .iter()
        .map(|leaf| admissible_client_pin(both.as_bytes(), leaf.certificate.as_bytes()).unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(admitted.len(), 2);
    for server in &servers {
        for client in &clients {
            let pin = server.identity.certificate_pin();
            connect(&both, server, pin, client, &admitted)
                .await
                .unwrap();
        }
    }
    // Afterwards the bundle names only the new authority. A leaf of the
    // retired authority is refused in either role, though it is still pinned.
    let ([old_server, server], [old_client, client]) = (&servers, &clients);
    let pin = server.identity.certificate_pin();
    let old_pin = old_server.identity.certificate_pin();
    let trusted = &new.pem;
    connect(trusted, server, pin, client, &admitted)
        .await
        .unwrap();
    let refused = connect(trusted, old_server, old_pin, client, &admitted).await;
    assert!(refused.is_err());
    let refused = connect(trusted, server, pin, old_client, &admitted).await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn ml_dsa_certificates_keep_every_identity_check() {
    let authority = Authority::new("installation", &rcgen::PKCS_ML_DSA_65);
    // The same name as the trusted authority, so only the signature differs.
    let impostor = Authority::new("installation", &rcgen::PKCS_ML_DSA_65);
    let server = authority.leaf(ExtendedKeyUsagePurpose::ServerAuth);
    let client = authority.leaf(ExtendedKeyUsagePurpose::ClientAuth);
    let forged = impostor.leaf(ExtendedKeyUsagePurpose::ClientAuth);
    let forged_server = impostor.leaf(ExtendedKeyUsagePurpose::ServerAuth);
    let unlisted = authority.leaf(ExtendedKeyUsagePurpose::ClientAuth);
    let trusted = &authority.pem;
    let pin = server.identity.certificate_pin();
    let admitted = BTreeSet::from([
        client.identity.certificate_pin(),
        forged.identity.certificate_pin(),
    ]);
    connect(trusted, &server, pin, &client, &admitted)
        .await
        .unwrap();
    for refused in [&forged, &unlisted] {
        let result = connect(trusted, &server, pin, refused, &admitted).await;
        assert!(result.is_err());
    }
    let other_pin = forged_server.identity.certificate_pin();
    for (server, pin) in [(&server, other_pin), (&forged_server, other_pin)] {
        let result = connect(trusted, server, pin, &client, &admitted).await;
        assert!(result.is_err());
    }
    let refused = admissible_client_pin(trusted.as_bytes(), forged.certificate.as_bytes());
    assert!(refused.is_err());
}

#[test]
fn a_classical_key_or_issuer_is_refused_even_during_rotation() {
    let old = Authority::new("old authority", &rcgen::PKCS_ECDSA_P256_SHA256);
    let new = Authority::new("new authority", &rcgen::PKCS_ML_DSA_65);
    let trusted_ca_pem = new.pem.as_bytes();
    let server = new.leaf(ExtendedKeyUsagePurpose::ServerAuth);
    let client = new.leaf(ExtendedKeyUsagePurpose::ClientAuth);
    let pins = BTreeSet::from([server.identity.certificate_pin()]);
    for bundle in [
        format!("{}{}", old.pem, new.pem),
        format!("{}{}", new.pem, old.pem),
    ] {
        let trusted_ca_pem = bundle.as_bytes();
        assert!(admissible_client_pin(trusted_ca_pem, client.certificate.as_bytes()).is_err());
        assert!(peer_client_config(&client.identity, trusted_ca_pem, pins.clone()).is_err());
        assert!(kasumi_transport::mcp_client_config(trusted_ca_pem, None).is_err());
        assert!(
            server_config(
                &server.identity,
                ClientAuthentication::Required { trusted_ca_pem }
            )
            .is_err()
        );
    }
    for (issuer, algorithm) in [
        (&old, &rcgen::PKCS_ECDSA_P256_SHA256),
        (&old, &rcgen::PKCS_ML_DSA_65),
        (&new, &rcgen::PKCS_ECDSA_P256_SHA256),
    ] {
        let leaf = issuer.issue(ExtendedKeyUsagePurpose::ClientAuth, algorithm);
        assert!(admissible_client_pin(trusted_ca_pem, leaf.certificate.as_bytes()).is_err());
        assert!(peer_client_config(&leaf.identity, trusted_ca_pem, pins.clone()).is_err());
        assert!(kasumi_transport::mcp_client_config(trusted_ca_pem, Some(&leaf.identity)).is_err());
        let leaf = issuer.issue(ExtendedKeyUsagePurpose::ServerAuth, algorithm);
        assert!(server_config(&leaf.identity, ClientAuthentication::OAuth).is_err());
    }
}
