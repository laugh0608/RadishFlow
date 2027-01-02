//! Only a duty-controlled Heater may release its own plan entry to target its
//! material outlet temperature. The two numerical passes belong to execution.
mod settings;
pub mod trial;
pub use settings::{HeaterField, HeaterSettings};

use super::{CheckedInputs, DesignModel, Preflight, Strategy, StrategyIssue, TaskDraft};
use crate::{
    pr76_edit_session::{ResultId, State, binding::Binding},
    pr76_workbench::{Diagnostic, Preflight as ModelCheck, PreflightStatus, Workbench},
};
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome;
use rf_types::{StreamId, UnitId};
use rf_ui::{BuiltinUnitKind, NumericEditError, WorkspaceState, flow_plan::FlowPlanConfiguration};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaterOutlet {
    pub unit: UnitId,
    pub port: String,
    pub stream: StreamId,
}

impl HeaterOutlet {
    fn read(w: &WorkspaceState, id: &UnitId) -> Result<Self, HeaterIssue> {
        let flow = &w.document.flowsheet;
        let heater = flow
            .units
            .get(id)
            .filter(|u| {
                u.id == *id && BuiltinUnitKind::parse(&u.kind) == Some(BuiltinUnitKind::Heater)
            })
            .ok_or_else(|| HeaterIssue::NotHeater(id.clone()))?;
        let mut outlets = heater.material_outlets();
        let port = outlets
            .next()
            .filter(|p| p.name == "outlet" && outlets.next().is_none())
            .ok_or_else(|| HeaterIssue::InvalidOutlet(id.clone()))?;
        let stream = port
            .stream_id
            .as_ref()
            .filter(|s| flow.streams.contains_key(*s))
            .ok_or_else(|| HeaterIssue::InvalidOutlet(id.clone()))?;
        Ok(Self {
            unit: id.clone(),
            port: port.name.clone(),
            stream: stream.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HeaterIssue {
    AuthoringRequired,
    Busy,
    PendingReview,
    Model(Box<ModelCheck>),
    Editor(Box<Diagnostic>),
    Changed,
    NotHeater(UnitId),
    InvalidOutlet(UnitId),
    InvalidRelease(UnitId),
    DutyModeRequired(UnitId),
    NoCurrentForwardResult,
    Input(HeaterField, NumericEditError),
    OutsideCpDomain {
        source: TemperatureSource,
        temperature_k: f64,
        domain_k: std::ops::RangeInclusive<f64>,
    },
    UnorderedInterval,
    UnsupportedStrategy(Strategy),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemperatureSource {
    Target,
    Feed(UnitId),
    FixedOutlet(UnitId),
}

impl StrategyIssue for HeaterIssue {
    const MODEL: DesignModel = DesignModel::Pr76Heater;

    fn unavailable(strategy: Strategy) -> Self {
        Self::UnsupportedStrategy(strategy)
    }

    fn unsupported(&self) -> bool {
        match self {
            Self::AuthoringRequired | Self::NotHeater(_) | Self::UnsupportedStrategy(_) => true,
            Self::Model(check) => check
                .issues
                .iter()
                .any(|i| i.category == PreflightStatus::Unsupported),
            _ => false,
        }
    }
}

pub(crate) struct HeaterContext<'a> {
    pub workspace: &'a WorkspaceState,
    pub binding: &'a Binding,
    pub state: &'a State,
    pub history: &'a str,
    pub result_key: Option<&'a str>,
}

/// A result selection is a reference, never a default target or a cached value.
#[derive(Debug)]
pub struct Observation {
    result: ResultId,
    product: HeaterOutlet,
    binding: Binding,
}

impl HeaterContext<'_> {
    fn reading(&self, product: &HeaterOutlet) -> Result<(ResultId, f64), HeaterIssue> {
        let missing = HeaterIssue::NoCurrentForwardResult;
        let (Some(id), Some(Pr76FlowExecutionOutcome::Acyclic(snapshot))) =
            (self.state.result_id, self.state.result.as_ref())
        else {
            return Err(missing);
        };
        let produced = snapshot
            .steps
            .iter()
            .find(|step| step.unit_id == product.unit)
            .and_then(|step| {
                step.produced_streams
                    .iter()
                    .find(|s| s.id == product.stream)
            })
            .ok_or(HeaterIssue::NoCurrentForwardResult)?;
        if snapshot.streams.get(&product.stream) != Some(produced)
            || !produced.temperature_k.is_finite()
            || produced.temperature_k <= 0.
            || !produced.total_molar_flow_mol_s.is_finite()
            || produced.total_molar_flow_mol_s <= 0.
        {
            return Err(missing);
        }
        Ok((id, produced.temperature_k))
    }
}

pub type HeaterTask = TaskDraft<HeaterSettings, Observation>;

impl Workbench {
    /// A draft can be prepared while the model is incomplete. It confers no
    /// permission to compute and cannot select an output by display name.
    pub fn heater_task(&self, unit: UnitId) -> Result<HeaterTask, HeaterIssue> {
        let w = self.design_workspace()?;
        let outlet = HeaterOutlet::read(w, &unit)?;
        Ok(HeaterTask::begin(w, HeaterSettings::empty(outlet), None))
    }

    pub fn heater_task_from_result(
        &self,
        result_key: &str,
        product: HeaterOutlet,
    ) -> Result<(HeaterTask, f64), HeaterIssue> {
        let host = self.heater_context()?;
        if host.result_key != Some(result_key) {
            return Err(HeaterIssue::NoCurrentForwardResult);
        }
        let mut task = self.heater_task(product.unit.clone())?;
        if task.settings().product != product {
            return Err(HeaterIssue::InvalidOutlet(product.unit));
        }
        let (result, temperature) = host.reading(&product)?;
        task.forward = Some(Observation {
            result,
            product,
            binding: host.binding.clone(),
        });
        Ok((task, temperature))
    }
}

impl HeaterTask {
    pub fn preflight(&self, owner: &Workbench) -> Preflight<CheckedHeater, HeaterIssue> {
        Preflight::new(self.settings().strategy, self.check(owner))
    }

    fn check(&self, owner: &Workbench) -> Result<CheckedHeater, HeaterIssue> {
        let host = owner.heater_context()?;
        let w = host.workspace;
        if !self.start.same_input(&w.flow_execution_qualification()) {
            return Err(HeaterIssue::Changed);
        }
        let settings = self.settings();
        let product = &settings.product;
        if HeaterOutlet::read(w, &product.unit)? != *product {
            return Err(HeaterIssue::InvalidOutlet(product.unit.clone()));
        }
        if settings.release != product.unit {
            return Err(HeaterIssue::InvalidRelease(settings.release.clone()));
        }
        if let Some(source) = &self.forward
            && (source.product != *product
                || &source.binding != host.binding
                || source.result != host.reading(product)?.0)
        {
            return Err(HeaterIssue::NoCurrentForwardResult);
        }
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
            return Err(HeaterIssue::Changed);
        };
        let duty = heat_duties_w
            .get(&product.unit)
            .filter(|q| q.is_finite())
            .ok_or_else(|| HeaterIssue::DutyModeRequired(product.unit.clone()))?;
        let domain = host.binding.package().cp_domain_k();
        let values = settings.values(domain)?;
        settings::check_fixed_temperatures(w, domain)?;
        Ok(CheckedHeater {
            inputs: CheckedInputs::capture(w, self),
            history: host.history.to_owned(),
            binding: host.binding.clone(),
            result: host.state.result_id,
            product: product.clone(),
            original_duty_w: *duty,
            values,
        })
    }
}

#[derive(Debug)]
pub struct CheckedHeater {
    inputs: CheckedInputs,
    history: String,
    binding: Binding,
    result: Option<ResultId>,
    product: HeaterOutlet,
    original_duty_w: f64,
    values: settings::Values,
}

impl CheckedHeater {
    pub fn product(&self) -> &HeaterOutlet {
        &self.product
    }
    pub fn original_duty_w(&self) -> f64 {
        self.original_duty_w
    }
    pub fn target_k(&self) -> f64 {
        self.values.target_k
    }
    pub fn bounds_w(&self) -> (f64, f64) {
        self.values.bounds_w
    }

    /// This checks current in-memory eligibility only. A worker must still
    /// verify both original files before computing and before accepting.
    pub fn recheck(&self, task: &HeaterTask, owner: &Workbench) -> Result<(), HeaterIssue> {
        if !self.inputs.same_task(task) {
            return Err(HeaterIssue::Changed);
        }
        self.recheck_live(owner)
    }

    pub(crate) fn task_current(&self) -> bool {
        self.inputs.task.upgrade().is_some()
    }

    pub(crate) fn recheck_live(&self, owner: &Workbench) -> Result<(), HeaterIssue> {
        let host = owner.heater_context()?;
        if !self.inputs.matches_workspace(host.workspace)
            || &self.binding != host.binding
            || self.result != host.state.result_id
            || self.history != host.history
        {
            return Err(HeaterIssue::Changed);
        }
        Ok(())
    }
}
