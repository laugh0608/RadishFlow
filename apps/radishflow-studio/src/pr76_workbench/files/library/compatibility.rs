//! Pure checks on an integrity-verified working copy. The host separately
//! checks the installed resources and grants access to the staged editor.
use super::*;
use rf_store::project_v4::{
    self, FlowPlanSupport, ProjectV4Read, RequiredCapability, StoredFlowPlan,
};
use serde::Deserialize as _;
use serde_json::{Value, json};

#[derive(Clone, serde::Serialize, serde::Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Requirements {
    schema_version: u32,
    required_capabilities: Vec<RequiredCapability>,
    method_id: String,
    method_version: u32,
    package_id: String,
    pub(super) package_version: String,
    pub(super) payload_fingerprint: String,
    // Canonical project IDs, independent of the order in the package payload.
    component_ids: Vec<String>,
}

pub(super) fn requirements() -> Requirements {
    Requirements {
        schema_version: project_v4::VERSION,
        required_capabilities: [
            project_v4::FLOW_PLAN_CAPABILITY,
            project_v4::PR76_CAPABILITY,
        ]
        .map(|id| RequiredCapability {
            id: id.into(),
            version: 1,
        })
        .into(),
        method_id: project_v4::PR76_METHOD.into(),
        method_version: 1,
        package_id: PACKAGE_ID.into(),
        package_version: "2026.12.1".into(),
        payload_fingerprint: PAYLOAD_FINGERPRINT.into(),
        component_ids: ["comp-a", "comp-b", "comp-c", "comp-d"]
            .map(String::from)
            .into(),
    }
}

fn row(label: &str, status: CheckStatus, detail: impl Into<String>) -> CaseCheck {
    CaseCheck {
        label: label.into(),
        status,
        detail: detail.into(),
    }
}

pub(super) fn version(label: &str, recorded: Option<&str>, software: &str) -> CaseCheck {
    match recorded.filter(|s| !s.trim().is_empty()) {
        Some(v) if v == software => row(label, CheckStatus::Ok, v),
        Some(v) => row(
            label,
            CheckStatus::Notice,
            format!("{v}，本机 {software}，按实际能力检查"),
        ),
        None => row(
            label,
            CheckStatus::Notice,
            format!("版本未知，本机 {software}，按实际能力检查"),
        ),
    }
}

const FORMAT: &str = "工程格式";
const CAPABILITIES: &str = "必需能力";
const METHOD: &str = "物性方法";
const PACKAGE: &str = "物性包声明";
const COMPONENTS: &str = "组分与引用";
const FIELDS: &str = "字段与单位";

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Managed,
    DeliveryV1,
}

fn stop(mut rows: Vec<CaseCheck>, label: &str, reason: impl Into<String>) -> Vec<CaseCheck> {
    rows.push(row(label, CheckStatus::Blocked, reason));
    let labels = [FORMAT, CAPABILITIES, METHOD, PACKAGE, COMPONENTS, FIELDS];
    for next in labels.into_iter().skip_while(|item| *item != label).skip(1) {
        rows.push(row(next, CheckStatus::Unknown, "前置检查未通过，未核查"));
    }
    rows
}

fn unsupported_capability(actual: &[RequiredCapability], local: &[RequiredCapability]) -> String {
    if let Some(cap) = actual.iter().find(|cap| !local.contains(cap))
        && !cap.id.is_empty()
        && cap.id.len() <= 64
        && cap
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return format!(
            "本机不支持 {} v{}，请使用支持该能力的工作台",
            cap.id, cap.version
        );
    }
    "必需能力列表与四组分样例不符，请核对 flow-plan 与 pr76-steady-state v1".into()
}

fn components_match(flow: &Value, ids: &[String]) -> bool {
    let Some(components) = flow["components"].as_object() else {
        return false;
    };
    let Some(streams) = flow["streams"].as_object() else {
        return false;
    };
    components.len() == ids.len()
        && ids
            .iter()
            .all(|id| components.get(id).is_some_and(|c| c["id"] == *id))
        && streams.contains_key("s-feed")
        && streams.iter().all(|(name, stream)| {
            stream["overall_mole_fractions"]
                .as_object()
                .is_some_and(|fractions| {
                    if name == "s-feed" {
                        fractions.len() == ids.len()
                            && ids.iter().all(|id| fractions.contains_key(id))
                    } else {
                        fractions.is_empty()
                    }
                })
        })
}

pub(super) fn check(
    bytes: &[u8],
    required: &Requirements,
    creator: Option<&str>,
    writer: Option<&str>,
    software: &str,
    scope: Scope,
) -> Vec<CaseCheck> {
    let mut rows = vec![
        version("创建软件", creator, software),
        version("写入软件", writer, software),
    ];
    let local = requirements();
    let Ok(text) = std::str::from_utf8(bytes) else {
        return stop(rows, FORMAT, "工程编码无效，请从可信副本恢复");
    };
    let Ok(body) =
        rf_store::strict_json::validate(bytes).and_then(|()| serde_json::from_str::<Value>(text))
    else {
        return stop(rows, FORMAT, "工程 JSON 损坏或有重复字段，请从可信副本恢复");
    };
    if body["kind"] != "radishflow.project-file"
        || body["schemaVersion"] != local.schema_version
        || required.schema_version != local.schema_version
    {
        return stop(
            rows,
            FORMAT,
            "清单与工程须同时符合 v4，请使用匹配的软件版本或恢复副本",
        );
    }
    rows.push(row(FORMAT, CheckStatus::Ok, "工程 v4"));
    let Ok(caps) = Vec::<RequiredCapability>::deserialize(&body["requiredCapabilities"]) else {
        return stop(rows, CAPABILITIES, "无法读取工程必需能力，请核对原工程");
    };
    for actual in [&caps, &required.required_capabilities] {
        if actual == &local.required_capabilities {
            continue;
        }
        return stop(
            rows,
            CAPABILITIES,
            unsupported_capability(actual, &local.required_capabilities),
        );
    }
    rows.push(row(
        CAPABILITIES,
        CheckStatus::Ok,
        "flow-plan 与 pr76-steady-state v1",
    ));
    if required.method_id != local.method_id
        || required.method_version != local.method_version
        || body["simulation"]["steadyStatePlan"]["method"]
            != json!({"id":local.method_id,"version":local.method_version})
    {
        return stop(rows, METHOD, "方法或契约不匹配，请使用支持该计划的工作台");
    }
    rows.push(row(METHOD, CheckStatus::Ok, "无循环 PR76，契约 v1"));
    let flow = &body["document"]["flowsheet"];
    if required.package_id != local.package_id
        || required.package_version != local.package_version
        || flow
            .get("thermo")
            .is_some_and(|v| v != &json!({"property_package_id": PACKAGE_ID}))
    {
        return stop(
            rows,
            PACKAGE,
            "包 ID、版本或工程声明不符，请核对内置四组分包",
        );
    }
    if required.payload_fingerprint != local.payload_fingerprint {
        return stop(
            rows,
            PACKAGE,
            "同名同版本包的参数指纹不同，请恢复匹配的包后重检",
        );
    }
    rows.push(row(
        PACKAGE,
        CheckStatus::Ok,
        format!("{PACKAGE_ID} {}，参数指纹匹配", local.package_version),
    ));
    if required.component_ids != local.component_ids
        || !components_match(flow, &local.component_ids)
    {
        return stop(
            rows,
            COMPONENTS,
            "组分 ID 或流股引用与内置四组分不符，请核对原工程",
        );
    }
    rows.push(row(
        COMPONENTS,
        CheckStatus::Ok,
        local.component_ids.join("、"),
    ));
    // Never infer editability from the manifest or a permissive Value parse.
    let supported = match project_v4::parse_with_support(text, FlowPlanSupport::Pr76) {
        Ok(ProjectV4Read::Editable(p))
            if matches!(p.steady_state_plan, StoredFlowPlan::Pr76(_)) =>
        {
            match scope {
                Scope::Managed => {
                    saved::check_managed_project(&body, &p.document.flowsheet).is_ok()
                }
                Scope::DeliveryV1 => saved::check_project(bytes).is_ok(),
            }
        }
        _ => false,
    };
    if !supported {
        return stop(
            rows,
            FIELDS,
            "字段、引用、单位或拓扑超出样例编辑范围，请核对原工程",
        );
    }
    let detail = match scope {
        Scope::Managed => {
            "四组分模板，进料温度 (K)、绝压 (Pa)、摩尔流量 (mol/s)、摩尔分率与热负荷 (W)"
        }
        Scope::DeliveryV1 => "符合单版交付 v1 的四组分模板，进料温度 (K) 与热负荷 (W) 可变",
    };
    rows.push(row(FIELDS, CheckStatus::Ok, detail));
    rows
}

#[cfg(test)]
mod tests;
