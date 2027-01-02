//! Shared steady-state execution facade for PR76 acyclic and single-tear recycle flowsheets.
//!
//! Designed to be shell-agnostic so headless CLI v17, future Tauri 2 prototypes, and
//! application-layer orchestrators execute the exact same PR76 solver entry points.

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use rf_flash::pr76::Pr76PhFlashOptions;
use rf_model::Flowsheet;
use rf_thermo::pr76::Pr76EnthalpyModel;
use rf_types::{RfError, UnitId};

use crate::partitioned::{PartitionedProgress, PartitionedSolverControl};
use crate::pr76_recycle::{
    Pr76RecycleFailure, Pr76RecycleOptions, Pr76RecycleResult, Pr76RecycleSolver,
};
use crate::{
    ControlledSolveOutcome, SequentialModularSolver, SolveProgress, SolveSnapshot, SolverControl,
};

/// Some consumers only expose the diagnostic code and message. Keep both
/// object identity there and the original structured targets for editors.
pub(super) fn step_error(unit: &rf_model::UnitNode, error: RfError) -> RfError {
    let error = error.with_related_unit_id(unit.id.clone());
    if !matches!(
        error.context().diagnostic_code(),
        Some(
            "thermo.pr76.invalid_state"
                | "flash.pr76.ph_target_outside_domain"
                | "flash.pr76.ph_search_domain_empty"
        )
    ) {
        return error;
    }
    let streams = crate::format_stream_ids(error.context().related_stream_ids());
    contextualize(
        &error,
        format!(
            "PR76 {} unit `{}` [streams: {streams}]: {}",
            unit.kind,
            unit.id,
            error.message()
        ),
    )
}

pub(super) fn contextualize(error: &RfError, message: String) -> RfError {
    let context = error.context();
    let mut result = RfError::new(error.code(), message)
        .with_related_unit_ids(context.related_unit_ids().to_vec())
        .with_related_stream_ids(context.related_stream_ids().to_vec())
        .with_related_port_targets(context.related_port_targets().to_vec());
    if let Some(code) = context.diagnostic_code() {
        result = result.with_diagnostic_code(code);
    }
    for id in context.related_component_ids() {
        result = result.with_related_component_id(id.clone());
    }
    for id in context.related_composition_stream_ids() {
        result = result.with_related_composition_stream_id(id.clone());
    }
    if let Some(recovery) = context.file_recovery() {
        result = result.with_file_recovery(recovery.clone());
    }
    result
}

/// Shell-agnostic steady-state execution plan for PR76 flowsheets.
#[derive(Debug, Clone, PartialEq)]
pub enum Pr76FlowPlan {
    Acyclic {
        heat_duties_w: BTreeMap<UnitId, f64>,
        ph_options: Pr76PhFlashOptions,
    },
    SingleTearRecycle(Box<Pr76RecycleOptions>),
}

impl Pr76FlowPlan {
    pub fn acyclic(heat_duties_w: BTreeMap<UnitId, f64>) -> Self {
        Self::Acyclic {
            heat_duties_w,
            ph_options: Pr76PhFlashOptions::default(),
        }
    }

    pub fn recycle(options: Pr76RecycleOptions) -> Self {
        Self::SingleTearRecycle(Box::new(options))
    }

    pub const fn method_version_label(&self) -> &'static str {
        match self {
            Self::Acyclic { .. } => "radishflow.acyclic-pr76/1",
            Self::SingleTearRecycle(_) => "radishflow.pr76-single-tear-recycle/1",
        }
    }
}

/// Unified outcome for a PR76 steady-state execution.
#[derive(Debug, Clone, PartialEq)]
pub enum Pr76FlowExecutionOutcome {
    Acyclic(SolveSnapshot),
    Recycle(Box<Pr76RecycleResult>),
    Cancelled,
}

/// Structured failure for a PR76 steady-state execution.
#[derive(Debug, Clone, PartialEq)]
pub enum Pr76FlowExecutionError {
    Acyclic(RfError),
    Recycle(Box<Pr76RecycleFailure>),
}

impl Pr76FlowExecutionError {
    pub fn error(&self) -> &RfError {
        match self {
            Self::Acyclic(error) => error,
            Self::Recycle(failure) => &failure.error,
        }
    }
}

struct NoopPr76Control;

impl SolverControl for NoopPr76Control {
    fn checkpoint(&mut self, _progress: SolveProgress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

impl PartitionedSolverControl for NoopPr76Control {
    fn checkpoint(&mut self, _progress: PartitionedProgress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

/// Execute a PR76 steady-state flowsheet plan synchronously without cancellation callbacks.
pub fn execute_pr76_flow_plan(
    model: &Pr76EnthalpyModel,
    flowsheet: &Flowsheet,
    plan: &Pr76FlowPlan,
) -> Result<Pr76FlowExecutionOutcome, Pr76FlowExecutionError> {
    let mut control = NoopPr76Control;
    execute_pr76_flow_plan_controlled(model, flowsheet, plan, &mut control)
}

/// Execute a PR76 steady-state flowsheet plan with cooperative cancellation / progress hooks.
pub fn execute_pr76_flow_plan_controlled<C>(
    model: &Pr76EnthalpyModel,
    flowsheet: &Flowsheet,
    plan: &Pr76FlowPlan,
    control: &mut C,
) -> Result<Pr76FlowExecutionOutcome, Pr76FlowExecutionError>
where
    C: SolverControl + PartitionedSolverControl,
{
    match plan {
        Pr76FlowPlan::Acyclic {
            heat_duties_w,
            ph_options,
        } => {
            let outcome = SequentialModularSolver
                .solve_pr76_with_options_controlled(
                    model,
                    flowsheet,
                    heat_duties_w,
                    ph_options,
                    control,
                )
                .map_err(Pr76FlowExecutionError::Acyclic)?;
            Ok(match outcome {
                ControlledSolveOutcome::Completed(snapshot) => {
                    Pr76FlowExecutionOutcome::Acyclic(snapshot)
                }
                ControlledSolveOutcome::Cancelled => Pr76FlowExecutionOutcome::Cancelled,
            })
        }
        Pr76FlowPlan::SingleTearRecycle(options) => {
            match Pr76RecycleSolver.solve_controlled(model, flowsheet, options, control) {
                Ok(result) => Ok(Pr76FlowExecutionOutcome::Recycle(Box::new(result))),
                Err(failure) if failure.is_cancelled() => Ok(Pr76FlowExecutionOutcome::Cancelled),
                Err(failure) => Err(Pr76FlowExecutionError::Recycle(failure)),
            }
        }
    }
}
