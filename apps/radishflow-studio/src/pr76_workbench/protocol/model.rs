//! Summaries keep full projects, paths and history payloads in the host.
//! Only the requested pair of revisions is projected into comparison rows.
use super::*;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelHistory {
    pub base_snapshot_id: String,
    pub versions: Vec<ModelVersion>,
    pub current: ModelSummary,
    pub saved: ModelSummary,
    pub current_match: Option<u32>,
    pub saved_match: Option<u32>,
    pub current_equals_saved: bool,
    pub version_id: Option<String>,
    pub comparison: Option<ModelComparison>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelComparison {
    pub left_id: String,
    pub right_id: String,
    pub rows: Vec<ModelDifference>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelVersion {
    pub snapshot_id: String,
    pub number: u32,
    pub parent_snapshot_id: Option<String>,
    pub name: String,
    pub note: String,
    pub created_at_ms: u64,
    pub software_version: String,
    pub written_with_version: String,
    pub sha256: String,
    pub layout: VersionLayout,
    // Matching the bundled resource does not restore a live binding.
    pub dependency_matches: bool,
    pub inputs: ModelSummary,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VersionLayout {
    Available,
    Missing,
    Damaged,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelSummary {
    pub unit_count: usize,
    pub stream_count: usize,
    pub component_ids: Vec<String>,
    pub review_streams: Vec<String>,
    pub package_id: Option<String>,
    pub package_version: Option<String>,
    pub payload_fingerprint: Option<String>,
    pub method_id: String,
    pub method_version: u32,
}

impl ModelSummary {
    pub(in crate::pr76_workbench) fn from_flow(
        flow: &rf_model::Flowsheet,
        reviews: &std::collections::BTreeSet<String>,
    ) -> Self {
        let package_id = flow.property_package_id().map(String::from);
        Self {
            unit_count: flow.units.len(),
            stream_count: flow.streams.len(),
            component_ids: flow.components.keys().map(ToString::to_string).collect(),
            review_streams: reviews.iter().cloned().collect(),
            package_version: package_id.as_ref().map(|_| files::PACKAGE_VERSION.into()),
            payload_fingerprint: package_id
                .as_ref()
                .map(|_| files::PAYLOAD_FINGERPRINT.into()),
            package_id,
            method_id: rf_store::project_v4::PR76_METHOD.into(),
            method_version: 1,
        }
    }
}
