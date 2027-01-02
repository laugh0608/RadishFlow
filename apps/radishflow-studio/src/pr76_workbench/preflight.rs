//! The model checklist and the run gate use the same committed inputs. An
//! incomplete document may be saved. Only conflicts latch a manual pause.
use super::*;
use crate::pr76_edit_session::preflight::{check_parameters, check_requirements};
use rf_model::{Flowsheet, UnitNode};
use rf_types::{PortKind, UnitId};
use rf_ui::{
    BuiltinUnitKind as Kind, flow_plan::FlowPlanConfiguration, pr76_edit::pr76_inlet_pressure_limit,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

mod qualification;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum PreflightStatus {
    Ready,
    Draft,
    Missing,
    Review,
    Unsupported,
    Conflict,
}
use PreflightStatus::*;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckIssue {
    pub category: PreflightStatus,
    pub code: String,
    pub message: String,
    pub unit_id: Option<String>,
    pub port: Option<String>,
    pub stream_id: Option<String>,
    pub field: Option<String>,
    pub component_id: Option<String>,
}

impl CheckIssue {
    fn new(category: PreflightStatus, code: &str, message: impl Into<String>) -> Self {
        Self {
            category,
            code: format!("studio.pr76.{code}"),
            message: message.into(),
            unit_id: None,
            port: None,
            stream_id: None,
            field: None,
            component_id: None,
        }
    }

    fn at(mut self, id: &UnitId) -> Self {
        self.unit_id = Some(id.to_string());
        self
    }

    fn field(mut self, field: &str) -> Self {
        self.field = Some(field.to_string());
        self
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    pub status: PreflightStatus,
    pub components: PreflightStatus,
    pub method: PreflightStatus,
    pub parameters: PreflightStatus,
    pub binding: PreflightStatus,
    pub issues: Vec<CheckIssue>,
}

impl Preflight {
    pub(super) fn committed(p: &Project) -> Self {
        let w = &p.app.workspace;
        let flow = &w.document.flowsheet;
        let plan = w.flow_plan.current();
        let mut check = Self::qualify(p, flow);
        let issues = &mut check.issues;
        topology(flow, issues);
        if let FlowPlanConfiguration::Pr76 { heat_duties_w } = plan {
            if let Err(error) = plan.validate_pr76_heat_duties(flow) {
                let mut issue =
                    CheckIssue::new(Conflict, "heat_plan", error.message()).field("duty");
                issue.unit_id = error
                    .context()
                    .related_unit_ids()
                    .iter()
                    .find(|id| flow.units.contains_key(*id))
                    .map(ToString::to_string);
                issues.push(issue);
            }
            for unit in flow.units.values() {
                specifications(p, unit, heat_duties_w, issues);
            }
        }
        issues.sort_by_key(|i| std::cmp::Reverse(i.category));
        check.status = issues.first().map_or(Ready, |i| i.category);
        check
    }

    // Editing does not revoke an in-flight solution of the applied inputs.
    // Pending drafts do prevent a new launch, including a manual resume.
    pub(super) fn with_drafts(&self, session: &EditSession, p: &Project) -> Box<Self> {
        let mut view = self.clone();
        for id in session.drafts.pending_units() {
            view.issues
                .push(CheckIssue::new(Draft, "pending_draft", "请应用或放弃规格草稿").at(id));
        }
        if EditSession::workspace_pending(&p.app.workspace) {
            view.issues.push(CheckIssue::new(
                Draft,
                "pending_edit",
                "请处理未应用的工程输入",
            ));
        }
        if view.status == Ready && !view.issues.is_empty() {
            view.status = Draft;
        }
        Box::new(view)
    }
}

fn topology(flow: &Flowsheet, issues: &mut Vec<CheckIssue>) {
    if flow.units.is_empty() {
        issues.push(CheckIssue::new(Missing, "empty_flow", "请添加进料设备"));
    }
    let mut sources = BTreeSet::new();
    for unit in flow.units.values() {
        for port in unit.ports.iter().filter(|p| p.kind == PortKind::Material) {
            if port.stream_id.is_none() {
                let mut issue =
                    CheckIssue::new(Missing, "unbound_port", format!("请连接端口 {}", port.name))
                        .at(&unit.id);
                issue.port = Some(port.name.clone());
                issues.push(issue);
            }
        }
        sources.extend(unit.material_outlets().filter_map(|p| p.stream_id.as_ref()));
    }
    for id in flow.streams.keys().filter(|id| !sources.contains(*id)) {
        let mut issue = CheckIssue::new(
            Missing,
            "missing_source",
            "请为流股连接上游出口或删除该流股",
        );
        issue.stream_id = Some(id.to_string());
        issues.push(issue);
    }
    // Use the solver's canonical validation for the actual strategy. A stream
    // with a source and no sink is a legitimate product.
    if let Err(error) = rf_solver::sequential_execution_order(flow) {
        let ctx = error.context();
        if matches!(
            ctx.diagnostic_code(),
            Some(
                "solver.connection_validation.unbound_inlet_port"
                    | "solver.connection_validation.unbound_outlet_port"
                    | "solver.connection_validation.orphan_stream"
                    | "solver.connection_validation.missing_upstream_source"
            )
        ) {
            return;
        }
        let mut issue = CheckIssue::new(Conflict, "connections", error.message());
        issue.unit_id = ctx.related_unit_ids().first().map(ToString::to_string);
        issue.stream_id = ctx.related_stream_ids().first().map(ToString::to_string);
        issues.push(issue);
    }
}

fn specifications(
    p: &Project,
    unit: &UnitNode,
    duties: &BTreeMap<UnitId, f64>,
    issues: &mut Vec<CheckIssue>,
) {
    let id = &unit.id;
    let flow = &p.app.workspace.document.flowsheet;
    let Some(kind @ (Kind::Feed | Kind::Heater | Kind::Valve | Kind::FlashDrum)) =
        Kind::parse(&unit.kind)
    else {
        issues.push(CheckIssue::new(Unsupported, "unit_kind", "当前计算不支持此设备").at(id));
        return;
    };
    let limit = unit
        .parameters
        .outlet_pressure_pa
        .and_then(|_| pr76_inlet_pressure_limit(flow, id));
    if let Err(error) = check_parameters(unit, kind, limit) {
        let field = if error.pressure {
            "pressure"
        } else {
            "temperature"
        };
        issues.push(
            CheckIssue::new(Conflict, "unit_parameter", error.zh)
                .at(id)
                .field(field),
        );
    }
    let stream = unit.material_outlets().find_map(|p| p.stream_id.as_ref());
    if kind == Kind::Feed {
        let Some(outlet) = stream else { return };
        if p.managed
            .as_ref()
            .is_some_and(|m| m.review_streams.contains(outlet.as_str()))
        {
            let mut issue = CheckIssue::new(Review, "feed_review", "来源已变更，请复核进料配方")
                .at(id)
                .field("composition");
            issue.stream_id = Some(outlet.to_string());
            issues.push(issue);
        }
        if flow.components.is_empty() {
            return;
        }
    }
    if let Err(error) = check_requirements(flow, unit, kind, duties) {
        let category = if error.blocking { Conflict } else { Missing };
        let mut issue = CheckIssue::new(category, "specification", error.zh).at(id);
        if kind == Kind::Feed {
            issue = issue.field("composition");
            issue.stream_id = stream.map(ToString::to_string);
            if let Some(feed) = stream.and_then(|s| flow.streams.get(s)) {
                issue.component_id = flow
                    .components
                    .keys()
                    .find(|c| !feed.overall_mole_fractions.contains_key(*c))
                    .map(ToString::to_string);
            }
        } else {
            issue = issue.field(if error.pressure { "pressure" } else { "mode" });
        }
        issues.push(issue);
    }
}
