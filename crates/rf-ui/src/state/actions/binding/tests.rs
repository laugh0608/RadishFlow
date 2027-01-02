use super::*;
use crate::DocumentMetadata;
use std::time::UNIX_EPOCH;

fn fixture() -> AppState {
    let mut flow = Flowsheet::new("binding");
    for name in ["A", "B"] {
        flow.insert_component(Component::new(name, name)).unwrap();
    }
    flow.insert_stream(MaterialStreamState::from_tpzf(
        "line",
        "原料",
        327.5,
        2_300_000.,
        13.,
        [(ComponentId::new("A"), 1.), (ComponentId::new("B"), 0.)].into(),
    ))
    .unwrap();
    let document =
        FlowsheetDocument::new(flow, DocumentMetadata::new("test", "binding", UNIX_EPOCH));
    let mut app = AppState::new(document);
    use BuiltinUnitKind::*;
    for kind in [Feed, Feed, Heater, Heater, Valve] {
        app.create_builtin_unit(kind, UNIX_EPOCH).unwrap();
    }
    app
}

fn endpoint(unit: &str, port: &str) -> StreamPortBinding {
    StreamPortBinding {
        unit_id: UnitId::new(unit),
        port: port.into(),
    }
}

fn attach(app: &mut AppState, source: &str, sink: Option<&str>) -> RfResult<u64> {
    app.commit_acyclic_stream_binding(
        Some(&StreamId::new("line")),
        &endpoint(source, "outlet"),
        sink.map(|id| endpoint(id, "inlet")).as_ref(),
        UNIX_EPOCH,
    )
}

#[test]
fn each_replacement_keeps_stream_input_and_is_one_replayable_edit() {
    let mut app = fixture();
    let id = StreamId::new("line");
    let input = app.workspace.document.flowsheet.streams[&id].clone();
    attach(&mut app, "feed-1", Some("heater-1")).unwrap();
    for (source, sink) in [("feed-1", "heater-2"), ("feed-2", "heater-2")] {
        let before = app.workspace.document.flowsheet.clone();
        let cursor = app.workspace.command_history.cursor;
        let revision = app.workspace.document.revision;
        assert_eq!(attach(&mut app, source, Some(sink)).unwrap(), revision + 1);
        let after = app.workspace.document.flowsheet.clone();
        assert_eq!(app.workspace.command_history.cursor, cursor + 1);
        assert_eq!(after.streams[&id], input);
        let endpoints = material_stream_port_bindings(&after, &id);
        assert_eq!(endpoints.len(), 2);
        assert!(
            endpoints
                .iter()
                .any(|p| p.binding == endpoint(source, "outlet"))
        );
        assert!(
            endpoints
                .iter()
                .any(|p| p.binding == endpoint(sink, "inlet"))
        );
        app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
        assert_eq!(app.workspace.document.flowsheet, before);
        app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
        assert_eq!(app.workspace.document.flowsheet, after);
    }
}

#[test]
fn failed_replacements_never_detach_a_live_port_or_destroy_redo() {
    let mut app = fixture();
    attach(&mut app, "feed-1", Some("heater-1")).unwrap();
    app.commit_acyclic_stream_binding(
        None,
        &endpoint("heater-1", "outlet"),
        Some(&endpoint("valve-1", "inlet")),
        UNIX_EPOCH,
    )
    .unwrap();
    attach(&mut app, "feed-1", Some("heater-2")).unwrap();
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    let before = app.workspace.document.clone();
    let history = app.workspace.command_history.clone();
    let reserved = app.workspace.reserved_stream_identities().clone();
    for (source, sink) in [
        ("feed-1", Some("heater-1")),   // No change.
        ("feed-1", None),               // Would silently drop the sink.
        ("feed-2", Some("heater-2")),   // Would replace both ends.
        ("heater-1", Some("heater-1")), // Occupied outlet.
        ("feed-1", Some("valve-1")),    // Occupied inlet.
        ("feed-1", Some("missing")),
        ("valve-1", Some("heater-1")), // Cycle via heater -> valve.
    ] {
        assert!(attach(&mut app, source, sink).is_err());
        assert_eq!(app.workspace.document, before);
        assert_eq!(app.workspace.command_history, history);
        assert_eq!(app.workspace.reserved_stream_identities(), &reserved);
    }
}

#[test]
fn external_outlet_can_change_source_and_later_gain_an_inlet() {
    let mut app = fixture();
    attach(&mut app, "feed-1", None).unwrap();
    attach(&mut app, "feed-2", None).unwrap();
    assert!(attach(&mut app, "feed-1", Some("heater-1")).is_err());
    attach(&mut app, "feed-2", Some("heater-1")).unwrap();
    app.disconnect_stream_endpoint(&StreamId::new("line"), PortDirection::Outlet, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert!(attach(&mut app, "feed-1", Some("heater-2")).is_err());
    assert!(attach(&mut app, "feed-1", None).is_err());
    attach(&mut app, "feed-1", Some("heater-1")).unwrap();
}

#[test]
fn failed_creation_does_not_reserve_an_identity_and_undo_never_recycles_one() {
    let mut app = fixture();
    let source = endpoint("heater-1", "outlet");
    let id = StreamId::new("stream-heater-1-outlet");
    let sink = endpoint("heater-1", "inlet");
    assert!(
        app.commit_acyclic_stream_binding(None, &source, Some(&sink), UNIX_EPOCH)
            .is_err()
    );
    assert!(!app.workspace.stream_identity_reserved(&id));
    app.commit_acyclic_stream_binding(None, &source, None, UNIX_EPOCH)
        .unwrap();
    assert!(app.workspace.stream_identity_reserved(&id));
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    app.commit_acyclic_stream_binding(None, &source, None, UNIX_EPOCH)
        .unwrap();
    let flow = &app.workspace.document.flowsheet;
    assert!(!flow.streams.contains_key(&id));
    assert_eq!(flow.streams.len(), 2);
    assert!(!app.workspace.command_history.can_redo());
}
