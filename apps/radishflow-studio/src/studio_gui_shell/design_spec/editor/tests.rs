use super::*;
use radishflow_studio::{
    StudioProjectOpen, design_specifications::Host, flow_actions::FlowEditAccess,
    flow_plan_actions::execute_flow_plan_action, read_studio_project_with_support,
};
use rf_solver::equation_oriented::{ExplicitEquationScales, assemble};
use rf_ui::flow_plan::{FlowPlanCommand, FlowPlanEditContext};
use std::{path::Path, time::UNIX_EPOCH};

fn project() -> AppState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../examples/flowsheets/fixed-tp-product-composition-binary-hydrocarbon.rfproj.json",
    );
    let StudioProjectOpen::Editable(app) = read_studio_project_with_support(
        &path,
        rf_store::project_v4::FlowPlanSupport::ProductComposition,
    )
    .unwrap() else {
        panic!("expected editable example");
    };
    *app
}

fn forward_with_scales() -> AppState {
    let mut app = project();
    let FlowPlanConfiguration::EquationOriented(mut plan) =
        app.workspace.flow_plan.current().clone()
    else {
        panic!("expected EO plan");
    };
    plan.target = None;
    plan.released = None;
    plan.scales = None;
    let system = assemble(&app.workspace.document.flowsheet, &plan).unwrap();
    plan.scales = Some(ExplicitEquationScales {
        variables: system
            .variables()
            .iter()
            .cloned()
            .map(|x| (x, 2.0))
            .collect(),
        equations: system
            .equations()
            .iter()
            .cloned()
            .map(|x| (x, 5.0))
            .collect(),
    });
    let context = FlowPlanEditContext::capture(&app.workspace);
    execute_flow_plan_action(
        &mut app,
        FlowEditAccess::Editable,
        &context,
        FlowPlanCommand::Apply(FlowPlanConfiguration::EquationOriented(plan)),
    )
    .unwrap();
    app
}

struct Form {
    ctx: egui::Context,
    app: AppState,
    task: DesignTask,
    editor: Editor,
    locale: StudioShellLocale,
}

impl Form {
    fn new(app: AppState, locale: StudioShellLocale) -> Self {
        let task = DesignTask::new(&app);
        let editor = Editor::new(&task);
        Self {
            ctx: egui::Context::default(),
            app,
            task,
            editor,
            locale,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> bool {
        let check = self.task.preflight(Host {
            app: &self.app,
            access: FlowEditAccess::Editable,
            worker_busy: false,
            basis: None,
            now: UNIX_EPOCH,
        });
        let caps = Strategy::ALL.map(|s| check.capability(s));
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(316.0, 1500.0),
            )),
            events,
            ..Default::default()
        };
        let mut edited = false;
        let _ = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let right = ui.max_rect().right();
                edited |= self
                    .editor
                    .show(ui, self.locale, &self.app, &mut self.task, Some(&caps));
                assert!(ui.min_rect().right() <= right + 1.0, "{:?}", ui.min_rect());
            });
        });
        edited
    }

    fn replace(&mut self, field: Field, name: &str, value: &str) {
        self.editor.focus(field);
        assert!(!self.frame(vec![]));
        assert_eq!(self.ctx.memory(|m| m.focused()), Some(input_id(name)));
        let select_all = |pressed| egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        assert!(self.frame(vec![
            select_all(true),
            egui::Event::Text(value.into()),
            select_all(false),
        ]));
        assert!(!self.frame(vec![]));
        assert_eq!(self.ctx.memory(|m| m.focused()), Some(input_id(name)));
    }
}

#[test]
fn switching_units_keeps_the_task_and_invalid_text_is_never_reinterpreted() {
    let mut form = Form::new(project(), StudioShellLocale::En);
    let imported = form.task.settings().clone();
    assert_eq!(form.editor.target, "35");
    form.editor
        .change_unit(&imported.target, MeasurementUnit::MolePerMole);
    assert_eq!(form.editor.target, "0.35");
    assert!(!form.frame(vec![]));
    assert_eq!(form.task.settings(), &imported);
    form.replace(Field::TargetValue, "target", "1e-");
    let invalid = &form.task.settings().target;
    let issue = invalid.mol_mol().unwrap_err();
    assert!(issue_text(StudioShellLocale::En, &issue).contains("Target value"));
    assert!(issue_text(StudioShellLocale::ZhCn, &issue).contains("目标值"));
    form.editor
        .change_unit(invalid, MeasurementUnit::MolePercent);
    assert_eq!(form.editor.unit, MeasurementUnit::MolePerMole);
    assert_eq!(form.editor.target, "1e-");
    form.replace(Field::TargetValue, "target", "0.36");
    assert_eq!(
        form.task.settings().target,
        CompositionInput::MolPerMol(0.36)
    );
}

#[test]
fn partial_bounds_and_iterations_never_reuse_the_applied_values() {
    let mut form = Form::new(project(), StudioShellLocale::ZhCn);
    let original = form.app.workspace.clone();
    form.replace(Field::Lower, "lower", "-");
    assert!(form.task.settings().release.lower.is_nan());
    form.replace(Field::Lower, "lower", "0.1");
    form.replace(Field::Upper, "upper", "0.8");
    form.replace(Field::Iterations, "iterations", "3.4");
    assert_eq!(form.task.settings().release.max_iterations, 0);
    assert_eq!(form.editor.iterations, "3.4");
    form.replace(Field::Iterations, "iterations", "48");
    let release = &form.task.settings().release;
    assert_eq!(
        (release.lower, release.upper, release.max_iterations),
        (0.1, 0.8, 48)
    );
    assert_eq!(original, form.app.workspace);
}

#[test]
fn forward_scales_focus_the_missing_column_then_the_composition_row() {
    let mut form = Form::new(forward_with_scales(), StudioShellLocale::En);
    assert_eq!(form.task.settings().target, CompositionInput::Empty);
    assert_eq!(form.task.settings().added_scales, None);
    form.replace(Field::TargetValue, "target", "35");
    assert_eq!(
        form.task.settings().target,
        CompositionInput::MolPerMol(0.35)
    );
    form.replace(Field::Scales, "parameter-scale", "0.2");
    assert!(
        form.task
            .settings()
            .added_scales
            .unwrap()
            .composition_row_mol_s
            .is_nan()
    );
    form.replace(Field::Scales, "row-scale", "1.5");
    assert_eq!(
        form.task.settings().added_scales,
        Some(AddedScales {
            parameter: 0.2,
            composition_row_mol_s: 1.5,
        })
    );
}
