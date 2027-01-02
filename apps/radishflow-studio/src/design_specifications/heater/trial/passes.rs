use super::*;
use crate::pr76_review::execute_snapshot;
use rf_model::Flowsheet;
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome;
use rf_types::UnitId;
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

type Duties = BTreeMap<UnitId, f64>;

fn original(checked: &CheckedHeater) -> Result<Duties, TrialError> {
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = &checked.inputs.original else {
        return Err(TrialError::Ineligible(HeaterIssue::Changed));
    };
    if heat_duties_w.get(&checked.product.unit) != Some(&checked.original_duty_w) {
        return Err(TrialError::Ineligible(HeaterIssue::Changed));
    }
    Ok(heat_duties_w.clone())
}

pub(super) fn temperature(
    checked: &CheckedHeater,
    package: LoadedPr76PropertyPackage,
    progress: &mut impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
) -> Result<(PassEvidence, f64), TrialError> {
    let mut duties = original(checked)?;
    let mut flow = checked.inputs.flow.clone();
    let id = &checked.product.unit;
    let heater = flow
        .units
        .get_mut(id)
        .ok_or(TrialError::Ineligible(HeaterIssue::Changed))?;
    duties.remove(id);
    heater.parameters.outlet_temperature_k = Some(checked.target_k());
    let (_, evidence, snapshot) = solve(
        &checked.product,
        TrialPhase::Temperature,
        &flow,
        duties,
        package.clone(),
        progress,
    )?;
    check_temperature(
        TrialPhase::Temperature,
        checked.target_k(),
        evidence.temperature_k,
    )?;
    let invalid = || TrialError::Evidence {
        phase: TrialPhase::Temperature,
        reason: EvidenceError::Product,
    };
    let step = snapshot
        .steps
        .iter()
        .find(|s| s.unit_id == *id)
        .ok_or_else(invalid)?;
    let ([inlet], [outlet]) = (
        step.consumed_streams.as_slice(),
        step.produced_streams.as_slice(),
    ) else {
        return Err(invalid());
    };
    // Isothermal, isobaric transfer of the same mixture needs no heat.
    // Reuse the actual inlet enthalpy, without introducing numerical noise.
    let target_w =
        if inlet.temperature_k == outlet.temperature_k && inlet.pressure_pa == outlet.pressure_pa {
            evidence.inlet_enthalpy_flow_w
        } else {
            crate::solver_bridge::pr76::target_enthalpy_flow(&package, outlet)
                .map_err(|error| TrialError::TargetEnthalpy(Box::new(error)))?
        };
    if !target_w.is_finite() || !(target_w - evidence.inlet_enthalpy_flow_w).is_finite() {
        return Err(invalid());
    }
    Ok((evidence, target_w))
}

pub(super) fn duty(
    checked: &CheckedHeater,
    duty_w: f64,
    package: LoadedPr76PropertyPackage,
    progress: &mut impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
) -> Result<(&'static str, PassEvidence), TrialError> {
    // Use the unmodified frozen flowsheet. No TP plan, stream or initialization
    // from the first pass is an input to PH.
    let mut duties = original(checked)?;
    duties.insert(checked.product.unit.clone(), duty_w);
    let (method, evidence, _) = solve(
        &checked.product,
        TrialPhase::Duty,
        &checked.inputs.flow,
        duties,
        package,
        progress,
    )?;
    check_temperature(TrialPhase::Duty, checked.target_k(), evidence.temperature_k)?;
    Ok((method, evidence))
}

pub(in crate::design_specifications::heater) fn solve(
    product: &crate::design_specifications::heater::HeaterOutlet,
    phase: TrialPhase,
    flow: &Flowsheet,
    duties: Duties,
    package: LoadedPr76PropertyPackage,
    progress: &mut impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
) -> Result<(&'static str, PassEvidence, rf_solver::SolveSnapshot), TrialError> {
    let cancel = Arc::new(AtomicBool::new(false));
    let plan = Pr76FlowPlan::acyclic(duties);
    let result = execute_snapshot(flow, &plan, package, cancel.clone(), |event| {
        if progress(phase, Some(event)).is_break() {
            cancel.store(true, Ordering::Release);
        }
    });
    if cancel.load(Ordering::Acquire) {
        return Err(TrialError::Cancelled(phase));
    }
    let snapshot = match result {
        Ok(Pr76FlowExecutionOutcome::Acyclic(snapshot)) => snapshot,
        Ok(Pr76FlowExecutionOutcome::Cancelled) => return Err(TrialError::Cancelled(phase)),
        Ok(Pr76FlowExecutionOutcome::Recycle(_)) => {
            return Err(TrialError::Evidence {
                phase,
                reason: EvidenceError::Snapshot,
            });
        }
        Err(error) => {
            return Err(TrialError::Solve {
                phase,
                failure: Box::new(error),
            });
        }
    };
    let Pr76FlowPlan::Acyclic { heat_duties_w, .. } = &plan else {
        return Err(TrialError::Evidence {
            phase,
            reason: EvidenceError::Snapshot,
        });
    };
    let evidence = balance::verify(flow, heat_duties_w, product, &snapshot)
        .map_err(|reason| TrialError::Evidence { phase, reason })?;
    Ok((plan.method_version_label(), evidence, snapshot))
}

fn check_temperature(phase: TrialPhase, target_k: f64, actual_k: f64) -> Result<(), TrialError> {
    if (actual_k - target_k).abs() <= TEMPERATURE_TOLERANCE_K {
        Ok(())
    } else {
        Err(TrialError::TemperatureMismatch {
            phase,
            target_k,
            actual_k,
        })
    }
}

#[test]
fn temperature_acceptance_uses_raw_kelvin_and_rejects_non_finite_evidence() {
    use TrialPhase::Duty;
    assert!(check_temperature(Duty, 350., 350.00009).is_ok());
    for actual in [350.00011, 349.99989, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            check_temperature(Duty, 350., actual),
            Err(TrialError::TemperatureMismatch { phase: Duty, .. })
        ));
    }
}
