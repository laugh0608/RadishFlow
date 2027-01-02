//! v5 has no basis. v6 carries the working dependency and pending feed reviews.
//! The manifest version selects the profile. Never infer capabilities from
//! the presence of particular units or the absence of package metadata.
use super::*;
use rf_model::Flowsheet;
use rf_store::project_v4::{self, RequiredCapability};

// v5 omits the key, whereas v6 explicitly records null after undoing the
// first selection. A declaration never restores a live package binding.
#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
enum Dependency {
    Selected(PackageRequirement),
    Unbound,
    #[default]
    #[serde(skip)]
    Legacy,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PackageRequirement {
    package_id: String,
    package_version: String,
    payload_fingerprint: String,
    component_ids: Vec<String>,
}

impl Dependency {
    fn legacy(&self) -> bool {
        matches!(self, Self::Legacy)
    }

    fn from_flow(flow: &Flowsheet) -> Self {
        match flow.property_package_id() {
            Some(id) => Self::Selected(PackageRequirement {
                package_id: id.into(),
                package_version: PACKAGE_VERSION.into(),
                payload_fingerprint: PAYLOAD_FINGERPRINT.into(),
                component_ids: flow.components.keys().map(ToString::to_string).collect(),
            }),
            None => Self::Unbound,
        }
    }
}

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
    #[serde(default, skip_serializing_if = "Dependency::legacy")]
    package: Dependency,
}

fn requirements(package: Dependency) -> AuthoringRequirements {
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
        package,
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
            Profile::Authoring(requirements(Dependency::Legacy)),
        )?;
        record.schema_version = 5;
        record.document_id = Some(document_id);
        Ok(record)
    }

    pub(super) fn valid_profile_shape(value: &serde_json::Value) -> bool {
        let v7 = value["schemaVersion"] == 7;
        if !v7
            && value
                .get("versions")
                .and_then(|v| v.as_array())
                .is_some_and(|rows| {
                    rows.iter().any(|v| {
                        !v.is_object()
                            || ["requirements", "reviewStreams", "layoutSha256"]
                                .iter()
                                .any(|key| v.get(key).is_some())
                    })
                })
        {
            return false;
        }
        if value["schemaVersion"] == 6 || v7 {
            if !value["working"]["reviewStreams"].is_array()
                || !value["requirements"]
                    .get("package")
                    .is_some_and(|v| v.is_null() || v.is_object())
            {
                return false;
            }
        } else {
            if value["working"].get("reviewStreams").is_some()
                || value["requirements"].get("package").is_some()
            {
                return false;
            }
            if value["schemaVersion"] != 5 {
                return value.get("documentId").is_none() && Self::valid_import_shape(value);
            }
        }
        if v7
            && !value["versions"].as_array().is_some_and(|rows| {
                !rows.is_empty()
                    && rows.iter().all(|v| {
                        let req = &v["requirements"];
                        v.is_object()
                            && v["reviewStreams"].is_array()
                            && v["layoutSha256"].is_string()
                            && v["writtenWithVersion"].is_string()
                            && req.is_object()
                            && req["requiredCapabilities"]
                                .as_array()
                                .is_some_and(|a| a.iter().all(serde_json::Value::is_object))
                            && req
                                .get("package")
                                .is_some_and(|p| p.is_null() || p.is_object())
                    })
            })
        {
            return false;
        }
        (v7 || value.get("versions").is_none())
            && ["origin", "externalOrigin"]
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
            (Profile::Template(_), None) => {
                self.working.review_streams.is_none() && self.valid_origin()
            }
            (Profile::Authoring(req), Some(id)) => {
                self.valid_model(req)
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

    fn valid_model(&self, req: &AuthoringRequirements) -> bool {
        let baseline = requirements(Dependency::Legacy);
        if req.schema_version != baseline.schema_version
            || req.required_capabilities != baseline.required_capabilities
            || req.method_id != baseline.method_id
            || req.method_version != baseline.method_version
        {
            return false;
        }
        match (
            self.schema_version,
            &req.package,
            &self.working.review_streams,
        ) {
            (5, Dependency::Legacy, None) => true,
            (6 | 7, Dependency::Selected(_) | Dependency::Unbound, Some(ids))
                if self.working.generation > 0 =>
            {
                ids.iter().all(|id| !id.trim().is_empty())
                    && ids.windows(2).all(|pair| pair[0] < pair[1])
            }
            _ => false,
        }
    }

    pub(in super::super) fn reviews(&self) -> BTreeSet<String> {
        self.working
            .review_streams
            .iter()
            .flatten()
            .cloned()
            .collect()
    }

    pub(in super::super) fn update_basis(
        &mut self,
        flow: &Flowsheet,
        reviews: &BTreeSet<String>,
    ) -> Result<(), Diagnostic> {
        if self.schema_version == 5 && flow.property_package_id().is_none() {
            return if reviews.is_empty() {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        if !matches!(self.schema_version, 5..=7) {
            return Err(invalid());
        }
        self.schema_version = self.schema_version.max(6);
        self.requirements = Profile::Authoring(requirements(Dependency::from_flow(flow)));
        self.working.review_streams = Some(reviews.iter().cloned().collect());
        Ok(())
    }

    pub(super) fn check_authoring(&self, bytes: &[u8], id: &str) -> Result<(), Diagnostic> {
        let flow = authoring::checked_flow(bytes, id, false)?;
        let Profile::Authoring(req) = &self.requirements else {
            return Err(invalid());
        };
        if self.schema_version == 5 {
            return if flow.property_package_id().is_none() {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        if req.package != Dependency::from_flow(&flow) {
            return Err(Diagnostic::new(
                "studio.case.basis_mismatch",
                "工作副本与所需的内置包、版本、指纹或组分不符。请核对原件。",
            ));
        }
        for stream in self.working.review_streams.iter().flatten() {
            if flow
                .streams
                .get(&rf_types::StreamId::new(stream.as_str()))
                .is_none_or(|s| s.overall_mole_fractions.is_empty())
            {
                return Err(invalid());
            }
        }
        Ok(())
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
                    Ok(()) if self.schema_version >= 6 => (
                        CheckStatus::Notice,
                        format!(
                            "PR76 工程 v4 · 清单 v{} · {} 股物流待复核，暂不计算",
                            self.schema_version,
                            self.working.review_streams.as_ref().map_or(0, Vec::len)
                        ),
                    ),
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

impl AuthoringRequirements {
    pub(super) fn for_flow(flow: &Flowsheet) -> Self {
        requirements(Dependency::from_flow(flow))
    }

    // Verify stored requirements independently of the currently installed
    // resource. An older payload can be compared, never silently substituted.
    pub(super) fn inspect(
        &self,
        flow: &Flowsheet,
        summary: &mut ModelSummary,
    ) -> Result<bool, Diagnostic> {
        let mut expected = Self::for_flow(flow);
        let matches = self == &expected;
        if let (Dependency::Selected(saved), Dependency::Selected(package)) =
            (&self.package, &mut expected.package)
        {
            if !version_ok(&saved.package_version)
                || !saved
                    .payload_fingerprint
                    .strip_prefix("sha256:")
                    .is_some_and(|s| s.len() == 64 && hex(s))
            {
                return Err(invalid());
            }
            package.package_version.clone_from(&saved.package_version);
            package
                .payload_fingerprint
                .clone_from(&saved.payload_fingerprint);
            summary.package_version = Some(saved.package_version.clone());
            summary.payload_fingerprint = Some(saved.payload_fingerprint.clone());
        }
        if self != &expected {
            return Err(invalid());
        }
        Ok(matches)
    }
}
