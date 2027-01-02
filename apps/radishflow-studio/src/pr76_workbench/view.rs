use super::*;

impl PackageSummary {
    fn from_package(p: &Package) -> Self {
        let id = p.identity();
        Self {
            package_id: id.package_id().to_owned(),
            version: id.version().to_owned(),
            fingerprint: id.fingerprint().to_owned(),
            component_ids: p
                .descriptor()
                .components
                .iter()
                .map(|c| c.id.to_string())
                .collect(),
            // SampleCopy accepts only the local bundled sample with an enthalpy model.
            source: "local-bundled".into(),
            has_enthalpy: true,
        }
    }
}

impl Workbench {
    pub(super) fn result_key(&mut self, id: ResultId) -> String {
        if self
            .result
            .as_ref()
            .is_none_or(|(current, _)| *current != id)
        {
            self.result = Some((id, token()));
        }
        self.result.as_ref().expect("assigned result").1.clone()
    }

    pub(super) fn reply(
        &mut self,
        request_id: Option<String>,
        result: Result<Outcome, Diagnostic>,
        full: bool,
    ) -> Reply {
        let (outcome, diagnostic) = match result {
            Ok(outcome) => (outcome, None),
            Err(diagnostic) => (Outcome::Rejected, Some(diagnostic)),
        };
        let data = if self.view_id.is_empty() {
            None
        } else {
            let current = self.snapshot();
            let change = match &self.published {
                Some(old) if !full => Update::Changes(current.diff(old)),
                _ => Update::Snapshot(Box::new(current.clone())),
            };
            self.published = Some(current);
            self.sequence = self
                .sequence
                .checked_add(1)
                .expect("workbench sequence exhausted");
            Some(change)
        };
        Reply {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            session_id: self.session_id.clone(),
            view_id: self.view_id.clone(),
            sequence: self.sequence,
            outcome,
            diagnostic,
            data,
        }
    }

    fn snapshot(&mut self) -> Snapshot {
        self.sync();
        let p = self.project.as_ref();
        let editable = self.can_edit();
        let idle = editable && self.worker.is_none();
        let mut drafts = match p {
            Some(p) => self.editing.refresh(p, &mut self.session),
            None => vec![],
        };
        if p.is_some_and(|p| p.authoring() && p.binding.is_none()) {
            self.editing.require_binding(&mut drafts);
        }
        let pending_drafts = self.session.drafts.pending_count();
        let idle = idle && p.is_none_or(|p| !p.basis.upgrading());
        let can_select_package =
            idle && pending_drafts == 0 && p.is_none_or(|p| !p.topology.reviewing());
        let idle = idle && p.is_none_or(|p| !p.authoring() || p.candidate.is_none());
        let topology = self
            .project
            .as_mut()
            .and_then(|p| p.topology_view(idle && pending_drafts == 0));
        let idle = idle && topology.as_ref().is_none_or(|t| t.preview.is_none());
        let basis = self
            .project
            .as_mut()
            .and_then(|p| p.basis_view(idle && pending_drafts == 0));
        let layout = self
            .project
            .as_mut()
            .and_then(|p| p.canvas_view(idle, pending_drafts));
        let version_ready = idle
            && pending_drafts == 0
            && self
                .project
                .as_ref()
                .is_some_and(|p| !EditSession::workspace_pending(&p.app.workspace));
        // An approval must not survive a draft, review, job or close dialog,
        // even if cancelling it later restores exactly the same inputs.
        if !version_ready
            && let Some(m) = self.project.as_mut().and_then(|p| p.managed.as_mut())
            && m.entry.authoring
        {
            m.version_id = token();
        }
        let p = self.project.as_ref();
        let state = self.session.state();
        let run_id = self
            .worker
            .as_ref()
            .and_then(|w| w.run_token(self.session.pending()));
        let phase = if self.closed {
            Phase::Closed
        } else if self.picker.is_some() {
            Phase::Picking
        } else if let Some(worker) = &self.worker {
            if worker.computing() && run_id.is_none() {
                Phase::Draining
            } else {
                worker.phase
            }
        } else {
            Phase::Idle
        };
        let can_undo = idle
            && pending_drafts == 0
            && p.is_some_and(|p| p.app.workspace.command_history.can_undo());
        let graph = p.map(|p| projection::graph(&p.app.workspace));
        let authoring = p.is_some_and(Project::authoring);
        let current = graph
            .as_ref()
            .filter(|_| !authoring)
            .and_then(VersionInputs::from_graph);
        let can_save = current.is_some() || p.is_some_and(Project::can_save_authoring);
        let controls = Controls {
            heater_design: self.design_dialog.as_ref().and_then(|d| d.temperature()),
            vapor_design: self.design_dialog.as_ref().and_then(|d| d.vapor(phase)),
            draining_trial: phase == Phase::Draining
                && self.worker.as_ref().is_some_and(|w| w.trial.is_some()),
            preflight: p.and_then(|p| {
                p.preflight
                    .as_ref()
                    .map(|check| check.with_drafts(&self.session, p))
            }),
            basis,
            topology,
            layout,
            mode: match state.mode {
                Mode::Review => RunMode::Review,
                Mode::Auto => RunMode::Auto,
                Mode::Paused => RunMode::Paused,
            },
            phase,
            run_id,
            can_pause: editable
                && state.mode == Mode::Auto
                && !p.is_some_and(Project::model_review_open),
            can_resume: self.can_resume(),
            can_select_package,
            can_open: !self.closed && self.can_open(),
            can_open_saved: !self.closed
                && self.saved_copies.is_some()
                && self.can_open()
                && p.is_none_or(|p| p.managed.is_none()),
            copy_name: p
                .and_then(|p| files::copy_name(p.copy.sample().ok()?.root()))
                .map(str::to_owned),
            reviewing_saved: p.is_some_and(|p| p.reviewing_saved),
            can_edit: editable && !self.closed,
            history_id: p.filter(|_| can_undo).map(|p| p.history_id.clone()),
            save_id: p.filter(|_| idle && can_save).map(|p| p.save_id.clone()),
            saved_sha256: p.and_then(|p| p.app.workspace.last_saved_file_sha256.clone()),
            dirty: p.is_some_and(|p| {
                p.review_dirty() || p.app.workspace.project_save_state().has_unsaved_changes()
            }),
            pending_drafts,
        };
        let candidate = p.and_then(|p| p.candidate.as_ref());
        let package = PackageView {
            candidate_id: candidate.map(|c| c.id.clone()),
            candidate: candidate.map(|c| PackageSummary::from_package(&c.package)),
            bound: p
                .and_then(|p| p.binding.as_ref())
                .map(|b| PackageSummary::from_package(b.package())),
        };
        if self.result.as_ref().map(|(id, _)| *id) != state.result_id {
            self.result = state.result_id.map(|id| (id, token()));
        }
        let result = self.result.as_ref().and_then(|(_, key)| {
            projection::results(state).map(|readings| AcceptedResult {
                result_id: key.clone(),
                readings,
            })
        });
        let issue = p
            .and_then(|p| p.package_error.clone())
            .or_else(|| projection::issue(state).filter(|_| !authoring || state.failure.is_some()));
        let managed = p.and_then(|p| p.managed.as_ref());
        let history = managed
            .and_then(|case| case.history.as_ref())
            .zip(current)
            .map(|(history, current)| {
                let mut view = history.clone();
                view.current = current;
                Box::new(view)
            });
        Snapshot {
            graph,
            drafts,
            package,
            controls,
            result,
            issue,
            library: self.library.as_ref().map(|l| LibraryView {
                recovery: match managed {
                    Some(m) => m.warning.map(str::to_owned),
                    None => self.recovery.clone(),
                },
                delivery: self.delivery.as_ref().and_then(delivery::State::view),
                fork: self.fork.as_ref().map(|grant| grant.view.clone()),
                software_version: l.software.clone(),
                entries: self.entries.clone().unwrap_or_default(),
                loaded: self.entries.is_some() || p.is_some(),
                active: managed.map(|m| m.entry.clone()),
                model_history: managed
                    .zip(p)
                    .and_then(|(case, project)| case.model_history(&project.app, version_ready)),
                history,
            }),
            close: self.close.as_ref().map(|c| CloseView {
                return_to_library: c.return_to_library,
                close_id: c.id.clone(),
                waiting: c.choice.is_some(),
                can_save: can_save && pending_drafts == 0 && c.choice.is_none(),
            }),
        }
    }
}
