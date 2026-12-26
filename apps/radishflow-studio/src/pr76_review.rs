//! Read-only PR76 runs for an already opened Studio review. The host owns the
//! session and file selection. Only the frozen job crosses to a worker.
//! This path never creates an editable AppState or writes the project.

use std::{
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};

use rf_app::{
    FlowPlanGeneration, FlowRunAcceptance, FlowRunDisposition, FlowRunId, FlowRunTicket,
    FlowsheetDocument,
};
use rf_property_package::{
    LoadedPr76PropertyPackage, PackageFailureKind, PackageLoadError, PackageProvenance,
    PackageResult, Pr76PropertyPackageDescriptor, PropertyPackageSource,
    load_pr76_property_package_files,
};
use rf_solver::{
    SolveProgress, SolverControl,
    partitioned::{PartitionedProgress, PartitionedSolverControl},
    pr76_execution::{Pr76FlowExecutionOutcome, Pr76FlowPlan},
};
use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read};
use rf_types::{RfError, RfResult};

pub use crate::solver_bridge::pr76::Pr76RunFailure;
use crate::{
    StudioReadOnlyProject, WorkspaceSolveProgress, document_lifecycle_driver::document_from_stored,
    solver_bridge::pr76,
};

/// The selected local files and their validated content. A path or a package
/// name alone cannot distinguish a replacement with the same ID and version.
#[derive(Debug)]
struct Binding {
    manifest: PathBuf,
    payload: PathBuf,
    descriptor: Pr76PropertyPackageDescriptor,
    provenance: PackageProvenance,
}

/// Validate an offline desktop selection before either authoring or read-only review.
/// The local source implies the store's no-lease manifest contract.
pub fn load_local_pr76_package(
    manifest: &Path,
    payload: &Path,
) -> PackageResult<LoadedPr76PropertyPackage> {
    // The desktop accepts typed paths, including paths changed externally
    // between selection and publication. Never read a device or pipe as JSON.
    for path in [manifest, payload] {
        let meta = path.metadata().map_err(|error| PackageLoadError {
            kind: PackageFailureKind::ResourceUnavailable,
            package_id: None,
            source: RfError::invalid_input(format!("{}: {error}", path.display())),
        })?;
        if !meta.is_file() {
            return Err(PackageLoadError {
                kind: PackageFailureKind::ResourceUnavailable,
                package_id: None,
                source: RfError::invalid_input(format!(
                    "PR76 review requires a regular file: {}",
                    path.display()
                )),
            });
        }
    }
    let loaded = load_pr76_property_package_files(manifest, payload, SystemTime::now())?;
    // The review is offline and has no commercial entitlement provider.
    if loaded.manifest().source != PropertyPackageSource::LocalBundled {
        return Err(PackageLoadError {
            kind: PackageFailureKind::UnsupportedSource,
            package_id: Some(loaded.manifest().package_id.clone()),
            source: RfError::invalid_input("PR76 review requires a local bundled package"),
        });
    }
    Ok(loaded)
}

impl Binding {
    fn verify(&self) -> PackageResult<()> {
        let loaded = load_local_pr76_package(&self.manifest, &self.payload)?;
        if loaded.provenance() != &self.provenance || loaded.descriptor() != &self.descriptor {
            return Err(PackageLoadError {
                kind: PackageFailureKind::MetadataMismatch,
                package_id: Some(self.descriptor.manifest.package_id.clone()),
                source: RfError::invalid_input(
                    "PR76 package changed after selection; select it again",
                ),
            });
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Pr76ReviewSession {
    document: Arc<FlowsheetDocument>,
    file_sha256: String,
    plan: Arc<Pr76FlowPlan>,
    generation: FlowPlanGeneration,
    acceptance: FlowRunAcceptance,
    binding: Option<Binding>,
    cancellation: Option<Arc<AtomicBool>>,
    accepted: Option<Pr76ReviewResult>,
}

/// Accepted success or diagnostic for the session's current package. A cancelled
/// or discarded job is never exposed as a result.
#[derive(Debug)]
pub struct Pr76ReviewResult {
    pub run_id: FlowRunId,
    pub outcome: Result<Pr76FlowExecutionOutcome, Pr76RunFailure>,
}

impl Pr76ReviewSession {
    /// Re-parse the retained bytes with PR76 support only. Every open starts a
    /// distinct session, even for identical project bytes and revision.
    pub fn open(review: &StudioReadOnlyProject) -> RfResult<Self> {
        let StudioReadOnlyProject::V4(source) = review else {
            return Err(unsupported_project());
        };
        let contents = source.original_json();
        let ProjectV4Read::Editable(project) =
            project_v4::parse_with_support(contents, FlowPlanSupport::Pr76)?
        else {
            return Err(unsupported_project());
        };
        let plan =
            pr76::plan_from_stored(&project.steady_state_plan).ok_or_else(unsupported_project)?;
        Ok(Self {
            document: Arc::new(document_from_stored(project.document)),
            file_sha256: rf_store::sha256_hex(contents.as_bytes()),
            plan: Arc::new(plan),
            generation: FlowPlanGeneration::fresh(),
            acceptance: FlowRunAcceptance::new_session(),
            binding: None,
            cancellation: None,
            accepted: None,
        })
    }

    pub fn document(&self) -> &FlowsheetDocument {
        &self.document
    }

    pub fn file_sha256(&self) -> &str {
        &self.file_sha256
    }

    pub fn plan(&self) -> &Pr76FlowPlan {
        &self.plan
    }

    pub fn package(&self) -> Option<(&Pr76PropertyPackageDescriptor, &PackageProvenance)> {
        self.binding
            .as_ref()
            .map(|b| (&b.descriptor, &b.provenance))
    }

    pub fn pending(&self) -> Option<&FlowRunId> {
        self.acceptance.pending()
    }

    /// Last accepted outcome while the bound package is in date. On an external
    /// file-change notification call revalidate_package before presenting it.
    /// No disk I/O occurs during painting.
    pub fn result(&self) -> Option<&Pr76ReviewResult> {
        self.result_at(SystemTime::now())
    }

    fn result_at(&self, now: SystemTime) -> Option<&Pr76ReviewResult> {
        let manifest = &self.binding.as_ref()?.descriptor.manifest;
        if manifest.expires_at.is_some_and(|expires| expires <= now) {
            return None;
        }
        self.accepted.as_ref()
    }

    /// Changing selection invalidates pending and published work even when
    /// the replacement fails to load or restores the original bytes.
    pub fn clear_package(&mut self) {
        self.signal_cancel();
        self.acceptance.input_changed();
        self.accepted = None;
        self.binding = None;
    }

    /// Select and load files for this attempt. Only validated numerical inputs
    /// go to the worker. Loading errors do not leave an older result current.
    pub fn prepare(&mut self, manifest: &Path, payload: &Path) -> PackageResult<Pr76ReviewJob> {
        self.clear_package();
        let package = load_local_pr76_package(manifest, payload)?;
        self.binding = Some(Binding {
            manifest: manifest.to_owned(),
            payload: payload.to_owned(),
            descriptor: package.descriptor().clone(),
            provenance: package.provenance().clone(),
        });
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancellation = Some(cancel.clone());
        Ok(Pr76ReviewJob {
            document: self.document.clone(),
            plan: self.plan.clone(),
            ticket: self.acceptance.prepare(&self.document, &self.generation),
            package,
            cancel,
        })
    }

    /// Recheck the bound package on disk without automatically adopting a replacement.
    pub fn revalidate_package(&mut self) -> PackageResult<()> {
        if let Some(binding) = &self.binding
            && let Err(error) = binding.verify()
        {
            self.clear_package();
            return Err(error);
        }
        Ok(())
    }

    /// Only the target attempt can be cancelled. Revoke acceptance immediately,
    /// including when the worker has already returned but its reply is queued.
    pub fn cancel(&mut self, target: &FlowRunId) -> bool {
        if !self.acceptance.revoke_run(target) {
            return false;
        }
        self.signal_cancel();
        true
    }

    fn signal_cancel(&mut self) {
        if let Some(flag) = self.cancellation.take() {
            flag.store(true, Ordering::Release);
        }
    }

    /// Consume the one-shot reply. Reject stale attempts before touching files
    /// belonging to a newer selection. Verify the actual package before publication.
    pub fn accept(
        &mut self,
        mut completion: Pr76ReviewCompletion,
    ) -> PackageResult<FlowRunDisposition> {
        let disposition =
            self.acceptance
                .accept(&mut completion.ticket, &self.document, &self.generation);
        if disposition == FlowRunDisposition::Applied {
            self.cancellation = None;
            self.revalidate_package()?;
            self.accepted = Some(Pr76ReviewResult {
                run_id: completion.ticket.run_id().clone(),
                outcome: completion.outcome,
            });
        }
        Ok(disposition)
    }
}

impl Drop for Pr76ReviewSession {
    fn drop(&mut self) {
        self.signal_cancel();
    }
}

fn unsupported_project() -> RfError {
    RfError::invalid_input("read-only review requires a supported v4 PR76 project")
        .with_diagnostic_code("studio.pr76_review.unsupported_project")
}

#[derive(Debug)]
#[must_use = "execute the job or cancel its run in the owning session"]
pub struct Pr76ReviewJob {
    document: Arc<FlowsheetDocument>,
    plan: Arc<Pr76FlowPlan>,
    package: LoadedPr76PropertyPackage,
    ticket: FlowRunTicket,
    cancel: Arc<AtomicBool>,
}

#[derive(Debug)]
#[must_use = "return the completion to the owning review session"]
pub struct Pr76ReviewCompletion {
    ticket: FlowRunTicket,
    outcome: Result<Pr76FlowExecutionOutcome, Pr76RunFailure>,
}

impl Pr76ReviewJob {
    pub fn run_id(&self) -> &FlowRunId {
        self.ticket.run_id()
    }

    /// Run on a host-selected thread. The callback observes solver checkpoints.
    /// Associate queued notifications with run_id and ignore superseded IDs.
    pub fn execute(self, on_progress: impl FnMut(WorkspaceSolveProgress)) -> Pr76ReviewCompletion {
        let outcome = execute_snapshot(
            &self.document.flowsheet,
            &self.plan,
            self.package,
            self.cancel,
            on_progress,
        );
        Pr76ReviewCompletion {
            ticket: self.ticket,
            outcome,
        }
    }
}

/// Both desktop surfaces execute a frozen model. Session tickets and the
/// permission to publish stay with the surface that owns the task.
pub fn execute_snapshot(
    flowsheet: &rf_model::Flowsheet,
    plan: &Pr76FlowPlan,
    package: LoadedPr76PropertyPackage,
    cancel: Arc<AtomicBool>,
    on_progress: impl FnMut(WorkspaceSolveProgress),
) -> Result<Pr76FlowExecutionOutcome, Pr76RunFailure> {
    let mut control = ReviewControl {
        cancel,
        on_progress,
    };
    if control.cancel.load(Ordering::Acquire) {
        return Ok(Pr76FlowExecutionOutcome::Cancelled);
    }
    package
        .check_available(SystemTime::now())
        .map_err(Pr76RunFailure::Package)?;
    pr76::execute(flowsheet, plan, package, &mut control)
}

struct ReviewControl<F> {
    cancel: Arc<AtomicBool>,
    on_progress: F,
}

impl<F: FnMut(WorkspaceSolveProgress)> ReviewControl<F> {
    fn report(&mut self, progress: WorkspaceSolveProgress) -> ControlFlow<()> {
        if self.cancel.load(Ordering::Acquire) {
            return ControlFlow::Break(());
        }
        (self.on_progress)(progress);
        if self.cancel.load(Ordering::Acquire) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

impl<F: FnMut(WorkspaceSolveProgress)> SolverControl for ReviewControl<F> {
    fn checkpoint(&mut self, progress: SolveProgress) -> ControlFlow<()> {
        self.report(WorkspaceSolveProgress::Solving(progress))
    }
}

impl<F: FnMut(WorkspaceSolveProgress)> PartitionedSolverControl for ReviewControl<F> {
    fn checkpoint(&mut self, progress: PartitionedProgress) -> ControlFlow<()> {
        self.report(WorkspaceSolveProgress::Partitioned(progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{StudioProjectOpen, read_studio_project_for_review};

    fn example() -> (Pr76ReviewSession, Pr76ReviewJob) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        let StudioProjectOpen::ReadOnly(review) =
            read_studio_project_for_review(&root.join("acyclic.rfproj.json")).unwrap()
        else {
            panic!("expected a read-only project");
        };
        let mut session = Pr76ReviewSession::open(&review).unwrap();
        let job = session
            .prepare(
                &root.join("full-manifest.json"),
                &root.join("full-payload.json"),
            )
            .unwrap();
        (session, job)
    }

    #[test]
    fn package_expiry_hides_a_previously_accepted_result_without_a_file_change() {
        let (mut session, job) = example();
        assert_eq!(
            session.accept(job.execute(|_| {})).unwrap(),
            FlowRunDisposition::Applied
        );
        let now = SystemTime::now();
        let expires = now + std::time::Duration::from_secs(10);
        session
            .binding
            .as_mut()
            .unwrap()
            .descriptor
            .manifest
            .expires_at = Some(expires);
        assert!(session.result_at(now).is_some());
        assert!(session.result_at(expires).is_none());
    }

    #[test]
    fn clearing_the_binding_at_a_checkpoint_and_closing_the_session_stop_the_worker() {
        let (mut session, job) = example();
        let interrupted = job.execute(|_| session.clear_package());
        assert!(matches!(
            interrupted.outcome,
            Ok(Pr76FlowExecutionOutcome::Cancelled)
        ));
        assert!(session.pending().is_none());
        assert!(session.package().is_none());

        let (session, job) = example();
        drop(session);
        let closed = job.execute(|_| panic!("session already closed"));
        assert!(matches!(
            closed.outcome,
            Ok(Pr76FlowExecutionOutcome::Cancelled)
        ));
    }
}
