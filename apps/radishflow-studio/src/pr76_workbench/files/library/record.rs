//! Templates start with schema 1 and freeze into 2. Local forks stay at 3,
//! independent imports at 4 and local authoring cases at 5 through 7.
//! Paths are derived from checked IDs and digests, never parsed from JSON.
use super::*;
mod model;
mod profile;
mod versions;
use profile::Profile;
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Record {
    kind: String,
    pub(super) schema_version: u32,
    pub(super) case_id: String,
    pub(super) name: String,
    created_at_ms: u64,
    software_version: Option<String>,
    v0: Snapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<CaseOrigin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    external_origin: Option<ExternalOrigin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    versions: Vec<versions::Frozen>,
    pub(super) working: Working,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) document_id: Option<String>,
    requirements: Profile,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Snapshot {
    snapshot_id: String,
    number: u32,
    sha256: String,
    written_with_version: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Working {
    #[serde(skip_serializing_if = "Option::is_none")]
    review_streams: Option<Vec<String>>,
    base_snapshot_id: String,
    pub(super) generation: u64,
    saved_at_ms: u64,
    pub(super) last_saved_with_version: Option<String>,
    pub(super) sha256: String,
}

fn now() -> Result<Duration, Diagnostic> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| failure())
}

pub(super) fn new_id() -> Result<String, Diagnostic> {
    let source = format!("{}-{}-{}", now()?.as_nanos(), std::process::id(), token());
    Ok(sha256_hex(source.as_bytes())[..32].into())
}

pub(super) fn valid_id(id: &str) -> bool {
    id.len() == 32 && hex(id)
}

pub(super) fn hex(s: &str) -> bool {
    s.bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(super) fn version_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-+_".contains(&c))
}

const KIND: &str = "radishflow.local-case";
const MAX_MS: u64 = 8_640_000_000_000_000;

impl Record {
    pub(super) fn new(name: &str, software: &str) -> Result<Self, Diagnostic> {
        Self::with_v0(
            name,
            software,
            PROJECT_SHA256,
            Some(software),
            Profile::Template(compatibility::requirements()),
        )
    }

    fn with_v0(
        name: &str,
        software: &str,
        digest: &str,
        writer: Option<&str>,
        requirements: Profile,
    ) -> Result<Self, Diagnostic> {
        let snapshot_id = new_id()?;
        let created_at_ms = now()?.as_millis() as u64;
        Ok(Self {
            kind: KIND.into(),
            schema_version: 1,
            document_id: None,
            case_id: new_id()?,
            name: name.into(),
            created_at_ms,
            software_version: Some(software.into()),
            versions: vec![],
            origin: None,
            external_origin: None,
            v0: Snapshot {
                number: 0,
                snapshot_id: snapshot_id.clone(),
                sha256: digest.into(),
                written_with_version: writer.map(str::to_owned),
            },
            working: Working {
                review_streams: None,
                base_snapshot_id: snapshot_id,
                generation: 0,
                saved_at_ms: created_at_ms,
                last_saved_with_version: writer.map(str::to_owned),
                sha256: digest.into(),
            },
            requirements,
        })
    }

    pub(super) fn from_source(
        name: &str,
        software: &str,
        origin: CaseOrigin,
    ) -> Result<Self, Diagnostic> {
        let mut record = Self::with_v0(
            name,
            software,
            &origin.sha256,
            origin.written_with_version.as_deref(),
            Profile::Template(compatibility::requirements()),
        )?;
        record.schema_version = 3;
        record.origin = Some(origin);
        Ok(record)
    }

    pub(super) fn from_delivery(
        name: &str,
        software: &str,
        origin: ExternalOrigin,
        requirements: compatibility::Requirements,
    ) -> Result<Self, Diagnostic> {
        let mut record = Self::with_v0(
            name,
            software,
            &origin.project_sha256,
            origin.written_with_version.as_deref(),
            Profile::Template(requirements),
        )?;
        record.schema_version = 4;
        record.external_origin = Some(origin);
        Ok(record)
    }

    pub(super) fn external_origin(&self) -> Option<&ExternalOrigin> {
        self.external_origin.as_ref()
    }

    // Compare evidence inside this manifest only. Never resolve an origin ID
    // as a local file or write destination, even if a local case has that ID.
    fn separate_ids(&self, case: &str, snapshot: &str) -> bool {
        [case, snapshot].into_iter().all(|id| {
            id != self.case_id
                && id != self.v0.snapshot_id
                && self.versions.iter().all(|v| v.snapshot_id != id)
        })
    }

    fn valid_origin(&self) -> bool {
        let (digest, writer) = match (&self.origin, &self.external_origin) {
            (None, None) => {
                return self.schema_version == if self.versions.is_empty() { 1 } else { 2 }
                    && self.v0.sha256 == PROJECT_SHA256;
            }
            (Some(o), None) if self.schema_version == 3 => {
                if !valid_name(&o.case_name)
                    || !valid_id(&o.case_id)
                    || !valid_id(&o.snapshot_id)
                    || o.case_id == o.snapshot_id
                    || !self.separate_ids(&o.case_id, &o.snapshot_id)
                    || o.sha256.len() != 64
                    || !hex(&o.sha256)
                    || o.software_version
                        .as_deref()
                        .is_some_and(|s| !version_ok(s))
                {
                    return false;
                }
                (&o.sha256, &o.written_with_version)
            }
            (None, Some(o)) if self.schema_version == 4 => {
                if !o.valid() {
                    return false;
                }
                if let DeliverySource::Direct {
                    case_id,
                    snapshot_id,
                    ..
                } = &o.source
                    && !self.separate_ids(case_id, snapshot_id)
                {
                    return false;
                }
                (&o.project_sha256, &o.written_with_version)
            }
            _ => return false,
        };
        self.software_version.is_some()
            && *digest == self.v0.sha256
            && *writer == self.v0.written_with_version
            && (self.working.generation > 0 || self.working.last_saved_with_version == *writer)
    }

    // serde by itself accepts positional arrays and treats absent Option
    // fields as null. A v4 receipt requires named records and explicit nulls.
    fn valid_import_shape(value: &serde_json::Value) -> bool {
        if value["schemaVersion"] != 4 {
            return value.get("externalOrigin").is_none();
        }
        value.get("origin").is_none()
            && value["externalOrigin"]["source"].is_object()
            && value["v0"].get("writtenWithVersion").is_some()
            && value["working"].get("lastSavedWithVersion").is_some()
            && value["requirements"]["requiredCapabilities"]
                .as_array()
                .is_some_and(|caps| caps.iter().all(serde_json::Value::is_object))
            && value.get("versions").is_none_or(|versions| {
                versions.as_array().is_some_and(|rows| {
                    rows.iter()
                        .all(|row| row.get("writtenWithVersion").is_some())
                })
            })
    }

    pub(super) fn decode(raw: &[u8], id: &str) -> Result<Self, Diagnostic> {
        rf_store::strict_json::validate(raw).map_err(|_| invalid())?;
        let value: serde_json::Value = serde_json::from_slice(raw).map_err(|_| invalid())?;
        if !value.is_object() || !Self::valid_profile_shape(&value) {
            return Err(invalid());
        }
        let r: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let w = &r.working;
        if r.kind != KIND
            || !r.valid_tree()
            || !valid_id(id)
            || r.case_id != id
            || !valid_name(&r.name)
            || !valid_id(&r.v0.snapshot_id)
            || r.v0.snapshot_id == id
            || r.v0.number != 0
            || !r.valid_profile()
            || !hex(&w.sha256)
            || w.sha256.len() != 64
            || w.generation == 0 && (w.sha256 != r.v0.sha256 || w.saved_at_ms != r.created_at_ms)
            || w.generation > 9_007_199_254_740_991
            || w.saved_at_ms > MAX_MS
            || r.created_at_ms > MAX_MS
            || [
                &r.software_version,
                &r.v0.written_with_version,
                &w.last_saved_with_version,
            ]
            .into_iter()
            .any(|v| v.as_deref().is_some_and(|s| !version_ok(s)))
        {
            return Err(invalid());
        }
        Ok(r)
    }

    pub(super) fn encode(&self) -> Result<Vec<u8>, Diagnostic> {
        let raw = serde_json::to_vec_pretty(self).map_err(|_| invalid())?;
        if raw.len() as u64 > saved::MAX_BYTES {
            return Err(Diagnostic::new(
                "studio.case.history_full",
                "案例清单超过读取上限，未写入此次修改。",
            ));
        }
        Self::decode(&raw, &self.case_id)?;
        Ok(raw)
    }

    pub(super) fn writable(&self, path: &Path) -> bool {
        // rename(2) can replace a read-only file in a writable directory.
        // Preserve the explicit protection on both manifest and working file.
        let writable = |p: &Path| {
            p.symlink_metadata()
                .is_ok_and(|m| !m.permissions().readonly())
        };
        writable(path)
            && writable(&path.join(INDEX))
            && (self.working.sha256 == self.v0.sha256 || writable(&self.target(path)))
    }

    pub(super) fn target(&self, dir: &Path) -> PathBuf {
        self.body_path(dir, &self.working.sha256)
    }

    // Recovery must protect all referenced bodies even without a history view.
    pub(super) fn referenced_bodies(&self, dir: &Path) -> impl Iterator<Item = PathBuf> {
        [dir.join(V0), self.target(dir)]
            .into_iter()
            .chain(self.versions.iter().map(|v| self.body_path(dir, &v.sha256)))
    }
}

impl Record {
    pub(super) fn body_path(&self, dir: &Path, digest: &str) -> PathBuf {
        if digest == self.v0.sha256 {
            dir.join(V0)
        } else {
            dir.join(format!("work-{digest}.rfproj.json"))
        }
    }

    pub(super) fn initial(&self, dir: &Path) -> Result<Vec<u8>, Diagnostic> {
        self.verify_initial(checked_read(&dir.join(V0))?)
    }

    pub(super) fn verify_initial(&self, bytes: Vec<u8>) -> Result<Vec<u8>, Diagnostic> {
        if sha256_hex(&bytes) != self.v0.sha256 {
            return Err(invalid());
        }
        if let Some(id) = &self.document_id {
            authoring::check(&bytes, id, true)?;
        } else if self.origin.is_none() && self.external_origin.is_none() && bytes != saved::INITIAL
        {
            return Err(invalid());
        }
        Ok(bytes)
    }

    pub(super) fn advance(
        &mut self,
        digest: String,
        writer: Option<String>,
    ) -> Result<(), Diagnostic> {
        self.working.generation += 1;
        self.working.last_saved_with_version = writer;
        self.working.saved_at_ms = now()?.as_millis() as u64;
        self.working.sha256 = digest;
        Ok(())
    }

    pub(super) fn entry(&self, bytes: &[u8], software: &str, preview: String) -> CaseEntry {
        let checks = self.checks(bytes, software);
        // Authoring tracks the file against V0, without a scalar comparison.
        let authoring = self.document_id.is_some();
        let changed = authoring && self.working.sha256 != self.v0.sha256;
        let allowed = checks
            .iter()
            .all(|c| matches!(c.status, CheckStatus::Ok | CheckStatus::Notice));
        CaseEntry {
            authoring,
            case_id: self.case_id.clone(),
            name: self.name.clone(),
            software_version: self.software_version.clone(),
            last_saved_with_version: self.working.last_saved_with_version.clone(),
            saved_at_ms: Some(self.working.saved_at_ms),
            generation: self.working.generation,
            origin: self.origin.clone(),
            external_origin: self.external_origin.clone().map(Box::new),
            differs_from_v0: changed,
            base_version: self.base_version(),
            version_count: self.versions.len() as u32 + 1,
            differs_from_base: changed,
            preview_id: allowed.then_some(preview),
            checks,
        }
    }
}

impl CaseEntry {
    pub(super) fn compare(&mut self, history: &HistoryView) {
        self.differs_from_v0 = history.saved != history.versions[0].inputs;
        self.differs_from_base =
            history.saved != history.versions[self.base_version as usize].inputs;
    }

    pub(super) fn bundle_check(&mut self, bundled: bool) {
        if self.authoring {
            return;
        }
        if !bundled {
            self.preview_id = None;
        }
        self.checks.push(CaseCheck {
            label: "内置资源".into(),
            status: if bundled {
                CheckStatus::Ok
            } else {
                CheckStatus::Blocked
            },
            detail: if bundled {
                "本机四组分合成包可用"
            } else {
                "无法核验内置合成包，请检查本机资源后刷新"
            }
            .into(),
        });
    }

    pub(super) fn unreadable(id: String, error: Diagnostic) -> Self {
        Self {
            authoring: false,
            origin: None,
            external_origin: None,
            name: format!("无法读取的案例 · {}", &id[..8]),
            case_id: id,
            software_version: None,
            last_saved_with_version: None,
            saved_at_ms: None,
            generation: 0,
            differs_from_v0: false,
            base_version: 0,
            version_count: 0,
            differs_from_base: false,
            preview_id: None,
            checks: vec![
                CaseCheck {
                    label: "案例完整性".into(),
                    status: CheckStatus::Blocked,
                    detail: error.message,
                },
                CaseCheck {
                    label: "工程与依赖".into(),
                    status: CheckStatus::Unknown,
                    detail: "未核查，请恢复可信副本后刷新".into(),
                },
            ],
        }
    }
}
