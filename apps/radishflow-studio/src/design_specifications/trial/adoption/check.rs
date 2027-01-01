//! Use the trial worker's load path and cancellation flag. Checks have their
//! own single-use tickets; a trial ID alone cannot settle a preview or write.
use super::super::{Reply, TrialCompletion, TrialFailure, TrialJob, TrialPhase, TrialWorker, Work};
use super::{AdoptionError, AdoptionPreview, DesignTask, Host, TrialSession, TrialStep};
use crate::design_specifications::DesignBasis;
use rf_app::{FlowRunDisposition, FlowRunId, FlowRunTicket};
use rf_property_package::{LocalThermoContext, PropertyPackageProvider};
use std::sync::{Arc, atomic::AtomicBool};

pub(in super::super) struct Pending {
    pub(in super::super) step: TrialStep,
    pub(in super::super) stop: Arc<AtomicBool>,
    pub(super) trial: FlowRunId,
    pub(super) confirmed: Option<AdoptionPreview>,
    ticket: FlowRunTicket,
}

#[must_use = "join even a cancelled check and collect its completion"]
pub struct AdoptionWorker {
    step: TrialStep,
    worker: TrialWorker,
}

impl AdoptionWorker {
    pub fn step(&self) -> &TrialStep {
        &self.step
    }
    pub fn is_finished(&self) -> bool {
        self.worker.is_finished()
    }
    pub fn join(self) -> AdoptionCompletion {
        AdoptionCompletion(self.worker.join())
    }
}

#[must_use = "return to the owning session to release the check slot"]
pub struct AdoptionCompletion(TrialCompletion);

fn rejected(failure: TrialFailure) -> AdoptionError {
    match failure {
        TrialFailure::Package(error) => AdoptionError::Package(error),
        TrialFailure::Worker(message) => AdoptionError::Worker(message),
        _ => unreachable!("package check cannot solve a trial"),
    }
}

impl TrialSession {
    pub(super) fn dispatch_check(
        &mut self,
        host: Host<'_>,
        basis: &DesignBasis,
        trial: &FlowRunId,
        confirmed: Option<AdoptionPreview>,
        provider: impl PropertyPackageProvider + Send + 'static,
    ) -> Result<AdoptionWorker, AdoptionError> {
        let w = &host.app.workspace;
        let ticket = self
            .acceptance
            .prepare(&w.document, w.flow_plan.generation());
        let step = TrialStep {
            run: ticket.run_id().clone(),
            phase: if confirmed.is_some() {
                TrialPhase::Confirm
            } else {
                TrialPhase::Preview
            },
        };
        let stop = Arc::new(AtomicBool::new(false));
        let job = TrialJob {
            step: step.clone(),
            stop: stop.clone(),
            work: Work::Load(basis.descriptor().manifest.package_id.clone()),
        };
        let worker = job.spawn(provider, |_| {}).map_err(|failure| {
            self.acceptance.revoke_run(step.run_id());
            let Reply::Failure(reason) = failure.reply else {
                unreachable!("failed spawn")
            };
            rejected(reason)
        })?;
        self.adoption = Some(Pending {
            step: step.clone(),
            stop,
            trial: trial.clone(),
            confirmed,
            ticket,
        });
        Ok(AdoptionWorker { step, worker })
    }

    pub(super) fn receive_check(
        &mut self,
        task: &DesignTask,
        host: Host<'_>,
        completion: AdoptionCompletion,
    ) -> Result<Option<(Pending, Box<LocalThermoContext>)>, AdoptionError> {
        let completion = completion.0;
        if self.adoption.as_ref().map(|p| &p.step) != Some(&completion.step) {
            return Ok(None);
        }
        let mut pending = self.adoption.take().expect("matching adoption check");
        if self.acceptance.pending() != Some(pending.step.run_id()) {
            self.sync(task, host).map_err(AdoptionError::Ineligible)?;
            return Ok(None);
        }
        let w = &host.app.workspace;
        if self
            .acceptance
            .accept(&mut pending.ticket, &w.document, w.flow_plan.generation())
            != FlowRunDisposition::Applied
        {
            self.acceptance.revoke();
            self.invalidate();
            return Err(AdoptionError::StalePreview);
        }
        match completion.reply {
            Reply::Loaded(context) => Ok(Some((pending, context))),
            Reply::Cancelled => {
                self.sync(task, host).map_err(AdoptionError::Ineligible)?;
                Ok(None)
            }
            Reply::Failure(reason) => {
                if matches!(reason, TrialFailure::Package(_)) {
                    self.invalidate();
                } else {
                    self.sync(task, host).map_err(AdoptionError::Ineligible)?;
                }
                Err(rejected(reason))
            }
            Reply::Computed(_) => unreachable!("adoption never executes a numerical trial"),
        }
    }
}
