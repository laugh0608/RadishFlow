//! PR76 plan translation and numerical execution shared by the two Studio hosts.
//! File selection, session acceptance and CLI error envelopes stay with their callers.

use rf_model::Flowsheet;
use rf_property_package::{
    LoadedPr76PropertyPackage, PackageLoadError, prepare_local_pr76_context,
};
use rf_solver::{
    SolverControl,
    partitioned::PartitionedSolverControl,
    pr76_execution::{
        Pr76FlowExecutionError, Pr76FlowExecutionOutcome, Pr76FlowPlan,
        execute_pr76_flow_plan_controlled,
    },
    pr76_recycle::{Pr76RecycleAcceleration, Pr76RecycleOptions, Pr76TearBinding, Pr76TearState},
};
use rf_store::project_v4::{
    StoredFlowPlan, StoredPr76Acceleration, StoredPr76RecyclePlan, StoredPr76TearInitialization,
};
use rf_types::{DiagnosticPortTarget, RfError};

/// Failure after selecting a validated package. Keep the original solver failure,
/// including recycle evidence, even when a host only displays the diagnostic.
#[derive(Debug)]
pub enum Pr76RunFailure {
    Package(PackageLoadError),
    MissingEnthalpy(RfError),
    Solve(Pr76FlowExecutionError),
}

pub(crate) fn execute<C: SolverControl + PartitionedSolverControl>(
    flowsheet: &Flowsheet,
    plan: &Pr76FlowPlan,
    package: LoadedPr76PropertyPackage,
    control: &mut C,
) -> Result<Pr76FlowExecutionOutcome, Pr76RunFailure> {
    let context = prepare_local_pr76_context(package).map_err(Pr76RunFailure::Package)?;
    let model = context
        .require_enthalpy_model()
        .map_err(Pr76RunFailure::MissingEnthalpy)?;
    execute_pr76_flow_plan_controlled(model, flowsheet, plan, control)
        .map_err(Pr76RunFailure::Solve)
}

pub(crate) fn plan_from_stored(stored: &StoredFlowPlan) -> Option<Pr76FlowPlan> {
    match stored {
        StoredFlowPlan::Pr76(plan) => Some(Pr76FlowPlan::acyclic(plan.heat_duties_w.clone())),
        StoredFlowPlan::Pr76Recycle(plan) => Some(Pr76FlowPlan::recycle(recycle_options(plan))),
        _ => None,
    }
}

fn recycle_options(stored: &StoredPr76RecyclePlan) -> Pr76RecycleOptions {
    let tear = Pr76TearBinding {
        stream_id: stored.tear.stream_id.clone(),
        source: DiagnosticPortTarget::new(
            stored.tear.source.unit_id.clone(),
            stored.tear.source.port.clone(),
        ),
        sink: DiagnosticPortTarget::new(
            stored.tear.sink.unit_id.clone(),
            stored.tear.sink.port.clone(),
        ),
    };
    let mut options = Pr76RecycleOptions::new(tear);
    options.max_iteration_evaluations = stored.max_iteration_evaluations;
    options.heat_duties_w = stored.pr76.heat_duties_w.clone();
    options.acceleration = match stored.acceleration {
        StoredPr76Acceleration::DirectSubstitution => Pr76RecycleAcceleration::DirectSubstitution,
        StoredPr76Acceleration::BoundedWegstein { q_min, q_max } => {
            Pr76RecycleAcceleration::BoundedWegstein { q_min, q_max }
        }
    };
    options.initial_state = match &stored.tear.initialization {
        StoredPr76TearInitialization::ZeroFlowsAndEnthalpy => None,
        StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
            component_flows_mol_s,
            enthalpy_flow_w,
            pressure_pa,
        } => Some(Pr76TearState {
            component_flows_mol_s: component_flows_mol_s.clone(),
            enthalpy_flow_w: *enthalpy_flow_w,
            pressure_pa: *pressure_pa,
        }),
    };
    options
}

/// Resolve the specified heater outlet using the TP tolerances already used
/// inside a positive-flow PR76 Heater PH calculation (rf-unitops/pr76/units).
/// Applying these to the whole plan would also change the feed enthalpies.
pub(crate) fn target_enthalpy_flow(
    package: &LoadedPr76PropertyPackage,
    outlet: &rf_model::MaterialStreamState,
) -> rf_types::RfResult<f64> {
    use rf_flash::pr76::{Pr76FlashOptions, evaluate_pr76_mixture_enthalpy_at_tp};

    let model = package
        .enthalpy_model()
        .ok_or_else(|| RfError::thermo("missing PR76 enthalpy model"))?;
    let fractions = model
        .eos()
        .parameters()
        .components()
        .iter()
        .map(|c| {
            outlet
                .overall_mole_fractions
                .get(&c.id)
                .copied()
                .ok_or_else(|| RfError::missing_entity("PR76 component", &c.id))
        })
        .collect::<rf_types::RfResult<Vec<_>>>()?;
    let mut options = Pr76FlashOptions::default();
    options.fugacity_tolerance = options.fugacity_tolerance.min(1e-12);
    options.material_balance_tolerance = options.material_balance_tolerance.min(1e-12);
    let result = evaluate_pr76_mixture_enthalpy_at_tp(
        model,
        outlet.temperature_k,
        outlet.pressure_pa,
        &fractions,
        &options,
    )
    .map_err(|e| e.with_related_stream_id(outlet.id.clone()))?;
    Ok(result.computed_molar_enthalpy_j_per_mol * outlet.total_molar_flow_mol_s)
}
