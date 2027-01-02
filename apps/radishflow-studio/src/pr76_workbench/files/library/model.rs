//! Model history is independent of the fixed template's scalar projections.
//! The host keeps verified inputs for pairwise comparisons and ID reservations.
use super::*;

pub(super) struct ModelSnapshot {
    pub(super) view: ModelVersion,
    pub(super) inputs: ModelInputs,
    pub(super) layout_digest: Option<String>,
}

pub(super) struct ModelArchive {
    pub(super) versions: Vec<ModelSnapshot>,
    pub(super) base: String,
    pub(super) saved: ModelInputs,
    pub(super) summary: ModelSummary,
}

impl ModelArchive {
    pub(super) fn reserve(&self, app: &mut AppState) {
        for v in &self.versions {
            v.inputs.reserve(app);
        }
    }

    pub(super) fn matching(&self, inputs: &ModelInputs) -> Option<u32> {
        self.versions
            .iter()
            .find(|v| v.inputs == *inputs)
            .map(|v| v.view.number)
    }

    pub(super) fn version(&self, id: &str) -> Result<&ModelSnapshot, Diagnostic> {
        self.versions
            .iter()
            .find(|v| v.view.snapshot_id == id)
            .ok_or_else(invalid)
    }
}

impl Managed {
    pub(in crate::pr76_workbench) fn model_history(
        &self,
        app: &AppState,
        ready: bool,
    ) -> Option<Box<ModelHistory>> {
        let archive = self.model.as_ref()?;
        let current = ModelInputs::from_app(app, &self.review_streams);
        Some(Box::new(ModelHistory {
            base_snapshot_id: archive.base.clone(),
            versions: archive.versions.iter().map(|v| v.view.clone()).collect(),
            current: ModelSummary::from_flow(
                &app.workspace.document.flowsheet,
                &self.review_streams,
            ),
            saved: archive.summary.clone(),
            current_match: archive.matching(&current),
            saved_match: archive.matching(&archive.saved),
            current_equals_saved: current == archive.saved,
            version_id: ready.then(|| self.version_id.clone()),
            comparison: self.comparison.clone(),
        }))
    }

    pub(in crate::pr76_workbench) fn compare_models(
        &mut self,
        app: &AppState,
        left_id: String,
        right_id: String,
    ) -> Result<(), Diagnostic> {
        if left_id == right_id {
            return Err(invalid());
        }
        let archive = self.model.as_ref().ok_or_else(invalid)?;
        let current = ModelInputs::from_app(app, &self.review_streams);
        let lookup = |id: &str| match id {
            "current" => Ok(&current),
            "saved" => Ok(&archive.saved),
            _ => archive.version(id).map(|v| &v.inputs),
        };
        let rows = lookup(&left_id)?.diff(lookup(&right_id)?);
        self.comparison = Some(ModelComparison {
            left_id,
            right_id,
            rows,
        });
        Ok(())
    }
}
