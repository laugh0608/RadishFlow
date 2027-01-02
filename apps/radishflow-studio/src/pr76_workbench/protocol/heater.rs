//! Session-only desktop projection. No path, run ticket, plan patch or
//! candidate value is accepted from the page.
use super::*;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HeaterOperation {
    Open {
        unit_id: String,
        reading: Option<HeaterReading>,
    },
    Check {
        action_id: String,
        fields: HeaterFields,
    },
    Step {
        action_id: String,
        step: HeaterStep,
    },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeaterReading {
    pub result_id: String,
    pub stream_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HeaterFields {
    pub target: String,
    pub lower: String,
    pub upper: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaterStep {
    Edit,
    Trial,
    Preview,
    Dismiss,
    Adopt,
    Forward,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaterStage {
    Draft,
    Ready,
    Trial,
    Candidate,
    Preview,
    Adopted,
    Forward,
    Reviewed,
    Blocked,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeaterDesignView {
    pub task_id: String,
    pub action_id: String,
    pub unit_id: String,
    pub stream_id: String,
    pub observed_k: Option<f64>,
    pub fields: HeaterFields,
    pub stage: HeaterStage,
    pub message: Option<String>,
    pub check: Option<HeaterCheck>,
    pub trial: Option<HeaterTrialView>,
    pub forward: Option<HeaterVerdict>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeaterCheck {
    pub before_w: f64,
    pub target_k: f64,
    pub lower_w: f64,
    pub upper_w: f64,
    pub outlet_pressure_pa: Option<f64>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeaterTrialView {
    pub duty_w: f64,
    pub method: String,
    pub fingerprint: String,
    pub temperature_pass_k: f64,
    pub evidence: HeaterEvidence,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeaterEvidence {
    pub actual_k: f64,
    pub residual_k: f64,
    pub component_mol_s: f64,
    pub energy_w: f64,
    pub scaled: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeaterVerdict {
    pub result_id: String,
    pub met: Option<bool>,
    pub evidence: Option<HeaterEvidence>,
}
