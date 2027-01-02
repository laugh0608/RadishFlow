//! The serialized interface never accepts paths, raw workspaces, access flags or run tickets.
use super::*;
use serde::{Deserialize, Serialize};

mod heater;
mod vapor;
pub use vapor::*;
mod model;
pub use heater::*;
pub use model::*;
mod topology;
pub use topology::*;

pub const PROTOCOL_VERSION: u8 = 1;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub protocol_version: u8,
    pub request_id: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub view_id: String,
    pub action: Command,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(
    tag = "command",
    content = "payload",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Command {
    AttachWorkbench,
    GetSnapshot,
    HeaterDesign(HeaterOperation),
    /// Same sealed actions. Open refers to the measuring flash drum.
    VaporDesign(HeaterOperation),
    ListCases,
    CreateBlankCase {
        name: String,
    },
    CreateCase {
        name: String,
    },
    OpenCase {
        case_id: String,
        preview_id: String,
    },
    PreviewExport {
        case_id: String,
        preview_id: String,
    },
    ChooseExport {
        export_id: String,
        snapshot_id: String,
        disclose: bool,
    },
    ConfirmExport {
        confirmation_id: String,
    },
    InspectDelivery,
    InspectImport,
    PrepareImport {
        inspection_id: String,
        name: String,
        another: bool,
    },
    ConfirmImport {
        confirmation_id: String,
    },
    DismissDelivery,
    PreviewFork {
        case_id: String,
        preview_id: String,
    },
    ForkCase {
        fork_id: String,
        snapshot_id: String,
        name: String,
    },
    CloseCase,
    OpenSampleCopy,
    OpenSavedCopy,
    SelectPackage,
    ConfirmFeedReview {
        review_id: String,
    },
    ResolveUpgrade {
        upgrade_id: String,
        confirm: bool,
    },
    ConfirmPackage {
        candidate_id: String,
    },
    ConfirmComponents {
        candidate_id: String,
        component_ids: Vec<String>,
    },
    DiscardPackage {
        candidate_id: String,
    },
    UpdateDraft {
        draft_id: String,
        field: FieldKey,
        text: String,
    },
    EditEquipment {
        draft_id: String,
        unit_id: String,
        edit: EquipmentEdit,
    },
    EditFeed {
        draft_id: String,
        unit_id: String,
        target: FeedTarget,
        edit: FeedEdit,
    },
    PasteFeed {
        draft_id: String,
        unit_id: String,
        stream_id: String,
        edit: PasteEdit,
    },
    SwitchUnit {
        draft_id: String,
        unit: PowerUnit,
    },
    ApplyDraft {
        submission_id: String,
        intent: ApplyIntent,
    },
    DiscardDraft {
        draft_id: String,
    },
    PlaceUnit {
        place_id: String,
        kind: PlacementKind,
        x: f64,
        y: f64,
    },
    MoveUnit {
        edit_id: String,
        unit_id: String,
        x: f64,
        y: f64,
    },
    SetViewport {
        edit_id: String,
        #[serde(deserialize_with = "viewport_or_fit")]
        viewport: Option<CanvasViewport>,
    },
    PreviewTopology {
        edit_id: String,
        edit: TopologyEdit,
    },
    ConfirmTopology {
        preview_id: String,
    },
    CancelTopology {
        preview_id: String,
    },
    Undo {
        history_id: String,
    },
    Redo {
        redo_id: String,
    },
    PauseAuto,
    ResumeAuto,
    CancelRun {
        run_id: String,
    },
    CompareModelVersions {
        left_id: String,
        right_id: String,
    },
    FreezeModelVersion {
        version_id: String,
        name: String,
        note: String,
        confirm_upgrade: bool,
    },
    ContinueModelVersion {
        version_id: String,
        snapshot_id: String,
        choice: BranchChoice,
        confirm_upgrade: bool,
    },
    SaveVersion {
        save_id: String,
        name: String,
        note: String,
    },
    ContinueVersion {
        save_id: String,
        snapshot_id: String,
        choice: BranchChoice,
    },
    SaveCopy {
        save_id: String,
    },
    ResolveClose {
        close_id: String,
        choice: CloseChoice,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BranchChoice {
    Continue,
    Keep,
    Discard,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CloseChoice {
    Save,
    Discard,
    Return,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Accepted,
    Rejected,
    Cancelled,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub protocol_version: u8,
    pub request_id: Option<String>,
    pub session_id: String,
    pub view_id: String,
    pub sequence: u64,
    pub outcome: Outcome,
    pub diagnostic: Option<Diagnostic>,
    pub data: Option<Update>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Update {
    Snapshot(Box<Snapshot>),
    Changes(Vec<Change>),
}

/// Each changed section replaces the previous section, including explicit nulls.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Change {
    Graph(Option<GraphView>),
    Drafts(Vec<DraftView>),
    Package(PackageView),
    Controls(Controls),
    Result(Option<AcceptedResult>),
    Issue(Option<Diagnostic>),
    Close(Option<CloseView>),
    Library(Option<LibraryView>),
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub graph: Option<GraphView>,
    pub drafts: Vec<DraftView>,
    pub package: PackageView,
    pub controls: Controls,
    pub result: Option<AcceptedResult>,
    pub issue: Option<Diagnostic>,
    pub close: Option<CloseView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library: Option<LibraryView>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    pub recovery: Option<String>,
    pub fork: Option<Box<ForkPreview>>,
    pub delivery: Option<Box<DeliveryView>>,
    pub history: Option<Box<HistoryView>>,
    pub model_history: Option<Box<ModelHistory>>,
    pub software_version: String,
    pub entries: Vec<CaseEntry>,
    pub active: Option<CaseEntry>,
    pub loaded: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ForkPreview {
    pub fork_id: String,
    pub case_id: String,
    pub preview_id: String,
    pub history: HistoryView,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum DeliveryView {
    Preview {
        export_id: String,
        case_id: String,
        history: Box<HistoryView>,
    },
    Destination {
        // Sender-side selection only. Hidden deliveries omit it from the file.
        number: u32,
        confirmation_id: String,
        file_name: String,
        overwrite: bool,
        report: Box<DeliveryReport>,
    },
    Exported {
        file_name: String,
        warning: Option<String>,
    },
    Inspection {
        report: Box<DeliveryReport>,
        import: Option<Box<ImportProposal>>,
    },
    ImportConfirmation {
        report: Box<DeliveryReport>,
        confirmation_id: String,
        name: String,
        another: bool,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportProposal {
    pub inspection_id: String,
    pub suggested_name: String,
    pub existing: Vec<ImportMatch>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportMatch {
    pub case_id: String,
    pub name: String,
}

/// Direct lineage only. No paths, grants, history or runtime state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaseOrigin {
    pub case_id: String,
    pub case_name: String,
    pub snapshot_id: String,
    pub number: u32,
    pub sha256: String,
    pub software_version: Option<String>,
    pub written_with_version: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaseEntry {
    pub authoring: bool,
    pub external_origin: Option<Box<ExternalOrigin>>,
    pub origin: Option<CaseOrigin>,
    pub case_id: String,
    pub name: String,
    pub software_version: Option<String>,
    pub last_saved_with_version: Option<String>,
    pub saved_at_ms: Option<u64>,
    pub generation: u64,
    pub differs_from_v0: bool,
    pub base_version: u32,
    pub version_count: u32,
    pub differs_from_base: bool,
    pub preview_id: Option<String>,
    pub checks: Vec<CaseCheck>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaseCheck {
    pub label: String,
    pub status: CheckStatus,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Notice,
    Blocked,
    Unknown,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedResult {
    pub result_id: String,
    pub readings: ResultsView,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackageSummary {
    pub package_id: String,
    pub version: String,
    pub fingerprint: String,
    pub component_ids: Vec<String>,
    pub source: String,
    pub has_enthalpy: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PackageView {
    pub candidate_id: Option<String>,
    pub candidate: Option<PackageSummary>,
    pub bound: Option<PackageSummary>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Opening,
    Picking,
    Checking,
    Confirming,
    Solving,
    Verifying,
    Draining,
    Saving,
    Closed,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunMode {
    Review,
    Auto,
    Paused,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Controls {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heater_design: Option<Box<HeaterDesignView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vapor_design: Option<Box<VaporDesignView>>,
    /// An old trial can still own the worker after its page has detached.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub draining_trial: bool,
    pub preflight: Option<Box<Preflight>>,
    pub basis: Option<Box<BasisView>>,
    pub topology: Option<TopologyView>,
    pub layout: Option<CanvasLayout>,
    pub mode: RunMode,
    pub phase: Phase,
    pub run_id: Option<String>,
    pub can_pause: bool,
    pub can_resume: bool,
    pub can_select_package: bool,
    pub can_open: bool,
    pub can_open_saved: bool,
    pub copy_name: Option<String>,
    pub reviewing_saved: bool,
    pub can_edit: bool,
    pub history_id: Option<String>,
    pub save_id: Option<String>,
    pub saved_sha256: Option<String>,
    pub dirty: bool,
    pub pending_drafts: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloseView {
    pub return_to_library: bool,
    pub close_id: String,
    pub waiting: bool,
    pub can_save: bool,
}

impl Snapshot {
    pub(super) fn diff(&self, old: &Self) -> Vec<Change> {
        let mut changes = Vec::new();
        if self.graph != old.graph {
            changes.push(Change::Graph(self.graph.clone()));
        }
        if self.drafts != old.drafts {
            changes.push(Change::Drafts(self.drafts.clone()));
        }
        if self.package != old.package {
            changes.push(Change::Package(self.package.clone()));
        }
        if self.controls != old.controls {
            changes.push(Change::Controls(self.controls.clone()));
        }
        if self.result != old.result {
            changes.push(Change::Result(self.result.clone()));
        }
        if self.issue != old.issue {
            changes.push(Change::Issue(self.issue.clone()));
        }
        if self.close != old.close {
            changes.push(Change::Close(self.close.clone()));
        }
        if self.library != old.library {
            changes.push(Change::Library(self.library.clone()));
        }
        changes
    }
}

/// Immutable, verified inputs only. No file locations or historical results.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub base_snapshot_id: String,
    pub versions: Vec<CaseVersion>,
    pub current: VersionInputs,
    pub saved: VersionInputs,
    pub package_version: String,
    pub payload_fingerprint: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaseVersion {
    pub snapshot_id: String,
    pub number: u32,
    pub parent_snapshot_id: Option<String>,
    pub name: String,
    pub note: String,
    pub created_at_ms: u64,
    pub software_version: Option<String>,
    pub written_with_version: Option<String>,
    pub sha256: String,
    pub can_export_v1: bool,
    pub inputs: VersionInputs,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VersionInputs {
    pub heater_duty_w: f64,
    pub feed_temperature_k: f64,
    pub temperature_specified: bool,
    pub feed_pressure_pa: f64,
    pub pressure_specified: bool,
    pub total_molar_flow_mol_s: f64,
    pub overall_mole_fractions: std::collections::BTreeMap<String, f64>,
    pub property_package_id: Option<String>,
}

/// Only the managed acyclic editor accepts these unit types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementKind {
    Feed,
    Heater,
    Valve,
    FlashDrum,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanvasPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanvasViewport {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

// Require an explicit null for fit or a named object. Derived struct
// deserialization also accepts positional arrays, which are not on this wire.
fn viewport_or_fit<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<CanvasViewport>, D::Error> {
    struct Camera;
    impl<'de> serde::de::Visitor<'de> for Camera {
        type Value = Option<CanvasViewport>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a viewport object or null")
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            CanvasViewport::deserialize(serde::de::value::MapAccessDeserializer::new(map)).map(Some)
        }
    }
    de.deserialize_any(Camera)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitPosition {
    pub unit_id: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasLayout {
    pub edit_id: Option<String>,
    pub place_id: Option<String>,
    pub positions: Vec<UnitPosition>,
    pub viewport: Option<CanvasViewport>,
    pub dirty: bool,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasisView {
    pub schema_version: u32,
    pub components: Vec<BasisComponent>,
    pub reviews: Vec<FeedReview>,
    pub upgrade_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasisComponent {
    pub id: String,
    pub name: String,
    pub stream_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedReview {
    pub unit_id: String,
    pub stream_id: String,
    pub review_id: Option<String>,
}
