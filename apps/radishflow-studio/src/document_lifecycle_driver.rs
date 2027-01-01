pub(crate) mod flow_plan;
pub(crate) mod h3_flow_review;
mod h3_review;
mod object_identities;
mod plan_save;
mod pr76_edit;
pub(crate) use plan_save::prepare_studio_flow_plan_save;
pub(crate) use pr76_edit::validate_graph as validate_pr76_graph;
pub use pr76_edit::{
    blank_pr76_app, open_for_editing as open_studio_project_for_editing,
    read_studio_project_for_editing,
};
#[cfg(test)]
mod watch_list_tests;
pub use flow_plan::StudioReadOnlyProject;
pub use h3_flow_review::{
    H3AssociationPreviewState, H3AssociationSaveTarget, H3FlowPreview, H3FlowRating, H3FlowReview,
    H3FlowReviewPhase, H3FlowReviewResult, H3FlowStream, H3PureWaterQualification,
    H3WaterPropertySource, PreparedH3FlowAssociationSave, StudioH3AssociationEditor,
    StudioH3FlowReview,
};
pub use h3_review::StudioH3Review;
pub use object_identities::{
    PreparedObjectIdentityInitialization, prepare_object_identity_initialization,
};
pub use plan_save::{
    PreparedFlowPlanSave, PreparedMixedRecycleSave, prepare_mixed_recycle_save,
    prepare_mixed_serial_recycle_save, prepare_product_composition_save,
};
use rf_store::project_v3::EquipmentSupport;
use std::path::{Path, PathBuf};

use rf_app::{DocumentMetadata, FlowsheetDocument};
use rf_store::project_v4::ObjectIdentitySupport;
use rf_store::{StoredDocumentMetadata, StoredProjectFile, read_project_file, write_project_file};
use rf_types::{RfError, RfResult};
use rf_ui::{AppLogLevel, AppState};

pub const FILE_SAVE_COMMAND_ID: &str = "file.save";
pub const FILE_SAVE_AS_COMMAND_ID: &str = "file.save_as";

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectDraftCheckpoint {
    inspector: rf_ui::InputEditCheckpoint,
    plan: rf_ui::flow_plan::FlowPlanGeneration,
    equipment: rf_ui::engineering::EngineeringCheckpoint,
}

impl ProjectDraftCheckpoint {
    fn capture(workspace: &rf_ui::WorkspaceState) -> Self {
        Self {
            inspector: workspace.input_edit_checkpoint(),
            plan: workspace.flow_plan.draft_generation().clone(),
            equipment: workspace.equipment_editor.checkpoint(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioDocumentLifecycleCommand {
    Save,
    SaveAs {
        path: PathBuf,
    },
    /// Explicit caller consent to add format or equipment capability.
    SaveUpgraded {
        path: PathBuf,
    },
    SaveMixedRecycle {
        prepared: Box<PreparedMixedRecycleSave>,
        capability_confirmed: bool,
    },
    SavePreparedFlowPlan {
        prepared: Box<PreparedFlowPlanSave>,
        capability_confirmed: bool,
    },
    InitializeObjectIdentities(Box<PreparedObjectIdentityInitialization>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioDocumentLifecycleAction {
    Save,
    SaveAs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentLifecycleOutcome {
    pub action: StudioDocumentLifecycleAction,
    pub path: PathBuf,
    pub revision: u64,
    pub last_saved_revision: Option<u64>,
    pub has_unsaved_changes: bool,
    pub save_state: rf_ui::ProjectSaveState,
}

/// Parsed opening decision. Unsupported equipment never enters an editable runtime.
#[derive(Debug)]
pub enum StudioProjectOpen {
    Editable(Box<AppState>),
    ReadOnly(Box<StudioReadOnlyProject>),
}
pub fn read_studio_project(project_path: &Path) -> RfResult<StudioProjectOpen> {
    read_studio_project_with_support(project_path, rf_store::project_v4::FlowPlanSupport::Mixed)
}

pub fn read_studio_project_with_support(
    project_path: &Path,
    support: rf_store::project_v4::FlowPlanSupport,
) -> RfResult<StudioProjectOpen> {
    read_studio_project_for_consumer(project_path, support, EquipmentSupport::SeparatorOnly)
}

const STUDIO_REVIEW_FLOW_SUPPORT: rf_store::project_v4::FlowPlanSupport =
    rf_store::project_v4::FlowPlanSupport::MixedSerialRecycle;

pub fn read_studio_project_for_review(project_path: &Path) -> RfResult<StudioProjectOpen> {
    read_studio_project_for_consumer(
        project_path,
        STUDIO_REVIEW_FLOW_SUPPORT,
        EquipmentSupport::ConcentricTubeFlowAssociation,
    )
}

fn read_studio_project_for_consumer(
    project_path: &Path,
    support: rf_store::project_v4::FlowPlanSupport,
    equipment: EquipmentSupport,
) -> RfResult<StudioProjectOpen> {
    let contents = std::fs::read_to_string(project_path).map_err(|e| {
        RfError::invalid_input(format!("read project {}: {e}", project_path.display()))
    })?;
    parse_studio_project_for_consumer(
        &contents,
        project_path,
        support,
        ObjectIdentitySupport::Supported,
        equipment,
    )
}

/// Assemble the exact bytes already read by a caller. In particular, headless
/// snapshot validation must not reopen the file between hashing and parsing.
#[cfg(test)]
pub(crate) fn parse_studio_project(
    contents: &str,
    project_path: &Path,
) -> RfResult<StudioProjectOpen> {
    parse_studio_project_with_support(
        contents,
        project_path,
        rf_store::project_v4::FlowPlanSupport::Mixed,
        ObjectIdentitySupport::Supported,
    )
}

pub(crate) fn parse_studio_project_with_support(
    contents: &str,
    project_path: &Path,
    support: rf_store::project_v4::FlowPlanSupport,
    identity_support: ObjectIdentitySupport,
) -> RfResult<StudioProjectOpen> {
    parse_studio_project_for_consumer(
        contents,
        project_path,
        support,
        identity_support,
        EquipmentSupport::SeparatorOnly,
    )
}

fn parse_studio_project_for_consumer(
    contents: &str,
    project_path: &Path,
    support: rf_store::project_v4::FlowPlanSupport,
    identity_support: ObjectIdentitySupport,
    equipment: EquipmentSupport,
) -> RfResult<StudioProjectOpen> {
    let version = rf_store::project_v3::probe_version(contents)?;
    match version {
        4 => {
            return flow_plan::parse_v4(
                contents,
                project_path,
                support,
                identity_support,
                equipment,
            );
        }
        1..=3 => {}
        _ => return Err(RfError::invalid_input("unsupported project schema version")),
    }
    if version != 3 {
        let project = rf_store::parse_project_file_json(contents)?;
        return Ok(StudioProjectOpen::Editable(Box::new(
            app_state_from_stored(
                project.document,
                project.presentation.display_units,
                project.schema_version,
                None,
                project_path,
            )?,
        )));
    }
    match rf_store::project_v3::parse_with_equipment_support(contents, equipment)? {
        rf_store::project_v3::ProjectV3Read::ReadOnly(project) => Ok(StudioProjectOpen::ReadOnly(
            Box::new(StudioReadOnlyProject::V3(project)),
        )),
        rf_store::project_v3::ProjectV3Read::Editable(mut project) => {
            if let Some(review) = h3_review::open(
                &project.document,
                &project.display_units,
                3,
                &mut project.engineering,
                contents,
                project_path,
            ) {
                return Ok(review);
            }
            Ok(StudioProjectOpen::Editable(Box::new(
                app_state_from_stored(
                    project.document,
                    project.display_units,
                    3,
                    project.engineering,
                    project_path,
                )?,
            )))
        }
    }
}
/// Load supported project inputs and presentation. Unknown methods require the
/// shell's separate read-only inspection surface, never a partial editable AppState.
pub fn load_project_app_state(project_path: &Path) -> RfResult<AppState> {
    match read_studio_project(project_path)? {
        StudioProjectOpen::Editable(app) => Ok(*app),
        StudioProjectOpen::ReadOnly(_) => Err(RfError::invalid_input(
            "unsupported equipment method: entire project is read-only; inspect it in Studio",
        )),
    }
}
/// Kept for the existing headless protocol: v3 must fail before model operations.
pub(crate) fn load_legacy_project_app_state(project_path: &Path) -> RfResult<AppState> {
    let project = read_project_file(project_path)?;
    app_state_from_stored(
        project.document,
        project.presentation.display_units,
        project.schema_version,
        None,
        project_path,
    )
}
pub(crate) fn document_from_stored(stored: rf_store::StoredProjectDocument) -> FlowsheetDocument {
    let metadata = stored.metadata;
    FlowsheetDocument::from_revision(
        stored.flowsheet,
        DocumentMetadata {
            document_id: metadata.document_id.into(),
            title: metadata.title,
            schema_version: metadata.schema_version,
            created_at: metadata.created_at,
            updated_at: metadata.updated_at,
        },
        stored.revision,
    )
}

fn app_state_from_stored(
    stored: rf_store::StoredProjectDocument,
    units: rf_types::units::DisplayUnitSet,
    version: u32,
    engineering: Option<rf_store::project_v3::StoredEngineeringInputs>,
    path: &Path,
) -> RfResult<AppState> {
    let document = document_from_stored(stored);
    let mut app = AppState::new(document);
    app.workspace.project_presentation =
        rf_ui::ProjectPresentationState::from_loaded(units, version);
    if let Some(inputs) = engineering {
        app.workspace.engineering = rf_ui::engineering::EngineeringSession::from_inputs(
            app.workspace.document.metadata.document_id.clone(),
            rf_ui::engineering::EngineeringInputs {
                basis: inputs.basis,
                tasks: inputs.tasks,
            },
        )
        .map_err(|e| RfError::invalid_input(e.to_string()))?;
    }
    app.mark_saved(path.to_path_buf());
    Ok(app)
}
/// Existing v3 stays v3. Engineering data or the eight added non-SI choices
/// require v3; otherwise new/legacy projects retain the existing v2 writer.
pub fn project_save_version(app: &AppState) -> u32 {
    if app.workspace.object_identities_enabled()
        || app.workspace.project_presentation.source_file_version() == Some(4)
        || matches!(
            app.workspace.flow_plan.current(),
            rf_ui::flow_plan::FlowPlanConfiguration::Partitioned(_)
                | rf_ui::flow_plan::FlowPlanConfiguration::Simultaneous(_)
                | rf_ui::flow_plan::FlowPlanConfiguration::EquationOriented(_)
                | rf_ui::flow_plan::FlowPlanConfiguration::Mixed(_)
                | rf_ui::flow_plan::FlowPlanConfiguration::SinglePhase(_)
                | rf_ui::flow_plan::FlowPlanConfiguration::SinglePhaseRecycle(_)
                | rf_ui::flow_plan::FlowPlanConfiguration::Pr76 { .. }
        )
        || app
            .workspace
            .document
            .flowsheet
            .units
            .values()
            .any(|u| u.kind == "splitter")
    {
        return 4;
    }

    // Only preferences representable in v3 can justify a v2 -> v3 upgrade.
    // Writers reject unsupported project choices independently.
    let display = app.workspace.project_presentation.display_units();
    if app.workspace.project_presentation.source_file_version() == Some(3)
        || !app.workspace.engineering.inputs().is_empty()
        || rf_store::PROJECT_V3_V4_QUANTITIES.iter().any(|&q| {
            !rf_types::units::LEGACY_QUANTITIES.contains(&q)
                && display.unit_for(q) != q.definition().canonical_unit
        })
    {
        3
    } else {
        2
    }
}
pub fn project_save_requires_upgrade(app: &AppState) -> bool {
    let target = project_save_version(app);
    let source = app.workspace.project_presentation.source_file_version();
    source == Some(1)
        || (target >= 3 && source != Some(target))
        || app.workspace.engineering.rating_capability_is_new()
        || (target == 4
            && flow_plan::added_source_capabilities(app).map_or(true, |v| !v.is_empty()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectSaveCompatibility {
    Format {
        version: u32,
        includes_rating: bool,
    },
    RatingCapability,
    RatingMatrixCapability,
    RatingAdoptionCapability,
    FlowCapabilities {
        required: Vec<rf_store::project_v4::RequiredCapability>,
        added_from_source: Vec<rf_store::project_v4::RequiredCapability>,
        replaces_target_object_identities: bool,
        replaces_target_variable_watch_list: bool,
        watch_list_entries: Option<usize>,
    },
}
/// Compatibility of both the loaded baseline and the actual save target.
/// Save As must not bypass consent when replacing an older-capability file.
pub fn project_save_compatibility(
    app: &AppState,
    path: &Path,
) -> RfResult<Option<ProjectSaveCompatibility>> {
    rf_store::validate_v3_v4_projection(app.workspace.project_presentation.display_units())
        .map_err(RfError::invalid_input)?;
    let version = project_save_version(app);
    if version == 4 {
        if pr76_edit::is_active(app) {
            return Ok(pr76_edit::prepare_save(app, path)?.compatibility().cloned());
        }
        return flow_plan::compatibility(app, path);
    }
    let source = app.workspace.project_presentation.source_file_version();
    // Preserve the legacy save/overwrite contract; its writer independently
    // protects v3 targets from being stripped by an older in-memory project.
    if version < 3 {
        return Ok(
            (source == Some(1)).then_some(ProjectSaveCompatibility::Format {
                version,
                includes_rating: false,
            }),
        );
    }
    if path.exists() && !path.is_file() {
        return Err(RfError::invalid_input(format!(
            "inspect save target `{}`: target path exists and is not a file",
            path.display()
        )));
    }
    let rating = app.workspace.engineering.inputs().has_rating();
    let mut format_upgrade = source == Some(1) || (version == 3 && source != Some(3));
    let mut rating_upgrade = app.workspace.engineering.rating_capability_is_new();
    match std::fs::read_to_string(path) {
        Ok(contents) => {
            let target_version = rf_store::project_v3::probe_version(&contents)?;
            if target_version == 3 {
                match rf_store::project_v3::parse(&contents)? {
                    rf_store::project_v3::ProjectV3Read::Editable(target) => {
                        rating_upgrade |=
                            app.workspace.engineering.inputs().rating_method_version()
                                > target.rating_method_version();
                    }
                    rf_store::project_v3::ProjectV3Read::ReadOnly(_) => {
                        return Err(RfError::invalid_input(
                            "existing project has unsupported equipment capabilities; overwriting is prohibited",
                        ));
                    }
                }
            } else {
                rf_store::parse_project_file_json(&contents)?;
                format_upgrade |= version > target_version;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(RfError::invalid_input(format!(
                "inspect save target {}: {e}",
                path.display()
            )));
        }
    }
    Ok(if format_upgrade {
        Some(ProjectSaveCompatibility::Format {
            version,
            includes_rating: rating,
        })
    } else if rating_upgrade {
        Some(
            if app.workspace.engineering.inputs().rating_method_version() >= 3 {
                ProjectSaveCompatibility::RatingAdoptionCapability
            } else if app.workspace.engineering.inputs().rating_method_version() >= 2 {
                ProjectSaveCompatibility::RatingMatrixCapability
            } else {
                ProjectSaveCompatibility::RatingCapability
            },
        )
    } else {
        None
    })
}

pub fn dispatch_document_lifecycle(
    app_state: &mut AppState,
    command: StudioDocumentLifecycleCommand,
) -> RfResult<DocumentLifecycleOutcome> {
    let command = match command {
        StudioDocumentLifecycleCommand::InitializeObjectIdentities(prepared) => {
            return prepared.commit(app_state);
        }
        StudioDocumentLifecycleCommand::SaveMixedRecycle {
            prepared,
            capability_confirmed,
        } => {
            return prepared.commit(app_state, capability_confirmed);
        }
        StudioDocumentLifecycleCommand::SavePreparedFlowPlan {
            prepared,
            capability_confirmed,
        } => return prepared.commit(app_state, capability_confirmed),
        command => command,
    };
    let upgrade_confirmed = matches!(command, StudioDocumentLifecycleCommand::SaveUpgraded { .. });
    let (action, path) = match command {
        StudioDocumentLifecycleCommand::Save => {
            let path =
                app_state.workspace.document_path.clone().ok_or_else(|| {
                    RfError::invalid_input("current document has no project path")
                })?;
            (StudioDocumentLifecycleAction::Save, path)
        }
        StudioDocumentLifecycleCommand::SaveAs { path }
        | StudioDocumentLifecycleCommand::SaveUpgraded { path } => {
            if path.as_os_str().is_empty() {
                return Err(RfError::invalid_input("save-as project path is empty"));
            }
            let action =
                if upgrade_confirmed && app_state.workspace.document_path.as_ref() == Some(&path) {
                    StudioDocumentLifecycleAction::Save
                } else {
                    StudioDocumentLifecycleAction::SaveAs
                };
            (action, path)
        }
        StudioDocumentLifecycleCommand::InitializeObjectIdentities(_)
        | StudioDocumentLifecycleCommand::SaveMixedRecycle { .. }
        | StudioDocumentLifecycleCommand::SavePreparedFlowPlan { .. } => unreachable!(),
    };

    if pr76_edit::is_active(app_state) {
        return pr76_edit::prepare_save(app_state, &path)?.commit(app_state, upgrade_confirmed);
    }
    if project_save_compatibility(app_state, &path)?.is_some() && !upgrade_confirmed {
        return Err(RfError::invalid_input(
            "project format or equipment capability upgrade requires confirmation; older versions cannot edit the upgraded file",
        ));
    }
    let version = project_save_version(app_state);
    let engineering = app_state.workspace.engineering.capture_save();
    let project_file = stored_project_file_from_app_state(app_state);
    let flow_capabilities = (version == 4)
        .then(|| flow_plan::required_capabilities(app_state))
        .transpose()?;
    if version == 4 {
        flow_plan::save(app_state, &path, upgrade_confirmed)?;
    } else if version == 3 {
        let inputs = engineering.inputs();
        let project =
            rf_store::project_v3::ProjectV3Read::Editable(rf_store::project_v3::StoredProjectV3 {
                document: project_file.document,
                display_units: project_file.presentation.display_units.clone(),
                engineering: engineering.block_present().then(|| {
                    rf_store::project_v3::StoredEngineeringInputs {
                        basis: inputs.basis.clone(),
                        tasks: inputs.tasks.clone(),
                    }
                }),
            });
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| RfError::invalid_input(format!("create project directory: {e}")))?;
        }
        let write = if upgrade_confirmed {
            rf_store::project_v3::write_upgraded
        } else {
            rf_store::project_v3::write
        };
        write(&path, &project, rf_store::FileOverwritePolicy::Allow)?;
    } else {
        write_project_file(&path, &project_file)?;
    }
    Ok(publish_project_save(
        app_state,
        action,
        path,
        version,
        flow_capabilities,
        None,
    ))
}

fn publish_project_save(
    app_state: &mut AppState,
    action: StudioDocumentLifecycleAction,
    path: PathBuf,
    version: u32,
    flow_capabilities: Option<Vec<rf_store::project_v4::RequiredCapability>>,
    saved_file_sha256: Option<String>,
) -> DocumentLifecycleOutcome {
    app_state.workspace.engineering.record_current_saved();
    let display_units = app_state
        .workspace
        .project_presentation
        .display_units()
        .clone();
    app_state
        .workspace
        .project_presentation
        .record_saved(display_units, version);
    let plan = &mut app_state.workspace.flow_plan;
    plan.record_saved(plan.current().clone());
    app_state.workspace.variable_watch_list.record_saved();
    if let Some(capabilities) = flow_capabilities {
        app_state.workspace.flow_plan.record_saved_capabilities(
            capabilities
                .into_iter()
                .map(|c| (c.id, c.version))
                .collect(),
        );
    }
    app_state.mark_saved(path.clone());
    app_state.workspace.last_saved_file_sha256 = saved_file_sha256;
    app_state.log_feed.push(
        AppLogLevel::Info,
        format!(
            "saved project revision {} to {}",
            app_state.workspace.document.revision,
            path.display()
        ),
    );
    app_state.refresh_run_panel_state();

    DocumentLifecycleOutcome {
        action,
        path,
        revision: app_state.workspace.document.revision,
        last_saved_revision: app_state.workspace.last_saved_revision,
        has_unsaved_changes: app_state
            .workspace
            .project_save_state()
            .has_unsaved_changes(),
        save_state: app_state.workspace.project_save_state(),
    }
}

fn stored_project_file_from_app_state(app_state: &AppState) -> StoredProjectFile {
    let document = &app_state.workspace.document;
    let metadata = &document.metadata;
    let mut project_file = StoredProjectFile::new(
        document.flowsheet.clone(),
        StoredDocumentMetadata {
            document_id: metadata.document_id.as_str().to_string(),
            title: metadata.title.clone(),
            schema_version: metadata.schema_version,
            created_at: metadata.created_at,
            updated_at: metadata.updated_at,
        },
    );
    project_file.presentation.display_units = app_state
        .workspace
        .project_presentation
        .display_units()
        .clone();
    project_file.document.revision = document.revision;
    project_file
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use rf_store::read_project_file;
    use rf_types::StreamId;

    use super::*;

    pub(super) fn temp_project_path(name: &str) -> PathBuf {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("expected time after epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "radishflow-{name}-{}-{unique}-{sequence}.rfproj.json",
            std::process::id()
        ))
    }

    pub(super) fn app_state_from_example(path: &PathBuf) -> AppState {
        let project_json = crate::test_support::official_heater_binary_hydrocarbon_project_json();
        fs::write(path, project_json).expect("expected temporary project file");
        app_state_from_project_file(path)
    }

    fn app_state_from_project_file(path: &Path) -> AppState {
        load_project_app_state(path).expect("expected project app state")
    }

    #[test]
    fn variable_write_saves_reopens_with_stable_identity_and_resolves_new_results() {
        use rf_ui::variable_browser::{
            ObjectId, VariableBrowser, VariableField, VariableId, VariableSection, VariableValue,
        };
        use rf_ui::variable_commands::VariableWriteRequest;
        let path = temp_project_path("variable-write");
        let mut app = app_state_from_example(&path);
        let provider = crate::test_support::build_official_binary_hydrocarbon_in_memory_provider(
            crate::test_support::OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID,
        );
        let service = crate::WorkspaceSolveService::new();
        let package = crate::test_support::OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID;
        service
            .run_with_property_package(&mut app, &provider, package)
            .unwrap();
        let original = rf_ui::latest_snapshot(&app.workspace).unwrap().clone();
        let id = VariableId {
            document: app.workspace.document.metadata.document_id.clone(),
            object: ObjectId::Unit(rf_types::UnitId::new("heater-1")),
            section: VariableSection::Inputs,
            field: VariableField::OutletTemperature,
        };
        app.write_variable(
            VariableWriteRequest {
                variable: id.clone(),
                expected_revision: app.workspace.document.revision,
                value: VariableValue::Number(330.),
            },
            SystemTime::now(),
        )
        .unwrap();
        assert!(rf_ui::latest_snapshot(&app.workspace).is_none());
        assert_eq!(rf_ui::stale_snapshot(&app.workspace), Some(&original));
        dispatch_document_lifecycle(
            &mut app,
            StudioDocumentLifecycleCommand::SaveUpgraded { path: path.clone() },
        )
        .unwrap();
        let bytes = fs::read(&path).unwrap();
        let saved = read_project_file(&path).unwrap();
        assert_eq!(saved.document.revision, app.workspace.document.revision);
        let mut reopened = app_state_from_project_file(&path);
        assert!(rf_ui::latest_snapshot(&reopened.workspace).is_none());
        assert_eq!(
            VariableBrowser::new(&reopened.workspace.document, None, None)
                .read(&id)
                .unwrap()
                .value,
            Some(VariableValue::Number(330.))
        );
        service
            .run_with_property_package(&mut reopened, &provider, package)
            .unwrap();
        let result = rf_ui::latest_snapshot(&reopened.workspace)
            .unwrap()
            .acyclic()
            .unwrap();
        assert_eq!(result.document_revision, saved.document.revision);
        let heater = result
            .steps
            .iter()
            .find(|s| s.unit_id.as_str() == "heater-1")
            .unwrap();
        assert_eq!(heater.streams[0].temperature_k, 330.);
        let flash = result
            .steps
            .iter()
            .find(|s| s.unit_id.as_str() == "flash-1")
            .unwrap();
        assert_eq!(heater.streams, flash.consumed_streams);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            reopened.workspace.last_saved_revision,
            Some(result.document_revision)
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn save_current_project_writes_document_and_marks_revision_saved() {
        let path = temp_project_path("save-current");
        let mut app_state = app_state_from_example(&path);
        let mut next_flowsheet = app_state.workspace.document.flowsheet.clone();
        next_flowsheet
            .streams
            .get_mut(&StreamId::new("stream-feed"))
            .expect("expected feed stream")
            .temperature_k = 333.5;
        app_state
            .commit_document_change(
                rf_ui::DocumentCommand::SetStreamSpecification {
                    stream_id: StreamId::new("stream-feed"),
                    field: "temperature_k".to_string(),
                    value: rf_ui::CommandValue::Number(333.5),
                },
                next_flowsheet,
                SystemTime::now(),
            )
            .unwrap();

        let outcome = dispatch_document_lifecycle(
            &mut app_state,
            StudioDocumentLifecycleCommand::SaveUpgraded { path: path.clone() },
        )
        .expect("expected save outcome");

        assert_eq!(outcome.action, StudioDocumentLifecycleAction::Save);
        assert_eq!(outcome.path, path);
        assert_eq!(outcome.last_saved_revision, Some(outcome.revision));
        assert!(!outcome.has_unsaved_changes);
        assert_eq!(
            app_state.workspace.last_saved_revision,
            Some(app_state.workspace.document.revision)
        );

        let saved = read_project_file(&outcome.path).expect("expected saved project");
        assert_eq!(saved.document.revision, outcome.revision);
        assert_eq!(
            saved
                .document
                .flowsheet
                .streams
                .get(&StreamId::new("stream-feed"))
                .expect("expected saved feed stream")
                .temperature_k,
            333.5
        );
    }

    #[test]
    fn save_as_writes_new_path_and_updates_workspace_path() {
        let source_path = temp_project_path("save-as-source");
        let target_path = temp_project_path("save-as-target");
        let mut app_state = app_state_from_example(&source_path);

        let outcome = dispatch_document_lifecycle(
            &mut app_state,
            StudioDocumentLifecycleCommand::SaveUpgraded {
                path: target_path.clone(),
            },
        )
        .expect("expected save-as outcome");

        assert_eq!(outcome.action, StudioDocumentLifecycleAction::SaveAs);
        assert_eq!(outcome.path, target_path);
        assert_eq!(
            app_state.workspace.document_path.as_deref(),
            Some(outcome.path.as_path())
        );
        assert_eq!(
            app_state.workspace.last_saved_revision,
            Some(outcome.revision)
        );
        assert!(read_project_file(&outcome.path).is_ok());
    }

    #[test]
    fn save_as_failure_keeps_workspace_path_saved_revision_and_history() {
        let source_path = temp_project_path("save-as-failure-source");
        let target_path = temp_project_path("save-as-failure-target");
        fs::create_dir_all(&target_path).expect("expected directory target");
        let mut app_state = app_state_from_example(&source_path);
        let original_saved_revision = app_state.workspace.last_saved_revision;
        let mut next_flowsheet = app_state.workspace.document.flowsheet.clone();
        next_flowsheet
            .streams
            .get_mut(&StreamId::new("stream-feed"))
            .expect("expected feed stream")
            .pressure_pa = 123_456.0;
        let dirty_revision = app_state
            .commit_document_change(
                rf_ui::DocumentCommand::SetStreamSpecification {
                    stream_id: StreamId::new("stream-feed"),
                    field: "pressure_pa".to_string(),
                    value: rf_ui::CommandValue::Number(123_456.0),
                },
                next_flowsheet,
                SystemTime::now(),
            )
            .unwrap();

        let error = dispatch_document_lifecycle(
            &mut app_state,
            StudioDocumentLifecycleCommand::SaveUpgraded {
                path: target_path.clone(),
            },
        )
        .expect_err("expected save-as failure");

        assert!(
            error
                .message()
                .contains("target path exists and is not a file")
        );
        assert_eq!(
            app_state.workspace.document_path.as_deref(),
            Some(source_path.as_path())
        );
        assert_eq!(
            app_state.workspace.last_saved_revision,
            original_saved_revision
        );
        assert_eq!(app_state.workspace.document.revision, dirty_revision);
        assert_ne!(
            app_state.workspace.last_saved_revision,
            Some(app_state.workspace.document.revision)
        );
        assert_eq!(app_state.workspace.command_history.len(), 1);
        assert!(target_path.is_dir());

        let _ = fs::remove_dir_all(target_path);
        let _ = fs::remove_file(source_path);
    }
}

#[cfg(test)]
mod presentation_tests;

#[cfg(test)]
mod equipment_tests;
#[cfg(test)]
mod rating_tests;
