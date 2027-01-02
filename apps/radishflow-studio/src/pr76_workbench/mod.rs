//! Single-owner host for managed PR76 models and the four-component comparison.
//! The desktop pumps poll() even when its view is disconnected. Only the host
//! supplies the isolated copy directory, file picker replies and close requests.
mod basis;
mod canvas;
mod delivery;
mod design;
mod editing;
mod equipment;
mod feed;
mod files;
mod heater_dialog;
mod lifecycle;
mod model_inputs;
pub use model_inputs::ModelDifference;
use model_inputs::ModelInputs;
mod paste;
mod picker;
mod preflight;
mod projection;
mod protocol;
#[cfg(test)]
mod tests;
mod topology;
mod view;
mod worker;

pub use design::{
    HeaterActionError, HeaterDifference, HeaterForwardReview, HeaterPreview, VaporDifference,
    VaporForwardReview, VaporPreview,
};
pub use editing::{ApplyIntent, DraftView, FieldKey, PasteEdit, PastePreview, PowerUnit};
pub use equipment::{EquipmentDraftView, EquipmentEdit, EquipmentMode, EquipmentTarget};
pub use feed::{FeedCell, FeedDraftView, FeedEdit, FeedFraction, FeedTarget};
pub use files::library::{DeliveryReport, DeliverySource, ExternalOrigin};
pub use picker::Picker;
pub use preflight::{CheckIssue, Preflight, PreflightStatus};
pub use projection::*;
pub use protocol::*;

use crate::{
    flow_actions::{FlowEditAccess, pr76_basis::Pr76BasisEdit},
    pr76_edit_session::{
        EditSession, Mode, ResultId,
        binding::{Binding, Files, Package},
    },
};
use editing::Editing;
use files::{
    ProjectFiles, SampleCopy, SavedCopies,
    library::{Library, Managed},
};
use lifecycle::Departure;
use rf_ui::{AppState, ProjectDepartureCheckpoint};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};
use worker::Worker;

fn check_numeric_length(text: &str) -> Result<(), Diagnostic> {
    if text.len() > 1024 {
        return Err(Diagnostic::new(
            "studio.workbench.input_length",
            "Numeric input exceeds 1024 bytes",
        ));
    }
    Ok(())
}

fn token() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .expect("workbench identity space exhausted")
        .to_string()
}

fn stale() -> Diagnostic {
    Diagnostic::new(
        "studio.workbench.stale",
        "This action belongs to an earlier review",
    )
}
fn busy() -> Diagnostic {
    Diagnostic::new("studio.workbench.busy", "Finish the active operation first")
}

struct Project {
    app: AppState,
    copy: ProjectFiles,
    managed: Option<Managed>,
    reviewing_saved: bool,
    binding: Option<Binding>,
    candidate: Option<Candidate>,
    heater: design::HeaterReview,
    package_error: Option<Diagnostic>,
    history_id: String,
    save_id: String,
    canvas: canvas::Grants,
    topology: topology::State,
    basis: basis::State,
    preflight: Option<Preflight>,
}

struct Candidate {
    id: String,
    package: Package,
    edit: Pr76BasisEdit,
    checkpoint: ProjectDepartureCheckpoint,
}

impl Project {
    fn authoring(&self) -> bool {
        matches!(self.copy, ProjectFiles::Authoring { .. })
    }

    fn can_save_authoring(&self) -> bool {
        let ProjectFiles::Authoring { document_id, .. } = &self.copy else {
            return false;
        };
        self.managed.as_ref().is_some_and(|m| m.entry.authoring)
            && (self.review_dirty()
                || self.layout_dirty()
                || self
                    .app
                    .workspace
                    .project_save_state()
                    .has_unsaved_changes())
            && files::library::authoring::supports(&self.app, document_id)
    }

    fn require_save(&self) -> Result<(), Diagnostic> {
        if self.authoring() {
            return self.can_save_authoring().then_some(()).ok_or_else(stale);
        }
        self.require_sample_save()
    }

    fn require_sample_save(&self) -> Result<(), Diagnostic> {
        self.copy.sample()?;
        VersionInputs::from_graph(&projection::graph(&self.app.workspace))
            .map(|_| ())
            .ok_or_else(stale)
    }

    fn changed(&mut self) {
        self.clear_heater_review();
        self.preflight = None;
        if let Some(m) = &mut self.managed {
            m.version_id = token();
            m.comparison = None;
        }
        self.basis.revoke();
        self.topology.revoke();
        self.update_canvas();
        self.save_id = token();
        self.history_id = token();
        self.candidate = None;
    }

    fn model_review_open(&self) -> bool {
        self.authoring()
            && (self.candidate.is_some() || self.topology.reviewing() || self.basis.upgrading())
    }

    fn model_ready(&self) -> bool {
        !self.authoring()
            || (!self.model_review_open()
                && self
                    .preflight
                    .as_ref()
                    .is_some_and(|v| v.status == PreflightStatus::Ready))
    }
}

pub struct Workbench {
    root: PathBuf,
    saved_copies: Option<SavedCopies>,
    project: Option<Project>,
    library: Option<Library>,
    entries: Option<Vec<CaseEntry>>,
    recovery: Option<String>,
    delivery: Option<delivery::State>,
    fork: Option<files::library::ForkGrant>,
    session: EditSession,
    editing: Editing,
    design_dialog: Option<heater_dialog::Active>,
    session_id: String,
    view_id: String,
    sequence: u64,
    last_request: u64,
    published: Option<Snapshot>,
    result: Option<(ResultId, String)>,
    worker: Option<Worker>,
    picker: Option<picker::Picking>,
    close: Option<Departure>,
    closed: bool,
}

impl Workbench {
    /// The path is a host grant, never an IPC argument. Opening validates
    /// the staged sample before it becomes an editable session.
    pub fn new(sample_directory: PathBuf) -> Self {
        Self {
            root: sample_directory,
            saved_copies: None,
            project: None,
            library: None,
            entries: None,
            recovery: None,
            delivery: None,
            fork: None,
            session: EditSession::default(),
            editing: Editing::default(),
            design_dialog: None,
            session_id: token(),
            view_id: String::new(),
            sequence: 0,
            last_request: 0,
            published: None,
            result: None,
            worker: None,
            picker: None,
            close: None,
            closed: false,
        }
    }

    /// Only the persistent native host may grant the parent of its private
    /// startup sample. Temporary probes keep the single-directory grant.
    pub fn with_saved_copies(sample_directory: PathBuf) -> Self {
        let mut workbench = Self::new(sample_directory);
        workbench.saved_copies = SavedCopies::grant(&workbench.root);
        workbench
    }

    /// Grant a canonical application data directory. The library and legacy
    /// sample grants are disjoint. No IPC command can choose the directory.
    pub fn with_library(base: PathBuf, software: &str) -> Result<Self, Diagnostic> {
        let mut w = Self::new(base.clone());
        w.saved_copies = Some(SavedCopies::from_base(base.clone()).ok_or_else(files::denied)?);
        w.library = Some(Library::grant(&base, software)?);
        Ok(w)
    }

    pub fn package_directory(&self) -> &std::path::Path {
        self.project
            .as_ref()
            .and_then(|p| p.copy.sample().ok())
            .map_or(&self.root, SampleCopy::root)
    }

    /// Invalidate the old page and any pending file consent. A worker still
    /// owns its slot until poll() joins it; saving and computation survive.
    pub fn disconnect(&mut self, view_id: &str) -> bool {
        if view_id.is_empty() || self.view_id != view_id {
            return false;
        }
        self.view_id.clear();
        self.revoke_heater_work();
        self.design_dialog = None;
        self.delivery = None;
        self.fork = None;
        self.published = None;
        self.editing = Editing::default();
        if let Some(p) = &mut self.project {
            p.changed();
        }
        if let Some(close) = &mut self.close {
            close.id = token();
        }
        if self.picker.as_ref().is_some_and(|p| !p.issued) {
            self.picker = None;
        }
        true
    }

    /// Request numbers are positive decimal strings, increasing within one
    /// attachment. A retry cannot execute a former command a second time.
    pub fn dispatch(&mut self, request: Request) -> Reply {
        let Request {
            protocol_version,
            request_id,
            view_id,
            session_id,
            action,
        } = request;
        let attach = matches!(action, Command::AttachWorkbench);
        let full = attach || matches!(action, Command::GetSnapshot);
        let valid_scope = if attach {
            self.view_id.is_empty() && view_id.is_empty() && session_id.is_empty()
        } else {
            !self.view_id.is_empty() && self.view_id == view_id && self.session_id == session_id
        };
        let serial = request_id
            .parse::<u64>()
            .ok()
            .filter(|n| *n != 0 && n.to_string() == request_id);
        if protocol_version != PROTOCOL_VERSION
            || !valid_scope
            || self.closed
            || serial.is_none_or(|v| !attach && v <= self.last_request)
        {
            return Reply {
                protocol_version: PROTOCOL_VERSION,
                request_id: Some(request_id),
                view_id,
                session_id,
                sequence: 0,
                outcome: Outcome::Rejected,
                diagnostic: Some(if protocol_version != PROTOCOL_VERSION {
                    Diagnostic::new("studio.workbench.protocol", "Unsupported protocol version")
                } else {
                    stale()
                }),
                data: None,
            };
        }
        if attach {
            self.view_id = token();
            self.sequence = 0;
        }
        self.last_request = serial.expect("validated sequence");
        self.sync();
        let result = self.act(action, &request_id);
        self.reply(Some(request_id), result, full)
    }

    fn act(&mut self, action: Command, request: &str) -> Result<Outcome, Diagnostic> {
        use Command::*;
        match action {
            AttachWorkbench | GetSnapshot => return Ok(Outcome::Accepted),
            ResolveUpgrade {
                upgrade_id,
                confirm,
            } => {
                return self.resolve_upgrade(&upgrade_id, confirm, request);
            }
            _ if self.project.as_ref().is_some_and(|p| p.basis.upgrading()) => return Err(busy()),
            ResolveClose { close_id, choice } => {
                return self.resolve_close(&close_id, choice, request);
            }
            _ if self.close.is_some() => return Err(busy()),
            _ if self.design_dialog.is_some()
                && !matches!(action, HeaterDesign(_) | VaporDesign(_) | CancelRun { .. }) =>
            {
                return Err(busy());
            }
            _ if self
                .project
                .as_ref()
                .is_some_and(|p| p.topology.reviewing())
                && !matches!(
                    action,
                    ConfirmTopology { .. } | CancelTopology { .. } | CloseCase
                ) =>
            {
                return Err(busy());
            }
            _ if self
                .project
                .as_ref()
                .is_some_and(|p| p.authoring() && p.candidate.is_some())
                && !matches!(
                    action,
                    ConfirmComponents { .. } | DiscardPackage { .. } | CloseCase
                ) =>
            {
                return Err(busy());
            }
            PreviewExport { .. }
            | ChooseExport { .. }
            | ConfirmExport { .. }
            | InspectDelivery
            | InspectImport
            | PrepareImport { .. }
            | ConfirmImport { .. }
            | DismissDelivery => return self.delivery_action(action, request),
            _ if self.delivery.is_some() && !matches!(action, CloseCase) => return Err(busy()),
            ListCases
            | CreateCase { .. }
            | CreateBlankCase { .. }
            | OpenCase { .. }
            | PreviewFork { .. }
            | ForkCase { .. } => {
                if self.project.is_some() || !self.can_open() {
                    return Err(busy());
                }
                self.start_library(action, request)?;
                return Ok(Outcome::Accepted);
            }
            CloseCase => return self.return_to_library(request),
            OpenSampleCopy => {
                if self.library.is_some() || !self.can_open() {
                    return Err(busy());
                }
                self.start_open(request)?;
                return Ok(Outcome::Accepted);
            }
            OpenSavedCopy => {
                if self.saved_copies.is_none()
                    || !self.can_open()
                    || self.project.as_ref().is_some_and(|p| p.managed.is_some())
                {
                    return Err(busy());
                }
                self.picker = Some(picker::Picking::saved(&self.view_id, request));
                return Ok(Outcome::Accepted);
            }
            _ => {}
        }
        if !self.can_edit() {
            return Err(busy());
        }
        if let HeaterDesign(operation) = action {
            return self.design_action(heater_dialog::Target::Temperature, operation);
        }
        if let VaporDesign(operation) = action {
            return self.design_action(heater_dialog::Target::Vapor, operation);
        }
        let p = self.project.as_mut().ok_or_else(stale)?;
        let binding = p.binding.as_ref();
        match action {
            SelectPackage => {
                if self.worker.is_some() || self.session.drafts.pending_count() != 0 {
                    return Err(busy());
                }
                p.candidate = None;
                if p.authoring() {
                    self.editing.dismiss_paste();
                    p.changed();
                    self.check_bundle(false, request)?;
                } else {
                    self.picker = Some(picker::Picking::package(&self.view_id, request));
                }
            }
            ConfirmFeedReview { review_id } => {
                if self.worker.is_some() || self.session.drafts.pending_count() != 0 {
                    return Err(busy());
                }
                p.confirm_feed_review(&review_id)?;
                self.editing.dismiss_paste();
                self.schedule()?;
            }
            ConfirmPackage { candidate_id } => {
                self.start_confirmation(&candidate_id, None, request)?
            }
            ConfirmComponents {
                candidate_id,
                component_ids,
            } => {
                self.start_confirmation(&candidate_id, Some(&component_ids), request)?;
            }
            DiscardPackage { candidate_id } => {
                if self.worker.is_some() {
                    return Err(busy());
                }
                if p.candidate.as_ref().is_none_or(|c| c.id != candidate_id) {
                    return Err(stale());
                }
                p.candidate = None;
                return Ok(Outcome::Cancelled);
            }
            UpdateDraft {
                draft_id,
                field,
                text,
            } => {
                check_numeric_length(&text)?;
                self.editing
                    .update(&mut self.session, field, &draft_id, &text)?;
                self.schedule()?;
            }
            EditEquipment {
                draft_id,
                unit_id,
                edit,
            } => {
                if !p.authoring() {
                    return Err(stale());
                }
                self.editing
                    .edit_equipment(&mut self.session, &draft_id, &unit_id, edit)?;
                self.schedule()?;
            }
            EditFeed {
                draft_id,
                unit_id,
                target,
                edit,
            } => {
                if p.managed.is_none() {
                    return Err(stale());
                }
                if let FeedEdit::Replace { text } = &edit {
                    check_numeric_length(text)?;
                }
                self.editing
                    .edit_feed(&mut self.session, &draft_id, &unit_id, target, edit)?;
                self.schedule()?;
            }
            PasteFeed {
                draft_id,
                unit_id,
                stream_id,
                edit,
            } => {
                let pending = p.authoring() && self.session.drafts.pending_count() != 0;
                self.editing.paste_feed(
                    p,
                    &mut self.session,
                    &draft_id,
                    &unit_id,
                    &stream_id,
                    edit,
                )?;
                // A revert or a return to the applied values can clear the
                // last draft holding back another unit's committed change.
                if pending && self.session.drafts.pending_count() == 0 {
                    self.schedule()?;
                }
            }
            SwitchUnit { draft_id, unit } => {
                self.editing.switch(&mut self.session, &draft_id, unit)?;
                self.schedule()?;
            }
            ApplyDraft {
                submission_id,
                intent,
            } => {
                let slot = p.app.workspace.command_history.cursor;
                let feed = self.editing.submitted_stream(&submission_id);
                self.editing.apply(
                    &mut p.app,
                    &mut self.session,
                    binding,
                    &submission_id,
                    intent,
                )?;
                if p.app.workspace.command_history.cursor > slot {
                    p.truncate_positions(slot);
                    if let Some(stream) = feed {
                        p.record_feed(slot, stream);
                    }
                }
                p.changed();
                self.schedule()?;
            }
            DiscardDraft { draft_id } => {
                self.editing.discard(&mut self.session, &draft_id)?;
                self.schedule()?;
            }
            PlaceUnit {
                place_id,
                kind,
                x,
                y,
            } => {
                if self.worker.is_some() || self.session.drafts.pending_count() != 0 {
                    return Err(busy());
                }
                p.place_unit(&place_id, kind, CanvasPoint { x, y })?;
            }
            MoveUnit {
                edit_id,
                unit_id,
                x,
                y,
            } => {
                p.move_unit(&edit_id, &unit_id, CanvasPoint { x, y })?;
            }
            SetViewport { edit_id, viewport } => p.set_viewport(&edit_id, viewport)?,
            PreviewTopology { edit_id, edit } => {
                if self.worker.is_some() || self.session.drafts.pending_count() != 0 {
                    return Err(busy());
                }
                p.preview_topology(&edit_id, edit)?;
            }
            CancelTopology { preview_id } => p.resolve_topology(&preview_id, false)?,
            ConfirmTopology { .. } | Redo { .. } | Undo { .. } if p.authoring() => {
                if self.worker.is_some() || self.session.drafts.pending_count() != 0 {
                    return Err(busy());
                }
                match action {
                    ConfirmTopology { preview_id } => p.resolve_topology(&preview_id, true)?,
                    Redo { redo_id } => p.replay_topology(&redo_id, true)?,
                    Undo { history_id } => p.replay_topology(&history_id, false)?,
                    _ => unreachable!(),
                }
                // The previous endpoint and every clean editor review have
                // expired. Never forward queued text to a replacement feed.
                self.session.drafts = Default::default();
                self.editing = Editing::default();
                self.schedule()?;
            }
            ConfirmTopology { .. } | Redo { .. } => return Err(stale()),
            Undo { history_id } => {
                if self.worker.is_some() {
                    return Err(busy());
                }
                if history_id != p.history_id || !p.app.workspace.command_history.can_undo() {
                    return Err(stale());
                }
                if self.session.drafts.pending_count() != 0 {
                    return Err(busy());
                }
                p.app
                    .undo_document_command(SystemTime::now())
                    .map_err(Diagnostic::input)?;
                p.changed();
                self.sync();
                self.schedule()?;
            }
            PauseAuto => {
                if self.session.state().mode != Mode::Auto {
                    return Err(busy());
                }
                self.session.pause();
            }
            ResumeAuto => {
                if !self.can_resume() {
                    return Err(busy());
                }
                self.session.resume();
                self.project
                    .as_mut()
                    .expect("resume requires a project")
                    .reviewing_saved = false;
                self.schedule()?;
            }
            CancelRun { run_id } => {
                let worker = self.worker.as_mut().ok_or_else(stale)?;
                let id = worker.attempt(&run_id).ok_or_else(stale)?.clone();
                let revoked = match &mut worker.trial {
                    Some(trial) => trial.revoke(),
                    None => self.session.cancel(&id),
                };
                if !revoked {
                    return Err(stale());
                }
            }
            CompareModelVersions { left_id, right_id } => {
                p.managed
                    .as_mut()
                    .ok_or_else(stale)?
                    .compare_models(&p.app, left_id, right_id)?;
            }
            FreezeModelVersion { ref version_id, .. }
            | ContinueModelVersion { ref version_id, .. } => {
                if self.worker.is_some()
                    || self.session.drafts.pending_count() != 0
                    || EditSession::workspace_pending(&p.app.workspace)
                    || p.model_review_open()
                {
                    return Err(busy());
                }
                let m = p.managed.as_mut().ok_or_else(stale)?;
                if !m.entry.authoring || version_id != &m.version_id {
                    return Err(stale());
                }
                m.version_id = token();
                self.start_version(action, request)?;
            }
            SaveVersion { ref save_id, .. } | ContinueVersion { ref save_id, .. } => {
                if *save_id != p.save_id || p.managed.is_none() {
                    return Err(stale());
                }
                if self.worker.is_some()
                    || self.session.drafts.pending_count() != 0
                    || p.candidate.is_some()
                {
                    return Err(busy());
                }
                p.require_sample_save()?;
                self.start_version(action, request)?;
            }
            SaveCopy { save_id } => {
                if self.worker.is_some() {
                    return Err(busy());
                }
                if p.save_id != save_id {
                    return Err(stale());
                }
                p.require_save()?;
                if !p.request_upgrade(None) {
                    self.start_save(Some(request))?;
                }
            }
            AttachWorkbench
            | HeaterDesign(_)
            | VaporDesign(_)
            | ListCases
            | CreateCase { .. }
            | CreateBlankCase { .. }
            | OpenCase { .. }
            | PreviewFork { .. }
            | PreviewExport { .. }
            | ChooseExport { .. }
            | ConfirmExport { .. }
            | InspectDelivery
            | InspectImport
            | PrepareImport { .. }
            | ConfirmImport { .. }
            | DismissDelivery
            | ForkCase { .. }
            | CloseCase
            | GetSnapshot
            | OpenSampleCopy
            | OpenSavedCopy
            | ResolveUpgrade { .. }
            | ResolveClose { .. } => unreachable!(),
        }
        Ok(Outcome::Accepted)
    }

    fn sync(&mut self) {
        let Some(p) = &mut self.project else { return };
        if p.binding
            .as_ref()
            .is_some_and(|b| b.expired() || !b.matches_flow(&p.app.workspace.document.flowsheet))
        {
            p.binding = None;
            p.package_error = Some(Diagnostic::new(
                "studio.pr76.binding_expired",
                "Confirm the package again",
            ));
            self.session.pause();
        }
        let changed = self.session.sync(&p.app.workspace, p.binding.as_ref());
        let invalid = changed
            || self.session.drafts.pending_count() != 0
            || EditSession::workspace_pending(&p.app.workspace)
            || p.model_review_open()
            || self.editing.reviewing_paste();
        if let Some(trial) = self.worker.as_mut().and_then(|w| w.trial.as_mut())
            && (invalid || trial.expired())
        {
            trial.revoke();
        }
        if invalid {
            if self
                .session
                .pending()
                .is_some_and(|id| p.heater.owns_forward(id))
            {
                self.session.pause();
            }
            p.clear_heater_review();
        }
        // A same-value Feed source review changes eligibility without
        // advancing the document revision or the plan generation.
        if p.authoring() && (changed || p.preflight.is_none()) {
            let check = Preflight::committed(p);
            if check.status == PreflightStatus::Conflict {
                self.session.pause();
            }
            p.preflight = Some(check);
        }
    }

    fn can_open(&self) -> bool {
        self.close.is_none()
            && self.worker.is_none()
            && self.picker.is_none()
            && self.session.drafts.pending_count() == 0
            && self.project.as_ref().is_none_or(|p| {
                !p.review_dirty()
                    && !p.layout_dirty()
                    && !p
                        .app
                        .workspace
                        .project_save_state()
                        .needs_close_confirmation()
            })
    }
    fn can_edit(&self) -> bool {
        self.project.is_some()
            && self.close.is_none()
            && self.picker.is_none()
            && self.worker.as_ref().is_none_or(Worker::computing)
    }
    fn can_resume(&self) -> bool {
        self.can_edit()
            && self.worker.is_none()
            && self.session.can_resume()
            && self.project.as_ref().is_some_and(|p| {
                p.model_ready()
                    && p.binding.is_some()
                    && (!p.reviewing_saved || p.candidate.is_none())
                    && !EditSession::workspace_pending(&p.app.workspace)
            })
    }
}
