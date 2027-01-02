use super::*;
use rf_app::FlowRunId;
use rf_ui::flow_plan::FlowPlanConfiguration;

fn trial(c: &mut Client, task: &HeaterTask) -> FlowRunId {
    let ready = task.preflight(&c.w).into_checked().unwrap();
    c.w.run_heater_trial(task, ready, |_, _| std::ops::ControlFlow::Continue(()))
        .unwrap()
}

fn duty(c: &Client, id: &str) -> f64 {
    let w = &c.w.project.as_ref().unwrap().app.workspace;
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
        panic!()
    };
    heat_duties_w[&rf_types::UnitId::from(id)]
}

#[test]
fn one_exact_plan_edit_preserves_both_pressure_modes_and_other_heaters() {
    for pressure in [None, Some(4e6)] {
        let (mut c, _, heater, _) = paused_train();
        if pressure.is_some() {
            c.replace_equipment(&heater, Pressure, "4 MPa");
            c.submit_unit(&heater);
        }
        let side = c.place(PlacementKind::Feed, 0., 250.);
        let other = c.place(Heater, 300., 250.);
        c.commit_edit(wire(&side, &other));
        c.commit_edit(outlet(&other));
        c.specify(&side, RECIPE);
        c.choose(&other, Mode::Duty);
        change_duty(&mut c, &other, "25 kW");
        c.ok(ResumeAuto);
        c.settle();
        check_duty(&c, &heater, 35_000.);
        let before = c.view.clone();
        let task = manual(&c, &heater).unwrap();
        let id = trial(&mut c, &task);
        let watts = c.w.heater_candidate(&task, &id).unwrap().duty_w();
        let replaced = c.w.preview_heater(&task, &id).unwrap();
        let preview = c.w.preview_heater(&task, &id).unwrap();
        let diff = preview.difference();
        assert_eq!(diff.product, product(&c, &heater));
        assert_eq!(diff.before_w, 35_000.);
        assert_eq!(diff.after_w, watts);
        assert_eq!(diff.delta_w(), watts - 35_000.);
        assert_eq!(diff.margins_w(), (watts, 50_000. - watts));
        assert_ne!(watts, watts.round());
        assert_eq!(diff.bounds_w, (0., 50_000.));
        assert_eq!(diff.outlet_pressure_pa, pressure);
        assert_eq!(diff.target_k, 357.);
        assert_eq!(diff.residual_k, diff.actual_k - diff.target_k);
        assert!(diff.residual_k.abs() <= 1e-4);
        assert!(c.w.adopt_heater(&task, &replaced).is_err());
        c.ok(GetSnapshot);
        assert_eq!(before, c.view);
        assert_eq!(&c.w.adopt_heater(&task, &preview).unwrap(), diff);
        assert!(c.w.adopt_heater(&task, &preview).is_err());
        assert!(c.w.heater_candidate(&task, &id).is_none());
        c.ok(GetSnapshot);
        assert!(c.view.result.is_none());
        assert_eq!(c.view.controls.mode, RunMode::Paused);
        assert_eq!(duty(&c, &heater), watts);
        assert_eq!(duty(&c, &other), 25_000.);
        let node =
            &c.w.project
                .as_ref()
                .unwrap()
                .app
                .workspace
                .document
                .flowsheet
                .units[&rf_types::UnitId::from(heater.as_str())];
        assert_eq!(node.parameters.outlet_pressure_pa, pressure);
        assert!(node.parameters.outlet_temperature_k.is_none());
        c.back();
        assert_eq!(c.view.graph, before.graph);
        c.forward();
        assert_eq!(duty(&c, &heater), watts);
        assert!(c.w.preview_heater(&task, &id).is_err());
        c.quiet_model();
    }
}

#[test]
fn identical_zero_consumes_once_without_pruning_redo_or_erasing_the_current_result() {
    let (mut c, _, heater, _) = paused_train();
    change_duty(&mut c, &heater, "0 W");
    change_duty(&mut c, &heater, "35 kW");
    c.back();
    c.ok(ResumeAuto);
    c.settle();
    c.ok(PauseAuto);
    let old = check_duty(&c, &heater, 0.);
    let before = c.view.clone();
    let mut task = manual(&c, &heater).unwrap();
    task.edit(|s| s.replace(Target, "330 K"));
    let id = trial(&mut c, &task);
    let dismissed = c.w.preview_heater(&task, &id).unwrap();
    assert!(c.w.dismiss_heater_preview(&dismissed));
    assert!(c.w.adopt_heater(&task, &dismissed).is_err());
    let preview = c.w.preview_heater(&task, &id).unwrap();
    assert!(!c.w.adopt_heater(&task, &preview).unwrap().changes_plan());
    assert!(c.w.heater_candidate(&task, &id).is_none());
    assert!(c.w.adopt_heater(&task, &preview).is_err());
    c.ok(GetSnapshot);
    assert_eq!(before, c.view);
    assert_eq!(old, check_duty(&c, &heater, 0.));
    c.forward();
    assert_eq!(duty(&c, &heater), 35_000.);
}

#[test]
fn both_review_boundaries_reopen_the_original_files_and_reject_restored_bytes() {
    let (mut c, _, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let files =
        c.w.project
            .as_ref()
            .unwrap()
            .binding
            .as_ref()
            .unwrap()
            .package()
            .files()
            .clone();
    let before = c.view.clone();
    for path in [&files.manifest, &files.payload] {
        for confirming in [false, true] {
            let id = trial(&mut c, &task);
            let preview = confirming.then(|| c.w.preview_heater(&task, &id).unwrap());
            let bytes = fs::read(path).unwrap();
            fs::write(path, b"{}").unwrap();
            let error = if let Some(preview) = preview {
                c.w.adopt_heater(&task, &preview).unwrap_err()
            } else {
                c.w.preview_heater(&task, &id).unwrap_err()
            };
            fs::write(path, bytes).unwrap();
            assert!(matches!(error, HeaterActionError::Package(_)));
            assert!(c.w.preview_heater(&task, &id).is_err());
            c.ok(GetSnapshot);
            assert_eq!(before, c.view);
        }
    }
}

#[test]
fn changing_the_task_or_starting_an_edit_revokes_the_review() {
    let (mut c, feed, heater, _) = paused_train();
    let mut task = manual(&c, &heater).unwrap();
    let id = trial(&mut c, &task);
    let preview = c.w.preview_heater(&task, &id).unwrap();
    task.edit(|s| s.replace(Target, "358 K"));
    task.edit(|s| s.replace(Target, "357 K"));
    assert!(c.w.adopt_heater(&task, &preview).is_err());
    let id = trial(&mut c, &task);
    let preview = c.w.preview_heater(&task, &id).unwrap();
    c.set_cell(&feed, FeedTarget::Temperature, "1e-");
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    assert!(c.w.adopt_heater(&task, &preview).is_err());
    assert_eq!(duty(&c, &heater), 35_000.);
}
