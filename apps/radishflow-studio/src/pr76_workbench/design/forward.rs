//! Compare only the result of an explicitly requested, post-adoption solve.
//! No trial stream or temperature is an input to this comparison.
use super::*;
use crate::{
    design_specifications::heater::{
        HeaterOutlet,
        trial::{EvidenceError, PassEvidence, TEMPERATURE_TOLERANCE_K, verify_forward},
        vapor::{FLOW_TOLERANCE_MOL_S, VaporGoal, VaporProbeError},
    },
    pr76_edit_session::Inputs,
};
use rf_app::FlowRunId;
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome;
use rf_ui::flow_plan::FlowPlanConfiguration;

pub(super) enum Goal {
    Temperature(f64),
    Vapor(VaporGoal),
}

pub(super) struct Forward {
    inputs: Inputs,
    history: String,
    trial: FlowRunId,
    product: HeaterOutlet,
    goal: Goal,
    duty_w: f64,
    run: Option<FlowRunId>,
    result: Option<ResultId>,
}

impl Forward {
    pub(super) fn adopted(p: &Project, change: adoption::DutyEdit<'_>) -> Self {
        Self {
            inputs: Inputs::capture(&p.app.workspace, p.binding.clone()),
            history: p.history_id.clone(),
            trial: change.trial.clone(),
            product: change.product.clone(),
            goal: change.goal,
            duty_w: change.after_w,
            run: None,
            result: None,
        }
    }

    fn current(&self, p: &Project) -> bool {
        let w = &p.app.workspace;
        self.history == p.history_id
            && self.inputs.matches(&Inputs::capture(w, p.binding.clone()))
            && matches!(w.flow_plan.current(), FlowPlanConfiguration::Pr76 { heat_duties_w }
                if heat_duties_w.get(&self.product.unit) == Some(&self.duty_w))
    }
}

impl HeaterReview {
    pub(in crate::pr76_workbench) fn owns_forward(&self, id: &FlowRunId) -> bool {
        self.forward.as_ref().and_then(|f| f.run.as_ref()) == Some(id)
    }
}

/// A formal result may converge yet miss the original target or lack proof
/// of its stream source and balances. In the latter case there is no verdict.
#[derive(Debug)]
pub struct HeaterForwardReview {
    pub trial: FlowRunId,
    pub run: FlowRunId,
    pub result: ResultId,
    pub product: HeaterOutlet,
    pub target_k: f64,
    pub duty_w: f64,
    pub fingerprint: String,
    pub evidence: Result<PassEvidence, EvidenceError>,
}

impl HeaterForwardReview {
    pub fn residual_k(&self) -> Option<f64> {
        Some(self.evidence.as_ref().ok()?.temperature_k - self.target_k)
    }

    pub fn met(&self) -> Option<bool> {
        Some(self.residual_k()?.abs() <= TEMPERATURE_TOLERANCE_K)
    }
}

#[derive(Debug)]
pub struct VaporForwardReview {
    pub trial: FlowRunId,
    pub run: FlowRunId,
    pub result: ResultId,
    pub product: HeaterOutlet,
    pub goal: VaporGoal,
    pub duty_w: f64,
    pub fingerprint: String,
    pub evidence: Result<(PassEvidence, f64), VaporProbeError>,
}

impl VaporForwardReview {
    pub fn residual_mol_s(&self) -> Option<f64> {
        Some(self.evidence.as_ref().ok()?.1 - self.goal.target_mol_s)
    }
    pub fn met(&self) -> Option<bool> {
        Some(self.residual_mol_s()?.abs() <= FLOW_TOLERANCE_MOL_S)
    }
}

impl Workbench {
    pub fn start_heater_forward(
        &mut self,
        trial: &FlowRunId,
    ) -> Result<FlowRunId, HeaterActionError> {
        use HeaterActionError::{Ineligible, Stale};
        self.sync();
        self.heater_context().map_err(Ineligible)?;
        let p = self.project.as_mut().ok_or(Stale)?;
        let forward = p.heater.forward.as_ref().ok_or(Stale)?;
        if &forward.trial != trial || forward.result.is_some() || !forward.current(p) {
            return Err(Stale);
        }
        let job = self
            .session
            .prepare_explicit(&p.app.workspace, p.binding.as_ref().ok_or(Stale)?)
            .ok_or(Stale)?;
        let id = job.run_id().clone();
        p.heater.forward.as_mut().expect("checked adoption").run = Some(id.clone());
        self.start_run(job, token())
            .map_err(|e| HeaterActionError::Worker(Box::new(e)))?;
        Ok(id)
    }

    pub(in crate::pr76_workbench) fn finish_heater_forward(&mut self, id: &FlowRunId) {
        if let Some(p) = &mut self.project
            && p.heater.owns_forward(id)
            && let Some(forward) = &mut p.heater.forward
        {
            forward.result = self.session.state().result_id;
        }
    }

    fn forward_evidence(&self, run: &FlowRunId) -> Option<ForwardEvidence<'_>> {
        let host = self.heater_context().ok()?;
        let p = self.project.as_ref()?;
        let forward = p.heater.forward.as_ref()?;
        let result = forward.result?;
        if !p.heater.owns_forward(run)
            || !forward.current(p)
            || Some(result) != host.state.result_id
        {
            return None;
        }
        let Pr76FlowExecutionOutcome::Acyclic(snapshot) = host.state.result.as_ref()? else {
            return None;
        };
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = host.workspace.flow_plan.current()
        else {
            return None;
        };
        Some(ForwardEvidence {
            forward,
            snapshot,
            result,
            fingerprint: host.binding.fingerprint().to_owned(),
            evidence: verify_forward(
                &host.workspace.document.flowsheet,
                heat_duties_w,
                &forward.product,
                snapshot,
            ),
        })
    }

    pub fn heater_forward_review(&self, run: &FlowRunId) -> Option<HeaterForwardReview> {
        let ForwardEvidence {
            forward,
            result,
            fingerprint,
            evidence,
            ..
        } = self.forward_evidence(run)?;
        let Goal::Temperature(target_k) = forward.goal else {
            return None;
        };
        Some(HeaterForwardReview {
            trial: forward.trial.clone(),
            run: run.clone(),
            result,
            product: forward.product.clone(),
            target_k,
            duty_w: forward.duty_w,
            fingerprint,
            evidence,
        })
    }

    pub fn vapor_forward_review(&self, run: &FlowRunId) -> Option<VaporForwardReview> {
        let ForwardEvidence {
            forward,
            snapshot,
            result,
            fingerprint,
            evidence,
        } = self.forward_evidence(run)?;
        let Goal::Vapor(goal) = &forward.goal else {
            return None;
        };
        Some(VaporForwardReview {
            trial: forward.trial.clone(),
            run: run.clone(),
            result,
            product: forward.product.clone(),
            duty_w: forward.duty_w,
            goal: goal.clone(),
            fingerprint,
            evidence: evidence
                .map_err(VaporProbeError::Balance)
                .and_then(|pass| Ok((pass, goal.observe(snapshot)?))),
        })
    }
}

struct ForwardEvidence<'a> {
    forward: &'a Forward,
    snapshot: &'a rf_solver::SolveSnapshot,
    result: ResultId,
    fingerprint: String,
    evidence: Result<PassEvidence, EvidenceError>,
}
