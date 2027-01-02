use super::{ForwardCheck, ForwardError, Host, Stage};
use crate::workspace_run_owner::FlowSubmissionError;
use crate::{
    FlowResultReview, StudioRunId, StudioRunOwner, StudioRunSubmission, WorkspaceRunSubmission,
    build_workspace_solve_request,
};
use rf_property_package::{
    LoadedPropertyPackage, PackageFailureKind, PackageListing, PackageLoadError, PackageProvenance,
    PackageResult, PropertyPackageDescriptor, PropertyPackageProvider,
};
use rf_types::RfError;
use rf_ui::{AppState, FlowRunId};
use std::time::SystemTime;

/// Check the actual load on the formal worker, before it can publish any
/// successful snapshot. Metadata alone does not identify a package revision.
struct BoundSource<P> {
    provider: P,
    descriptor: PropertyPackageDescriptor,
    provenance: PackageProvenance,
}

impl<P: PropertyPackageProvider> PropertyPackageProvider for BoundSource<P> {
    fn list_packages(&self, at: SystemTime) -> PackageResult<Vec<PackageListing>> {
        self.provider.list_packages(at)
    }

    fn load_package(&self, id: &str, at: SystemTime) -> PackageResult<LoadedPropertyPackage> {
        let package = self.provider.load_package(id, at)?;
        if package.descriptor() != &self.descriptor || package.provenance() != &self.provenance {
            return Err(PackageLoadError {
                kind: PackageFailureKind::IntegrityMismatch,
                package_id: Some(id.to_owned()),
                source: RfError::invalid_input(
                    "forward property package differs from the adopted trial",
                ),
            });
        }
        Ok(package)
    }
}

impl ForwardCheck {
    /// Supply the current local source and the Studio owner shared with other
    /// calculations. Only explicit calls can submit a new run, including retries.
    pub fn start(
        &mut self,
        host: Host<'_, &mut AppState>,
        owner: &mut StudioRunOwner,
        provider: impl PropertyPackageProvider + Send + 'static,
    ) -> Result<FlowRunId, ForwardError> {
        if !matches!(self.stage, Stage::Ready | Stage::Settled(_)) {
            return Err(ForwardError::WrongStage);
        }
        let basis = self.before_action(host.read())?;
        let source = BoundSource {
            provider,
            descriptor: basis.descriptor().clone(),
            provenance: basis.provenance().clone(),
        };
        let request =
            build_workspace_solve_request(host.app, &source.descriptor.manifest.package_id)
                .map_err(|e| ForwardError::Execution(Box::new(e)))?;
        let submission = match owner.submit_local_flow(host.app, request, source, host.now) {
            Ok(submission) => submission,
            Err(FlowSubmissionError::WorkerStart { id, error, .. }) => {
                // Worker startup already published an infrastructure failure.
                // Keep its identity so review and a manual retry remain possible.
                let summary = owner.flow_run_summary(&id).expect("recorded start failure");
                self.stage = Stage::Settled(Box::new(summary.clone()));
                self.binding.result = FlowResultReview::capture(&host.app.workspace);
                return Err(ForwardError::Execution(Box::new(error)));
            }
            Err(FlowSubmissionError::Preparation(error)) => {
                return Err(ForwardError::Execution(Box::new(error)));
            }
        };
        let StudioRunSubmission::Flow(WorkspaceRunSubmission::Accepted(id)) = submission else {
            return Err(ForwardError::Submission(Box::new(submission)));
        };
        self.binding.result = FlowResultReview::capture(&host.app.workspace);
        self.stage = Stage::Running(id.clone());
        Ok(id)
    }

    /// Use this in place of the regular Studio poll for this ID. Cancel through
    /// StudioRunOwner::cancel. Keep polling until settled, including after edits.
    pub fn poll(
        &mut self,
        host: Host<'_, &mut AppState>,
        owner: &mut StudioRunOwner,
    ) -> Result<bool, ForwardError> {
        let id = self.pending().ok_or(ForwardError::WrongStage)?.clone();
        if owner
            .activity()
            .is_none_or(|a| a.id != StudioRunId::Flow(id.clone()))
        {
            return Err(ForwardError::WrongRun);
        }
        if self.sync(host.read()).is_err() {
            // Revoke this ticket before the owner's start handshake or publication.
            host.app.workspace.revoke_flow_run(&id);
        }
        owner.poll(Some(host.app), host.now);
        let Some(summary) = owner.flow_run_summary(&id) else {
            return Ok(false);
        };
        self.stage = Stage::Settled(Box::new(summary.clone()));
        if let Some(issue) = &self.invalid {
            return Err(ForwardError::Ineligible(issue.clone()));
        }
        if summary.qualification != self.binding.qualification {
            return Err(ForwardError::WrongRun);
        }
        if summary.cancellation.is_some() {
            // A retry must start under the post-cancellation epoch.
            self.binding.qualification = host.app.workspace.flow_execution_qualification();
        }
        self.binding.result = FlowResultReview::capture(&host.app.workspace);
        Ok(true)
    }
}
