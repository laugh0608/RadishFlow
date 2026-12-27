//! Debug-only step 07. Defer collection, never the worker, UI or IPC.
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
    result: Option<String>,
    bound: bool,
    closing: bool,
}

fn duty(graph: &GraphView) -> Option<f64> {
    graph.units.iter().find(|u| u.id == "u-heater")?.heat_duty_w
}

impl Cancellation {
    pub fn observe(&mut self, reply: &Reply) {
        match &reply.data {
            Some(Update::Snapshot(s)) => {
                self.controls = Some(s.controls.clone());
                self.watts = s.graph.as_ref().and_then(duty);
                self.result = s.result.as_ref().map(|r| r.result_id.clone());
                self.bound = s.package.bound.is_some();
                self.closing = s.close.is_some();
            }
            Some(Update::Changes(items)) => {
                for change in items {
                    match change {
                        Change::Controls(c) => self.controls = Some(c.clone()),
                        Change::Graph(g) => self.watts = g.as_ref().and_then(duty),
                        Change::Result(r) => self.result = r.as_ref().map(|r| r.result_id.clone()),
                        Change::Package(p) => self.bound = p.bound.is_some(),
                        Change::Close(c) => self.closing = c.is_some(),
                        Change::Issue(_) | Change::Drafts(_) => {}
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
                })
            );
        }
    }

    pub fn hold_poll(&self) -> bool {
        let Some(c) = &self.controls else {
            return false;
        };
        if self.closing {
            return false;
        }
        // Let the real UI cancel the 39 kW run, then apply 30 and 40 kW
        // before poll() is allowed to join the old thread.
        (self.watts == Some(39_000.) && c.phase == stage())
            || (c.phase == Phase::Draining && self.watts != Some(40_000.))
    }
}
