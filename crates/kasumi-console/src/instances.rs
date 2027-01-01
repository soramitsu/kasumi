//! The instances this console can reach, and the identities it reaches them with.

use crate::data_channel::DataChannel;
use anyhow::{Context, Result, bail, ensure};
use kasumi_client::ClientProfile;
use kasumi_server::runtime::AdminClientConfig;
use kasumi_types::CredentialResource;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

const MAX_IDENTITIES: usize = 64;
/// An installation's MCP credential. Its tokens carry the MCP audience, which
/// the native and administrative listeners refuse.
const MCP_PROFILE: &str = "mcp.json";

#[derive(Debug, Clone)]
enum Source {
    Profile(PathBuf),
    Config(PathBuf),
}

/// One credential: a client certificate and the bearer token renewed beside it.
/// Files are read again for every call, because their watcher replaces them.
#[derive(Debug, Clone)]
pub struct Identity {
    pub name: String,
    source: Source,
    pub(crate) data: Arc<DataChannel>,
}

#[derive(Debug)]
pub struct Instance {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
    pub identities: Vec<Identity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityKind {
    /// Administers the node: health, credentials, topology, service audit.
    Control,
    /// Belongs to one tenant database.
    Database,
    /// An administrative client file does not say.
    Unknown,
}

/// What the page may know about an identity. Holds no secret and no key path.
#[derive(Debug, Serialize)]
pub struct IdentityView {
    pub name: String,
    pub kind: IdentityKind,
    pub tenant: Option<String>,
    pub principal: Option<String>,
    pub incarnation: Option<String>,
    /// The credential family, for looking it up. An identifier, not a secret.
    pub family: Option<String>,
    pub members: Vec<MemberView>,
    /// This identity can also use the instance's data endpoint.
    pub data: bool,
    /// The one address that serves its documents, whichever member is chosen.
    pub data_endpoint: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MemberView {
    pub node: Option<u64>,
    pub endpoint: String,
}

#[derive(Debug, Serialize)]
pub struct InstanceView {
    pub id: String,
    pub label: String,
    pub path: String,
    pub identities: Vec<IdentityView>,
}

impl Identity {
    fn open(path: &Path) -> Result<Self> {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .context("the file name is not UTF-8")?
            .to_owned();
        let source = match ClientProfile::load(path) {
            Ok(_) => Source::Profile(path.to_owned()),
            Err(_) => {
                // A parse error can quote the file, so name only the file.
                AdminClientConfig::load(path).map_err(|_| {
                    anyhow::anyhow!(
                        "{} is not a readable client profile or administrative client file",
                        path.display()
                    )
                })?;
                Source::Config(path.to_owned())
            }
        };
        Ok(Self {
            name,
            source,
            data: Arc::default(),
        })
    }

    pub fn profile(&self) -> Result<Option<ClientProfile>> {
        Ok(self.profile_with_sha256()?.map(|(profile, _)| profile))
    }

    pub(crate) fn profile_with_sha256(&self) -> Result<Option<(ClientProfile, String)>> {
        match &self.source {
            Source::Profile(path) => Ok(Some(
                ClientProfile::load_with_sha256(path)
                    .map_err(|_| anyhow::anyhow!("cannot read the client profile {}", self.name))?,
            )),
            Source::Config(_) => Ok(None),
        }
    }

    /// The administrative endpoint of one member, or of the first when the
    /// caller names none.
    pub fn administration(&self, node: Option<u64>) -> Result<AdminClientConfig> {
        let profile = match &self.source {
            Source::Config(path) => {
                ensure!(
                    node.is_none(),
                    "an administrative client file names no node"
                );
                return AdminClientConfig::load(path)
                    .map_err(|_| anyhow::anyhow!("cannot read the client file {}", self.name));
            }
            Source::Profile(_) => self.profile()?.context("not a client profile")?,
        };
        let (_, member) = match node {
            Some(node) => profile
                .administrative_members
                .get_key_value(&node)
                .with_context(|| format!("the profile names no node {node}"))?,
            None => profile
                .administrative_members
                .first_key_value()
                .context("the profile names no administrative member")?,
        };
        let config = AdminClientConfig {
            endpoint: member.endpoint.clone(),
            identity: profile.identity.clone().into(),
            server_ca: profile.server_ca.clone(),
            server_certificate_pins: member.certificate_pins.iter().cloned().collect(),
            token_file: profile
                .bearer_file
                .to_str()
                .context("the bearer file path is not UTF-8")?
                .to_owned(),
        };
        config.validate()?;
        Ok(config)
    }

    fn view(&self) -> IdentityView {
        let mut view = IdentityView {
            name: self.name.clone(),
            kind: IdentityKind::Unknown,
            tenant: None,
            principal: None,
            incarnation: None,
            family: None,
            members: Vec::new(),
            data: false,
            data_endpoint: None,
            error: None,
        };
        match self.profile() {
            Err(error) => view.error = Some(error.to_string()),
            Ok(None) => match self.administration(None) {
                Err(error) => view.error = Some(error.to_string()),
                Ok(config) => view.members.push(MemberView {
                    node: None,
                    endpoint: config.endpoint,
                }),
            },
            Ok(Some(profile)) => {
                (view.kind, view.incarnation) = match &profile.resource {
                    CredentialResource::Control { incarnation } => {
                        (IdentityKind::Control, Some(incarnation.to_string()))
                    }
                    CredentialResource::Database { incarnation } => {
                        (IdentityKind::Database, Some(incarnation.to_string()))
                    }
                    _ => (IdentityKind::Unknown, None),
                };
                view.data = view.kind == IdentityKind::Database;
                view.data_endpoint = view.data.then_some(profile.native_endpoint);
                view.family = Some(profile.family_id.to_string());
                view.tenant = Some(profile.tenant);
                view.principal = Some(profile.principal);
                view.members = profile
                    .administrative_members
                    .into_iter()
                    .map(|(node, member)| MemberView {
                        node: Some(node),
                        endpoint: member.endpoint,
                    })
                    .collect();
            }
        }
        view
    }
}

impl Instance {
    fn open(id: String, path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "use an absolute path");
        let metadata =
            std::fs::metadata(path).with_context(|| format!("cannot open {}", path.display()))?;
        let (label, identities) = if metadata.is_dir() {
            (directory_label(path), directory(path)?)
        } else {
            let identity = Identity::open(path)?;
            (identity.name.clone(), vec![identity])
        };
        Ok(Self {
            id,
            label,
            path: path.to_owned(),
            identities,
        })
    }

    pub fn identity(&self, name: &str) -> Option<&Identity> {
        self.identities.iter().find(|i| i.name == name)
    }

    pub fn view(&self) -> InstanceView {
        InstanceView {
            id: self.id.clone(),
            label: self.label.clone(),
            path: self.path.display().to_string(),
            identities: self.identities.iter().map(Identity::view).collect(),
        }
    }
}

/// The nearest folder with a name of its own: `…/demo/installation/profiles`,
/// `…/demo/installation` and `…/demo` are all called `demo`.
fn directory_label(path: &Path) -> String {
    path.ancestors()
        .filter_map(Path::file_name)
        .find(|name| *name != "profiles" && *name != "installation")
        .map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into(),
        )
}

/// Every client profile of an installation, or of its profiles directory.
fn directory(path: &Path) -> Result<Vec<Identity>> {
    let inner = path.join("profiles");
    let path = if inner.is_dir() { &inner } else { path };
    let mut files = std::fs::read_dir(path)
        .with_context(|| format!("cannot read {}", path.display()))?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    files.retain(|file| {
        file.extension().is_some_and(|e| e == "json")
            && file.file_name().is_some_and(|name| name != MCP_PROFILE)
            && file.is_file()
    });
    files.sort();
    ensure!(
        files.len() <= MAX_IDENTITIES,
        "{} has more than {MAX_IDENTITIES} JSON files",
        path.display()
    );
    let identities: Vec<_> = files
        .iter()
        .filter_map(|file| Identity::open(file).ok())
        .collect();
    if identities.is_empty() {
        bail!("{} has no client profile that can be read", path.display());
    }
    Ok(identities)
}

#[derive(Debug, Default)]
pub struct Instances {
    open: RwLock<Vec<Arc<Instance>>>,
}

impl Instances {
    /// Open a file or directory. Opening the same path again reads it afresh
    /// and keeps its place.
    pub fn add(&self, path: &Path) -> Result<Arc<Instance>> {
        let mut open = self.open.write().unwrap();
        let place = open.iter().position(|i| i.path == path);
        let id = match place {
            Some(place) => open[place].id.clone(),
            None => uuid::Uuid::new_v4().to_string(),
        };
        let instance = Arc::new(Instance::open(id, path)?);
        match place {
            Some(place) => open[place] = instance.clone(),
            None => open.push(instance.clone()),
        }
        Ok(instance)
    }

    /// Forget an instance. Its files are not touched.
    pub fn remove(&self, id: &str) -> bool {
        let mut open = self.open.write().unwrap();
        let before = open.len();
        open.retain(|instance| instance.id != id);
        open.len() != before
    }

    pub fn get(&self, id: &str) -> Option<Arc<Instance>> {
        self.open
            .read()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .cloned()
    }

    pub fn views(&self) -> Vec<InstanceView> {
        let open = self.open.read().unwrap().clone();
        open.iter().map(|instance| instance.view()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_name_the_installation() {
        for path in [
            "/srv/demo",
            "/srv/demo/profiles",
            "/srv/demo/installation",
            "/srv/demo/installation/profiles",
        ] {
            assert_eq!(directory_label(Path::new(path)), "demo");
        }
        assert_eq!(directory_label(Path::new("/profiles")), "/profiles");
    }

    #[test]
    fn unreadable_sources_are_refused_without_quoting_them() {
        let directory = tempfile::tempdir().unwrap();
        let instances = Instances::default();
        assert!(instances.add(directory.path()).is_err());
        let file = directory.path().join("operator.json");
        std::fs::write(&file, r#"{"format":"PRIVATE-CONTENT"}"#).unwrap();
        for path in [file.as_path(), directory.path()] {
            let error = format!("{:#}", instances.add(path).unwrap_err());
            assert!(!error.contains("PRIVATE-CONTENT"), "{error}");
        }
        assert!(instances.add(Path::new("relative.json")).is_err());
        assert!(instances.views().is_empty());
    }

    #[test]
    fn only_a_database_identity_names_a_data_address() {
        let directory = tempfile::tempdir().unwrap();
        let view = |kind: &str| {
            let path = directory.path().join(format!("{kind}.json"));
            let member = |port: u16| {
                serde_json::json!({
                    "endpoint": format!("https://localhost:{port}"),
                    "certificate_pins": ["01".repeat(32)],
                })
            };
            let profile = serde_json::json!({
                "format": 2,
                "family_id": "00000000-0000-4000-8000-000000000001",
                "tenant": "acme",
                "principal": "operator",
                "resource": {
                    "kind": kind,
                    "incarnation": "00000000-0000-4000-8000-000000000002",
                },
                "native_endpoint": "https://localhost:9444",
                "administrative_members": { "1": member(9445), "2": member(9545) },
                "mcp_endpoint": "https://localhost:9443/mcp",
                "identity": { "certificate": "/tls/client.pem", "private_key": "/tls/key.pem" },
                "server_ca": "/tls/ca.pem",
                "native_certificate_pin": "01".repeat(32),
                "bearer_file": "/tls/token",
            });
            std::fs::write(&path, profile.to_string()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }
            Identity::open(&path).unwrap().view()
        };
        let database = view("database");
        assert_eq!(database.members.len(), 2);
        assert_eq!(
            database.data_endpoint.as_deref(),
            Some("https://localhost:9444")
        );
        assert_eq!(view("control").data_endpoint, None);
    }
}
