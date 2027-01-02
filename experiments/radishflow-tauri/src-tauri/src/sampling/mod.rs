//! Opt-in observations owned by the session thread. No worker access, extra
//! business messages or file writes in the measurement interval.
mod output;
#[cfg(test)]
mod tests;
mod web;
mod wire;

use crate::host::Message;
use radishflow_studio::pr76_workbench::{Change, Command, Controls, Outcome, Phase, Reply, Update};
use serde::Serialize;
use std::{fs::File, time::Instant};
use tauri::ipc::Channel;
pub(crate) use wire::observe_body;

const LIMIT: usize = 8192;

pub(crate) struct Trace {
    file: File,
    origin: Instant,
    rows: Vec<Row>,
    dropped: usize,
    page: u64,
    reloaded: bool,
    state: State,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    Immediate,
    Poll,
}

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Row {
    Request {
        ns: u128,
        queued_ns: u128,
        page: u64,
        channel: Option<u32>,
        view: Option<u64>,
        session: Option<u64>,
        request: Option<u64>,
        action: &'static str,
    },
    Reply {
        ns: u128,
        returned_ns: u128,
        source: Source,
        page: u64,
        channel: Option<u32>,
        view: Option<u64>,
        session: Option<u64>,
        request: Option<u64>,
        seq: u64,
        outcome: Outcome,
        sent: bool,
        payload: Option<wire::Payload>,
        // The previous run still identifies the job when the terminal
        // controls no longer expose a cancellation token.
        previous_run: Option<u64>,
        state: Option<State>,
    },
    Close {
        ns: u128,
    },
    Picked {
        ns: u128,
    },
    Loading {
        ns: u128,
    },
}

#[derive(Clone, Copy, Default, Serialize)]
struct State {
    phase: Option<Phase>,
    run: Option<u64>,
    result: Option<u64>,
    can_resume: bool,
}

impl State {
    fn controls(&mut self, c: &Controls) {
        self.phase = Some(c.phase);
        self.can_resume = c.can_resume;
        // Draining has no live cancellation token. Preserve only the
        // diagnostic association, never use it to drive a command.
        if c.phase != Phase::Draining {
            self.run = c.run_id.as_deref().and_then(id);
        }
    }

    fn update(&mut self, update: &Update) {
        match update {
            Update::Snapshot(s) => {
                self.controls(&s.controls);
                self.result = s.result.as_ref().and_then(|r| id(&r.result_id));
            }
            Update::Changes(changes) => {
                for change in changes {
                    match change {
                        Change::Controls(c) => self.controls(c),
                        Change::Result(r) => {
                            self.result = r.as_ref().and_then(|r| id(&r.result_id))
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

// Only numeric host tokens are admissible, including on stale rejections.
fn id(token: &str) -> Option<u64> {
    token.parse::<u64>().ok().filter(|n| n.to_string() == token)
}

fn action(command: &Command) -> &'static str {
    match command {
        Command::AttachWorkbench => "attach_workbench",
        Command::ListCases => "list_cases",
        Command::CreateCase { .. } => "create_case",
        Command::CreateBlankCase { .. } => "create_blank_case",
        Command::OpenCase { .. } => "open_case",
        Command::PreviewFork { .. } => "preview_fork",
        Command::ForkCase { .. } => "fork_case",
        Command::PreviewExport { .. } => "preview_export",
        Command::ChooseExport { .. } => "choose_export",
        Command::ConfirmExport { .. } => "confirm_export",
        Command::InspectDelivery => "inspect_delivery",
        Command::InspectImport => "inspect_import",
        Command::PrepareImport { .. } => "prepare_import",
        Command::ConfirmImport { .. } => "confirm_import",
        Command::DismissDelivery => "dismiss_delivery",
        Command::CloseCase => "close_case",
        Command::OpenSampleCopy => "open_sample_copy",
        Command::OpenSavedCopy => "open_saved_copy",
        Command::ConfirmFeedReview { .. } => "confirm_feed_review",
        Command::ResolveUpgrade { .. } => "resolve_upgrade",
        Command::SelectPackage => "select_package",
        Command::ConfirmPackage { .. } => "confirm_package",
        Command::ConfirmComponents { .. } => "confirm_components",
        Command::DiscardPackage { .. } => "discard_package",
        Command::GetSnapshot => "get_snapshot",
        Command::UpdateDraft { .. } => "update_draft",
        Command::EditFeed { .. } => "edit_feed",
        Command::EditEquipment { .. } => "edit_equipment",
        Command::PasteFeed { .. } => "paste_feed",
        Command::SwitchUnit { .. } => "switch_unit",
        Command::ApplyDraft { .. } => "apply_draft",
        Command::DiscardDraft { .. } => "discard_draft",
        Command::PlaceUnit { .. } => "place_unit",
        Command::MoveUnit { .. } => "move_unit",
        Command::SetViewport { .. } => "set_viewport",
        Command::PreviewTopology { .. } => "preview_topology",
        Command::ConfirmTopology { .. } => "confirm_topology",
        Command::CancelTopology { .. } => "cancel_topology",
        Command::Undo { .. } => "undo",
        Command::Redo { .. } => "redo",
        Command::PauseAuto => "pause_auto",
        Command::ResumeAuto => "resume_auto",
        Command::CancelRun { .. } => "cancel_run",
        Command::CompareModelVersions { .. } => "compare_model_versions",
        Command::FreezeModelVersion { .. } => "freeze_model_version",
        Command::ContinueModelVersion { .. } => "continue_model_version",
        Command::SaveVersion { .. } => "save_version",
        Command::ContinueVersion { .. } => "continue_version",
        Command::SaveCopy { .. } => "save_copy",
        Command::ResolveClose { .. } => "resolve_close",
        Command::HeaterDesign(_) => "heater_design",
        Command::VaporDesign(_) => "vapor_design",
    }
}

impl Trace {
    fn now(&self) -> u128 {
        self.origin.elapsed().as_nanos()
    }

    fn push(&mut self, row: Row) {
        if self.rows.len() < LIMIT {
            self.rows.push(row);
        } else {
            self.dropped += 1;
        }
    }

    pub(crate) fn received(&mut self, message: &Message) {
        let ns = self.now();
        let row = match message {
            Message::Loading => {
                self.reloaded |= self.page != 0;
                Row::Loading { ns }
            }
            Message::Attach(page, channel, Some(at)) => {
                self.reloaded |= self.page != 0;
                self.page = *page;
                Row::Request {
                    ns,
                    queued_ns: at.duration_since(self.origin).as_nanos(),
                    page: *page,
                    channel: Some(channel.id()),
                    view: None,
                    session: None,
                    request: Some(1),
                    action: "attach_workbench",
                }
            }
            Message::Request(req, Some(at)) => Row::Request {
                ns,
                queued_ns: at.duration_since(self.origin).as_nanos(),
                page: self.page,
                channel: None,
                view: id(&req.view_id),
                session: id(&req.session_id),
                request: id(&req.request_id),
                action: action(&req.action),
            },
            Message::Picked(..) | Message::SavedPicked(..) | Message::DeliveryPicked(..) => {
                Row::Picked { ns }
            }
            Message::Close => Row::Close { ns },
            _ => return,
        };
        self.push(row);
    }

    pub(crate) fn publish(
        &mut self,
        source: Source,
        target: Option<&Channel<Reply>>,
        reply: Reply,
    ) -> tauri::Result<()> {
        let ns = self.now();
        let previous_run = self.state.run;
        let state = reply.data.as_ref().map(|data| {
            self.state.update(data);
            self.state
        });
        let view = id(&reply.view_id);
        let session = id(&reply.session_id);
        let request = reply.request_id.as_deref().and_then(id);
        let seq = reply.sequence;
        let outcome = reply.outcome;
        let (result, payload) = match target {
            Some(tx) => wire::measure(tx.id(), || tx.send(reply)),
            None => (Ok(()), None),
        };
        self.push(Row::Reply {
            ns,
            returned_ns: self.now(),
            source,
            page: self.page,
            channel: target.map(Channel::id),
            view,
            session,
            request,
            seq,
            outcome,
            sent: target.is_some() && result.is_ok(),
            payload,
            previous_run,
            state,
        });
        result
    }
}
