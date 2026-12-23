use super::*;
use crate::flow_plan_actions::{flow_plan_configuration, stored_flow_plan_with_support};
use rf_store::project_v4::{
    self, FlowPlanSupport, PreparedProjectV4Write, ProjectV4Read, RequiredCapability,
    StoredProjectV4,
};

#[derive(Debug)]
pub enum StudioReadOnlyProject {
    V3(rf_store::project_v3::ReadOnlyProjectV3),
    V4(project_v4::ReadOnlyProjectV4),
    H3(Box<StudioH3Review>),
    H3Flow(Box<StudioH3FlowReview>),
}
impl StudioReadOnlyProject {
    pub fn original_json(&self) -> &str {
        match self {
            Self::V3(p) => p.original_json(),
            Self::V4(p) => p.original_json(),
            Self::H3(p) => &p.original_json,
            Self::H3Flow(p) => p.original_json(),
        }
    }
    pub fn metadata(&self) -> &rf_store::StoredDocumentMetadata {
        match self {
            Self::V3(p) => &p.document().metadata,
            Self::V4(p) => p.metadata(),
            Self::H3(p) => p.metadata(),
            Self::H3Flow(p) => p.metadata(),
        }
    }
    pub fn revision(&self) -> u64 {
        match self {
            Self::V3(p) => p.document().revision,
            Self::V4(p) => p.revision(),
            Self::H3(p) => p.revision,
            Self::H3Flow(p) => p.revision(),
        }
    }
    pub fn schema_version(&self) -> u32 {
        match self {
            Self::V3(_) => 3,
            Self::V4(_) => 4,
            Self::H3(p) => p.schema_version,
            Self::H3Flow(_) => 4,
        }
    }
    pub fn task_count(&self) -> Option<usize> {
        match self {
            Self::V3(p) => Some(p.task_count()),
            Self::V4(_) => None,
            Self::H3(p) => Some(p.task_count()),
            Self::H3Flow(p) => Some(p.cases().count()),
        }
    }
    pub fn legacy_document(&self) -> Option<&rf_store::StoredProjectDocument> {
        match self {
            Self::V3(p) => Some(p.document()),
            Self::V4(_) | Self::H3(_) | Self::H3Flow(_) => None,
        }
    }
    pub fn reason_summary(&self) -> String {
        match self {
            Self::V3(p) => format!(
                "{} equipment tasks; unsupported method or legacy payload",
                p.task_count()
            ),
            Self::V4(p) => p.reasons().join(", "),
            Self::H3(_) => "saved concentric-tube rating review".into(),
            Self::H3Flow(_) => "saved concentric-tube flow association review".into(),
        }
    }
}
pub(super) fn parse_v4(
    contents: &str,
    path: &Path,
    support: project_v4::FlowPlanSupport,
    identity_support: ObjectIdentitySupport,
    equipment: EquipmentSupport,
) -> RfResult<StudioProjectOpen> {
    let parsed = match equipment {
        EquipmentSupport::SeparatorOnly => {
            project_v4::parse_for_consumer(contents, support, identity_support)?
        }
        EquipmentSupport::ConcentricTubeRating
        | EquipmentSupport::ConcentricTubeFlowAssociation => {
            project_v4::parse_with_equipment_support(contents, support, equipment)?
        }
    };
    match parsed {
        ProjectV4Read::ReadOnly(p) => Ok(StudioProjectOpen::ReadOnly(Box::new(
            StudioReadOnlyProject::V4(p),
        ))),
        ProjectV4Read::Editable(mut p) => {
            if p.engineering
                .as_ref()
                .is_some_and(|inputs| inputs.has_concentric_tube_flow_association())
            {
                let review = StudioH3FlowReview::open(path, *p, contents)?;
                return Ok(StudioProjectOpen::ReadOnly(Box::new(
                    StudioReadOnlyProject::H3Flow(Box::new(review)),
                )));
            }
            if let Some(review) = h3_review::open(
                &p.document,
                &p.display_units,
                4,
                &mut p.engineering,
                contents,
                path,
            ) {
                return Ok(review);
            }
            Ok(StudioProjectOpen::Editable(Box::new(app_state_from_v4(
                *p, path,
            )?)))
        }
    }
}

pub(super) fn app_state_from_v4(p: StoredProjectV4, path: &Path) -> RfResult<AppState> {
    assemble_v4(p, path, flow_plan_configuration)
}

pub(super) fn assemble_v4(
    p: StoredProjectV4,
    path: &Path,
    convert: fn(project_v4::StoredFlowPlan) -> RfResult<rf_ui::flow_plan::FlowPlanConfiguration>,
) -> RfResult<AppState> {
    let capabilities = project_v4::required_capabilities(&p)
        .into_iter()
        .map(|c| (c.id, c.version))
        .collect();
    let configuration = convert(p.steady_state_plan)?;
    let mut app = app_state_from_stored(p.document, p.display_units, 4, p.engineering, path)?;
    if let Some(identities) = p.object_identities {
        app.workspace.install_saved_object_identities(identities);
    }
    app.workspace.variable_watch_list =
        rf_ui::variable_browser::VariableWatchList::from_saved(p.variable_watch_list);
    app.workspace.flow_plan = rf_ui::flow_plan::FlowPlanState::from_loaded(configuration);
    app.workspace
        .flow_plan
        .record_saved_capabilities(capabilities);
    app.workspace.reserve_flow_plan_identities();
    Ok(app)
}
pub(super) fn project(app: &AppState) -> RfResult<ProjectV4Read> {
    project_with_support(app, FlowPlanSupport::Mixed)
}

pub(super) fn project_with_support(
    app: &AppState,
    support: FlowPlanSupport,
) -> RfResult<ProjectV4Read> {
    if pr76_edit::is_active(app) {
        pr76_edit::validate_graph(&app.workspace.document.flowsheet)?;
    }
    let file = stored_project_file_from_app_state(app);
    let saved = app.workspace.engineering.capture_save();
    Ok(ProjectV4Read::Editable(Box::new(StoredProjectV4 {
        document: file.document,
        display_units: file.presentation.display_units,
        engineering: saved
            .block_present()
            .then(|| rf_store::project_v3::StoredEngineeringInputs {
                basis: saved.inputs().basis.clone(),
                tasks: saved.inputs().tasks.clone(),
            }),
        steady_state_plan: stored_flow_plan_with_support(
            app.workspace.flow_plan.current(),
            support,
        )?,
        object_identities: app.workspace.current_object_identities(),
        variable_watch_list: app
            .workspace
            .variable_watch_list
            .entries_for_save()
            .map(<[String]>::to_vec),
    })))
}
pub(super) fn compatibility(
    app: &AppState,
    path: &Path,
) -> RfResult<Option<ProjectSaveCompatibility>> {
    let project = project(app)?;
    let prepared = project_v4::prepare_write(path, &project, rf_store::FileOverwritePolicy::Allow)?;
    let ProjectV4Read::Editable(project) = project else {
        unreachable!("application input is editable")
    };
    Ok(prepared_compatibility(
        app,
        &prepared,
        &project_v4::required_capabilities(&project),
    ))
}

pub(super) fn prepared_compatibility(
    app: &AppState,
    prepared: &PreparedProjectV4Write,
    required: &[RequiredCapability],
) -> Option<ProjectSaveCompatibility> {
    let path = prepared.path();
    let source = app.workspace.project_presentation.source_file_version();
    if source != Some(4) {
        return Some(ProjectSaveCompatibility::Format {
            version: 4,
            includes_rating: app.workspace.engineering.inputs().has_rating(),
        });
    }
    let new_capabilities = new_source_capabilities(app, required);
    let replaces_target_object_identities = app.workspace.document_path.as_deref() != Some(path)
        && prepared.replaces_target_object_identities();
    let replaces_target_variable_watch_list = app.workspace.document_path.as_deref() != Some(path)
        && prepared.replaces_target_variable_watch_list();
    let introduces_watch_list = new_capabilities
        .iter()
        .any(|cap| cap.id == project_v4::VARIABLE_WATCH_LIST_CAPABILITY)
        || (prepared.target_fingerprint().is_some() && !prepared.target_has_variable_watch_list());
    if !new_capabilities.is_empty()
        || prepared.requires_upgrade()
        || replaces_target_object_identities
        || replaces_target_variable_watch_list
    {
        // Capture the full required set as well as the source delta: a later
        // change to the method cannot reuse an earlier capability review.
        return Some(ProjectSaveCompatibility::FlowCapabilities {
            required: required.to_vec(),
            added_from_source: new_capabilities,
            replaces_target_object_identities,
            replaces_target_variable_watch_list,
            watch_list_entries: if introduces_watch_list {
                app.workspace
                    .variable_watch_list
                    .entries_for_save()
                    .map(<[String]>::len)
            } else {
                None
            },
        });
    }
    None
}

pub(crate) fn required_capabilities(
    app: &AppState,
) -> RfResult<Vec<project_v4::RequiredCapability>> {
    required_capabilities_with_support(app, FlowPlanSupport::Mixed)
}

pub(crate) fn required_capabilities_with_support(
    app: &AppState,
    support: FlowPlanSupport,
) -> RfResult<Vec<project_v4::RequiredCapability>> {
    let ProjectV4Read::Editable(p) = project_with_support(app, support)? else {
        unreachable!("application input is editable")
    };
    Ok(project_v4::required_capabilities(&p))
}

pub(super) fn added_source_capabilities(
    app: &AppState,
) -> RfResult<Vec<project_v4::RequiredCapability>> {
    let required = if pr76_edit::is_active(app) {
        required_capabilities_with_support(app, FlowPlanSupport::Pr76)?
    } else {
        required_capabilities(app)?
    };
    Ok(new_source_capabilities(app, &required))
}

fn new_source_capabilities(
    app: &AppState,
    required: &[RequiredCapability],
) -> Vec<RequiredCapability> {
    required
        .iter()
        .filter(|c| {
            app.workspace
                .flow_plan
                .saved_capabilities()
                .get(&c.id)
                .is_none_or(|saved| c.version > *saved)
        })
        .cloned()
        .collect()
}
pub(super) fn save(app: &AppState, path: &Path, upgrade_confirmed: bool) -> RfResult<()> {
    let prepared =
        project_v4::prepare_write(path, &project(app)?, rf_store::FileOverwritePolicy::Allow)?;
    if (app.workspace.project_presentation.source_file_version() != Some(4)
        || !added_source_capabilities(app)?.is_empty()
        || (app.workspace.document_path.as_deref() != Some(path)
            && prepared.replaces_target_variable_watch_list()))
        && !upgrade_confirmed
    {
        return Err(RfError::invalid_input(
            "project v4 upgrade requires confirmation",
        ));
    }
    write_prepared_project(&prepared, upgrade_confirmed)
}

pub(super) fn write_prepared_project(
    prepared: &PreparedProjectV4Write,
    upgrade_confirmed: bool,
) -> RfResult<()> {
    if let Some(parent) = prepared
        .path()
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| RfError::invalid_input(format!("create project directory: {e}")))?;
    }
    project_v4::write_prepared(prepared, upgrade_confirmed)
}
#[cfg(test)]
mod tests;
