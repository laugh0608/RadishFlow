use super::*;

#[test]
fn references_limits_and_dependency_fail_on_their_own_fields() {
    let app = cross_case(0.6, 0.25);
    let b = basis();
    let reject = |change: fn(&mut Settings), field, reason| {
        let mut task = configured(&app);
        task.edit(change);
        blocked(&task, host(&app, &b), field, reason);
    };
    use Field::*;
    use Reason::*;
    reject(
        |s| s.product.producer.unit = "splitter-1".into(),
        Product,
        InvalidProducer,
    );
    reject(
        |s| s.product.producer.stream = "s-pa".into(),
        Product,
        InvalidProducer,
    );
    reject(
        |s| s.product.producer.port = MaterialPort::OutletA,
        Product,
        InvalidProducer,
    );
    reject(
        |s| s.product.component = "ethane".into(),
        Component,
        UnsupportedComponent,
    );
    reject(
        |s| s.release.binding.unit = "mixer-1".into(),
        Release,
        InvalidRelease,
    );
    reject(
        |s| s.release.binding.unit = "splitter-2".into(),
        Release,
        NoCompositionEffect,
    );
    reject(
        |s| {
            s.release.binding.unit = "splitter-2".into();
            s.release.upper = 1.0;
        },
        Upper,
        UndefinedComposition,
    );
    reject(|s| s.release.lower = -0.1, Lower, OutsideFraction);
    reject(|s| s.release.upper = 1.1, Upper, OutsideFraction);
    reject(|s| s.release.upper = f64::NAN, Upper, InvalidNumber);
    reject(|s| s.release.lower = 0.95, Upper, UnorderedInterval);
    reject(
        |s| s.release.max_iterations = 0,
        Iterations,
        InvalidIterationLimit,
    );
    reject(
        |s| s.release.max_iterations = 129,
        Iterations,
        InvalidIterationLimit,
    );
    let zero = cross_case(0.6, 1.0);
    blocked(
        &configured(&zero),
        host(&zero, &b),
        Product,
        UndefinedComposition,
    );
}

#[test]
fn connection_identity_depends_on_terminal_output_and_cross_recycle_not_display_names() {
    let mut app = case(false);
    let b = basis();
    let task = configured(&app);
    let flow = &mut app.workspace.document.flowsheet;
    for node in flow.units.values_mut() {
        node.name = "duplicate name".into();
    }
    task.preflight(host(&app, &b)).into_checked().unwrap();
    let swap = |app: &mut AppState, first: &str, second: &str| {
        for port in app
            .workspace
            .document
            .flowsheet
            .units
            .values_mut()
            .flat_map(|u| &mut u.ports)
        {
            if port.name != "outlet_b" && port.name != "inlet_b" {
                continue;
            }
            match port.stream_id.as_ref().map(|s| s.as_str()) {
                Some(id) if id == first => port.stream_id = Some(second.into()),
                Some(id) if id == second => port.stream_id = Some(first.into()),
                _ => {}
            }
        }
    };
    swap(&mut app, "s-pa", "s-pb");
    blocked(
        &task,
        host(&app, &b),
        Field::Product,
        Reason::InvalidProducer,
    );
    swap(&mut app, "s-pa", "s-pb");
    swap(&mut app, "s-rab", "s-rba");
    blocked(
        &task,
        host(&app, &b),
        Field::Topology,
        Reason::UnsupportedTopology,
    );
}

#[test]
fn studio_blocks_bad_templates_but_sparse_feeds_use_core_zero_semantics() {
    let mut app = case(false);
    let b = basis();
    let task = configured(&app);
    let set = |app: &mut AppState, stream: &str, entries: &[(&str, f64)]| {
        app.workspace
            .document
            .flowsheet
            .streams
            .get_mut(&stream.into())
            .unwrap()
            .overall_mole_fractions = entries.iter().map(|&(id, x)| (id.into(), x)).collect();
    };
    set(&mut app, "s-fa", &[("ethane", 1.0)]);
    task.preflight(host(&app, &b)).into_checked().unwrap();
    set(&mut app, "s-fb", &[("ethane", 1.0)]);
    blocked(
        &task,
        host(&app, &b),
        Field::Release,
        Reason::NoCompositionEffect,
    );
    set(&mut app, "s-fb", &[]);
    blocked(
        &task,
        host(&app, &b),
        Field::Model,
        Reason::IncompleteInputs,
    );
    set(&mut app, "s-fb", &[("methane", 1.0)]);
    set(&mut app, "s-pa", &[("methane", 0.8)]);
    let issue = task.preflight(host(&app, &b)).into_checked().unwrap_err();
    assert_eq!(issue.reason, Reason::IncompleteInputs);
    assert!(
        matches!(issue.detail.as_deref(), Some(Detail::Modeling(blocker))
        if blocker.focus_target == crate::StudioModelingFocusTarget::Stream("s-pa".into()))
    );
}

#[test]
fn explicit_scales_are_preserved_and_only_new_bindings_can_be_supplemented() {
    let b = basis();
    let mut app = case(false);
    let plan = explicit(&app, false);
    select(&mut app, plan.clone());
    let mut task = configured(&app);
    let h = host(&app, &b);
    blocked(&task, h, Field::Scales, Reason::RequireAddedScales);
    task.edit(|s| {
        s.added_scales = Some(AddedScales {
            parameter: f64::INFINITY,
            composition_row_mol_s: 7.0,
        })
    });
    blocked(&task, h, Field::Scales, Reason::InvalidScales);
    task.edit(|s| s.added_scales.as_mut().unwrap().parameter = 3.0);
    let ready = task.preflight(h).into_checked().unwrap();
    let inverse = ready.options().clone();
    let mut remaining = inverse.scales.clone().unwrap();
    assert_eq!(
        remaining
            .variables
            .remove(&VariableBinding::Parameter(alpha())),
        Some(3.0)
    );
    assert_eq!(
        remaining
            .equations
            .remove(&EquationBinding::ProductMoleFraction {
                source: task.settings().product.producer.clone(),
                component: "methane".into(),
            }),
        Some(7.0)
    );
    assert_eq!(ready.original(), &plan);
    let FlowPlanConfiguration::EquationOriented(forward) = plan else {
        panic!()
    };
    assert_eq!(Some(remaining), forward.scales);
    select(
        &mut app,
        FlowPlanConfiguration::EquationOriented(inverse.clone()),
    );
    let mut applied = DesignTask::new(&app);
    applied.edit(|s| s.target = CompositionInput::MolPerMol(0.4));
    let checked = applied.preflight(host(&app, &b)).into_checked().unwrap();
    assert_eq!(checked.options().scales, inverse.scales);
    assert_ne!(checked.options().target, inverse.target);
    let modular = explicit_plan(&app);
    select(&mut app, modular);
    blocked(
        &configured(&app),
        host(&app, &b),
        Field::Scales,
        Reason::IncompatibleModularScales,
    );
}
