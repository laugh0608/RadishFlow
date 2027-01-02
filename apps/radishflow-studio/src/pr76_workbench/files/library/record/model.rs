//! The working declaration never serves as the dependency record of a branch.
//! V0 is always the verified, empty, unbound initial document.
use super::*;
use crate::pr76_workbench::files::library::model::ModelSnapshot;

impl Record {
    pub(in super::super) fn model_archive(
        &self,
        dir: &Path,
        initial: &[u8],
        head: &[u8],
        entry: &mut CaseEntry,
    ) -> Result<Option<Arc<ModelArchive>>, Diagnostic> {
        let Some(id) = &self.document_id else {
            return Ok(None);
        };
        if entry.preview_id.is_none() {
            return Ok(None);
        }
        let empty = BTreeSet::new();
        let mut versions = vec![ModelSnapshot {
            view: ModelVersion {
                snapshot_id: self.v0.snapshot_id.clone(),
                number: 0,
                parent_snapshot_id: None,
                name: "初始版本".into(),
                note: String::new(),
                created_at_ms: self.created_at_ms,
                software_version: self.software_version.clone().ok_or_else(invalid)?,
                written_with_version: self.v0.written_with_version.clone().ok_or_else(invalid)?,
                sha256: self.v0.sha256.clone(),
                layout: VersionLayout::Missing,
                dependency_matches: true,
                inputs: ModelSummary::from_flow(
                    &authoring::checked_flow(initial, id, true)?,
                    &empty,
                ),
            },
            inputs: ModelInputs::read(initial, &empty)?,
            layout_digest: None,
        }];
        for v in &self.versions {
            let bytes = checked_read(&self.body_path(dir, &v.sha256))?;
            if sha256_hex(&bytes) != v.sha256 {
                return Err(invalid());
            }
            let flow = authoring::checked_flow(&bytes, id, false)?;
            let ids = v.review_streams.as_ref().ok_or_else(invalid)?;
            if !ids.windows(2).all(|pair| pair[0] < pair[1])
                || ids.iter().any(|key| {
                    flow.streams
                        .get(&rf_types::StreamId::new(key.as_str()))
                        .is_none_or(|s| s.overall_mole_fractions.is_empty())
                })
            {
                return Err(invalid());
            }
            let reviews = ids.iter().cloned().collect();
            let mut inputs = ModelInputs::read(&bytes, &reviews)?;
            let mut summary = ModelSummary::from_flow(&flow, &reviews);
            let dependency_matches = v
                .requirements
                .as_ref()
                .ok_or_else(invalid)?
                .inspect(&flow, &mut summary)?;
            if let (Some(version), Some(fingerprint)) =
                (&summary.package_version, &summary.payload_fingerprint)
            {
                inputs = inputs.with_package(version, fingerprint);
            }
            if versions.iter().any(|old| old.inputs == inputs) {
                return Err(invalid());
            }
            let digest = v
                .layout_sha256
                .as_deref()
                .filter(|s| s.len() == 64 && hex(s))
                .ok_or_else(invalid)?;
            let layout = layout::frozen_status(dir, self, digest, &v.sha256, &flow);
            versions.push(ModelSnapshot {
                view: ModelVersion {
                    snapshot_id: v.snapshot_id.clone(),
                    number: v.number,
                    parent_snapshot_id: Some(v.parent_snapshot_id.clone()),
                    name: v.name.clone(),
                    note: v.note.clone(),
                    created_at_ms: v.created_at_ms,
                    software_version: v.software_version.clone(),
                    written_with_version: v.written_with_version.clone().ok_or_else(invalid)?,
                    sha256: v.sha256.clone(),
                    layout,
                    dependency_matches,
                    inputs: summary,
                },
                inputs,
                layout_digest: v.layout_sha256.clone(),
            });
        }
        let reviews = self.reviews();
        let saved = ModelInputs::read(head, &reviews)?;
        let mut numbers = std::collections::BTreeMap::new();
        let mut lineage = Vec::with_capacity(versions.len() + 1);
        for (index, version) in versions.iter().enumerate() {
            let parent = match &version.view.parent_snapshot_id {
                Some(id) => Some(*numbers.get(id.as_str()).ok_or_else(invalid)?),
                None => None,
            };
            numbers.insert(version.view.snapshot_id.as_str(), index);
            lineage.push((&version.inputs, parent));
        }
        lineage.push((&saved, Some(entry.base_version as usize)));
        if !ModelInputs::valid_lineage(lineage) {
            return Err(Diagnostic::new(
                "studio.case.object_identity",
                "无法确认历史设备或流股的创建身份，请核对版本分支。",
            ));
        }
        let summary = ModelSummary::from_flow(&authoring::checked_flow(head, id, false)?, &reviews);
        if self.schema_version == 7 {
            entry.differs_from_v0 = versions[0].inputs != saved;
            entry.differs_from_base = versions[entry.base_version as usize].inputs != saved;
        }
        Ok(Some(Arc::new(ModelArchive {
            versions,
            base: self.working.base_snapshot_id.clone(),
            saved,
            summary,
        })))
    }

    pub(in super::super) fn freeze_input(
        &mut self,
        body: &[u8],
        writer: Option<String>,
        software: &str,
        label: (&str, &str),
        reviews: &BTreeSet<String>,
        layout_digest: String,
    ) -> Result<(), Diagnostic> {
        let id = self.document_id.as_deref().ok_or_else(invalid)?;
        let flow = authoring::checked_flow(body, id, false)?;
        self.freeze(sha256_hex(body), writer, software, label.0, label.1)?;
        let v = self.versions.last_mut().ok_or_else(invalid)?;
        v.requirements = Some(profile::AuthoringRequirements::for_flow(&flow));
        v.review_streams = Some(reviews.iter().cloned().collect());
        v.layout_sha256 = Some(layout_digest);
        self.schema_version = 7;
        Ok(())
    }

    pub(in super::super) fn select_model(
        &mut self,
        version: &ModelVersion,
    ) -> Result<(), Diagnostic> {
        self.working.base_snapshot_id = version.snapshot_id.clone();
        self.advance(
            version.sha256.clone(),
            Some(version.written_with_version.clone()),
        )
    }

    pub(in super::super) fn frozen_layouts(&self, dir: &Path) -> impl Iterator<Item = PathBuf> {
        self.versions
            .iter()
            .filter_map(|v| v.layout_sha256.as_deref())
            .map(|digest| layout::frozen_path(dir, digest))
    }
}
