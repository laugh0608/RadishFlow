use super::{InputEditCheckpoint, ProjectPresentationState, WorkspaceState};
use crate::engineering::EngineeringCheckpoint;
use crate::flow_plan::{FlowPlanEditContext, FlowPlanGeneration};
use crate::variable_browser::VariableWatchList;
use std::ffi::OsString;
use std::path::PathBuf;

/// Workspace state covered by a departure confirmation. The caller owns the
/// pending action and must check any external file separately before writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDepartureCheckpoint {
    inputs: InputEditCheckpoint,
    plan: FlowPlanEditContext,
    plan_draft: FlowPlanGeneration,
    presentation: ProjectPresentationState,
    engineering: EngineeringCheckpoint,
    equipment_editor: EngineeringCheckpoint,
    watch_list: VariableWatchList,
    saved_revision: Option<u64>,
    saved_file_sha256: Option<String>,
    project_path: Option<OsString>,
}

impl WorkspaceState {
    pub fn project_departure_checkpoint(&self) -> ProjectDepartureCheckpoint {
        ProjectDepartureCheckpoint {
            inputs: self.input_edit_checkpoint(),
            plan: FlowPlanEditContext::capture(self),
            plan_draft: self.flow_plan.draft_generation().clone(),
            presentation: self.project_presentation.clone(),
            engineering: self.engineering.checkpoint(),
            equipment_editor: self.equipment_editor.checkpoint(),
            watch_list: self.variable_watch_list.clone(),
            saved_revision: self.last_saved_revision,
            saved_file_sha256: self.last_saved_file_sha256.clone(),
            // Preserve the exact native spelling, including non-Unicode data
            // and separators that Path equality would normalize.
            project_path: self.document_path.clone().map(PathBuf::into_os_string),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engineering::EngineeringSession;
    use crate::flow_plan::FlowPlanDraft;
    use crate::{DocumentMetadata, FlowsheetDocument, ProjectPresentationCommand};
    use rf_model::Flowsheet;
    use rf_types::units::DisplayUnitSet;
    use std::time::UNIX_EPOCH;

    fn workspace() -> WorkspaceState {
        WorkspaceState::new(
            FlowsheetDocument::new(
                Flowsheet::new("departure"),
                DocumentMetadata::new("doc", "Departure", UNIX_EPOCH),
            ),
            &Default::default(),
        )
    }

    #[test]
    fn transaction_and_run_revocation_keep_consent_but_a_new_session_does_not() {
        let mut original = workspace();
        original.mark_saved("project.rfproj.json");
        let checkpoint = original.project_departure_checkpoint();
        let mut copy = original.clone();
        copy.revoke_flow_run_acceptance();
        assert_eq!(copy.project_departure_checkpoint(), checkpoint);
        copy.reset_flow_run_session();
        assert_ne!(copy.project_departure_checkpoint(), checkpoint);
    }

    #[test]
    fn discarding_a_plan_draft_or_undoing_display_edits_does_not_restore_consent() {
        let original = workspace();
        let checkpoint = original.project_departure_checkpoint();
        let mut plan = original.clone();
        let draft = FlowPlanDraft::new(&plan, plan.flow_plan.current().clone());
        plan.flow_plan.set_draft(draft);
        plan.flow_plan.discard_draft();
        assert_eq!(plan.project_save_state(), original.project_save_state());
        assert_ne!(plan.project_departure_checkpoint(), checkpoint);

        let mut display = original.clone();
        assert!(
            display
                .project_presentation
                .apply(ProjectPresentationCommand::Apply(
                    DisplayUnitSet::engineering(),
                ))
        );
        assert!(
            display
                .project_presentation
                .apply(ProjectPresentationCommand::Undo)
        );
        assert_eq!(display.project_save_state(), original.project_save_state());
        assert_ne!(display.project_departure_checkpoint(), checkpoint);
    }

    #[test]
    fn engineering_editor_and_watch_list_baselines_are_independent() {
        let original = workspace();
        let checkpoint = original.project_departure_checkpoint();
        let mut equipment = original.clone();
        equipment.engineering =
            EngineeringSession::new(original.document.metadata.document_id.clone());
        assert_ne!(equipment.project_departure_checkpoint(), checkpoint);

        let mut editor = original.clone();
        editor.equipment_editor = Default::default();
        assert_ne!(editor.project_departure_checkpoint(), checkpoint);

        let mut watched = original.clone();
        watched.variable_watch_list = VariableWatchList::from_saved(Some(Vec::new()));
        assert_eq!(watched.project_save_state(), original.project_save_state());
        assert_ne!(watched.project_departure_checkpoint(), checkpoint);
    }

    #[test]
    fn saved_revision_and_exact_path_spelling_are_checked_independently() {
        let mut workspace = workspace();
        let unsaved = workspace.project_departure_checkpoint();
        workspace.last_saved_revision = Some(workspace.document.revision);
        let saved = workspace.project_departure_checkpoint();
        assert_ne!(saved, unsaved);
        workspace.document_path = Some("dir/case".into());
        let named = workspace.project_departure_checkpoint();
        assert_ne!(named, saved);
        for spelling in ["dir/./case", "dir//case"] {
            let path = PathBuf::from(spelling);
            assert_eq!(path, PathBuf::from("dir/case"));
            workspace.document_path = Some(path);
            assert_ne!(workspace.project_departure_checkpoint(), named);
        }
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn distinct_native_names_with_the_same_display_text_invalidate_consent() {
        #[cfg(unix)]
        let names = {
            use std::os::unix::ffi::OsStringExt;
            [0x80, 0x81].map(|byte| OsString::from_vec(vec![byte]))
        };
        #[cfg(windows)]
        let names = {
            use std::os::windows::ffi::OsStringExt;
            [0xd800, 0xd801].map(|unit| OsString::from_wide(&[unit]))
        };
        let mut workspace = workspace();
        let [first, second] = names.map(PathBuf::from);
        assert_eq!(first.display().to_string(), second.display().to_string());
        workspace.document_path = Some(first);
        let checkpoint = workspace.project_departure_checkpoint();
        workspace.document_path = Some(second);
        assert_ne!(workspace.project_departure_checkpoint(), checkpoint);
    }
}
