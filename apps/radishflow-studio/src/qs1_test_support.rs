//! Representative QS1 flow assembled exclusively through formal shared actions.
use crate::{
    flow_actions::*,
    flow_plan_actions::execute_flow_plan_action,
    modeling_actions::{MaterialConnectionTarget, MaterialPortTarget},
};
use rf_solver::partitioned::*;
use rf_types::{DiagnosticPortTarget, UnitId};
use rf_ui::{
    AppState, BuiltinUnitKind, DocumentMetadata, FlowsheetDocument, flow_plan::*,
    variable_browser::*,
};
use std::time::UNIX_EPOCH;
pub(crate) fn action(app: &mut AppState, action: FlowAction) -> FlowActionReceipt {
    execute_flow_action(
        app,
        FlowEditAccess::Editable,
        &FlowActionRequest {
            expected: FlowEditContext::capture(&app.workspace),
            action,
        },
        UNIX_EPOCH,
    )
    .unwrap()
}
pub(crate) fn write(app: &mut AppState, object: ObjectId, field: VariableField, value: f64) {
    action(
        app,
        FlowAction::Write {
            variable: VariableId {
                document: app.workspace.document.metadata.document_id.clone(),
                object,
                section: VariableSection::Inputs,
                field,
            },
            value: VariableValue::Number(value),
        },
    );
}
pub(crate) fn select(app: &mut AppState, plan: FlowPlanConfiguration) {
    let expected = FlowPlanEditContext::capture(&app.workspace);
    execute_flow_plan_action(
        app,
        FlowEditAccess::Editable,
        &expected,
        FlowPlanCommand::Apply(plan),
    )
    .unwrap();
}
pub(crate) fn recycle_case(alpha: f64) -> AppState {
    let mut app = recycle_units();
    connect_recycle_loop(&mut app);
    action(
        &mut app,
        exact_connection("s-product", ("heater-1", "outlet"), None),
    );
    specify_recycle_units(&mut app, alpha);
    specify_fresh_feeds(&mut app);
    apply_fixed_tp_recycle_plan(&mut app);
    app
}

pub(crate) fn recycle_units() -> AppState {
    let mut flow = rf_model::Flowsheet::new("Fixed-T/P binary recycle");
    flow.set_property_package_id(Some(
        crate::test_support::OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID.into(),
    ))
    .unwrap();
    for (id, name) in crate::test_support::OFFICIAL_BINARY_HYDROCARBON_COMPONENT_SPECS {
        flow.insert_component(rf_model::Component::new(id, name))
            .unwrap();
    }
    let mut app = AppState::new(FlowsheetDocument::new(
        flow,
        DocumentMetadata::new("qs1-recycle", "QS1 binary recycle", UNIX_EPOCH),
    ));
    for kind in [
        BuiltinUnitKind::Feed,
        BuiltinUnitKind::Feed,
        BuiltinUnitKind::Mixer,
        BuiltinUnitKind::Mixer,
        BuiltinUnitKind::Splitter,
        BuiltinUnitKind::Heater,
    ] {
        action(&mut app, FlowAction::CreateUnit(kind));
    }
    app
}

pub(crate) fn exact_connection(
    stream: &str,
    source: (&str, &str),
    sink: Option<(&str, &str)>,
) -> FlowAction {
    let endpoint = |(unit, port): (&str, &str)| MaterialPortTarget {
        unit_id: unit.into(),
        port: port.into(),
    };
    FlowAction::ConnectExact(MaterialConnectionTarget {
        stream_id: stream.into(),
        source: endpoint(source),
        sink: sink.map(endpoint),
    })
}

pub(crate) fn connect_recycle_loop(app: &mut AppState) {
    for connection in recycle_connections() {
        action(app, connection);
    }
}

pub(crate) fn recycle_connections() -> [FlowAction; 6] {
    [
        ("s-fa", ("feed-1", "outlet"), ("mixer-1", "inlet_a")),
        ("s-fb", ("feed-2", "outlet"), ("mixer-1", "inlet_b")),
        ("s-fresh", ("mixer-1", "outlet"), ("mixer-2", "inlet_a")),
        (
            "s-circulation",
            ("mixer-2", "outlet"),
            ("splitter-1", "inlet"),
        ),
        (
            "s-recycle",
            ("splitter-1", "outlet_a"),
            ("mixer-2", "inlet_b"),
        ),
        ("s-bleed", ("splitter-1", "outlet_b"), ("heater-1", "inlet")),
    ]
    .map(|(stream, source, sink)| exact_connection(stream, source, Some(sink)))
}

pub(crate) fn specify_recycle_units(app: &mut AppState, alpha: f64) {
    for id in ["feed-1", "feed-2", "heater-1"] {
        write(
            app,
            ObjectId::Unit(id.into()),
            VariableField::OutletTemperature,
            300.0,
        );
    }
    for id in ["feed-1", "feed-2", "mixer-1", "mixer-2", "heater-1"] {
        write(
            app,
            ObjectId::Unit(id.into()),
            VariableField::OutletPressure,
            650000.0,
        );
    }
    write(
        app,
        ObjectId::Unit(UnitId::new("splitter-1")),
        VariableField::OutletASplitFraction,
        alpha,
    );
}

pub(crate) fn specify_fresh_feeds(app: &mut AppState) {
    for (stream, flow, a, b) in [("s-fa", 2.0, 0.8, 0.2), ("s-fb", 3.0, 0.2, 0.8)] {
        for (field, value) in [
            (VariableField::MolarFlow, flow),
            (VariableField::MoleFraction("methane".into()), a),
            (VariableField::MoleFraction("ethane".into()), b),
        ] {
            write(app, ObjectId::Stream(stream.into()), field, value);
        }
    }
}

pub(crate) fn apply_fixed_tp_recycle_plan(app: &mut AppState) {
    select(
        app,
        FlowPlanConfiguration::Partitioned(RecycleSolveOptions::new(
            FixedRecycleBoundary {
                temperature_k: 300.0,
                pressure_pa: 650000.0,
            },
            vec![TearSpecification {
                stream_id: "s-recycle".into(),
                source: DiagnosticPortTarget::new("splitter-1", "outlet_a"),
                sink: DiagnosticPortTarget::new("mixer-2", "inlet_b"),
                initial_component_flows_mol_s: None,
                component_scales_mol_s: None,
            }],
        )),
    );
}
