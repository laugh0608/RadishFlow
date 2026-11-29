//! Write one independent case input back to the exact v4 document under review.
use super::super::{STUDIO_REVIEW_FLOW_SUPPORT, h3_flow_review::EQUIPMENT_SUPPORT};
use super::StudioH3Review;
use rf_model::equipment::EquipmentTask;
use rf_store::{
    FileOverwritePolicy,
    project_v4::{self, ProjectV4Read},
};
use rf_types::{RfError, RfResult};
use rf_ui::engineering::EquipmentCaseKey;
use std::time::SystemTime;

impl StudioH3Review {
    pub fn save_independent_cold_flow(
        &self,
        member: &EquipmentCaseKey,
        molar_flow_mol_s: f64,
    ) -> RfResult<()> {
        if self.schema_version != project_v4::VERSION {
            return Err(RfError::invalid_input(
                "cold inlet editing requires a v4 project",
            ));
        }
        if !molar_flow_mol_s.is_finite() || molar_flow_mol_s <= 0.0 {
            return Err(RfError::invalid_input(
                "cold inlet molar flow must be finite and positive",
            ));
        }

        let ProjectV4Read::Editable(mut project) = project_v4::parse_with_equipment_support(
            &self.original_json,
            STUDIO_REVIEW_FLOW_SUPPORT,
            EQUIPMENT_SUPPORT,
        )?
        else {
            return Err(RfError::invalid_input("unsupported project capabilities"));
        };
        let task = project
            .engineering
            .iter_mut()
            .flat_map(|inputs| &mut inputs.tasks)
            .find_map(|entry| match entry {
                EquipmentTask::ConcentricTubeRating(task)
                    if task.id == member.task_id && task.case.id == member.case_id =>
                {
                    Some(task)
                }
                _ => None,
            })
            .ok_or_else(|| RfError::invalid_input("selected H3 case is missing"))?;
        if task.case.flow_association.is_some() {
            return Err(RfError::invalid_input(
                "linked inlets are supplied by the flowsheet",
            ));
        }
        if task.case.cold.inlet.molar_flow_mol_s == Some(molar_flow_mol_s) {
            return Err(RfError::invalid_input("cold inlet molar flow is unchanged"));
        }
        task.case.cold.inlet.molar_flow_mol_s = Some(molar_flow_mol_s);
        for revision in [
            &mut task.case.revision,
            &mut task.revision,
            &mut project.document.revision,
        ] {
            *revision = revision.checked_add(1).ok_or_else(|| {
                RfError::invalid_input("project, task or case revision exhausted")
            })?;
        }
        project.document.metadata.updated_at =
            SystemTime::now().max(project.document.metadata.updated_at);
        let write = project_v4::prepare_write_with_equipment_support(
            &self.source,
            &ProjectV4Read::Editable(project),
            FileOverwritePolicy::Allow,
            STUDIO_REVIEW_FLOW_SUPPORT,
            EQUIPMENT_SUPPORT,
        )?;
        if write.target_fingerprint() != Some(self.file_sha256()) {
            return Err(
                RfError::invalid_input("the source file changed after opening")
                    .with_diagnostic_code("store.project.save_target_changed"),
            );
        }
        project_v4::write_prepared(&write, false)
    }
}
