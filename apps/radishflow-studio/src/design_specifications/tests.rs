use super::*;
use crate::{
    StudioProjectOpen, WorkspaceSolveService,
    qs1_test_support::{select, write},
    qs2_test_support::{cross_case, explicit_plan},
    qs3_test_support::{case, explicit},
    read_studio_project_with_support,
    test_support::{
        OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID as ID,
        build_official_binary_hydrocarbon_in_memory_provider as provider,
    },
};
use rf_property_package::{PropertyPackageProvider, prepare_local_context};
use rf_solver::equation_oriented::{EquationBinding, MaterialPort, ProductTarget, VariableBinding};
use rf_store::project_v4::FlowPlanSupport;
use rf_types::units::MeasurementUnit::{MolePerMole, MolePercent, Pascal};
use rf_ui::{
    flow_plan::FlowPlanDraft,
    variable_browser::{ObjectId, VariableField},
};
use std::{
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

pub(super) fn basis() -> DesignBasis {
    let context =
        prepare_local_context(provider(ID).load_package(ID, UNIX_EPOCH).unwrap()).unwrap();
    DesignBasis::from_context(&context)
}

pub(super) fn host<'a>(app: &'a AppState, basis: &'a DesignBasis) -> Host<'a> {
    Host {
        app,
        access: FlowEditAccess::Editable,
        worker_busy: false,
        basis: Some(basis),
        now: UNIX_EPOCH,
    }
}

pub(super) fn example(name: &str) -> AppState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/flowsheets")
        .join(format!("fixed-tp-{name}-binary-hydrocarbon.rfproj.json"));
    let StudioProjectOpen::Editable(app) =
        read_studio_project_with_support(&path, FlowPlanSupport::ProductComposition).unwrap()
    else {
        panic!("editable sample expected")
    };
    *app
}

pub(super) fn run(app: &mut AppState) {
    WorkspaceSolveService::new()
        .run_with_property_package(app, &provider(ID), ID)
        .unwrap();
}

pub(super) fn configured(app: &AppState) -> DesignTask {
    let mut task = DesignTask::new(app);
    task.edit(|s| s.target = CompositionInput::parse("35", MolePercent));
    task
}

fn blocked(task: &DesignTask, host: Host<'_>, field: Field, reason: Reason) {
    let issue = task.preflight(host).into_checked().unwrap_err();
    assert_eq!((issue.field, issue.reason), (field, reason), "{issue:?}");
}

#[test]
fn forward_uses_the_live_producer_only_and_keeps_the_target_empty() {
    let b = basis();
    for mut app in [example("cross-recycle"), case(false)] {
        assert_eq!(
            DesignTask::from_forward_result(host(&app, &b))
                .unwrap_err()
                .reason,
            Reason::NoCurrentForwardResult
        );
        run(&mut app);
        let before = app.workspace.clone();
        let (mut task, reading) = DesignTask::from_forward_result(host(&app, &b)).unwrap();
        assert!((reading - 13.0 / 35.0).abs() < 1e-12);
        assert_eq!(task.settings().target, CompositionInput::Empty);
        blocked(
            &task,
            host(&app, &b),
            Field::TargetValue,
            Reason::MissingTarget,
        );
        task.edit(|s| s.target = CompositionInput::parse("35", MolePercent));
        let ready = task.preflight(host(&app, &b)).into_checked().unwrap();
        assert_eq!(ready.original(), before.flow_plan.current());
        assert_eq!(
            ready.start_plan(),
            match before.flow_plan.current() {
                FlowPlanConfiguration::Simultaneous(_) => StartPlan::ForwardModular,
                _ => StartPlan::ForwardEquation,
            }
        );
        assert_eq!((ready.original_alpha(), ready.fixed_beta()), (0.6, 0.25));
        assert_eq!(ready.dimensions(), (29, 29));
        assert_eq!(ready.fresh_total_mol_s(), 5.0);
        assert_eq!(
            ready.expected_backend(),
            rf_solver::equation_oriented::INVERSE_BACKEND
        );
        assert_eq!(ready.options().contract_versions(), (2, 2));
        assert_eq!(ready.tolerance_mol_mol(), 1e-10);
        assert_eq!(app.workspace, before);
        run(&mut app);
        blocked(
            &task,
            host(&app, &b),
            Field::ForwardResult,
            Reason::NoCurrentForwardResult,
        );
        assert!(ready.recheck(&task, host(&app, &b)).is_err());
        let (mut fresh, _) = DesignTask::from_forward_result(host(&app, &b)).unwrap();
        fresh.edit(|s| s.target = CompositionInput::MolPerMol(0.35));
        change_alpha(&mut app);
        blocked(
            &fresh,
            host(&app, &b),
            Field::ForwardResult,
            Reason::NoCurrentForwardResult,
        );
    }
}

pub(super) fn change_alpha(app: &mut AppState) {
    write(
        app,
        ObjectId::Unit("splitter-1".into()),
        VariableField::OutletASplitFraction,
        0.61,
    );
}

#[test]
fn applied_composition_imports_exact_options_and_rejects_other_specs() {
    let b = basis();
    let mut app = example("product-composition");
    let task = DesignTask::new(&app);
    let before = app.workspace.clone();
    let ready = task.preflight(host(&app, &b)).into_checked().unwrap();
    assert_eq!(ready.start_plan(), StartPlan::AppliedComposition);
    assert_eq!(task.settings().target.mol_mol(), Ok(0.35));
    assert_eq!(
        FlowPlanConfiguration::EquationOriented(ready.options().clone()),
        *ready.original()
    );
    assert_eq!(app.workspace, before);
    run(&mut app);
    assert!(DesignTask::from_forward_result(host(&app, &b)).is_err());
    let other = case(true);
    blocked(
        &configured(&other),
        host(&other, &b),
        Field::Plan,
        Reason::ConflictingSpecification,
    );
}

#[test]
fn equivalent_units_preserve_identity_but_invalid_edits_and_reverts_do_not() {
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let mut task = configured(&app);
    let checked = task.preflight(h).into_checked().unwrap();
    assert_eq!(task.settings().target.display(MolePercent), Ok(35.0));
    task.edit(|s| s.target = CompositionInput::parse("0.35", MolePerMole));
    checked.recheck(&task, h).unwrap();
    for (text, unit, reason) in [
        (" ", MolePercent, Reason::MissingTarget),
        ("35", Pascal, Reason::WrongUnit),
        ("bad", MolePercent, Reason::InvalidNumber),
        ("NaN", MolePerMole, Reason::InvalidNumber),
        ("inf", MolePercent, Reason::InvalidNumber),
        ("-0.1", MolePerMole, Reason::OutsideFraction),
        ("101", MolePercent, Reason::OutsideFraction),
    ] {
        task.edit(|s| s.target = CompositionInput::parse(text, unit));
        blocked(&task, h, Field::TargetValue, reason);
        assert!(checked.recheck(&task, h).is_err());
    }
    for text in ["0", "100", "45", "35"] {
        task.edit(|s| s.target = CompositionInput::parse(text, MolePercent));
        let ready = task.preflight(h).into_checked().unwrap();
        let Some(ProductTarget::MoleFraction(t)) = &ready.options().target else {
            panic!()
        };
        assert_eq!(t.value_mol_mol, text.parse::<f64>().unwrap() / 100.0);
        assert!(checked.recheck(&task, h).is_err());
    }
}

#[test]
fn strategies_report_distinct_gaps_without_fallback_or_erasing_settings() {
    let app = case(false);
    let b = basis();
    let mut task = configured(&app);
    let original = task.settings().clone();
    for (strategy, reason) in [
        (Strategy::SequentialModular, Reason::MissingOuterSearch),
        (Strategy::SimultaneousModular, Reason::RequiresFixedSplit),
        (Strategy::Mixed, Reason::MissingMixedAssembly),
    ] {
        task.edit(|s| s.strategy = strategy);
        let p = task.preflight(host(&app, &b));
        assert_eq!(p.model(), DesignModel::Qs3Composition);
        assert_eq!(
            p.capability(Strategy::EquationOriented),
            Capability::Available
        );
        assert_eq!(
            p.capability(strategy),
            Capability::Unsupported(Issue::new(Field::Strategy, reason))
        );
        assert_eq!(p.into_checked().unwrap_err().reason, reason);
    }
    task.edit(|s| s.strategy = Strategy::EquationOriented);
    assert_eq!(task.settings(), &original);
    let app = crate::blank_pr76_app("pr76", "pr76", UNIX_EPOCH);
    let p = configured(&app).preflight(Host {
        basis: None,
        ..host(&app, &b)
    });
    assert_eq!(
        p.capability(Strategy::EquationOriented),
        Capability::Unsupported(Issue::new(Field::Model, Reason::UnsupportedModel))
    );
}

mod eligibility;
mod network;
