use super::*;

/// A confirmation covers a particular open document, physical input and set of edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputEditCheckpoint {
    source: InputSource,
    fields: BTreeMap<String, InputEditVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InputSource {
    Workspace(
        rf_app::DocumentInputVersion,
        Option<crate::flow_plan::FlowPlanGeneration>,
    ),
    Detached {
        document_id: String,
        revision: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InputEditVersion {
    Numeric(rf_app::NumericEditVersion),
    Text(FieldDraft<String>),
    Number(FieldDraft<String>),
    Choice(FieldDraft<String>),
}

impl InputEditCheckpoint {
    /// Capture a detached snapshot for comparisons only. Identifiers and revision
    /// alone cannot authorize discards. Use [WorkspaceState::input_edit_checkpoint]
    /// to request confirmation for a live workspace.
    pub fn capture(
        document_id: impl Into<String>,
        revision: u64,
        fields: &BTreeMap<String, DraftValue>,
    ) -> Self {
        Self::from_fields(
            InputSource::Detached {
                document_id: document_id.into(),
                revision,
            },
            fields,
        )
    }

    fn from_fields(source: InputSource, fields: &BTreeMap<String, DraftValue>) -> Self {
        Self {
            source,
            fields: fields
                .iter()
                .map(|(key, value)| {
                    let version = match value {
                        DraftValue::Numeric(session) => {
                            InputEditVersion::Numeric(session.version().clone())
                        }
                        DraftValue::Text(draft) => InputEditVersion::Text(draft.clone()),
                        DraftValue::Number(draft) => InputEditVersion::Number(draft.clone()),
                        DraftValue::Choice(draft) => InputEditVersion::Choice(draft.clone()),
                    };
                    (key.clone(), version)
                })
                .collect(),
        }
    }

    pub fn matches(&self, workspace: &WorkspaceState) -> bool {
        *self == workspace.input_edit_checkpoint()
    }
}

impl WorkspaceState {
    pub fn input_edit_checkpoint(&self) -> InputEditCheckpoint {
        InputEditCheckpoint::from_fields(
            InputSource::Workspace(
                self.flow_run_acceptance.input_version(&self.document),
                matches!(
                    self.flow_plan.current(),
                    crate::flow_plan::FlowPlanConfiguration::Pr76 { .. }
                )
                .then(|| self.flow_plan.generation().clone()),
            ),
            &self.drafts.fields,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputDiscardScope {
    All,
    Object(InspectorTarget),
}

impl InputDiscardScope {
    pub fn includes(&self, key: &str, value: &DraftValue) -> bool {
        let Self::Object(target) = self else {
            return true;
        };
        match value {
            DraftValue::Numeric(session) => match (target, &session.variable().object) {
                (InspectorTarget::Unit(a), crate::variable_browser::ObjectId::Unit(b)) => a == b,
                (InspectorTarget::Stream(a), crate::variable_browser::ObjectId::Stream(b)) => {
                    a == b
                }
                _ => false,
            },
            _ => match target {
                InspectorTarget::Unit(id) => {
                    unit_inspector_draft_key_parts(key).is_some_and(|(owner, _)| owner == *id)
                }
                InspectorTarget::Stream(id) => {
                    stream_inspector_draft_key_parts(key).is_some_and(|(owner, _)| owner == *id)
                }
            },
        }
    }

    pub fn pending_keys(&self, fields: &BTreeMap<String, DraftValue>) -> Vec<String> {
        fields
            .iter()
            .filter(|(key, value)| {
                self.includes(key, value)
                    && !matches!(value, DraftValue::Numeric(session) if !session.is_pending())
            })
            .map(|(key, _)| key.clone())
            .collect()
    }
}

impl AppState {
    /// Stage a document operation on an isolated application value. Only a successful
    /// document transaction publishes both the operation and the approved discard.
    /// This is for confirmed GUI operations, never a bypass on public variable writes.
    pub fn apply_with_confirmed_input_discard<T>(
        &mut self,
        checkpoint: &InputEditCheckpoint,
        scope: &InputDiscardScope,
        operation: impl FnOnce(&mut AppState) -> RfResult<T>,
    ) -> RfResult<T> {
        if !checkpoint.matches(&self.workspace) {
            return Err(RfError::invalid_input(
                "input discard confirmation is stale; review affected inputs again",
            ));
        }
        let mut candidate = self.clone();
        candidate
            .workspace
            .drafts
            .fields
            .retain(|key, value| !scope.includes(key, value));
        let outcome = operation(&mut candidate)?;
        if candidate.workspace.document.revision == self.workspace.document.revision
            && !(matches!(
                self.workspace.flow_plan.current(),
                crate::flow_plan::FlowPlanConfiguration::Pr76 { .. }
            ) && self.workspace.flow_plan.generation()
                != candidate.workspace.flow_plan.generation()
                && self.workspace.command_history.cursor
                    != candidate.workspace.command_history.cursor)
        {
            return Err(RfError::invalid_input(
                "the requested operation made no document change; inputs were preserved",
            ));
        }
        // Existing engineering commands invalidate legacy name/composition drafts.
        // A scoped confirmation may not discard those belonging to another object.
        for (key, value) in &self.workspace.drafts.fields {
            if !scope.includes(key, value) {
                candidate
                    .workspace
                    .drafts
                    .fields
                    .entry(key.clone())
                    .or_insert_with(|| value.clone());
            }
        }
        candidate.workspace.refresh_numeric_edits();
        *self = candidate;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variable_browser::{ObjectId, VariableField, VariableId, VariableSection};
    use crate::{CommandHistoryEntry, DocumentMetadata};
    use rf_types::units::MeasurementUnit;
    use std::time::UNIX_EPOCH;

    fn new_app() -> AppState {
        let mut flowsheet = Flowsheet::new("input protection");
        flowsheet
            .insert_stream(MaterialStreamState::new("s", "Feed"))
            .unwrap();
        AppState::new(FlowsheetDocument::new(
            flowsheet,
            DocumentMetadata::new("doc", "Test", UNIX_EPOCH),
        ))
    }

    fn edited_app() -> (AppState, VariableId) {
        let mut app = new_app();
        let variable = VariableId {
            document: "doc".into(),
            object: ObjectId::Stream("s".into()),
            section: VariableSection::Inputs,
            field: VariableField::Pressure,
        };
        app.begin_numeric_edit(variable.clone(), Some(MeasurementUnit::Bar))
            .unwrap();
        let generation = app.workspace.numeric_edit(&variable).unwrap().generation();
        app.edit_numeric(
            &variable,
            generation,
            NumericEditEvent::ReplaceText("1e-".into()),
        )
        .unwrap();
        (app, variable)
    }

    fn select_package(mut app: AppState, package: &str) -> AppState {
        app.set_flowsheet_property_package_id(Some(package.into()), UNIX_EPOCH)
            .unwrap();
        app
    }

    fn pressure(mut app: AppState, text: &str) -> AppState {
        app.focus_inspector_target(InspectorTarget::Stream("s".into()));
        app.update_stream_inspector_draft(&"s".into(), StreamInspectorDraftField::PressurePa, text)
            .unwrap();
        app
    }

    fn reject_foreign_undo(a: &AppState, mut b: AppState) {
        let guard = a.workspace.input_edit_checkpoint();
        let mut receipt = b.prepare_flow_run().into_receipt();
        let before = b.clone();
        let result =
            b.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
                candidate.undo_document_command(UNIX_EPOCH)
            });
        assert!(result.unwrap_err().message().contains("stale"));
        assert_eq!(b, before);
        assert!(!guard.matches(&b.workspace));
        assert_ne!(guard, b.workspace.input_edit_checkpoint());
        assert_ne!(
            a.workspace.project_departure_checkpoint(),
            b.workspace.project_departure_checkpoint()
        );
        assert_eq!(
            b.accept_flow_run(&mut receipt),
            crate::FlowRunDisposition::Applied
        );
    }

    #[test]
    fn independent_sessions_reject_consent_with_the_same_id_revision_and_generation() {
        let a = select_package(new_app(), "a");
        let b = select_package(new_app(), "a");
        reject_foreign_undo(&a, b.clone());
        let a = pressure(a, "1e-");
        for text in ["1e-", "2e-"] {
            reject_foreign_undo(&a, pressure(b.clone(), text));
        }
    }

    #[test]
    fn transaction_branches_reject_other_formal_inputs_at_the_same_revision() {
        let base = new_app();
        let a = select_package(base.clone(), "a");
        let b = select_package(base, "b");
        reject_foreign_undo(&a, b.clone());
        reject_foreign_undo(&pressure(a, "1e-"), pressure(b, "1e-"));
    }

    #[test]
    fn transaction_branches_with_the_same_input_reject_independent_numeric_edits() {
        let base = pressure(select_package(new_app(), "a"), "1e-");
        let a = pressure(base.clone(), "3e-");
        for text in ["4e-", "3e-"] {
            let b = pressure(base.clone(), text);
            assert!(
                a.flow_run_qualification()
                    .same_input(&b.flow_run_qualification())
            );
            reject_foreign_undo(&a, b);
        }
        reject_foreign_undo(&base, a);
    }

    #[test]
    fn detached_snapshots_are_comparable_but_cannot_authorize_a_discard() {
        let mut app = pressure(select_package(new_app(), "a"), "1e-");
        let before = app.clone();
        let guard = InputEditCheckpoint::capture("doc", 1, &app.workspace.drafts.fields);
        assert_eq!(
            guard,
            InputEditCheckpoint::capture("doc", 1, &before.workspace.drafts.fields)
        );
        assert!(!guard.matches(&app.workspace));
        assert!(
            app.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
                candidate.undo_document_command(UNIX_EPOCH)
            })
            .is_err()
        );
        assert_eq!(app, before);
    }

    #[test]
    fn unchanged_transaction_keeps_consent_after_revoking_run_acceptance() {
        let app = pressure(select_package(new_app(), "a"), "1e-");
        let guard = app.workspace.input_edit_checkpoint();
        let mut copy = app.clone();
        assert!(guard.matches(&copy.workspace));
        copy.workspace.revoke_flow_run_acceptance();
        assert!(guard.matches(&copy.workspace));
        assert_eq!(
            app.workspace.project_departure_checkpoint(),
            copy.workspace.project_departure_checkpoint()
        );
        copy.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
            candidate.undo_document_command(UNIX_EPOCH)
        })
        .unwrap()
        .unwrap();
        assert_eq!(copy.workspace.document.revision, 2);
        assert!(copy.workspace.drafts.fields.is_empty());
    }

    #[test]
    fn failed_or_empty_operation_preserves_input_units_history_and_document() {
        let (mut app, _) = edited_app();
        let before = app.clone();
        let guard = app.workspace.input_edit_checkpoint();
        assert!(
            app.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
                candidate.delete_stream_and_connections(&"s".into(), UNIX_EPOCH)?;
                Err::<(), _>(RfError::invalid_input("operation rejected"))
            })
            .is_err()
        );
        assert_eq!(app, before);
        assert!(
            app.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
                candidate.undo_document_command(UNIX_EPOCH)
            })
            .is_err()
        );
        assert_eq!(app, before);
    }

    fn edited_app_without_history_snapshots() -> AppState {
        let (mut app, _) = edited_app();
        app.workspace
            .command_history
            .record(CommandHistoryEntry::new(
                1,
                DocumentCommand::DeleteStream {
                    stream_id: "s".into(),
                },
            ));
        app
    }

    #[test]
    fn pending_numeric_input_blocks_history_before_empty_or_missing_snapshot_checks() {
        let mut app = edited_app_without_history_snapshots();
        for cursor in [0, 1] {
            app.workspace.command_history.cursor = cursor;
            let before = app.clone();
            for replay in [
                AppState::undo_document_command,
                AppState::redo_document_command,
            ] {
                let error = replay(&mut app, UNIX_EPOCH).unwrap_err();
                assert_eq!(error.code(), rf_types::ErrorCode::InvalidInput);
                assert_eq!(
                    error.message(),
                    "finish or discard numeric edits before applying engineering history"
                );
                assert_eq!(app, before);
            }
        }
    }

    #[test]
    fn missing_history_snapshots_roll_back_confirmed_numeric_discard() {
        let mut app = edited_app_without_history_snapshots();
        let checkpoint = app.workspace.input_edit_checkpoint();
        for direction in [
            DocumentHistoryDirection::Undo,
            DocumentHistoryDirection::Redo,
        ] {
            let before = app.clone();
            let error = app
                .apply_with_confirmed_input_discard(
                    &checkpoint,
                    &InputDiscardScope::All,
                    |candidate| {
                        assert!(candidate.workspace.drafts.fields.is_empty());
                        match direction {
                            DocumentHistoryDirection::Undo => {
                                candidate.undo_document_command(UNIX_EPOCH)
                            }
                            DocumentHistoryDirection::Redo => {
                                candidate.redo_document_command(UNIX_EPOCH)
                            }
                        }
                    },
                )
                .unwrap_err();
            assert!(error.message().contains("snapshot"));
            assert_eq!(app, before);
            if direction == DocumentHistoryDirection::Undo {
                app.workspace.command_history.step_undo().unwrap();
            }
        }
    }

    #[test]
    fn edit_then_undo_to_identical_text_invalidates_confirmation() {
        let (mut app, variable) = edited_app();
        let guard = app.workspace.input_edit_checkpoint();
        let departure = app.workspace.project_departure_checkpoint();
        for event in [
            NumericEditEvent::ReplaceText("2".into()),
            NumericEditEvent::Undo,
        ] {
            let generation = app.workspace.numeric_edit(&variable).unwrap().generation();
            app.edit_numeric(&variable, generation, event).unwrap();
        }
        let before = app.clone();
        assert_eq!(
            app.workspace.numeric_edit(&variable).unwrap().raw_text(),
            "1e-"
        );
        assert_ne!(app.workspace.project_departure_checkpoint(), departure);
        assert!(
            app.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
                candidate.delete_stream_and_connections(&"s".into(), UNIX_EPOCH)
            })
            .is_err()
        );
        assert_eq!(app, before);
    }

    #[test]
    fn object_deletion_preserves_other_objects_numeric_and_text_drafts() {
        let (mut app, variable) = edited_app();
        app.workspace
            .document
            .flowsheet
            .insert_stream(MaterialStreamState::new("other", "Other"))
            .unwrap();
        app.focus_inspector_target(InspectorTarget::Stream("other".into()));
        app.update_stream_inspector_draft(
            &"other".into(),
            StreamInspectorDraftField::Name,
            "unfinished name",
        )
        .unwrap();
        let drafts = app.workspace.drafts.fields.clone();
        let guard = app.workspace.input_edit_checkpoint();
        app.apply_with_confirmed_input_discard(
            &guard,
            &InputDiscardScope::Object(InspectorTarget::Stream("other".into())),
            |candidate| candidate.delete_stream_and_connections(&"other".into(), UNIX_EPOCH),
        )
        .unwrap();
        assert_eq!(
            app.workspace.numeric_edit(&variable).unwrap().raw_text(),
            "1e-"
        );
        assert_eq!(
            app.workspace.numeric_edit(&variable).unwrap().input_unit(),
            MeasurementUnit::Bar
        );
        assert_eq!(app.workspace.drafts.fields.len(), drafts.len() - 1);
        let guard = app.workspace.input_edit_checkpoint();
        app.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
            candidate.undo_document_command(UNIX_EPOCH)
        })
        .unwrap();
        assert!(app.workspace.drafts.fields.is_empty());
        assert!(
            app.workspace
                .document
                .flowsheet
                .streams
                .contains_key(&"other".into())
        );
        assert!(
            app.apply_with_confirmed_input_discard(&guard, &InputDiscardScope::All, |candidate| {
                candidate.redo_document_command(UNIX_EPOCH)
            })
            .is_err()
        );
    }
}
