use super::*;
use crate::{
    apply_run_panel_recovery_action, build_workspace_solve_request,
    flow_actions::FlowAction,
    modeling_recommendations::{
        ModelingRecommendationSession, RecommendationRule, RecommendationTarget,
    },
    qs1_test_support::{
        action, apply_fixed_tp_recycle_plan, connect_recycle_loop, exact_connection, recycle_units,
        specify_fresh_feeds, specify_recycle_units,
    },
    solve_workspace_with_property_package,
    test_support::{
        OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID,
        build_official_binary_hydrocarbon_in_memory_provider,
    },
};
use rf_types::PortDirection;
use rf_ui::{
    FlowResultRecord, PartitionedFlowSnapshot, RunPanelRecoveryMutation, StreamReconnect,
    result_query::FlowResultView, stream_reconnect_options,
};

fn run(app: &mut AppState) -> rf_types::RfResult<()> {
    let package = OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID;
    let request = build_workspace_solve_request(app, package)?;
    let provider = build_official_binary_hydrocarbon_in_memory_provider(package);
    solve_workspace_with_property_package(app, &provider, &request)
}

fn current(app: &AppState) -> &PartitionedFlowSnapshot {
    let FlowResultView::Current {
        snapshot: FlowResultRecord::Partitioned(snapshot),
        ..
    } = app.workspace.flow_result()
    else {
        panic!("expected a current fixed-T/P recycle result");
    };
    snapshot
}

#[test]
fn heater_outlet_can_be_previewed_and_created_before_the_first_run() {
    let mut app = recycle_units();
    let mut session = ModelingRecommendationSession::new(&app.workspace.document);
    session.refresh(&app);
    specify_recycle_units(&mut app, 0.6);
    connect_recycle_loop(&mut app);
    session.refresh(&app);
    let before = app.workspace.document.revision;
    let key = session
        .entries()
        .iter()
        .map(|entry| &entry.recommendation.key)
        .find(|key| key.rule == RecommendationRule::CreateOutletStream)
        .expect("expected a terminal outlet recommendation on the connected loop")
        .clone();
    let RecommendationTarget::Connection(target) = &key.target else {
        panic!("expected an outlet connection");
    };
    assert_eq!(target.source.unit_id.as_str(), "heater-1");
    assert_eq!(target.source.port, "outlet");
    assert!(target.sink.is_none());
    let preview = session.prepare(&app, &key).unwrap();
    assert_eq!(app.workspace.document.revision, before);
    session
        .accept(&mut app, &preview, std::time::UNIX_EPOCH)
        .unwrap();
    assert_eq!(app.workspace.document.revision, before + 1);
    assert!(matches!(
        app.workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    verify_recycle_roundtrip(app);
}

#[test]
fn recovered_heater_outlet_survives_reopen_and_explicit_recycle_solve() {
    let mut app = recycle_units();
    specify_recycle_units(&mut app, 0.6);
    connect_recycle_loop(&mut app);

    // Studio's explicit connection form requires a sink. The product has none.
    let before = app.workspace.document.revision;
    assert_eq!(
        run(&mut app).unwrap_err().context().diagnostic_code(),
        Some("solver.connection_validation.unbound_outlet_port")
    );
    let recovery = apply_run_panel_recovery_action(&mut app).unwrap();
    assert_eq!(
        recovery.action.mutation,
        Some(RunPanelRecoveryMutation::CreateAndBindOutletStream {
            unit_id: "heater-1".into(),
            port_name: "outlet".into(),
        })
    );
    assert_eq!(app.workspace.document.revision, before + 1);
    verify_recycle_roundtrip(app);
}

fn verify_recycle_roundtrip(mut app: AppState) {
    specify_fresh_feeds(&mut app);
    let flow = &app.workspace.document.flowsheet;
    assert_eq!(flow.streams.len(), 7);
    let cycle = app
        .workspace
        .flow_plan
        .current()
        .validate_for(flow)
        .unwrap_err();
    assert_eq!(
        cycle.context().diagnostic_code(),
        Some("solver.topological_ordering.two_unit_cycle")
    );
    apply_fixed_tp_recycle_plan(&mut app);

    let dir = Directory::new();
    let path = dir.0.join("fixed-tp.rfproj.json");
    dispatch_document_lifecycle(
        &mut app,
        StudioDocumentLifecycleCommand::SaveUpgraded { path: path.clone() },
    )
    .unwrap();
    let saved = fs::read(&path).unwrap();
    run(&mut app).unwrap();
    let first = current(&app);
    let mut reopened = load_project_app_state(&path).unwrap();
    assert_eq!(project_save_version(&reopened), 4);
    assert_eq!(
        reopened.workspace.document.flowsheet,
        app.workspace.document.flowsheet
    );
    assert_eq!(
        reopened.workspace.flow_plan.current(),
        app.workspace.flow_plan.current()
    );
    assert!(matches!(
        reopened.workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));

    run(&mut reopened).unwrap();
    let second = current(&reopened);
    assert_eq!(first.result.streams, second.result.streams);
    assert_eq!(first.result.blocks, second.result.blocks);
    verify_binary_flows(second, "stream-heater-1-outlet");
    assert_eq!(fs::read(path).unwrap(), saved);
}

#[test]
fn disconnected_tear_survives_save_and_requires_explicit_reconnection_before_rerun() {
    for direction in [
        None,
        Some(PortDirection::Inlet),
        Some(PortDirection::Outlet),
    ] {
        let dir = Directory::new();
        let path = dir.0.join("recycle.rfproj.json");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"),
            &path,
        )
        .unwrap();
        let mut app = load_project_app_state(&path).unwrap();
        let original = app.workspace.document.flowsheet.clone();
        let plan = app.workspace.flow_plan.current().clone();
        run(&mut app).unwrap();
        let baseline = current(&app).result.clone();

        action(
            &mut app,
            FlowAction::DisconnectStream {
                stream: "s-recycle".into(),
                direction,
            },
        );
        assert!(matches!(
            app.workspace.flow_result(),
            FlowResultView::Stale { .. }
        ));
        dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).unwrap();
        let mut reopened = load_project_app_state(&path).unwrap();
        assert_eq!(project_save_version(&reopened), 4);
        assert_eq!(reopened.workspace.flow_plan.current(), &plan);
        assert_eq!(
            reopened.workspace.document.flowsheet.streams,
            original.streams
        );
        verify_disconnected_tear(&mut reopened, direction);

        action(
            &mut reopened,
            exact_connection(
                "s-recycle",
                ("splitter-1", "outlet_a"),
                Some(("mixer-2", "inlet_b")),
            ),
        );
        assert_eq!(reopened.workspace.document.flowsheet, original);
        assert_eq!(reopened.workspace.flow_plan.current(), &plan);
        assert!(reopened.workspace.partitioned_failure_evidence().is_none());
        assert!(rf_ui::latest_snapshot(&reopened.workspace).is_none());
        dispatch_document_lifecycle(&mut reopened, StudioDocumentLifecycleCommand::Save).unwrap();
        run(&mut reopened).unwrap();
        let snapshot = current(&reopened);
        assert_eq!(snapshot.result.streams, baseline.streams);
        assert_eq!(snapshot.result.blocks, baseline.blocks);
        verify_binary_flows(snapshot, "s-product");

        let restored = load_project_app_state(&path).unwrap();
        assert_eq!(restored.workspace.document.flowsheet, original);
        assert_eq!(restored.workspace.flow_plan.current(), &plan);
        assert!(matches!(
            restored.workspace.flow_result(),
            FlowResultView::Missing { .. }
        ));
    }
}

fn verify_disconnected_tear(reopened: &mut AppState, direction: Option<PortDirection>) {
    let flow = &reopened.workspace.document.flowsheet;
    assert!(
        reopened
            .workspace
            .flow_plan
            .current()
            .validate_for(flow)
            .is_err()
    );
    match (
        direction,
        stream_reconnect_options(flow, &"s-recycle".into()),
    ) {
        (None, StreamReconnect::Unbound) => {}
        (Some(missing), StreamReconnect::Open(options)) => {
            assert_eq!(options.missing, missing);
            assert!(options.candidates.is_empty());
            assert_eq!(options.cycle_blocked, 1);
        }
        other => panic!("unexpected tear endpoints: {other:?}"),
    }
    assert!(matches!(
        reopened.workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    let error = run(reopened).unwrap_err();
    let code = match direction {
        Some(PortDirection::Outlet) => "flowsheet.connection_validation.unbound_outlet_port",
        _ => "flowsheet.connection_validation.unbound_inlet_port",
    };
    assert_eq!(error.context().diagnostic_code(), Some(code));
    assert!(matches!(
        reopened.workspace.flow_result(),
        FlowResultView::Failed { .. }
    ));
    let failure = reopened.workspace.partitioned_failure_evidence().unwrap();
    assert_eq!(
        failure.kind,
        rf_solver::partitioned::PartitionedFailureKind::Assembly
    );
    assert_eq!(failure.costs.local_unit_calls, 0);
}

fn verify_binary_flows(snapshot: &PartitionedFlowSnapshot, product: &str) {
    let tolerances = snapshot
        .result
        .blocks
        .iter()
        .find_map(|block| block.recycle.as_ref())
        .expect("expected the mixer/splitter recycle")
        .tolerances;
    for (id, total, components) in [
        ("s-fa", 2.0, [1.6, 0.4]),
        ("s-fb", 3.0, [0.6, 2.4]),
        ("s-fresh", 5.0, [2.2, 2.8]),
        ("s-circulation", 12.5, [5.5, 7.0]),
        ("s-recycle", 7.5, [3.3, 4.2]),
        ("s-bleed", 5.0, [2.2, 2.8]),
        (product, 5.0, [2.2, 2.8]),
    ] {
        let stream = &snapshot.result.streams[&id.into()];
        assert!(
            (stream.temperature_k - 300.0).abs() <= tolerances.temperature_k,
            "{id}"
        );
        assert!(
            (stream.pressure_pa - 650_000.0).abs() <= tolerances.pressure_pa,
            "{id}"
        );
        let flow = stream.total_molar_flow_mol_s;
        assert!(
            (flow - total).abs() <= tolerances.total_absolute_flow_mol_s,
            "{id}"
        );
        for (component, expected) in ["methane", "ethane"].into_iter().zip(components) {
            let actual = flow * stream.overall_mole_fractions[&component.into()];
            assert!(
                (actual - expected).abs() <= tolerances.component_absolute_flow_mol_s,
                "{id}/{component}"
            );
        }
    }
}
