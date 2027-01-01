use super::*;
use rf_ui::FlowResultRecord;

#[test]
fn changed_adoption_or_pending_edits_cannot_switch_the_applied_plan() {
    for change in 0..10 {
        let mut app = example("product-composition");
        let b = basis();
        let replacement = basis();
        let mut task = DesignTask::new(&app);
        let mut check = adopt(&mut app, &task, &b);
        match change {
            0 => {
                task.edit(|settings| settings.target = CompositionInput::MolPerMol(0.4));
                task.edit(|settings| settings.target = CompositionInput::MolPerMol(0.35));
            }
            1 => {
                app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
                app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
            }
            2 => app = example("product-composition"),
            3 => {
                let draft = FlowPlanDraft::new(&app.workspace, FlowPlanConfiguration::Acyclic);
                app.workspace.flow_plan.set_draft(draft);
            }
            4 => {
                app.workspace.drafts.fields.insert(
                    "alpha".into(),
                    rf_ui::DraftValue::Text(rf_ui::FieldDraft::new("0.4".into())),
                );
            }
            5 => {
                app.begin_canvas_place_unit("feed");
            }
            6 => run(&mut app),
            _ => {}
        }
        let before = app.workspace.clone();
        let mut h = writable(&mut app, &b);
        match change {
            7 => h.basis = Some(&replacement),
            8 => h.worker_busy = true,
            9 => h.access = FlowEditAccess::ReadOnly,
            _ => {}
        }
        assert!(
            matches!(check.restore(&task, h), Err(ForwardError::Ineligible(_))),
            "case {change}"
        );
        assert_eq!(app.workspace, before);
        assert!(check.pending().is_none());
    }
}

#[test]
fn same_value_in_a_formal_inverse_still_requires_a_separate_plan_change_and_new_run() {
    let mut app = example("product-composition");
    let b = basis();
    run(&mut app);
    let old = app.workspace.clone();
    let mut t = DesignTask::new(&app);
    t.edit(|v| {
        v.target = CompositionInput::MolPerMol(13.0 / 35.0);
        v.release.lower = 0.6;
    });
    let mut check = adopt(&mut app, &t, &b);
    assert_eq!(app.workspace.flow_result().status(), ResultStatus::Current);
    assert_eq!(app.workspace.flow_plan, old.flow_plan);
    check.restore(&t, writable(&mut app, &b)).unwrap();
    assert_eq!(app.workspace.document, old.document);
    assert_eq!(app.workspace.command_history, old.command_history);
    assert_eq!(app.workspace.flow_result().status(), ResultStatus::Stale);
    assert_ne!(
        app.workspace.flow_plan.generation(),
        old.flow_plan.generation()
    );
    assert_paused(&app);
    solve(&mut check, &mut app, &b);
    assert_eq!(
        check
            .review(host(&app, &b))
            .unwrap()
            .comparison
            .unwrap()
            .target
            .value_mol_mol,
        13.0 / 35.0
    );
}

fn solved() -> (ForwardCheck, AppState, DesignBasis) {
    let b = basis();
    let mut app = case(false);
    let t = configured(&app);
    let mut check = adopt(&mut app, &t, &b);
    check.restore(&t, writable(&mut app, &b)).unwrap();
    solve(&mut check, &mut app, &b);
    (check, app, b)
}

#[test]
fn missing_or_duplicated_output_and_inverse_execution_evidence_are_not_readings() {
    for change in 0..5 {
        let (mut check, mut app, b) = solved();
        let snapshot = app.workspace.snapshot_history.back_mut().unwrap();
        let FlowResultRecord::EquationOriented(eo) = snapshot else {
            panic!()
        };
        let unit = eo.final_units.get_mut(&"splitter-2".into()).unwrap();
        let product = unit
            .produced_streams
            .iter()
            .find(|s| s.stream_id.as_str() == "s-pb")
            .unwrap()
            .clone();
        match change {
            0 => unit.produced_streams.push(product),
            1 => eo.common.streams.push(product),
            2 => unit
                .produced_streams
                .retain(|s| s.stream_id != product.stream_id),
            3 => {
                std::sync::Arc::make_mut(&mut eo.result).backend =
                    rf_solver::equation_oriented::INVERSE_BACKEND
            }
            _ => {
                std::sync::Arc::make_mut(&mut eo.result)
                    .evidence
                    .definition
                    .as_mut()
                    .unwrap()
                    .fixed_split_fractions
                    .clear();
            }
        }
        assert!(check.review(host(&app, &b)).is_err(), "case {change}");
    }
}

#[test]
fn converged_does_not_imply_within_tolerance_or_material_balance() {
    for alter_target_stream in [true, false] {
        let (mut check, mut app, b) = solved();
        // Inject a consistent change in both views of a published stream.
        // A changed B reading misses the target. A changed A reading leaves
        // B on target but breaks the independent global material check.
        let snapshot = app.workspace.snapshot_history.back_mut().unwrap();
        let FlowResultRecord::EquationOriented(eo) = snapshot else {
            panic!()
        };
        let (unit, id) = if alter_target_stream {
            ("splitter-2", "s-pb")
        } else {
            ("splitter-1", "s-pa")
        };
        let stream = eo
            .final_units
            .get_mut(&unit.into())
            .unwrap()
            .produced_streams
            .iter_mut()
            .find(|s| s.stream_id.as_str() == id)
            .unwrap();
        for (name, x) in &mut stream.overall_mole_fractions {
            *x += if name == "methane" { 0.01 } else { -0.01 };
        }
        *eo.common
            .streams
            .iter_mut()
            .find(|s| s.stream_id.as_str() == id)
            .unwrap() = stream.clone();
        let report = check.review(host(&app, &b)).unwrap();
        assert!(report.converged());
        assert_eq!(report.meets_target(), Some(false));
        let c = report.comparison.unwrap();
        assert!(!c.balance.conserved);
        assert_eq!(c.residual_mol_mol.abs() > 1e-10, alter_target_stream);
        assert_eq!(c.residual_mol_s.abs() > 1e-10, alter_target_stream);
    }
}
