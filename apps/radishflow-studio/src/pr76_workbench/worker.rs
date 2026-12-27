//! Join on the host pump. A view never owns a running task or its cancellation flag.
use super::*;
use crate::pr76_edit_session::{Completion, Job};
use rf_app::FlowRunId;
use std::thread::{self, JoinHandle};

/// Deliver to the native picker, never to the view. The host must also report cancellation.
#[derive(Debug)]
pub struct Picker(String);
pub(super) struct Picking {
    id: String,
    view: String,
    request: String,
    pub issued: bool,
}

impl Picking {
    pub(super) fn new(view: &str, request: &str) -> Self {
        Self {
            id: token(),
            view: view.into(),
            request: request.into(),
            issued: false,
        }
    }
}

enum Finished {
    Open(Result<(SampleCopy, Box<AppState>), Diagnostic>),
    Package(Result<Box<Package>, Diagnostic>),
    Saved(Result<Box<AppState>, Diagnostic>),
    Run(Result<Box<Completion>, Diagnostic>),
}

pub(super) struct Worker {
    pub phase: Phase,
    request: Option<String>,
    view: String,
    run: Option<(String, FlowRunId)>,
    current_files: bool,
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
            current_files: false,
            handle,
        });
        Ok(())
    }

    pub(super) fn start_open(&mut self, request: &str) -> Result<(), Diagnostic> {
        let root = self.root.clone();
        self.start(Phase::Opening, Some(request), move || {
            Finished::Open(SampleCopy::open(&root).map(|(copy, app)| (copy, Box::new(app))))
        })
    }

    // After accepting departure, a later Return must not reauthorize
    // an old open, picker callback or package confirmation.
    pub(super) fn revoke_file_consent(&mut self) {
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

    pub fn take_picker(&mut self) -> Option<Picker> {
        let p = self.picker.as_mut()?;
        if p.issued {
            return None;
        }
        p.issued = true;
        Some(Picker(p.id.clone()))
    }

    pub fn finish_picker(&mut self, ticket: Picker, files: Option<Files>) -> Option<Reply> {
        if self.picker.as_ref()?.id != ticket.0 {
            return None;
        }
        let picker = self.picker.take()?;
        let current = !picker.view.is_empty() && picker.view == self.view_id;
        let result = match files {
            Some(files) if current && self.close.is_none() => self
                .start_check(files, false, &picker.request)
                .map(|_| Outcome::Accepted),
            _ => Ok(Outcome::Cancelled),
        };
        let result = self.advance_close(result);
        Some(self.reply(current.then_some(picker.request), result, false))
    }

    fn start_check(
        &mut self,
        files: Files,
        confirming: bool,
        request: &str,
    ) -> Result<(), Diagnostic> {
        let p = self.project.as_ref().ok_or_else(stale)?;
        let copy = p.copy.clone();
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

    pub(super) fn start_confirmation(&mut self, id: &str, request: &str) -> Result<(), Diagnostic> {
        let p = self.project.as_ref().ok_or_else(stale)?;
        let candidate = p.candidate.as_ref().ok_or_else(stale)?;
        if candidate.id != id
            || candidate.checkpoint != p.app.workspace.project_departure_checkpoint()
        {
            return Err(stale());
        }
        if self.session.drafts.pending_count() != 0 {
            return Err(busy());
        }
        self.start_check(candidate.package.files().clone(), true, request)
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
        old.edit
            .commit(&mut p.app, FlowEditAccess::Editable, now)
            .map_err(Diagnostic::input)?;
        p.binding = Some(package.bind());
        p.package_error = None;
        p.changed();
        self.session.applied();
        self.sync();
        Ok(())
    }

    pub(super) fn start_save(&mut self, request: Option<&str>) -> Result<(), Diagnostic> {
        let p = self.project.as_ref().ok_or_else(stale)?;
        // No edits or project switches while the frozen copy is being written.
        let mut app = Box::new(p.app.clone());
        let copy = p.copy.clone();
        self.start(Phase::Saving, request, move || {
            Finished::Saved(copy.save(&mut app).map(|_| app))
        })
    }

    pub(super) fn schedule(&mut self) -> Result<(), Diagnostic> {
        if self.worker.is_some() || self.picker.is_some() || self.close.is_some() || self.closed {
            return Ok(());
        }
        let Some(p) = &self.project else {
            return Ok(());
        };
        if let Some(job) = self.session.prepare(&p.app.workspace, p.binding.as_ref()) {
            self.start_run(job, token())?;
        }
        Ok(())
    }

    fn start_run(&mut self, job: Job, run: String) -> Result<(), Diagnostic> {
        let phase = if job.verifying() {
            Phase::Verifying
        } else {
            Phase::Solving
        };
        let id = job.run_id().clone();
        let copy = self
            .project
            .as_ref()
            .expect("run requires a project")
            .copy
            .clone();
        if let Err(e) = self.start(phase, None, move || {
            Finished::Run(
                copy.check_package_files()
                    .map(|_| Box::new(job.execute(|_| {}))),
            )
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
            Ok(None) => {}
            Err(reason) => {
                let e = files::load_error(reason);
                self.reject_package(&e);
                return Err(e);
            }
        }
        Ok(Outcome::Accepted)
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
            current_files,
            handle,
        } = self.worker.take()?;
        let current = !view.is_empty() && view == self.view_id;
        let consent = current && self.close.is_none();
        let mut full = false;
        let result = match handle.join() {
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
            Err(_) => Err(worker_error()),
            Ok(Finished::Open(_) | Finished::Package(_)) if !consent => Ok(Outcome::Cancelled),
            Ok(Finished::Open(opened)) => opened.map(|(copy, app)| {
                self.session = EditSession::default();
                self.editing = Editing::default();
                self.session_id = token();
                self.project = Some(Project {
                    app: *app,
                    copy,
                    binding: None,
                    candidate: None,
                    package_error: None,
                    history_id: token(),
                    save_id: token(),
                });
                full = true;
                Outcome::Accepted
            }),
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
            Ok(Finished::Saved(saved)) => saved.map(|app| {
                let p = self.project.as_mut().expect("save in progress");
                p.app = *app;
                p.changed();
                self.editing = Editing::default();
                self.after_save();
                Outcome::Accepted
            }),
            Ok(Finished::Run(result)) => self.finish_run(run.expect("running"), result),
        };
        self.sync();
        let result = self.advance_close(result);
        let result =
            if phase == Phase::Solving || phase == Phase::Verifying || phase == Phase::Confirming {
                result.and_then(|outcome| self.schedule().map(|_| outcome))
            } else {
                result
            };
        Some(self.reply(if current { request } else { None }, result, full))
    }
}

impl Worker {
    pub(super) fn drain_on_drop(self) {
        if self.handle.join().is_err() {
            eprintln!("[radishflow-studio] PR76 worker panicked during shutdown");
        }
    }
}
