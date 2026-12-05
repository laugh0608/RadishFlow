//! Single-run engineering table in SI, captured from qualified Studio results.
use crate::studio_gui_shell::csv::csv_cell;
use rf_model::{Flowsheet, MaterialStreamState};
use rf_solver::{
    UnitEnergyBalance,
    flow_plan::SinglePhaseRecycleConfiguration,
    partitioned::EvaluationPhase,
    single_phase_recycle::{SinglePhaseRecycleResult, single_phase_enthalpy_flow_w},
};
use rf_types::{ComponentId, RfError, RfResult};
use rf_ui::{
    FlowResultRecord, WorkspaceState, flow_plan::FlowPlanConfiguration,
    result_query::FlowResultView,
};
use std::{collections::BTreeMap, fmt::Display};

pub(super) fn encode(workspace: &WorkspaceState) -> RfResult<String> {
    let (
        FlowResultView::Current {
            snapshot: FlowResultRecord::SinglePhaseRecycle(snapshot),
            origin,
        },
        FlowPlanConfiguration::SinglePhaseRecycle(plan),
    ) = (workspace.flow_result(), workspace.flow_plan.current())
    else {
        return Err(RfError::invalid_input(
            "expected a current single-vapor recycle result",
        ));
    };
    let mut csv = String::from("section,object_id,component_id,field,unit,value,text\r\n");
    let mut run = Section::new(&mut csv, "run", "");
    run.text("snapshot_id", snapshot.common.id.as_str());
    run.number("snapshot_sequence", "", snapshot.common.sequence);
    for (field, value) in radishflow_studio::flow_origin_lines(Some(origin)) {
        run.text(&field, &value);
    }

    let graph = &workspace.document.flowsheet;
    append_conditions(&mut csv, graph, plan);
    let mut products = MaterialTotal::default();
    for connection in rf_flowsheet::validate_connections(graph)? {
        let id = &connection.stream_id;
        let state = snapshot.result.streams.get(id).ok_or_else(|| {
            RfError::invalid_input("missing accepted stream result")
                .with_related_stream_id(id.clone())
        })?;
        let mut stream = Section::new(&mut csv, "stream", id.as_str());
        stream.text("source_unit", connection.source.unit_id.as_str());
        stream.text("source_port", &connection.source.port_name);
        if let Some(sink) = connection.sink {
            stream.text("sink_unit", sink.unit_id.as_str());
            stream.text("sink_port", &sink.port_name);
        } else {
            stream.text("boundary", "external_product");
            products.add(state);
        }
        stream.number("temperature", "K", state.temperature_k);
        stream.number("pressure", "Pa", state.pressure_pa);
        stream.number("molar_flow", "mol/s", state.total_molar_flow_mol_s);
        stream.number("enthalpy_flow", "W", single_phase_enthalpy_flow_w(state)?);
        for (component, fraction) in &state.overall_mole_fractions {
            stream.component(component, "mole_fraction", "mol/mol", *fraction);
        }
    }

    let mut feeds = MaterialTotal::default();
    for step in &snapshot.result.final_units {
        let id = step.unit_id.as_str();
        let mut material = Section::new(&mut csv, "unit_material", id);
        let mut outlet = MaterialTotal::default();
        for state in &step.produced_streams {
            outlet.add(state);
        }
        if step.consumed_streams.is_empty() {
            material.number("external_feed", "mol/s", outlet.flow);
            for state in &step.produced_streams {
                feeds.add(state);
            }
        } else {
            let mut inlet = MaterialTotal::default();
            // The recycle Mixer consumes the assumed tear state in the final evaluation.
            for state in &step.consumed_streams {
                inlet.add(state);
            }
            material.balance(&inlet, &outlet, graph);
        }
        if let Some(balance) = &step.energy_balance {
            Section::new(&mut csv, "unit_energy", id).energy(balance);
        }
    }
    Section::new(&mut csv, "overall_material", "").balance(&feeds, &products, graph);
    Section::new(&mut csv, "overall_energy", "").energy(&snapshot.result.overall_energy_balance);
    append_tear(&mut csv, &snapshot.result)?;
    Ok(csv)
}

fn append_conditions(csv: &mut String, graph: &Flowsheet, plan: &SinglePhaseRecycleConfiguration) {
    let model = &plan.properties.model;
    let range = model.temperature_range_k();
    let mut basis = Section::new(csv, "conditions", "");
    basis.number("pressure", "Pa", model.pressure_pa());
    basis.number("min_temperature", "K", range.start());
    basis.number("max_temperature", "K", range.end());
    basis.number(
        "reference_temperature",
        "K",
        rf_thermo::SensibleEnthalpyModel::REFERENCE_TEMPERATURE_K,
    );
    for (id, cp) in model.heat_capacities_j_per_mol_k() {
        basis.component(id, "vapor_heat_capacity", "J/(mol K)", *cp);
    }
    for unit in graph.units.values() {
        let mut spec = Section::new(csv, "unit_specification", unit.id.as_str());
        if let Some(value) = unit.parameters.outlet_a_split_fraction {
            spec.number("outlet_a_split_fraction", "mol/mol", value);
        }
        if let Some(value) = unit.parameters.outlet_temperature_k {
            spec.number("outlet_temperature", "K", value);
        }
        if let Some(value) = plan.properties.heat_duties_w.get(&unit.id) {
            spec.number("specified_heat_duty", "W", value);
        }
    }
    let mut tear = Section::new(csv, "tear_input", plan.recycle.tear.stream_id.as_str());
    tear.number(
        "max_iteration_evaluations",
        "",
        plan.recycle.max_iteration_evaluations,
    );
    if let Some(state) = &plan.recycle.initial_state {
        tear.text("initialization", "component_flows_and_enthalpy");
        tear.number("initial_enthalpy_flow", "W", state.enthalpy_flow_w);
        for (id, flow) in &state.component_flows_mol_s {
            tear.component(id, "initial_component_flow", "mol/s", *flow);
        }
    } else {
        tear.text("initialization", "zero_flows_and_enthalpy");
    }
}

fn append_tear(csv: &mut String, result: &SinglePhaseRecycleResult) -> RfResult<()> {
    let verification = &result.verification;
    let id = result.tear.stream_id.as_str();
    for (section, state) in [
        ("tear_assumed", &verification.assumed),
        ("tear_returned", &verification.returned),
    ] {
        let mut row = Section::new(csv, section, id);
        row.number("molar_flow", "mol/s", state.total_molar_flow_mol_s);
        row.number("enthalpy_flow", "W", single_phase_enthalpy_flow_w(state)?);
    }
    let mut tear = Section::new(csv, "tear_verification", id);
    let residual = &verification.residual;
    let iterations = result
        .trace
        .iter()
        .filter(|r| r.material.phase == EvaluationPhase::Iteration)
        .count();
    tear.number("iteration_evaluations", "", iterations);
    tear.number("verification_evaluation", "", residual.material.evaluation);
    for (component, value) in &verification.component_residuals_mol_s {
        tear.component(component, "returned_minus_assumed", "mol/s", *value);
    }
    tear.number(
        "max_component_residual",
        "mol/s",
        residual.material.max_absolute_mol_s,
    );
    tear.number("component_scale", "mol/s", result.component_scale_mol_s);
    tear.number(
        "max_scaled_component_residual",
        "1",
        residual.material.max_scaled,
    );
    tear.number(
        "enthalpy_flow_residual",
        "W",
        residual.enthalpy_flow_residual_w,
    );
    tear.number("enthalpy_scale", "W", result.tear_enthalpy_scale_w);
    tear.number(
        "scaled_enthalpy_flow_residual",
        "1",
        residual.scaled_enthalpy_flow_residual,
    );
    Ok(())
}

#[derive(Default)]
struct MaterialTotal {
    flow: f64,
    components: BTreeMap<ComponentId, f64>,
}

impl MaterialTotal {
    fn add(&mut self, state: &MaterialStreamState) {
        self.flow += state.total_molar_flow_mol_s;
        for (component, fraction) in &state.overall_mole_fractions {
            *self.components.entry(component.clone()).or_default() +=
                state.total_molar_flow_mol_s * fraction;
        }
    }
}

struct Section<'a> {
    csv: &'a mut String,
    name: &'static str,
    object: &'a str,
}

impl<'a> Section<'a> {
    fn new(csv: &'a mut String, name: &'static str, object: &'a str) -> Self {
        Self { csv, name, object }
    }

    fn text(&mut self, field: &str, text: &str) {
        self.row("", field, "", "", text);
    }

    fn number(&mut self, field: &str, unit: &str, value: impl Display) {
        self.row("", field, unit, &value.to_string(), "");
    }

    fn component(&mut self, component: &ComponentId, field: &str, unit: &str, value: f64) {
        self.row(component.as_str(), field, unit, &value.to_string(), "");
    }

    fn row(&mut self, component: &str, field: &str, unit: &str, value: &str, text: &str) {
        for cell in [self.name, self.object, component, field, unit] {
            self.csv.push_str(&csv_cell(cell, true));
            self.csv.push(',');
        }
        self.csv.push_str(value);
        self.csv.push(',');
        self.csv.push_str(&csv_cell(text, true));
        self.csv.push_str("\r\n");
    }

    fn balance(&mut self, inlet: &MaterialTotal, outlet: &MaterialTotal, graph: &Flowsheet) {
        self.number("inlet_flow", "mol/s", inlet.flow);
        self.number("outlet_flow", "mol/s", outlet.flow);
        self.number("outlet_minus_inlet", "mol/s", outlet.flow - inlet.flow);
        for component in graph.components.keys() {
            let input = inlet.components.get(component).copied().unwrap_or_default();
            let output = outlet
                .components
                .get(component)
                .copied()
                .unwrap_or_default();
            self.component(component, "outlet_minus_inlet", "mol/s", output - input);
        }
    }

    fn energy(&mut self, balance: &UnitEnergyBalance) {
        self.number("inlet_enthalpy_flow", "W", balance.inlet_enthalpy_flow_w);
        self.number("outlet_enthalpy_flow", "W", balance.outlet_enthalpy_flow_w);
        self.number("heat_duty", "W", balance.heat_duty_w);
        self.number("residual", "W", balance.residual_w);
        self.number("residual_scale", "W", balance.residual_scale_w);
        self.number("scaled_residual", "1", balance.scaled_residual);
    }
}
