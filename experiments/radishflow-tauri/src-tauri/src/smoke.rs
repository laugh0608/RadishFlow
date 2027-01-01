//! Debug-only comparison. Only step 07 defers collection, never the worker, UI or IPC.
//! The regular host has no checkpoints or extra commands.
use radishflow_studio::pr76_workbench::{Change, Controls, GraphView, Phase, Reply, Update};

fn stage() -> Phase {
    if std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref() == Ok("verifying") {
        Phase::Verifying
    } else {
        Phase::Solving
    }
}

pub fn script() -> String {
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
}

fn inputs(graph: &GraphView) -> (Option<f64>, Option<f64>) {
    let duty = graph
        .units
        .iter()
        .find(|u| u.id == "u-heater")
        .and_then(|u| u.heat_duty_w);
    let feed = graph.streams.iter().find_map(|s| s.feed.as_ref());
    (duty, feed.map(|f| f.temperature_k))
}

impl Cancellation {
    pub fn observe(&mut self, reply: &Reply) {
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
            eprintln!(
                "[native-run] {}",
                serde_json::json!({
                    "phase": c.phase, "mode": c.mode, "run": c.run_id, "canResume": c.can_resume,
                    "watts": self.watts, "result": self.result, "bound": self.bound, "outcome": reply.outcome,
                    "kelvin": self.kelvin, "dirty": c.dirty, "sha256": c.saved_sha256,
                    "diagnostic": reply.diagnostic.as_ref().map(|d| &d.code),
                })
            );
        }
    }

    pub fn hold_poll(&self) -> bool {
        let Some(c) = &self.controls else {
            return false;
        };
        if self.closing
            || matches!(
                std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref(),
                Ok("workflow" | "failure" | "feed")
            )
        {
            return false;
        }
        // Let the real UI cancel the 39 kW run, then apply 30 and 40 kW
        // before poll() is allowed to join the old thread.
        (self.watts == Some(39_000.) && c.phase == stage())
            || (c.phase == Phase::Draining && self.watts != Some(40_000.))
    }
}
