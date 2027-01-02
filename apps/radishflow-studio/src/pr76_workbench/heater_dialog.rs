//! The dialog owns the issuing draft and opaque grants, but never the worker.
//! Changes to the plan and official results still pass through the workbench.
use super::*;
use crate::design_specifications::heater::{
    CheckedHeater,
    HeaterField::{Lower, Target as TargetField, Upper},
    HeaterOutlet, HeaterTask,
    trial::PassEvidence,
};
use HeaterStage as Stage;
use rf_app::FlowRunId;

mod messages;
mod vapor;

pub(super) struct Dialog {
    pub(super) view: HeaterDesignView,
    task: HeaterTask,
    checked: Option<CheckedHeater>,
    trial: Option<FlowRunId>,
    preview: Option<HeaterPreview>,
    formal: Option<FlowRunId>,
}

impl Dialog {
    fn open(
        owner: &Workbench,
        unit_id: String,
        reading: Option<HeaterReading>,
    ) -> Result<Self, Diagnostic> {
        let unit = unit_id.as_str().into();
        let (task, observed_k) = match reading {
            Some(reading) => {
                let product = HeaterOutlet {
                    unit,
                    port: "outlet".into(),
                    stream: reading.stream_id.as_str().into(),
                };
                let (task, k) = owner
                    .heater_task_from_result(&reading.result_id, product)
                    .map_err(messages::issue)?;
                (task, Some(k))
            }
            None => (owner.heater_task(unit).map_err(messages::issue)?, None),
        };
        let view = HeaterDesignView {
            task_id: token(),
            action_id: token(),
            unit_id,
            observed_k,
            stream_id: task.settings().product.stream.to_string(),
            fields: HeaterFields::default(),
            stage: Stage::Draft,
            message: None,
            check: None,
            trial: None,
            forward: None,
        };
        Ok(Self {
            view,
            task,
            checked: None,
            trial: None,
            preview: None,
            formal: None,
        })
    }

    fn transition(&mut self, stage: Stage, message: Option<String>) {
        self.view.action_id = token();
        self.view.stage = stage;
        self.view.message = message;
    }

    fn edit(&mut self, owner: &mut Workbench) {
        if let Some(p) = &mut owner.project {
            p.clear_heater_review();
        }
        self.checked = None;
        self.trial = None;
        self.preview = None;
        self.view.check = None;
        self.view.trial = None;
        self.transition(Stage::Draft, None);
    }

    fn check(&mut self, owner: &Workbench) {
        match self.task.preflight(owner).into_checked() {
            Ok(checked) => {
                let (lower_w, upper_w) = checked.bounds_w();
                let w = &owner
                    .project
                    .as_ref()
                    .expect("checked project")
                    .app
                    .workspace;
                self.view.check = Some(HeaterCheck {
                    before_w: checked.original_duty_w(),
                    target_k: checked.target_k(),
                    lower_w,
                    upper_w,
                    outlet_pressure_pa: w.document.flowsheet.units[&checked.product().unit]
                        .parameters
                        .outlet_pressure_pa,
                });
                self.checked = Some(checked);
                self.transition(Stage::Ready, None);
            }
            Err(error) => {
                self.view.check = None;
                self.checked = None;
                self.transition(Stage::Draft, Some(messages::issue(error).message));
            }
        }
    }

    fn step(&mut self, owner: &mut Workbench, step: HeaterStep) -> Result<(), Diagnostic> {
        use HeaterStep::*;
        let next = match (self.view.stage, step) {
            (Stage::Ready | Stage::Candidate, Edit) => {
                self.edit(owner);
                return Ok(());
            }
            (Stage::Ready, Trial) => {
                let checked = self.checked.take().ok_or_else(stale)?;
                self.trial = Some(
                    owner
                        .start_heater_trial(&self.task, checked)
                        .map_err(messages::action)?,
                );
                Stage::Trial
            }
            (Stage::Candidate, Preview) => {
                let id = self.trial.as_ref().ok_or_else(stale)?;
                self.preview = Some(
                    owner
                        .preview_heater(&self.task, id)
                        .map_err(messages::action)?,
                );
                Stage::Preview
            }
            (Stage::Preview, Dismiss) => {
                if !owner.dismiss_heater_preview(&self.preview.take().ok_or_else(stale)?) {
                    return Err(stale());
                }
                Stage::Candidate
            }
            (Stage::Preview, Adopt) => {
                let preview = self.preview.take().ok_or_else(stale)?;
                owner
                    .adopt_heater(&self.task, &preview)
                    .map_err(messages::action)?;
                Stage::Adopted
            }
            (Stage::Adopted, Forward) => {
                let trial = self.trial.as_ref().ok_or_else(stale)?;
                self.formal = Some(
                    owner
                        .start_heater_forward(trial)
                        .map_err(messages::action)?,
                );
                Stage::Forward
            }
            _ => return Err(stale()),
        };
        self.transition(next, None);
        Ok(())
    }

    fn trial_done(&mut self, owner: &Workbench, outcome: &Result<Outcome, Diagnostic>) {
        let Some(id) = self.trial.as_ref() else {
            return;
        };
        if let Some(candidate) = owner.heater_candidate(&self.task, id) {
            self.view.trial = Some(HeaterTrialView {
                duty_w: candidate.duty_w(),
                method: candidate.method().into(),
                fingerprint: candidate.provenance().payload_fingerprint.clone(),
                temperature_pass_k: candidate.by_temperature().temperature_k,
                evidence: evidence(candidate.by_duty(), candidate.residual_k()),
            });
            self.transition(Stage::Candidate, None);
        } else {
            let reason = owner
                .heater_trial_error(&self.task, id)
                .map(messages::trial)
                .unwrap_or_else(|| messages::stopped(outcome));
            self.trial = None;
            self.check(owner);
            if self.view.message.is_none() {
                self.view.message = Some(reason);
            }
        }
    }

    fn forward_done(&mut self, owner: &mut Workbench, outcome: &Result<Outcome, Diagnostic>) {
        let Some(id) = self.formal.as_ref() else {
            return;
        };
        if let Some(review) = owner.heater_forward_review(id) {
            let result_id = owner.result_key(review.result);
            let readings = review
                .evidence
                .as_ref()
                .ok()
                .map(|pass| evidence(pass, pass.temperature_k - review.target_k));
            self.view.forward = Some(HeaterVerdict {
                result_id,
                met: review.met(),
                evidence: readings,
            });
            self.transition(
                Stage::Reviewed,
                review
                    .evidence
                    .err()
                    .map(|_| "正式结果收支或出口证据不足，无法判定目标。".into()),
            );
        } else if matches!(outcome, Ok(Outcome::Cancelled)) && owner.heater_context().is_ok() {
            self.transition(
                Stage::Adopted,
                Some("已取消正式复算。自动计算仍暂停。".into()),
            );
        } else {
            let message = owner
                .project
                .as_ref()
                .and_then(|p| p.package_error.as_ref())
                .cloned()
                .or_else(|| projection::issue(owner.session.state()))
                .map(|e| e.message)
                .unwrap_or_else(|| messages::stopped(outcome));
            self.transition(Stage::Blocked, Some(message));
        }
    }
}

fn evidence(pass: &PassEvidence, residual_k: f64) -> HeaterEvidence {
    HeaterEvidence {
        actual_k: pass.temperature_k,
        residual_k,
        component_mol_s: pass.max_component_residual_mol_s,
        energy_w: pass.max_energy_residual_w,
        scaled: pass.max_scaled_residual,
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) enum Target {
    Temperature,
    Vapor,
}

pub(super) enum Active {
    Temperature(Box<Dialog>),
    Vapor(Box<vapor::Dialog>),
}

impl Active {
    fn open(
        owner: &Workbench,
        target: Target,
        unit_id: String,
        reading: Option<HeaterReading>,
    ) -> Result<Self, Diagnostic> {
        let p = owner.project.as_ref().ok_or_else(stale)?;
        if !p.authoring()
            || p.reviewing_saved
            || p.model_review_open()
            || owner.editing.reviewing_paste()
            || owner.session.drafts.pending_count() != 0
            || EditSession::workspace_pending(&p.app.workspace)
        {
            return Err(busy());
        }
        match target {
            Target::Temperature => {
                Dialog::open(owner, unit_id, reading).map(|d| Self::Temperature(Box::new(d)))
            }
            Target::Vapor => {
                vapor::Dialog::open(owner, unit_id, reading).map(|d| Self::Vapor(Box::new(d)))
            }
        }
    }

    fn grant(&self) -> (Target, &str, Stage) {
        match self {
            Self::Temperature(d) => (Target::Temperature, &d.view.action_id, d.view.stage),
            Self::Vapor(d) => (Target::Vapor, &d.view.action_id, d.view.stage),
        }
    }

    pub(super) fn temperature(&self) -> Option<Box<HeaterDesignView>> {
        let Self::Temperature(d) = self else {
            return None;
        };
        Some(Box::new(d.view.clone()))
    }

    pub(super) fn vapor(&self, phase: Phase) -> Option<Box<VaporDesignView>> {
        let Self::Vapor(d) = self else { return None };
        let mut view = d.view.clone();
        if phase == Phase::Draining {
            view.progress = None;
        }
        Some(Box::new(view))
    }

    fn check(&mut self, owner: &Workbench, fields: HeaterFields) {
        match self {
            Self::Temperature(d) => {
                d.task.edit(|s| {
                    s.replace(TargetField, &fields.target);
                    s.replace(Lower, &fields.lower);
                    s.replace(Upper, &fields.upper);
                });
                d.view.fields = fields;
                d.check(owner);
            }
            Self::Vapor(d) => d.check(owner, fields),
        }
    }

    fn step(&mut self, owner: &mut Workbench, step: HeaterStep) -> Result<(), Diagnostic> {
        let result = match self {
            Self::Temperature(d) => d.step(owner, step),
            Self::Vapor(d) => d.step(owner, step),
        };
        if let Err(error) = &result
            && error.code != "studio.workbench.stale"
        {
            let message = Some(error.message.clone());
            match self {
                Self::Temperature(d) => d.transition(Stage::Blocked, message),
                Self::Vapor(d) => d.block(message),
            }
        }
        result
    }
}

impl Workbench {
    pub(super) fn heater_completed(&mut self, result: &Result<Outcome, Diagnostic>) {
        let Some(mut dialog) = self.design_dialog.take() else {
            return;
        };
        match &mut dialog {
            Active::Temperature(d) => match d.view.stage {
                Stage::Trial => d.trial_done(self, result),
                Stage::Forward => d.forward_done(self, result),
                _ => {}
            },
            Active::Vapor(d) => d.completed(self, result),
        }
        self.design_dialog = Some(dialog);
    }

    pub(super) fn design_action(
        &mut self,
        target: Target,
        action: HeaterOperation,
    ) -> Result<Outcome, Diagnostic> {
        use HeaterOperation::*;
        if self.worker.is_some() || self.session.busy() {
            return Err(busy());
        }
        let grant = self.design_dialog.as_ref().map(Active::grant);
        match action {
            Open { unit_id, reading } if grant.is_none() => {
                self.design_dialog = Some(Active::open(self, target, unit_id, reading)?);
            }
            Check { action_id, fields } if grant == Some((target, &action_id, Stage::Draft)) => {
                for text in [&fields.target, &fields.lower, &fields.upper] {
                    check_numeric_length(text)?;
                }
                let mut d = self.design_dialog.take().ok_or_else(stale)?;
                d.check(self, fields);
                self.design_dialog = Some(d);
            }
            Step { action_id, step }
                if grant.is_some_and(|(kind, id, _)| kind == target && action_id == id) =>
            {
                let mut d = self.design_dialog.take().ok_or_else(stale)?;
                if matches!(step, HeaterStep::Close) {
                    self.project
                        .as_mut()
                        .ok_or_else(stale)?
                        .clear_heater_review();
                } else {
                    let result = d.step(self, step);
                    self.design_dialog = Some(d);
                    result?;
                }
            }
            _ => return Err(stale()),
        }
        Ok(Outcome::Accepted)
    }
}
