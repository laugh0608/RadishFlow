//! One projection of official inputs for both duplicate detection and history
//! comparison. Snapshots retain the v4 bytes separately, including presentation.
use super::{AppState, Diagnostic, files};
use rf_model::{Flowsheet, UnitNode};
use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan};
use rf_types::{ComponentId, StreamId, UnitId};
use rf_ui::{BuiltinUnitKind, flow_plan::FlowPlanConfiguration};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDifference {
    pub group: String,
    pub label: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub unit_id: Option<String>,
    pub stream_id: Option<String>,
}

// Match by typed ID, even when equipment and streams share the same text.
// Keep numerical and source comparisons independent of the rendered labels.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Package,
    Version,
    Fingerprint,
    Component(ComponentId),
    Formula(ComponentId),
    Unit(UnitId),
    Name(UnitId),
    Stream(StreamId),
    Port(UnitId, String, &'static str, &'static str),
    Mode(UnitId),
    Temperature(UnitId),
    Pressure(UnitId),
    Duty(UnitId),
    RecipeTemperature(StreamId),
    RecipePressure(StreamId),
    Rate(StreamId),
    Fraction(StreamId, ComponentId),
    Review(StreamId),
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Text(String),
    Number(f64, &'static str),
    Connection(Option<StreamId>),
    Unspecified,
    FixedDuty,
    FixedTemperature,
    IsothermalFlash,
    AdiabaticFlash,
    FromFeedStream,
    FromInlet,
    PendingReview(bool),
}

impl Value {
    fn display(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Number(x, "") => x.to_string(),
            Self::Number(x, unit) => format!("{x} {unit}"),
            Self::Connection(Some(id)) => format!("流股 {id}"),
            Self::Connection(None) => "未连接".into(),
            Self::Unspecified => "未指定".into(),
            Self::FixedDuty => "定负荷".into(),
            Self::FixedTemperature => "定温".into(),
            Self::IsothermalFlash => "定温定压".into(),
            Self::AdiabaticFlash => "绝热定压".into(),
            Self::FromFeedStream => "沿用出口流股".into(),
            Self::FromInlet => "沿用入口".into(),
            Self::PendingReview(true) => "待复核".into(),
            Self::PendingReview(false) => "无待复核项".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ModelInputs(Arc<BTreeMap<Field, Value>>);

impl ModelInputs {
    pub(super) fn from_app(app: &AppState, reviews: &BTreeSet<String>) -> Self {
        let w = &app.workspace;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
            unreachable!("modeling workspaces require the acyclic PR76 plan")
        };
        Self::capture(&w.document.flowsheet, heat_duties_w, reviews)
    }

    pub(super) fn read(bytes: &[u8], reviews: &BTreeSet<String>) -> Result<Self, Diagnostic> {
        let invalid =
            || Diagnostic::new("studio.case.history_inputs", "无法读取建模版本的正式输入。");
        let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
        let ProjectV4Read::Editable(project) =
            project_v4::parse_with_support(text, FlowPlanSupport::Pr76).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        let StoredFlowPlan::Pr76(plan) = &project.steady_state_plan else {
            return Err(invalid());
        };
        Ok(Self::capture(
            &project.document.flowsheet,
            &plan.heat_duties_w,
            reviews,
        ))
    }

    // Historical declarations can outlive the bundled implementation.
    pub(super) fn with_package(mut self, version: &str, fingerprint: &str) -> Self {
        if self.0.contains_key(&Field::Package) {
            let fields = Arc::make_mut(&mut self.0);
            fields.insert(Field::Version, Value::Text(version.into()));
            fields.insert(Field::Fingerprint, Value::Text(fingerprint.into()));
        }
        self
    }

    fn capture(
        flow: &Flowsheet,
        duties: &BTreeMap<UnitId, f64>,
        reviews: &BTreeSet<String>,
    ) -> Self {
        use Value::*;
        let mut fields = BTreeMap::new();
        if let Some(id) = flow.property_package_id() {
            fields.insert(Field::Package, Text(id.into()));
        }
        for (id, c) in &flow.components {
            fields.insert(Field::Component(id.clone()), Text(c.name.clone()));
            if let Some(formula) = &c.formula {
                fields.insert(Field::Formula(id.clone()), Text(formula.clone()));
            }
        }
        for unit in flow.units.values() {
            capture_unit(&mut fields, flow, unit, duties.contains_key(&unit.id));
        }
        for (id, &w) in duties {
            fields.insert(Field::Duty(id.clone()), Number(w, "W"));
        }
        for (id, s) in &flow.streams {
            fields.insert(Field::Stream(id.clone()), Text(s.name.clone()));
            // Without a recipe, mirrored outlet values and constructor defaults
            // are placeholders. A detached or reassigned recipe remains input.
            if s.overall_mole_fractions.is_empty() {
                continue;
            }
            fields.insert(
                Field::RecipeTemperature(id.clone()),
                Number(s.temperature_k, "K"),
            );
            fields.insert(
                Field::RecipePressure(id.clone()),
                Number(s.pressure_pa, "Pa"),
            );
            fields.insert(
                Field::Rate(id.clone()),
                Number(s.total_molar_flow_mol_s, "mol/s"),
            );
            for (component, &x) in &s.overall_mole_fractions {
                fields.insert(
                    Field::Fraction(id.clone(), component.clone()),
                    Number(x, ""),
                );
            }
            fields.insert(
                Field::Review(id.clone()),
                PendingReview(reviews.contains(id.as_str())),
            );
        }
        Self(Arc::new(fields)).with_package(files::PACKAGE_VERSION, files::PAYLOAD_FINGERPRINT)
    }

    pub(super) fn reserve(&self, app: &mut AppState) {
        app.workspace.reserve_historical_object_ids(
            self.0.keys().filter_map(|field| match field {
                Field::Unit(id) => Some(id.clone()),
                _ => None,
            }),
            self.0.keys().filter_map(|field| match field {
                Field::Stream(id) => Some(id.clone()),
                _ => None,
            }),
        );
    }

    /// The working copy follows the same rule as a child of the baseline.
    /// Undo can restore an object absent in its immediate parent. Its first
    /// appearance must still be an ancestor, with the original equipment type.
    pub(super) fn valid_lineage<'a>(
        snapshots: impl IntoIterator<Item = (&'a ModelInputs, Option<usize>)>,
    ) -> bool {
        let snapshots: Vec<_> = snapshots.into_iter().collect();
        if snapshots.is_empty() || snapshots[0].1.is_some() {
            return false;
        }
        let mut children = vec![Vec::new(); snapshots.len()];
        for (i, &(_, parent)) in snapshots.iter().enumerate().skip(1) {
            let Some(parent) = parent.filter(|&p| p < i) else {
                return false;
            };
            children[parent].push(i);
        }

        // Walk the tree without recursive calls or cloning the ID sets at each
        // branch. Retain the introducing node even after leaving its subtree.
        let mut origins = BTreeMap::new();
        let mut active = vec![false; snapshots.len()];
        let mut stack = vec![(0, false)];
        while let Some((i, leaving)) = stack.pop() {
            active[i] = !leaving;
            if leaving {
                continue;
            }
            let (inputs, _) = snapshots[i];
            for (field, value) in inputs.0.iter() {
                let kind = match field {
                    Field::Unit(_) => Some(value),
                    Field::Stream(_) => None,
                    _ => continue,
                };
                let (origin, original_kind) = *origins.entry(field).or_insert((i, kind));
                if !active[origin] || original_kind != kind {
                    return false;
                }
            }
            stack.push((i, true));
            stack.extend(children[i].iter().map(|&child| (child, false)));
        }
        true
    }

    pub(super) fn diff(&self, other: &Self) -> Vec<ModelDifference> {
        self.0
            .keys()
            .chain(other.0.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|field| {
                let before = self.0.get(field);
                let after = other.0.get(field);
                (before != after).then(|| field.difference(before, after))
            })
            .collect()
    }
}

fn capture_unit(
    fields: &mut BTreeMap<Field, Value>,
    flow: &Flowsheet,
    unit: &UnitNode,
    has_duty: bool,
) {
    use BuiltinUnitKind::*;
    use Value::*;
    let id = &unit.id;
    fields.insert(Field::Unit(id.clone()), Text(unit.kind.clone()));
    fields.insert(Field::Name(id.clone()), Text(unit.name.clone()));
    for port in &unit.ports {
        let field = Field::Port(
            id.clone(),
            port.name.clone(),
            port.kind.as_str(),
            port.direction.as_str(),
        );
        fields.insert(field, Connection(port.stream_id.clone()));
    }
    let kind = BuiltinUnitKind::parse(&unit.kind);
    let has_recipe = kind == Some(Feed)
        && unit
            .material_outlets()
            .filter_map(|port| port.stream_id.as_ref())
            .any(|id| {
                flow.streams
                    .get(id)
                    .is_some_and(|s| !s.overall_mole_fractions.is_empty())
            });
    let p = &unit.parameters;
    let temperature = p.outlet_temperature_k;
    let pressure = p.outlet_pressure_pa;
    let mode = match kind {
        Some(Heater) if has_duty => Some(FixedDuty),
        Some(Heater) if temperature.is_some() => Some(FixedTemperature),
        Some(FlashDrum) if temperature.is_some() => Some(IsothermalFlash),
        Some(FlashDrum) if pressure.is_some() => Some(AdiabaticFlash),
        Some(Heater | FlashDrum) => Some(Unspecified),
        _ => None,
    };
    if let Some(mode) = mode {
        fields.insert(Field::Mode(id.clone()), mode);
    }
    if let Some(k) = temperature {
        fields.insert(Field::Temperature(id.clone()), Number(k, "K"));
    } else if has_recipe {
        fields.insert(Field::Temperature(id.clone()), FromFeedStream);
    }
    if let Some(pa) = pressure {
        fields.insert(Field::Pressure(id.clone()), Number(pa, "Pa"));
    } else if has_recipe {
        fields.insert(Field::Pressure(id.clone()), FromFeedStream);
    } else if matches!(kind, Some(Heater | Valve)) {
        fields.insert(Field::Pressure(id.clone()), FromInlet);
    }
}

impl Field {
    fn difference(&self, before: Option<&Value>, after: Option<&Value>) -> ModelDifference {
        use Field::*;
        let unit = |group, id: &UnitId, label: &str| {
            (group, format!("{id} {label}"), Some(id.to_string()), None)
        };
        let stream = |group, id: &StreamId, label: &str| {
            (group, format!("{id} {label}"), None, Some(id.to_string()))
        };
        let (group, label, unit_id, stream_id) = match self {
            Package => ("物性依赖", "物性包 ID".into(), None, None),
            Version => ("物性依赖", "物性包版本".into(), None, None),
            Fingerprint => ("物性依赖", "参数指纹".into(), None, None),
            Component(id) => ("工程组分", format!("{id} 组分"), None, None),
            Formula(id) => ("工程组分", format!("{id} 分子式"), None, None),
            Unit(id) => unit("流程拓扑", id, "设备类型"),
            Name(id) => unit("流程拓扑", id, "设备名称"),
            Stream(id) => stream("流程拓扑", id, "流股名称"),
            Port(id, name, kind, direction) => {
                unit("流程拓扑", id, &format!("{name} 端口 ({kind} {direction})"))
            }
            Mode(id) => unit("设备规格", id, "规格模式"),
            Temperature(id) => unit("设备规格", id, "出口温度"),
            Pressure(id) => unit("设备规格", id, "出口绝压"),
            Duty(id) => unit("计算计划", id, "热负荷"),
            RecipeTemperature(id) => stream("进料配方", id, "温度"),
            RecipePressure(id) => stream("进料配方", id, "绝压"),
            Rate(id) => stream("进料配方", id, "总摩尔流量"),
            Fraction(id, c) => stream("进料配方", id, &format!("{c} 摩尔分率")),
            Review(id) => stream("来源复核", id, "配方来源"),
        };
        ModelDifference {
            group: group.to_owned(),
            label,
            before: before.map(Value::display),
            after: after.map(Value::display),
            unit_id,
            stream_id,
        }
    }
}
