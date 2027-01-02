//! Sequential modular plans use the shared planned execution path.
pub(in crate::headless) mod plan;

pub(in crate::headless) mod results;
use crate::headless::planned::*;
use crate::headless::protocol;
use protocol::{
    references::{Bindings, Executions},
    wire::{Code, Failure, IdentityRef, Output, Stage},
};
use rf_ui::AppState;
use serde_json::{Value, json};
impl PlanProtocol for protocol::plan::Plan {
    const VERSION: u32 = protocol::version::SEQUENTIAL;
    fn configuration(
        p: &Self,
        refs: &Bindings,
    ) -> Result<rf_ui::flow_plan::FlowPlanConfiguration, Failure> {
        plan::configuration(p, refs)
    }
    fn wire(p: &rf_ui::flow_plan::FlowPlanConfiguration) -> Result<Value, Failure> {
        serde_json::to_value(plan::wire(p)?).map_err(protocol::invalid_request)
    }
    fn query(app: &AppState) -> Result<Value, Failure> {
        plan::query(app)
    }
    fn flow(app: &AppState, e: &Executions) -> Result<Value, Failure> {
        results::flow(app, e)
    }
}
