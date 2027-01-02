//! The worker only computes. A queued reply still needs the host's trial
//! ticket, the issuing draft, current inputs and the original package files.
use super::*;
use crate::design_specifications::heater::{
    CheckedHeater, HeaterTask,
    trial::{HeaterCandidate, TrialError, TrialPhase},
};
use rf_app::{FlowRunAcceptance, FlowRunDisposition, FlowRunId, FlowRunTicket};
use std::{
    ops::ControlFlow,
    sync::{Arc, atomic::AtomicBool},
};

pub(in crate::pr76_workbench) type TrialReply = Result<Box<HeaterCandidate>, Box<TrialError>>;

pub(super) struct TrialFailure {
    checked: Arc<CheckedHeater>,
    id: FlowRunId,
    error: Box<TrialError>,
}

pub(in crate::pr76_workbench) struct RunningTrial {
    checked: Arc<CheckedHeater>,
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
        !self.checked.task_current()
    }
}

impl Workbench {
    pub fn start_heater_trial(
        &mut self,
        task: &HeaterTask,
        checked: CheckedHeater,
    ) -> Result<FlowRunId, HeaterActionError> {
        use HeaterActionError::Ineligible;
        self.sync();
        checked.recheck(task, self).map_err(Ineligible)?;
        let source = Source::capture(self).map_err(Ineligible)?;
        let w = self.design_workspace().map_err(Ineligible)?;
        let mut acceptance = FlowRunAcceptance::new_session();
        let ticket = acceptance.prepare(&w.document, w.flow_plan.generation());
        let id = ticket.run_id().clone();
        let checked = Arc::new(checked);
        let stopped = Arc::new(AtomicBool::new(false));
        let state = RunningTrial {
            checked: checked.clone(),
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
            checked
                .clone()
                .compute(
                    run,
                    || source.load(),
                    |_, _| {
                        if stopped.load(Ordering::Acquire) || !checked.task_current() {
                            ControlFlow::Break(())
                        } else {
                            ControlFlow::Continue(())
                        }
                    },
                )
                .map(Box::new)
                .map_err(Box::new)
        })
        .map_err(|e| HeaterActionError::Worker(Box::new(e)))?;
        Ok(id)
    }

    pub fn heater_trial_error(&self, task: &HeaterTask, id: &FlowRunId) -> Option<&TrialError> {
        let failed = self.project.as_ref()?.heater.failure.as_ref()?;
        if &failed.id != id || failed.checked.recheck(task, self).is_err() {
            return None;
        }
        Some(&failed.error)
    }

    pub(in crate::pr76_workbench) fn finish_heater_trial(
        &mut self,
        mut state: RunningTrial,
        reply: TrialReply,
        consent: bool,
    ) -> Result<Outcome, Diagnostic> {
        if !consent || state.pending().is_none() || state.checked.recheck_live(self).is_err() {
            return Ok(Outcome::Cancelled);
        }
        let id = state.ticket.run_id().clone();
        let source = Source::capture(self).map_err(|_| stale())?;
        // The worker may have finished before a file was replaced. Check the
        // host grant again before attributing either readings or a failure.
        let reply = match (reply, source.check_files()) {
            // A second failed read must not overwrite the original stage.
            (Err(error), _) if matches!(*error, TrialError::Package { .. }) => Err(error),
            (reply, Ok(())) => reply,
            (_, Err(diagnostic)) => Err(Box::new(TrialError::Package {
                phase: TrialPhase::Verify,
                diagnostic: Box::new(diagnostic),
            })),
        };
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
                p.heater.failure = Some(TrialFailure {
                    checked: state.checked,
                    id,
                    error,
                });
                Err(diagnostic)
            }
        }
    }
}
