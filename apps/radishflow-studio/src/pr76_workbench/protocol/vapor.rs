//! Read-only measurements and receipts. The action schema is shared with
//! temperature tasks. No candidate or search setting is supplied by the page.
use super::*;
use crate::design_specifications::heater::vapor::{VaporProgress, VaporStage};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporDesignView {
    pub task_id: String,
    pub action_id: String,
    pub stage: HeaterStage,
    pub unit_id: String,
    pub heater_id: String,
    pub stream_id: String,
    pub liquid_id: String,
    pub observed_mol_s: Option<f64>,
    pub observed_result_id: Option<String>,
    pub fields: HeaterFields,
    pub message: Option<String>,
    pub check: Option<VaporCheck>,
    pub progress: Option<VaporProgressView>,
    pub failure: Option<VaporFailure>,
    pub trial: Option<VaporTrialView>,
    pub forward: Option<VaporVerdict>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporCheck {
    pub before_w: f64,
    pub target_mol_s: f64,
    pub lower_w: f64,
    pub upper_w: f64,
    pub outlet_pressure_pa: Option<f64>,
    pub fingerprint: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporTrialView {
    pub duty_w: f64,
    pub method: String,
    pub fingerprint: String,
    pub samples: usize,
    pub search_residual_mol_s: f64,
    pub evidence: VaporEvidence,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporEvidence {
    pub actual_mol_s: f64,
    pub residual_mol_s: f64,
    pub component_mol_s: f64,
    pub energy_w: f64,
    pub scaled: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporVerdict {
    pub result_id: String,
    pub met: Option<bool>,
    pub evidence: Option<VaporEvidence>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum VaporCheckpoint {
    Load,
    Probe { duty_w: f64 },
    Search,
    VerifySearch,
    Replay { duty_w: f64 },
    VerifyReplay { duty_w: f64 },
    Receive,
}

impl From<VaporStage> for VaporCheckpoint {
    fn from(stage: VaporStage) -> Self {
        match stage {
            VaporStage::Load => Self::Load,
            VaporStage::Probe { duty_w } => Self::Probe { duty_w },
            VaporStage::Search => Self::Search,
            VaporStage::VerifySearch => Self::VerifySearch,
            VaporStage::Replay { duty_w } => Self::Replay { duty_w },
            VaporStage::VerifyReplay { duty_w } => Self::VerifyReplay { duty_w },
            VaporStage::Receive => Self::Receive,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporFailure {
    pub stage: VaporCheckpoint,
    pub diagnostic: Diagnostic,
    pub samples: Option<usize>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporSample {
    pub duty_w: f64,
    pub residual_mol_s: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaporProgressView {
    pub stage: VaporCheckpoint,
    pub completed: usize,
    pub last: Option<VaporSample>,
}

impl From<VaporProgress> for VaporProgressView {
    fn from(value: VaporProgress) -> Self {
        Self {
            stage: value.stage.into(),
            completed: value.completed,
            last: value.last.map(|s| VaporSample {
                duty_w: s.input,
                residual_mol_s: s.residual,
            }),
        }
    }
}
