//! Compare effective feed values and their distinct input sources. Only
//! the original template subset can also travel in a v1 delivery.
use super::*;
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Frozen {
    pub(super) snapshot_id: String,
    pub(super) number: u32,
    pub(super) parent_snapshot_id: String,
    pub(super) name: String,
    pub(super) note: String,
    pub(super) created_at_ms: u64,
    pub(super) software_version: String,
    pub(super) written_with_version: Option<String>,
    pub(super) sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) requirements: Option<profile::AuthoringRequirements>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) review_streams: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) layout_sha256: Option<String>,
}

fn valid_label(name: &str, note: &str) -> bool {
    name.chars().count() <= 60
        && !name.chars().any(char::is_control)
        && note.chars().count() <= 300
        && !note.chars().any(|c| c.is_control() && c != '\n')
}

impl VersionInputs {
    pub(in crate::pr76_workbench) fn from_graph(graph: &GraphView) -> Option<Self> {
        if !graph.is_sample()
            || graph.components.len() != 4
            || !["comp-a", "comp-b", "comp-c", "comp-d"]
                .iter()
                .all(|id| graph.components.iter().any(|c| c.id == *id))
            || graph
                .property_package_id
                .as_deref()
                .is_some_and(|id| id != PACKAGE_ID)
        {
            return None;
        }
        let feed = graph.units.iter().find(|u| u.id == "u-feed")?;
        let stream = graph
            .streams
            .iter()
            .find(|s| s.id == "s-feed")
            .and_then(|s| s.feed.as_ref())?;
        if stream.overall_mole_fractions.len() != graph.components.len()
            || graph
                .components
                .iter()
                .any(|c| !stream.overall_mole_fractions.contains_key(&c.id))
        {
            return None;
        }
        Some(Self {
            heater_duty_w: graph
                .units
                .iter()
                .find(|u| u.id == "u-heater")
                .and_then(|u| u.heat_duty_w)?,
            feed_temperature_k: stream.temperature_k,
            temperature_specified: feed.outlet_temperature_k.is_some(),
            feed_pressure_pa: stream.pressure_pa,
            pressure_specified: feed.outlet_pressure_pa.is_some(),
            total_molar_flow_mol_s: stream.total_molar_flow_mol_s,
            overall_mole_fractions: stream.overall_mole_fractions.clone(),
            property_package_id: graph.property_package_id.clone(),
        })
    }

    pub(in super::super) fn read(bytes: &[u8]) -> Result<Self, Diagnostic> {
        let body: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
        let flow = &body["document"]["flowsheet"];
        let stream = &flow["streams"]["s-feed"];
        let parameters = &flow["units"]["u-feed"]["parameters"];
        Ok(Self {
            heater_duty_w: body["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"]
                .as_f64()
                .ok_or_else(invalid)?,
            feed_temperature_k: stream["temperature_k"].as_f64().ok_or_else(invalid)?,
            temperature_specified: parameters.get("outlet_temperature_k").is_some(),
            feed_pressure_pa: stream["pressure_pa"].as_f64().ok_or_else(invalid)?,
            pressure_specified: parameters.get("outlet_pressure_pa").is_some(),
            total_molar_flow_mol_s: stream["total_molar_flow_mol_s"]
                .as_f64()
                .ok_or_else(invalid)?,
            overall_mole_fractions: serde::Deserialize::deserialize(
                &stream["overall_mole_fractions"],
            )
            .map_err(|_| invalid())?,
            property_package_id: flow["thermo"]["property_package_id"]
                .as_str()
                .map(str::to_owned),
        })
    }
}

impl Record {
    pub(super) fn valid_tree(&self) -> bool {
        if self.versions.is_empty() {
            return self.working.base_snapshot_id == self.v0.snapshot_id;
        }
        if self.working.generation == 0 {
            return false;
        }
        let mut seen = BTreeSet::from([&self.v0.snapshot_id]);
        for (i, v) in self.versions.iter().enumerate() {
            if v.number as usize != i + 1
                || !valid_id(&v.snapshot_id)
                || self.case_id == v.snapshot_id
                || self.document_id.as_ref() == Some(&v.snapshot_id)
                || !seen.contains(&v.parent_snapshot_id)
                || !seen.insert(&v.snapshot_id)
                || v.created_at_ms > MAX_MS
                || !valid_label(&v.name, &v.note)
                || !version_ok(&v.software_version)
                || v.written_with_version
                    .as_deref()
                    .is_some_and(|s| !version_ok(s))
                || v.sha256.len() != 64
                || !hex(&v.sha256)
            {
                return false;
            }
        }
        seen.contains(&self.working.base_snapshot_id)
    }

    pub(super) fn base_version(&self) -> u32 {
        self.versions
            .iter()
            .find(|v| v.snapshot_id == self.working.base_snapshot_id)
            .map_or(0, |v| v.number)
    }

    pub(in super::super) fn history(
        &self,
        dir: &Path,
        head: &[u8],
        initial: &[u8],
        software: &str,
    ) -> Result<HistoryView, Diagnostic> {
        self.history_with(head, initial, software, |digest| {
            checked_read(&self.body_path(dir, digest))
        })
    }

    pub(in super::super) fn history_with(
        &self,
        head: &[u8],
        initial: &[u8],
        software: &str,
        read_body: impl Fn(&str) -> Result<Vec<u8>, Diagnostic>,
    ) -> Result<HistoryView, Diagnostic> {
        let req = self.template_requirements()?;
        let initial_v1 = saved::check_project(initial).is_ok();
        // Imported V0 is the exact delivery, even after local edits. A local
        // fork instead inherits the selected managed snapshot's full feed.
        if self.external_origin.is_some() && !initial_v1 {
            return Err(invalid());
        }
        if self.origin.is_some() || self.external_origin.is_some() {
            self.check_inputs(initial, software)?;
        }
        let mut versions = vec![CaseVersion {
            snapshot_id: self.v0.snapshot_id.clone(),
            number: 0,
            parent_snapshot_id: None,
            name: "初始版本".into(),
            note: String::new(),
            created_at_ms: self.created_at_ms,
            software_version: self.software_version.clone(),
            written_with_version: self.v0.written_with_version.clone(),
            sha256: self.v0.sha256.clone(),
            inputs: VersionInputs::read(initial)?,
            can_export_v1: initial_v1,
        }];
        for v in &self.versions {
            let bytes = read_body(&v.sha256)?;
            if sha256_hex(&bytes) != v.sha256 {
                return Err(invalid());
            }
            self.check_inputs(&bytes, software)?;
            let inputs = VersionInputs::read(&bytes)?;
            if versions.iter().any(|old| old.inputs == inputs) {
                return Err(invalid());
            }
            versions.push(CaseVersion {
                snapshot_id: v.snapshot_id.clone(),
                number: v.number,
                parent_snapshot_id: Some(v.parent_snapshot_id.clone()),
                name: v.name.clone(),
                note: v.note.clone(),
                created_at_ms: v.created_at_ms,
                software_version: Some(v.software_version.clone()),
                written_with_version: v.written_with_version.clone(),
                sha256: v.sha256.clone(),
                inputs,
                can_export_v1: saved::check_project(&bytes).is_ok(),
            });
        }
        let saved = VersionInputs::read(head)?;
        Ok(HistoryView {
            base_snapshot_id: self.working.base_snapshot_id.clone(),
            versions,
            current: saved.clone(),
            saved,
            package_version: req.package_version.clone(),
            payload_fingerprint: req.payload_fingerprint.clone(),
        })
    }

    pub(in super::super) fn check_inputs(
        &self,
        bytes: &[u8],
        software: &str,
    ) -> Result<(), Diagnostic> {
        if let Some(id) = &self.document_id {
            return self.check_authoring(bytes, id);
        }
        if compatibility::check(
            bytes,
            self.template_requirements()?,
            None,
            None,
            software,
            compatibility::Scope::Managed,
        )
        .iter()
        .any(|r| matches!(r.status, CheckStatus::Blocked | CheckStatus::Unknown))
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(in super::super) fn freeze(
        &mut self,
        digest: String,
        writer: Option<String>,
        software: &str,
        name: &str,
        note: &str,
    ) -> Result<(), Diagnostic> {
        let name = name.trim();
        let note = note.trim();
        if !valid_label(name, note) {
            return Err(Diagnostic::new(
                "studio.case.version_label",
                "版本名称最多 60 个字符，说明最多 300 个字符，仅说明允许换行。",
            ));
        }
        let id = new_id()?;
        self.versions.push(Frozen {
            snapshot_id: id.clone(),
            number: self.versions.len() as u32 + 1,
            parent_snapshot_id: self.working.base_snapshot_id.clone(),
            name: name.into(),
            note: note.into(),
            created_at_ms: now()?.as_millis() as u64,
            software_version: software.into(),
            written_with_version: writer,
            sha256: digest,
            requirements: None,
            review_streams: None,
            layout_sha256: None,
        });
        if self.schema_version == 1 {
            self.schema_version = 2;
        }
        self.working.base_snapshot_id = id;
        Ok(())
    }

    pub(in super::super) fn select(&mut self, version: &CaseVersion) -> Result<(), Diagnostic> {
        self.working.base_snapshot_id = version.snapshot_id.clone();
        self.advance(version.sha256.clone(), version.written_with_version.clone())
    }
}
