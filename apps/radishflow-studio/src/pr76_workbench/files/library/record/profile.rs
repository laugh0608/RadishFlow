//! Local case v5 carries project requirements without a template package.
//! The manifest version selects the profile. Never infer capabilities from
//! the presence of particular units or the absence of package metadata.
use super::*;
use rf_store::project_v4::{self, RequiredCapability};

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Profile {
    Template(compatibility::Requirements),
    Authoring(AuthoringRequirements),
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct AuthoringRequirements {
    schema_version: u32,
    required_capabilities: Vec<RequiredCapability>,
    method_id: String,
    method_version: u32,
}

fn requirements() -> AuthoringRequirements {
    AuthoringRequirements {
        schema_version: project_v4::VERSION,
        required_capabilities: [
            project_v4::FLOW_PLAN_CAPABILITY,
            project_v4::PR76_CAPABILITY,
        ]
        .map(|id| RequiredCapability {
            id: id.into(),
            version: 1,
        })
        .into(),
        method_id: project_v4::PR76_METHOD.into(),
        method_version: 1,
    }
}

impl Record {
    pub(in super::super) fn new_blank(
        name: &str,
        software: &str,
        document_id: String,
        body: &[u8],
    ) -> Result<Self, Diagnostic> {
        let mut record = Self::with_v0(
            name,
            software,
            &sha256_hex(body),
            Some(software),
            Profile::Authoring(requirements()),
        )?;
        record.schema_version = 5;
        record.document_id = Some(document_id);
        Ok(record)
    }

    pub(super) fn valid_profile_shape(value: &serde_json::Value) -> bool {
        if value["schemaVersion"] != 5 {
            return value.get("documentId").is_none() && Self::valid_import_shape(value);
        }
        ["origin", "externalOrigin", "versions"]
            .iter()
            .all(|key| value.get(key).is_none())
            && value["v0"].is_object()
            && value["working"].is_object()
            && value["requirements"]["requiredCapabilities"]
                .as_array()
                .is_some_and(|caps| caps.iter().all(serde_json::Value::is_object))
    }

    pub(super) fn valid_profile(&self) -> bool {
        match (&self.requirements, &self.document_id) {
            (Profile::Template(_), None) => self.valid_origin(),
            (Profile::Authoring(req), Some(id)) => {
                self.schema_version == 5
                    && *req == requirements()
                    && valid_id(id)
                    && *id != self.case_id
                    && *id != self.v0.snapshot_id
                    && self.v0.sha256.len() == 64
                    && hex(&self.v0.sha256)
                    && self.software_version.is_some()
                    && self.software_version == self.v0.written_with_version
                    && self.working.last_saved_with_version.is_some()
                    && (self.working.generation > 0
                        || self.working.last_saved_with_version == self.software_version)
            }
            _ => false,
        }
    }

    pub(in super::super) fn template_requirements(
        &self,
    ) -> Result<&compatibility::Requirements, Diagnostic> {
        match &self.requirements {
            Profile::Template(req) => Ok(req),
            Profile::Authoring(_) => Err(invalid()),
        }
    }

    pub(super) fn checks(&self, bytes: &[u8], software: &str) -> Vec<CaseCheck> {
        let created = self.software_version.as_deref();
        let saved = self.working.last_saved_with_version.as_deref();
        match &self.requirements {
            Profile::Template(req) => compatibility::check(
                bytes,
                req,
                created,
                saved,
                software,
                compatibility::Scope::Managed,
            ),
            Profile::Authoring(_) => {
                let (status, detail) = match self.check_inputs(bytes, software) {
                    Ok(()) => (
                        CheckStatus::Notice,
                        "PR76 工程 v4 · 待补全，可编辑与保存，暂不计算".into(),
                    ),
                    Err(error) => (CheckStatus::Blocked, error.message),
                };
                vec![
                    compatibility::version("创建软件", created, software),
                    compatibility::version("写入软件", saved, software),
                    CaseCheck {
                        label: "建模工程".into(),
                        status,
                        detail,
                    },
                ]
            }
        }
    }
}
