//! Select a duty and the downstream adiabatic separator by identity.
//! No state or computed stream is borrowed from the temperature task.
mod solve;
pub use solve::{VaporCandidate, VaporError, VaporProbeError, VaporProgress, VaporStage};

use super::*;
use rf_model::{Flowsheet, UnitNode};
use rf_types::{PortDirection, PortKind};

pub const FLOW_TOLERANCE_MOL_S: f64 = 1e-8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaporOutlet {
    pub flash: UnitId,
    pub vapor: StreamId,
    pub liquid: StreamId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VaporGoal {
    pub outlet: VaporOutlet,
    pub target_mol_s: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VaporSettings {
    pub heater: UnitId,
    pub flash: UnitId,
    pub target_mol_s: Option<f64>,
    pub bounds_w: Option<(f64, f64)>,
    pub strategy: Strategy,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VaporIssue {
    Heater(HeaterIssue),
    InvalidFlash(UnitId),
    UnsupportedPath,
    InvalidTarget,
    InvalidBounds,
}

impl From<HeaterIssue> for VaporIssue {
    fn from(issue: HeaterIssue) -> Self {
        Self::Heater(issue)
    }
}

impl StrategyIssue for VaporIssue {
    const MODEL: DesignModel = DesignModel::Pr76FlashVapor;

    fn unavailable(strategy: Strategy) -> Self {
        Self::Heater(HeaterIssue::UnsupportedStrategy(strategy))
    }

    fn unsupported(&self) -> bool {
        match self {
            Self::Heater(issue) => issue.unsupported(),
            Self::UnsupportedPath | Self::InvalidFlash(_) => true,
            _ => false,
        }
    }
}

#[derive(Debug)]
pub struct VaporObservation {
    outlet: VaporOutlet,
    result: ResultId,
    binding: Binding,
}

pub type VaporTask = TaskDraft<VaporSettings, VaporObservation>;

impl Workbench {
    /// Read the full SI value separately. Only the caller can set a target.
    pub fn vapor_task_from_result(
        &self,
        result_key: &str,
        heater: UnitId,
        flash: UnitId,
    ) -> Result<(VaporTask, f64), VaporIssue> {
        let host = self.heater_context()?;
        let missing = HeaterIssue::NoCurrentForwardResult;
        let (Some(result), Some(Pr76FlowExecutionOutcome::Acyclic(snapshot))) =
            (host.state.result_id, host.state.result.as_ref())
        else {
            return Err(missing.into());
        };
        if host.result_key != Some(result_key) {
            return Err(missing.into());
        }
        let product = HeaterOutlet::read(host.workspace, &heater)?;
        let outlet = VaporOutlet::read(&host.workspace.document.flowsheet, &flash, &product)?;
        let (actual, _) = outlet.reading(snapshot).map_err(|_| missing)?;
        let mut task = self.vapor_task(heater, flash)?;
        task.forward = Some(VaporObservation {
            outlet,
            result,
            binding: host.binding.clone(),
        });
        Ok((task, actual))
    }

    pub fn vapor_task(&self, heater: UnitId, flash: UnitId) -> Result<VaporTask, VaporIssue> {
        let w = self.design_workspace()?;
        Ok(VaporTask::begin(
            w,
            VaporSettings {
                heater,
                flash,
                target_mol_s: None,
                bounds_w: None,
                strategy: Strategy::SequentialModular,
            },
            None,
        ))
    }
}

fn inlet(unit: &UnitNode) -> Option<&StreamId> {
    let mut inputs = unit
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::Inlet && p.kind == PortKind::Material);
    let port = inputs.next()?;
    (port.name == "inlet" && inputs.next().is_none()).then_some(port.stream_id.as_ref()?)
}

fn producer<'a>(flow: &'a Flowsheet, id: &StreamId) -> Option<&'a UnitNode> {
    let mut sources = flow.units.values().filter(|unit| {
        unit.material_outlets()
            .any(|port| port.stream_id.as_ref() == Some(id))
    });
    let source = sources.next()?;
    sources.next().is_none().then_some(source)
}

impl VaporOutlet {
    fn read(flow: &Flowsheet, flash: &UnitId, heater: &HeaterOutlet) -> Result<Self, VaporIssue> {
        let (unit, outlet) = Self::upstream(flow, flash)?;
        if unit != heater.unit {
            return Err(VaporIssue::UnsupportedPath);
        }
        Ok(outlet)
    }

    // Both the desktop entry and preflight follow the actual material ports.
    pub(crate) fn upstream(flow: &Flowsheet, flash: &UnitId) -> Result<(UnitId, Self), VaporIssue> {
        let invalid = || VaporIssue::InvalidFlash(flash.clone());
        let drum = flow
            .units
            .get(flash)
            .filter(|u| {
                u.kind == "flash_drum"
                    && u.parameters.outlet_temperature_k.is_none()
                    && u.material_outlets().count() == 2
            })
            .ok_or_else(invalid)?;
        let stream = |name| {
            drum.material_outlets()
                .find(|p| p.name == name)
                .and_then(|port| port.stream_id.clone())
                .filter(|id| flow.streams.contains_key(id))
                .ok_or_else(invalid)
        };
        let vapor = stream("vapor")?;
        let liquid = stream("liquid")?;
        if vapor == liquid {
            return Err(invalid());
        }
        // Only a direct link or isenthalpic valves preserve both the mass
        // flow and the released heat along this dependency path.
        let mut next = inlet(drum).ok_or_else(invalid)?;
        let mut visited = std::collections::BTreeSet::new();
        let heater = loop {
            let unit = producer(flow, next).ok_or(VaporIssue::UnsupportedPath)?;
            if unit.kind == "heater" && unit.material_outlets().count() == 1 {
                break unit.id.clone();
            }
            if unit.kind != "valve" || !visited.insert(&unit.id) {
                return Err(VaporIssue::UnsupportedPath);
            }
            next = inlet(unit).ok_or(VaporIssue::UnsupportedPath)?;
        };
        Ok((
            heater,
            Self {
                flash: flash.clone(),
                vapor,
                liquid,
            },
        ))
    }
}

impl VaporTask {
    pub fn edit(&mut self, edit: impl FnOnce(&mut VaporSettings)) {
        self.revise(edit, PartialEq::eq);
    }

    pub fn preflight(&self, owner: &Workbench) -> Preflight<CheckedVapor, VaporIssue> {
        Preflight::new(self.settings().strategy, self.check(owner))
    }

    fn check(&self, owner: &Workbench) -> Result<CheckedVapor, VaporIssue> {
        let host = owner.heater_context()?;
        let w = host.workspace;
        if !self.start.same_input(&w.flow_execution_qualification()) {
            return Err(HeaterIssue::Changed.into());
        }
        let settings = self.settings();
        let product = HeaterOutlet::read(w, &settings.heater)?;
        let flow = &w.document.flowsheet;
        let outlet = VaporOutlet::read(flow, &settings.flash, &product)?;
        if let Some(source) = &self.forward
            && (source.outlet != outlet
                || Some(source.result) != host.state.result_id
                || &source.binding != host.binding)
        {
            return Err(HeaterIssue::NoCurrentForwardResult.into());
        }
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
            return Err(HeaterIssue::Changed.into());
        };
        let heater = &flow.units[&product.unit];
        let original_duty_w = *heat_duties_w
            .get(&product.unit)
            .filter(|q| q.is_finite() && heater.parameters.outlet_temperature_k.is_none())
            .ok_or_else(|| HeaterIssue::DutyModeRequired(product.unit.clone()))?;
        let target_mol_s = settings
            .target_mol_s
            .filter(|t| t.is_finite() && *t > 0.)
            .ok_or(VaporIssue::InvalidTarget)?;
        let bounds_w = settings
            .bounds_w
            .filter(|(l, h)| l.is_finite() && h.is_finite() && l < h)
            .ok_or(VaporIssue::InvalidBounds)?;
        settings::check_fixed_temperatures(w, host.binding.package().cp_domain_k())?;
        Ok(CheckedVapor {
            inputs: CheckedInputs::capture(w, self),
            history: host.history.to_owned(),
            binding: host.binding.clone(),
            result: host.state.result_id,
            product,
            goal: VaporGoal {
                outlet,
                target_mol_s,
            },
            bounds_w,
            original_duty_w,
        })
    }
}

#[derive(Debug)]
pub struct CheckedVapor {
    inputs: CheckedInputs,
    history: String,
    binding: Binding,
    result: Option<ResultId>,
    product: HeaterOutlet,
    goal: VaporGoal,
    bounds_w: (f64, f64),
    original_duty_w: f64,
}

impl CheckedVapor {
    pub fn goal(&self) -> &VaporGoal {
        &self.goal
    }
    pub fn product(&self) -> &HeaterOutlet {
        &self.product
    }
    pub fn bounds_w(&self) -> (f64, f64) {
        self.bounds_w
    }
    pub fn original_duty_w(&self) -> f64 {
        self.original_duty_w
    }

    pub fn recheck(&self, task: &VaporTask, owner: &Workbench) -> Result<(), HeaterIssue> {
        if !self.same_task(task) {
            return Err(HeaterIssue::Changed);
        }
        self.recheck_live(owner)
    }

    pub(crate) fn same_task(&self, task: &VaporTask) -> bool {
        self.inputs.same_task(task)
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
