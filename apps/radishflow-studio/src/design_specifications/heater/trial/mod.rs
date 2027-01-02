//! One checked heater, two independent acyclic executions. No formal plan,
//! result or history is writable from the numerical path.
mod balance;
mod passes;
pub(super) use passes::solve;

use super::{CheckedHeater, HeaterIssue};
use crate::{WorkspaceSolveProgress, pr76_review::Pr76RunFailure, pr76_workbench::Diagnostic};
pub(crate) use balance::verify as verify_forward;
pub use balance::{EvidenceError, PassEvidence};
use rf_app::FlowRunId;
use rf_property_package::{LoadedPr76PropertyPackage, PackageProvenance};
use rf_solver::pr76_execution::Pr76FlowPlan;
use std::ops::ControlFlow;

/// Absolute error in the actual Heater outlet, in K. Independent of the PH
/// solver's internal stopping tolerances.
pub const TEMPERATURE_TOLERANCE_K: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrialPhase {
    Load,
    Temperature,
    Duty,
    Verify,
}

#[derive(Debug)]
pub enum TrialError {
    Ineligible(HeaterIssue),
    Cancelled(TrialPhase),
    Package {
        phase: TrialPhase,
        diagnostic: Box<Diagnostic>,
    },
    Solve {
        phase: TrialPhase,
        failure: Box<Pr76RunFailure>,
    },
    TargetEnthalpy(Box<rf_types::RfError>),
    Evidence {
        phase: TrialPhase,
        reason: EvidenceError,
    },
    OutsideBounds {
        duty_w: f64,
        bounds_w: (f64, f64),
    },
    TemperatureMismatch {
        phase: TrialPhase,
        target_k: f64,
        actual_k: f64,
    },
}

/// Owned only by the hosting project. Copies of the pass readings cannot
/// authorize a later action.
#[derive(Debug)]
pub struct HeaterCandidate {
    run: FlowRunId,
    checked: std::sync::Arc<CheckedHeater>,
    method: &'static str,
    provenance: PackageProvenance,
    temperature: PassEvidence,
    target_enthalpy_flow_w: f64,
    duty: PassEvidence,
}

impl HeaterCandidate {
    pub fn run_id(&self) -> &FlowRunId {
        &self.run
    }

    pub fn checked(&self) -> &CheckedHeater {
        &self.checked
    }

    pub fn method(&self) -> &'static str {
        self.method
    }

    pub fn package_id(&self) -> &str {
        self.checked.binding.package().identity().package_id()
    }

    pub fn package_version(&self) -> &str {
        self.checked.binding.package().identity().version()
    }

    pub fn provenance(&self) -> &PackageProvenance {
        &self.provenance
    }

    pub fn by_temperature(&self) -> &PassEvidence {
        &self.temperature
    }

    pub fn by_duty(&self) -> &PassEvidence {
        &self.duty
    }

    /// Outlet TP evaluated with the inner PH precision, before the PH replay.
    /// The unmodified full TP pass remains available via by_temperature().
    pub fn target_enthalpy_flow_w(&self) -> f64 {
        self.target_enthalpy_flow_w
    }

    pub fn duty_w(&self) -> f64 {
        self.target_enthalpy_flow_w - self.temperature.inlet_enthalpy_flow_w
    }

    pub fn residual_k(&self) -> f64 {
        self.duty.temperature_k - self.checked.target_k()
    }
}

impl CheckedHeater {
    /// The host supplies a verified loader bound to the original directory.
    /// A failed pass still has to pass source verification before its
    /// numerical diagnostic can be attributed to the current package.
    pub(crate) fn compute(
        self: std::sync::Arc<Self>,
        run: FlowRunId,
        load: impl Fn() -> Result<LoadedPr76PropertyPackage, Diagnostic>,
        mut progress: impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
    ) -> Result<HeaterCandidate, TrialError> {
        use TrialPhase::*;
        let read = |phase| {
            load().map_err(|diagnostic| TrialError::Package {
                phase,
                diagnostic: Box::new(diagnostic),
            })
        };
        checkpoint(&mut progress, Load)?;
        let package = read(Load)?;
        let provenance = package.provenance().clone();
        let reload = |phase| {
            let fresh = read(phase)?;
            if fresh.provenance() != &provenance
                || fresh.descriptor() != self.binding.package().descriptor()
            {
                return Err(TrialError::Ineligible(HeaterIssue::Changed));
            }
            Ok(fresh)
        };
        let compute = || {
            checkpoint(&mut progress, Temperature)?;
            let (temperature, target_enthalpy_flow_w) =
                passes::temperature(&self, package, &mut progress)?;
            let duty_w = target_enthalpy_flow_w - temperature.inlet_enthalpy_flow_w;
            let (min, max) = self.bounds_w();
            if !(min..=max).contains(&duty_w) {
                return Err(TrialError::OutsideBounds {
                    duty_w,
                    bounds_w: (min, max),
                });
            }
            checkpoint(&mut progress, Duty)?;
            let (method, duty) = passes::duty(&self, duty_w, reload(Duty)?, &mut progress)?;
            if duty.inlet_enthalpy_flow_w != temperature.inlet_enthalpy_flow_w
                || (duty.outlet_enthalpy_flow_w - target_enthalpy_flow_w).abs() > balance::ENERGY_W
            {
                return Err(TrialError::Evidence {
                    phase: Duty,
                    reason: EvidenceError::Energy {
                        unit: Some(self.product.unit.clone()),
                    },
                });
            }
            Ok((method, temperature, target_enthalpy_flow_w, duty))
        };
        let computed = match compute() {
            Err(
                e @ (TrialError::Cancelled(_)
                | TrialError::Package { .. }
                | TrialError::Ineligible(_)),
            ) => return Err(e),
            other => other,
        };
        checkpoint(&mut progress, Verify)?;
        reload(Verify)?;
        let (method, temperature, target_enthalpy_flow_w, duty) = computed?;
        Ok(HeaterCandidate {
            run,
            checked: self,
            method,
            provenance,
            temperature,
            target_enthalpy_flow_w,
            duty,
        })
    }
}

fn checkpoint(
    progress: &mut impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
    phase: TrialPhase,
) -> Result<(), TrialError> {
    match progress(phase, None) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(TrialError::Cancelled(phase)),
    }
}
