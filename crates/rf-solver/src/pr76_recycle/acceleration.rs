//! A rejected optional PH candidate may fall back only for a recognized
//! range failure. The initial tear and verification never use this path.
use super::*;
use rf_types::ErrorCode;

/// Record the count and first reason without growing the final step summary
/// with each iteration. Keep the primary diagnostic when a later step fails.
#[derive(Default)]
pub(super) struct DomainFallbacks {
    count: usize,
    first: Option<(usize, RfError)>,
}

impl DomainFallbacks {
    fn record(&mut self, iteration: usize, error: RfError) {
        self.count += 1;
        self.first.get_or_insert((iteration, error));
    }

    pub(super) fn append_to(&self, message: &mut String, tear: &StreamId) {
        if let Some((iteration, error)) = &self.first {
            message.push_str(&format!(
                ". PR76 Wegstein used direct substitution for tear `{tear}` ({} domain rejections). First rejected candidate at iteration {iteration} ({}): {}",
                self.count,
                error.context().diagnostic_code().expect("classified error"),
                error.message()
            ));
        }
    }
}

fn recoverable_domain_error(error: &RfError) -> bool {
    match (error.code(), error.context().diagnostic_code()) {
        // The target may be outside the EOS, Cp or caller's PH interval.
        // All three cases use the already valid direct-substitution value.
        (ErrorCode::Flash, Some("flash.pr76.ph_target_outside_domain")) => true,
        (ErrorCode::Thermo, Some("thermo.pr76.invalid_state")) => {
            !error.context().related_component_ids().is_empty()
        }
        _ => false,
    }
}

impl<C: PartitionedSolverControl> Pr76RecycleRun<'_, '_, C> {
    pub(super) fn propose_next_tear(
        &mut self,
        plan: &Plan,
        fallback_ref: &MaterialStreamState,
        u_cur: &TearVector,
        g_cur: &TearVector,
        returned_stream: &MaterialStreamState,
        prev_pair: Option<&(TearVector, TearVector)>,
    ) -> RfResult<MaterialStreamState> {
        let Pr76RecycleAcceleration::BoundedWegstein { q_min, q_max } = self.options.acceleration
        else {
            return Ok(returned_stream.clone());
        };
        let Some((u_prev, g_prev)) = prev_pair else {
            return Ok(returned_stream.clone());
        };

        let mut next_flows = BTreeMap::new();
        let mut total_flow = 0.0;
        let mut any_accelerated = false;

        for (idx, comp_id) in plan.components.iter().enumerate() {
            let (val, accelerated) = wegstein_scalar(
                u_prev.component_flows_mol_s[idx],
                g_prev.component_flows_mol_s[idx],
                u_cur.component_flows_mol_s[idx],
                g_cur.component_flows_mol_s[idx],
                q_min,
                q_max,
            );
            if !val.is_finite() || val < 0.0 {
                return Ok(returned_stream.clone());
            }
            any_accelerated |= accelerated;
            total_flow += val;
            next_flows.insert(comp_id.clone(), val);
        }

        if !total_flow.is_finite() || total_flow <= 0.0 {
            return Ok(returned_stream.clone());
        }

        let (next_h_w, h_accelerated) = wegstein_scalar(
            u_prev.enthalpy_flow_w,
            g_prev.enthalpy_flow_w,
            u_cur.enthalpy_flow_w,
            g_cur.enthalpy_flow_w,
            q_min,
            q_max,
        );
        if !next_h_w.is_finite() {
            return Ok(returned_stream.clone());
        }
        any_accelerated |= h_accelerated;
        if !any_accelerated {
            return Ok(returned_stream.clone());
        }

        let candidate = Pr76TearState {
            component_flows_mol_s: next_flows,
            enthalpy_flow_w: next_h_w,
            pressure_pa: returned_stream.pressure_pa,
        };
        match self.materialize_tear(fallback_ref, &candidate) {
            Ok(materialized) => {
                self.acceleration_steps_applied += 1;
                Ok(materialized)
            }
            Err(error) if recoverable_domain_error(&error) => {
                // This is the actual, already checked unit output of the
                // current pass. No previous guess or partial PH state is used.
                self.fallbacks
                    .record(self.stage.evaluation.expect("iteration"), error);
                Ok(returned_stream.clone())
            }
            Err(error) => Err(contextualize(
                &error,
                format!(
                    "PR76 Wegstein evaluation of tear `{}`: {}",
                    self.options.tear.stream_id,
                    error.message()
                ),
            )),
        }
    }
}

fn wegstein_scalar(
    u_prev: f64,
    g_prev: f64,
    u_cur: f64,
    g_cur: f64,
    q_min: f64,
    q_max: f64,
) -> (f64, bool) {
    let dx = u_cur - u_prev;
    if dx.abs() <= 1e-14 {
        return (g_cur, false);
    }
    let dg = g_cur - g_prev;
    let slope = dg / dx;
    if !slope.is_finite() || (slope - 1.0).abs() <= 1e-12 {
        return (g_cur, false);
    }
    let q = (slope / (slope - 1.0)).clamp(q_min, q_max);
    let next = q * u_cur + (1.0 - q) * g_cur;
    (next, q != 0.0)
}

#[test]
fn invalid_options_nonconvergence_and_unknown_failures_are_not_range_rejections() {
    let eos = RfError::thermo("outside a declared range")
        .with_diagnostic_code("thermo.pr76.invalid_state");
    assert!(!recoverable_domain_error(&eos));
    assert!(recoverable_domain_error(
        &eos.with_related_component_id("test")
    ));
    for error in [
        RfError::invalid_input("invalid pressure")
            .with_diagnostic_code("thermo.pr76.invalid_state")
            .with_related_component_id("test"),
        RfError::thermo("empty PH search window")
            .with_diagnostic_code("flash.pr76.ph_search_domain_empty")
            .with_related_component_id("test"),
        RfError::flash("iteration limit").with_diagnostic_code("flash.pr76.ph_not_converged"),
        RfError::thermo("unexpected failure"),
    ] {
        assert!(!recoverable_domain_error(&error));
    }
}
