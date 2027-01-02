//! The dependence proof below is local to the binary two-feed cross recycle.
//! Other networks require their own evidence even when the equation system is square.
use super::{Field, Issue, ProductReference, Reason, Settings, StartPlan, alpha};
use rf_flowsheet::{MaterialConnection, validate_connections};
use rf_model::Flowsheet;
use rf_solver::equation_oriented::{
    self as eo, EquationBinding, EquationOptions, ProductMoleFractionTarget, ProductTarget,
    VariableBinding,
};
use rf_ui::flow_plan::FlowPlanConfiguration;

#[derive(Debug)]
pub(super) struct Trial {
    pub start: StartPlan,
    pub options: EquationOptions,
    pub alpha: f64,
    pub beta: f64,
    pub fresh_total_mol_s: f64,
    pub dimensions: (usize, usize),
}

pub(super) fn check_product(
    flow: &Flowsheet,
    product: &ProductReference,
) -> Result<Vec<MaterialConnection>, Issue> {
    let expected = ProductReference::product_b_methane();
    let invalid = || Issue::new(Field::Product, Reason::InvalidProducer);
    let p = &product.producer;
    if product.component != expected.component {
        return Err(Issue::new(Field::Component, Reason::UnsupportedComponent));
    }
    if p != &expected.producer {
        return Err(invalid());
    }
    let connections = validate_connections(flow)
        .map_err(|e| Issue::new(Field::Topology, Reason::UnsupportedTopology).caused_by(e))?;
    if !connections.iter().any(|c| {
        c.stream_id == p.stream
            && c.source.unit_id == p.unit
            && c.source.port_name == p.port.name()
            && c.sink.is_none()
    }) {
        return Err(invalid());
    }
    Ok(connections)
}

fn check_network(flow: &Flowsheet, settings: &Settings) -> Result<(f64, f64), Issue> {
    let connections = check_product(flow, &settings.product)?;
    let unsupported = || Issue::new(Field::Topology, Reason::UnsupportedTopology);
    let edges = [
        ("feed-1", "outlet", Some(("mixer-1", "inlet_a"))),
        ("feed-2", "outlet", Some(("mixer-2", "inlet_a"))),
        ("mixer-1", "outlet", Some(("splitter-1", "inlet"))),
        ("mixer-2", "outlet", Some(("splitter-2", "inlet"))),
        ("splitter-1", "outlet_a", Some(("mixer-2", "inlet_b"))),
        ("splitter-2", "outlet_a", Some(("mixer-1", "inlet_b"))),
        ("splitter-1", "outlet_b", None),
        ("splitter-2", "outlet_b", None),
    ];
    if flow.units.len() != 6
        || connections.len() != edges.len()
        || edges.iter().any(|&(unit, port, sink)| {
            !connections.iter().any(|c| {
                c.source.unit_id.as_str() == unit
                    && c.source.port_name == port
                    && c.sink
                        .as_ref()
                        .map(|s| (s.unit_id.as_str(), s.port_name.as_str()))
                        == sink
            })
        })
    {
        return Err(unsupported());
    }
    let fraction = |unit: &str| {
        flow.units
            .get(&unit.into())
            .and_then(|u| u.parameters.outlet_a_split_fraction)
            .filter(|x| (0.0..=1.0).contains(x))
            .ok_or_else(|| Issue::new(Field::Release, Reason::InvalidRelease))
    };
    let original = fraction("splitter-1")?;
    let beta = fraction("splitter-2")?;
    if settings.release.binding.unit.as_str() == "splitter-2" {
        return Err(if settings.release.upper == 1.0 {
            Issue::new(Field::Upper, Reason::UndefinedComposition)
        } else {
            Issue::new(Field::Release, Reason::NoCompositionEffect)
        });
    }
    if settings.release.binding != alpha() {
        return Err(Issue::new(Field::Release, Reason::InvalidRelease));
    }
    if beta == 1.0 {
        return Err(Issue::new(Field::Product, Reason::UndefinedComposition));
    }
    // x_B = (F_B x_B,feed + alpha F_A x_A,feed) / (F_B + alpha F_A).
    // At zero feed B the lower endpoint may itself have undefined composition.
    let feed = |unit: &str| {
        let c = connections
            .iter()
            .find(|c| c.source.unit_id.as_str() == unit)
            .ok_or_else(unsupported)?;
        let stream = flow.streams.get(&c.stream_id).ok_or_else(unsupported)?;
        if stream.overall_mole_fractions.is_empty() {
            return Err(
                Issue::new(Field::Model, Reason::IncompleteInputs).caused_by(
                    rf_types::RfError::invalid_input("fresh feed composition is missing")
                        .with_related_stream_id(stream.id.clone()),
                ),
            );
        }
        // Studio has already checked composition totals. QS3 treats an omitted
        // component in an otherwise valid sparse composition as zero.
        let x = stream
            .overall_mole_fractions
            .get(&settings.product.component)
            .copied()
            .unwrap_or(0.0);
        Ok::<_, Issue>((stream.total_molar_flow_mol_s, x))
    };
    let (fa, xa) = feed("feed-1")?;
    let (fb, xb) = feed("feed-2")?;
    if fb == 0.0 && settings.release.lower == 0.0 {
        return Err(Issue::new(Field::Lower, Reason::UndefinedComposition));
    }
    if fa == 0.0 || fb == 0.0 || xa == xb {
        return Err(Issue::new(Field::Release, Reason::NoCompositionEffect));
    }
    Ok((original, beta))
}

fn starting_options(
    plan: &FlowPlanConfiguration,
    settings: &Settings,
) -> Result<(StartPlan, EquationOptions), Issue> {
    match plan {
        FlowPlanConfiguration::Simultaneous(o) => {
            if o.scales.is_some() {
                return Err(Issue::new(Field::Scales, Reason::IncompatibleModularScales));
            }
            Ok((StartPlan::ForwardModular, EquationOptions::new(o.boundary)))
        }
        FlowPlanConfiguration::EquationOriented(o) => {
            let start = match (&o.target, &o.released) {
                (None, None) => StartPlan::ForwardEquation,
                (Some(ProductTarget::MoleFraction(t)), Some(r))
                    if t.source == settings.product.producer
                        && t.component == settings.product.component
                        && r.binding == settings.release.binding =>
                {
                    StartPlan::AppliedComposition
                }
                _ => return Err(Issue::new(Field::Plan, Reason::ConflictingSpecification)),
            };
            Ok((start, o.clone()))
        }
        _ => Err(Issue::new(Field::Model, Reason::UnsupportedModel)),
    }
}

fn extend_scales(options: &mut EquationOptions, settings: &Settings) -> Result<(), Issue> {
    if options.released.is_none()
        && let Some(scales) = &mut options.scales
    {
        let added = settings
            .added_scales
            .ok_or_else(|| Issue::new(Field::Scales, Reason::RequireAddedScales))?;
        if [added.parameter, added.composition_row_mol_s]
            .iter()
            .any(|x| !x.is_finite() || *x <= 0.0)
        {
            return Err(Issue::new(Field::Scales, Reason::InvalidScales));
        }
        scales.variables.insert(
            VariableBinding::Parameter(settings.release.binding.clone()),
            added.parameter,
        );
        scales.equations.insert(
            EquationBinding::ProductMoleFraction {
                source: settings.product.producer.clone(),
                component: settings.product.component.clone(),
            },
            added.composition_row_mol_s,
        );
    } else if settings.added_scales.is_some() {
        return Err(Issue::new(Field::Scales, Reason::UnexpectedScales));
    }
    Ok(())
}

pub(super) fn assemble(
    flow: &Flowsheet,
    plan: &FlowPlanConfiguration,
    settings: &Settings,
) -> Result<Trial, Issue> {
    let (start, mut options) = starting_options(plan, settings)?;
    let release = &settings.release;
    for (field, x) in [(Field::Lower, release.lower), (Field::Upper, release.upper)] {
        if !x.is_finite() {
            return Err(Issue::new(field, Reason::InvalidNumber));
        }
        if !(0.0..=1.0).contains(&x) {
            return Err(Issue::new(field, Reason::OutsideFraction));
        }
    }
    if release.lower >= release.upper {
        return Err(Issue::new(Field::Upper, Reason::UnorderedInterval));
    }
    if !(1..=128).contains(&release.max_iterations) {
        return Err(Issue::new(Field::Iterations, Reason::InvalidIterationLimit));
    }
    let (alpha, beta) = check_network(flow, settings)?;
    let value_mol_mol = settings.target.mol_mol()?;
    plan.validate_for(flow)
        .map_err(|e| Issue::new(Field::Plan, Reason::InvalidPlan).caused_by(e))?;
    extend_scales(&mut options, settings)?;
    options.released = Some(release.clone());
    options.target = Some(ProductTarget::MoleFraction(Box::new(
        ProductMoleFractionTarget {
            source: settings.product.producer.clone(),
            component: settings.product.component.clone(),
            value_mol_mol,
        },
    )));
    let failure = |e: eo::EquationError| {
        Issue::new(Field::Model, Reason::Assembly(e.kind)).caused_by(e.error)
    };
    let problem = eo::assemble(flow, &options).map_err(failure)?;
    problem.require_ready().map_err(failure)?;
    Ok(Trial {
        start,
        options,
        alpha,
        beta,
        fresh_total_mol_s: problem.fresh_total_mol_s(),
        dimensions: (problem.variables().len(), problem.equations().len()),
    })
}
