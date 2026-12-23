use super::*;
use rf_solver::equation_oriented::{EquationOptions, ProductTarget as Target, VariableBinding};
pub(super) fn applies_to(field: &FlowPlanNumericField, plan: &FlowPlanConfiguration) -> bool {
    use FlowPlanNumericField::*;
    match (plan, field) {
        (FlowPlanConfiguration::Acyclic | FlowPlanConfiguration::Pr76 { .. }, _) => false,
        (_, Temperature | Pressure) => true,
        (FlowPlanConfiguration::Partitioned(_), IterationBudget) => true,
        (FlowPlanConfiguration::Mixed(o), IterationBudget) => o.single_recycle().is_some(),
        (FlowPlanConfiguration::Mixed(o), RegionIterationBudget(stream)) => o.serial_recycle()
            .is_some_and(|regions| regions.iter().any(|r| &r.tear.stream_id == stream)),
        (FlowPlanConfiguration::Mixed(o), InitialComponent { stream, component }) => o
            .recycle_regions().iter().any(|recycle| {
                &recycle.tear.stream_id == stream
                    && recycle.tear.initial_component_flows_mol_s.as_ref()
                        .is_some_and(|values| values.contains_key(component))
            }),
        (FlowPlanConfiguration::Partitioned(o), InitialComponent { stream, component }) => {
            o.tears.iter().any(|t| {
                &t.stream_id == stream
                    && t.initial_component_flows_mol_s
                        .as_ref()
                        .is_some_and(|v| v.contains_key(component))
            })
        }
        (FlowPlanConfiguration::Partitioned(o), ResidualScale { stream, component }) => {
            o.tears.iter().any(|t| {
                &t.stream_id == stream
                    && t.component_scales_mol_s
                        .as_ref()
                        .is_some_and(|v| v.contains_key(component))
            })
        }
        (
            FlowPlanConfiguration::Simultaneous(o),
            CouplingVariableScale(b) | CouplingResidualScale(b),
        ) => o.scales.as_ref().is_some_and(|s| s.contains_key(b)),
        (
            FlowPlanConfiguration::EquationOriented(o),
            ReleasedLower(b) | ReleasedUpper(b) | BisectionBudget(b),
        ) => o.released.as_ref().is_some_and(|r| &r.binding == b),
        (FlowPlanConfiguration::EquationOriented(o), ProductTarget(b)) => {
            o.target.as_ref().and_then(|t| t.total_flow()).is_some_and(|t| &t.source == b)
        }
        (FlowPlanConfiguration::EquationOriented(o), ProductMoleFraction { source, component }) => {
            matches!(&o.target, Some(Target::MoleFraction(t)) if &t.source == source && &t.component == component)
        }
        (FlowPlanConfiguration::EquationOriented(o), EquationVariableScale(b)) => o
            .scales
            .as_ref()
            .is_some_and(|s| s.variables.contains_key(b)),
        (FlowPlanConfiguration::EquationOriented(o), EquationResidualScale(b)) => o
            .scales
            .as_ref()
            .is_some_and(|s| s.equations.contains_key(b)),
        (FlowPlanConfiguration::Mixed(o), MixedVariableScale { block, binding }) => o.blocks.iter().find(|b| &b.id == block).is_some_and(|b| matches!(&b.method, rf_solver::mixed::MixedBlockMethod::EquationOriented { scales: Some(s) } if s.variables.contains_key(binding))),
        (FlowPlanConfiguration::Mixed(o), MixedResidualScale { block, binding }) => o.blocks.iter().find(|b| &b.id == block).is_some_and(|b| matches!(&b.method, rf_solver::mixed::MixedBlockMethod::EquationOriented { scales: Some(s) } if s.equations.contains_key(binding))),
        _ => false,
    }
}
pub(super) fn apply(
    o: &mut EquationOptions,
    field: &FlowPlanNumericField,
    value: f64,
) -> RfResult<()> {
    use FlowPlanNumericField::*;
    let invalid = || RfError::invalid_input("equation plan numeric binding is unavailable");
    match field {
        Temperature => o.boundary.temperature_k = value,
        Pressure => o.boundary.pressure_pa = value,
        ReleasedLower(b) | ReleasedUpper(b) | BisectionBudget(b) => {
            let r = o
                .released
                .as_mut()
                .filter(|r| &r.binding == b)
                .ok_or_else(invalid)?;
            match field {
                ReleasedLower(_) => r.lower = value,
                ReleasedUpper(_) => r.upper = value,
                BisectionBudget(_) => {
                    if !(1.0..=128.0).contains(&value) || value.fract() != 0.0 {
                        return Err(RfError::invalid_input(
                            "bisection budget must be an integer in 1..=128",
                        ));
                    }
                    r.max_iterations = value as usize;
                }
                _ => unreachable!(),
            }
        }
        ProductTarget(b) => {
            o.target
                .as_mut()
                .and_then(|t| t.total_flow_mut())
                .filter(|t| &t.source == b)
                .ok_or_else(invalid)?
                .value_mol_s = value
        }
        ProductMoleFraction { source, component } => {
            let Some(Target::MoleFraction(target)) = &mut o.target else {
                return Err(invalid());
            };
            if &target.source != source || &target.component != component {
                return Err(invalid());
            }
            target.value_mol_mol = value;
        }
        EquationVariableScale(b) => {
            *o.scales
                .as_mut()
                .and_then(|s| s.variables.get_mut(b))
                .ok_or_else(invalid)? = value
        }
        EquationResidualScale(b) => {
            *o.scales
                .as_mut()
                .and_then(|s| s.equations.get_mut(b))
                .ok_or_else(invalid)? = value
        }
        _ => return Err(invalid()),
    }
    Ok(())
}
pub(super) fn variable_quantity(binding: &VariableBinding) -> QuantityKind {
    match binding {
        VariableBinding::Parameter(_) => QuantityKind::DimensionlessRatio,
        VariableBinding::PortComponent { .. } => QuantityKind::MolarFlow,
    }
}
