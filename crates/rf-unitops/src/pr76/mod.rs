//! Steady-state unit operations backed by `rf_thermo::pr76::Pr76EnthalpyModel`
//! and composition-dependent PR76 TP/PH flash solvers.
//!
//! Each unit enforces component material conservation and energy balance closure
//! without mutating legacy placeholder or single-phase sensible enthalpy paths.

mod units;

use std::collections::{BTreeMap, BTreeSet};

use rf_flash::pr76::{
    Pr76FlashOptions, Pr76FlashPhaseState, Pr76PhFlashOptions, Pr76PhFlashResult,
    Pr76SinglePhaseKind, evaluate_pr76_mixture_enthalpy_at_tp, solve_pr76_ph_flash,
};
use rf_model::{Composition, MaterialStreamState, PhaseState};
use rf_thermo::pr76::Pr76EnthalpyModel;
use rf_types::{ComponentId, PhaseLabel, RfError, RfResult};

use crate::component_balance::{
    normalized_composition, stream_component_molar_flows, validated_total_flow,
};
use crate::single_phase::{
    COMPONENT_FLOW_TOLERANCE_MOL_S, ENERGY_ABSOLUTE_TOLERANCE_W, ENERGY_SCALED_TOLERANCE,
};
use crate::{StreamTarget, UnitEnergyBalance};

pub(crate) use units::{
    Pr76AdiabaticMixer, Pr76Feed, Pr76FlashDrum, Pr76FlashSpecification, Pr76HeatSpecification,
    Pr76HeaterCooler, Pr76Splitter, Pr76Valve,
};

/// A materialized stream can be supplied independently of the unit that
/// produced it. Do not trust a previous run's ranges when consuming it.
/// Zero-flow PH placeholders carry an actual pressure, but no solved T.
fn check_stream_domain(model: &Pr76EnthalpyModel, stream: &MaterialStreamState) -> RfResult<()> {
    if stream.total_molar_flow_mol_s > 0.0 {
        model
            .eos()
            .validate_temperature_k(stream.temperature_k)
            .map_err(|error| error.with_related_stream_id(stream.id.clone()))?;
    }
    model
        .eos()
        .validate_pressure_pa(stream.pressure_pa)
        .map_err(|error| error.with_related_stream_id(stream.id.clone()))
}

/// Map a normalized `Composition` map onto the ordered component vector of `model`.
/// Rejects unknown components; declared model components absent from the stream map
/// are treated as zero mole fraction.
pub fn composition_vector_for_pr76(
    model: &Pr76EnthalpyModel,
    composition: &Composition,
) -> RfResult<Vec<f64>> {
    let model_components = model.eos().parameters().components();
    for id in composition.keys() {
        if model.eos().parameters().component(id).is_none() {
            return Err(RfError::missing_entity("PR76 component", id)
                .with_diagnostic_code("solver.pr76.unknown_stream_component")
                .with_related_component_id(id.clone()));
        }
    }
    let mut vec = Vec::with_capacity(model_components.len());
    for component in model_components {
        let fraction = composition.get(&component.id).copied().unwrap_or(0.0);
        vec.push(fraction);
    }
    Ok(vec)
}

/// Convert an ordered mole-fraction slice back into a `Composition` map keyed by model component IDs.
pub(crate) fn composition_map_from_pr76(
    model: &Pr76EnthalpyModel,
    fractions: &[f64],
) -> Composition {
    model
        .eos()
        .parameters()
        .components()
        .iter()
        .zip(fractions.iter().copied())
        .map(|(component, value)| (component.id.clone(), value))
        .collect()
}

/// Materialize overall and equilibrium phase states for a stream at its declared `(T, P, z)`.
/// Zero-flow streams retain `(T, P, z)` with empty phase states and zero enthalpy flow.
/// Leaves `bubble_dew_window` unset rather than borrowing placeholder Antoine estimates.
pub fn materialize_pr76_stream(
    model: &Pr76EnthalpyModel,
    mut stream: MaterialStreamState,
    tp_options: &Pr76FlashOptions,
) -> RfResult<MaterialStreamState> {
    let flow = validated_total_flow(&stream)?;
    let normalized = normalized_composition(&stream)?;
    let z_vec = composition_vector_for_pr76(model, &normalized)?;
    let eval = evaluate_pr76_mixture_enthalpy_at_tp(
        model,
        stream.temperature_k,
        stream.pressure_pa,
        &z_vec,
        tp_options,
    )
    .map_err(|error| error.with_related_stream_id(stream.id.clone()))?;
    check_stream_domain(model, &stream)?;
    if !(flow * eval.computed_molar_enthalpy_j_per_mol).is_finite() {
        return Err(RfError::thermo("PR76 stream enthalpy flow is not finite")
            .with_diagnostic_code("thermo.pr76.non_finite_evaluation")
            .with_related_stream_id(stream.id.clone()));
    }
    stream.overall_mole_fractions = normalized;
    populate_stream_phases_from_ph_result(model, &mut stream, flow, &eval);
    Ok(stream)
}

/// Materialize a PR76 stream from `(P, h_molar, F_total, z)` via PH flash.
/// When `total_flow_mol_s == 0.0`, constructs a zero-flow stream at `fallback_temperature_k`
/// with empty phase states and zero enthalpy flow.
#[allow(clippy::too_many_arguments)]
pub fn materialize_pr76_stream_at_ph(
    model: &Pr76EnthalpyModel,
    stream_id: rf_types::StreamId,
    stream_name: String,
    pressure_pa: f64,
    molar_enthalpy_j_per_mol: f64,
    total_flow_mol_s: f64,
    overall_mole_fractions: Composition,
    fallback_temperature_k: f64,
    ph_options: &Pr76PhFlashOptions,
) -> RfResult<MaterialStreamState> {
    if !total_flow_mol_s.is_finite() || total_flow_mol_s < 0.0 {
        return Err(RfError::invalid_input(
            "PR76 stream total molar flow must be finite and nonnegative",
        )
        .with_diagnostic_code("solver.pr76.invalid_flow")
        .with_related_stream_id(stream_id));
    }
    if total_flow_mol_s == 0.0 {
        model
            .eos()
            .validate_pressure_pa(pressure_pa)
            .map_err(|error| error.with_related_stream_id(stream_id.clone()))?;
        let mut stream = MaterialStreamState::from_tpzf(
            stream_id.clone(),
            stream_name,
            fallback_temperature_k,
            pressure_pa,
            0.0,
            overall_mole_fractions,
        );
        stream.overall_mole_fractions = normalized_composition(&stream)?;
        stream.phases.clear();
        stream.bubble_dew_window = None;
        return Ok(stream);
    }

    let draft = MaterialStreamState::from_tpzf(
        stream_id.clone(),
        stream_name.clone(),
        fallback_temperature_k,
        pressure_pa,
        total_flow_mol_s,
        overall_mole_fractions,
    );
    let normalized = normalized_composition(&draft)?;
    let z_vec = composition_vector_for_pr76(model, &normalized)?;
    let mut tightened = ph_options.clone();
    let abs_budget = (ENERGY_ABSOLUTE_TOLERANCE_W * 0.05) / total_flow_mol_s;
    let energy_scale_w = (2.0 * (total_flow_mol_s * molar_enthalpy_j_per_mol).abs()).max(1.0);
    let scaled_budget = (ENERGY_SCALED_TOLERANCE * 0.05 * energy_scale_w) / total_flow_mol_s;
    tightened.enthalpy_tolerance_j_per_mol = tightened
        .enthalpy_tolerance_j_per_mol
        .min(abs_budget.min(scaled_budget).max(1e-9));
    tightened.temperature_tolerance_k = tightened.temperature_tolerance_k.min(1e-11);
    tightened.tp_flash.fugacity_tolerance = tightened.tp_flash.fugacity_tolerance.min(1e-12);
    tightened.tp_flash.material_balance_tolerance =
        tightened.tp_flash.material_balance_tolerance.min(1e-12);

    let ph_result = solve_pr76_ph_flash(
        model,
        pressure_pa,
        molar_enthalpy_j_per_mol,
        &z_vec,
        &tightened,
    )
    .map_err(|error| error.with_related_stream_id(stream_id.clone()))?;

    let target = StreamTarget {
        id: stream_id,
        name: stream_name,
    };
    materialize_pr76_from_result(model, &target, total_flow_mol_s, normalized, &ph_result)
}

/// Build an outlet `MaterialStreamState` directly from a converged PR76 PH/TP result.
pub(crate) fn materialize_pr76_from_result(
    model: &Pr76EnthalpyModel,
    target: &StreamTarget,
    total_flow_mol_s: f64,
    normalized_overall: Composition,
    result: &Pr76PhFlashResult,
) -> RfResult<MaterialStreamState> {
    if !(total_flow_mol_s * result.computed_molar_enthalpy_j_per_mol).is_finite() {
        return Err(RfError::thermo("PR76 stream enthalpy flow is not finite")
            .with_diagnostic_code("thermo.pr76.non_finite_evaluation")
            .with_related_stream_id(target.id.clone()));
    }
    let mut stream = MaterialStreamState::from_tpzf(
        target.id.clone(),
        target.name.clone(),
        result.temperature_k,
        result.pressure_pa,
        total_flow_mol_s,
        normalized_overall,
    );
    check_stream_domain(model, &stream)?;
    populate_stream_phases_from_ph_result(model, &mut stream, total_flow_mol_s, result);
    Ok(stream)
}

fn populate_stream_phases_from_ph_result(
    model: &Pr76EnthalpyModel,
    stream: &mut MaterialStreamState,
    total_flow_mol_s: f64,
    result: &Pr76PhFlashResult,
) {
    stream.phases.clear();
    stream.bubble_dew_window = None;
    if total_flow_mol_s == 0.0 {
        return;
    }

    let mut overall = PhaseState::new(
        PhaseLabel::Overall,
        1.0,
        stream.overall_mole_fractions.clone(),
    );
    overall.molar_enthalpy_j_per_mol = Some(result.computed_molar_enthalpy_j_per_mol);
    stream.phases.push(overall);

    match &result.phase_state {
        Pr76FlashPhaseState::SinglePhase(single) => {
            let label = match single.kind {
                Pr76SinglePhaseKind::LiquidLike => PhaseLabel::Liquid,
                Pr76SinglePhaseKind::VaporLike | Pr76SinglePhaseKind::SupercriticalFluid => {
                    PhaseLabel::Vapor
                }
            };
            let mut phase = PhaseState::new(label, 1.0, stream.overall_mole_fractions.clone());
            phase.molar_enthalpy_j_per_mol = Some(result.computed_molar_enthalpy_j_per_mol);
            stream.phases.push(phase);
        }
        Pr76FlashPhaseState::TwoPhase(two) => {
            let mut liquid = PhaseState::new(
                PhaseLabel::Liquid,
                two.liquid_fraction,
                composition_map_from_pr76(model, &two.liquid.mole_fractions),
            );
            liquid.molar_enthalpy_j_per_mol = result.liquid_molar_enthalpy_j_per_mol;
            stream.phases.push(liquid);

            let mut vapor = PhaseState::new(
                PhaseLabel::Vapor,
                two.vapor_fraction,
                composition_map_from_pr76(model, &two.vapor.mole_fractions),
            );
            vapor.molar_enthalpy_j_per_mol = result.vapor_molar_enthalpy_j_per_mol;
            stream.phases.push(vapor);
        }
    }
}

/// Read the total enthalpy flow rate (`W`) of a materialized PR76 stream.
pub fn pr76_enthalpy_flow_w(stream: &MaterialStreamState) -> RfResult<f64> {
    if stream.total_molar_flow_mol_s == 0.0 {
        return Ok(0.0);
    }
    let enthalpy = stream
        .phases
        .iter()
        .find(|phase| phase.label == PhaseLabel::Overall)
        .and_then(|phase| phase.molar_enthalpy_j_per_mol)
        .ok_or_else(|| {
            RfError::thermo(format!(
                "stream `{}` has no overall molar enthalpy",
                stream.id
            ))
            .with_diagnostic_code("solver.pr76.missing_enthalpy")
            .with_related_stream_id(stream.id.clone())
        })?;
    let rate = stream.total_molar_flow_mol_s * enthalpy;
    if !rate.is_finite() {
        return Err(RfError::thermo(format!(
            "stream `{}` enthalpy flow is not finite",
            stream.id
        ))
        .with_diagnostic_code("thermo.pr76.non_finite_evaluation")
        .with_related_stream_id(stream.id.clone()));
    }
    Ok(rate)
}

/// Verify per-component molar conservation across arbitrary inlet and outlet streams.
pub(crate) fn verify_pr76_component_balance(
    inlets: &[&MaterialStreamState],
    outlets: &[&MaterialStreamState],
    unit_label: &str,
) -> RfResult<()> {
    let mut in_totals: BTreeMap<ComponentId, f64> = BTreeMap::new();
    let mut out_totals: BTreeMap<ComponentId, f64> = BTreeMap::new();
    let mut all_components: BTreeSet<ComponentId> = BTreeSet::new();

    for stream in inlets {
        for (component, flow) in stream_component_molar_flows(stream)? {
            *in_totals.entry(component.clone()).or_insert(0.0) += flow;
            all_components.insert(component);
        }
    }
    for stream in outlets {
        for (component, flow) in stream_component_molar_flows(stream)? {
            *out_totals.entry(component.clone()).or_insert(0.0) += flow;
            all_components.insert(component);
        }
    }

    for component in all_components {
        let incoming = in_totals.get(&component).copied().unwrap_or(0.0);
        let outgoing = out_totals.get(&component).copied().unwrap_or(0.0);
        let residual = outgoing - incoming;
        if !residual.is_finite() || residual.abs() > COMPONENT_FLOW_TOLERANCE_MOL_S {
            return Err(RfError::thermo(format!(
                "PR76 {unit_label} component `{component}` residual is {residual} mol/s"
            ))
            .with_diagnostic_code("solver.pr76.component_balance")
            .with_related_component_id(component)
            .with_related_stream_ids(outlets.iter().map(|s| s.id.clone()).collect()));
        }
    }
    Ok(())
}

/// Verify PR76 unit energy balance `sum(H_out) - sum(H_in) - Q == 0`.
pub fn verify_pr76_energy_balance(
    inlet_enthalpy_flows_w: &[f64],
    heat_duty_w: f64,
    outlets: &[&MaterialStreamState],
) -> RfResult<UnitEnergyBalance> {
    let inlet_enthalpy_flow_w = inlet_enthalpy_flows_w.iter().sum::<f64>();
    let mut outlet_enthalpy_flow_w = 0.0;
    let mut absolute_outlet_flows_w = 0.0;
    for outlet in outlets {
        let value = pr76_enthalpy_flow_w(outlet)?;
        outlet_enthalpy_flow_w += value;
        absolute_outlet_flows_w += value.abs();
    }
    let residual_w = (outlet_enthalpy_flow_w - inlet_enthalpy_flow_w) - heat_duty_w;
    let residual_scale_w = (inlet_enthalpy_flows_w
        .iter()
        .map(|value| value.abs())
        .sum::<f64>()
        + absolute_outlet_flows_w
        + heat_duty_w.abs())
    .max(1.0);
    let scaled_residual = residual_w / residual_scale_w;
    if !residual_w.is_finite()
        || !residual_scale_w.is_finite()
        || residual_w.abs() > ENERGY_ABSOLUTE_TOLERANCE_W
        || scaled_residual.abs() > ENERGY_SCALED_TOLERANCE
    {
        return Err(RfError::thermo(format!(
            "PR76 unit energy residual is {residual_w} W (scale {residual_scale_w} W)"
        ))
        .with_diagnostic_code("solver.pr76.energy_balance")
        .with_related_stream_ids(outlets.iter().map(|stream| stream.id.clone()).collect()));
    }
    Ok(UnitEnergyBalance {
        inlet_enthalpy_flow_w,
        outlet_enthalpy_flow_w,
        heat_duty_w,
        residual_w,
        residual_scale_w,
        scaled_residual,
    })
}
