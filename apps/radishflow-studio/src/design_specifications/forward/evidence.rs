use super::{ForwardCheck, ForwardError, Host, Stage, basis};
use crate::{
    WorkspaceExecutionOutcome, WorkspaceRunSummary,
    design_specifications::{Field, Issue, ProductReference, Reason, alpha},
};
use rf_solver::equation_oriented::{self as eo, ProductMoleFractionTarget, VariableBinding};
use rf_ui::{
    AppState, FlowResultRecord, FlowRunDisposition, RunStatus, flow_plan::FlowPlanConfiguration,
};

/// Signed outlet-minus-feed errors. The accepted task has two fresh feeds
/// and two terminal products; internal recycle streams must not be counted.
#[derive(Debug, Clone, PartialEq)]
pub struct ProductBalance {
    pub product_a_mol_s: f64,
    pub product_b_mol_s: f64,
    pub product_a_methane_mol_s: f64,
    pub product_b_methane_mol_s: f64,
    pub total_residual_mol_s: f64,
    pub methane_residual_mol_s: f64,
    pub conserved: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetComparison {
    pub target: ProductMoleFractionTarget,
    pub actual_mol_mol: f64,
    pub residual_mol_mol: f64,
    pub residual_mol_s: f64,
    pub scaled_residual: f64,
    pub balance: ProductBalance,
}

impl TargetComparison {
    pub fn meets_target(&self) -> bool {
        self.balance.conserved
            && self.residual_mol_mol.abs() <= eo::COMPOSITION_TOLERANCE_MOL_MOL
            && self.residual_mol_s.abs() <= eo::ABSOLUTE_TOLERANCE_MOL_S
            && self.scaled_residual.abs() <= eo::SCALED_TOLERANCE
    }
}

#[derive(Debug)]
pub struct ForwardReview<'a> {
    pub summary: &'a WorkspaceRunSummary,
    /// Failed and cancelled attempts have diagnostics but no target reading.
    pub comparison: Option<TargetComparison>,
}

impl ForwardReview<'_> {
    pub fn converged(&self) -> bool {
        self.comparison.is_some()
    }

    pub fn meets_target(&self) -> Option<bool> {
        self.comparison.as_ref().map(TargetComparison::meets_target)
    }
}

fn invalid() -> ForwardError {
    ForwardError::Ineligible(Issue::new(Field::ForwardResult, Reason::Changed))
}

impl ForwardCheck {
    /// Recheck the live result on every read. Even a same-value adoption with
    /// a pre-existing Current snapshot requires an independent execution ID.
    pub fn review(&mut self, host: Host<'_>) -> Result<ForwardReview<'_>, ForwardError> {
        if !matches!(self.stage, Stage::Settled(_)) {
            return Err(ForwardError::WrongStage);
        }
        self.sync(host).map_err(ForwardError::Ineligible)?;
        let Stage::Settled(summary) = &self.stage else {
            unreachable!()
        };
        if summary.qualification != self.binding.qualification
            && !(summary.cancellation.is_some()
                && summary
                    .qualification
                    .same_input(&self.binding.qualification))
        {
            return Err(ForwardError::WrongRun);
        }
        if summary.cancellation.is_some()
            || summary.disposition != FlowRunDisposition::Applied
            || summary.outcome != WorkspaceExecutionOutcome::Succeeded
        {
            return Ok(ForwardReview {
                summary,
                comparison: None,
            });
        }
        let (_, snapshot) =
            basis::forward_snapshot(host.app, host.basis.expect("verified binding"))
                .map_err(ForwardError::Ineligible)?;
        let execution = snapshot
            .origin
            .as_ref()
            .and_then(|o| o.execution())
            .ok_or_else(invalid)?;
        if execution.run_id != summary.run_id || snapshot.status != RunStatus::Converged {
            return Err(ForwardError::WrongRun);
        }
        let plan = execution.plan.as_ref().ok_or_else(invalid)?;
        match snapshot {
            FlowResultRecord::Simultaneous(s)
                if s.result.method == rf_solver::simultaneous::METHOD
                    && plan.modular.as_ref().and_then(|p| p.core_method)
                        == Some(s.result.method) => {}
            FlowResultRecord::EquationOriented(s)
                if s.result.backend == eo::FORWARD_BACKEND
                    && plan.acceptance_contract_version == s.result.acceptance_contract_version
                    && plan.equation_oriented.as_ref().is_some_and(|p| {
                        p.core_backend == Some(s.result.backend)
                            && p.equation_contract_version == s.result.equation_contract_version
                    }) => {}
            _ => return Err(invalid()),
        }
        let comparison = self.compare(host.app, snapshot)?;
        Ok(ForwardReview {
            summary,
            comparison: Some(comparison),
        })
    }

    fn compare(
        &self,
        app: &AppState,
        snapshot: &FlowResultRecord,
    ) -> Result<TargetComparison, ForwardError> {
        if let FlowResultRecord::EquationOriented(eo) = snapshot {
            let result = &eo.result;
            let definition = result.evidence.definition.as_ref().ok_or_else(invalid)?;
            let FlowPlanConfiguration::EquationOriented(o) = &self.binding.plan else {
                return Err(invalid());
            };
            if result.evidence.solved_parameter.is_some()
                || result.evidence.verified_target.is_some()
                || definition
                    .variables
                    .iter()
                    .any(|v| matches!(v, VariableBinding::Parameter(_)))
                || definition.fixed_split_fractions.get(&alpha()) != Some(&self.alpha)
                || &definition.options != o
                || (
                    result.equation_contract_version,
                    result.acceptance_contract_version,
                ) != o.contract_versions()
            {
                return Err(invalid());
            }
        }
        let reference = ProductReference {
            producer: self.target.source.clone(),
            component: self.target.component.clone(),
        };
        let (total, actual) =
            basis::product_reading(app, snapshot, &reference).map_err(ForwardError::Ineligible)?;
        let balance = balance(app, snapshot, &reference)?;
        let residual = actual * total - self.target.value_mol_mol * total;
        Ok(TargetComparison {
            target: self.target.clone(),
            actual_mol_mol: actual,
            residual_mol_mol: actual - self.target.value_mol_mol,
            residual_mol_s: residual,
            scaled_residual: residual / self.scale_mol_s,
            balance,
        })
    }
}

fn balance(
    app: &AppState,
    snapshot: &FlowResultRecord,
    reference: &ProductReference,
) -> Result<ProductBalance, ForwardError> {
    let flow = &app.workspace.document.flowsheet;
    let mut fresh = 0.0;
    let mut methane = 0.0;
    let mut products = [None, None];
    for c in rf_flowsheet::validate_connections(flow).map_err(|_| invalid())? {
        let unit = &c.source.unit_id;
        if flow.units[unit].kind == "feed" {
            let feed = flow.streams.get(&c.stream_id).ok_or_else(invalid)?;
            fresh += feed.total_molar_flow_mol_s;
            methane += feed.total_molar_flow_mol_s
                * feed
                    .overall_mole_fractions
                    .get(&reference.component)
                    .copied()
                    .unwrap_or(0.0);
        }
        if c.sink.is_some() {
            continue;
        }
        let producer = snapshot.unit_result(unit).ok_or_else(invalid)?;
        let mut matches = producer
            .produced_streams
            .iter()
            .filter(|s| s.stream_id == c.stream_id);
        let stream = matches.next().ok_or_else(invalid)?;
        let mut recorded = snapshot
            .streams
            .iter()
            .filter(|s| s.stream_id == c.stream_id);
        if matches.next().is_some() || recorded.next() != Some(stream) || recorded.next().is_some()
        {
            return Err(invalid());
        }
        let total = stream.total_molar_flow_mol_s;
        let mut fractions = stream
            .overall_mole_fractions
            .iter()
            .filter(|(id, _)| id == reference.component.as_str());
        let fraction = fractions.next().map(|(_, x)| *x).unwrap_or(0.0);
        if fractions.next().is_some()
            || !total.is_finite()
            || total < 0.0
            || !(0.0..=1.0).contains(&fraction)
        {
            return Err(invalid());
        }
        let index = usize::from(c.stream_id == reference.producer.stream);
        if products[index].replace((total, total * fraction)).is_some() {
            return Err(invalid());
        }
    }
    let [Some((a, xa)), Some((b, xb))] = products else {
        return Err(invalid());
    };
    let delta = a + b - fresh;
    let component = xa + xb - methane;
    let conserved = delta.abs()
        <= flow.components.len() as f64 * rf_solver::partitioned::ABSOLUTE_FLOW_TOLERANCE
        && (delta / fresh).abs() <= eo::SCALED_TOLERANCE
        && component.abs() <= eo::ABSOLUTE_TOLERANCE_MOL_S
        && (component / fresh).abs() <= eo::SCALED_TOLERANCE;
    Ok(ProductBalance {
        product_a_mol_s: a,
        product_b_mol_s: b,
        product_a_methane_mol_s: xa,
        product_b_methane_mol_s: xb,
        total_residual_mol_s: delta,
        methane_residual_mol_s: component,
        conserved,
    })
}
