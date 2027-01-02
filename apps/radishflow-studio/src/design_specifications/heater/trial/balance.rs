//! Reconstruct each balance from the streams of this pass, including other
//! branches. An energy summary on its own cannot authorize a candidate.
use super::super::HeaterOutlet;
use rf_model::{Composition, Flowsheet, MaterialStreamState as Stream, UnitNode};
use rf_solver::{
    SolveDiagnosticSeverity, SolveSnapshot, SolveStatus, UnitEnergyBalance, UnitSolveStep,
};
use rf_types::{ComponentId, PhaseLabel, PortDirection, PortKind, StreamId, UnitId};
use rf_ui::pr76_feed::FeedInput;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

const COMPONENT_MOL_S: f64 = 1e-10;
pub(super) const ENERGY_W: f64 = 1e-6;
const SCALED: f64 = 1e-10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassEvidence {
    pub temperature_k: f64,
    pub duty_w: f64,
    pub inlet_enthalpy_flow_w: f64,
    pub outlet_enthalpy_flow_w: f64,
    pub max_component_residual_mol_s: f64,
    pub max_energy_residual_w: f64,
    pub max_scaled_residual: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EvidenceError {
    Snapshot,
    Step(UnitId),
    Stream(StreamId),
    Specification(UnitId),
    Product,
    Component {
        unit: Option<UnitId>,
        component: ComponentId,
    },
    Energy {
        unit: Option<UnitId>,
    },
}

fn composition_valid(flow: &Flowsheet, z: &Composition) -> bool {
    z.keys().eq(flow.components.keys())
        && z.values().all(|x| (0.0..=1.0).contains(x))
        && (z.values().sum::<f64>() - 1.).abs() <= SCALED
}

// PR76 leaves an absent flash product at zero flow with no phase readings.
// Never assign a missing overall enthalpy to a positive-flow stream.
fn watts(flow: &Flowsheet, s: &Stream) -> Option<f64> {
    let rate = s.total_molar_flow_mol_s;
    if !s.temperature_k.is_finite()
        || s.temperature_k <= 0.
        || !s.pressure_pa.is_finite()
        || s.pressure_pa <= 0.
        || !rate.is_finite()
        || rate < 0.
        || !composition_valid(flow, &s.overall_mole_fractions)
    {
        return None;
    }
    if rate == 0. {
        return s.phases.is_empty().then_some(0.);
    }
    let mut h = None;
    let mut labels = BTreeSet::new();
    let mut sum = 0.;
    let mut phase_h = 0.;
    for p in &s.phases {
        let value = p.molar_enthalpy_j_per_mol.filter(|v| v.is_finite())?;
        if !labels.insert(p.label.as_str())
            || !composition_valid(flow, &p.mole_fractions)
            || !(0.0..=1.0).contains(&p.phase_fraction)
        {
            return None;
        }
        if p.label == PhaseLabel::Overall {
            if p.phase_fraction != 1. || p.mole_fractions != s.overall_mole_fractions {
                return None;
            }
            h = Some(value);
        } else {
            sum += p.phase_fraction;
            phase_h += p.phase_fraction * value;
        }
    }
    let result = rate * h?;
    if (sum - 1.).abs() > SCALED
        || !result.is_finite()
        || (rate * phase_h - result).abs() > ENERGY_W
    {
        return None;
    }
    for (id, z) in &s.overall_mole_fractions {
        let split = s
            .phases
            .iter()
            .filter(|p| p.label != PhaseLabel::Overall)
            .map(|p| p.phase_fraction * p.mole_fractions[id])
            .sum::<f64>();
        if (split - z).abs() > SCALED {
            return None;
        }
    }
    Some(result)
}

#[derive(Default)]
struct Totals {
    components: Composition,
    enthalpy_w: f64,
    absolute_w: f64,
}

impl Totals {
    fn add(&mut self, stream: &Stream, enthalpy_w: f64) {
        self.enthalpy_w += enthalpy_w;
        self.absolute_w += enthalpy_w.abs();
        for (id, fraction) in &stream.overall_mole_fractions {
            *self.components.entry(id.clone()).or_default() +=
                fraction * stream.total_molar_flow_mol_s;
        }
    }
}

#[derive(Default)]
struct Residuals {
    component: f64,
    energy: f64,
    scaled: f64,
}

impl Residuals {
    fn check(
        &mut self,
        unit: Option<&UnitId>,
        inlet: &Totals,
        outlet: &Totals,
        duty: f64,
        absolute_duty: f64,
    ) -> Result<UnitEnergyBalance, EvidenceError> {
        for (id, incoming) in &inlet.components {
            let residual = outlet.components.get(id).copied().unwrap_or_default() - incoming;
            if !residual.is_finite() || residual.abs() > COMPONENT_MOL_S {
                return Err(EvidenceError::Component {
                    unit: unit.cloned(),
                    component: id.clone(),
                });
            }
            self.component = self.component.max(residual.abs());
        }
        let residual_w = (outlet.enthalpy_w - inlet.enthalpy_w) - duty;
        let residual_scale_w = (inlet.absolute_w + outlet.absolute_w + absolute_duty).max(1.);
        let scaled_residual = residual_w / residual_scale_w;
        if !residual_w.is_finite()
            || !residual_scale_w.is_finite()
            || residual_w.abs() > ENERGY_W
            || scaled_residual.abs() > SCALED
        {
            return Err(EvidenceError::Energy {
                unit: unit.cloned(),
            });
        }
        self.energy = self.energy.max(residual_w.abs());
        self.scaled = self.scaled.max(scaled_residual.abs());
        Ok(UnitEnergyBalance {
            inlet_enthalpy_flow_w: inlet.enthalpy_w,
            outlet_enthalpy_flow_w: outlet.enthalpy_w,
            heat_duty_w: duty,
            residual_w,
            residual_scale_w,
            scaled_residual,
        })
    }
}

fn ports_match(unit: &UnitNode, step: &UnitSolveStep, snapshot: &SolveSnapshot) -> bool {
    let ports = unit.ports.iter().filter(|p| p.kind == PortKind::Material);
    if ports.clone().count() != step.consumed_streams.len() + step.produced_streams.len() {
        return false;
    }
    for port in ports {
        let Some(id) = &port.stream_id else {
            return false;
        };
        let streams = match port.direction {
            PortDirection::Inlet => &step.consumed_streams,
            PortDirection::Outlet => &step.produced_streams,
        };
        let Some(s) = streams.iter().find(|s| s.id == *id) else {
            return false;
        };
        if snapshot.stream(id) != Some(s) {
            return false;
        }
        if unit.kind == "splitter" && port.direction == PortDirection::Outlet {
            let ([input], Some(a)) = (
                step.consumed_streams.as_slice(),
                unit.parameters.outlet_a_split_fraction,
            ) else {
                return false;
            };
            let fraction = match port.name.as_str() {
                "outlet_a" => a,
                "outlet_b" => 1. - a,
                _ => return false,
            };
            if s.total_molar_flow_mol_s != input.total_molar_flow_mol_s * fraction
                || s.temperature_k != input.temperature_k
                || s.overall_mole_fractions != input.overall_mole_fractions
            {
                return false;
            }
        }
        if unit.kind == "flash_drum"
            && port.direction == PortDirection::Outlet
            && s.total_molar_flow_mol_s > 0.
            && !s
                .phases
                .iter()
                .any(|p| p.label.as_str() == port.name && p.phase_fraction == 1.)
        {
            return false;
        }
    }
    true
}

fn feed_matches(flow: &Flowsheet, id: &UnitId, stream: &Stream) -> bool {
    let Ok(feed) = FeedInput::read(flow, id) else {
        return false;
    };
    let sum = feed.fractions.values().sum::<f64>();
    stream.temperature_k == feed.temperature_k
        && stream.pressure_pa == feed.pressure_pa
        && stream.total_molar_flow_mol_s == feed.molar_flow_mol_s
        && feed
            .fractions
            .keys()
            .eq(stream.overall_mole_fractions.keys())
        && feed
            .fractions
            .iter()
            .all(|(id, x)| stream.overall_mole_fractions[id] == x / sum)
}

fn duty(
    unit: &UnitNode,
    planned: Option<f64>,
    step: &UnitSolveStep,
    change_w: f64,
) -> Result<f64, EvidenceError> {
    let invalid = || EvidenceError::Specification(unit.id.clone());
    let pressure_limit = match (unit.kind.as_str(), step.consumed_streams.as_slice()) {
        ("mixer", [a, b]) => a.pressure_pa.min(b.pressure_pa),
        (_, [input]) => input.pressure_pa,
        _ => return Err(invalid()),
    };
    let pressure = unit.parameters.outlet_pressure_pa.unwrap_or(pressure_limit);
    let temperature = unit.parameters.outlet_temperature_k;
    if step
        .produced_streams
        .iter()
        .any(|s| s.pressure_pa != pressure || temperature.is_some_and(|t| t != s.temperature_k))
    {
        return Err(invalid());
    }
    match (unit.kind.as_str(), temperature, planned) {
        ("heater" | "cooler", None, Some(q)) if q.is_finite() => Ok(q),
        ("heater" | "cooler" | "flash_drum", Some(_), None) => Ok(change_w),
        ("mixer" | "splitter" | "valve" | "flash_drum", None, None) => Ok(0.),
        _ => Err(invalid()),
    }
}

pub(crate) fn verify(
    flow: &Flowsheet,
    duties: &BTreeMap<UnitId, f64>,
    product: &HeaterOutlet,
    snapshot: &SolveSnapshot,
) -> Result<PassEvidence, EvidenceError> {
    let order = rf_solver::sequential_execution_order(flow).map_err(|_| EvidenceError::Snapshot)?;
    if snapshot.status != SolveStatus::Converged
        || snapshot.summary.highest_severity == SolveDiagnosticSeverity::Error
        || snapshot
            .diagnostics
            .iter()
            .any(|d| d.severity == SolveDiagnosticSeverity::Error)
        || snapshot.steps.len() != order.len()
        || !snapshot.streams.keys().eq(flow.streams.keys())
        || !duties.keys().all(|id| {
            flow.units
                .get(id)
                .is_some_and(|unit| matches!(unit.kind.as_str(), "heater" | "cooler"))
        })
    {
        return Err(EvidenceError::Snapshot);
    }
    let mut rates = BTreeMap::new();
    for (id, stream) in &snapshot.streams {
        let h = watts(flow, stream)
            .filter(|_| stream.id == *id)
            .ok_or_else(|| EvidenceError::Stream(id.clone()))?;
        rates.insert(id, h);
    }
    let mut fresh = Totals::default();
    let mut products = Totals::default();
    let mut consumed = BTreeSet::new();
    let mut heat = 0.;
    let mut absolute_heat = 0.;
    let mut residuals = Residuals::default();
    let mut target = None;
    for (index, (id, step)) in order.iter().zip(&snapshot.steps).enumerate() {
        let unit = &flow.units[id];
        if step.index != index
            || step.unit_id != *id
            || step.unit_kind != unit.kind
            || !ports_match(unit, step, snapshot)
        {
            return Err(EvidenceError::Step(id.clone()));
        }
        let mut inlet = Totals::default();
        let mut outlet = Totals::default();
        for s in &step.consumed_streams {
            consumed.insert(&s.id);
            inlet.add(s, rates[&s.id]);
        }
        for s in &step.produced_streams {
            let h = rates[&s.id];
            outlet.add(s, h);
            if unit.kind == "feed" {
                if step.energy_balance.is_some() || !feed_matches(flow, id, s) {
                    return Err(EvidenceError::Specification(id.clone()));
                }
                fresh.add(s, h);
            }
        }
        if unit.kind == "feed" {
            continue;
        }
        let q = duty(
            unit,
            duties.get(id).copied(),
            step,
            outlet.enthalpy_w - inlet.enthalpy_w,
        )?;
        let balance = residuals.check(Some(id), &inlet, &outlet, q, q.abs())?;
        if step.energy_balance != Some(balance) {
            return Err(EvidenceError::Energy {
                unit: Some(id.clone()),
            });
        }
        heat += q;
        absolute_heat += q.abs();
        if product.unit == *id {
            let [s] = step.produced_streams.as_slice() else {
                return Err(EvidenceError::Product);
            };
            if unit.kind != "heater"
                || product.port != "outlet"
                || s.id != product.stream
                || s.total_molar_flow_mol_s <= 0.
            {
                return Err(EvidenceError::Product);
            }
            target = Some((s.temperature_k, balance));
        }
    }
    for (id, s) in &snapshot.streams {
        if !consumed.contains(id) {
            products.add(s, rates[id]);
        }
    }
    residuals.check(None, &fresh, &products, heat, absolute_heat)?;
    let (temperature_k, balance) = target.ok_or(EvidenceError::Product)?;
    Ok(PassEvidence {
        temperature_k,
        duty_w: balance.heat_duty_w,
        inlet_enthalpy_flow_w: balance.inlet_enthalpy_flow_w,
        outlet_enthalpy_flow_w: balance.outlet_enthalpy_flow_w,
        max_component_residual_mol_s: residuals.component,
        max_energy_residual_w: residuals.energy,
        max_scaled_residual: residuals.scaled,
    })
}
