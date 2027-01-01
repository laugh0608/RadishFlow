//! Exercise the same project reader, background owner, design actions and save
//! dispatcher as the desktop. The independent CLI receives only the saved file.
use super::*;
use radishflow_studio::{
    StudioBackgroundRunAction as Action, StudioDocumentLifecycleCommand, StudioGuiEvent,
    StudioGuiPlatformHost, StudioGuiWindowLayoutScope, StudioProjectOpen, StudioRunOwner,
    StudioRuntimeConfig, StudioRuntimeEntitlementPreflight, StudioRuntimeTrigger,
    design_specifications::{
        CompositionInput, StartPlan,
        desktop::{Command as Step, Request, Session, SharedSession},
        forward::{Restoration, TargetComparison},
    },
    flow_actions::FlowEditAccess,
    read_studio_project_for_review,
};
use rf_ui::result_query::{FlowExecutionEvidence, FlowResultView};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

pub(super) struct Evidence {
    pub alpha: f64,
    pub comparison: TargetComparison,
    pub execution: FlowExecutionEvidence,
    pub revision: u64,
}

fn perform(host: &mut StudioGuiPlatformHost, task: &SharedSession, command: Step) {
    let send = |host: &mut StudioGuiPlatformHost, step| {
        let request = Request::new(task, step, FlowEditAccess::Editable, false);
        host.background_run_action(Action::Design(request)).unwrap();
    };
    send(host, command);
    let start = Instant::now();
    while task.borrow().busy() {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{command:?} did not settle"
        );
        std::thread::sleep(Duration::from_millis(1));
        send(host, Step::Poll);
    }
    let s = task.borrow();
    assert!(s.problem().is_none(), "{command:?} {:?}", s.problem());
    assert!(!s.cancelled());
}

pub(super) fn save_forward(f: &Fixture, case: Case, target: f64) -> Evidence {
    let config = StudioRuntimeConfig {
        project_path: f.root.join(SOURCE),
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
        ..Default::default()
    };
    let StudioProjectOpen::Editable(app) =
        read_studio_project_for_review(&config.project_path).unwrap()
    else {
        panic!("expected editable public example")
    };
    let mut host = StudioGuiPlatformHost::from_project_app(&config, *app).unwrap();
    // Register the logical document owner only. No native window is created.
    host.dispatch_event(StudioGuiEvent::OpenWindowRequested)
        .unwrap();
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    host.background_run_action(Action::Install(owner.clone()))
        .unwrap();
    let input = host.modeling_inputs();
    let task = Session::new(input);
    let original = input.workspace.document.clone();
    let initial_plan = input.workspace.flow_plan.current().clone();
    assert_eq!(
        task.borrow().task().settings().target,
        match case {
            Case::Modular => CompositionInput::Empty,
            Case::Composition => CompositionInput::MolPerMol(0.35),
        }
    );
    task.borrow_mut().edit(|draft, _| {
        draft.edit(|s| s.target = CompositionInput::MolPerMol(target));
        true
    });
    perform(&mut host, &task, Step::Check);
    perform(&mut host, &task, Step::Start);
    let (alpha, package) = {
        let session = task.borrow();
        let report = session.report().unwrap();
        let candidate = report.outcome().unwrap();
        let split = candidate.split();
        assert_eq!(split.stored_value, Some(0.6));
        let result = candidate.target();
        let x = &result.composition;
        near(split.value, solve_alpha(target));
        near(x.actual_mol_mol, target);
        residuals(
            target,
            x.total_mol_s,
            x.component_mol_s,
            x.residual_mol_mol,
            result.residual_mol_s,
            result.scaled_residual,
        );
        (split.value, candidate.package().clone())
    };
    perform(&mut host, &task, Step::Preview);
    assert_eq!(host.modeling_inputs().workspace.document, original);
    assert_eq!(task.borrow().preview().unwrap().diff().proposed, alpha);
    perform(&mut host, &task, Step::Confirm);
    let w = &host.modeling_inputs().workspace;
    assert_eq!(w.flow_plan.current(), &initial_plan);
    assert_eq!(w.document.revision, original.revision + 1);
    assert_eq!(
        w.document.flowsheet.units[&"splitter-1".into()]
            .parameters
            .outlet_a_split_fraction,
        Some(alpha)
    );
    perform(&mut host, &task, Step::Restore);
    let w = &host.modeling_inputs().workspace;
    assert!(matches!(w.flow_result(), FlowResultView::Missing { .. }));
    assert!(owner.borrow().is_idle());
    match (case, task.borrow().forward().unwrap().restored().unwrap()) {
        (Case::Modular, Restoration::Retained(StartPlan::ForwardModular)) => {
            assert_eq!(w.flow_plan.current(), &initial_plan);
        }
        (
            Case::Composition,
            Restoration::RemovedComposition {
                removed_scales: None,
                ..
            },
        ) => {
            assert_ne!(w.flow_plan.current(), &initial_plan);
        }
        (_, other) => panic!("unexpected restoration {other:?}"),
    }
    perform(&mut host, &task, Step::RunForward);
    let s = task.borrow();
    let (summary, comparison) = s.forward().unwrap().result().unwrap();
    let comparison = comparison.unwrap().clone();
    assert!(comparison.meets_target());
    assert_eq!(comparison.target.value_mol_mol, target);
    let w = &host.modeling_inputs().workspace;
    let FlowResultView::Current { origin, .. } = w.flow_result() else {
        panic!("forward result missing")
    };
    let execution = origin.execution().unwrap().clone();
    assert_eq!(execution.run_id, summary.run_id);
    assert_eq!(execution.package.as_ref(), Some(&package));
    let revision = w.document.revision;
    let path = f.root.join(SAVED);
    let window_id = StudioGuiWindowLayoutScope::from_app_host_state(host.state(), None)
        .window_id
        .unwrap();
    host.dispatch_event(StudioGuiEvent::WindowTriggerRequested {
        window_id,
        trigger: StudioRuntimeTrigger::DocumentLifecycle(StudioDocumentLifecycleCommand::SaveAs {
            path: path.clone(),
        }),
    })
    .unwrap();
    assert_eq!(
        host.modeling_inputs().workspace.document_path.as_deref(),
        Some(path.as_path())
    );
    assert_eq!(fs::read(&config.project_path).unwrap(), case.source());
    Evidence {
        alpha,
        comparison,
        execution,
        revision,
    }
}
