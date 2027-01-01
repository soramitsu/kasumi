//! One-time, stopped upgrade of the generated ECDSA installation.
//!
//! Only the public replacement certificate is journaled. The private key is
//! published directly to its operator-only path, then the certificate follows.
//! A crash between them is identifiable by matching the installed key against
//! the journaled certificate. No classical key ever enters the TLS provider.
use super::*;
use rcgen::PublicKeyData;
use sha2::{Digest, Sha256};

const COMPLETED: &[u8] = b"tls-upgrade-completed";
const CA: &str = "tls/ca.pem";
const KEY: &str = "operator/ca-key.pem";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    old_ca_sha256: String,
    certificate: String,
    profiles: BTreeMap<String, Route>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    family: Uuid,
    from: String,
    to: String,
}

fn filename(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|value| value.to_str())
        .context("invalid installed profile filename")
}

// Normal rotation also accepts externally managed profiles. Replacing the
// installation root cannot leave an external identity or unreadable profile
// behind. The only other JSON files here are credential renewal journals.
fn profiles(root: &Path) -> Result<Vec<(PathBuf, ClientProfile)>> {
    let directory = root.join("profiles");
    private_files::check_directory(&directory)?;
    let mut result = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        private_files::file_identity(&path)?;
        let name = filename(&path)?;
        if name.ends_with(".renewal.json")
            || name
                .strip_suffix(".json")
                .and_then(|name| name.rsplit_once(".renewal.before-recovery-"))
                .is_some_and(|(_, id)| Uuid::parse_str(id).is_ok())
        {
            let _: kasumi_types::RenewCredential =
                serde_json::from_slice(&private_files::read(&path, 4096)?)?;
            continue;
        }
        let profile = ClientProfile::load(&path)?;
        ensure!(
            profile.server_ca == root.join(CA)
                && profile.bearer_file == path.with_extension("token")
                && profile.administrative_members.len() == 1
                && profile.administrative_members.contains_key(&1),
            "upgrade requires locally generated profiles"
        );
        private_files::file_identity(&profile.bearer_file)?;
        result.push((path, profile));
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(result)
}

// The daemon lock does not exclude a watcher that is waiting for the
// server to come back. Hold every local watch lock across the entire upgrade,
// including legacy families whose unbound bearer will never be rewritten.
pub(super) fn lock_watchers(
    root: &Path,
) -> Result<BTreeMap<PathBuf, private_files::ExclusiveLock>> {
    profiles(root)?
        .into_iter()
        .map(|(_, profile)| {
            let path = profile.bearer_file.with_extension("watch.lock");
            let lock = private_files::ExclusiveLock::acquire(&path)?;
            Ok((path, lock))
        })
        .collect()
}

impl Plan {
    pub(super) fn reserve(&self) -> usize {
        if self.certificate.is_empty() {
            16 << 10
        } else {
            0
        }
    }

    pub(super) fn names(&self) -> BTreeSet<String> {
        self.profiles.values().map(|r| r.to.clone()).collect()
    }

    pub(super) fn route(&self, path: &Path) -> Result<(&String, &String)> {
        let route = self
            .profiles
            .get(filename(path)?)
            .context("unknown upgrade profile")?;
        Ok((&route.from, &route.to))
    }

    pub(super) fn check_profiles(
        &self,
        root: &Path,
        old: &BTreeMap<String, TlsFiles>,
        new: &BTreeMap<String, TlsFiles>,
    ) -> Result<Vec<(PathBuf, ClientProfile)>> {
        let installed = profiles(root)?;
        ensure!(
            installed.len() == self.profiles.len(),
            "upgrade profile inventory changed"
        );
        for (path, profile) in &installed {
            let route = self
                .profiles
                .get(filename(path)?)
                .context("unknown upgrade profile")?;
            let identity = TlsFiles::from(profile.identity.clone());
            ensure!(
                route.family == profile.family_id
                    && (old.get(&route.from) == Some(&identity)
                        || new.get(&route.to) == Some(&identity)),
                "upgrade profile family or identity changed"
            );
        }
        Ok(installed)
    }
}

fn legacy_pair(certificate: &[u8], key: &[u8]) -> Result<rcgen::KeyPair> {
    let signer = rcgen::KeyPair::from_pem_and_sign_algo(
        std::str::from_utf8(key)?,
        &rcgen::PKCS_ECDSA_P256_SHA256,
    )
    .context("upgrade requires a legacy ECDSA P-256 installation")?;
    let public: [u8; 32] = Sha256::digest(signer.subject_public_key_info()).into();
    ensure!(
        kasumi_transport::TlsIdentity::from_pem(certificate, key)?.public_key_pin()? == public,
        "legacy certificate and key do not match"
    );
    Ok(signer)
}

fn check_legacy_files(files: &TlsFiles) -> Result<()> {
    private_files::file_identity(&files.certificate)?;
    private_files::file_identity(&files.private_key)?;
    legacy_pair(
        &private_files::read(&files.certificate, 1 << 20)?,
        &private_files::read(&files.private_key, 1 << 20)?,
    )?;
    Ok(())
}

pub(super) fn plan(
    root: &Path,
    config: &RuntimeConfig,
    clients: &BTreeMap<String, TlsFiles>,
    credentials: &LocalCredentials,
) -> Result<Plan> {
    ensure!(
        config.native.client_ca == root.join(CA) && config.admin.client_ca == root.join(CA),
        "upgrade requires the generated installation CA"
    );
    private_files::check_directory(&root.join("operator"))?;
    private_files::check_directory(&root.join("tls"))?;
    private_files::file_identity(&root.join(KEY))?;
    private_files::file_identity(&root.join(CA))?;
    let certificate = private_files::read(&root.join(CA), 1 << 20)?;
    let key = private_files::read(&root.join(KEY), 1 << 20)?;
    let signer = legacy_pair(&certificate, &key)?;
    let issuer = rcgen::Issuer::from_ca_cert_pem(std::str::from_utf8(&certificate)?, signer)?;
    ensure!(
        issuer
            .key_usages()
            .contains(&rcgen::KeyUsagePurpose::KeyCertSign),
        "legacy installation certificate is not an issuer"
    );
    let tls = root.join("tls");
    for (name, files) in [
        ("native", &config.native.tls),
        ("admin", &config.admin.tls),
        ("mcp", &config.mcp.tls),
    ] {
        let directory = files
            .certificate
            .parent()
            .context("listener directory missing")?;
        ensure!(
            (directory == tls || is_generation_directory(directory, &tls))
                && *files == identity_files(directory, name),
            "upgrade requires generated listener identities"
        );
        check_legacy_files(files)?;
    }
    for (name, files) in clients {
        ensure!(
            GENERATED_CLIENT_IDENTITIES.contains(&name.as_str()),
            "unknown generated client"
        );
        check_legacy_files(files)?;
    }
    let mut routes = BTreeMap::new();
    for (path, profile) in profiles(root)? {
        let identity = TlsFiles::from(profile.identity);
        let from = clients
            .iter()
            .find_map(|(name, files)| (files == &identity).then_some(name))
            .context("upgrade cannot replace an external client identity")?;
        let status = credentials.status(profile.family_id)?;
        let spec = status.specification;
        spec.validate()?;
        if status.revoked_at_ms.is_none() && spec.audience.is_native() {
            if let Some(binding) = spec.certificate_binding() {
                ensure!(
                    identity.load()?.certificate_pin() == binding,
                    "native profile differs from its enrolled certificate"
                );
            } else {
                ensure!(
                    !config.auth.require_certificate_binding,
                    "native family lacks a required certificate binding"
                );
            }
        }
        ensure!(
            spec.family_id == profile.family_id
                && spec.principal == profile.principal
                && spec.tenant == profile.tenant
                && spec.resource == profile.resource,
            "upgrade profile does not identify its registered family"
        );
        // Legacy profiles shared one client key. Separate their current roles
        // using the registered family, never a filename or principal convention.
        let to = match spec.resource {
            CredentialResource::Control { .. } => "control-client",
            CredentialResource::Database { .. } if spec.scopes.contains(&Action::Admin) => {
                "operator-client"
            }
            CredentialResource::Database { .. } => "client",
            _ => anyhow::bail!("unsupported standalone credential resource"),
        };
        ensure!(
            (from == "client" || from == to)
                && (filename(&path)? != "control.json" || to == "control-client")
                && (filename(&path)? != "default.json" || to != "control-client"),
            "inconsistent installed client role"
        );
        routes.insert(
            filename(&path)?.to_owned(),
            Route {
                family: profile.family_id,
                from: from.clone(),
                to: to.to_owned(),
            },
        );
    }
    ensure!(
        routes.contains_key("default.json") && routes.contains_key("control.json"),
        "missing standalone bootstrap profiles"
    );
    Ok(Plan {
        old_ca_sha256: hex::encode(Sha256::digest(&certificate)),
        certificate: String::new(),
        profiles: routes,
    })
}

/// A crash before the new key is durable may leave the old complete pair.
/// In that one case a new attempt may choose a fresh public certificate, but
/// never once a generation exists. A foreign key or certificate fails closed.
pub(super) fn install_ca(root: &Path, journal: &mut Journal, store: &TenantStore) -> Result<()> {
    let plan = journal.upgrade.as_ref().context("upgrade plan missing")?;
    let certificate = root.join(CA);
    let key = root.join(KEY);
    private_files::file_identity(&certificate)?;
    private_files::file_identity(&key)?;
    let current = private_files::read(&certificate, 1 << 20)?;
    if current.as_slice() == plan.certificate.as_bytes() {
        Issuer::load(root)?;
        private_files::sync_parent(&key)?;
        private_files::sync_parent(&certificate)?;
        return Ok(());
    }
    ensure!(
        hex::encode(Sha256::digest(&current)) == plan.old_ca_sha256
            && !root
                .join("tls")
                .join(generation_name(journal.generation))
                .try_exists()?,
        "installation CA changed during upgrade"
    );
    let installed = private_files::read(&key, 1 << 20)?;
    if plan.certificate.is_empty()
        || validate_pair(plan.certificate.as_bytes(), &installed).is_err()
    {
        legacy_pair(&current, &installed)?;
        let (ca, signing_key) = generate_ca()?;
        let secret = zeroize::Zeroizing::new(signing_key.serialize_pem());
        let pem = ca.pem();
        validate_pair(pem.as_bytes(), secret.as_bytes())?;
        journal
            .upgrade
            .as_mut()
            .context("upgrade plan missing")?
            .certificate = pem;
        journal.save(store)?;
        boundary(root, "upgrade-intent")?;
        private_files::replace(&key, secret.as_bytes())?;
        boundary(root, "upgrade-key")?;
    } else {
        private_files::sync_parent(&key)?;
    }
    let plan = journal.upgrade.as_ref().context("upgrade plan missing")?;
    private_files::replace(&certificate, plan.certificate.as_bytes())?;
    boundary(root, "upgrade-certificate")?;
    Ok(())
}

// Commit the result and clear the fence in one encrypted batch. A lost CLI
// response can be replayed only while the exact installation is still active.
fn fingerprint(root: &Path, config: &RuntimeConfig) -> Result<String> {
    let mut hash = Sha256::new();
    let ca = Issuer::load(root)?.certificate;
    ensure!(
        config.native.client_ca == root.join(CA) && config.admin.client_ca == root.join(CA),
        "upgraded listener CA changed"
    );
    hash.update(&ca);
    for files in [&config.mcp.tls, &config.native.tls, &config.admin.tls] {
        let identity = files.load()?;
        kasumi_transport::server_config(&identity, kasumi_transport::ClientAuthentication::OAuth)?;
        hash.update(identity.certificate_pin());
    }
    let mut allowed = Vec::new();
    for path in crate::client_pins::configured_files(config) {
        allowed.push(crate::client_pins::ClientPins::load(&path)?.admitted()?);
    }
    let native = hex::encode(config.native.tls.load()?.certificate_pin());
    let admin = BTreeSet::from([hex::encode(config.admin.tls.load()?.certificate_pin())]);
    let mut clients = BTreeSet::new();
    for (path, profile) in profiles(root)? {
        ensure!(
            profile.native_certificate_pin == native
                && profile.administrative_members[&1].certificate_pins == admin,
            "upgraded profile has stale listener pins"
        );
        hash.update(Sha256::digest(
            private_files::read(&path, 1 << 20)?.as_slice(),
        ));
        if clients.insert(profile.identity.certificate.clone()) {
            let pin = kasumi_transport::admissible_client_pin(
                &ca,
                &private_files::read(&profile.identity.certificate, 1 << 20)?,
            )?;
            let identity = TlsFiles::from(profile.identity).load()?;
            kasumi_transport::server_config(
                &identity,
                kasumi_transport::ClientAuthentication::OAuth,
            )?;
            ensure!(
                identity.certificate_pin() == pin && allowed.iter().all(|set| set.contains(&pin)),
                "upgraded client is not admitted"
            );
            hash.update(pin);
        }
    }
    Ok(hex::encode(hash.finalize()))
}

pub(super) fn receipt(
    root: &Path,
    config: &RuntimeConfig,
    plan: &Plan,
    report: &serde_json::Value,
) -> Result<kasumi_store::WriteOp> {
    ensure!(
        Issuer::load(root)?.certificate == plan.certificate.as_bytes(),
        "upgrade CA changed"
    );
    let bytes = serde_json::to_vec(&(fingerprint(root, config)?, report))?;
    ensure!(bytes.len() <= MAX_JOURNAL, "upgrade receipt too large");
    Ok(kasumi_store::WriteOp::put(NS, COMPLETED, bytes))
}

pub(super) fn completed(
    store: &TenantStore,
    root: &Path,
    config: &RuntimeConfig,
) -> Result<Option<serde_json::Value>> {
    let Some(bytes) = store.get_bounded(NS, COMPLETED, MAX_JOURNAL)? else {
        return Ok(None);
    };
    let (expected, report): (String, serde_json::Value) = serde_json::from_slice(bytes.as_bytes())?;
    ensure!(
        fingerprint(root, config)? == expected,
        "installation differs from the completed TLS upgrade"
    );
    Ok(Some(report))
}
