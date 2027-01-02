//! Temperature and vapor trials share one worker, revocation and host ticket.
//! The numerical job has no authority to change the project or formal readings.
mod diagnostics;

use super::*;
use crate::design_specifications::heater::{
    CheckedHeater, HeaterTask,
    trial::{HeaterCandidate, TrialError, TrialPhase},
    vapor::{CheckedVapor, VaporCandidate, VaporError, VaporProgress, VaporStage, VaporTask},
};
use rf_app::{FlowRunAcceptance, FlowRunDisposition, FlowRunId, FlowRunTicket};
use std::{
    ops::ControlFlow,
    sync::{Arc, Mutex, atomic::AtomicBool},
};

#[derive(Clone)]
enum Inputs {
    Temperature(Arc<CheckedHeater>),
    Vapor(Arc<CheckedVapor>, Arc<Mutex<VaporProgress>>),
}

pub(in crate::pr76_workbench) enum TrialReply {
    Temperature(Result<Box<HeaterCandidate>, Box<TrialError>>),
    Vapor(Result<Box<VaporCandidate>, Box<VaporError>>),
}

pub(super) enum TrialFailure {
    Temperature(Arc<CheckedHeater>, FlowRunId, Box<TrialError>),
    Vapor(Arc<CheckedVapor>, FlowRunId, Box<VaporError>, VaporStage),
}

impl Inputs {
    fn expired(&self) -> bool {
        match self {
            Self::Temperature(c) => !c.task_current(),
            Self::Vapor(c, _) => !c.task_current(),
        }
    }

    fn recheck(&self, owner: &Workbench) -> Result<(), HeaterIssue> {
        match self {
            Self::Temperature(c) => c.recheck_live(owner),
            Self::Vapor(c, _) => c.recheck_live(owner),
        }
    }

    fn compute(&self, id: FlowRunId, source: Source, stopped: &AtomicBool) -> TrialReply {
        let progress = |_, _| {
            if stopped.load(Ordering::Acquire) || self.expired() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let load = || source.load();
        match self {
            Self::Temperature(c) => TrialReply::Temperature(
                c.clone()
                    .compute(id, load, progress)
                    .map(Box::new)
                    .map_err(Box::new),
            ),
            Self::Vapor(c, latest) => TrialReply::Vapor(
                c.clone()
                    .compute(id, load, progress, |status| {
                        *latest.lock().expect("vapor progress") = status;
                    })
                    .map(Box::new)
                    .map_err(Box::new),
            ),
        }
    }
}

pub(in crate::pr76_workbench) struct RunningTrial {
    inputs: Inputs,
    acceptance: FlowRunAcceptance,
    ticket: FlowRunTicket,
    stopped: Arc<AtomicBool>,
}

impl RunningTrial {
    pub(in crate::pr76_workbench) fn pending(&self) -> Option<&FlowRunId> {
        self.acceptance.pending()
    }

    pub(in crate::pr76_workbench) fn revoke(&mut self) -> bool {
        let revoked = self.acceptance.revoke_run(self.ticket.run_id());
        self.stopped.store(true, Ordering::Release);
        revoked
    }

    pub(in crate::pr76_workbench) fn expired(&self) -> bool {
        self.inputs.expired()
    }
}

impl Workbench {
    pub fn start_heater_trial(
        &mut self,
        task: &HeaterTask,
        checked: CheckedHeater,
    ) -> Result<FlowRunId, HeaterActionError> {
        self.sync();
        checked
            .recheck(task, self)
            .map_err(HeaterActionError::Ineligible)?;
        self.start_trial(Inputs::Temperature(Arc::new(checked)))
    }

    pub fn start_vapor_trial(
        &mut self,
        task: &VaporTask,
        checked: CheckedVapor,
    ) -> Result<FlowRunId, HeaterActionError> {
        self.sync();
        checked
            .recheck(task, self)
            .map_err(HeaterActionError::Ineligible)?;
        self.start_trial(Inputs::Vapor(Arc::new(checked), Arc::default()))
    }

    fn start_trial(&mut self, inputs: Inputs) -> Result<FlowRunId, HeaterActionError> {
        use HeaterActionError::Ineligible;
        let source = Source::capture(self).map_err(Ineligible)?;
        let w = self.design_workspace().map_err(Ineligible)?;
        let mut acceptance = FlowRunAcceptance::new_session();
        let ticket = acceptance.prepare(&w.document, w.flow_plan.generation());
        let id = ticket.run_id().clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let state = RunningTrial {
            inputs: inputs.clone(),
            acceptance,
            ticket,
            stopped: stopped.clone(),
        };
        self.session.pause();
        self.project
            .as_mut()
            .expect("checked project")
            .clear_heater_review();
        let run = id.clone();
        self.spawn_heater_trial(state, id.clone(), move || {
            inputs.compute(run, source, &stopped)
        })
        .map_err(|e| HeaterActionError::Worker(Box::new(e)))?;
        Ok(id)
    }

    pub fn heater_trial_error(&self, task: &HeaterTask, id: &FlowRunId) -> Option<&TrialError> {
        let TrialFailure::Temperature(checked, run, error) =
            self.project.as_ref()?.heater.failure.as_ref()?
        else {
            return None;
        };
        (run == id && checked.recheck(task, self).is_ok()).then_some(error)
    }

    /// A progress read cannot claim a queued result or keep the draft alive.
    pub fn vapor_trial_progress(&self, task: &VaporTask, id: &FlowRunId) -> Option<VaporProgress> {
        let trial = self.worker.as_ref()?.trial.as_ref()?;
        let Inputs::Vapor(checked, latest) = &trial.inputs else {
            return None;
        };
        if trial.pending() != Some(id) || !checked.same_task(task) {
            return None;
        }
        Some(*latest.lock().expect("vapor progress"))
    }

    /// Keep the first failing phase alongside the original typed cause and samples.
    pub fn vapor_trial_error(
        &self,
        task: &VaporTask,
        id: &FlowRunId,
    ) -> Option<(VaporStage, &VaporError)> {
        let TrialFailure::Vapor(checked, run, error, stage) =
            self.project.as_ref()?.heater.failure.as_ref()?
        else {
            return None;
        };
        (run == id && checked.recheck(task, self).is_ok()).then_some((*stage, error))
    }

    pub(in crate::pr76_workbench) fn finish_heater_trial(
        &mut self,
        mut state: RunningTrial,
        reply: TrialReply,
        consent: bool,
    ) -> Result<Outcome, Diagnostic> {
        if !consent || state.pending().is_none() || state.inputs.recheck(self).is_err() {
            return Ok(Outcome::Cancelled);
        }
        let id = state.ticket.run_id().clone();
        // A queued reply may outlive the original package files.
        let files = Source::capture(self).map_err(|_| stale())?.check_files();
        let p = self.project.as_mut().ok_or_else(stale)?;
        let w = &p.app.workspace;
        if state.expired()
            || state
                .acceptance
                .accept(&mut state.ticket, &w.document, w.flow_plan.generation())
                != FlowRunDisposition::Applied
        {
            return Ok(Outcome::Cancelled);
        }
        match (state.inputs, reply) {
            (Inputs::Temperature(checked), TrialReply::Temperature(reply)) => {
                let reply = match (reply, files) {
                    (Err(error), _) if matches!(*error, TrialError::Package { .. }) => Err(error),
                    (reply, Ok(())) => reply,
                    (_, Err(diagnostic)) => Err(Box::new(TrialError::Package {
                        phase: TrialPhase::Verify,
                        diagnostic: Box::new(diagnostic),
                    })),
                };
                match reply {
                    Ok(candidate) if candidate.run_id() == &id => {
                        p.heater.candidate = Some(candidate);
                        Ok(Outcome::Accepted)
                    }
                    Ok(_) => Err(stale()),
                    Err(error) => {
                        let diagnostic = match &*error {
                            TrialError::Cancelled(_) => return Ok(Outcome::Cancelled),
                            TrialError::Package { diagnostic, .. } => (**diagnostic).clone(),
                            _ => Diagnostic::new(
                                "studio.pr76.heater_trial_failed",
                                "加热器试算未取得可采纳的候选。",
                            ),
                        };
                        p.heater.failure = Some(TrialFailure::Temperature(checked, id, error));
                        Err(diagnostic)
                    }
                }
            }
            (Inputs::Vapor(checked, latest), TrialReply::Vapor(reply)) => {
                let stage = latest.lock().expect("vapor progress").stage;
                let (error, stage) = match (reply, files) {
                    (Err(e), _) if matches!(*e, VaporError::Cancelled) => {
                        return Ok(Outcome::Cancelled);
                    }
                    (Err(e), _) if matches!(*e, VaporError::Package(_)) => (e, stage),
                    (_, Err(d)) => (
                        Box::new(VaporError::Package(Box::new(d))),
                        VaporStage::Receive,
                    ),
                    (Err(e), Ok(())) => {
                        let stage = diagnostics::failure_stage(&e, stage);
                        (e, stage)
                    }
                    (Ok(candidate), Ok(())) if candidate.run_id() == &id => {
                        p.heater.vapor = Some(candidate);
                        return Ok(Outcome::Accepted);
                    }
                    _ => return Err(stale()),
                };
                let diagnostic = diagnostics::vapor(&checked, &error, stage);
                p.heater.failure = Some(TrialFailure::Vapor(checked, id, error, stage));
                Err(diagnostic)
            }
            _ => Err(stale()),
        }
    }
}
