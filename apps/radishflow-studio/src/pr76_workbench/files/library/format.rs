//! The offline envelope transports two independent UTF-8 originals. Check their
//! exact bytes before interpreting either one. Never include parser errors,
//! paths or arbitrary fields from an untrusted delivery in a diagnostic.
use super::*;
use serde::{Deserialize, Serialize};

pub(super) const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 16 * 1024;
const KIND: &str = "radishflow.case-delivery";

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryReport {
    pub file_sha256: String,
    pub project_sha256: String,
    pub case_software_version: Option<String>,
    pub snapshot_software_version: Option<String>,
    pub written_with_version: Option<String>,
    pub exported_with_version: String,
    pub source: DeliverySource,
    pub checks: Vec<CaseCheck>,
    pub compatible: bool,
    pub inputs: Option<VersionInputs>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "mode",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DeliverySource {
    // An empty struct, not a unit variant: even extra null fields are invalid.
    Hidden {},
    Direct {
        case_id: String,
        case_name: String,
        snapshot_id: String,
        number: u32,
    },
}

/// Evidence kept by the receiver. No file handles, local paths or ancestors.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalOrigin {
    pub file_sha256: String,
    pub manifest_sha256: String,
    pub project_sha256: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub case_software_version: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub snapshot_software_version: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub written_with_version: Option<String>,
    pub exported_with_version: String,
    pub source: DeliverySource,
}

impl ExternalOrigin {
    pub(super) fn valid(&self) -> bool {
        [
            &self.file_sha256,
            &self.manifest_sha256,
            &self.project_sha256,
        ]
        .into_iter()
        .all(|digest| digest.len() == 64 && record::hex(digest))
            && self.source.valid_declaration(
                self.case_software_version.as_deref(),
                self.snapshot_software_version.as_deref(),
                self.written_with_version.as_deref(),
                &self.exported_with_version,
            )
    }
}

impl DeliverySource {
    // The same disclosure and software-version rules apply on receipt and
    // when reopening an independent copy without the original delivery.
    fn valid_declaration(
        &self,
        creator: Option<&str>,
        snapshot: Option<&str>,
        writer: Option<&str>,
        exporter: &str,
    ) -> bool {
        if let Self::Direct {
            case_id,
            case_name,
            snapshot_id,
            number,
        } = self
            && (!record::valid_id(case_id)
                || !record::valid_id(snapshot_id)
                || case_id == snapshot_id
                || !valid_name(case_name)
                || (*number == 0 && creator != snapshot))
        {
            return false;
        }
        [creator, snapshot, writer, Some(exporter)]
            .into_iter()
            .flatten()
            .all(record::version_ok)
    }
}

// Declaration order is the v1 writer order, including nested structures.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    kind: String,
    schema_version: u32,
    scope: String,
    manifest_utf8: String,
    manifest_sha256: String,
    project_utf8: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    project_bytes: usize,
    project_sha256: String,
    // Nullable keys must still be present.
    #[serde(deserialize_with = "Option::deserialize")]
    case_software_version: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    snapshot_software_version: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    written_with_version: Option<String>,
    exported_with_version: String,
    source: DeliverySource,
    requirements: compatibility::Requirements,
}

fn invalid_manifest() -> Diagnostic {
    Diagnostic::new(
        "studio.delivery.manifest",
        "交付清单、来源或软件版本格式无效，请重新导出单个版本。",
    )
}

fn invalid_envelope() -> Diagnostic {
    Diagnostic::new(
        "studio.delivery.envelope",
        "文件不是有效的单版本交付件 v1，请核对文件和交付范围。",
    )
}

fn invalid_project() -> Diagnostic {
    Diagnostic::new(
        "studio.delivery.project",
        "交付的工程正文无效，请核对原版本并重新导出。",
    )
}

fn mismatch() -> Diagnostic {
    Diagnostic::new(
        "studio.delivery.integrity",
        "工程长度或摘要与交付清单不符，请重新获取原件。",
    )
}

// Validate JSON and decoded key uniqueness first. Counting container tokens
// outside strings then needs no intermediate tree, even at the file limit.
fn strict_object(raw: &[u8]) -> bool {
    if raw.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{')
        || rf_store::strict_json::validate(raw).is_err()
    {
        return false;
    }
    let mut depth = 0;
    let mut string = false;
    let mut iter = raw.iter();
    while let Some(byte) = iter.next() {
        match byte {
            b'\\' if string => {
                iter.next();
            }
            b'"' => string = !string,
            b'{' | b'[' if !string => {
                depth += 1;
                if depth > 64 {
                    return false;
                }
            }
            b'}' | b']' if !string => depth -= 1,
            _ => {}
        }
    }
    true
}

fn read_manifest(bytes: &[u8]) -> Option<Manifest> {
    if !strict_object(bytes) {
        return None;
    }
    // serde structs also accept positional arrays. Every nested record here
    // must instead carry its named fields, including individual capabilities.
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if !value["source"].is_object()
        || !value["requirements"]["requiredCapabilities"]
            .as_array()?
            .iter()
            .all(serde_json::Value::is_object)
    {
        return None;
    }
    let manifest: Manifest = serde_json::from_value(value).ok()?;
    let fingerprint = manifest
        .requirements
        .payload_fingerprint
        .strip_prefix("sha256:")?;
    if fingerprint.len() != 64 || !record::hex(fingerprint) {
        return None;
    }
    let valid = manifest.source.valid_declaration(
        manifest.case_software_version.as_deref(),
        manifest.snapshot_software_version.as_deref(),
        manifest.written_with_version.as_deref(),
        &manifest.exported_with_version,
    );
    valid.then_some(manifest)
}

pub(super) fn encode(
    entry: &CaseEntry,
    version: &CaseVersion,
    requirements: &compatibility::Requirements,
    body: &[u8],
    software: &str,
    disclose: bool,
) -> Result<(Vec<u8>, DeliveryReport), Diagnostic> {
    encode_with(
        entry,
        version,
        requirements,
        body,
        software,
        disclose,
        |body| stage(body).map(drop),
    )
}

fn encode_with(
    entry: &CaseEntry,
    version: &CaseVersion,
    requirements: &compatibility::Requirements,
    body: &[u8],
    software: &str,
    disclose: bool,
    load: impl FnOnce(&[u8]) -> Result<(), Diagnostic>,
) -> Result<(Vec<u8>, DeliveryReport), Diagnostic> {
    if body.len() as u64 > saved::MAX_BYTES || sha256_hex(body) != version.sha256 {
        return Err(mismatch());
    }
    if version.number == 0 && entry.software_version != version.software_version {
        return Err(invalid_manifest());
    }
    let source = if disclose {
        DeliverySource::Direct {
            case_id: entry.case_id.clone(),
            case_name: entry.name.clone(),
            snapshot_id: version.snapshot_id.clone(),
            number: version.number,
        }
    } else {
        DeliverySource::Hidden {}
    };
    let manifest = Manifest {
        project_bytes: body.len(),
        project_sha256: version.sha256.clone(),
        case_software_version: entry.software_version.clone(),
        snapshot_software_version: version.software_version.clone(),
        written_with_version: version.written_with_version.clone(),
        exported_with_version: software.into(),
        source,
        requirements: requirements.clone(),
    };
    let manifest_utf8 = serde_json::to_string(&manifest).map_err(|_| invalid_manifest())?;
    let envelope = Envelope {
        kind: KIND.into(),
        schema_version: 1,
        scope: "snapshot".into(),
        manifest_sha256: sha256_hex(manifest_utf8.as_bytes()),
        manifest_utf8,
        project_utf8: std::str::from_utf8(body)
            .map_err(|_| invalid_project())?
            .into(),
    };
    let bytes = serde_json::to_vec(&envelope).map_err(|_| invalid_envelope())?;
    let report = inspect_with(&bytes, software, load)?.report;
    if !report.compatible || report.inputs.as_ref() != Some(&version.inputs) {
        return Err(Diagnostic::new(
            "studio.delivery.incompatible",
            "所选版本、依赖或内置资源未通过检查，请核对原案例后重新导出。",
        ));
    }
    Ok((bytes, report))
}

fn verify_contents(raw: &[u8]) -> Result<(Manifest, String, Vec<u8>), Diagnostic> {
    if raw.len() > MAX_FILE_BYTES {
        return Err(Diagnostic::new(
            "studio.delivery.size",
            "交付文件超过 8 MiB。",
        ));
    }
    if !strict_object(raw) {
        return Err(invalid_envelope());
    }
    let envelope: Envelope = serde_json::from_slice(raw).map_err(|_| invalid_envelope())?;
    if envelope.kind != KIND || envelope.schema_version != 1 || envelope.scope != "snapshot" {
        return Err(invalid_envelope());
    }
    let manifest_bytes = envelope.manifest_utf8.as_bytes();
    let body = envelope.project_utf8.as_bytes();
    if !(1..=MAX_MANIFEST_BYTES).contains(&manifest_bytes.len()) {
        return Err(Diagnostic::new(
            "studio.delivery.manifest_size",
            "交付清单须非空且不超过 16 KiB。",
        ));
    }
    if body.is_empty() || body.len() as u64 > saved::MAX_BYTES {
        return Err(Diagnostic::new(
            "studio.delivery.project_size",
            "工程正文须非空且不超过 1 MiB。",
        ));
    }
    if sha256_hex(manifest_bytes) != envelope.manifest_sha256 {
        return Err(Diagnostic::new(
            "studio.delivery.manifest_digest",
            "交付清单摘要不符，请重新获取原件。",
        ));
    }
    let manifest = read_manifest(manifest_bytes).ok_or_else(invalid_manifest)?;
    if manifest.project_bytes != body.len() || manifest.project_sha256 != sha256_hex(body) {
        return Err(mismatch());
    }
    if !strict_object(body) {
        return Err(invalid_project());
    }
    Ok((
        manifest,
        envelope.manifest_sha256,
        envelope.project_utf8.into_bytes(),
    ))
}

pub(super) fn inspect(raw: &[u8], software: &str) -> Result<DeliveryReport, Diagnostic> {
    Ok(inspect_with(raw, software, |body| stage(body).map(drop))?.report)
}

struct Inspection {
    report: DeliveryReport,
    manifest_sha256: String,
    requirements: compatibility::Requirements,
    project: Vec<u8>,
}

fn inspect_with(
    raw: &[u8],
    software: &str,
    load: impl FnOnce(&[u8]) -> Result<(), Diagnostic>,
) -> Result<Inspection, Diagnostic> {
    let (manifest, manifest_sha256, project) = verify_contents(raw)?;
    let body = project.as_slice();
    let mut checks = compatibility::check(
        body,
        &manifest.requirements,
        manifest.case_software_version.as_deref(),
        manifest.written_with_version.as_deref(),
        software,
        compatibility::Scope::DeliveryV1,
    );
    checks.insert(
        1,
        compatibility::version(
            "建版软件",
            manifest.snapshot_software_version.as_deref(),
            software,
        ),
    );
    checks.insert(
        3,
        compatibility::version("导出软件", Some(&manifest.exported_with_version), software),
    );
    let (status, detail) = if checks
        .iter()
        .any(|c| matches!(c.status, CheckStatus::Blocked | CheckStatus::Unknown))
    {
        (CheckStatus::Unknown, "前置检查未通过，未核查")
    } else {
        match load(body) {
            Ok(()) => (CheckStatus::Ok, "内置四组分包和工程已装载核对"),
            Err(e) if e.code.starts_with("property_package.") => (
                CheckStatus::Blocked,
                "内置四组分包不可用或内容不符，请检查安装和使用权限后重试",
            ),
            Err(_) => (
                CheckStatus::Blocked,
                "无法装载工程，请检查原版本和本机临时目录后重试",
            ),
        }
    };
    checks.push(CaseCheck {
        label: "内置资源".into(),
        status,
        detail: detail.into(),
    });
    let compatible = status == CheckStatus::Ok;
    let inputs = compatible
        .then(|| VersionInputs::read(body))
        .transpose()
        .map_err(|_| invalid_project())?;
    let report = DeliveryReport {
        file_sha256: sha256_hex(raw),
        project_sha256: manifest.project_sha256,
        case_software_version: manifest.case_software_version,
        snapshot_software_version: manifest.snapshot_software_version,
        written_with_version: manifest.written_with_version,
        exported_with_version: manifest.exported_with_version,
        source: manifest.source,
        checks,
        compatible,
        inputs,
    };
    Ok(Inspection {
        report,
        manifest_sha256,
        requirements: manifest.requirements,
        project,
    })
}

pub(super) fn import_record(
    raw: &[u8],
    software: &str,
    name: &str,
) -> Result<(Record, Vec<u8>), Diagnostic> {
    import_record_with(raw, software, name, |body| stage(body).map(drop))
}

fn import_record_with(
    raw: &[u8],
    software: &str,
    name: &str,
    load: impl FnOnce(&[u8]) -> Result<(), Diagnostic>,
) -> Result<(Record, Vec<u8>), Diagnostic> {
    // Never trust the preview as proof of the current bytes or capabilities.
    let Inspection {
        report,
        manifest_sha256,
        requirements,
        project,
    } = inspect_with(raw, software, load)?;
    if !report.compatible {
        return Err(Diagnostic::new(
            "studio.delivery.incompatible",
            "工程、依赖或内置资源未通过检查，请重新预检交付件。",
        ));
    }
    let origin = ExternalOrigin {
        file_sha256: report.file_sha256,
        manifest_sha256,
        project_sha256: report.project_sha256,
        case_software_version: report.case_software_version,
        snapshot_software_version: report.snapshot_software_version,
        written_with_version: report.written_with_version,
        exported_with_version: report.exported_with_version,
        source: report.source,
    };
    let record = Record::from_delivery(name, software, origin, requirements)?;
    Ok((record, project))
}

#[cfg(test)]
mod tests;
