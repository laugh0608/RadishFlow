//! Verified local PR76 package selections for a single editing session.
//! Paths and canonical identity can be saved locally. A live binding cannot.
use crate::pr76_review::load_local_pr76_package;
use rf_model::Flowsheet;
use rf_property_package::{
    LoadedPr76PropertyPackage, PackageFailureKind, PackageLoadError, Pr76PropertyPackageDescriptor,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Files {
    pub manifest: PathBuf,
    pub payload: PathBuf,
}

// Source, classification and no-lease policy are invariant in this loader.
// Compare canonical verified content rather than raw JSON formatting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    package_id: String,
    version: String,
    expires_at: Option<SystemTime>,
    components: Vec<String>,
    manifest_schema: u32,
    payload_schema: u32,
    fingerprint: String,
    bytes: u64,
}

#[derive(Debug)]
pub struct Package {
    files: Files,
    identity: Identity,
    descriptor: Pr76PropertyPackageDescriptor,
    cp_domain_k: std::ops::RangeInclusive<f64>,
}

/// A confirmation is a session-local generation. After revocation, even the
/// same files and fingerprint cannot authorize an earlier worker's receipt.
#[derive(Clone, Debug)]
pub struct Binding(Arc<Package>);

impl PartialEq for Binding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Binding {}

impl Binding {
    /// Verify both files and create a fresh confirmation, even for identical bytes.
    pub fn open(manifest: &Path, payload: &Path) -> Result<Self, LoadFailure> {
        Files {
            manifest: manifest.to_path_buf(),
            payload: payload.to_path_buf(),
        }
        .load()
        .map(Package::bind)
    }

    pub fn package(&self) -> &Package {
        &self.0
    }

    pub fn matches_flow(&self, flow: &Flowsheet) -> bool {
        self.0.matches_flow(flow)
    }

    pub fn expired(&self) -> bool {
        self.0.expired()
    }

    pub fn fingerprint(&self) -> &str {
        &self.0.identity.fingerprint
    }

    /// Run on the worker before execution and again before accepting the outcome.
    pub fn load(&self) -> Result<LoadedPr76PropertyPackage, LoadFailure> {
        let loaded = self.0.files.read_package()?;
        if Identity::from_loaded(&loaded) != self.0.identity {
            return Err(LoadFailure::Changed);
        }
        Ok(loaded)
    }
}

// A saved path may be stale after a move. A package which is still present
// but fails validation must block the restored editor until explicit recovery.
#[derive(Debug)]
pub enum LoadFailure {
    RelativePath,
    Changed,
    MissingEnthalpy,
    MissingFile(String),
    Invalid(String),
    Package(Box<PackageLoadError>),
}

impl Files {
    pub fn validate_paths(&self) -> Result<(), LoadFailure> {
        if !self.manifest.is_absolute() || !self.payload.is_absolute() {
            return Err(LoadFailure::RelativePath);
        }
        Ok(())
    }

    fn read_package(&self) -> Result<LoadedPr76PropertyPackage, LoadFailure> {
        self.validate_paths()?;
        let loaded = load_local_pr76_package(&self.manifest, &self.payload).map_err(|e| {
            if e.kind == PackageFailureKind::ResourceUnavailable
                && [&self.manifest, &self.payload]
                    .iter()
                    .any(|path| matches!(path.try_exists(), Ok(false)))
            {
                LoadFailure::MissingFile(format!("{} · {}", e.kind.diagnostic_code(), e.source))
            } else {
                LoadFailure::Package(Box::new(e))
            }
        })?;
        if loaded.enthalpy_model().is_none() {
            return Err(LoadFailure::MissingEnthalpy);
        }
        Ok(loaded)
    }

    pub fn load(self) -> Result<Package, LoadFailure> {
        let loaded = self.read_package()?;
        Ok(Package {
            files: self,
            identity: Identity::from_loaded(&loaded),
            descriptor: loaded.descriptor().clone(),
            cp_domain_k: loaded
                .enthalpy_model()
                .ok_or(LoadFailure::MissingEnthalpy)?
                .common_temperature_domain_k(),
        })
    }
}

impl Identity {
    pub fn package_id(&self) -> &str {
        &self.package_id
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn expires_at(&self) -> Option<SystemTime> {
        self.expires_at
    }

    fn from_loaded(loaded: &LoadedPr76PropertyPackage) -> Self {
        let manifest = loaded.manifest();
        let provenance = loaded.provenance();
        Self {
            package_id: manifest.package_id.clone(),
            version: manifest.version.clone(),
            expires_at: manifest.expires_at,
            components: manifest
                .component_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            manifest_schema: provenance.manifest_schema_version,
            payload_schema: provenance.payload_schema_version,
            fingerprint: provenance.payload_fingerprint.clone(),
            bytes: provenance.canonical_payload_size_bytes,
        }
    }
}

impl Package {
    /// The intersection computed during model assembly, not an EOS validity claim.
    pub(crate) fn cp_domain_k(&self) -> &std::ops::RangeInclusive<f64> {
        &self.cp_domain_k
    }

    pub fn files(&self) -> &Files {
        &self.files
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn descriptor(&self) -> &Pr76PropertyPackageDescriptor {
        &self.descriptor
    }

    /// Consume the validated candidate only after the host confirms its selection.
    pub fn bind(self) -> Binding {
        Binding(Arc::new(self))
    }

    pub fn expired(&self) -> bool {
        self.identity
            .expires_at
            .is_some_and(|until| SystemTime::now() >= until)
    }

    pub fn matches_flow(&self, flow: &Flowsheet) -> bool {
        flow.property_package_id() == Some(self.identity.package_id.as_str())
            && flow
                .components
                .keys()
                .all(|id| self.descriptor.components.iter().any(|c| &c.id == id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rf_model::Component;

    #[test]
    fn fresh_confirmation_checks_absolute_paths_and_flow_declarations() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        let manifest = root.join("full-manifest.json");
        let payload = root.join("full-payload.json");
        assert!(matches!(
            Binding::open(&manifest, Path::new("full-payload.json")),
            Err(LoadFailure::RelativePath)
        ));
        let first = Binding::open(&manifest, &payload).unwrap();
        let second = Binding::open(&manifest, &payload).unwrap();
        assert_eq!(first, first.clone());
        assert_ne!(first, second);
        assert_eq!(first.package().identity(), second.package().identity());

        let mut flow = Flowsheet::new("binding");
        flow.insert_component(Component::new("comp-a", "A"))
            .unwrap();
        assert!(!first.matches_flow(&flow));
        flow.set_property_package_id(Some(first.package().identity().package_id().to_owned()))
            .unwrap();
        assert!(first.matches_flow(&flow));
        flow.insert_component(Component::new("unlisted", "B"))
            .unwrap();
        assert!(!first.matches_flow(&flow));
    }
}
