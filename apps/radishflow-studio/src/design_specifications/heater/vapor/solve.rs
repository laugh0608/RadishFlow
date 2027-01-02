use super::*;
use crate::{WorkspaceSolveProgress, pr76_workbench::Diagnostic};
use rf_app::FlowRunId;
use rf_property_package::{LoadedPr76PropertyPackage, PackageProvenance};
use rf_solver::{SolveSnapshot, bounded};
use std::{ops::ControlFlow, sync::Arc};
use trial::{PassEvidence, TrialError, TrialPhase};

const MAX_BISECTIONS: usize = 64;

/// Only the latest search checkpoint is published. Replaying the candidate
/// does not count as another bounded search sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VaporProgress {
    pub stage: VaporStage,
    pub completed: usize,
    pub last: Option<bounded::Sample>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum VaporStage {
    #[default]
    Load,
    Probe {
        duty_w: f64,
    },
    Search,
    VerifySearch,
    Replay {
        duty_w: f64,
    },
    VerifyReplay {
        duty_w: f64,
    },
    Receive,
}

#[derive(Debug)]
pub enum VaporProbeError {
    Inner(Box<TrialError>),
    Balance(trial::EvidenceError),
    InvalidProducts,
    NotTwoPhase,
    TargetOutsideFlow { inlet_mol_s: f64 },
}

#[derive(Debug)]
pub enum VaporError {
    Ineligible(HeaterIssue),
    Cancelled,
    Package(Box<Diagnostic>),
    Search(bounded::Failure<VaporProbeError>),
    Replay(VaporProbeError),
    ReplayMismatch { duty_w: f64, residual_mol_s: f64 },
}

#[derive(Debug)]
pub struct VaporCandidate {
    pub(crate) run: FlowRunId,
    pub(crate) checked: Arc<CheckedVapor>,
    pub(crate) provenance: PackageProvenance,
    pub search: bounded::Solution,
    pub method: &'static str,
    pub actual_mol_s: f64,
    pub replay: PassEvidence,
}

impl VaporCandidate {
    pub fn run_id(&self) -> &FlowRunId {
        &self.run
    }
    pub fn checked(&self) -> &CheckedVapor {
        &self.checked
    }
    pub fn provenance(&self) -> &PackageProvenance {
        &self.provenance
    }
    pub fn duty_w(&self) -> f64 {
        self.search.root.input
    }
    pub fn residual_mol_s(&self) -> f64 {
        self.actual_mol_s - self.checked.goal.target_mol_s
    }
}

impl VaporGoal {
    pub(crate) fn observe(&self, snapshot: &SolveSnapshot) -> Result<f64, VaporProbeError> {
        let (actual, inlet_mol_s) = self.outlet.reading(snapshot)?;
        if self.target_mol_s >= inlet_mol_s {
            return Err(VaporProbeError::TargetOutsideFlow { inlet_mol_s });
        }
        Ok(actual)
    }
}

impl VaporOutlet {
    /// Called after the full snapshot balance and port check. A supercritical
    /// single phase can occupy the vapor port too, so require both products.
    pub(super) fn reading(&self, snapshot: &SolveSnapshot) -> Result<(f64, f64), VaporProbeError> {
        use VaporProbeError::*;
        let step = snapshot
            .steps
            .iter()
            .find(|step| step.unit_id == self.flash)
            .ok_or(InvalidProducts)?;
        let [input] = step.consumed_streams.as_slice() else {
            return Err(InvalidProducts);
        };
        let read = |id: &StreamId| {
            step.produced_streams
                .iter()
                .find(|s| &s.id == id)
                .filter(|s| snapshot.stream(id) == Some(*s))
                .ok_or(InvalidProducts)
        };
        let vapor = read(&self.vapor)?;
        let liquid = read(&self.liquid)?;
        if step.produced_streams.len() != 2
            || vapor.id == liquid.id
            || vapor.temperature_k != liquid.temperature_k
            || vapor.pressure_pa != liquid.pressure_pa
        {
            return Err(InvalidProducts);
        }
        if vapor.total_molar_flow_mol_s <= 0. || liquid.total_molar_flow_mol_s <= 0. {
            return Err(NotTwoPhase);
        }
        use rf_types::PhaseLabel;
        for (stream, label) in [(vapor, PhaseLabel::Vapor), (liquid, PhaseLabel::Liquid)] {
            // The overall record and the one physical phase each carry fraction 1.
            if !stream.total_molar_flow_mol_s.is_finite()
                || stream.phases.len() != 2
                || ![PhaseLabel::Overall, label].iter().all(|expected| {
                    stream
                        .phases
                        .iter()
                        .any(|p| &p.label == expected && p.phase_fraction == 1.)
                })
            {
                return Err(InvalidProducts);
            }
        }
        if !input.total_molar_flow_mol_s.is_finite() || input.total_molar_flow_mol_s <= 0. {
            return Err(InvalidProducts);
        }
        Ok((vapor.total_molar_flow_mol_s, input.total_molar_flow_mol_s))
    }
}

type Reading = (&'static str, PassEvidence, f64);

impl CheckedVapor {
    fn evaluate(
        &self,
        duty_w: f64,
        package: LoadedPr76PropertyPackage,
        progress: &mut impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
    ) -> Result<Reading, VaporProbeError> {
        let phase = TrialPhase::Duty;
        let inner = |e| VaporProbeError::Inner(Box::new(e));
        if progress(phase, None).is_break() {
            return Err(inner(TrialError::Cancelled(phase)));
        }
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = &self.inputs.original else {
            return Err(inner(TrialError::Ineligible(HeaterIssue::Changed)));
        };
        let mut duties = heat_duties_w.clone();
        if duties.insert(self.product.unit.clone(), duty_w) != Some(self.original_duty_w) {
            return Err(inner(TrialError::Ineligible(HeaterIssue::Changed)));
        }
        let (method, evidence, snapshot) = trial::solve(
            &self.product,
            phase,
            &self.inputs.flow,
            duties,
            package,
            progress,
        )
        .map_err(inner)?;
        let actual = self.goal.observe(&snapshot)?;
        Ok((method, evidence, actual))
    }

    pub(crate) fn compute(
        self: Arc<Self>,
        run: FlowRunId,
        load: impl Fn() -> Result<LoadedPr76PropertyPackage, Diagnostic>,
        mut progress: impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
        mut publish: impl FnMut(VaporProgress),
    ) -> Result<VaporCandidate, VaporError> {
        use VaporError::*;
        let check = || {
            load().map_err(|d| Package(Box::new(d))).and_then(|p| {
                if p.descriptor() != self.binding.package().descriptor()
                    || p.provenance().payload_fingerprint != self.binding.fingerprint()
                {
                    Err(Ineligible(HeaterIssue::Changed))
                } else {
                    Ok(p)
                }
            })
        };
        if progress(TrialPhase::Load, None).is_break() {
            return Err(Cancelled);
        }
        let package = check()?;
        let provenance = package.provenance().clone();
        let verify = || {
            let fresh = check()?;
            if fresh.provenance() != &provenance {
                return Err(Ineligible(HeaterIssue::Changed));
            }
            Ok(fresh)
        };
        let mut status = VaporProgress::default();
        let result = bounded::bisect(self.bounds_w, FLOW_TOLERANCE_MOL_S, MAX_BISECTIONS, |q| {
            status.stage = VaporStage::Probe { duty_w: q };
            publish(status);
            let (_, _, actual) = self.evaluate(q, package.clone(), &mut progress)?;
            let residual = actual - self.goal.target_mol_s;
            status.completed += 1;
            status.last = Some(bounded::Sample { input: q, residual });
            Ok(residual)
        });
        publish(VaporProgress {
            stage: VaporStage::VerifySearch,
            ..status
        });
        if matches!(&result, Err(bounded::Failure { reason: bounded::Stop::Evaluation {
            error: VaporProbeError::Inner(e), .. }, .. }) if matches!(**e, TrialError::Cancelled(_)))
            || progress(TrialPhase::Verify, None).is_break()
        {
            return Err(Cancelled);
        }
        // Reopen the original files even when the solver reports a failure.
        let fresh = verify()?;
        let search = result.map_err(Search)?;
        let duty_w = search.root.input;
        publish(VaporProgress {
            stage: VaporStage::Replay { duty_w },
            ..status
        });
        let replay = self.evaluate(duty_w, fresh, &mut progress);
        publish(VaporProgress {
            stage: VaporStage::VerifyReplay { duty_w },
            ..status
        });
        if matches!(&replay, Err(VaporProbeError::Inner(e)) if matches!(**e, TrialError::Cancelled(_)))
            || progress(TrialPhase::Verify, None).is_break()
        {
            return Err(Cancelled);
        }
        verify()?;
        let (method, replay, actual_mol_s) = replay.map_err(Replay)?;
        let residual_mol_s = actual_mol_s - self.goal.target_mol_s;
        if residual_mol_s.abs() > FLOW_TOLERANCE_MOL_S || replay.duty_w != duty_w {
            return Err(ReplayMismatch {
                duty_w,
                residual_mol_s,
            });
        }
        Ok(VaporCandidate {
            run,
            checked: self,
            provenance,
            search,
            method,
            actual_mol_s,
            replay,
        })
    }
}
