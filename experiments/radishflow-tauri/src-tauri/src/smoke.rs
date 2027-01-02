//! Debug-only comparison. Cancellation checks defer collection, never the worker, UI or IPC.
//! The regular host has no checkpoints or extra commands.
use radishflow_studio::pr76_workbench::{
    Change, Command, Controls, GraphView, Phase, Reply, RunMode, Update,
};
use std::{env, io, path::PathBuf};

// Only the driver owns this temporary HOME. Keep the library between
// launches, never fall back to the ordinary profile or take a path from IPC.
pub fn authoring_root() -> io::Result<PathBuf> {
    let invalid = || io::Error::other("需要调试脚本创建的独立临时案例库。");
    let home = PathBuf::from(env::var_os("HOME").ok_or_else(invalid)?);
    let parent = env::temp_dir().canonicalize()?;
    let suffix = home
        .file_name()
        .and_then(|part| part.to_str())
        .and_then(|name| name.strip_prefix("radishflow-smoke-"))
        .ok_or_else(invalid)?;
    if home.parent() != Some(parent.as_path())
        || suffix.len() != 6
        || !suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        || !home.symlink_metadata()?.is_dir()
    {
        return Err(invalid());
    }
    let root = home.join("m02");
    if !root.symlink_metadata()?.is_dir() {
        return Err(invalid());
    }
    Ok(root)
}

fn stage() -> Phase {
    if matches!(
        std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref(),
        Ok("verifying" | "calculation")
    ) {
        Phase::Verifying
    } else {
        Phase::Solving
    }
}

pub fn script() -> String {
    if let Ok(case @ ("history" | "history_reopen")) =
        std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref()
    {
        return include_str!("../../scripts/native-smoke-history.js").replace("__CASE__", case);
    }
    if let Ok(
        case @ ("calculation" | "calculation_reopen" | "heater" | "vapor" | "heater_history"
        | "heater_reopen" | "vapor_history" | "vapor_reopen" | "blank_layout" | "variables"
        | "compare"),
    ) = std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref()
    {
        return include_str!("../../scripts/native-smoke-calculation.js").replace("__CASE__", case);
    }
    if let Ok(case @ ("equipment" | "equipment_reopen")) =
        std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref()
    {
        return include_str!("../../scripts/native-smoke-equipment.js").replace("__CASE__", case);
    }
    if let Ok(case @ ("basis" | "source" | "review")) =
        std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref()
    {
        return include_str!("../../scripts/native-smoke-basis.js").replace("__CASE__", case);
    }
    if let Ok(case @ ("connect" | "complete" | "topology")) =
        std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref()
    {
        return include_str!("../../scripts/native-smoke-topology.js").replace("__CASE__", case);
    }
    if let Ok(case @ ("layout" | "restore")) = std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref() {
        return include_str!("../../scripts/native-smoke-model.js").replace("__CASE__", case);
    }
    if let Ok(case @ ("blank" | "reopen")) = std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref() {
        return include_str!("../../scripts/native-smoke-blank.js").replace("__CASE__", case);
    }
    if std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref() == Ok("feed") {
        return include_str!("../../scripts/native-smoke-feed.js").to_owned();
    }
    if let Ok(case @ ("workflow" | "failure")) = std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref()
    {
        return include_str!("../../scripts/native-smoke-workflow.js").replace("__CASE__", case);
    }
    let target = match stage() {
        Phase::Verifying => "verifying",
        _ => "solving",
    };
    include_str!("../../scripts/native-smoke.js").replace("__CANCEL_PHASE__", target)
}

#[derive(Default)]
pub struct Cancellation {
    controls: Option<Controls>,
    watts: Option<f64>,
    kelvin: Option<f64>,
    result: Option<String>,
    bound: bool,
    closing: bool,
    observed_drain: bool,
}

fn inputs(graph: &GraphView) -> (Option<f64>, Option<f64>) {
    let duty = graph
        .units
        .iter()
        .find(|u| u.kind == "heater")
        .and_then(|u| u.heat_duty_w);
    let feed = graph.streams.iter().find_map(|s| s.feed.as_ref());
    (duty, feed.map(|f| f.temperature_k))
}

// Attach the category only to the immediate response. A later poll must
// never inherit the last input, even if its snapshot has the same layout.
pub fn layout_action(action: &Command) -> Option<&'static str> {
    match action {
        Command::CreateBlankCase { .. } => Some("create_blank"),
        Command::PlaceUnit { .. } => Some("place"),
        Command::MoveUnit { .. } => Some("move"),
        Command::SetViewport {
            viewport: Some(_), ..
        } => Some("manual"),
        Command::SetViewport { viewport: None, .. } => Some("fit"),
        _ => None,
    }
}

impl Cancellation {
    pub fn observe(&mut self, reply: &Reply, layout_action: Option<&str>) {
        match &reply.data {
            Some(Update::Snapshot(s)) => {
                self.controls = Some(s.controls.clone());
                (self.watts, self.kelvin) = s.graph.as_ref().map(inputs).unwrap_or_default();
                self.result = s.result.as_ref().map(|r| r.result_id.clone());
                self.bound = s.package.bound.is_some();
                self.closing = s.close.is_some();
            }
            Some(Update::Changes(items)) => {
                for change in items {
                    match change {
                        Change::Controls(c) => self.controls = Some(c.clone()),
                        Change::Graph(g) => {
                            (self.watts, self.kelvin) = g.as_ref().map(inputs).unwrap_or_default();
                        }
                        Change::Result(r) => self.result = r.as_ref().map(|r| r.result_id.clone()),
                        Change::Package(p) => self.bound = p.bound.is_some(),
                        Change::Close(c) => self.closing = c.is_some(),
                        Change::Issue(_) | Change::Drafts(_) | Change::Library(_) => {}
                    }
                }
            }
            None => return,
        }
        if let Some(c) = &self.controls {
            self.observed_drain |= c.phase == Phase::Draining;
            eprintln!(
                "[native-run] {}",
                serde_json::json!({
                    "phase": c.phase, "mode": c.mode, "run": c.run_id, "canResume": c.can_resume,
                    "preflight": c.preflight.as_ref().map(|p| &p.status),
                    "checks": c.preflight.as_ref().map(|p| [&p.components, &p.method, &p.parameters, &p.binding]),
                    "reviewingSaved": c.reviewing_saved, "canSelectPackage": c.can_select_package,
                    "watts": self.watts, "result": self.result, "bound": self.bound, "outcome": reply.outcome,
                    "kelvin": self.kelvin, "dirty": c.dirty, "sha256": c.saved_sha256,
                    "layoutDirty": c.layout.as_ref().map(|layout| layout.dirty),
                    "layoutAction": layout_action,
                    "manualZoom": c.layout.as_ref().and_then(|l| l.viewport.map(|v| v.zoom)),
                    "positions": c.layout.as_ref().map(|l| l.positions.len()),
                    "canSave": c.save_id.is_some(), "canUndo": c.history_id.is_some(),
                    "closing": self.closing,
                    "upgrade": c.basis.as_ref().is_some_and(|b| b.upgrade_id.is_some()),
                    "reviews": c.basis.as_ref().map(|b| b.reviews.len()),
                    "topologyReview": c.topology.as_ref().is_some_and(|t| t.preview.is_some()),
                    "diagnostic": reply.diagnostic.as_ref().map(|d| &d.code),
                })
            );
        }
    }

    pub fn hold_poll(&self) -> bool {
        let Some(c) = &self.controls else {
            return false;
        };
        if matches!(
            env::var("RADISHFLOW_SMOKE_STAGE").as_deref(),
            Ok("heater" | "vapor")
        ) {
            // Only the first trial holds the original formal reading while
            // paused. Release the slot to poll immediately after cancellation.
            return !self.closing
                && !self.observed_drain
                && c.mode == RunMode::Paused
                && c.phase == Phase::Solving
                && self.result.is_some();
        }
        if self.closing
            || !matches!(
                std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref(),
                Ok("solving" | "verifying" | "calculation")
            )
        {
            return false;
        }
        // Let the real UI cancel the 39 kW run, then apply 40 kW
        // before poll() is allowed to join the old thread.
        (self.watts == Some(39_000.) && c.phase == stage())
            || (c.phase == Phase::Draining && self.watts != Some(40_000.))
    }
}
