//! Check committed acyclic PR76 inputs without starting a solver or changing the document.
//! Drafts and the freshness of the confirmed package belong to the editor.
use crate::modeling_specifications::SpecificationTarget;
use rf_flowsheet::{
    pressure_context::document_pressure_context,
    specifications::{
        InletPressureLimit, ParameterViolation, UnitParameter, check_parameter_value,
        input_specification,
    },
};
use rf_model::{Flowsheet, UnitNode};
use rf_types::{RfError, UnitId};
use rf_ui::{BuiltinUnitKind, flow_plan::FlowPlanConfiguration, pr76_feed::FeedInput};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub blocking: bool,
    pub unit: Option<UnitId>,
    pub connection: Option<Box<SpecificationTarget>>,
    pub pressure: bool,
    pub basis: bool,
    pub zh: String,
    pub en: String,
}

impl Issue {
    fn missing(zh: &str, en: &str) -> Self {
        Self {
            blocking: false,
            unit: None,
            connection: None,
            pressure: false,
            basis: false,
            zh: zh.into(),
            en: en.into(),
        }
    }

    fn at(mut self, unit: &UnitId) -> Self {
        self.unit = Some(unit.clone());
        self
    }

    fn blocked(error: RfError) -> Self {
        let context = error.context();
        let code = context.diagnostic_code().unwrap_or(error.code().as_str());
        let reason = match code {
            "solver.topological_ordering.self_loop_cycle"
            | "solver.topological_ordering.two_unit_cycle"
            | "solver.topological_ordering" => "流程存在回路，请检查连接",
            "solver.pr76.conflicting_heat_specifications" => "加热器定温和定负荷不能同时指定",
            _ => "请检查流程输入",
        };
        let detail = if error.message().starts_with(code) {
            error.message().to_owned()
        } else {
            format!("{code} · {}", error.message())
        };
        Self {
            blocking: true,
            unit: context.related_unit_ids().first().cloned(),
            connection: context
                .related_port_targets()
                .first()
                .cloned()
                .map(SpecificationTarget::Port)
                .map(Box::new),
            zh: format!("{reason} · {detail}"),
            en: detail,
            pressure: false,
            basis: false,
        }
    }

    fn connection(error: RfError) -> Self {
        let context = error.context();
        match (
            context.diagnostic_code(),
            context.related_port_targets().first(),
            context.related_stream_ids().first(),
        ) {
            (
                Some(
                    "solver.connection_validation.unbound_inlet_port"
                    | "solver.connection_validation.unbound_outlet_port",
                ),
                Some(port),
                _,
            ) => {
                let name = &port.port_name;
                Self {
                    connection: Some(Box::new(SpecificationTarget::Port(port.clone()))),
                    ..Self::missing(
                        &format!("请连接端口 {name}"),
                        &format!("Connect port {name}"),
                    )
                    .at(&port.unit_id)
                }
            }
            (
                Some(
                    "solver.connection_validation.orphan_stream"
                    | "solver.connection_validation.missing_upstream_source",
                ),
                _,
                Some(stream),
            ) => Self {
                unit: context.related_unit_ids().first().cloned(),
                connection: Some(Box::new(SpecificationTarget::Stream(stream.clone()))),
                ..Self::missing(
                    &format!("请连接流股 {stream} 的上游出口"),
                    &format!("Connect the source for stream {stream}"),
                )
            },
            _ => Self::blocked(error),
        }
    }
}

pub fn check(flow: &Flowsheet, duties: &BTreeMap<UnitId, f64>, bound: bool) -> Result<(), Issue> {
    if !bound || flow.property_package_id().is_none() {
        return Err(Issue {
            basis: true,
            ..Issue::missing("请确认物性包", "Confirm the property package")
        });
    }
    if flow.components.is_empty() {
        return Err(Issue {
            basis: true,
            ..Issue::missing("请选择组分", "Select components")
        });
    }
    if flow.units.is_empty() {
        return Err(Issue::missing("请添加进料", "Add a Feed"));
    }

    FlowPlanConfiguration::Pr76 {
        heat_duties_w: duties.clone(),
    }
    .validate_pr76_heat_duties(flow)
    .map_err(Issue::blocked)?;
    let order = rf_solver::sequential_execution_order(flow).map_err(Issue::connection)?;
    for id in order {
        let unit = &flow.units[&id];
        let kind = match BuiltinUnitKind::parse(&unit.kind) {
            Some(
                kind @ (BuiltinUnitKind::Feed
                | BuiltinUnitKind::Heater
                | BuiltinUnitKind::Valve
                | BuiltinUnitKind::FlashDrum),
            ) => kind,
            _ => {
                return Err(Issue {
                    blocking: true,
                    ..Issue::missing(
                        "此设备不支持 PR76 编辑计算",
                        "Unit not supported by the PR76 editor",
                    )
                    .at(&id)
                });
            }
        };
        check_requirements(flow, unit, kind, duties)?;
        let limit = unit
            .parameters
            .outlet_pressure_pa
            .and_then(|_| document_pressure_context(flow, unit, kind).limit());
        check_parameters(unit, kind, limit)?;
    }
    Ok(())
}

pub(crate) fn check_requirements(
    flow: &Flowsheet,
    unit: &UnitNode,
    kind: BuiltinUnitKind,
    duties: &BTreeMap<UnitId, f64>,
) -> Result<(), Issue> {
    let id = &unit.id;
    // PR76 has different required fields from the demo authoring rules.
    // An absent Valve or Heater pressure inherits the inlet pressure.
    match kind {
        BuiltinUnitKind::Feed => check_feed(flow, id)?,
        BuiltinUnitKind::Heater
            if unit.parameters.outlet_temperature_k.is_none() && !duties.contains_key(id) =>
        {
            return Err(Issue::missing(
                "请指定加热器出口温度或热负荷",
                "Specify Heater outlet temperature or heat duty",
            )
            .at(id));
        }
        BuiltinUnitKind::FlashDrum if unit.parameters.outlet_pressure_pa.is_none() => {
            return Err(Issue {
                pressure: true,
                ..Issue::missing("请填写闪蒸罐出口压力", "Specify Flash outlet pressure").at(id)
            });
        }
        _ => {}
    }
    Ok(())
}

fn check_feed(flow: &Flowsheet, id: &UnitId) -> Result<(), Issue> {
    let input = FeedInput::read(flow, id).map_err(Issue::blocked)?;
    // A new outlet has numeric defaults but no recipe. Selecting another
    // project component later also requires an explicit fraction, even 0.
    if flow
        .components
        .keys()
        .any(|c| !input.fractions.contains_key(c))
    {
        return Err(Issue::missing(
            "请补齐并应用进料规格和组成",
            "Complete and apply Feed inputs and composition",
        )
        .at(id));
    }
    input
        .validate(flow)
        .map_err(|error| Issue::blocked(error).at(id))
}

pub(crate) fn check_parameters(
    unit: &UnitNode,
    kind: BuiltinUnitKind,
    limit: Option<InletPressureLimit>,
) -> Result<(), Issue> {
    for &parameter in input_specification(kind).parameters {
        let Some(value) = parameter.value(&unit.parameters) else {
            continue;
        };
        let pressure = parameter == UnitParameter::OutletPressure;
        if let Err(reason) = check_parameter_value(kind, parameter, value, limit.as_ref()) {
            let issue = match reason {
                ParameterViolation::AboveInletPressure => Issue::missing(
                    "出口压力超过入口压力",
                    "Outlet pressure exceeds inlet pressure",
                ),
                _ if pressure => Issue::missing(
                    "出口压力须为正有限值",
                    "Outlet pressure must be positive and finite",
                ),
                _ => Issue::missing(
                    "出口温度须为正有限值",
                    "Outlet temperature must be positive and finite",
                ),
            };
            return Err(Issue {
                blocking: true,
                pressure,
                ..issue.at(&unit.id)
            });
        }
    }
    Ok(())
}
