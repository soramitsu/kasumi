use super::*;
use crate::runtime_memory::RuntimeStorage;

async fn upgrade(configuration: &Path, storage: &RuntimeStorage) -> Result<serde_json::Value> {
    certificates_with_storage(configuration, storage.clone(), Mode::Upgrade).await
}

// Build the pre-split layout, including an administrator in default.json,
// a single shared application + administrator + Control certificate, and
// unbound families. Use only private files created in this temporary fixture.
async fn legacy(configuration: &Path, storage: &RuntimeStorage, split: bool) -> Result<()> {
    let mut config = RuntimeConfig::load(configuration)?;
    let root = installation_root(&config)?.to_owned();
    let profiles = root.join("profiles");
    let mut params = parameters("Kasumi local installation CA", 3650)?;
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    let ca_key = rcgen::KeyPair::generate()?;
    let ca = params.self_signed(&ca_key)?;
    private_files::replace(&root.join("tls/ca.pem"), ca.pem().as_bytes())?;
    private_files::replace(
        &root.join("operator/ca-key.pem"),
        ca_key.serialize_pem().as_bytes(),
    )?;
    let issuer = rcgen::Issuer::from_ca_cert_pem(&ca.pem(), ca_key)?;
    let write_pair = |name: &str, client: bool| -> Result<TlsFiles> {
        let mut params = parameters(name, 365)?;
        params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![if client {
            rcgen::ExtendedKeyUsagePurpose::ClientAuth
        } else {
            rcgen::ExtendedKeyUsagePurpose::ServerAuth
        }];
        let key = rcgen::KeyPair::generate()?;
        let cert = params.signed_by(&key, &issuer)?;
        let directory = if client {
            profiles.clone()
        } else {
            root.join("tls")
        };
        let files = identity_files(&directory, name);
        private_files::replace(&files.certificate, cert.pem().as_bytes())?;
        private_files::replace(&files.private_key, key.serialize_pem().as_bytes())?;
        Ok(files)
    };
    for name in LISTENERS {
        write_pair(name, false)?;
    }
    let mut pins = crate::client_pins::ClientPins::default();
    for name in GENERATED_CLIENT_IDENTITIES {
        if split || name == "client" {
            pins.enroll(write_pair(name, true)?.load()?.certificate_pin(), name)?;
        } else {
            let files = identity_files(&profiles, name);
            std::fs::remove_file(files.certificate)?;
            std::fs::remove_file(files.private_key)?;
        }
    }
    pins.store(&root.join("tls/client-pins.json"))?;
    config.auth.require_certificate_binding = split;
    if !split {
        config.native.client_certificate_pins = None;
        config.admin.client_certificate_pins = None;
    }
    private_files::replace(configuration, &serde_json::to_vec_pretty(&config)?)?;
    let mut owner = OperatorState::open(&config, storage.clone()).await?;
    let originals = installed_profiles(&profiles)?
        .into_iter()
        .map(|(path, profile)| {
            (
                path.file_stem().unwrap().to_str().unwrap().to_owned(),
                profile,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let routes = if split {
        [
            ("control", "control"),
            ("default", "default"),
            ("operator", "operator"),
            ("mcp", "mcp"),
        ]
    } else {
        for stem in ["operator", "mcp"] {
            for ext in ["json", "token"] {
                std::fs::remove_file(profiles.join(format!("{stem}.{ext}")))?;
            }
        }
        [
            ("control", "control"),
            ("default", "operator"),
            ("data", "default"),
            ("admin", "operator"),
        ]
    };
    for (name, original) in routes {
        let mut profile = originals[original].clone();
        let mut spec = owner.credentials.status(profile.family_id)?.specification;
        if !split {
            profile.identity = identity_files(&profiles, "client").into();
            if name == "default" {
                spec.scopes = all_actions();
            }
            if name == "admin" {
                spec.scopes = BTreeSet::from([Action::Admin]);
            }
        }
        let pin = TlsFiles::from(profile.identity.clone())
            .load()?
            .certificate_pin();
        spec.client_certificate_sha256 =
            (split && spec.audience.is_native()).then(|| hex::encode(pin));
        spec.family_id = Uuid::new_v4();
        let token = owner.credentials.create(spec, "legacy fixture")?;
        profile.family_id = token.family_id;
        profile.bearer_file = profiles.join(format!("{name}.token"));
        profile.native_certificate_pin = hex::encode(config.native.tls.load()?.certificate_pin());
        for member in profile.administrative_members.values_mut() {
            member.certificate_pins =
                BTreeSet::from([hex::encode(config.admin.tls.load()?.certificate_pin())]);
        }
        private_files::replace(&profile.bearer_file, token.token.as_bytes())?;
        private_files::replace(
            &profiles.join(format!("{name}.json")),
            &serde_json::to_vec_pretty(&profile)?,
        )?;
    }
    owner.finish(Ok(())).await
}

#[test]
fn tls_upgrade_resumes_each_ca_boundary_and_preserves_legacy_families() -> Result<()> {
    crate::standalone::ownership_tests::run_large_fixture("legacy TLS upgrade", || async {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let (installation, storage) = crate::runtime_storage_fixtures::initialize_standalone(
            &directory.path().join("kasumi"),
            "tenant",
        )
        .await?;
        let configuration = installation.configuration;
        legacy(&configuration, &storage, false).await?;
        let config = RuntimeConfig::load(&configuration)?;
        let root = installation_root(&config)?.to_owned();
        let profiles = root.join("profiles");
        let previous = installed_profiles(&profiles)?;
        let pending = kasumi_types::RenewCredential {
            family_id: previous[0].1.family_id,
            renewal_id: Uuid::new_v4(),
        };
        let renewal = previous[0].0.with_extension("renewal.json");
        private_files::create(&renewal, &serde_json::to_vec(&pending)?)?;
        let mut tokens = BTreeMap::new();
        for (_, profile) in &previous {
            tokens.insert(profile.family_id, profile.bearer()?);
        }
        assert!(config.native.load().is_err());
        assert!(
            rotate_certificates_with_storage(&configuration, storage.clone())
                .await
                .is_err()
        );
        assert!(!rotation_fenced(&configuration, &storage).await?);
        // An unbound watcher's renewal journal and token still belong to it.
        let watcher = private_files::ExclusiveLock::acquire(
            &previous[0].1.bearer_file.with_extension("watch.lock"),
        )?;
        let before = private_files::read(&root.join("tls/ca.pem"), 1 << 20)?;
        assert!(upgrade(&configuration, &storage).await.is_err());
        assert!(!rotation_fenced(&configuration, &storage).await?);
        assert_eq!(
            private_files::read(&root.join("tls/ca.pem"), 1 << 20)?.as_slice(),
            before.as_slice()
        );
        drop(watcher);
        // Each replay revisits the journal. After the key was published the
        // certificate is the next boundary, with no regenerated key.
        for (index, expected) in [(1, "journal"), (2, "upgrade-intent"), (3, "upgrade-key")] {
            interruption::plan(&root, Some(index));
            let error = upgrade(&configuration, &storage).await.unwrap_err();
            assert!(
                format!("{error:#}").contains("injected interruption"),
                "{error:#}"
            );
            assert_eq!(interruption::finish(&root).last(), Some(&expected));
            assert!(rotation_fenced(&configuration, &storage).await?);
            assert!(
                rotate_certificates_with_storage(&configuration, storage.clone())
                    .await
                    .is_err()
            );
        }
        let key = root.join("operator/ca-key.pem");
        let installed = private_files::read(&key, 1 << 20)?;
        assert!(Issuer::load(&root).is_err());
        // A different valid key cannot recover a journaled root.
        private_files::replace(&key, generate_ca()?.1.serialize_pem().as_bytes())?;
        assert!(upgrade(&configuration, &storage).await.is_err());
        assert!(rotation_fenced(&configuration, &storage).await?);
        private_files::replace(&key, &installed)?;
        interruption::plan(&root, Some(2));
        assert!(upgrade(&configuration, &storage).await.is_err());
        assert_eq!(
            interruption::finish(&root).last(),
            Some(&"upgrade-certificate")
        );
        let ca = Issuer::load(&root)?.certificate;
        let report = upgrade(&configuration, &storage).await?;
        assert_eq!(report, upgrade(&configuration, &storage).await?);
        assert_eq!(Issuer::load(&root)?.certificate, ca);
        assert!(!rotation_fenced(&configuration, &storage).await?);
        let config = RuntimeConfig::load(&configuration)?;
        config.admin.load()?;
        config.native.load()?;
        assert!(!config.auth.require_certificate_binding);
        assert!(config.native.client_certificate_pins.is_none());
        assert!(!profiles.join("operator.json").exists());
        assert_eq!(
            private_files::read(&renewal, 4096)?.as_slice(),
            serde_json::to_vec(&pending)?
        );
        assert_eq!(report["client_identities"].as_object().unwrap().len(), 3);
        let mut seen = BTreeSet::new();
        for (path, before) in previous {
            let after = ClientProfile::load(&path)?;
            assert_eq!(after.family_id, before.family_id);
            assert_eq!(after.principal, before.principal);
            assert_eq!(after.tenant, before.tenant);
            assert_eq!(after.resource, before.resource);
            assert!(*after.bearer()? == *tokens[&after.family_id]);
            assert_eq!(
                after.native_certificate_pin,
                report["native_certificate_pin"]
            );
            let name = match path.file_stem().unwrap().to_str().unwrap() {
                "control" => "control-client",
                "data" => "client",
                _ => "operator-client",
            };
            assert_eq!(
                serde_json::to_value(&after.identity)?,
                report["client_identities"][name]
            );
            let identity = TlsFiles::from(after.identity).load()?;
            kasumi_transport::server_config(
                &identity,
                kasumi_transport::ClientAuthentication::OAuth,
            )?;
            seen.insert(identity.certificate_pin());
        }
        assert_eq!(seen.len(), 3);
        rotate_certificates_with_storage(&configuration, storage.clone()).await?;
        assert!(
            upgrade(&configuration, &storage).await.is_err(),
            "cannot replay a stale receipt"
        );
        Ok(())
    })
}

#[test]
fn tls_upgrade_rejects_foreign_material_before_journaling_and_rebinds_split_profiles() -> Result<()>
{
    crate::standalone::ownership_tests::run_large_fixture("split TLS upgrade", || async {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let (installation, storage) = crate::runtime_storage_fixtures::initialize_standalone(
            &directory.path().join("kasumi"),
            "tenant",
        )
        .await?;
        let configuration = installation.configuration;
        assert!(
            upgrade(&configuration, &storage).await.is_err(),
            "already ML-DSA"
        );
        legacy(&configuration, &storage, true).await?;
        let config = RuntimeConfig::load(&configuration)?;
        let root = installation_root(&config)?.to_owned();
        let ca = root.join("tls/ca.pem");
        let before = private_files::read(&ca, 1 << 20)?;
        let key = root.join("operator/ca-key.pem");
        let original = private_files::read(&key, 1 << 20)?;
        private_files::replace(&key, rcgen::KeyPair::generate()?.serialize_pem().as_bytes())?;
        assert!(upgrade(&configuration, &storage).await.is_err());
        private_files::replace(&key, &original)?;
        let path = root.join("profiles/operator.json");
        let operator = ClientProfile::load(&path)?;
        let mut foreign = operator.clone();
        foreign.identity = identity_files(&root, "external").into();
        private_files::replace(&path, &serde_json::to_vec_pretty(&foreign)?)?;
        assert!(upgrade(&configuration, &storage).await.is_err());
        private_files::replace(&path, b"invalid")?;
        assert!(upgrade(&configuration, &storage).await.is_err());
        assert!(!rotation_fenced(&configuration, &storage).await?);
        assert_eq!(
            private_files::read(&ca, 1 << 20)?.as_slice(),
            before.as_slice()
        );
        private_files::replace(&path, &serde_json::to_vec_pretty(&operator)?)?;
        let old = operator.bearer()?;
        upgrade(&configuration, &storage).await?;
        assert_complete(&configuration)?;
        let current = ClientProfile::load(&path)?;
        assert_eq!(current.family_id, operator.family_id);
        assert!(*current.bearer()? != *old);
        let mut owner = OperatorState::open(&RuntimeConfig::load(&configuration)?, storage).await?;
        assert_eq!(
            owner
                .credentials
                .status(current.family_id)?
                .specification
                .certificate_binding(),
            Some(TlsFiles::from(current.identity).load()?.certificate_pin())
        );
        owner.finish(Ok(())).await
    })
}
