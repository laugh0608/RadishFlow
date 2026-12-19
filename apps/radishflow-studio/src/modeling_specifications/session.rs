use super::*;
use rf_app::specification_check::{self, CheckCompletion, ModelingCheckState, SpecificationReport};

pub type ModelingCheckFailure = specification_check::ModelingCheckFailure<RfError>;
pub type ModelingCheckPhase = specification_check::ModelingCheckPhase<RfError>;

impl SpecificationReport for ModelingSpecificationReport {
    const CONTRACT_VERSION: u32 = SPECIFICATION_CONTRACT_VERSION;

    fn contract_version(&self) -> u32 {
        self.contract_version
    }
    fn identity(&self) -> &SpecificationReportIdentity {
        &self.identity
    }
    fn plan_generation(&self) -> Option<&rf_app::FlowPlanGeneration> {
        self.plan_generation.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecificationEntryState {
    Current,
    Unconfirmed,
    TargetRemoved,
    Resolved,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpecificationEntry {
    pub key: SpecificationProblemKey,
    pub problem: SpecificationProblem,
    pub observed_revision: u64,
    pub state: SpecificationEntryState,
}

/// One owner per open workspace. This is ephemeral state, never project storage.
/// Replacing the workspace advances its session even for the same persisted ID.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelingCheckSession {
    package_components: Option<Vec<ComponentId>>,
    state: ModelingCheckState<RfError>,
    report: Option<ModelingSpecificationReport>,
    entries: Vec<SpecificationEntry>,
    changes: Vec<SpecificationEntry>,
}

impl ModelingCheckSession {
    pub fn new(document: &FlowsheetDocument) -> Self {
        Self {
            package_components: None,
            state: ModelingCheckState::new(document),
            report: None,
            entries: Vec::new(),
            changes: Vec::new(),
        }
    }

    pub fn replace_document(&mut self, document: &FlowsheetDocument) {
        self.state.replace_document(document);
        self.clear_evidence();
    }

    fn clear_evidence(&mut self) {
        self.package_components = None;
        self.report = None;
        self.entries.clear();
        self.changes.clear();
    }

    pub fn identity(&self) -> &SpecificationReportIdentity {
        self.state.identity()
    }
    pub(crate) fn workspace_input(&self) -> Option<&rf_app::FlowExecutionQualification> {
        self.state.workspace_input()
    }
    pub fn plan_generation(&self) -> Option<&rf_ui::flow_plan::FlowPlanGeneration> {
        self.workspace_input().map(|input| &input.plan)
    }
    pub fn phase(&self) -> &ModelingCheckPhase {
        self.state.phase()
    }
    pub fn report(&self) -> Option<&ModelingSpecificationReport> {
        self.report.as_ref()
    }
    pub fn current_report(&self) -> Option<&ModelingSpecificationReport> {
        self.report
            .as_ref()
            .filter(|_| self.phase() == &ModelingCheckPhase::Current)
    }
    pub fn entries(&self) -> &[SpecificationEntry] {
        &self.entries
    }
    pub fn changes(&self) -> &[SpecificationEntry] {
        &self.changes
    }

    pub fn current_count(&self) -> Option<usize> {
        (self.phase() == &ModelingCheckPhase::Current).then(|| {
            self.entries
                .iter()
                .filter(|e| e.state == SpecificationEntryState::Current)
                .count()
        })
    }

    /// Call after formal edits, before publishing any UI projection. Raw drafts
    /// and presentation changes do not advance the document input revision.
    pub fn observe_document(&mut self, document: &FlowsheetDocument) {
        if self.state.observe_document(document) {
            self.clear_evidence();
        }
    }

    pub fn begin(&mut self, document: &FlowsheetDocument) -> ModelingCheckTicket {
        self.observe_document(document);
        self.state.begin()
    }

    /// A late result cannot mutate a newer revision, check, or document session.
    pub fn finish(
        &mut self,
        ticket: &ModelingCheckTicket,
        result: Result<ModelingSpecificationReport, ModelingCheckFailure>,
        document: &FlowsheetDocument,
    ) -> bool {
        let completion = self.state.finish(ticket, result, document);
        self.apply_completion(completion, document)
    }

    fn apply_completion(
        &mut self,
        completion: CheckCompletion<ModelingSpecificationReport>,
        document: &FlowsheetDocument,
    ) -> bool {
        let report = match completion {
            CheckCompletion::Ignored => return false,
            CheckCompletion::DocumentReplaced => {
                self.clear_evidence();
                return false;
            }
            CheckCompletion::Failed => {
                self.package_components = None;
                return true;
            }
            CheckCompletion::Current(report) => report,
        };
        self.package_components = None;
        let mut next: Vec<SpecificationEntry> = Vec::new();
        for problem in &report.problems {
            let key = problem.key(&report.identity);
            if !next.iter().any(|entry| entry.key == key) {
                next.push(SpecificationEntry {
                    key,
                    problem: problem.clone(),
                    observed_revision: report.identity.input_revision,
                    state: SpecificationEntryState::Current,
                });
            }
        }
        self.changes.clear();
        for previous in &self.entries {
            if next.iter().any(|entry| entry.key == previous.key) {
                continue;
            }
            let mut previous = previous.clone();
            if previous
                .key
                .targets
                .iter()
                .any(|target| !target.exists(document))
            {
                previous.state = SpecificationEntryState::TargetRemoved;
                self.changes.push(previous);
            } else if report.coverage.iter().any(|coverage| {
                coverage.scope == previous.key.scope
                    && coverage.coverage == SpecificationCoverage::Evaluated
            }) {
                previous.state = SpecificationEntryState::Resolved;
                self.changes.push(previous);
            } else {
                previous.state = SpecificationEntryState::Unconfirmed;
                next.push(previous);
            }
        }
        self.entries = next;
        self.report = Some(report);
        true
    }

    pub fn recheck(&mut self, document: &FlowsheetDocument) {
        let ticket = self.begin(document);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            check_modeling_specifications(document, ticket.identity.session)
        }))
        .map_err(|_| ModelingCheckFailure::Panicked);
        self.finish(&ticket, result, document);
    }

    pub fn refresh(&mut self, document: &FlowsheetDocument) {
        self.observe_document(document);
        if self.state.needs_check() {
            self.recheck(document);
        }
    }
}

impl ModelingCheckSession {
    pub(crate) fn refresh_app(&mut self, app: &rf_ui::AppState) {
        self.refresh_workspace_for_package(&app.workspace, selected_package_components(app));
    }
    pub(crate) fn recheck_app(&mut self, app: &rf_ui::AppState) {
        self.recheck_workspace_for_package(&app.workspace, selected_package_components(app));
    }
    pub fn refresh_workspace(&mut self, workspace: &rf_ui::WorkspaceState) {
        self.refresh_workspace_for_package(workspace, None);
    }
    fn refresh_workspace_for_package(
        &mut self,
        workspace: &rf_ui::WorkspaceState,
        components: Option<&[ComponentId]>,
    ) {
        self.observe_document(&workspace.document);
        if self.package_components.as_deref() != components
            || self
                .state
                .needs_workspace_check(&workspace.flow_execution_qualification())
        {
            self.recheck_workspace_for_package(workspace, components);
        }
    }
    pub fn begin_workspace(
        &mut self,
        workspace: &rf_ui::WorkspaceState,
    ) -> WorkspaceModelingCheckTicket {
        self.observe_document(&workspace.document);
        self.state
            .begin_workspace(workspace.flow_execution_qualification())
    }
    pub fn finish_workspace(
        &mut self,
        ticket: &WorkspaceModelingCheckTicket,
        result: Result<ModelingSpecificationReport, ModelingCheckFailure>,
        workspace: &rf_ui::WorkspaceState,
    ) -> bool {
        let completion =
            self.state
                .finish_workspace(ticket, result, &workspace.flow_execution_qualification());
        self.apply_completion(completion, &workspace.document)
    }
    pub fn recheck_workspace(&mut self, workspace: &rf_ui::WorkspaceState) {
        self.recheck_workspace_for_package(workspace, None);
    }
    fn recheck_workspace_for_package(
        &mut self,
        workspace: &rf_ui::WorkspaceState,
        components: Option<&[ComponentId]>,
    ) {
        let ticket = self.begin_workspace(workspace);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            workspace_report(workspace, ticket.identity().session, components)
        }))
        .map_err(|_| ModelingCheckFailure::Panicked);
        if self.finish_workspace(&ticket, result, workspace) {
            self.package_components = components.map(<[_]>::to_vec);
        }
    }
}

// Bootstrap also publishes remapped component IDs for legacy projects. Read the
// current manifest so neither a catalog label nor the project selection defines the package.
fn selected_package_components(app: &rf_ui::AppState) -> Option<&[ComponentId]> {
    if !matches!(
        app.workspace.flow_plan.current(),
        rf_ui::flow_plan::FlowPlanConfiguration::Acyclic
    ) {
        return None;
    }
    let id = app.workspace.document.flowsheet.property_package_id()?;
    let manifest = app.entitlement.package_manifests.get(id)?;
    (manifest.source != rf_ui::PropertyPackageSource::RemoteEvaluationService
        && !manifest.component_ids.is_empty())
    .then_some(&manifest.component_ids)
}
