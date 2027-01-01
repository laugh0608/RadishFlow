//! Reconcile the accepted core result with the frozen trial. In particular,
//! small component flow errors do not establish composition accuracy.
use super::CheckedDesign;
use rf_model::MaterialStreamState;
use rf_property_package::LocalThermoContext;
use rf_solver::equation_oriented::{
    self as eo, EquationBinding, EquationDefinition, EquationProblem, EquationResult,
    ProductTarget, SolvedSplitFraction, VariableBinding, VerifiedCompositionTarget, VerifiedTarget,
};
use rf_ui::result_query::ExecutedPropertyPackage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceError {
    Contract,
    Definition,
    Release,
    Equations,
    Producer,
    Composition,
    MaterialBalance,
}

/// Read-only trial evidence. Its run identity lives on the owning TrialReport.
#[derive(Debug)]
pub struct TrialCandidate {
    result: Box<EquationResult>,
    package: ExecutedPropertyPackage,
}

impl TrialCandidate {
    pub fn result(&self) -> &EquationResult {
        &self.result
    }
    pub fn package(&self) -> &ExecutedPropertyPackage {
        &self.package
    }
    pub fn split(&self) -> &SolvedSplitFraction {
        self.result
            .evidence
            .solved_parameter
            .as_ref()
            .expect("validated release")
    }
    pub fn target(&self) -> &VerifiedCompositionTarget {
        let Some(VerifiedTarget::MoleFraction(target)) = &self.result.evidence.verified_target
        else {
            unreachable!("validated composition")
        };
        target
    }
}

pub(super) fn validate(
    checked: &CheckedDesign,
    result: Box<EquationResult>,
    context: &LocalThermoContext,
) -> Result<TrialCandidate, EvidenceError> {
    if result.backend != checked.expected_backend()
        || (
            result.equation_contract_version,
            result.acceptance_contract_version,
        ) != checked.options().contract_versions()
    {
        return Err(EvidenceError::Contract);
    }
    let problem = eo::assemble(&checked.inputs.flow, checked.options())
        .map_err(|_| EvidenceError::Definition)?;
    if result.evidence.definition.as_ref() != Some(&EquationDefinition::from(&problem)) {
        return Err(EvidenceError::Definition);
    }
    check_solution(checked, &problem, &result)?;
    check_unit_outputs(&problem, &result)?;
    check_product(&problem, &result)?;
    check_balance(checked, &result)?;
    Ok(TrialCandidate {
        result,
        package: crate::solver_bridge::execution::package_evidence(
            context.descriptor(),
            context.provenance(),
        ),
    })
}

fn accepted(value: f64, scale: f64) -> bool {
    value.is_finite()
        && value.abs() <= eo::ABSOLUTE_TOLERANCE_MOL_S
        && (value / scale).abs() <= eo::SCALED_TOLERANCE
}

fn check_solution(
    checked: &CheckedDesign,
    p: &EquationProblem,
    result: &EquationResult,
) -> Result<(), EvidenceError> {
    let e = &result.evidence;
    let r = checked
        .options()
        .released
        .as_ref()
        .ok_or(EvidenceError::Release)?;
    let split = e.solved_parameter.as_ref().ok_or(EvidenceError::Release)?;
    if split.binding != r.binding
        || split.stored_value != Some(checked.original_alpha())
        || split.interval != (r.lower, r.upper)
        || !(r.lower..=r.upper).contains(&split.value)
    {
        return Err(EvidenceError::Release);
    }
    if e.full_jacobian.as_ref().is_none_or(|j| {
        j.dimension != p.variables().len()
            || !j.rcond_indicator.is_some_and(|v| v.is_finite() && v > 0.0)
            || !j.backward_error.is_some_and(|v| v.is_finite() && v >= 0.0)
    }) || e.final_units.len() != checked.inputs.flow.units.len()
    {
        return Err(EvidenceError::Equations);
    }
    let alpha = p
        .variables()
        .iter()
        .position(|v| matches!(v, VariableBinding::Parameter(b) if *b == r.binding))
        .ok_or(EvidenceError::Release)?;
    // An endpoint solution need not be the last evaluated point.
    if !e.conditional_evaluations.iter().any(|s| {
        s.completed
            && s.fraction == Some(split.value)
            && s.composition
                .is_some_and(|c| c.residual_mol_mol.abs() <= eo::COMPOSITION_TOLERANCE_MOL_MOL)
    }) {
        return Err(EvidenceError::Release);
    }
    for (values, residuals) in [
        (&e.candidate_values_si, &e.candidate_residuals_mol_s),
        (&e.verified_values_si, &e.verified_residuals_mol_s),
    ] {
        let values = values.as_deref().ok_or(EvidenceError::Equations)?;
        if values.get(alpha) != Some(&split.value) {
            return Err(EvidenceError::Release);
        }
        let computed = p.evaluate(values).map_err(|_| EvidenceError::Equations)?;
        if residuals.as_ref() != Some(&computed.residuals_mol_s)
            || values.iter().any(|x| *x < 0.0)
            || computed
                .residuals_mol_s
                .iter()
                .zip(p.residual_scales())
                .any(|(&v, &s)| !accepted(v, s))
        {
            return Err(EvidenceError::Equations);
        }
    }
    Ok(())
}

fn check_unit_outputs(p: &EquationProblem, result: &EquationResult) -> Result<(), EvidenceError> {
    let evidence = &result.evidence;
    let verified = evidence
        .verified_values_si
        .as_deref()
        .ok_or(EvidenceError::Equations)?;
    for (variable, &value) in p.variables().iter().zip(verified) {
        let VariableBinding::PortComponent { port, component } = variable else {
            continue;
        };
        let unit = evidence
            .final_units
            .iter()
            .find(|u| u.unit_id == port.unit)
            .ok_or(EvidenceError::Producer)?;
        let output = matches!(
            port.port,
            eo::MaterialPort::Outlet | eo::MaterialPort::OutletA | eo::MaterialPort::OutletB
        );
        // Inputs are independently recomputed port states. Only outputs may be
        // compared to the published stream table on the trial result.
        let streams = if output {
            &unit.produced_streams
        } else {
            &unit.consumed_streams
        };
        let mut found = streams.iter().filter(|s| s.id == port.stream);
        let stream = found.next().ok_or(EvidenceError::Producer)?;
        let x = stream
            .overall_mole_fractions
            .get(component)
            .copied()
            .unwrap_or(0.0);
        if found.next().is_some()
            || (output && result.streams.get(&port.stream) != Some(stream))
            || !(0.0..=1.0).contains(&x)
            || x * stream.total_molar_flow_mol_s != value
        {
            return Err(EvidenceError::Producer);
        }
    }
    Ok(())
}

fn check_product(p: &EquationProblem, result: &EquationResult) -> Result<(), EvidenceError> {
    let Some(ProductTarget::MoleFraction(t)) = &p.options().target else {
        return Err(EvidenceError::Definition);
    };
    let Some(VerifiedTarget::MoleFraction(v)) = &result.evidence.verified_target else {
        return Err(EvidenceError::Composition);
    };
    let stream = result
        .streams
        .get(&t.source.stream)
        .ok_or(EvidenceError::Producer)?;
    let total = stream.total_molar_flow_mol_s;
    let x = stream
        .overall_mole_fractions
        .get(&t.component)
        .copied()
        .unwrap_or(0.0);
    if !total.is_finite() || total <= 0.0 || !(0.0..=1.0).contains(&x) {
        return Err(EvidenceError::Producer);
    }
    // Use the producer's total for this check. Summing the vector of component
    // flows instead can round differently and is checked by evaluate() above.
    let scale = p
        .equations()
        .iter()
        .zip(p.residual_scales())
        .find_map(|(row, &scale)| {
            matches!(row, EquationBinding::ProductMoleFraction {source, component}
            if source == &t.source && component == &t.component)
            .then_some(scale)
        })
        .ok_or(EvidenceError::Definition)?;
    let residual = x * total - t.value_mol_mol * total;
    if v.target != **t
        || v.composition.total_mol_s != total
        || v.composition.actual_mol_mol != x
        || v.composition.component_mol_s != x * total
        || v.composition.residual_mol_mol != x - t.value_mol_mol
        || v.composition.residual_mol_mol.abs() > eo::COMPOSITION_TOLERANCE_MOL_MOL
        || v.residual_mol_s != residual
        || v.scaled_residual != residual / scale
        || !accepted(residual, scale)
    {
        return Err(EvidenceError::Composition);
    }
    Ok(())
}

fn check_balance(checked: &CheckedDesign, result: &EquationResult) -> Result<(), EvidenceError> {
    let err = EvidenceError::MaterialBalance;
    let balance = result.evidence.global_material.as_ref().ok_or(err)?;
    let flow = &checked.inputs.flow;
    let mut feeds = Vec::new();
    let mut products = Vec::new();
    for c in rf_flowsheet::validate_connections(flow).map_err(|_| err)? {
        if flow.units[&c.source.unit_id].kind == "feed" {
            feeds.push(flow.streams.get(&c.stream_id).ok_or(err)?);
        }
        if c.sink.is_none() {
            products.push(result.streams.get(&c.stream_id).ok_or(err)?);
        }
    }
    let total = |streams: &[&MaterialStreamState]| {
        streams
            .iter()
            .map(|s| s.total_molar_flow_mol_s)
            .sum::<f64>()
    };
    let delta = total(&products) - total(&feeds);
    let fresh = checked.fresh_total_mol_s();
    if !delta.is_finite()
        || balance.total_residual_mol_s != delta
        || delta.abs()
            > flow.components.len() as f64 * rf_solver::partitioned::ABSOLUTE_FLOW_TOLERANCE
        || (delta / fresh).abs() > eo::SCALED_TOLERANCE
    {
        return Err(err);
    }
    for component in flow.components.keys() {
        let amount = |streams: &[&MaterialStreamState]| {
            streams
                .iter()
                .map(|s| {
                    s.total_molar_flow_mol_s
                        * s.overall_mole_fractions
                            .get(component)
                            .copied()
                            .unwrap_or(0.0)
                })
                .sum::<f64>()
        };
        let input = amount(&feeds);
        let output = amount(&products);
        if balance.fresh_components_mol_s.get(component) != Some(&input)
            || balance.product_components_mol_s.get(component) != Some(&output)
            || balance.component_residuals_mol_s.get(component) != Some(&(output - input))
            || !accepted(output - input, fresh)
        {
            return Err(err);
        }
    }
    Ok(())
}
