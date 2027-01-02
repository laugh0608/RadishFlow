//! Join on the host pump. A view never owns a running task or its cancellation flag.
use super::*;
use crate::pr76_edit_session::{Completion, Job};
use rf_app::FlowRunId;
use std::thread::{self, JoinHandle};

struct Opened {
    copy: SampleCopy,
    app: Box<AppState>,
    staged: Option<files::StagedCopy>,
}

enum Finished {
    Delivery(Result<delivery::Completed, Diagnostic>),
    Open(Result<Opened, Diagnostic>),
    Listed(Result<files::library::Listing, Diagnostic>),
    ForkPreview(Result<files::library::ForkGrant, Diagnostic>),
    Switched(Result<Box<files::library::Prepared>, Diagnostic>),
    Managed(Result<Box<files::library::Prepared>, Diagnostic>),
    Package(Result<Box<Package>, Diagnostic>),
    Bundle(Result<(files::Bundle, Box<Package>), Diagnostic>),
    Saved(Result<(Box<AppState>, Option<Box<Managed>>), Diagnostic>),
    Run(Result<Box<Completion>, Diagnostic>),
    HeaterTrial(design::TrialReply),
}

pub(super) struct Worker {
    pub phase: Phase,
    request: Option<String>,
    view: String,
    run: Option<(String, FlowRunId)>,
    pub(super) trial: Option<design::RunningTrial>,
    current_files: bool,
    pub(super) switching: bool,
    pub(super) close_after_switch: bool,
    handle: JoinHandle<Finished>,
}

impl Worker {
    #[cfg(all(test, unix))]
    pub(super) fn panic_before_delivery(&mut self) {
        assert!(self.computing());
        let failure = thread::spawn(|| panic!("test: computation panicked before delivery"));
        let original = std::mem::replace(&mut self.handle, failure);
        assert!(matches!(original.join(), Ok(Finished::Run(Ok(_)))));
    }

    // Make a real final checkpoint observable without timing the solver.
    #[cfg(all(test, unix))]
    pub(super) fn hold_trial_receipt(&mut self) -> std::sync::mpsc::Sender<()> {
        assert!(self.trial.is_some() && self.finished());
        let (release, wait) = std::sync::mpsc::channel();
        let (send, receive) = std::sync::mpsc::channel();
        let held = thread::spawn(move || {
            let result = receive.recv().unwrap();
            wait.recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
            result
        });
        let original = std::mem::replace(&mut self.handle, held);
        send.send(original.join().unwrap()).unwrap();
        release
    }

    pub(super) fn finished(&self) -> bool {
        self.handle.is_finished()
    }
    pub(super) fn computing(&self) -> bool {
        self.run.is_some()
    }
    pub(super) fn attempt(&self, token: &str) -> Option<&FlowRunId> {
        self.run
            .as_ref()
            .filter(|(t, _)| t == token)
            .map(|(_, id)| id)
    }
    pub(super) fn run_token(&self, pending: Option<&FlowRunId>) -> Option<String> {
        let pending = match &self.trial {
            Some(trial) => trial.pending(),
            None => pending,
        };
        self.run
            .as_ref()
            .filter(|(_, id)| Some(id) == pending)
            .map(|(t, _)| t.clone())
    }
}

fn worker_error() -> Diagnostic {
    Diagnostic::new("studio.pr76.worker_failed", "Background operation failed")
}

impl Workbench {
    fn start(
        &mut self,
        phase: Phase,
        request: Option<&str>,
        job: impl FnOnce() -> Finished + Send + 'static,
    ) -> Result<(), Diagnostic> {
        if self.worker.is_some() || self.picker.is_some() {
            return Err(busy());
        }
        let handle = thread::Builder::new()
            .name("pr76-workbench".into())
            .spawn(job)
            .map_err(|_| worker_error())?;
        self.worker = Some(Worker {
            phase,
            request: request.map(str::to_owned),
            view: self.view_id.clone(),
            run: None,
            trial: None,
            current_files: false,
            switching: false,
            close_after_switch: false,
            handle,
        });
        Ok(())
    }

    pub(super) fn start_delivery(
        &mut self,
        request: &str,
        job: impl FnOnce() -> Result<delivery::Completed, Diagnostic> + Send + 'static,
    ) -> Result<(), Diagnostic> {
        self.start(Phase::Opening, Some(request), move || {
            Finished::Delivery(job())
        })?;
        self.delivery = Some(delivery::State::Waiting);
        Ok(())
    }

    pub(super) fn start_library(
        &mut self,
        action: Command,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let library = self.library.clone().ok_or_else(stale)?;
        if let Command::OpenCase {
            case_id,
            preview_id,
        }
        | Command::PreviewFork {
            case_id,
            preview_id,
        } = &action
            && !self.entries.iter().flatten().any(|e| {
                e.case_id == *case_id
                    && e.preview_id.as_ref() == Some(preview_id)
                    && (!e.authoring || matches!(action, Command::OpenCase { .. }))
            })
        {
            return Err(stale());
        }
        if let Command::ForkCase {
            fork_id,
            snapshot_id,
            name,
        } = action
        {
            let source = self
                .fork
                .as_ref()
                .ok_or_else(stale)?
                .select(&fork_id, &snapshot_id)?;
            return self.start(Phase::Opening, Some(request), move || {
                Finished::Managed(library.fork(&name, source).map(Box::new))
            });
        }
        self.fork = None;
        self.start(Phase::Opening, Some(request), move || match action {
            Command::PreviewFork {
                case_id,
                preview_id,
            } => Finished::ForkPreview(library.preview_fork(&case_id, &preview_id)),
            Command::ListCases => Finished::Listed(library.list()),
            Command::CreateBlankCase { name } => {
                Finished::Managed(library.create_blank(&name).map(Box::new))
            }
            Command::CreateCase { name } => Finished::Managed(library.create(&name).map(Box::new)),
            Command::OpenCase {
                case_id,
                preview_id,
            } => Finished::Managed(library.open(&case_id, &preview_id).map(Box::new)),
            _ => unreachable!(),
        })
    }

    pub(super) fn start_open(&mut self, request: &str) -> Result<(), Diagnostic> {
        let root = self.root.clone();
        self.start(Phase::Opening, Some(request), move || {
            Finished::Open(SampleCopy::open(&root).map(|(copy, app)| Opened {
                copy,
                app: Box::new(app),
                staged: None,
            }))
        })
    }

    // After accepting departure, a later Return must not reauthorize
    // an old open, picker callback or package confirmation.
    pub(super) fn revoke_file_consent(&mut self) {
        self.fork = None;
        if let Some(w) = &mut self.worker
            && matches!(
                w.phase,
                Phase::Opening | Phase::Checking | Phase::Confirming
            )
        {
            w.view.clear();
        }
        if let Some(picker) = &mut self.picker {
            if picker.issued {
                picker.view.clear()
            } else {
                self.picker = None;
            }
        }
    }

    pub(super) fn start_saved_open(
        &mut self,
        path: PathBuf,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let grant = self.saved_copies.clone().ok_or_else(stale)?;
        self.start(Phase::Opening, Some(request), move || {
            Finished::Open(grant.import(&path).map(|(copy, app, staged)| Opened {
                copy,
                app: Box::new(app),
                staged: Some(staged),
            }))
        })
    }

    pub(super) fn start_check(
        &mut self,
        files: Files,
        confirming: bool,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let p = self.project.as_ref().ok_or_else(stale)?;
        let copy = p.copy.sample()?.clone();
        let current = p
            .binding
            .as_ref()
            .is_some_and(|b| b.package().files() == &files);
        let phase = if confirming {
            Phase::Confirming
        } else {
            Phase::Checking
        };
        self.start(phase, Some(request), move || {
            Finished::Package(copy.package(files).map(Box::new))
        })?;
        self.worker.as_mut().expect("started").current_files = current;
        Ok(())
    }

    pub(super) fn check_bundle(
        &mut self,
        confirming: bool,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let p = self
            .project
            .as_ref()
            .filter(|p| p.authoring())
            .ok_or_else(stale)?;
        let bundle = p.basis.bundle.clone();
        if confirming && bundle.is_none() {
            return Err(stale());
        }
        let phase = if confirming {
            Phase::Confirming
        } else {
            Phase::Checking
        };
        self.start(phase, Some(request), move || {
            Finished::Bundle(files::Bundle::load(bundle))
        })
    }

    pub(super) fn start_confirmation(
        &mut self,
        id: &str,
        selected: Option<&[String]>,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let p = self.project.as_mut().ok_or_else(stale)?;
        let candidate = p.candidate.as_ref().ok_or_else(stale)?;
        if candidate.id != id
            || candidate.checkpoint != p.app.workspace.project_departure_checkpoint()
        {
            return Err(stale());
        }
        if self.session.drafts.pending_count() != 0 {
            return Err(busy());
        }
        if p.authoring() {
            p.prepare_selection(selected.ok_or_else(stale)?)?;
            return self.check_bundle(true, request);
        }
        // This sample already references every component in its feed. The
        // selection must match the exact basis prepared at preview, in any order.
        if let Some(ids) = selected {
            let required = &p.app.workspace.document.flowsheet.components;
            if ids.len() != required.len()
                || !required
                    .keys()
                    .all(|id| ids.iter().any(|s| s == id.as_str()))
            {
                return Err(Diagnostic::new(
                    "studio.pr76.incompatible_components",
                    "请选择进料引用的全部四个组分，每项只能选择一次。",
                ));
            }
        }
        let files = candidate.package.files().clone();
        self.start_check(files, true, request)
    }

    fn finish_package(&mut self, confirming: bool, package: Package) -> Result<(), Diagnostic> {
        let p = self.project.as_mut().ok_or_else(stale)?;
        let now = SystemTime::now();
        if package.expired() {
            return Err(stale());
        }
        if !confirming {
            let selected = p
                .app
                .workspace
                .document
                .flowsheet
                .components
                .keys()
                .cloned()
                .collect();
            let edit = Pr76BasisEdit::prepare(
                &p.app,
                FlowEditAccess::Editable,
                package.descriptor(),
                &selected,
                now,
            )
            .map_err(Diagnostic::input)?;
            p.candidate = Some(Candidate {
                id: token(),
                package,
                edit,
                checkpoint: p.app.workspace.project_departure_checkpoint(),
            });
            return Ok(());
        }
        let old = p.candidate.take().ok_or_else(stale)?;
        if old.package.files() != package.files()
            || old.package.identity() != package.identity()
            || old.checkpoint != p.app.workspace.project_departure_checkpoint()
            || self.session.drafts.pending_count() != 0
        {
            return Err(stale());
        }
        let slot = p.app.workspace.command_history.cursor;
        if p.authoring() {
            let mut next = p.app.clone();
            let changed = old
                .edit
                .commit(&mut next, FlowEditAccess::Editable, now)
                .map_err(Diagnostic::input)?;
            p.check_model(&next)?;
            if changed {
                p.truncate_positions(slot);
                p.app = next;
            }
            self.editing = Editing::default();
            self.session.drafts = Default::default();
        } else {
            old.edit
                .commit(&mut p.app, FlowEditAccess::Editable, now)
                .map_err(Diagnostic::input)?;
        }
        p.binding = Some(package.bind());
        p.package_error = None;
        p.changed();
        self.session.applied();
        self.sync();
        Ok(())
    }

    pub(super) fn start_version(
        &mut self,
        action: Command,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let p = self.project.as_ref().ok_or_else(stale)?;
        let mut managed = p.managed.clone().ok_or_else(stale)?;
        let mut app = Box::new(p.app.clone());
        let copy = p.copy.clone();
        let switching = matches!(
            action,
            Command::ContinueVersion { .. } | Command::ContinueModelVersion { .. }
        );
        self.start(Phase::Saving, Some(request), move || match action {
            Command::FreezeModelVersion {
                name,
                note,
                confirm_upgrade,
                ..
            } => {
                let saved = managed.freeze_model(&mut app, &copy, &name, &note, confirm_upgrade);
                Finished::Saved(saved.map(|_| (app, Some(Box::new(managed)))))
            }
            Command::ContinueModelVersion {
                snapshot_id,
                choice,
                confirm_upgrade,
                ..
            } => Finished::Switched(managed.branch_model(
                app,
                &copy,
                &snapshot_id,
                choice,
                confirm_upgrade,
            )),
            Command::SaveVersion { name, note, .. } => {
                let saved = managed.save(&mut app, &copy, Some((&name, &note)));
                Finished::Saved(saved.map(|_| (app, Some(Box::new(managed)))))
            }
            Command::ContinueVersion {
                snapshot_id,
                choice,
                ..
            } => Finished::Switched(managed.branch(app, &copy, &snapshot_id, choice)),
            _ => unreachable!(),
        })?;
        self.worker.as_mut().expect("started").switching = switching;
        Ok(())
    }

    pub(super) fn start_save(&mut self, request: Option<&str>) -> Result<(), Diagnostic> {
        let p = self.project.as_ref().ok_or_else(stale)?;
        // No edits or project switches while the frozen copy is being written.
        let mut app = Box::new(p.app.clone());
        let copy = p.copy.clone();
        let mut managed = p.managed.clone().map(Box::new);
        self.start(Phase::Saving, request, move || {
            let result = match &mut managed {
                Some(case) => case.save(&mut app, &copy, None),
                None => copy.sample().and_then(|c| c.save(&mut app)).map(|_| ()),
            };
            Finished::Saved(result.map(|_| (app, managed)))
        })
    }

    pub(super) fn schedule(&mut self) -> Result<(), Diagnostic> {
        // Revoke a superseded attempt even while its worker owns the slot.
        self.sync();
        if self.worker.is_some() || self.picker.is_some() || self.close.is_some() || self.closed {
            return Ok(());
        }
        let Some(p) = &self.project else {
            return Ok(());
        };
        if !p.model_ready() {
            return Ok(());
        }
        if let Some(job) = self.session.prepare(&p.app.workspace, p.binding.as_ref()) {
            self.start_run(job, token())?;
        }
        Ok(())
    }

    pub(super) fn spawn_heater_trial(
        &mut self,
        trial: design::RunningTrial,
        id: FlowRunId,
        job: impl FnOnce() -> design::TrialReply + Send + 'static,
    ) -> Result<(), Diagnostic> {
        self.start(Phase::Solving, None, move || Finished::HeaterTrial(job()))?;
        let worker = self.worker.as_mut().expect("started");
        worker.run = Some((token(), id));
        worker.trial = Some(trial);
        Ok(())
    }

    pub(super) fn start_run(&mut self, job: Job, run: String) -> Result<(), Diagnostic> {
        let phase = if job.verifying() {
            Phase::Verifying
        } else {
            Phase::Solving
        };
        let id = job.run_id().clone();
        let p = self.project.as_ref().expect("run requires a project");
        let copy = p.copy.clone();
        let bundle = p.basis.bundle.clone();
        if let Err(e) = self.start(phase, None, move || {
            // Both phases need the original host grant. Never stage a new
            // resource while a run is holding a ticket to an old binding.
            let checked = match copy {
                ProjectFiles::Sample(sample) => sample.check_package_files(),
                ProjectFiles::Authoring { .. } => bundle
                    .as_ref()
                    .ok_or_else(stale)
                    .and_then(files::Bundle::check_package_files)
                    .map(drop),
            };
            Finished::Run(checked.map(|_| Box::new(job.execute(|_| {}))))
        }) {
            self.session.worker_failed(&id, e.code.clone());
            return Err(e);
        }
        self.worker.as_mut().expect("started").run = Some((run, id));
        Ok(())
    }

    fn reject_package(&mut self, error: &Diagnostic) {
        if let Some(p) = &mut self.project {
            p.binding = None;
            p.basis.bundle = None;
            p.package_error = Some(error.clone());
            p.changed();
        }
        self.session.pause();
        self.sync();
    }

    fn finish_run(
        &mut self,
        run: (String, FlowRunId),
        result: Result<Box<Completion>, Diagnostic>,
    ) -> Result<Outcome, Diagnostic> {
        let (token, id) = run;
        let revoked = self.session.pending() != Some(&id);
        let explicit = !revoked
            && self
                .project
                .as_ref()
                .is_some_and(|p| p.heater.owns_forward(&id));
        let result = if explicit {
            result.and_then(|reply| {
                let bundle = self
                    .project
                    .as_ref()
                    .and_then(|p| p.basis.bundle.as_ref())
                    .ok_or_else(stale)?;
                bundle.check_package_files()?;
                Ok(reply)
            })
        } else {
            result
        };
        let completion = match result {
            Ok(c) => *c,
            Err(error) => {
                self.session.worker_failed(&id, error.code.clone());
                if revoked {
                    return Ok(Outcome::Cancelled);
                }
                self.reject_package(&error);
                return Err(error);
            }
        };
        let p = self.project.as_ref().expect("active job has workspace");
        match self
            .session
            .collect(&p.app.workspace, p.binding.as_ref(), completion)
        {
            Ok(Some(job)) => self.start_run(job, token)?,
            Ok(None) if revoked => return Ok(Outcome::Cancelled),
            Ok(None) if explicit => self.finish_heater_forward(&id),
            Ok(None) => {}
            Err(reason) => {
                let e = files::load_error(reason);
                self.reject_package(&e);
                return Err(e);
            }
        }
        Ok(Outcome::Accepted)
    }

    pub(super) fn activate_managed(
        &mut self,
        mut prepared: files::library::Prepared,
        full: &mut bool,
    ) -> Result<Outcome, Diagnostic> {
        let reviewing = prepared.activate()?;
        self.install(
            *prepared.app,
            prepared.copy,
            Some(prepared.managed),
            reviewing,
        );
        *full = true;
        Ok(Outcome::Accepted)
    }

    fn install(
        &mut self,
        app: AppState,
        copy: ProjectFiles,
        managed: Option<Managed>,
        reviewing_saved: bool,
    ) {
        self.session = EditSession::default();
        if reviewing_saved {
            // Edits and confirmation cannot release this pause.
            self.session.pause();
        } else if matches!(copy, ProjectFiles::Authoring { .. }) {
            self.session.applied();
        }
        self.entries = None;
        self.fork = None;
        self.result = None;
        self.editing = Editing::default();
        self.session_id = token();
        self.project = Some(Project {
            app,
            copy,
            managed,
            reviewing_saved,
            binding: None,
            candidate: None,
            heater: Default::default(),
            package_error: None,
            history_id: token(),
            save_id: token(),
            canvas: canvas::Grants::default(),
            topology: Default::default(),
            basis: Default::default(),
            preflight: None,
        });
    }

    /// The native host calls this even when the page has gone away. Never
    /// join an unfinished thread or free its slot merely because it was cancelled.
    pub fn poll(&mut self) -> Option<Reply> {
        if !self.worker.as_ref()?.finished() {
            return None;
        }
        let Worker {
            request,
            view,
            phase,
            run,
            trial,
            current_files,
            close_after_switch,
            switching: _,
            handle,
        } = self.worker.take()?;
        let current = !view.is_empty() && view == self.view_id;
        let consent = current && self.close.is_none();
        let mut full = false;
        let result = match handle.join() {
            Err(_) if let Some(state) = trial => {
                if !consent || state.pending().is_none() || state.expired() {
                    eprintln!("[radishflow-studio] revoked heater trial panicked");
                    Ok(Outcome::Cancelled)
                } else {
                    Err(worker_error())
                }
            }
            Err(_) if let Some((_, id)) = run => {
                let e = worker_error();
                // Check authority before worker_failed releases the slot. An
                // obsolete panic must not abort a pending close or reschedule.
                let revoked = self.session.pending() != Some(&id);
                self.session.worker_failed(&id, e.code.clone());
                if revoked {
                    eprintln!("[radishflow-studio] revoked PR76 {phase:?} worker panicked");
                    Ok(Outcome::Cancelled)
                } else {
                    Err(e)
                }
            }
            Err(_) => {
                self.delivery = None;
                Err(worker_error())
            }
            Ok(Finished::Delivery(done)) => self.finish_delivery(done, consent, &mut full),
            Ok(
                Finished::Open(_)
                | Finished::Package(_)
                | Finished::Bundle(_)
                | Finished::Managed(_)
                | Finished::ForkPreview(_)
                | Finished::Listed(_),
            ) if !consent => Ok(Outcome::Cancelled),
            Ok(Finished::ForkPreview(preview)) => preview.map(|grant| {
                self.fork = Some(grant);
                Outcome::Accepted
            }),
            Ok(Finished::Listed(entries)) => {
                self.entries = None;
                entries.map(|items| {
                    self.entries = Some(items.entries);
                    self.recovery = items.recovery;
                    Outcome::Accepted
                })
            }
            // A confirmed switch is a write. Install its published target even
            // if the page reloaded while it owned the writer slot.
            Ok(Finished::Switched(switched)) => switched.map(|prepared| {
                self.install(*prepared.app, prepared.copy, Some(prepared.managed), true);
                full = true;
                Outcome::Accepted
            }),
            Ok(Finished::Managed(prepared)) => {
                prepared.and_then(|p| self.activate_managed(*p, &mut full))
            }
            Ok(Finished::Open(opened)) => opened.map(|Opened { copy, app, staged }| {
                let reviewing = staged.is_some();
                if let Some(staged) = staged {
                    staged.keep();
                }
                self.install(*app, ProjectFiles::Sample(copy), None, reviewing);
                full = true;
                Outcome::Accepted
            }),
            Ok(Finished::Bundle(result)) => match result {
                Ok((bundle, package)) => {
                    let p = self.project.as_mut().expect("active modeling case");
                    p.basis.bundle = Some(bundle);
                    self.finish_package(phase == Phase::Confirming, *package)
                        .map(|_| Outcome::Accepted)
                }
                Err(error) => {
                    self.reject_package(&error);
                    Err(error)
                }
            },
            Ok(Finished::Package(package)) => {
                if let Err(error) = &package {
                    if let Some(p) = &mut self.project {
                        p.candidate = None;
                    }
                    if current_files {
                        self.reject_package(error);
                    }
                }
                package
                    .and_then(|p| self.finish_package(phase == Phase::Confirming, *p))
                    .map(|_| Outcome::Accepted)
            }
            Ok(Finished::Saved(saved)) => saved.map(|(app, managed)| {
                let p = self.project.as_mut().expect("save in progress");
                p.app = *app;
                p.managed = managed.map(|m| *m);
                p.changed();
                self.editing = Editing::default();
                if p.managed.as_ref().is_some_and(|m| m.warning.is_some()) {
                    // Keep the published session visible until the user has
                    // seen the warning, including Save & Close.
                    self.close = None;
                }
                self.after_save();
                Outcome::Accepted
            }),
            Ok(Finished::Run(result)) => self.finish_run(run.expect("running"), result),
            Ok(Finished::HeaterTrial(result)) => {
                let dialog = self.design_dialog.take();
                let receipt =
                    self.finish_heater_trial(trial.expect("trial ticket"), result, consent);
                self.design_dialog = dialog;
                receipt
            }
        };
        self.sync();
        if self.worker.is_none() && self.design_dialog.is_some() {
            self.heater_completed(&result);
        }
        let result = self.advance_close(result);
        let result =
            if phase == Phase::Solving || phase == Phase::Verifying || phase == Phase::Confirming {
                result.and_then(|outcome| self.schedule().map(|_| outcome))
            } else {
                result
            };
        if close_after_switch && result.is_ok() {
            self.begin_departure(false);
        }
        Some(self.reply(if current { request } else { None }, result, full))
    }
}

impl Worker {
    pub(super) fn drain_on_drop(mut self) {
        if let Some(trial) = &mut self.trial {
            trial.revoke();
        }
        if self.handle.join().is_err() {
            eprintln!("[radishflow-studio] PR76 worker panicked during shutdown");
        }
    }
}
