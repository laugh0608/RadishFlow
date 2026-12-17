use super::*;
use crate::{DraftValidationState, DraftValue, StreamInspectorDraftField, UnitInspectorDraftField};

fn pressure_draft_app(kind: BuiltinUnitKind) -> AppState {
    let mut document = inspector_focus_document();
    document
        .flowsheet
        .insert_unit(UnitNode::new(
            "unit-1",
            "Pressure unit",
            kind.as_str(),
            vec![UnitPort::new(
                "inlet",
                PortDirection::Inlet,
                PortKind::Material,
                Some("stream-feed".into()),
            )],
        ))
        .unwrap();
    document
        .flowsheet
        .units
        .get_mut(&UnitId::new("unit-1"))
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(90_000.0);
    if kind == BuiltinUnitKind::Mixer {
        document
            .flowsheet
            .insert_stream(MaterialStreamState::from_tpzf(
                "stream-second",
                "Second feed",
                330.0,
                200_000.0,
                1.0,
                Default::default(),
            ))
            .unwrap();
        document
            .flowsheet
            .insert_unit(rf_unitops::build_feed_node(
                "feed-second",
                "Second feed",
                "stream-second",
            ))
            .unwrap();
        let unit = document
            .flowsheet
            .units
            .get_mut(&UnitId::new("unit-1"))
            .unwrap();
        unit.ports[0].name = "inlet_a".into();
        unit.ports.push(UnitPort::new(
            "inlet_b",
            PortDirection::Inlet,
            PortKind::Material,
            Some("stream-second".into()),
        ));
    }
    AppState::new(document)
}

fn update_inlet_pressure(app: &mut AppState, pressure: &str, through_feed: bool) {
    if through_feed {
        let id = UnitId::new("feed-1");
        app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
        app.update_unit_inspector_draft(&id, UnitInspectorDraftField::OutletPressurePa, pressure)
            .unwrap();
        app.commit_unit_inspector_draft(
            &id,
            UnitInspectorDraftField::OutletPressurePa,
            timestamp(20),
        )
        .unwrap()
        .unwrap();
    } else {
        let id = StreamId::new("stream-feed");
        app.focus_inspector_target(InspectorTarget::Stream(id.clone()));
        app.update_stream_inspector_draft(&id, StreamInspectorDraftField::PressurePa, pressure)
            .unwrap();
        app.commit_stream_inspector_draft(
            &id,
            StreamInspectorDraftField::PressurePa,
            timestamp(20),
        )
        .unwrap()
        .unwrap();
    }
}

#[test]
fn retained_pressure_drafts_follow_inlet_changes_without_extra_document_commits() {
    for kind in [
        BuiltinUnitKind::Valve,
        BuiltinUnitKind::Heater,
        BuiltinUnitKind::Cooler,
        BuiltinUnitKind::Mixer,
    ] {
        for through_feed in [true, false] {
            let mut app = pressure_draft_app(kind);
            let id = UnitId::new("unit-1");
            app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
            app.update_unit_inspector_draft(
                &id,
                UnitInspectorDraftField::OutletPressurePa,
                " 95000 ",
            )
            .unwrap();
            for (pressure, validation) in [
                ("85000", DraftValidationState::Invalid),
                ("120000", DraftValidationState::Valid),
            ] {
                let revision = app.workspace.document.revision;
                let history = app.workspace.command_history.len();
                update_inlet_pressure(&mut app, pressure, through_feed);
                let DraftValue::Numeric(draft) =
                    &app.workspace.drafts.fields["unit:unit-1:outlet_pressure_pa"]
                else {
                    panic!("expected numeric draft")
                };
                assert_eq!(
                    draft.draft_validation(),
                    validation,
                    "{kind:?}, through_feed={through_feed}"
                );
                assert_eq!(draft.raw_text(), " 95000 ");
                assert!(draft.is_dirty());
                assert_eq!(app.workspace.document.revision, revision + 1);
                assert_eq!(app.workspace.command_history.len(), history + 1);
                assert_eq!(
                    app.workspace.document.flowsheet.units[&id]
                        .parameters
                        .outlet_pressure_pa,
                    Some(90_000.0)
                );
                app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
                if validation == DraftValidationState::Invalid {
                    assert!(
                        app.commit_unit_inspector_draft(
                            &id,
                            UnitInspectorDraftField::OutletPressurePa,
                            timestamp(21)
                        )
                        .unwrap()
                        .is_none()
                    );
                }
            }
            app.commit_unit_inspector_draft(
                &id,
                UnitInspectorDraftField::OutletPressurePa,
                timestamp(22),
            )
            .unwrap()
            .unwrap();
            assert_eq!(
                app.workspace.document.flowsheet.units[&id]
                    .parameters
                    .outlet_pressure_pa,
                Some(95_000.0)
            );
            app.undo_document_command(timestamp(23)).unwrap().unwrap();
            assert_eq!(
                app.workspace.document.flowsheet.units[&id]
                    .parameters
                    .outlet_pressure_pa,
                Some(90_000.0)
            );
            app.redo_document_command(timestamp(24)).unwrap().unwrap();
            assert_eq!(
                app.workspace.document.flowsheet.units[&id]
                    .parameters
                    .outlet_pressure_pa,
                Some(95_000.0)
            );
        }
    }
}

#[test]
fn revalidated_default_pressure_still_requires_explicit_commit() {
    let mut app = pressure_draft_app(BuiltinUnitKind::Valve);
    let id = UnitId::new("unit-1");
    app.workspace
        .document
        .flowsheet
        .units
        .get_mut(&id)
        .unwrap()
        .parameters
        .outlet_pressure_pa = None;
    update_inlet_pressure(&mut app, "85000", true);
    app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
    app.update_unit_inspector_draft(&id, UnitInspectorDraftField::OutletPressurePa, "90000")
        .unwrap();
    update_inlet_pressure(&mut app, "120000", true);
    let DraftValue::Numeric(draft) = &app.workspace.drafts.fields["unit:unit-1:outlet_pressure_pa"]
    else {
        panic!("expected numeric draft")
    };
    assert_eq!(draft.draft_validation(), DraftValidationState::Valid);
    assert!(draft.is_dirty());
    assert_eq!(
        app.workspace.document.flowsheet.units[&id]
            .parameters
            .outlet_pressure_pa,
        None
    );
    app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
    app.commit_unit_inspector_draft(
        &id,
        UnitInspectorDraftField::OutletPressurePa,
        timestamp(22),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        app.workspace.document.flowsheet.units[&id]
            .parameters
            .outlet_pressure_pa,
        Some(90_000.0)
    );
}

#[test]
fn inlet_changes_preserve_unparseable_drafts_as_invalid() {
    for raw in ["", "abc", "NaN", "-1", "inf"] {
        let mut app = pressure_draft_app(BuiltinUnitKind::Valve);
        let id = UnitId::new("unit-1");
        app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
        app.update_unit_inspector_draft(&id, UnitInspectorDraftField::OutletPressurePa, raw)
            .unwrap();
        update_inlet_pressure(&mut app, "120000", true);
        let DraftValue::Numeric(draft) =
            &app.workspace.drafts.fields["unit:unit-1:outlet_pressure_pa"]
        else {
            panic!("expected numeric draft")
        };
        assert_eq!(
            draft.draft_validation(),
            if raw.is_empty() {
                DraftValidationState::Unknown
            } else {
                DraftValidationState::Invalid
            }
        );
        assert_eq!(draft.raw_text(), raw);
    }
}

#[test]
fn mixer_draft_tracks_both_inlets_when_the_limiting_source_changes() {
    let mut app = pressure_draft_app(BuiltinUnitKind::Mixer);
    let id = UnitId::new("unit-1");
    app.workspace
        .document
        .flowsheet
        .streams
        .get_mut(&StreamId::new("stream-second"))
        .unwrap()
        .pressure_pa = 100_000.0;
    app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
    app.update_unit_inspector_draft(&id, UnitInspectorDraftField::OutletPressurePa, "110000")
        .unwrap();
    for (stream, pressure, validation) in [
        ("stream-feed", "130000", DraftValidationState::Invalid),
        ("stream-second", "120000", DraftValidationState::Valid),
        ("stream-feed", "105000", DraftValidationState::Invalid),
        ("stream-second", "160000", DraftValidationState::Invalid),
        ("stream-feed", "110000", DraftValidationState::Valid),
    ] {
        let stream_id = StreamId::new(stream);
        let revision = app.workspace.document.revision;
        app.focus_inspector_target(InspectorTarget::Stream(stream_id.clone()));
        app.update_stream_inspector_draft(
            &stream_id,
            StreamInspectorDraftField::PressurePa,
            pressure,
        )
        .unwrap();
        app.commit_stream_inspector_draft(
            &stream_id,
            StreamInspectorDraftField::PressurePa,
            timestamp(20 + revision),
        )
        .unwrap()
        .unwrap();
        let DraftValue::Numeric(draft) =
            &app.workspace.drafts.fields["unit:unit-1:outlet_pressure_pa"]
        else {
            panic!("expected pressure draft")
        };
        assert_eq!(
            draft.draft_validation(),
            validation,
            "after {stream} = {pressure}"
        );
        assert_eq!(draft.raw_text(), "110000");
        assert_eq!(app.workspace.document.revision, revision + 1);
        assert_eq!(
            app.workspace.document.flowsheet.units[&id]
                .parameters
                .outlet_pressure_pa,
            Some(90_000.0)
        );
    }
    app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
    app.commit_unit_inspector_draft(
        &id,
        UnitInspectorDraftField::OutletPressurePa,
        timestamp(30),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        app.workspace.document.flowsheet.units[&id]
            .parameters
            .outlet_pressure_pa,
        Some(110_000.0)
    );
}

#[test]
fn flash_uses_only_the_first_material_outlet_for_inheritance_and_syncs_bound_templates() {
    let mut app = AppState::new(inspector_focus_document());
    let id = UnitId::new("flash-1");
    let field = UnitInspectorDraftField::OutletTemperatureK;
    let flow = &mut app.workspace.document.flowsheet;
    let first = StreamId::new("liquid");
    let other = StreamId::new("vapor");
    flow.insert_unit(rf_unitops::build_flash_drum_node(
        id.clone(),
        "Flash",
        "stream-feed",
        first.clone(),
        other.clone(),
    ))
    .unwrap();
    for (stream, temp) in [(&first, 300.0), (&other, 310.0)] {
        let mut template = MaterialStreamState::new(stream.clone(), stream.as_str());
        template.temperature_k = temp;
        flow.insert_stream(template).unwrap();
    }
    assert_eq!(
        field.adoptable_value(flow, &flow.units[&id]),
        Ok(Some(300.0))
    );
    let flash = flow.units.get_mut(&id).unwrap();
    flash
        .ports
        .iter_mut()
        .find(|p| p.stream_id.as_ref() == Some(&first))
        .unwrap()
        .stream_id = None;
    flash.ports.insert(
        0,
        UnitPort::new(
            "heat",
            PortDirection::Outlet,
            PortKind::Energy,
            Some(first.clone()),
        ),
    );
    assert_eq!(
        field.adoptable_value(flow, &flow.units[&id]),
        Ok(Some(298.15))
    );

    app.focus_inspector_target(InspectorTarget::Unit(id.clone()));
    let before = app.workspace.document.flowsheet.clone();
    app.commit_unit_inspector_draft(&id, field, timestamp(42))
        .unwrap()
        .unwrap();
    let flow = &app.workspace.document.flowsheet;
    assert_eq!(
        flow.units[&id].parameters.outlet_temperature_k,
        Some(298.15)
    );
    assert_eq!(flow.streams[&first].temperature_k, 300.0);
    assert_eq!(flow.streams[&other].temperature_k, 298.15);
    let after = flow.clone();
    app.undo_document_command(timestamp(43)).unwrap().unwrap();
    assert_eq!(app.workspace.document.flowsheet, before);
    app.redo_document_command(timestamp(44)).unwrap().unwrap();
    assert_eq!(app.workspace.document.flowsheet, after);
}
