use rf_flash::pr76::{
    Pr76FlashPhaseState, Pr76PhFlashOptions, Pr76SinglePhaseKind,
    evaluate_pr76_mixture_enthalpy_at_tp, solve_pr76_ph_flash,
};
use rf_model::{MaterialStreamState, PhaseState};
use rf_thermo::pr76::Pr76EnthalpyModel;
use rf_types::{PhaseLabel, RfError, RfResult};

use super::{
    check_stream_domain, composition_map_from_pr76, composition_vector_for_pr76,
    materialize_pr76_from_result, materialize_pr76_stream, pr76_enthalpy_flow_w,
    verify_pr76_component_balance, verify_pr76_energy_balance,
};
use crate::component_balance::{mixed_composition, normalized_composition, validated_total_flow};
use crate::single_phase::{ENERGY_ABSOLUTE_TOLERANCE_W, ENERGY_SCALED_TOLERANCE};
use crate::{
    BuiltinUnitKind, FEED_OUTLET_PORT, FLASH_DRUM_INLET_PORT, FLASH_DRUM_LIQUID_PORT,
    FLASH_DRUM_VAPOR_PORT, HEATER_COOLER_INLET_PORT, HEATER_COOLER_OUTLET_PORT, MIXER_INLET_A_PORT,
    MIXER_INLET_B_PORT, MIXER_OUTLET_PORT, SPLITTER_INLET_PORT, SPLITTER_OUTLET_A_PORT,
    SPLITTER_OUTLET_B_PORT, Splitter, StreamTarget, UnitOperation, UnitOperationInputs,
    UnitOperationOutputs, UnitOperationServices, validate_mixer_outlet_pressure,
    validated_pressure,
};

const VALVE_INLET_PORT: &str = "inlet";
const VALVE_OUTLET_PORT: &str = "outlet";

fn checked_inlet<'a>(
    model: &Pr76EnthalpyModel,
    inputs: &'a UnitOperationInputs,
    port: &str,
) -> RfResult<&'a MaterialStreamState> {
    let stream = inputs.require_stream(port)?;
    check_stream_domain(model, stream)?;
    Ok(stream)
}

/// Tighten PH flash enthalpy tolerance so `flow * delta_h` stays well inside the
/// unit energy balance thresholds (`ENERGY_ABSOLUTE_TOLERANCE_W` and `ENERGY_SCALED_TOLERANCE`).
fn effective_ph_options(
    base: &Pr76PhFlashOptions,
    flow_mol_s: f64,
    energy_scale_w: f64,
) -> Pr76PhFlashOptions {
    let mut tightened = base.clone();
    if flow_mol_s > 0.0 {
        let abs_budget = (ENERGY_ABSOLUTE_TOLERANCE_W * 0.05) / flow_mol_s;
        let scaled_budget = (ENERGY_SCALED_TOLERANCE * 0.05 * energy_scale_w.max(1.0)) / flow_mol_s;
        let target = abs_budget.min(scaled_budget).max(1e-9);
        tightened.enthalpy_tolerance_j_per_mol = tightened.enthalpy_tolerance_j_per_mol.min(target);
        tightened.temperature_tolerance_k = tightened.temperature_tolerance_k.min(1e-11);
        tightened.tp_flash.fugacity_tolerance = tightened.tp_flash.fugacity_tolerance.min(1e-12);
        tightened.tp_flash.material_balance_tolerance =
            tightened.tp_flash.material_balance_tolerance.min(1e-12);
    }
    tightened
}

pub(crate) struct Pr76Feed<'a> {
    pub(crate) outlet: MaterialStreamState,
    pub(crate) model: &'a Pr76EnthalpyModel,
    pub(crate) ph_options: &'a Pr76PhFlashOptions,
}

impl UnitOperation for Pr76Feed<'_> {
    fn kind(&self) -> BuiltinUnitKind {
        BuiltinUnitKind::Feed
    }

    fn run(
        &self,
        _: &UnitOperationServices<'_>,
        inputs: &UnitOperationInputs,
    ) -> RfResult<UnitOperationOutputs> {
        inputs.validate_against_spec(self.spec())?;
        let stream =
            materialize_pr76_stream(self.model, self.outlet.clone(), &self.ph_options.tp_flash)
                .map_err(|error| error.with_related_stream_id(self.outlet.id.clone()))?;
        let mut outputs = UnitOperationOutputs::new();
        outputs.insert_material_stream(FEED_OUTLET_PORT, stream);
        Ok(outputs)
    }
}

pub(crate) struct Pr76AdiabaticMixer<'a> {
    pub(crate) outlet: StreamTarget,
    pub(crate) outlet_pressure_pa: Option<f64>,
    pub(crate) model: &'a Pr76EnthalpyModel,
    pub(crate) ph_options: &'a Pr76PhFlashOptions,
}

impl UnitOperation for Pr76AdiabaticMixer<'_> {
    fn kind(&self) -> BuiltinUnitKind {
        BuiltinUnitKind::Mixer
    }

    fn run(
        &self,
        _: &UnitOperationServices<'_>,
        inputs: &UnitOperationInputs,
    ) -> RfResult<UnitOperationOutputs> {
        inputs.validate_against_spec(self.spec())?;
        let inlet_a = checked_inlet(self.model, inputs, MIXER_INLET_A_PORT)?;
        let inlet_b = checked_inlet(self.model, inputs, MIXER_INLET_B_PORT)?;
        let composition = mixed_composition([inlet_a, inlet_b]).map_err(|error| {
            error
                .with_related_stream_id(inlet_a.id.clone())
                .with_related_stream_id(inlet_b.id.clone())
        })?;
        let total_flow_mol_s = inlet_a.total_molar_flow_mol_s + inlet_b.total_molar_flow_mol_s;
        let inlet_pressure_limit = validated_pressure(inlet_a)?.min(validated_pressure(inlet_b)?);
        let pressure_pa = self.outlet_pressure_pa.unwrap_or(inlet_pressure_limit);
        validate_mixer_outlet_pressure(pressure_pa, inlet_pressure_limit)?;

        let enthalpy_a_w = pr76_enthalpy_flow_w(inlet_a)?;
        let enthalpy_b_w = pr76_enthalpy_flow_w(inlet_b)?;
        let target_h = (enthalpy_a_w + enthalpy_b_w) / total_flow_mol_s;
        let z_vec = composition_vector_for_pr76(self.model, &composition)?;

        let energy_scale_w =
            enthalpy_a_w.abs() + enthalpy_b_w.abs() + (enthalpy_a_w + enthalpy_b_w).abs();
        let ph_opts = effective_ph_options(self.ph_options, total_flow_mol_s, energy_scale_w);
        let ph_result = solve_pr76_ph_flash(self.model, pressure_pa, target_h, &z_vec, &ph_opts)
            .map_err(|error| error.with_related_stream_id(self.outlet.id.clone()))?;

        let outlet = materialize_pr76_from_result(
            self.model,
            &self.outlet,
            total_flow_mol_s,
            composition,
            &ph_result,
        )?;
        verify_pr76_component_balance(&[inlet_a, inlet_b], &[&outlet], "adiabatic mixer")?;
        let balance = verify_pr76_energy_balance(&[enthalpy_a_w, enthalpy_b_w], 0.0, &[&outlet])?;

        let mut outputs = UnitOperationOutputs::new();
        outputs.insert_material_stream(MIXER_OUTLET_PORT, outlet);
        outputs.energy_balance = Some(balance);
        Ok(outputs)
    }
}

pub(crate) enum Pr76HeatSpecification {
    OutletTemperatureK(f64),
    HeatDutyW(f64),
}

impl Pr76HeatSpecification {
    pub(crate) fn from_inputs(
        outlet_temperature_k: Option<f64>,
        heat_duty_w: Option<f64>,
    ) -> RfResult<Self> {
        match (outlet_temperature_k, heat_duty_w) {
            (Some(temperature_k), None) => Ok(Self::OutletTemperatureK(temperature_k)),
            (None, Some(duty_w)) if duty_w.is_finite() => Ok(Self::HeatDutyW(duty_w)),
            (None, Some(_)) => Err(RfError::invalid_input("PR76 heat duty must be finite")
                .with_diagnostic_code("solver.pr76.non_finite_heat_duty")),
            (Some(_), Some(_)) => Err(RfError::invalid_input(
                "PR76 Heater/Cooler received both outlet temperature and heat duty",
            )
            .with_diagnostic_code("solver.pr76.conflicting_heat_specifications")),
            (None, None) => Err(RfError::invalid_input(
                "PR76 Heater/Cooler requires either outlet temperature or heat duty",
            )
            .with_diagnostic_code("solver.pr76.missing_heat_specification")),
        }
    }
}

pub(crate) struct Pr76HeaterCooler<'a> {
    pub(crate) kind: BuiltinUnitKind,
    pub(crate) outlet: StreamTarget,
    pub(crate) outlet_pressure_pa: Option<f64>,
    pub(crate) specification: Pr76HeatSpecification,
    pub(crate) model: &'a Pr76EnthalpyModel,
    pub(crate) ph_options: &'a Pr76PhFlashOptions,
}

impl UnitOperation for Pr76HeaterCooler<'_> {
    fn kind(&self) -> BuiltinUnitKind {
        self.kind
    }

    fn run(
        &self,
        _: &UnitOperationServices<'_>,
        inputs: &UnitOperationInputs,
    ) -> RfResult<UnitOperationOutputs> {
        inputs.validate_against_spec(self.spec())?;
        let inlet = checked_inlet(self.model, inputs, HEATER_COOLER_INLET_PORT)?;
        let flow = validated_total_flow(inlet)?;
        let inlet_pressure = validated_pressure(inlet)?;
        let pressure_pa = self.outlet_pressure_pa.unwrap_or(inlet_pressure);
        if !pressure_pa.is_finite() || pressure_pa <= 0.0 || pressure_pa > inlet_pressure {
            return Err(RfError::invalid_input(format!(
                "PR76 Heater/Cooler outlet pressure {pressure_pa} Pa must be positive and not exceed inlet pressure {inlet_pressure} Pa"
            ))
            .with_diagnostic_code("solver.pr76.invalid_outlet_pressure")
            .with_related_stream_id(self.outlet.id.clone()));
        }

        let normalized = normalized_composition(inlet)?;
        let z_vec = composition_vector_for_pr76(self.model, &normalized)?;
        let inlet_h_w = pr76_enthalpy_flow_w(inlet)?;

        let (outlet, heat_duty_w) = match self.specification {
            Pr76HeatSpecification::OutletTemperatureK(outlet_temperature_k) => {
                let eval = evaluate_pr76_mixture_enthalpy_at_tp(
                    self.model,
                    outlet_temperature_k,
                    pressure_pa,
                    &z_vec,
                    &self.ph_options.tp_flash,
                )
                .map_err(|error| error.with_related_stream_id(self.outlet.id.clone()))?;
                let outlet = materialize_pr76_from_result(
                    self.model,
                    &self.outlet,
                    flow,
                    normalized,
                    &eval,
                )?;
                let outlet_h_w = pr76_enthalpy_flow_w(&outlet)?;
                (outlet, outlet_h_w - inlet_h_w)
            }
            Pr76HeatSpecification::HeatDutyW(duty_w) => {
                if flow <= 0.0 {
                    return Err(RfError::invalid_input(
                        "PR76 Heater/Cooler with specified heat duty requires positive inlet molar flow",
                    )
                    .with_diagnostic_code("solver.pr76.heat_duty_requires_flow")
                    .with_related_stream_id(inlet.id.clone()));
                }
                let target_h = (inlet_h_w + duty_w) / flow;
                let energy_scale_w = inlet_h_w.abs() + (inlet_h_w + duty_w).abs() + duty_w.abs();
                let ph_opts = effective_ph_options(self.ph_options, flow, energy_scale_w);
                let ph_result =
                    solve_pr76_ph_flash(self.model, pressure_pa, target_h, &z_vec, &ph_opts)
                        .map_err(|error| error.with_related_stream_id(self.outlet.id.clone()))?;
                let outlet = materialize_pr76_from_result(
                    self.model,
                    &self.outlet,
                    flow,
                    normalized,
                    &ph_result,
                )?;
                (outlet, duty_w)
            }
        };

        verify_pr76_component_balance(&[inlet], &[&outlet], "heater/cooler")?;
        let balance = verify_pr76_energy_balance(&[inlet_h_w], heat_duty_w, &[&outlet])?;
        let mut outputs = UnitOperationOutputs::new();
        outputs.insert_material_stream(HEATER_COOLER_OUTLET_PORT, outlet);
        outputs.energy_balance = Some(balance);
        Ok(outputs)
    }
}

pub(crate) struct Pr76Valve<'a> {
    pub(crate) outlet: StreamTarget,
    pub(crate) outlet_pressure_pa: Option<f64>,
    pub(crate) model: &'a Pr76EnthalpyModel,
    pub(crate) ph_options: &'a Pr76PhFlashOptions,
}

impl UnitOperation for Pr76Valve<'_> {
    fn kind(&self) -> BuiltinUnitKind {
        BuiltinUnitKind::Valve
    }

    fn run(
        &self,
        _: &UnitOperationServices<'_>,
        inputs: &UnitOperationInputs,
    ) -> RfResult<UnitOperationOutputs> {
        inputs.validate_against_spec(self.spec())?;
        let inlet = checked_inlet(self.model, inputs, VALVE_INLET_PORT)?;
        let flow = validated_total_flow(inlet)?;
        let inlet_pressure = validated_pressure(inlet)?;
        let pressure_pa = self.outlet_pressure_pa.unwrap_or(inlet_pressure);
        if !pressure_pa.is_finite() || pressure_pa <= 0.0 || pressure_pa > inlet_pressure {
            return Err(RfError::invalid_input(format!(
                "PR76 Valve outlet pressure {pressure_pa} Pa must be positive and not exceed inlet pressure {inlet_pressure} Pa"
            ))
            .with_diagnostic_code("solver.pr76.invalid_outlet_pressure")
            .with_related_stream_id(self.outlet.id.clone()));
        }

        let normalized = normalized_composition(inlet)?;
        let z_vec = composition_vector_for_pr76(self.model, &normalized)?;
        let inlet_h_w = pr76_enthalpy_flow_w(inlet)?;

        let outlet = if flow == 0.0 {
            self.model
                .eos()
                .validate_pressure_pa(pressure_pa)
                .map_err(|error| error.with_related_stream_id(self.outlet.id.clone()))?;
            let mut stream = MaterialStreamState::from_tpzf(
                self.outlet.id.clone(),
                self.outlet.name.clone(),
                inlet.temperature_k,
                pressure_pa,
                0.0,
                normalized,
            );
            stream.phases.clear();
            stream.bubble_dew_window = None;
            stream
        } else {
            let target_h = inlet_h_w / flow;
            let ph_opts = effective_ph_options(self.ph_options, flow, 2.0 * inlet_h_w.abs());
            let ph_result =
                solve_pr76_ph_flash(self.model, pressure_pa, target_h, &z_vec, &ph_opts)
                    .map_err(|error| error.with_related_stream_id(self.outlet.id.clone()))?;
            materialize_pr76_from_result(self.model, &self.outlet, flow, normalized, &ph_result)?
        };

        verify_pr76_component_balance(&[inlet], &[&outlet], "valve")?;
        let balance = verify_pr76_energy_balance(&[inlet_h_w], 0.0, &[&outlet])?;
        let mut outputs = UnitOperationOutputs::new();
        outputs.insert_material_stream(VALVE_OUTLET_PORT, outlet);
        outputs.energy_balance = Some(balance);
        Ok(outputs)
    }
}

pub(crate) enum Pr76FlashSpecification {
    FixedTemperaturePressure {
        temperature_k: f64,
        pressure_pa: f64,
    },
    AdiabaticPressure {
        pressure_pa: f64,
    },
}

pub(crate) struct Pr76FlashDrum<'a> {
    pub(crate) liquid_outlet: StreamTarget,
    pub(crate) vapor_outlet: StreamTarget,
    pub(crate) specification: Pr76FlashSpecification,
    pub(crate) model: &'a Pr76EnthalpyModel,
    pub(crate) ph_options: &'a Pr76PhFlashOptions,
}

impl UnitOperation for Pr76FlashDrum<'_> {
    fn kind(&self) -> BuiltinUnitKind {
        BuiltinUnitKind::FlashDrum
    }

    fn run(
        &self,
        _: &UnitOperationServices<'_>,
        inputs: &UnitOperationInputs,
    ) -> RfResult<UnitOperationOutputs> {
        inputs.validate_against_spec(self.spec())?;
        let inlet = checked_inlet(self.model, inputs, FLASH_DRUM_INLET_PORT)?;
        let flow = validated_total_flow(inlet)?;
        let normalized = normalized_composition(inlet)?;
        let z_vec = composition_vector_for_pr76(self.model, &normalized)?;
        let inlet_h_w = pr76_enthalpy_flow_w(inlet)?;

        let at_outlets = |error: RfError| {
            error
                .with_related_stream_id(self.liquid_outlet.id.clone())
                .with_related_stream_id(self.vapor_outlet.id.clone())
                .with_related_stream_id(inlet.id.clone())
        };
        let (eval, is_adiabatic) = match self.specification {
            Pr76FlashSpecification::FixedTemperaturePressure {
                temperature_k,
                pressure_pa,
            } => (
                evaluate_pr76_mixture_enthalpy_at_tp(
                    self.model,
                    temperature_k,
                    pressure_pa,
                    &z_vec,
                    &self.ph_options.tp_flash,
                )
                .map_err(at_outlets)?,
                false,
            ),
            Pr76FlashSpecification::AdiabaticPressure { pressure_pa } => {
                if flow == 0.0 {
                    (
                        evaluate_pr76_mixture_enthalpy_at_tp(
                            self.model,
                            inlet.temperature_k,
                            pressure_pa,
                            &z_vec,
                            &self.ph_options.tp_flash,
                        )
                        .map_err(at_outlets)?,
                        true,
                    )
                } else {
                    let target_h = inlet_h_w / flow;
                    let ph_opts =
                        effective_ph_options(self.ph_options, flow, 2.0 * inlet_h_w.abs());
                    (
                        solve_pr76_ph_flash(self.model, pressure_pa, target_h, &z_vec, &ph_opts)
                            .map_err(at_outlets)?,
                        true,
                    )
                }
            }
        };

        let (liquid_stream, vapor_stream) = build_flash_drum_outlets(
            self.model,
            &self.liquid_outlet,
            &self.vapor_outlet,
            flow,
            &normalized,
            &eval,
        );

        check_stream_domain(self.model, &liquid_stream)?;
        check_stream_domain(self.model, &vapor_stream)?;
        verify_pr76_component_balance(&[inlet], &[&liquid_stream, &vapor_stream], "flash drum")?;
        let heat_duty_w = if is_adiabatic {
            0.0
        } else {
            let out_h_w =
                pr76_enthalpy_flow_w(&liquid_stream)? + pr76_enthalpy_flow_w(&vapor_stream)?;
            out_h_w - inlet_h_w
        };
        let balance = verify_pr76_energy_balance(
            &[inlet_h_w],
            heat_duty_w,
            &[&liquid_stream, &vapor_stream],
        )?;

        let mut outputs = UnitOperationOutputs::new();
        outputs.insert_material_stream(FLASH_DRUM_LIQUID_PORT, liquid_stream);
        outputs.insert_material_stream(FLASH_DRUM_VAPOR_PORT, vapor_stream);
        outputs.energy_balance = Some(balance);
        Ok(outputs)
    }
}

fn build_flash_drum_outlets(
    model: &Pr76EnthalpyModel,
    liquid_target: &StreamTarget,
    vapor_target: &StreamTarget,
    total_flow: f64,
    fallback_composition: &rf_model::Composition,
    eval: &rf_flash::pr76::Pr76PhFlashResult,
) -> (MaterialStreamState, MaterialStreamState) {
    let t = eval.temperature_k;
    let p = eval.pressure_pa;
    match &eval.phase_state {
        Pr76FlashPhaseState::SinglePhase(single) => match single.kind {
            Pr76SinglePhaseKind::LiquidLike => {
                let liquid = build_single_phase_outlet(
                    liquid_target,
                    t,
                    p,
                    total_flow,
                    fallback_composition.clone(),
                    PhaseLabel::Liquid,
                    eval.computed_molar_enthalpy_j_per_mol,
                );
                let vapor =
                    build_zero_flow_outlet(vapor_target, t, p, fallback_composition.clone());
                (liquid, vapor)
            }
            Pr76SinglePhaseKind::VaporLike | Pr76SinglePhaseKind::SupercriticalFluid => {
                let liquid =
                    build_zero_flow_outlet(liquid_target, t, p, fallback_composition.clone());
                let vapor = build_single_phase_outlet(
                    vapor_target,
                    t,
                    p,
                    total_flow,
                    fallback_composition.clone(),
                    PhaseLabel::Vapor,
                    eval.computed_molar_enthalpy_j_per_mol,
                );
                (liquid, vapor)
            }
        },
        Pr76FlashPhaseState::TwoPhase(two) => {
            let liq_comp = composition_map_from_pr76(model, &two.liquid.mole_fractions);
            let vap_comp = composition_map_from_pr76(model, &two.vapor.mole_fractions);
            let liquid = build_single_phase_outlet(
                liquid_target,
                t,
                p,
                total_flow * two.liquid_fraction,
                liq_comp,
                PhaseLabel::Liquid,
                eval.liquid_molar_enthalpy_j_per_mol
                    .unwrap_or(eval.computed_molar_enthalpy_j_per_mol),
            );
            let vapor = build_single_phase_outlet(
                vapor_target,
                t,
                p,
                total_flow * two.vapor_fraction,
                vap_comp,
                PhaseLabel::Vapor,
                eval.vapor_molar_enthalpy_j_per_mol
                    .unwrap_or(eval.computed_molar_enthalpy_j_per_mol),
            );
            (liquid, vapor)
        }
    }
}

fn build_single_phase_outlet(
    target: &StreamTarget,
    temperature_k: f64,
    pressure_pa: f64,
    flow_mol_s: f64,
    composition: rf_model::Composition,
    phase_label: PhaseLabel,
    molar_enthalpy_j_per_mol: f64,
) -> MaterialStreamState {
    if flow_mol_s == 0.0 {
        return build_zero_flow_outlet(target, temperature_k, pressure_pa, composition);
    }
    let mut stream = MaterialStreamState::from_tpzf(
        target.id.clone(),
        target.name.clone(),
        temperature_k,
        pressure_pa,
        flow_mol_s,
        composition.clone(),
    );
    stream.phases.clear();
    stream.bubble_dew_window = None;
    for label in [PhaseLabel::Overall, phase_label] {
        let mut phase = PhaseState::new(label, 1.0, composition.clone());
        phase.molar_enthalpy_j_per_mol = Some(molar_enthalpy_j_per_mol);
        stream.phases.push(phase);
    }
    stream
}

fn build_zero_flow_outlet(
    target: &StreamTarget,
    temperature_k: f64,
    pressure_pa: f64,
    composition: rf_model::Composition,
) -> MaterialStreamState {
    let mut stream = MaterialStreamState::from_tpzf(
        target.id.clone(),
        target.name.clone(),
        temperature_k,
        pressure_pa,
        0.0,
        composition,
    );
    stream.phases.clear();
    stream.bubble_dew_window = None;
    stream
}

pub(crate) struct Pr76Splitter<'a> {
    pub(crate) splitter: Splitter,
    pub(crate) model: &'a Pr76EnthalpyModel,
}

impl UnitOperation for Pr76Splitter<'_> {
    fn kind(&self) -> BuiltinUnitKind {
        BuiltinUnitKind::Splitter
    }

    fn run(
        &self,
        services: &UnitOperationServices<'_>,
        inputs: &UnitOperationInputs,
    ) -> RfResult<UnitOperationOutputs> {
        let inlet = checked_inlet(self.model, inputs, SPLITTER_INLET_PORT)?;
        let domain = self.model.common_temperature_domain_k();
        if !domain.contains(&inlet.temperature_k) {
            return Err(RfError::thermo(format!(
                "PR76 Splitter inlet temperature {} K is outside declared Cp domain [{}, {}] K",
                inlet.temperature_k,
                domain.start(),
                domain.end()
            ))
            .with_diagnostic_code("thermo.pr76.temperature_outside_cp_domain")
            .with_related_stream_id(inlet.id.clone()));
        }
        let mut outputs = self.splitter.run(services, inputs)?;
        for output in outputs.material_streams.values_mut() {
            output.bubble_dew_window = None;
            if output.total_molar_flow_mol_s == 0.0 {
                output.phases.clear();
            }
        }
        let a = &outputs.material_streams[SPLITTER_OUTLET_A_PORT];
        let b = &outputs.material_streams[SPLITTER_OUTLET_B_PORT];
        verify_pr76_component_balance(&[inlet], &[a, b], "splitter")?;
        outputs.energy_balance = Some(verify_pr76_energy_balance(
            &[pr76_enthalpy_flow_w(inlet)?],
            0.0,
            &[a, b],
        )?);
        Ok(outputs)
    }
}
