//! Drive the authoring host through real model edits. Preflight itself never
//! borrows the workbench mutably or starts a calculation.
mod adoption;
mod desktop;
mod guards;
mod scheduling;
mod trials;
mod vapor;

use super::*;
use crate::design_specifications::{
    Capability, DesignModel, Strategy,
    heater::{
        HeaterField::{Lower, Target, Upper},
        HeaterIssue, HeaterOutlet, HeaterTask, TemperatureSource,
    },
};

fn configure(task: &mut HeaterTask) {
    task.edit(|s| {
        s.replace(Target, "357 K");
        s.replace(Lower, "0 W");
        s.replace(Upper, "50 kW");
    });
}

fn manual(c: &Client, heater: &str) -> Result<HeaterTask, HeaterIssue> {
    let mut task = c.w.heater_task(heater.into())?;
    configure(&mut task);
    Ok(task)
}

fn product(c: &Client, heater: &str) -> HeaterOutlet {
    HeaterOutlet {
        unit: heater.into(),
        port: "outlet".into(),
        stream: c.bound(heater, "outlet").unwrap().into(),
    }
}

fn paused_train() -> (Client, String, String, String) {
    let (mut c, feed, heater, valve) = train();
    c.ok(PauseAuto);
    change_duty(&mut c, &heater, "35 kW");
    c.quiet_model();
    (c, feed, heater, valve)
}

#[test]
fn manual_target_checks_without_a_result_and_never_falls_back_to_another_strategy() {
    let (mut c, _, heater, _) = paused_train();
    let before = c.model().clone();
    let history = c.view.controls.history_id.clone();
    assert!(
        c.w.heater_task_from_result("missing", product(&c, &heater))
            .is_err()
    );
    let mut task = manual(&c, &heater).unwrap();
    let report = task.preflight(&c.w);
    assert_eq!(report.model(), DesignModel::Pr76Heater);
    assert_eq!(
        report.capability(Strategy::SequentialModular),
        Capability::Available
    );
    for strategy in [
        Strategy::EquationOriented,
        Strategy::SimultaneousModular,
        Strategy::Mixed,
    ] {
        assert!(matches!(
            report.capability(strategy),
            Capability::Unsupported(_)
        ));
    }
    let checked = report.into_checked().unwrap();
    assert!(
        checked
            .recheck(&manual(&c, &heater).unwrap(), &c.w)
            .is_err()
    );
    assert_eq!(checked.original_duty_w(), 35_000.);
    assert_eq!(checked.target_k(), 357.);
    assert_eq!(checked.bounds_w(), (0., 50_000.));
    checked.recheck(&task, &c.w).unwrap();
    task.edit(|s| s.strategy = Strategy::EquationOriented);
    assert!(task.preflight(&c.w).into_checked().is_err());
    task.edit(|s| s.strategy = Strategy::SequentialModular);
    assert!(checked.recheck(&task, &c.w).is_err());
    let next = task.preflight(&c.w).into_checked().unwrap();
    task.edit(|s| s.replace(Target, "35e-"));
    assert!(task.preflight(&c.w).into_checked().is_err());
    task.edit(|s| s.replace(Target, "357 K"));
    assert!(next.recheck(&task, &c.w).is_err());
    task.preflight(&c.w).into_checked().unwrap();
    c.ok(GetSnapshot);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert_eq!(c.view.controls.history_id, history);
    assert_eq!(c.model(), &before);
    c.quiet_model();
}

#[test]
fn plan_only_edit_then_undo_cannot_revive_a_check_even_without_a_result() {
    let (mut c, _, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let graph = c.model().clone();
    change_duty(&mut c, &heater, "40 kW");
    assert!(checked.recheck(&task, &c.w).is_err());
    c.back();
    assert_eq!(c.model(), &graph);
    assert!(checked.recheck(&task, &c.w).is_err());
    c.quiet_model();
}

#[test]
fn result_import_uses_the_actual_heater_outlet_and_rejects_a_replayed_plan() {
    let (mut c, _, heater, _) = paused_train();
    let manual_task = manual(&c, &heater).unwrap();
    c.ok(ResumeAuto);
    wait_for_worker(&c, Phase::Solving);
    assert!(manual_task.preflight(&c.w).into_checked().is_err());
    c.settle();
    let first = check_duty(&c, &heater, 35_000.);
    let (mut task, observed) =
        c.w.heater_task_from_result(&first, product(&c, &heater))
            .unwrap();
    let outlet = c.bound(&heater, "outlet").unwrap();
    let product = task.settings().product.clone();
    assert_eq!(product.unit.as_str(), heater);
    assert_eq!(product.port, "outlet");
    assert_eq!(product.stream.as_str(), outlet);
    assert_eq!(task.settings().release.as_str(), heater);
    let streams = &c.view.result.as_ref().unwrap().readings.streams;
    assert_eq!(
        observed,
        streams
            .iter()
            .find(|s| s.id == outlet)
            .unwrap()
            .temperature_k
    );
    assert!(task.settings().input(Target).text().is_empty());
    configure(&mut task);
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let revision = c.model().revision;
    change_duty(&mut c, &heater, "40 kW");
    c.settle();
    check_duty(&c, &heater, 40_000.);
    assert!(checked.recheck(&task, &c.w).is_err());
    c.back();
    c.settle();
    assert_eq!(c.model().revision, revision);
    assert_ne!(first, check_duty(&c, &heater, 35_000.));
    assert!(checked.recheck(&task, &c.w).is_err());
    assert!(task.preflight(&c.w).into_checked().is_err());
    assert_eq!(
        c.w.heater_task_from_result(&first, product.clone())
            .unwrap_err(),
        HeaterIssue::NoCurrentForwardResult
    );
    let latest = check_duty(&c, &heater, 35_000.);
    let (mut fresh, restored) = c.w.heater_task_from_result(&latest, product).unwrap();
    assert_eq!(observed, restored);
    configure(&mut fresh);
    fresh.preflight(&c.w).into_checked().unwrap();
}

#[test]
fn a_pending_spec_blocks_preflight_and_same_package_confirmation_revokes_the_check() {
    let (mut c, feed, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    c.set_cell(&feed, FeedTarget::Temperature, "1e-");
    assert_eq!(c.view.controls.preflight.as_ref().unwrap().status, Draft);
    assert!(matches!(
        task.preflight(&c.w).capability(Strategy::SequentialModular),
        Capability::MissingRequirements(_)
    ));
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let graph = c.model().clone();
    let package = c.view.package.bound.clone().unwrap();
    c.select_basis(&ALL);
    assert_eq!(c.model(), &graph);
    assert_eq!(c.view.package.bound.as_ref(), Some(&package));
    assert!(checked.recheck(&task, &c.w).is_err());
    let task = manual(&c, &heater).unwrap();
    let checked = task.preflight(&c.w).into_checked().unwrap();
    c.upgrade();
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(c.view.controls.preflight.as_ref().unwrap().binding, Missing);
    assert!(
        matches!(manual(&c, &heater).unwrap().preflight(&c.w).into_checked(),
        Err(HeaterIssue::Model(check)) if check.binding == Missing)
    );
    c.select_basis(&ALL);
    assert!(checked.recheck(&task, &c.w).is_err());
    manual(&c, &heater)
        .unwrap()
        .preflight(&c.w)
        .into_checked()
        .unwrap();
    c.quiet_model();
}

#[test]
fn only_the_selected_duty_heaters_own_outlet_can_be_the_target() {
    let sample = Client::confirmed();
    assert!(sample.w.heater_task("u-heater".into()).is_err());
    assert!(
        sample
            .w
            .heater_task_from_result(
                "old",
                HeaterOutlet {
                    unit: "u-heater".into(),
                    port: "outlet".into(),
                    stream: "s-heated".into(),
                }
            )
            .is_err()
    );
    let (mut c, _, heater, valve) = paused_train();
    let mut task = manual(&c, &heater).unwrap();
    let product = task.settings().product.clone();
    task.edit(|s| s.product.stream = c.bound(&valve, "outlet").unwrap().into());
    assert!(task.preflight(&c.w).into_checked().is_err());
    task.edit(|s| {
        s.product = product.clone();
        s.product.port = "inlet".into();
    });
    assert!(task.preflight(&c.w).into_checked().is_err());
    task.edit(|s| {
        s.product = product;
        s.release = valve.as_str().into();
    });
    assert!(task.preflight(&c.w).into_checked().is_err());
    c.choose(&heater, Mode::Temperature);
    c.replace_equipment(&heater, Temperature, "350 K");
    c.submit_unit(&heater);
    assert_eq!(c.view.controls.preflight.as_ref().unwrap().status, Ready);
    assert_eq!(
        manual(&c, &heater)
            .unwrap()
            .preflight(&c.w)
            .into_checked()
            .unwrap_err(),
        HeaterIssue::DutyModeRequired(heater.as_str().into())
    );
}

#[test]
fn heater_readiness_waits_for_the_current_feed_source_review() {
    let (mut c, feed, heater, _) = paused_train();
    let other = c.place(PlacementKind::Feed, -200., 200.);
    let stream = c.bound(&feed, "outlet").unwrap().to_owned();
    c.commit_edit(TopologyEdit::DeleteUnit { unit_id: feed });
    c.commit_edit(topology::bind(&stream, &other, &heater));
    let graph = c.model().clone();
    assert_eq!(
        c.view.controls.preflight.as_ref().unwrap().status,
        PreflightStatus::Review
    );
    assert!(
        matches!(manual(&c, &heater).unwrap().preflight(&c.w).into_checked(),
        Err(HeaterIssue::Model(check)) if check.issues.iter().any(|i| i.category == PreflightStatus::Review &&
            i.stream_id.as_ref() == Some(&stream) && i.unit_id.as_ref() == Some(&other)))
    );
    let review = &c.view.controls.basis.as_ref().unwrap().reviews[0];
    assert_eq!(review.stream_id, stream);
    c.ok(ConfirmFeedReview {
        review_id: review.review_id.clone().unwrap(),
    });
    assert_eq!(c.model(), &graph);
    manual(&c, &heater)
        .unwrap()
        .preflight(&c.w)
        .into_checked()
        .unwrap();
    c.quiet_model();
}

#[test]
fn exact_units_and_cp_limits_are_checked_without_solving_or_clamping_power() {
    use rf_types::units::MeasurementUnit::{Celsius, Kelvin, Kilowatt, Watt};
    let (c, _, heater, _) = paused_train();
    let mut task = manual(&c, &heater).unwrap();
    task.edit(|s| {
        s.replace(Target, "300 K");
        s.replace(Lower, "-2 kW");
        s.replace(Upper, "0 W");
    });
    let checked = task.preflight(&c.w).into_checked().unwrap();
    assert_eq!(checked.bounds_w(), (-2000., 0.));
    task.edit(|s| {
        s.select(Target, Celsius).unwrap();
        s.select(Lower, Watt).unwrap();
        s.select(Upper, Kilowatt).unwrap();
        assert!(s.select(Target, Watt).is_err());
    });
    checked.recheck(&task, &c.w).unwrap();
    assert_eq!(
        task.preflight(&c.w).into_checked().unwrap().target_k(),
        300.
    );
    // An explicitly selected unit must agree with any typed suffix.
    task.edit(|s| s.replace(Target, "300 K"));
    assert!(matches!(
        task.preflight(&c.w).into_checked(),
        Err(HeaterIssue::Input(
            Target,
            rf_ui::NumericEditError::Invalid(_)
        ))
    ));
    task.edit(|s| {
        s.replace(Target, "26.85 °C");
        s.select(Target, Kelvin).unwrap();
    });
    assert!(checked.recheck(&task, &c.w).is_err());
    task.edit(|s| s.replace(Target, "1000 K"));
    assert_eq!(
        task.preflight(&c.w).into_checked().unwrap().target_k(),
        1000.
    );
    for value in ["299 K", "1001 K"] {
        task.edit(|s| s.replace(Target, value));
        assert!(matches!(task.preflight(&c.w).into_checked(),
            Err(HeaterIssue::OutsideCpDomain {
                source: TemperatureSource::Target, domain_k, ..
            }) if domain_k == (300.0..=1000.0)));
    }
    let mut task = manual(&c, &heater).unwrap();
    task.edit(|s| s.replace(Target, "83.85 °C"));
    assert_eq!(
        task.preflight(&c.w).into_checked().unwrap().target_k(),
        357.
    );
    for (field, text) in [
        (Target, ""),
        (Target, "0 K"),
        (Lower, "4 K"),
        (Upper, "inf"),
        (Upper, "3e999 W"),
        (Target, "40 kW"),
    ] {
        configure(&mut task);
        task.edit(|s| s.replace(field, text));
        assert_eq!(task.settings().input(field).text(), text);
        assert!(matches!(task.preflight(&c.w).into_checked(),
            Err(HeaterIssue::Input(f, _)) if f == field));
    }
    configure(&mut task);
    for upper in ["0 W", "-1 W"] {
        task.edit(|s| s.replace(Upper, upper));
        assert_eq!(
            task.preflight(&c.w).into_checked().unwrap_err(),
            HeaterIssue::UnorderedInterval
        );
    }
    c.quiet_model();
}

#[test]
fn a_clean_paste_preview_and_an_out_of_domain_feed_are_separate_blockers() {
    let (mut c, feed, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let PasteFeed {
        edit: PasteEdit::Accept { preview_id, .. },
        ..
    } = c.paste_choice(&feed, RECIPE, 0)
    else {
        unreachable!()
    };
    assert_eq!(c.view.controls.pending_drafts, 0);
    assert_eq!(
        task.preflight(&c.w).into_checked().unwrap_err(),
        HeaterIssue::PendingReview
    );
    c.ok(c.paste_action(&feed, PasteEdit::Cancel { preview_id }));
    task.preflight(&c.w).into_checked().unwrap();
    c.set_cell(&feed, FeedTarget::Temperature, "299");
    c.apply(Feed);
    let task = manual(&c, &heater).unwrap();
    assert!(matches!(task.preflight(&c.w).into_checked(),
        Err(HeaterIssue::OutsideCpDomain { source: TemperatureSource::Feed(id), .. })
            if id.as_str() == feed));
    c.quiet_model();
}

#[test]
fn a_second_heater_has_its_own_observation_and_release_even_in_the_same_run() {
    let (mut c, _, first, _) = paused_train();
    let side = c.place(PlacementKind::Feed, 0., 250.);
    let second = c.place(Heater, 300., 250.);
    c.commit_edit(wire(&side, &second));
    c.commit_edit(outlet(&second));
    c.specify(&side, RECIPE);
    c.choose(&second, Mode::Duty);
    change_duty(&mut c, &second, "25 kW");
    c.ok(ResumeAuto);
    c.settle();
    let run = check_duty(&c, &first, 35_000.);
    assert_eq!(check_duty(&c, &second, 25_000.), run);
    let a = product(&c, &first);
    let b = product(&c, &second);
    let (_, ta) = c.w.heater_task_from_result(&run, a.clone()).unwrap();
    let (mut task, tb) = c.w.heater_task_from_result(&run, b.clone()).unwrap();
    assert!(ta > tb);
    configure(&mut task);
    let checked = task.preflight(&c.w).into_checked().unwrap();
    assert_eq!(checked.product(), &b);
    assert_eq!(checked.original_duty_w(), 25_000.);
    task.edit(|s| s.release = a.unit.clone());
    assert_eq!(
        task.preflight(&c.w).into_checked().unwrap_err(),
        HeaterIssue::InvalidRelease(a.unit.clone())
    );
    task.edit(|s| s.product = a);
    assert_eq!(
        task.preflight(&c.w).into_checked().unwrap_err(),
        HeaterIssue::NoCurrentForwardResult
    );
    assert_eq!(check_duty(&c, &second, 25_000.), run);
}

#[test]
fn a_supported_method_does_not_override_an_unsupported_component_subset() {
    let mut c = fresh();
    c.create_blank("反算组分子集");
    let feed = c.place(PlacementKind::Feed, 0., 0.);
    let heater = c.place(Heater, 300., 0.);
    c.commit_edit(wire(&feed, &heater));
    c.commit_edit(outlet(&heater));
    c.select_basis(&["comp-a", "comp-b"]);
    c.specify(&feed, "50\t50");
    c.choose(&heater, Mode::Duty);
    change_duty(&mut c, &heater, "35 kW");
    let report = manual(&c, &heater).unwrap().preflight(&c.w);
    assert!(matches!(report.capability(Strategy::SequentialModular),
        Capability::Unsupported(HeaterIssue::Model(check))
            if check.components == PreflightStatus::Unsupported
            && check.binding == Ready && check.method == Ready && check.parameters == Ready));
    assert!(report.into_checked().is_err());
    c.quiet_model();
}
