use super::*;
use crate::{
    DiagnosticSeverity, DiagnosticSummary, DocumentMetadata, PhaseStateSnapshot, RunStatus,
    StreamStateSnapshot,
};
use rf_model::{Component, Flowsheet, MaterialStreamState, UnitNode, UnitPort};
use rf_types::{ComponentId, PortDirection, PortKind, StreamId, UnitId};

fn document() -> FlowsheetDocument {
    let mut flow = Flowsheet::new("browser");
    flow.insert_component(Component::new("a", "A")).unwrap();
    let mut stream = MaterialStreamState::new("s", "进料");
    stream.temperature_k = 300.;
    stream.pressure_pa = 100_000.;
    stream.total_molar_flow_mol_s = 1.;
    stream
        .overall_mole_fractions
        .insert(ComponentId::new("a"), 1.);
    flow.insert_stream(stream).unwrap();
    for kind in [
        "feed",
        "heater",
        "cooler",
        "mixer",
        "valve",
        "flash_drum",
        "splitter",
        "unsupported",
    ] {
        flow.insert_unit(UnitNode::new(
            kind,
            kind,
            kind,
            vec![UnitPort::new(
                "inlet",
                PortDirection::Inlet,
                PortKind::Material,
                Some(StreamId::new("s")),
            )],
        ))
        .unwrap();
    }
    FlowsheetDocument::new(
        flow,
        DocumentMetadata::new("doc-browser", "Browser", std::time::UNIX_EPOCH),
    )
}

#[test]
fn port_lookup_keeps_dangling_references_in_port_order_and_reports_missing_objects() {
    let mut document = document();
    let unit = UnitId::new("heater");
    let ports = &mut document.flowsheet.units.get_mut(&unit).unwrap().ports;
    for (name, stream) in [
        ("unused", None),
        ("branch", Some("deleted")),
        ("again", Some("s")),
    ] {
        ports.push(UnitPort::new(
            name,
            PortDirection::Outlet,
            PortKind::Material,
            stream.map(StreamId::new),
        ));
    }
    let app = crate::AppState::new(document);
    let before = app.clone();
    let browser = VariableBrowser::from_workspace(&app.workspace);
    let stream = ObjectId::Stream("s".into());
    let missing = ObjectId::Stream("deleted".into());
    assert_eq!(
        browser.stream_references(&ObjectId::Unit(unit)),
        Ok(vec![
            ("inlet".into(), stream.clone()),
            ("branch".into(), missing.clone()),
            ("again".into(), stream.clone())
        ])
    );
    assert_eq!(browser.stream_references(&stream), Ok(vec![]));
    for id in [missing, ObjectId::Unit("deleted".into())] {
        assert_eq!(
            browser.object(&id),
            Err(BrowseError::ObjectMissing(id.clone()))
        );
        assert_eq!(
            browser.stream_references(&id),
            Err(BrowseError::ObjectMissing(id))
        );
    }
    assert_eq!(app, before);
}

fn id(
    document: &FlowsheetDocument,
    object: ObjectId,
    section: VariableSection,
    field: VariableField,
) -> VariableId {
    VariableId {
        document: document.metadata.document_id.clone(),
        object,
        section,
        field,
    }
}

fn result(document: &FlowsheetDocument) -> SolveSnapshot {
    let mut snapshot = SolveSnapshot::new(
        "solve-1",
        document.revision,
        1,
        RunStatus::Converged,
        DiagnosticSummary::new(document.revision, DiagnosticSeverity::Info, "converged"),
    );
    snapshot.streams.push(StreamStateSnapshot {
        stream_id: StreamId::new("s"),
        label: "进料".into(),
        temperature_k: 310.,
        pressure_pa: 90_000.,
        total_molar_flow_mol_s: 1.,
        overall_mole_fractions: vec![("a".into(), 1.)],
        phases: vec![PhaseStateSnapshot {
            label: "vapor".into(),
            phase_fraction: 1.,
            composition: vec![("a".into(), 1.)],
            molar_enthalpy_j_per_mol: Some(-200.),
        }],
        bubble_dew_window: None,
    });
    snapshot
}

#[test]
fn variable_browser_reports_supported_fields_without_inventing_committed_defaults() {
    let document = document();
    let browser = VariableBrowser::new(&document, None, None);
    use VariableField::{OutletASplitFraction, OutletPressure, OutletTemperature};
    let both = &[OutletTemperature, OutletPressure][..];
    for (kind, expected) in [
        ("feed", both),
        ("heater", both),
        ("cooler", both),
        ("flash_drum", both),
        ("mixer", &[OutletPressure]),
        ("valve", &[OutletPressure]),
        ("splitter", &[OutletASplitFraction]),
        ("unsupported", &[]),
    ] {
        let object = ObjectId::Unit(UnitId::new(kind));
        let rows = browser.variables(&object).unwrap();
        assert_eq!(rows[0].id.field, VariableField::Name);
        assert!(rows[1..].iter().map(|r| &r.id.field).eq(expected), "{kind}");
        let actions = browser.actions(Some(&object)).unwrap();
        let edit = actions
            .iter()
            .find(|a| a.kind == ActionKind::SetUnitParameter);
        assert_eq!(
            edit.map(|a| a.fields.as_slice()),
            (!expected.is_empty()).then_some(expected)
        );
        let unit = &document.flowsheet.units[&kind.into()];
        let inspector = crate::unit_inspector_draft_fields(unit).collect::<Vec<_>>();
        assert_eq!(inspector.len(), rows.len());
        for field in &inspector[1..] {
            let hint = crate::unit_inspector_parameter_value(&document.flowsheet, &unit.id, field);
            assert_eq!(hint.is_some(), kind != "splitter");
            assert!(!crate::unit_inspector_parameter_is_explicit(unit, field));
        }
        for row in &rows[1..] {
            assert_eq!(row.state, ValueState::Unspecified);
            assert_eq!(row.value, None);
            assert_eq!(row.write_via, Some(ActionKind::SetUnitParameter));
        }
    }
}

#[test]
fn variable_browser_uses_unit_pressure_constraints_and_distinguishes_templates() {
    let mut document = document();
    document.flowsheet.units.insert(
        "feed".into(),
        rf_unitops::build_feed_node("feed", "Feed", "s"),
    );
    document
        .flowsheet
        .insert_stream(MaterialStreamState::new("out", "Template"))
        .unwrap();
    let unit = document
        .flowsheet
        .units
        .get_mut(&UnitId::new("cooler"))
        .unwrap();
    unit.parameters.outlet_pressure_pa = Some(110_000.);
    unit.parameters.outlet_temperature_k = Some(f64::NAN);
    unit.ports.push(UnitPort::new(
        "outlet",
        PortDirection::Outlet,
        PortKind::Material,
        Some(StreamId::new("out")),
    ));
    let browser = VariableBrowser::new(&document, None, None);
    let rows = browser
        .variables(&ObjectId::Unit(UnitId::new("cooler")))
        .unwrap();
    assert!(rows[1..].iter().all(|r| r.state == ValueState::Invalid));
    let pressure = rows
        .iter()
        .find(|r| r.id.field == VariableField::OutletPressure)
        .unwrap();
    let constraint = pressure.constraint.unwrap();
    assert_eq!(constraint.maximum, Some(100_000.));
    assert!(constraint.accepts(100_000.));
    assert!(!constraint.accepts(0.));
    assert!(!constraint.accepts(f64::INFINITY));
    let stream = browser
        .variables(&ObjectId::Stream(StreamId::new("out")))
        .unwrap();
    assert_eq!(stream[1].source, ValueSource::StreamTemplate);
    assert_eq!(
        browser
            .stream_references(&ObjectId::Unit(UnitId::new("cooler")))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn variable_browser_identity_survives_rename_and_rejects_deleted_or_foreign_objects() {
    let mut document = document();
    let id = id(
        &document,
        ObjectId::Unit(UnitId::new("heater")),
        VariableSection::Inputs,
        VariableField::Name,
    );
    document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater"))
        .unwrap()
        .name = "主加热器".into();
    document
        .flowsheet
        .units
        .get_mut(&UnitId::new("cooler"))
        .unwrap()
        .name = "主加热器".into();
    let browser = VariableBrowser::new(&document, None, None);
    assert_eq!(
        browser
            .objects()
            .iter()
            .filter(|o| o.name == "主加热器")
            .count(),
        2
    );
    assert_eq!(
        browser.read(&id).unwrap().value,
        Some(VariableValue::Text("主加热器".into()))
    );
    assert!(browser.search("主加热器").iter().any(|r| r.id == id));
    assert!(browser.search("Pa").iter().all(|r| r.unit_symbol() == "Pa"));
    let mut foreign = id.clone();
    foreign.document = DocumentId::new("other");
    assert_eq!(browser.read(&foreign), Err(BrowseError::DifferentDocument));
    let mut missing = id.clone();
    missing.field = VariableField::MolarFlow;
    assert_eq!(
        browser.read(&missing),
        Err(BrowseError::VariableMissing(missing.clone()))
    );
    document.flowsheet.units.remove(&UnitId::new("heater"));
    assert_eq!(
        VariableBrowser::new(&document, None, None).read(&id),
        Err(BrowseError::ObjectMissing(id.object))
    );
}

#[test]
fn bulk_results_match_full_search_with_units_and_an_invalid_stream_value() {
    let doc = document();
    let mut snapshot = result(&doc);
    snapshot.streams[0].pressure_pa = -1.;
    let browser = VariableBrowser::new(&doc, Some(&snapshot), None);
    let expected = browser
        .search("")
        .into_iter()
        .filter(|row| row.id.section == VariableSection::Results)
        .collect::<Vec<_>>();
    let mut actual = Vec::new();
    browser.visit_results(|row| actual.push(row));
    assert!(actual.iter().any(|row| row.state == ValueState::Invalid));
    assert_eq!(actual, expected);
}

#[test]
fn filtered_reads_match_the_full_catalog_including_components_and_phases() {
    let mut doc = document();
    let snapshot = result(&doc);
    let check = |browser: VariableBrowser<'_>| {
        for object in browser.objects() {
            let all = browser.variables(&object.id).unwrap();
            let mut keys = Vec::new();
            browser.visit_field_keys(&object.id, |section, field| keys.push((section, field)));
            assert_eq!(
                keys,
                all.iter()
                    .map(|row| (row.id.section, row.id.field.clone()))
                    .collect::<Vec<_>>()
            );
            for row in &all {
                assert_eq!(&browser.read(&row.id).unwrap(), row);
            }
            let stable = browser
                .selected_variables(&object.id, |section, field| {
                    field.supports_stable_reference(&object.id, section)
                })
                .unwrap();
            assert_eq!(
                stable,
                all.into_iter()
                    .filter(|row| row.id.supports_stable_reference())
                    .collect::<Vec<_>>()
            );
        }
    };
    check(VariableBrowser::new(&doc, None, None));
    check(VariableBrowser::new(&doc, Some(&snapshot), None));
    doc.revision += 1;
    check(VariableBrowser::new(&doc, None, Some(&snapshot)));
}

#[test]
fn variable_browser_keeps_current_missing_and_stale_results_separate() {
    let mut document = document();
    let snapshot = result(&document);
    let id = id(
        &document,
        ObjectId::Stream(StreamId::new("s")),
        VariableSection::Results,
        VariableField::Temperature,
    );
    let missing = VariableBrowser::new(&document, None, None)
        .read(&id)
        .unwrap();
    assert_eq!(missing.state, ValueState::Missing);
    assert_eq!(missing.source, ValueSource::NoResult);
    let browser = VariableBrowser::new(&document, Some(&snapshot), None);
    let current = browser.read(&id).unwrap();
    assert_eq!(current.state, ValueState::Valid);
    assert_eq!(current.value, Some(VariableValue::Number(310.)));
    assert_eq!(
        current.source,
        ValueSource::SolveResult {
            snapshot: snapshot.id.clone(),
            revision: document.revision,
            sequence: 1
        }
    );
    assert_eq!(current.write_via, None);
    let mut enthalpy = id.clone();
    enthalpy.field = VariableField::PhaseMolarEnthalpy("vapor".into());
    assert_eq!(
        browser.read(&enthalpy).unwrap().value,
        Some(VariableValue::Number(-200.))
    );
    document.revision += 1;
    for browser in [
        VariableBrowser::new(&document, None, Some(&snapshot)),
        VariableBrowser::new(&document, Some(&snapshot), None),
    ] {
        let stale = browser.read(&id).unwrap();
        assert_eq!(stale.state, ValueState::Stale);
        assert_eq!(stale.value, None);
        assert_eq!(browser.read(&enthalpy).unwrap().value, None);
        assert_eq!(
            browser.variables(&id.object).unwrap()[1].value,
            Some(VariableValue::Number(300.))
        );
    }
}

#[test]
fn variable_browser_describes_existing_actions_without_promising_task_execution() {
    let document = document();
    let browser = VariableBrowser::new(&document, None, None);
    let actions = browser.actions(None).unwrap();
    let run = actions.iter().find(|a| a.kind == ActionKind::Run).unwrap();
    assert!(!run.modifies_document && !run.undoable && !run.asynchronous);
    let valve = browser
        .actions(Some(&ObjectId::Unit(UnitId::new("valve"))))
        .unwrap();
    assert_eq!(valve[1].fields, vec![VariableField::OutletPressure]);
    let unknown = browser
        .actions(Some(&ObjectId::Unit(UnitId::new("unsupported"))))
        .unwrap();
    assert_eq!(unknown.len(), 1);
    let stream = browser
        .actions(Some(&ObjectId::Stream(StreamId::new("s"))))
        .unwrap();
    assert!(
        !stream[0]
            .fields
            .iter()
            .any(|f| matches!(f, VariableField::PhaseFraction(_)))
    );
    assert!(
        browser
            .actions(Some(&ObjectId::Stream(StreamId::new("deleted"))))
            .is_err()
    );
}

#[test]
fn variable_metadata_owns_quantity_and_derives_canonical_units_from_shared_catalog() {
    use rf_types::units::{MeasurementUnit as U, QuantityKind as Q};
    let document = document();
    let snapshot = result(&document);
    let browser = VariableBrowser::new(&document, Some(&snapshot), None);
    for (field, expected_quantity, expected_unit, symbol) in [
        (VariableField::Name, None, None, ""),
        (
            VariableField::Temperature,
            Some(Q::AbsoluteTemperature),
            Some(U::Kelvin),
            "K",
        ),
        (
            VariableField::Pressure,
            Some(Q::AbsolutePressure),
            Some(U::Pascal),
            "Pa",
        ),
        (
            VariableField::MolarFlow,
            Some(Q::MolarFlow),
            Some(U::MolePerSecond),
            "mol/s",
        ),
        (
            VariableField::MoleFraction("a".into()),
            Some(Q::MoleFraction),
            Some(U::MolePerMole),
            "mol/mol",
        ),
        (
            VariableField::PhaseFraction("vapor".into()),
            Some(Q::MolarPhaseFraction),
            Some(U::MolePerMole),
            "mol/mol",
        ),
        (
            VariableField::PhaseMoleFraction {
                phase: "vapor".into(),
                component: "a".into(),
            },
            Some(Q::MoleFraction),
            Some(U::MolePerMole),
            "mol/mol",
        ),
        (
            VariableField::PhaseMolarEnthalpy("vapor".into()),
            Some(Q::MolarEnthalpy),
            Some(U::JoulePerMole),
            "J/mol",
        ),
    ] {
        let section = if field == VariableField::Name {
            VariableSection::Inputs
        } else {
            VariableSection::Results
        };
        let row = browser
            .read(&id(&document, ObjectId::Stream("s".into()), section, field))
            .unwrap();
        assert_eq!(row.quantity, expected_quantity);
        assert_eq!(row.canonical_unit(), expected_unit);
        assert_eq!(row.unit_symbol(), symbol);
    }
    for kind in ["feed", "heater", "cooler", "valve", "mixer", "flash_drum"] {
        for row in browser.variables(&ObjectId::Unit(kind.into())).unwrap() {
            match row.id.field {
                VariableField::OutletTemperature => {
                    assert_eq!(row.quantity, Some(Q::AbsoluteTemperature))
                }
                VariableField::OutletPressure => {
                    assert_eq!(row.quantity, Some(Q::AbsolutePressure))
                }
                VariableField::Name => assert_eq!(row.quantity, None),
                _ => panic!("unexpected unit input"),
            }
        }
    }
}

#[test]
fn converting_result_representation_does_not_change_document_or_snapshot_validity() {
    use rf_types::units::{MeasurementUnit as U, from_canonical};
    let document = document();
    let snapshot = result(&document);
    let before_document = document.clone();
    let before_snapshot = snapshot.clone();
    let browser = VariableBrowser::new(&document, Some(&snapshot), None);
    let target = id(
        &document,
        ObjectId::Stream("s".into()),
        VariableSection::Results,
        VariableField::Temperature,
    );
    let row = browser.read(&target).unwrap();
    let Some(VariableValue::Number(value)) = row.value else {
        panic!("expected numeric result")
    };
    let displayed = from_canonical(value, row.quantity.unwrap(), U::Celsius).unwrap();
    assert!((displayed - 36.85).abs() < 1e-10);
    assert_eq!(browser.read(&target).unwrap(), row);
    assert_eq!(document, before_document);
    assert_eq!(snapshot, before_snapshot);
}

#[test]
fn converted_inputs_reuse_physical_constraints_and_atomic_variable_writes() {
    use crate::variable_commands::VariableWriteRequest;
    use rf_types::units::{MeasurementUnit as U, to_canonical};
    let mut app = crate::AppState::new(document());
    let target = id(
        &app.workspace.document,
        ObjectId::Stream("s".into()),
        VariableSection::Inputs,
        VariableField::Temperature,
    );
    let quantity = target.field.quantity().unwrap();
    let now = std::time::UNIX_EPOCH;
    // 26.85 °C and 300 K are equivalent and must use the existing no-op transaction.
    let value = to_canonical(26.85, quantity, U::Celsius).unwrap();
    let before = app.clone();
    let receipt = app
        .write_variable(
            VariableWriteRequest {
                variable: target.clone(),
                expected_revision: 0,
                value: VariableValue::Number(value),
            },
            now,
        )
        .unwrap();
    assert!(receipt.command.is_none());
    assert_eq!(app, before);
    // Conversion itself is not a physical validator. Below absolute zero is rejected on write.
    let invalid = to_canonical(-300.0, quantity, U::Celsius).unwrap();
    assert!(
        app.write_variable(
            VariableWriteRequest {
                variable: target.clone(),
                expected_revision: 0,
                value: VariableValue::Number(invalid)
            },
            now
        )
        .is_err()
    );
    assert_eq!(app, before);
    let valid = to_canonical(36.85, quantity, U::Celsius).unwrap();
    app.write_variable(
        VariableWriteRequest {
            variable: target,
            expected_revision: 0,
            value: VariableValue::Number(valid),
        },
        now,
    )
    .unwrap();
    assert_eq!(
        app.workspace.document.flowsheet.streams[&StreamId::new("s")].temperature_k,
        310.0
    );
    assert_eq!(app.workspace.document.revision, 1);
    app.undo_document_command(now).unwrap().unwrap();
    assert_eq!(
        app.workspace.document.flowsheet.streams[&StreamId::new("s")].temperature_k,
        300.0
    );
}

#[test]
fn display_projection_preserves_canonical_values_provenance_and_missing_states() {
    use rf_types::units::{ConversionError, DisplayUnitSet};
    let mut document = document();
    let mut snapshot = result(&document);
    snapshot.streams[0].temperature_k = 300.;
    snapshot.streams[0].pressure_pa = 100_000.;
    let units = DisplayUnitSet::engineering();
    for (field, expected, canonical, symbol) in [
        (VariableField::Temperature, "26.85 °C", 300., "K"),
        (VariableField::Pressure, "1 bar", 100_000., "Pa"),
        (VariableField::MolarFlow, "3.6 kmol/h", 1., "mol/s"),
    ] {
        let id = id(
            &document,
            ObjectId::Stream("s".into()),
            VariableSection::Results,
            field,
        );
        let row = VariableBrowser::new(&document, Some(&snapshot), None)
            .read(&id)
            .unwrap();
        let original = row.clone();
        assert_eq!(row.display_value(&units).unwrap(), expected);
        assert_eq!(row.value, Some(VariableValue::Number(canonical)));
        assert_eq!(row.unit_symbol(), symbol);
        assert_eq!(row, original);
        assert!(matches!(
            row.source,
            ValueSource::SolveResult { sequence: 1, .. }
        ));
    }
    let id = id(
        &document,
        ObjectId::Stream("s".into()),
        VariableSection::Results,
        VariableField::MolarFlow,
    );
    let missing = VariableBrowser::new(&document, None, None)
        .read(&id)
        .unwrap();
    assert_eq!(missing.display_value(&units).unwrap(), "— kmol/h");
    assert_eq!(missing.state, ValueState::Missing);
    snapshot.streams[0].total_molar_flow_mol_s = f64::MAX;
    let row = VariableBrowser::new(&document, Some(&snapshot), None)
        .read(&id)
        .unwrap();
    assert_eq!(row.display_value(&units), Err(ConversionError::Overflow));
    document.revision += 1;
    let stale = VariableBrowser::new(&document, None, Some(&snapshot))
        .read(&id)
        .unwrap();
    assert_eq!(stale.display_value(&units).unwrap(), "— kmol/h");
    assert_eq!(stale.state, ValueState::Stale);
}

#[test]
fn workspace_browser_rejects_foreign_origin_and_hides_same_revision_fork_values() {
    let mut left = crate::AppState::new(document());
    let mut right = left.clone();
    for (app, name) in [(&mut left, "left"), (&mut right, "right")] {
        let mut flow = app.workspace.document.flowsheet.clone();
        flow.units.get_mut(&UnitId::new("heater")).unwrap().name = name.into();
        app.commit_document_change(
            crate::DocumentCommand::RenameUnit {
                unit_id: "heater".into(),
                new_name: name.into(),
            },
            flow,
            std::time::UNIX_EPOCH,
        )
        .unwrap();
    }
    let snapshot = result(&left.workspace.document);
    left.store_snapshot(snapshot);
    let snapshot = crate::latest_snapshot(&left.workspace).unwrap().clone();
    let query_id = id(
        &left.workspace.document,
        ObjectId::Stream("s".into()),
        VariableSection::Results,
        VariableField::Temperature,
    );
    assert!(snapshot.origin.as_ref().unwrap().execution().is_none());
    right.store_snapshot(snapshot.clone());
    assert_eq!(
        left.workspace.document.revision,
        right.workspace.document.revision
    );
    let stale = VariableBrowser::from_workspace(&right.workspace)
        .read(&query_id)
        .unwrap();
    assert_eq!(stale.state, ValueState::Stale);
    assert_eq!(stale.value, None);
    right.workspace.reset_flow_run_session();
    right.store_snapshot(snapshot);
    let missing = VariableBrowser::from_workspace(&right.workspace)
        .read(&query_id)
        .unwrap();
    assert_eq!(missing.state, ValueState::Missing);
    assert_eq!(missing.value, None);
    let before = left.clone();
    let valid = VariableBrowser::from_workspace(&left.workspace)
        .read(&query_id)
        .unwrap();
    assert_eq!(valid.value, Some(VariableValue::Number(310.0)));
    assert_eq!(left, before);
}

#[test]
fn failure_replaces_snapshot_values_and_phase_fields_in_all_stream_reads() {
    let mut app = crate::AppState::new(document());
    let snapshot = result(&app.workspace.document);
    app.store_snapshot(snapshot);
    let object = ObjectId::Stream("s".into());
    let results = |app: &crate::AppState| {
        VariableBrowser::from_workspace(&app.workspace)
            .variables(&object)
            .unwrap()
            .into_iter()
            .filter(|row| row.id.section == VariableSection::Results)
            .collect::<Vec<_>>()
    };
    assert!(
        results(&app)
            .iter()
            .any(|v| matches!(v.id.field, VariableField::PhaseFraction(_)))
    );
    let revision = app.workspace.document.revision;
    app.record_failure(
        revision,
        RunStatus::Error,
        DiagnosticSummary::new(revision, DiagnosticSeverity::Error, "failed"),
    );
    let before = app.clone();
    let rows = results(&app);
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|v| v.source == ValueSource::NoResult
        && v.state == ValueState::Missing
        && v.value.is_none()));
    assert_eq!(app, before);
}
