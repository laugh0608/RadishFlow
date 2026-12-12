use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    StudioAppHost, StudioAppHostCommand, StudioAppHostCommandOutcome, StudioAppHostController,
    StudioAppHostEntitlementTimerEffect, StudioAppHostEntitlementTimerState, StudioAppHostStore,
    StudioAppHostTimerSlotChange, StudioAppHostUiAction, StudioAppHostUiActionAvailability,
    StudioAppHostUiActionDisabledReason, StudioAppHostUiActionModel, StudioAppHostUiActionState,
    StudioAppHostUiCommandDispatchResult, StudioAppHostUiCommandGroup, StudioAppHostWindowChange,
    StudioAppHostWindowSelectionChange, StudioAppWindowHostGlobalEvent,
    StudioCanvasInteractionAction, StudioRuntimeEntitlementPreflight, StudioRuntimeEntitlementSeed,
    StudioRuntimeEntitlementSessionEvent, StudioRuntimeTrigger, StudioWindowHostRetirement,
    StudioWindowHostRole,
};
use rf_ui::RunPanelActionId;

fn lease_expiring_config() -> crate::StudioRuntimeConfig {
    crate::StudioRuntimeConfig {
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
        entitlement_seed: StudioRuntimeEntitlementSeed::LeaseExpiringSoon,
        ..crate::StudioRuntimeConfig::default()
    }
}

fn app_host_project_path(case: &str) -> PathBuf {
    // Concurrent recovery tests can observe the same clock tick.
    static NEXT_PROJECT: AtomicU64 = AtomicU64::new(0);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("expected time after epoch")
        .as_nanos();
    let process_id = std::process::id();
    let sequence = NEXT_PROJECT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "radishflow-app-host-{case}-{process_id}-{timestamp}-{sequence}.rfproj.json"
    ))
}

fn solver_failure_config() -> (crate::StudioRuntimeConfig, PathBuf) {
    let project_path = app_host_project_path("recovery");
    let project_json = crate::test_support::build_valve_solver_failure_project_json();
    fs::write(&project_path, project_json).expect("expected temporary failure project");

    (
        crate::StudioRuntimeConfig {
            project_path: project_path.clone(),
            untitled_blank_project: None,
            entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
            entitlement_seed: StudioRuntimeEntitlementSeed::Synced,
            trigger: crate::StudioRuntimeTrigger::WidgetAction(RunPanelActionId::RunManual),
        },
        project_path,
    )
}

fn missing_components_blocked_run_config() -> (crate::StudioRuntimeConfig, PathBuf) {
    let project_path = app_host_project_path("missing-components");
    let mut project = rf_store::parse_project_file_json(include_str!(
        "../../../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json"
    ))
    .expect("expected heater project parse");
    project.document.flowsheet.components.clear();
    let project_json =
        rf_store::project_file_to_pretty_json(&project).expect("expected project json");
    fs::write(&project_path, project_json).expect("expected temporary blocked project");

    (
        crate::StudioRuntimeConfig {
            project_path: project_path.clone(),
            untitled_blank_project: None,
            entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
            entitlement_seed: StudioRuntimeEntitlementSeed::Synced,
            trigger: crate::StudioRuntimeTrigger::WidgetAction(RunPanelActionId::RunManual),
        },
        project_path,
    )
}

fn feed_missing_composition_config() -> (crate::StudioRuntimeConfig, PathBuf) {
    let project_path = app_host_project_path("feed-missing-composition");
    let project_json = crate::test_support::build_feed_missing_composition_project_json();
    fs::write(&project_path, project_json).expect("expected temporary blocked project");

    (
        crate::StudioRuntimeConfig {
            project_path: project_path.clone(),
            untitled_blank_project: None,
            entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
            entitlement_seed: StudioRuntimeEntitlementSeed::Synced,
            trigger: crate::StudioRuntimeTrigger::WidgetAction(RunPanelActionId::RunManual),
        },
        project_path,
    )
}

fn flash_drum_local_rules_synced_config() -> (crate::StudioRuntimeConfig, PathBuf) {
    let project_path = app_host_project_path("local-rules");
    let project_json = crate::test_support::build_flash_drum_local_rules_synced_project_json();
    fs::write(&project_path, project_json).expect("expected local rules project");

    (
        crate::StudioRuntimeConfig {
            project_path: project_path.clone(),
            entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
            entitlement_seed: StudioRuntimeEntitlementSeed::Synced,
            ..crate::StudioRuntimeConfig::default()
        },
        project_path,
    )
}

fn registration_from_opened_window(
    opened: impl std::borrow::Borrow<crate::StudioAppWindowHostOpenWindow>,
) -> crate::StudioWindowHostRegistration {
    super::registration_from_opened_window(opened)
}

mod commands;
mod controller;
mod snapshot;
mod store;
