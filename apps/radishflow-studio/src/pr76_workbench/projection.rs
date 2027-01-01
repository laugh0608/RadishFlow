//! Read-only PR76 workbench projections. Only a feed outlet carries formal
//! stream inputs. Other stream templates must never appear as solved values.
use crate::{
    modeling_specifications::SpecificationTarget,
    pr76_edit_session::{Failure, State},
    pr76_review::Pr76RunFailure,
};
use rf_flowsheet::specifications::{FeedInputField, effective_feed_input};
use rf_model::{Composition, MaterialStreamState};
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome;
use rf_types::{PhaseLabel, PortDirection, PortKind, RfError};
use rf_ui::{WorkspaceState, flow_plan::FlowPlanConfiguration};
use serde::Serialize;
use std::collections::BTreeMap;

mod sample;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphView {
    pub document_id: String,
    pub revision: u64,
    pub property_package_id: Option<String>,
    pub components: Vec<ComponentView>,
    pub units: Vec<UnitView>,
    pub streams: Vec<StreamView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentView {
    pub id: String,
    pub name: String,
    pub formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitView {
    pub id: String,
    pub tag: String,
    pub name: String,
    pub kind: String,
    pub ports: Vec<PortView>,
    pub outlet_temperature_k: Option<f64>,
    pub outlet_pressure_pa: Option<f64>,
    pub heat_duty_w: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortView {
    pub name: String,
    pub direction: PortDirection,
    pub kind: PortKind,
    pub stream_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamView {
    pub id: String,
    pub tag: String,
    pub name: String,
    pub feed: Option<FeedView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedView {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub total_molar_flow_mol_s: f64,
    pub overall_mole_fractions: BTreeMap<String, f64>,
}

fn fractions(values: &Composition) -> BTreeMap<String, f64> {
    values.iter().map(|(id, &x)| (id.to_string(), x)).collect()
}

// Tags belong to the fixed v17 sample. All actions and joins use actual IDs.
fn tag(document: &str, id: &str) -> String {
    if document != "doc-pr76-acyclic" {
        return id.to_owned();
    }
    match id {
        "u-feed" => "F-101",
        "u-heater" => "E-101",
        "u-valve" => "VLV-101",
        "u-flash" => "V-101",
        "s-feed" => "S-01",
        "s-heated" => "S-02",
        "s-throttled" => "S-03",
        "s-vap" => "S-04",
        "s-liq" => "S-05",
        _ => id,
    }
    .to_owned()
}

pub(super) fn graph(w: &WorkspaceState) -> GraphView {
    let flow = &w.document.flowsheet;
    let document_id = w.document.metadata.document_id.as_str();
    let duties = match w.flow_plan.current() {
        FlowPlanConfiguration::Pr76 { heat_duties_w } => Some(heat_duties_w),
        _ => None,
    };
    let components = flow
        .components
        .values()
        .map(|c| ComponentView {
            id: c.id.to_string(),
            name: c.name.clone(),
            formula: c.formula.clone(),
        })
        .collect();
    let mut feeds = BTreeMap::new();
    let units = flow
        .units
        .values()
        .map(|unit| {
            let source = (unit.kind == "feed" && unit.material_outlets().count() == 1)
                .then_some(&unit.parameters);
            for id in unit.material_outlets().filter_map(|p| p.stream_id.as_ref()) {
                // A second producer makes the source ambiguous in any iteration order.
                feeds.entry(id).and_modify(|v| *v = None).or_insert(source);
            }
            UnitView {
                id: unit.id.to_string(),
                tag: unit.id.to_string(),
                name: unit.name.clone(),
                kind: unit.kind.clone(),
                ports: unit
                    .ports
                    .iter()
                    .map(|p| PortView {
                        name: p.name.clone(),
                        direction: p.direction,
                        kind: p.kind,
                        stream_id: p.stream_id.as_ref().map(ToString::to_string),
                    })
                    .collect(),
                outlet_temperature_k: unit.parameters.outlet_temperature_k,
                outlet_pressure_pa: unit.parameters.outlet_pressure_pa,
                heat_duty_w: duties.and_then(|map| map.get(&unit.id)).copied(),
            }
        })
        .collect();
    let streams = flow
        .streams
        .values()
        .map(|s| StreamView {
            id: s.id.to_string(),
            tag: s.id.to_string(),
            name: s.name.clone(),
            // Newly wired streams have constructor values but no applied feed.
            // Never infer confirmation by comparing temperature or flow to defaults.
            feed: feeds
                .get(&s.id)
                .copied()
                .flatten()
                .filter(|_| !flow.components.is_empty() || !s.overall_mole_fractions.is_empty())
                .map(|params| {
                    let value = |field| effective_feed_input(params, s, field).value;
                    FeedView {
                        temperature_k: value(FeedInputField::Temperature),
                        pressure_pa: value(FeedInputField::Pressure),
                        total_molar_flow_mol_s: value(FeedInputField::MolarFlow),
                        overall_mole_fractions: fractions(&s.overall_mole_fractions),
                    }
                }),
        })
        .collect();
    let mut view = GraphView {
        document_id: document_id.to_owned(),
        revision: w.document.revision,
        property_package_id: flow.property_package_id().map(str::to_owned),
        components,
        units,
        streams,
    };
    if view.is_sample() {
        for u in &mut view.units {
            u.tag = tag(document_id, &u.id);
        }
        for s in &mut view.streams {
            s.tag = tag(document_id, &s.id);
        }
    }
    view.streams.sort_by(|a, b| a.tag.cmp(&b.tag));
    view
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultsView {
    pub streams: Vec<StreamResult>,
    pub steps: Vec<StepView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamResult {
    pub id: String,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub total_molar_flow_mol_s: f64,
    pub overall_mole_fractions: BTreeMap<String, f64>,
    pub overall_molar_enthalpy_j_per_mol: Option<f64>,
    pub phases: Vec<PhaseView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseView {
    pub label: PhaseLabel,
    pub phase_fraction: f64,
    pub mole_fractions: BTreeMap<String, f64>,
    pub molar_enthalpy_j_per_mol: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub index: usize,
    pub unit_id: String,
    pub consumed_stream_ids: Vec<String>,
    pub produced_stream_ids: Vec<String>,
    pub energy_balance: Option<EnergyBalanceView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnergyBalanceView {
    pub inlet_enthalpy_flow_w: f64,
    pub outlet_enthalpy_flow_w: f64,
    pub heat_duty_w: f64,
    pub residual_w: f64,
    pub residual_scale_w: f64,
    pub scaled_residual: f64,
}

fn stream_result(s: &MaterialStreamState) -> StreamResult {
    StreamResult {
        id: s.id.to_string(),
        temperature_k: s.temperature_k,
        pressure_pa: s.pressure_pa,
        total_molar_flow_mol_s: s.total_molar_flow_mol_s,
        overall_mole_fractions: fractions(&s.overall_mole_fractions),
        overall_molar_enthalpy_j_per_mol: s
            .phases
            .iter()
            .find(|p| p.label == PhaseLabel::Overall)
            .and_then(|p| p.molar_enthalpy_j_per_mol),
        phases: s
            .phases
            .iter()
            .map(|p| PhaseView {
                label: p.label,
                phase_fraction: p.phase_fraction,
                mole_fractions: fractions(&p.mole_fractions),
                molar_enthalpy_j_per_mol: p.molar_enthalpy_j_per_mol,
            })
            .collect(),
    }
}

pub(super) fn results(state: &State) -> Option<ResultsView> {
    state.result_id?;
    let Pr76FlowExecutionOutcome::Acyclic(snapshot) = state.result.as_ref()? else {
        return None;
    };
    let ids = |streams: &[MaterialStreamState]| streams.iter().map(|s| s.id.to_string()).collect();
    Some(ResultsView {
        streams: snapshot.streams.values().map(stream_result).collect(),
        steps: snapshot
            .steps
            .iter()
            .map(|step| StepView {
                index: step.index,
                unit_id: step.unit_id.to_string(),
                consumed_stream_ids: ids(&step.consumed_streams),
                produced_stream_ids: ids(&step.produced_streams),
                energy_balance: step.energy_balance.map(|b| EnergyBalanceView {
                    inlet_enthalpy_flow_w: b.inlet_enthalpy_flow_w,
                    outlet_enthalpy_flow_w: b.outlet_enthalpy_flow_w,
                    heat_duty_w: b.heat_duty_w,
                    residual_w: b.residual_w,
                    residual_scale_w: b.residual_scale_w,
                    scaled_residual: b.scaled_residual,
                }),
            })
            .collect(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub unit_ids: Vec<String>,
    pub stream_ids: Vec<String>,
    pub component_ids: Vec<String>,
}

impl Diagnostic {
    pub(super) fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            unit_ids: vec![],
            stream_ids: vec![],
            component_ids: vec![],
        }
    }

    /// For model and solver errors only. File errors have a separate boundary.
    pub(super) fn input(error: RfError) -> Self {
        Self::model(&error)
    }

    fn model(error: &RfError) -> Self {
        let ctx = error.context();
        Self {
            code: ctx
                .diagnostic_code()
                .unwrap_or(error.code().as_str())
                .to_owned(),
            message: error.message().to_owned(),
            unit_ids: ctx
                .related_unit_ids()
                .iter()
                .map(ToString::to_string)
                .collect(),
            stream_ids: ctx
                .related_stream_ids()
                .iter()
                .map(ToString::to_string)
                .collect(),
            component_ids: ctx
                .related_component_ids()
                .iter()
                .map(ToString::to_string)
                .collect(),
        }
    }
}

pub(super) fn issue(state: &State) -> Option<Diagnostic> {
    if let Some(failure) = &state.failure {
        return Some(match failure {
            Failure::Run(Pr76RunFailure::Solve(error)) => Diagnostic::model(error.error()),
            Failure::Run(Pr76RunFailure::MissingEnthalpy(error)) => Diagnostic::model(error),
            Failure::Run(Pr76RunFailure::Package(error)) => Diagnostic::new(
                error.kind.diagnostic_code(),
                "无法使用当前物性包，请重新确认。",
            ),
            Failure::Worker(_) => {
                Diagnostic::new("studio.pr76.worker_failed", "计算任务异常结束。")
            }
        });
    }
    let issue = state.issue.as_ref()?;
    let code = if issue.basis {
        "studio.pr76.basis_required"
    } else if issue.blocking {
        "studio.pr76.input_blocked"
    } else {
        "studio.pr76.input_incomplete"
    };
    let mut diagnostic = Diagnostic::new(code, &issue.zh);
    if let Some(id) = &issue.unit {
        diagnostic.unit_ids.push(id.to_string());
    }
    if let Some(SpecificationTarget::Stream(id)) = issue.connection.as_deref() {
        diagnostic.stream_ids.push(id.to_string());
    }
    Some(diagnostic)
}
