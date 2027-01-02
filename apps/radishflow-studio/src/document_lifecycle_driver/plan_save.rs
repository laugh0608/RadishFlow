use super::*;
use rf_store::{
    FileOverwritePolicy,
    project_v4::{
        self, FlowPlanSupport, PreparedProjectV4Write, ProjectV4Read, RequiredCapability,
        StoredFlowPlan,
    },
};
use rf_ui::{
    WorkspaceState,
    flow_plan::{FlowPlanConfiguration, FlowPlanEditContext},
};
use std::collections::BTreeMap;

/// A capability-aware v4 save review bound to the selected inputs and target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedFlowPlanSave {
    support: FlowPlanSupport,
    source: SaveSource,
    prepared: PreparedProjectV4Write,
    required_capabilities: Vec<RequiredCapability>,
    compatibility: Option<ProjectSaveCompatibility>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SaveSource {
    plan: FlowPlanEditContext,
    drafts: ProjectDraftCheckpoint,
    watch_list_generation: u64,
    path: Option<PathBuf>,
    file_version: Option<u32>,
    saved_revision: Option<u64>,
    saved_file_sha256: Option<String>,
    saved_capabilities: BTreeMap<String, u32>,
}

impl SaveSource {
    fn capture(workspace: &WorkspaceState) -> Self {
        Self {
            plan: FlowPlanEditContext::capture(workspace),
            drafts: ProjectDraftCheckpoint::capture(workspace),
            watch_list_generation: workspace.variable_watch_list.generation(),
            path: workspace.document_path.clone(),
            file_version: workspace.project_presentation.source_file_version(),
            saved_revision: workspace.last_saved_revision,
            saved_file_sha256: workspace.last_saved_file_sha256.clone(),
            saved_capabilities: workspace.flow_plan.saved_capabilities().clone(),
        }
    }
}

/// Only a validated mixed-recycle plan can enter the existing Studio save command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedMixedRecycleSave(PreparedFlowPlanSave);

impl PreparedMixedRecycleSave {
    pub fn path(&self) -> &Path {
        self.0.path()
    }
    pub fn compatibility(&self) -> Option<&ProjectSaveCompatibility> {
        self.0.compatibility()
    }
    pub fn replaces_file(&self) -> bool {
        self.0.replaces_file()
    }
    pub fn commit(
        self,
        app: &mut AppState,
        capability_confirmed: bool,
    ) -> RfResult<DocumentLifecycleOutcome> {
        self.0.commit(app, capability_confirmed)
    }
}

pub fn prepare_mixed_recycle_save(
    app: &AppState,
    path: &Path,
) -> RfResult<PreparedMixedRecycleSave> {
    let support = FlowPlanSupport::MixedRecycle;
    let project = flow_plan::project_with_support(app, support)?;
    if !matches!(&project, ProjectV4Read::Editable(p) if matches!(p.steady_state_plan, StoredFlowPlan::MixedRecycle(_)))
    {
        return Err(
            RfError::invalid_input("the applied project plan is not mixed recycle")
                .with_diagnostic_code("workspace.plan.mixed_recycle_required"),
        );
    }
    prepare_plan_save(app, path, support, project).map(PreparedMixedRecycleSave)
}

/// Prepare a v4 save of an applied M3 plan through the explicit application entry.
pub fn prepare_mixed_serial_recycle_save(
    app: &AppState,
    path: &Path,
) -> RfResult<PreparedFlowPlanSave> {
    let support = FlowPlanSupport::MixedSerialRecycle;
    let project = flow_plan::project_with_support(app, support)?;
    if !matches!(&project, ProjectV4Read::Editable(p) if matches!(p.steady_state_plan, StoredFlowPlan::MixedSerialRecycle(_)))
    {
        return Err(
            RfError::invalid_input("the applied project plan is not mixed serial recycle")
                .with_diagnostic_code("workspace.plan.mixed_serial_recycle_required"),
        );
    }
    prepare_plan_save(app, path, support, project)
}

/// Prepare a save of the applied EO composition specification, including partial configurations.
pub fn prepare_product_composition_save(
    app: &AppState,
    path: &Path,
) -> RfResult<PreparedFlowPlanSave> {
    let support = FlowPlanSupport::ProductComposition;
    let project = flow_plan::project_with_support(app, support)?;
    if !matches!(&project, ProjectV4Read::Editable(p) if p.steady_state_plan.requires_product_composition())
    {
        return Err(RfError::invalid_input(
            "the applied plan does not require product composition support",
        )
        .with_diagnostic_code("workspace.plan.product_composition_required"));
    }
    prepare_plan_save(app, path, support, project)
}

pub(super) fn studio_save_support(plan: &FlowPlanConfiguration) -> FlowPlanSupport {
    match plan {
        FlowPlanConfiguration::Pr76 { .. } => FlowPlanSupport::Pr76,
        FlowPlanConfiguration::SinglePhase(_) => FlowPlanSupport::SinglePhase,
        FlowPlanConfiguration::SinglePhaseRecycle(_) => FlowPlanSupport::SinglePhaseRecycle,
        FlowPlanConfiguration::EquationOriented(options)
            if options.requires_product_composition() =>
        {
            FlowPlanSupport::ProductComposition
        }
        FlowPlanConfiguration::Mixed(options) if options.serial_recycle().is_some() => {
            FlowPlanSupport::MixedSerialRecycle
        }
        FlowPlanConfiguration::Mixed(options) if options.single_recycle().is_some() => {
            FlowPlanSupport::MixedRecycle
        }
        FlowPlanConfiguration::Acyclic
        | FlowPlanConfiguration::Partitioned(_)
        | FlowPlanConfiguration::Simultaneous(_)
        | FlowPlanConfiguration::EquationOriented(_)
        | FlowPlanConfiguration::Mixed(_) => FlowPlanSupport::Mixed,
    }
}

pub(crate) fn prepare_studio_flow_plan_save(
    app: &AppState,
    path: &Path,
) -> RfResult<Option<PreparedFlowPlanSave>> {
    let support = studio_save_support(app.workspace.flow_plan.current());
    if support == FlowPlanSupport::Mixed {
        return Ok(None);
    }
    let project = flow_plan::project_with_support(app, support)?;
    prepare_plan_save(app, path, support, project).map(Some)
}

fn prepare_plan_save(
    app: &AppState,
    path: &Path,
    support: FlowPlanSupport,
    project: ProjectV4Read,
) -> RfResult<PreparedFlowPlanSave> {
    if path.as_os_str().is_empty() {
        return Err(RfError::invalid_input("project save path is empty"));
    }
    let ProjectV4Read::Editable(inputs) = &project else {
        unreachable!("application input is editable");
    };
    let required_capabilities = project_v4::required_capabilities(inputs);
    let prepared = prepare_project_write(app, path, &project, support)?;
    let compatibility = flow_plan::prepared_compatibility(app, &prepared, &required_capabilities);
    Ok(PreparedFlowPlanSave {
        support,
        source: SaveSource::capture(&app.workspace),
        prepared,
        required_capabilities,
        compatibility,
    })
}

pub(super) fn prepare_project_write(
    app: &AppState,
    path: &Path,
    project: &ProjectV4Read,
    support: FlowPlanSupport,
) -> RfResult<PreparedProjectV4Write> {
    let prepared =
        project_v4::prepare_write_with_support(path, project, FileOverwritePolicy::Allow, support)?;
    if support == FlowPlanSupport::Pr76 {
        pr76_edit::check_target(app, &prepared)?;
    }
    Ok(prepared)
}

impl PreparedFlowPlanSave {
    pub fn contents_sha256(&self) -> String {
        self.prepared.contents_sha256()
    }
    pub fn support(&self) -> FlowPlanSupport {
        self.support
    }
    pub fn single_phase_capability(&self) -> Option<&'static str> {
        match self.support {
            FlowPlanSupport::SinglePhase => Some(project_v4::SINGLE_PHASE_CAPABILITY),
            FlowPlanSupport::SinglePhaseRecycle => {
                Some(project_v4::SINGLE_PHASE_RECYCLE_CAPABILITY)
            }
            _ => None,
        }
    }
    pub fn requires_product_composition(&self) -> bool {
        self.support == FlowPlanSupport::ProductComposition
    }
    pub fn path(&self) -> &Path {
        self.prepared.path()
    }

    pub fn compatibility(&self) -> Option<&ProjectSaveCompatibility> {
        self.compatibility.as_ref()
    }

    pub fn replaces_file(&self) -> bool {
        self.prepared.target_fingerprint().is_some()
    }

    pub fn commit(
        self,
        app: &mut AppState,
        capability_confirmed: bool,
    ) -> RfResult<DocumentLifecycleOutcome> {
        if self.source != SaveSource::capture(&app.workspace)
            || !self
                .prepared
                .captures_project(&flow_plan::project_with_support(app, self.support)?)?
        {
            return Err(
                RfError::invalid_input("project inputs changed since save preparation")
                    .with_diagnostic_code("workspace.project.save_source_changed"),
            );
        }
        if self.compatibility.is_some() && !capability_confirmed {
            return Err(
                RfError::invalid_input("project v4 upgrade requires confirmation")
                    .with_diagnostic_code("workspace.project.save_confirmation_required"),
            );
        }
        let path = self.prepared.path().to_owned();
        let action = if self.source.path.as_deref() == Some(path.as_path()) {
            StudioDocumentLifecycleAction::Save
        } else {
            StudioDocumentLifecycleAction::SaveAs
        };
        flow_plan::write_prepared_project(&self.prepared, capability_confirmed)?;
        let digest = (self.support == FlowPlanSupport::Pr76).then(|| self.contents_sha256());
        Ok(publish_project_save(
            app,
            action,
            path,
            project_v4::VERSION,
            Some(self.required_capabilities),
            digest,
        ))
    }
}
