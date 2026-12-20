//! Single-tear steady-state recycle solver backed by `rf_thermo::pr76::Pr76EnthalpyModel`
//! and `rf_unitops::pr76` unit operations.
//!
//! Supports arbitrary single-tear topologies (including multi-phase `Feed + Recycle ->
//! Adiabatic Mixer -> Heater/Cooler -> Valve -> Flash Drum -> Splitter -> Recycle` loops
//! with upstream and downstream acyclic branches), direct substitution or bounded Wegstein
//! acceleration on component molar flows and enthalpy flow, mandatory fresh verification,
//! and strict global component mass and energy balance checks.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rf_flash::pr76::Pr76PhFlashOptions;
use rf_flowsheet::dependencies::material_dependencies;
use rf_model::{Flowsheet, MaterialStreamState};
use rf_thermo::pr76::Pr76EnthalpyModel;
use rf_types::{ComponentId, DiagnosticPortTarget, RfError, RfResult, StreamId, UnitId};
use rf_unitops::catalog::instantiate_pr76_with_heat_duty;
use rf_unitops::component_balance::stream_component_molar_flows;
use rf_unitops::pr76::{
    materialize_pr76_stream_at_ph, pr76_enthalpy_flow_w, verify_pr76_energy_balance,
};
use rf_unitops::specifications::{UnitParameter, input_specification};
use rf_unitops::{
    BuiltinUnitKind, ENERGY_ABSOLUTE_TOLERANCE_W, ENERGY_SCALED_TOLERANCE, UnitOperation,
};

use crate::dependency_graph::topological_order;
use crate::fixed_tp_material::{converged, residuals, sample, validate_vector};
use crate::partitioned::{
    ABSOLUTE_FLOW_TOLERANCE, EvaluationPhase, MAX_ITERATION_EVALUATIONS, PartitionedProgress,
    PartitionedSolverControl, PartitionedStage, ResidualSample,
};
use crate::{
    SequentialProperties, UnitEnergyBalance, UnitSolveStep, evaluate_unit_step,
    validate_heat_duty_targets,
};

const DEFAULT_PRESSURE_RELATIVE_TOLERANCE: f64 = 1e-9;

/// Directed tear stream binding breaking a single material recycle cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pr76TearBinding {
    pub stream_id: StreamId,
    pub source: DiagnosticPortTarget,
    pub sink: DiagnosticPortTarget,
}

/// Optional explicit initial tear-stream estimate in canonical SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76TearState {
    pub component_flows_mol_s: BTreeMap<ComponentId, f64>,
    pub enthalpy_flow_w: f64,
    pub pressure_pa: f64,
}

/// Outer tear-stream fixed-point update strategy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pr76RecycleAcceleration {
    /// Pure successive substitution (`u_{k+1} = g(u_k)`).
    DirectSubstitution,
    /// Bounded component-wise Wegstein acceleration (`q in [q_min, q_max]`).
    /// Falls back safely to direct substitution when an accelerated step would
    /// produce negative flows or an out-of-domain PH state.
    BoundedWegstein { q_min: f64, q_max: f64 },
}

impl Default for Pr76RecycleAcceleration {
    fn default() -> Self {
        Self::BoundedWegstein {
            q_min: -5.0,
            q_max: 0.0,
        }
    }
}

/// Configuration for a PR76 single-tear steady-state recycle solve.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76RecycleOptions {
    pub tear: Pr76TearBinding,
    /// `None` starts with zero component flows and zero enthalpy flow at the
    /// positive-flow inlet pressure entering the tear sink unit.
    pub initial_state: Option<Pr76TearState>,
    pub max_iteration_evaluations: usize,
    pub acceleration: Pr76RecycleAcceleration,
    pub heat_duties_w: BTreeMap<UnitId, f64>,
    pub ph_options: Pr76PhFlashOptions,
    pub pressure_relative_tolerance: f64,
}

impl Pr76RecycleOptions {
    pub fn new(tear: Pr76TearBinding) -> Self {
        Self {
            tear,
            initial_state: None,
            max_iteration_evaluations: MAX_ITERATION_EVALUATIONS,
            acceleration: Pr76RecycleAcceleration::default(),
            heat_duties_w: BTreeMap::new(),
            ph_options: Pr76PhFlashOptions::default(),
            pressure_relative_tolerance: DEFAULT_PRESSURE_RELATIVE_TOLERANCE,
        }
    }

    pub fn validate(&self) -> RfResult<()> {
        if !(1..=MAX_ITERATION_EVALUATIONS).contains(&self.max_iteration_evaluations) {
            return Err(recycle_error(
                "invalid_budget",
                format!("recycle evaluation budget must be in 1..={MAX_ITERATION_EVALUATIONS}"),
            ));
        }
        if !self.pressure_relative_tolerance.is_finite() || self.pressure_relative_tolerance <= 0.0
        {
            return Err(recycle_error(
                "invalid_tolerance",
                "pressure_relative_tolerance must be finite and positive",
            ));
        }
        if let Pr76RecycleAcceleration::BoundedWegstein { q_min, q_max } = self.acceleration
            && (!q_min.is_finite() || !q_max.is_finite() || q_min > q_max)
        {
            return Err(recycle_error(
                "invalid_acceleration",
                "Wegstein bounds must be finite with q_min <= q_max",
            ));
        }
        let tear = &self.tear;
        if tear.stream_id.as_str().trim().is_empty()
            || [&tear.source, &tear.sink].iter().any(|port| {
                port.unit_id.as_str().trim().is_empty() || port.port_name.trim().is_empty()
            })
        {
            return Err(recycle_error(
                "invalid_tear",
                "tear binding requires non-empty stream ID and source/sink port targets",
            ));
        }
        if let Some(initial) = &self.initial_state {
            let total = initial.component_flows_mol_s.values().sum::<f64>();
            if initial.component_flows_mol_s.is_empty()
                || initial
                    .component_flows_mol_s
                    .values()
                    .any(|f| !f.is_finite() || *f < 0.0)
                || !total.is_finite()
                || !initial.enthalpy_flow_w.is_finite()
                || !initial.pressure_pa.is_finite()
                || initial.pressure_pa <= 0.0
                || (total == 0.0 && initial.enthalpy_flow_w != 0.0)
            {
                return Err(recycle_error(
                    "invalid_initial_state",
                    "tear initial state requires finite positive pressure, finite nonnegative flows, and zero enthalpy flow at zero total flow",
                )
                .with_related_stream_id(self.tear.stream_id.clone()));
            }
        }
        Ok(())
    }
}

/// Tear-stream closure residuals recorded on every recycle iteration and verification pass.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76RecycleResidual {
    pub material: ResidualSample,
    pub enthalpy_flow_residual_w: f64,
    pub scaled_enthalpy_flow_residual: f64,
    pub pressure_residual_pa: f64,
    pub scaled_pressure_residual: f64,
}

/// Paired assumed vs returned tear-stream state for one cycle evaluation.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76TearEvaluation {
    pub assumed: MaterialStreamState,
    pub returned: MaterialStreamState,
    pub component_residuals_mol_s: BTreeMap<ComponentId, f64>,
    pub residual: Pr76RecycleResidual,
}

/// Converged and verified PR76 single-tear recycle solve result.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76RecycleResult {
    pub streams: BTreeMap<StreamId, MaterialStreamState>,
    pub final_units: Vec<UnitSolveStep>,
    pub tear: Pr76TearBinding,
    pub verification: Pr76TearEvaluation,
    pub trace: Vec<Pr76RecycleResidual>,
    pub component_scale_mol_s: f64,
    pub tear_enthalpy_scale_w: f64,
    pub overall_energy_balance: UnitEnergyBalance,
    pub acceleration_steps_applied: usize,
}

/// Structured failure report when a PR76 recycle solve fails or is cancelled.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76RecycleFailure {
    pub error: RfError,
    pub stage: PartitionedProgress,
    pub trace: Vec<Pr76RecycleResidual>,
    pub last_evaluation: Option<Pr76TearEvaluation>,
}

impl Pr76RecycleFailure {
    pub fn is_cancelled(&self) -> bool {
        self.error.context().diagnostic_code() == Some("solver.pr76_recycle.cancelled")
    }
}

/// Single-tear steady-state recycle solver for PR76 flowsheets.
#[derive(Debug, Default)]
pub struct Pr76RecycleSolver;

impl Pr76RecycleSolver {
    pub fn solve_controlled(
        &self,
        model: &Pr76EnthalpyModel,
        flowsheet: &Flowsheet,
        options: &Pr76RecycleOptions,
        control: &mut impl PartitionedSolverControl,
    ) -> Result<Pr76RecycleResult, Box<Pr76RecycleFailure>> {
        let mut run = Pr76RecycleRun {
            model,
            flowsheet,
            options,
            control,
            stage: PartitionedProgress {
                stage: PartitionedStage::AssemblyStarted,
                evaluation: None,
                residual: None,
                phase: None,
                block: None,
                unit: None,
            },
            operations: BTreeMap::new(),
            streams: BTreeMap::new(),
            trace: Vec::new(),
            last_evaluation: None,
            acceleration_steps_applied: 0,
        };

        match run.solve() {
            Ok((final_units, overall_energy_balance, scales)) => Ok(Pr76RecycleResult {
                streams: run.streams,
                final_units,
                tear: options.tear.clone(),
                verification: run.last_evaluation.expect("verified execution"),
                trace: run.trace,
                component_scale_mol_s: scales.component_mol_s,
                tear_enthalpy_scale_w: scales.enthalpy_w,
                overall_energy_balance,
                acceleration_steps_applied: run.acceleration_steps_applied,
            }),
            Err(error) => Err(Box::new(Pr76RecycleFailure {
                error,
                stage: run.stage,
                trace: run.trace,
                last_evaluation: run.last_evaluation,
            })),
        }
    }
}

struct Plan {
    upstream: Vec<UnitId>,
    cycle: Vec<UnitId>,
    downstream: Vec<UnitId>,
    sink_other_inlets: Vec<StreamId>,
    terminal_streams: Vec<StreamId>,
    components: Vec<ComponentId>,
}

struct RecycleScales {
    component_mol_s: f64,
    component_flows_mol_s: BTreeMap<ComponentId, f64>,
    enthalpy_w: f64,
}

#[derive(Debug, Clone)]
struct TearVector {
    component_flows_mol_s: Vec<f64>,
    enthalpy_flow_w: f64,
}

struct Pr76RecycleRun<'a, 'c, C> {
    model: &'a Pr76EnthalpyModel,
    flowsheet: &'a Flowsheet,
    options: &'a Pr76RecycleOptions,
    control: &'c mut C,
    stage: PartitionedProgress,
    operations: BTreeMap<UnitId, Box<dyn UnitOperation + 'a>>,
    streams: BTreeMap<StreamId, MaterialStreamState>,
    trace: Vec<Pr76RecycleResidual>,
    last_evaluation: Option<Pr76TearEvaluation>,
    acceleration_steps_applied: usize,
}

impl<C: PartitionedSolverControl> Pr76RecycleRun<'_, '_, C> {
    fn solve(&mut self) -> RfResult<(Vec<UnitSolveStep>, UnitEnergyBalance, RecycleScales)> {
        self.checkpoint(PartitionedStage::AssemblyStarted, None)?;
        let plan = assemble_plan(self.flowsheet, self.options)?;
        validate_heat_duty_targets(self.flowsheet, &self.options.heat_duties_w)?;
        for unit in self.flowsheet.units.values() {
            self.operations.insert(
                unit.id.clone(),
                instantiate_pr76_with_heat_duty(
                    unit,
                    &self.flowsheet.streams,
                    self.model,
                    self.options.heat_duties_w.get(&unit.id).copied(),
                    &self.options.ph_options,
                )
                .map_err(|error| error.with_related_unit_id(unit.id.clone()))?,
            );
        }
        self.checkpoint(PartitionedStage::AssemblyCompleted, None)?;

        let mut upstream_steps = Vec::with_capacity(plan.upstream.len());
        for id in &plan.upstream {
            upstream_steps.push(self.evaluate_unit(upstream_steps.len(), id)?);
        }

        self.checkpoint(PartitionedStage::Initializing, None)?;
        let (fresh_total_flow, fresh_enthalpy_scale_w, fallback_ref_stream) =
            self.determine_fresh_scales(&plan, &upstream_steps)?;

        let scales = RecycleScales {
            component_mol_s: fresh_total_flow,
            component_flows_mol_s: plan
                .components
                .iter()
                .cloned()
                .map(|id| (id, fresh_total_flow))
                .collect(),
            enthalpy_w: fresh_enthalpy_scale_w,
        };

        let zero_flow_guess = self.materialize_tear(
            &fallback_ref_stream,
            &Pr76TearState {
                component_flows_mol_s: plan
                    .components
                    .iter()
                    .cloned()
                    .map(|id| (id, 0.0))
                    .collect(),
                enthalpy_flow_w: 0.0,
                pressure_pa: fallback_ref_stream.pressure_pa,
            },
        )?;

        let mut assumed = match &self.options.initial_state {
            Some(initial) => self.materialize_tear(&fallback_ref_stream, initial)?,
            None => zero_flow_guess.clone(),
        };

        let mut prev_pair: Option<(TearVector, TearVector)> = None;

        for iteration in 1..=self.options.max_iteration_evaluations {
            self.stage.evaluation = Some(iteration);
            self.stage.phase = Some(EvaluationPhase::Iteration);
            self.stage.residual = None;
            self.checkpoint(PartitionedStage::IterationStarted, None)?;

            let assumed_vec = stream_to_tear_vector(&plan.components, &assumed)?;
            self.evaluate_cycle(&plan, &scales, assumed)?;
            self.checkpoint(PartitionedStage::IterationCompleted, None)?;

            let evaluation = self.last_evaluation.as_ref().expect("completed evaluation");
            if accepted(
                &evaluation.residual,
                self.options.pressure_relative_tolerance,
            ) {
                let verified_guess = if evaluation.returned.total_molar_flow_mol_s == 0.0 {
                    zero_flow_guess.clone()
                } else {
                    evaluation.returned.clone()
                };
                self.stage.evaluation = Some(1);
                self.stage.phase = Some(EvaluationPhase::Verification);
                self.stage.residual = None;
                self.checkpoint(PartitionedStage::VerificationStarted, None)?;

                let cycle_steps = self.evaluate_cycle(&plan, &scales, verified_guess)?;
                let verification_residual = &self
                    .last_evaluation
                    .as_ref()
                    .expect("verification evaluated")
                    .residual;
                if !accepted(
                    verification_residual,
                    self.options.pressure_relative_tolerance,
                ) {
                    return Err(self.tear_error(
                        "verification_failed",
                        "fresh PR76 recycle verification pass exceeded closure tolerances",
                    ));
                }

                let mut final_units = upstream_steps;
                final_units.extend(cycle_steps);
                for id in &plan.downstream {
                    let index = final_units.len();
                    final_units.push(self.evaluate_unit(index, id)?);
                }

                self.checkpoint(PartitionedStage::VerificationCompleted, None)?;
                let overall = self.verify_overall(&plan, &scales, &final_units)?;
                self.checkpoint(PartitionedStage::Completing, None)?;
                return Ok((final_units, overall, scales));
            }

            let returned_stream = evaluation.returned.clone();
            let returned_vec = stream_to_tear_vector(&plan.components, &returned_stream)?;

            assumed = if returned_stream.total_molar_flow_mol_s == 0.0 {
                prev_pair = None;
                zero_flow_guess.clone()
            } else {
                let next_stream = self.propose_next_tear(
                    &plan,
                    &fallback_ref_stream,
                    &assumed_vec,
                    &returned_vec,
                    &returned_stream,
                    prev_pair.as_ref(),
                );
                prev_pair = Some((assumed_vec, returned_vec));
                next_stream
            };
        }

        Err(self.tear_error(
            "iteration_limit",
            "PR76 single-tear recycle exhausted its evaluation budget",
        ))
    }

    fn propose_next_tear(
        &mut self,
        plan: &Plan,
        fallback_ref: &MaterialStreamState,
        u_cur: &TearVector,
        g_cur: &TearVector,
        returned_stream: &MaterialStreamState,
        prev_pair: Option<&(TearVector, TearVector)>,
    ) -> MaterialStreamState {
        let Pr76RecycleAcceleration::BoundedWegstein { q_min, q_max } = self.options.acceleration
        else {
            return returned_stream.clone();
        };
        let Some((u_prev, g_prev)) = prev_pair else {
            return returned_stream.clone();
        };

        let mut next_flows = BTreeMap::new();
        let mut total_flow = 0.0;
        let mut any_accelerated = false;

        for (idx, comp_id) in plan.components.iter().enumerate() {
            let (val, accelerated) = wegstein_scalar(
                u_prev.component_flows_mol_s[idx],
                g_prev.component_flows_mol_s[idx],
                u_cur.component_flows_mol_s[idx],
                g_cur.component_flows_mol_s[idx],
                q_min,
                q_max,
            );
            if !val.is_finite() || val < 0.0 {
                return returned_stream.clone();
            }
            any_accelerated |= accelerated;
            total_flow += val;
            next_flows.insert(comp_id.clone(), val);
        }

        if !total_flow.is_finite() || total_flow <= 0.0 {
            return returned_stream.clone();
        }

        let (next_h_w, h_accelerated) = wegstein_scalar(
            u_prev.enthalpy_flow_w,
            g_prev.enthalpy_flow_w,
            u_cur.enthalpy_flow_w,
            g_cur.enthalpy_flow_w,
            q_min,
            q_max,
        );
        if !next_h_w.is_finite() {
            return returned_stream.clone();
        }
        any_accelerated |= h_accelerated;
        if !any_accelerated {
            return returned_stream.clone();
        }

        let candidate = Pr76TearState {
            component_flows_mol_s: next_flows,
            enthalpy_flow_w: next_h_w,
            pressure_pa: returned_stream.pressure_pa,
        };
        match self.materialize_tear(fallback_ref, &candidate) {
            Ok(materialized) => {
                self.acceleration_steps_applied += 1;
                materialized
            }
            Err(_) => returned_stream.clone(),
        }
    }

    fn determine_fresh_scales(
        &self,
        plan: &Plan,
        upstream_steps: &[UnitSolveStep],
    ) -> RfResult<(f64, f64, MaterialStreamState)> {
        let mut fresh_total = 0.0;
        let mut enthalpy_scale = 0.0_f64;
        for feed in upstream_steps
            .iter()
            .filter(|step| step.unit_kind == BuiltinUnitKind::Feed.as_str())
            .flat_map(|step| &step.produced_streams)
        {
            fresh_total += feed.total_molar_flow_mol_s;
            enthalpy_scale += pr76_enthalpy_flow_w(feed)?.abs();
        }
        if fresh_total <= 0.0 {
            return Err(recycle_error(
                "nonpositive_fresh_flow",
                "PR76 single-tear recycle requires positive total fresh feed molar flow",
            )
            .with_related_stream_id(self.options.tear.stream_id.clone()));
        }

        let fallback_ref = plan
            .sink_other_inlets
            .iter()
            .filter_map(|id| self.streams.get(id))
            .find(|stream| stream.total_molar_flow_mol_s > 0.0)
            .or_else(|| {
                plan.sink_other_inlets
                    .iter()
                    .filter_map(|id| self.streams.get(id))
                    .next()
            })
            .or_else(|| {
                upstream_steps
                    .iter()
                    .filter(|step| step.unit_kind == BuiltinUnitKind::Feed.as_str())
                    .flat_map(|step| &step.produced_streams)
                    .next()
            })
            .cloned()
            .ok_or_else(|| {
                recycle_error(
                    "missing_fresh_reference",
                    "PR76 recycle requires at least one upstream feed stream",
                )
            })?;

        Ok((fresh_total, enthalpy_scale.max(1.0), fallback_ref))
    }

    fn materialize_tear(
        &self,
        fallback_ref: &MaterialStreamState,
        state: &Pr76TearState,
    ) -> RfResult<MaterialStreamState> {
        let total: f64 = state.component_flows_mol_s.values().sum();
        if !total.is_finite()
            || !state.enthalpy_flow_w.is_finite()
            || !state.pressure_pa.is_finite()
            || state.pressure_pa <= 0.0
            || (total == 0.0 && state.enthalpy_flow_w != 0.0)
        {
            return Err(self.tear_error(
                "invalid_initial_state",
                "tear requires finite positive pressure, finite flows, and zero enthalpy flow at zero total flow",
            ));
        }

        let template = &self.flowsheet.streams[&self.options.tear.stream_id];
        let (composition, molar_h) = if total == 0.0 {
            (fallback_ref.overall_mole_fractions.clone(), 0.0)
        } else {
            let comp = state
                .component_flows_mol_s
                .iter()
                .map(|(id, value)| (id.clone(), value / total))
                .collect();
            (comp, state.enthalpy_flow_w / total)
        };

        materialize_pr76_stream_at_ph(
            self.model,
            template.id.clone(),
            template.name.clone(),
            state.pressure_pa,
            molar_h,
            total,
            composition,
            fallback_ref.temperature_k,
            &self.options.ph_options,
        )
        .map_err(|error| error.with_related_stream_id(template.id.clone()))
    }

    fn evaluate_unit(&mut self, index: usize, id: &UnitId) -> RfResult<UnitSolveStep> {
        self.checkpoint(PartitionedStage::UnitStarted, Some(id.clone()))?;
        let unit = &self.flowsheet.units[id];
        let operation = self.operations[id].as_ref();
        let properties = SequentialProperties::Pr76 {
            model: self.model,
            heat_duties_w: &self.options.heat_duties_w,
            ph_options: &self.options.ph_options,
        };
        let step = evaluate_unit_step(
            index,
            unit,
            operation.spec(),
            operation,
            &self.streams,
            properties,
        )?;
        for stream in &step.produced_streams {
            self.streams.insert(stream.id.clone(), stream.clone());
        }
        self.checkpoint(PartitionedStage::UnitCompleted, Some(id.clone()))?;
        Ok(step)
    }

    fn evaluate_cycle(
        &mut self,
        plan: &Plan,
        scales: &RecycleScales,
        assumed: MaterialStreamState,
    ) -> RfResult<Vec<UnitSolveStep>> {
        self.streams.insert(assumed.id.clone(), assumed.clone());
        let units = plan
            .cycle
            .iter()
            .enumerate()
            .map(|(index, id)| self.evaluate_unit(plan.upstream.len() + index, id))
            .collect::<RfResult<_>>()?;
        let returned = self.streams[&self.options.tear.stream_id].clone();

        let component_residuals_mol_s = residuals(
            &plan.components,
            &component_flows(&plan.components, &assumed)?,
            &component_flows(&plan.components, &returned)?,
        );
        let enthalpy_flow_residual_w =
            pr76_enthalpy_flow_w(&returned)? - pr76_enthalpy_flow_w(&assumed)?;
        let pressure_residual_pa = returned.pressure_pa - assumed.pressure_pa;
        let pressure_scale_pa = returned.pressure_pa.abs().max(1.0);

        let residual = Pr76RecycleResidual {
            material: sample(
                &component_residuals_mol_s,
                &scales.component_flows_mol_s,
                self.stage.phase.expect("evaluation phase"),
                self.stage.evaluation.expect("evaluation index"),
            )?,
            enthalpy_flow_residual_w,
            scaled_enthalpy_flow_residual: enthalpy_flow_residual_w / scales.enthalpy_w,
            pressure_residual_pa,
            scaled_pressure_residual: pressure_residual_pa / pressure_scale_pa,
        };
        if !residual.enthalpy_flow_residual_w.is_finite()
            || !residual.pressure_residual_pa.is_finite()
        {
            return Err(self.tear_error(
                "nonfinite_residual",
                "PR76 tear enthalpy or pressure residual is nonfinite",
            ));
        }

        self.stage.residual = Some(residual.material.clone());
        self.trace.push(residual.clone());
        self.last_evaluation = Some(Pr76TearEvaluation {
            assumed,
            returned,
            component_residuals_mol_s,
            residual,
        });
        Ok(units)
    }

    fn verify_overall(
        &self,
        plan: &Plan,
        scales: &RecycleScales,
        steps: &[UnitSolveStep],
    ) -> RfResult<UnitEnergyBalance> {
        let mut feed_flows: BTreeMap<_, _> = plan
            .components
            .iter()
            .cloned()
            .map(|id| (id, 0.0))
            .collect();
        let mut feed_rates_w = Vec::new();
        let mut feed_total_mol_s = 0.0;

        for feed in steps
            .iter()
            .filter(|step| step.unit_kind == BuiltinUnitKind::Feed.as_str())
            .flat_map(|step| &step.produced_streams)
        {
            for (id, flow) in component_flows(&plan.components, feed)? {
                *feed_flows.get_mut(&id).expect("registered component") += flow;
            }
            feed_total_mol_s += feed.total_molar_flow_mol_s;
            feed_rates_w.push(pr76_enthalpy_flow_w(feed)?);
        }

        let mut product_flows: BTreeMap<_, _> = plan
            .components
            .iter()
            .cloned()
            .map(|id| (id, 0.0))
            .collect();
        let mut product_total_mol_s = 0.0;
        let mut terminal_streams = Vec::with_capacity(plan.terminal_streams.len());

        for stream_id in &plan.terminal_streams {
            let stream = &self.streams[stream_id];
            for (id, flow) in component_flows(&plan.components, stream)? {
                *product_flows.get_mut(&id).expect("registered component") += flow;
            }
            product_total_mol_s += stream.total_molar_flow_mol_s;
            terminal_streams.push(stream);
        }

        let defects = residuals(&plan.components, &feed_flows, &product_flows);
        let material = sample(
            &defects,
            &scales.component_flows_mol_s,
            EvaluationPhase::Verification,
            1,
        )?;
        let total_defect = (product_total_mol_s - feed_total_mol_s).abs();
        if !converged(&material)
            || !total_defect.is_finite()
            || total_defect > plan.components.len() as f64 * ABSOLUTE_FLOW_TOLERANCE
        {
            return Err(recycle_error(
                "overall_component_balance",
                "terminal product streams and fresh feeds do not close the global component material balance",
            )
            .with_related_stream_ids(plan.terminal_streams.clone()));
        }

        let heat_duty_w: f64 = steps
            .iter()
            .filter_map(|step| step.energy_balance)
            .map(|balance| balance.heat_duty_w)
            .sum();

        verify_pr76_energy_balance(&feed_rates_w, heat_duty_w, &terminal_streams)
    }

    fn checkpoint(&mut self, stage: PartitionedStage, unit: Option<UnitId>) -> RfResult<()> {
        self.stage.stage = stage;
        self.stage.unit = unit;
        if self.control.checkpoint(self.stage.clone()).is_break() {
            return Err(self.tear_error("cancelled", "PR76 single-tear recycle was cancelled"));
        }
        Ok(())
    }

    fn tear_error(&self, code: &str, message: &str) -> RfError {
        recycle_error(code, message)
            .with_related_stream_id(self.options.tear.stream_id.clone())
            .with_related_port_targets(vec![
                self.options.tear.source.clone(),
                self.options.tear.sink.clone(),
            ])
    }
}

fn assemble_plan(flowsheet: &Flowsheet, options: &Pr76RecycleOptions) -> RfResult<Plan> {
    options.validate()?;
    let components: Vec<_> = flowsheet.components.keys().cloned().collect();
    if components.is_empty() {
        return Err(recycle_error(
            "empty_components",
            "PR76 single-tear recycle requires registered components",
        ));
    }

    for (id, unit) in &flowsheet.units {
        if id != &unit.id {
            return Err(
                recycle_error("identity", "unit map key differs from node identity")
                    .with_related_unit_id(id.clone()),
            );
        }
        if let Some(kind) = BuiltinUnitKind::parse(&unit.kind) {
            let spec = input_specification(kind);
            for parameter in [
                UnitParameter::OutletTemperature,
                UnitParameter::OutletPressure,
                UnitParameter::OutletASplitFraction,
            ] {
                if parameter.value(&unit.parameters).is_some()
                    && !spec.parameters.contains(&parameter)
                {
                    return Err(recycle_error(
                        "unsupported_specification",
                        "physical parameter is unavailable for this unit",
                    )
                    .with_related_unit_id(id.clone()));
                }
            }
        }
    }
    for (id, stream) in &flowsheet.streams {
        if id != &stream.id {
            return Err(
                recycle_error("identity", "stream map key differs from stream identity")
                    .with_related_stream_id(id.clone()),
            );
        }
    }
    for (id, component) in &flowsheet.components {
        if id != &component.id {
            return Err(recycle_error(
                "identity",
                "component map key differs from component identity",
            )
            .with_related_component_id(id.clone()));
        }
    }

    let tear = &options.tear;
    if let Some(initial) = &options.initial_state {
        validate_vector(&components, &initial.component_flows_mol_s, false).map_err(|error| {
            error
                .with_related_stream_id(tear.stream_id.clone())
                .with_related_port_targets(vec![tear.source.clone(), tear.sink.clone()])
        })?;
    }

    let dependencies = material_dependencies(flowsheet)?;
    let invalid_tear = || {
        recycle_error(
            "invalid_tear",
            "tear must bind an existing directed recycle stream connecting a cycle outlet back to a cycle inlet",
        )
        .with_related_stream_id(tear.stream_id.clone())
        .with_related_port_targets(vec![tear.source.clone(), tear.sink.clone()])
    };

    let tear_conn = dependencies
        .connections
        .iter()
        .find(|c| c.stream_id == tear.stream_id)
        .ok_or_else(invalid_tear)?;
    let sink = tear_conn.sink.as_ref().ok_or_else(invalid_tear)?;
    if tear_conn.source.unit_id != tear.source.unit_id
        || tear_conn.source.port_name != tear.source.port_name
        || sink.unit_id != tear.sink.unit_id
        || sink.port_name != tear.sink.port_name
    {
        return Err(invalid_tear());
    }

    // Build the cut dependency graph excluding only the tear stream edge.
    let mut cut_successors: BTreeMap<UnitId, BTreeSet<UnitId>> = flowsheet
        .units
        .keys()
        .cloned()
        .map(|id| (id, BTreeSet::new()))
        .collect();
    let mut cut_predecessors: BTreeMap<UnitId, BTreeSet<UnitId>> = flowsheet
        .units
        .keys()
        .cloned()
        .map(|id| (id, BTreeSet::new()))
        .collect();

    for conn in &dependencies.connections {
        if conn.stream_id == tear.stream_id {
            continue;
        }
        if let Some(target) = &conn.sink {
            cut_successors
                .get_mut(&conn.source.unit_id)
                .expect("validated unit")
                .insert(target.unit_id.clone());
            cut_predecessors
                .get_mut(&target.unit_id)
                .expect("validated unit")
                .insert(conn.source.unit_id.clone());
        }
    }

    let order = topological_order(&cut_successors).ok_or_else(|| {
        recycle_error(
            "unsupported_topology",
            "cutting the declared tear stream did not yield an acyclic graph; multiple independent cycles require partitioned multi-tear solving",
        )
        .with_related_stream_id(tear.stream_id.clone())
    })?;

    let reachable_from_sink = bfs_reachable(&cut_successors, &tear.sink.unit_id);
    if !reachable_from_sink.contains(&tear.source.unit_id) {
        return Err(invalid_tear());
    }
    let reaches_source = bfs_reachable(&cut_predecessors, &tear.source.unit_id);

    let mut upstream = Vec::new();
    let mut cycle = Vec::new();
    let mut downstream = Vec::new();

    for unit_id in order {
        if !reachable_from_sink.contains(&unit_id) {
            upstream.push(unit_id);
        } else if reaches_source.contains(&unit_id) {
            cycle.push(unit_id);
        } else {
            downstream.push(unit_id);
        }
    }

    let terminal_streams: Vec<StreamId> = dependencies
        .connections
        .iter()
        .filter(|c| c.sink.is_none())
        .map(|c| c.stream_id.clone())
        .collect();
    if terminal_streams.is_empty() {
        return Err(recycle_error(
            "no_terminal_product",
            "PR76 single-tear recycle requires at least one terminal outlet stream for steady-state mass balance",
        )
        .with_related_stream_id(tear.stream_id.clone()));
    }

    let sink_other_inlets: Vec<StreamId> = dependencies
        .connections
        .iter()
        .filter(|c| {
            c.stream_id != tear.stream_id
                && c.sink
                    .as_ref()
                    .is_some_and(|target| target.unit_id == tear.sink.unit_id)
        })
        .map(|c| c.stream_id.clone())
        .collect();

    Ok(Plan {
        upstream,
        cycle,
        downstream,
        sink_other_inlets,
        terminal_streams,
        components,
    })
}

fn bfs_reachable(
    adjacency: &BTreeMap<UnitId, BTreeSet<UnitId>>,
    start: &UnitId,
) -> BTreeSet<UnitId> {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    visited.insert(start.clone());
    queue.push_back(start.clone());
    while let Some(node) = queue.pop_front() {
        if let Some(neighbors) = adjacency.get(&node) {
            for next in neighbors {
                if visited.insert(next.clone()) {
                    queue.push_back(next.clone());
                }
            }
        }
    }
    visited
}

fn wegstein_scalar(
    u_prev: f64,
    g_prev: f64,
    u_cur: f64,
    g_cur: f64,
    q_min: f64,
    q_max: f64,
) -> (f64, bool) {
    let dx = u_cur - u_prev;
    if dx.abs() <= 1e-14 {
        return (g_cur, false);
    }
    let dg = g_cur - g_prev;
    let slope = dg / dx;
    if !slope.is_finite() || (slope - 1.0).abs() <= 1e-12 {
        return (g_cur, false);
    }
    let q = (slope / (slope - 1.0)).clamp(q_min, q_max);
    let next = q * u_cur + (1.0 - q) * g_cur;
    (next, q != 0.0)
}

fn stream_to_tear_vector(
    components: &[ComponentId],
    stream: &MaterialStreamState,
) -> RfResult<TearVector> {
    let map = component_flows(components, stream)?;
    let vec = components
        .iter()
        .map(|id| map.get(id).copied().unwrap_or(0.0))
        .collect();
    let enthalpy_flow_w = pr76_enthalpy_flow_w(stream)?;
    Ok(TearVector {
        component_flows_mol_s: vec,
        enthalpy_flow_w,
    })
}

fn component_flows(
    components: &[ComponentId],
    stream: &MaterialStreamState,
) -> RfResult<BTreeMap<ComponentId, f64>> {
    let mut flows = stream_component_molar_flows(stream)?;
    for id in flows.keys() {
        if components.binary_search(id).is_err() {
            return Err(recycle_error(
                "unregistered_component",
                "stream composition references an unregistered component",
            )
            .with_related_stream_id(stream.id.clone())
            .with_related_component_id(id.clone()));
        }
    }
    for id in components {
        flows.entry(id.clone()).or_insert(0.0);
    }
    Ok(flows)
}

fn accepted(residual: &Pr76RecycleResidual, pressure_relative_tolerance: f64) -> bool {
    converged(&residual.material)
        && residual.enthalpy_flow_residual_w.abs() <= ENERGY_ABSOLUTE_TOLERANCE_W
        && residual.scaled_enthalpy_flow_residual.abs() <= ENERGY_SCALED_TOLERANCE
        && residual.scaled_pressure_residual.abs() <= pressure_relative_tolerance
}

fn recycle_error(code: &str, message: impl Into<String>) -> RfError {
    RfError::invalid_input(message).with_diagnostic_code(format!("solver.pr76_recycle.{code}"))
}
