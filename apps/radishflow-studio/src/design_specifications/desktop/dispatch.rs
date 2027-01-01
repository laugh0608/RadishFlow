use super::*;
use crate::{
    PropertyPackageCacheRoot, StudioRunId, StudioRunOwner,
    design_specifications::{
        Field, Host, Reason, Strategy,
        trial::{AdoptionOutcome, Collection, TrialJob},
    },
};
use rf_store::StoredAuthCacheIndex;
use rf_types::RfResult;
use std::time::SystemTime;

type Live<'a> = Host<'a, &'a mut AppState>;

impl Request {
    pub(crate) fn execute(
        self,
        app: &mut AppState,
        owner: &mut StudioRunOwner,
        root: &PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
    ) -> RfResult<bool> {
        let mut s = self
            .session
            .try_borrow_mut()
            .map_err(|_| RfError::invalid_input("design request is already being handled"))?;
        // Bind the intent to the dialog seen by its sender, even if a host
        // retains an action across dismissal and a second, identical preview.
        if self.command == Command::Confirm
            && (self.preview.is_none()
                || self.preview.as_ref() != s.preview().map(AdoptionPreview::id))
        {
            return Err(RfError::invalid_input("expired design adoption dialog"));
        }
        let own = s
            .active
            .as_ref()
            .is_some_and(|a| owner.owns_design(&a.lease))
            || s.forward
                .as_ref()
                .and_then(|f| f.check.pending())
                .is_some_and(|id| {
                    owner
                        .activity()
                        .is_some_and(|a| a.id == StudioRunId::Flow(id.clone()))
                });
        let worker_busy = self.other_busy || (!own && !owner.is_idle());
        let source = Source::capture(app, root, index);
        let same = source
            .as_ref()
            .is_ok_and(|current| s.source.as_ref() == Some(current));
        let basis = s.basis.clone().filter(|_| same);
        let host = Host {
            app,
            access: self.access,
            worker_busy,
            now: SystemTime::now(),
            basis: basis.as_deref(),
        };
        let result = match self.command {
            Command::Poll => s.poll(host, owner, same),
            Command::Cancel => Ok(s.cancel(host.app, owner)),
            _ if s.preview.is_some() && self.command != Command::Confirm => {
                Err(Problem::Adoption(AdoptionError::StalePreview))
            }
            _ if s.busy() => Err(Issue::new(Field::Workspace, Reason::Busy).into()),
            _ => {
                s.problem = None;
                s.cancelled = false;
                s.submit(self.command, host, owner, source)
            }
        };
        match result {
            Ok(changed) => Ok(changed),
            Err(problem) => {
                if self.command == Command::Confirm
                    && !s.busy()
                    && let Some(preview) = s.preview.take()
                {
                    s.trial.dismiss_preview(&preview);
                }
                s.problem = Some(problem);
                // Startup failure can publish an official diagnostic.
                Ok(s.forward.is_some())
            }
        }
    }
}

impl Session {
    fn submit(
        &mut self,
        command: Command,
        h: Live<'_>,
        owner: &mut StudioRunOwner,
        source: RfResult<Source>,
    ) -> Result<bool, Problem> {
        if let Some(forward) = &mut self.forward {
            if forward.stale {
                return Err(Problem::Outdated);
            }
            match command {
                Command::Restore => {
                    forward.restoration = Some(forward.check.restore(&self.task, h)?);
                }
                Command::RunForward => {
                    forward.review = None;
                    let result = forward.check.start(
                        Host {
                            app: &mut *h.app,
                            ..h
                        },
                        owner,
                        source.map_err(Problem::Source)?,
                    );
                    if let Err(error) = result {
                        if matches!(error, ForwardError::Execution(_)) {
                            forward.refresh(h.read())?;
                        }
                        return Err(error.into());
                    }
                }
                _ => return Err(Problem::Outdated),
            }
            return Ok(true);
        }
        h.read().available(None)?;
        let lease = owner.reserve_design().map_err(Problem::Source)?;
        let worker = match command {
            Command::Check | Command::FromResult => {
                self.clear_candidate();
                // A cancelled recheck of the same source leaves the imported
                // formal reading intact. Never carry a binding across sources.
                let source = source.map_err(Problem::Source)?;
                if self.source.as_ref() != Some(&source) {
                    self.basis = None;
                    self.observed = None;
                }
                let worker = source.bind().map_err(Problem::Source)?;
                self.source = Some(source);
                let w = &h.app.workspace;
                Worker::Binding(Box::new(Loading {
                    worker,
                    import: command == Command::FromResult,
                    qualification: w.flow_execution_qualification(),
                    draft: w.flow_plan.draft_generation().clone(),
                    result: FlowResultReview::capture(w),
                }))
            }
            Command::Start => {
                let checked = self.checked.take().ok_or(Problem::Outdated)?;
                let source = source.map_err(Problem::Source)?;
                let job = self.trial.start(&self.task, h.read(), checked)?;
                self.progress = Default::default();
                self.spawn(job, source)
            }
            Command::Preview => {
                let id = self
                    .report()
                    .ok_or(Problem::Outdated)?
                    .step()
                    .run_id()
                    .clone();
                Worker::Adoption(self.trial.request_preview(
                    &self.task,
                    h.read(),
                    &id,
                    source.map_err(Problem::Source)?,
                )?)
            }
            Command::Confirm => {
                let preview = self.preview.as_ref().ok_or(Problem::Outdated)?;
                let result = self.trial.request_confirmation(
                    &self.task,
                    h.read(),
                    preview,
                    source.map_err(Problem::Source)?,
                );
                if result.is_err() {
                    self.preview = None;
                }
                Worker::Adoption(result?)
            }
            _ => return Err(Problem::Outdated),
        };
        self.active = Some(Active { lease, worker });
        Ok(false)
    }

    fn spawn(&self, job: TrialJob, source: Source) -> Worker {
        let slot = self.progress.clone();
        Worker::Trial(job.spawn(source, move |p| {
            *slot.lock().expect("design progress") = Some(p);
        }))
    }

    fn cancel(&mut self, app: &mut AppState, owner: &mut StudioRunOwner) -> bool {
        self.cancelled = self.busy();
        if let Some(id) = self.forward.as_ref().and_then(|f| f.check.pending()) {
            owner.cancel(app, &StudioRunId::Flow(id.clone()));
            return true;
        }
        if let Some(p) = self.preview.take() {
            self.trial.dismiss_preview(&p);
        }
        if let Some(id) = self.trial.pending().map(|s| s.run_id().clone()) {
            self.trial.cancel(&id);
        }
        false
    }

    fn poll(
        &mut self,
        h: Live<'_>,
        owner: &mut StudioRunOwner,
        same: bool,
    ) -> Result<bool, Problem> {
        if let Some(forward) = &mut self.forward {
            if forward.check.pending().is_some() {
                let result = forward.check.poll(
                    Host {
                        app: &mut *h.app,
                        ..h
                    },
                    owner,
                );
                match result {
                    Ok(false) => return Ok(false),
                    Err(error) => {
                        forward.stale = true;
                        return Err(error.into());
                    }
                    Ok(true) => {
                        forward.refresh(h.read())?;
                        return Ok(true);
                    }
                }
            }
            if !forward.stale
                && let Err(issue) = forward.check.sync(h.read())
            {
                forward.stale = true;
                forward.review = None;
                return Err(issue.into());
            }
            return Ok(false);
        }

        if (!self.cancelled || !self.busy())
            && let Err(issue) = self.validate(h.read(), same)
        {
            self.cancelled = self.busy();
            self.clear_candidate();
            self.observed = None;
            self.problem = Some(Problem::Input(issue));
        }
        let Some(Active { worker, lease }) = self.active.take_if(|a| a.worker.finished()) else {
            return Ok(false);
        };
        match worker {
            Worker::Binding(job) => {
                let loaded = job.worker.join();
                if !self.cancelled {
                    let basis = Rc::new(loaded.map_err(Problem::Source)?);
                    self.basis = Some(basis.clone());
                    let live = Host {
                        basis: Some(&basis),
                        ..h.read()
                    };
                    if job.import {
                        let (task, value) = DesignTask::from_forward_result(live)?;
                        self.task = task;
                        self.observed = Some(value);
                    } else {
                        let p = self.task.preflight(live);
                        self.capabilities = Some(Strategy::ALL.map(|s| p.capability(s)));
                        self.checked = Some(p.into_checked()?);
                    }
                }
            }
            Worker::Trial(job) => {
                let done = match job {
                    Ok(w) => w.join(),
                    Err(done) => done,
                };
                if let Collection::Next(job) = self.trial.collect(&self.task, h.read(), done)? {
                    let worker =
                        self.spawn(job, self.source.as_ref().expect("trial source").clone());
                    self.active = Some(Active { worker, lease });
                }
            }
            Worker::Adoption(worker) => {
                self.preview = None;
                match self.trial.collect_adoption(&self.task, h, worker.join())? {
                    AdoptionOutcome::Preview(preview) => self.preview = Some(preview),
                    AdoptionOutcome::Adopted(receipt) => {
                        let diff = receipt.diff.clone();
                        self.forward = Some(Forward {
                            check: receipt.into_forward(),
                            diff,
                            restoration: None,
                            review: None,
                            stale: false,
                        });
                        self.observed = None;
                        return Ok(true);
                    }
                    AdoptionOutcome::Discarded => {}
                }
            }
        }
        Ok(false)
    }

    fn validate(&mut self, h: Host<'_>, same: bool) -> Result<(), Issue> {
        if let Some(Active {
            worker: Worker::Binding(job),
            ..
        }) = &self.active
        {
            h.available(None)?;
            let w = &h.app.workspace;
            if !same
                || job.qualification != w.flow_execution_qualification()
                || &job.draft != w.flow_plan.draft_generation()
                || job.result != FlowResultReview::capture(w)
            {
                return Err(Issue::new(Field::Workspace, Reason::Changed));
            }
            return Ok(());
        }
        if let Some(checked) = &self.checked {
            checked.recheck(&self.task, h)?;
        }
        if self.observed.is_some() {
            h.eligible(&self.task)?;
        }
        self.trial.sync(&self.task, h)
    }
}

impl Forward {
    fn refresh(&mut self, h: Host<'_>) -> Result<(), Problem> {
        let review = self.check.review(h)?;
        self.review = Some((Box::new(review.summary.clone()), review.comparison));
        Ok(())
    }
}
