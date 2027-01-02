//! Desktop ownership of the downstream vapor task. The bounded search, file
//! checks, one-shot preview and formal verdict remain in the design service.
use super::*;
use crate::design_specifications::heater::{
    HeaterIssue,
    vapor::{CheckedVapor, VaporError, VaporIssue, VaporOutlet, VaporTask},
};
use crate::pr76_edit_session::specs::Field;
use rf_types::units::{MeasurementUnit, QuantityKind};
use std::time::{Duration, Instant};

pub(in crate::pr76_workbench) struct Dialog {
    pub(super) view: VaporDesignView,
    task: VaporTask,
    checked: Option<CheckedVapor>,
    trial: Option<FlowRunId>,
    preview: Option<VaporPreview>,
    formal: Option<FlowRunId>,
    last_update: Option<Instant>,
}

fn issue(error: VaporIssue) -> Diagnostic {
    let message = match error {
        VaporIssue::Heater(e) => return messages::issue(e),
        VaporIssue::InvalidFlash(_) => "请选择已连接气液出口的绝热闪蒸罐。",
        VaporIssue::UnsupportedPath => "入口须来自一台负荷加热器，中间只允许经过等焓阀。",
        VaporIssue::InvalidTarget => "目标气量须为正数，请检查 mol/s 或 kmol/h 单位。",
        VaporIssue::InvalidBounds => "负荷下限须小于上限，请检查 W 或 kW 单位。",
    };
    Diagnostic::new("studio.pr76.vapor_input", message)
}

fn input(text: &str, kind: QuantityKind, unit: MeasurementUnit) -> Option<f64> {
    let mut field = Field::new(kind, unit, None).expect("canonical SI display unit");
    field.replace(text);
    field.candidate().ok()
}

fn evidence(pass: &PassEvidence, actual: f64, target: f64) -> VaporEvidence {
    VaporEvidence {
        actual_mol_s: actual,
        residual_mol_s: actual - target,
        component_mol_s: pass.max_component_residual_mol_s,
        energy_w: pass.max_energy_residual_w,
        scaled: pass.max_scaled_residual,
    }
}

impl Dialog {
    pub(super) fn open(
        owner: &Workbench,
        unit_id: String,
        reading: Option<HeaterReading>,
    ) -> Result<Self, Diagnostic> {
        let w = owner.design_workspace().map_err(messages::issue)?;
        let flash = unit_id.as_str().into();
        let (heater, outlet) =
            VaporOutlet::upstream(&w.document.flowsheet, &flash).map_err(issue)?;
        let heater_id = heater.to_string();
        let stream_id = outlet.vapor.to_string();
        let (task, observed_mol_s, observed_result_id) = match reading {
            Some(r) => {
                if r.stream_id != stream_id {
                    return Err(messages::issue(HeaterIssue::NoCurrentForwardResult));
                }
                let (task, flow) = owner
                    .vapor_task_from_result(&r.result_id, heater, flash)
                    .map_err(issue)?;
                (task, Some(flow), Some(r.result_id))
            }
            None => (owner.vapor_task(heater, flash).map_err(issue)?, None, None),
        };
        Ok(Self {
            view: VaporDesignView {
                task_id: token(),
                action_id: token(),
                stage: Stage::Draft,
                unit_id,
                heater_id,
                stream_id,
                liquid_id: outlet.liquid.to_string(),
                observed_mol_s,
                observed_result_id,
                fields: HeaterFields::default(),
                message: None,
                check: None,
                progress: None,
                failure: None,
                trial: None,
                forward: None,
            },
            task,
            checked: None,
            trial: None,
            preview: None,
            formal: None,
            last_update: None,
        })
    }

    fn transition(&mut self, stage: Stage, message: Option<String>) {
        self.view.action_id = token();
        self.view.stage = stage;
        self.view.message = message;
        self.view.progress = None;
        self.view.failure = None;
        self.last_update = None;
    }

    pub(super) fn block(&mut self, message: Option<String>) {
        self.view.trial = None;
        self.view.check = None;
        self.transition(Stage::Blocked, message);
    }

    pub(super) fn check(&mut self, owner: &Workbench, fields: HeaterFields) {
        let power = |s| input(s, QuantityKind::Power, MeasurementUnit::Watt);
        self.task.edit(|s| {
            s.target_mol_s = input(
                &fields.target,
                QuantityKind::MolarFlow,
                MeasurementUnit::MolePerSecond,
            );
            s.bounds_w = power(&fields.lower).zip(power(&fields.upper));
        });
        self.view.fields = fields;
        self.preflight(owner);
    }

    fn preflight(&mut self, owner: &Workbench) {
        match self.task.preflight(owner).into_checked() {
            Ok(checked) => {
                let (lower_w, upper_w) = checked.bounds_w();
                let p = owner.project.as_ref().expect("checked project");
                let heater = &p.app.workspace.document.flowsheet.units[&checked.product().unit];
                self.view.check = Some(VaporCheck {
                    before_w: checked.original_duty_w(),
                    target_mol_s: checked.goal().target_mol_s,
                    lower_w,
                    upper_w,
                    outlet_pressure_pa: heater.parameters.outlet_pressure_pa,
                    fingerprint: p
                        .binding
                        .as_ref()
                        .expect("checked binding")
                        .fingerprint()
                        .to_owned(),
                });
                self.checked = Some(checked);
                self.transition(Stage::Ready, None);
            }
            Err(e) => {
                self.view.check = None;
                self.checked = None;
                self.transition(Stage::Draft, Some(issue(e).message));
            }
        }
    }

    pub(super) fn step(
        &mut self,
        owner: &mut Workbench,
        step: HeaterStep,
    ) -> Result<(), Diagnostic> {
        use HeaterStep::*;
        let next = match (self.view.stage, step) {
            (Stage::Ready | Stage::Candidate, Edit) => {
                owner
                    .project
                    .as_mut()
                    .ok_or_else(stale)?
                    .clear_heater_review();
                self.checked = None;
                self.trial = None;
                self.view.check = None;
                self.view.trial = None;
                Stage::Draft
            }
            (Stage::Ready, Trial) => {
                let checked = self.checked.take().ok_or_else(stale)?;
                self.trial = Some(
                    owner
                        .start_vapor_trial(&self.task, checked)
                        .map_err(messages::action)?,
                );
                Stage::Trial
            }
            (Stage::Candidate, Preview) => {
                let id = self.trial.as_ref().ok_or_else(stale)?;
                self.preview = Some(
                    owner
                        .preview_vapor(&self.task, id)
                        .map_err(messages::action)?,
                );
                Stage::Preview
            }
            (Stage::Preview, Dismiss) => {
                if !owner.dismiss_vapor_preview(&self.preview.take().ok_or_else(stale)?) {
                    return Err(stale());
                }
                Stage::Candidate
            }
            (Stage::Preview, Adopt) => {
                let preview = self.preview.take().ok_or_else(stale)?;
                owner
                    .adopt_vapor(&self.task, &preview)
                    .map_err(messages::action)?;
                Stage::Adopted
            }
            (Stage::Adopted, Forward) => {
                let id = self.trial.as_ref().ok_or_else(stale)?;
                self.formal = Some(owner.start_heater_forward(id).map_err(messages::action)?);
                Stage::Forward
            }
            _ => return Err(stale()),
        };
        self.transition(next, None);
        Ok(())
    }

    pub(super) fn completed(
        &mut self,
        owner: &mut Workbench,
        result: &Result<Outcome, Diagnostic>,
    ) {
        match self.view.stage {
            Stage::Trial => self.trial_done(owner, result),
            Stage::Forward => self.forward_done(owner, result),
            _ => {}
        }
    }

    fn trial_done(&mut self, owner: &Workbench, result: &Result<Outcome, Diagnostic>) {
        let id = self.trial.as_ref().expect("issued trial");
        if let Some(c) = owner.vapor_candidate(&self.task, id) {
            self.view.trial = Some(VaporTrialView {
                duty_w: c.duty_w(),
                method: c.method.into(),
                fingerprint: c.provenance().payload_fingerprint.clone(),
                samples: c.search.samples.len(),
                search_residual_mol_s: c.search.root.residual,
                evidence: evidence(&c.replay, c.actual_mol_s, c.checked().goal().target_mol_s),
            });
            self.transition(Stage::Candidate, None);
            return;
        }
        let failure = owner
            .vapor_trial_error(&self.task, id)
            .and_then(|(stage, error)| {
                Some(VaporFailure {
                    stage: stage.into(),
                    diagnostic: result.as_ref().err()?.clone(),
                    samples: match error {
                        VaporError::Search(f) => Some(f.samples.len()),
                        _ => None,
                    },
                })
            });
        self.trial = None;
        self.preflight(owner);
        if self.view.stage == Stage::Ready {
            self.view.failure = failure;
            self.view.message = Some(messages::stopped(result));
        }
    }

    fn forward_done(&mut self, owner: &mut Workbench, result: &Result<Outcome, Diagnostic>) {
        let id = self.formal.as_ref().expect("issued formal run");
        if let Some(review) = owner.vapor_forward_review(id) {
            let readings = review
                .evidence
                .as_ref()
                .ok()
                .map(|(pass, flow)| evidence(pass, *flow, review.goal.target_mol_s));
            self.view.forward = Some(VaporVerdict {
                result_id: owner.result_key(review.result),
                met: review.met(),
                evidence: readings,
            });
            self.transition(
                Stage::Reviewed,
                review
                    .evidence
                    .err()
                    .map(|_| "正式计算已收敛，气液两相或收支证据不足，无法判定目标。".into()),
            );
        } else if matches!(result, Ok(Outcome::Cancelled)) && owner.heater_context().is_ok() {
            self.transition(
                Stage::Adopted,
                Some("已取消正式复算。自动计算仍暂停。".into()),
            );
        } else {
            let error = owner
                .project
                .as_ref()
                .and_then(|p| p.package_error.as_ref())
                .cloned()
                .or_else(|| projection::issue(owner.session.state()));
            self.block(Some(
                error
                    .map(|d| d.message)
                    .unwrap_or_else(|| messages::stopped(result)),
            ));
        }
    }
}

impl Workbench {
    /// Called by the existing host loop only after checking for completion.
    /// Progress never consumes a request, rotates a grant or accepts a result.
    pub fn poll_vapor_progress(&mut self) -> Option<Reply> {
        if self.view_id.is_empty() || self.close.is_some() || self.worker.as_ref()?.finished() {
            return None;
        }
        let Active::Vapor(d) = self.design_dialog.as_ref()? else {
            return None;
        };
        let now = Instant::now();
        if d.view.stage != Stage::Trial
            || d.last_update
                .is_some_and(|last| now.duration_since(last) < Duration::from_millis(100))
        {
            return None;
        }
        let progress = self
            .vapor_trial_progress(&d.task, d.trial.as_ref()?)?
            .into();
        if d.view.progress.as_ref() == Some(&progress) {
            return None;
        }
        let Active::Vapor(d) = self.design_dialog.as_mut()? else {
            return None;
        };
        d.last_update = Some(now);
        d.view.progress = Some(progress);
        Some(self.reply(None, Ok(Outcome::Accepted), false))
    }
}
