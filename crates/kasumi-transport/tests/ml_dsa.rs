//! ML-DSA certificates (FIPS 204, RFC 9881) under the shared TLS policy.
//!
//! Kasumi does not issue these certificates. An installation can move to an
//! authority that does, one node at a time, while its trust bundle names both
//! authorities. These tests hold that path open.
use aws_lc_rs::{
    encoding::AsDer,
    signature::{KeyPair as _, ML_DSA_65_SIGNING, PqdsaKeyPair},
};
use base64::{Engine, engine::general_purpose::STANDARD};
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

/// `SEQUENCE { OBJECT IDENTIFIER 2.16.840.1.101.3.4.3.18 }`, without the
/// parameters field, as RFC 9881 section 2 requires.
const ML_DSA_65: [u8; 13] = [
    0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12,
];

fn pem(label: &str, der: &[u8]) -> String {
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        STANDARD.encode(der)
    )
}

fn element(tag: u8, content: &[u8]) -> Vec<u8> {
    let length = content.len().to_be_bytes();
    let mut der = vec![tag];
    if content.len() < 0x80 {
        der.push(content.len() as u8);
    } else {
        let length = &length[length.iter().position(|byte| *byte != 0).unwrap()..];
        der.push(0x80 | length.len() as u8);
        der.extend(length);
    }
    der.extend(content);
    der
}

/// The content of the first DER element and everything that follows it.
fn open(der: &[u8]) -> (&[u8], &[u8]) {
    let (length, start) = match der[1] {
        short @ 0..0x80 => (short as usize, 2),
        long => {
            let end = 2 + (long & 0x7f) as usize;
            let length = der[2..end]
                .iter()
                .fold(0, |total, byte| total << 8 | *byte as usize);
            (length, end)
        }
    };
    der[start..].split_at(length)
}

/// rcgen's stable features cannot name ML-DSA. Take the names, validity and
/// extensions it encoded, and put this key and signature in place of its own.
fn reissue(template: &[u8], subject: &PqdsaKeyPair, issuer: &PqdsaKeyPair) -> Vec<u8> {
    let (mut rest, _) = open(open(template).0);
    let mut tbs = Vec::new();
    for field in 0.. {
        if rest.is_empty() {
            break;
        }
        let after = open(rest).1;
        let encoded = &rest[..rest.len() - after.len()];
        match field {
            2 => tbs.extend(ML_DSA_65),
            6 => tbs.extend(subject.public_key().as_der().unwrap().as_ref()),
            _ => tbs.extend(encoded),
        }
        rest = after;
    }
    let mut certificate = element(0x30, &tbs);
    let mut signature = vec![0; 1 + ML_DSA_65_SIGNING.signature_len()];
    issuer.sign(&certificate, &mut signature[1..]).unwrap();
    certificate.extend(ML_DSA_65);
    certificate.extend(element(0x03, &signature));
    element(0x30, &certificate)
}

struct Authority {
    pem: String,
    issuer: Issuer<'static, KeyPair>,
    ml_dsa: Option<PqdsaKeyPair>,
}

struct Leaf {
    certificate: String,
    identity: TlsIdentity,
}

impl Authority {
    fn new(name: &str, ml_dsa: bool) -> Self {
        let mut parameters = CertificateParams::new(Vec::<String>::new()).unwrap();
        parameters.distinguished_name.push(DnType::CommonName, name);
        parameters.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        parameters.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        let key = KeyPair::generate().unwrap();
        let certificate = parameters.self_signed(&key).unwrap();
        let ml_dsa = ml_dsa.then(|| PqdsaKeyPair::generate(&ML_DSA_65_SIGNING).unwrap());
        Self {
            pem: match &ml_dsa {
                Some(key) => pem("CERTIFICATE", &reissue(certificate.der(), key, key)),
                None => certificate.pem(),
            },
            issuer: Issuer::new(parameters, key),
            ml_dsa,
        }
    }

    fn leaf(&self, usage: ExtendedKeyUsagePurpose) -> Leaf {
        let mut parameters = CertificateParams::new(vec!["localhost".into()]).unwrap();
        parameters.extended_key_usages = vec![usage];
        parameters.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        let key = KeyPair::generate().unwrap();
        let certificate = parameters.signed_by(&key, &self.issuer).unwrap();
        let (certificate, key) = match &self.ml_dsa {
            Some(issuer) => {
                let key = PqdsaKeyPair::generate(&ML_DSA_65_SIGNING).unwrap();
                let certificate = reissue(certificate.der(), &key, issuer);
                let key = key.to_pkcs8v1().unwrap();
                (
                    pem("CERTIFICATE", &certificate),
                    pem("PRIVATE KEY", key.as_ref()),
                )
            }
            None => (certificate.pem(), key.serialize_pem()),
        };
        Leaf {
            identity: TlsIdentity::from_pem(certificate.as_bytes(), key.as_bytes()).unwrap(),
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
async fn nodes_can_move_one_at_a_time_from_ecdsa_to_ml_dsa_certificates() {
    let ecdsa = Authority::new("ecdsa authority", false);
    let ml_dsa = Authority::new("ml-dsa authority", true);
    let both = format!("{}{}", ecdsa.pem, ml_dsa.pem);
    let servers = [&ecdsa, &ml_dsa].map(|ca| ca.leaf(ExtendedKeyUsagePurpose::ServerAuth));
    let clients = [&ecdsa, &ml_dsa].map(|ca| ca.leaf(ExtendedKeyUsagePurpose::ClientAuth));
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
    // Afterwards the bundle names only the ML-DSA authority. A leaf of the
    // retired authority is refused in either role, though it is still pinned.
    let ([old_server, server], [old_client, client]) = (&servers, &clients);
    let pin = server.identity.certificate_pin();
    let old_pin = old_server.identity.certificate_pin();
    let trusted = &ml_dsa.pem;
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
    let authority = Authority::new("installation", true);
    // The same name as the trusted authority, so only the signature differs.
    let impostor = Authority::new("installation", true);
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
