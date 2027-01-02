use super::*;

impl ReadyAppState {
    fn pr76_document_id(&self) -> String {
        self.platform_host
            .document()
            .metadata
            .document_id
            .as_str()
            .to_owned()
    }

    fn saved_pr76_snapshot(&mut self, path: &Path, sha256: String) -> bool {
        // A failed Save As must never associate the new bytes with the old key.
        self.pr76_basis.saved = None;
        self.pr76_basis.cache_error = None;
        match path.canonicalize() {
            Ok(path) => {
                self.pr76_basis.saved = Some(SavedProject { path, sha256 });
                true
            }
            Err(e) => {
                self.pr76_basis.cache_error = Some(e.to_string());
                false
            }
        }
    }

    pub(in crate::studio_gui_shell) fn restore_pr76_basis(&mut self, path: &Path, sha256: String) {
        if !self.saved_pr76_snapshot(path, sha256) {
            return;
        }
        let saved = self.pr76_basis.saved.as_ref().expect("captured project");
        let cache = Cache::new(&self.preferences_path);
        let record = match cache.load(&saved.path) {
            Ok(Some(r)) => r,
            Ok(None) => return,
            Err(e) => {
                self.pr76_basis.cache_error = Some(e);
                return;
            }
        };
        let declared = self
            .platform_host
            .document()
            .flowsheet
            .property_package_id();
        if saved.sha256 != record.project_sha256
            || record.document_id != self.pr76_document_id()
            || declared != Some(record.identity.package_id())
        {
            self.pr76_basis.notice = Some(
                tr(
                    self.locale,
                    "工程与本机记录不一致，请重新选择物性包。",
                    "Project changed. Select and confirm its package again.",
                )
                .into(),
            );
            return;
        }
        if let Err(e) = record.files.validate_paths() {
            self.pr76_basis.cache_error = Some(load_failure_message(e, self.locale));
            return;
        }
        self.pr76_basis.previous = Some(record.identity.clone());
        self.pr76_basis
            .inputs
            .set_paths(&record.files.manifest, &record.files.payload);
        self.pr76_basis
            .start(record.files, Purpose::Restore(record.identity));
    }

    pub(in crate::studio_gui_shell) fn pr76_project_saved(&mut self, path: &Path) {
        let Some(sha256) = self
            .platform_host
            .modeling_inputs()
            .workspace
            .last_saved_file_sha256
            .clone()
        else {
            return;
        };
        if self.saved_pr76_snapshot(path, sha256) {
            self.remember_pr76();
        }
        if let Some(e) = &self.pr76_basis.cache_error {
            let note = tr(
                self.locale,
                "工程已保存，本机绑定未更新。请到物性页重试。",
                "Project saved. Retry local package memory on the property page.",
            );
            if let Some(notice) = &mut self.project_open.notice {
                notice.detail.push_str(&format!(" {note} {e}"));
                if matches!(notice.level, ProjectOpenNoticeLevel::Info) {
                    notice.level = ProjectOpenNoticeLevel::Warning;
                }
            }
        }
    }

    pub(super) fn remember_pr76(&mut self) {
        self.check_pr76_declaration();
        let (Some(saved), Some(active)) = (&self.pr76_basis.saved, &self.pr76_basis.active) else {
            return;
        };
        if self
            .platform_host
            .modeling_inputs()
            .workspace
            .project_save_state()
            .has_unsaved_changes()
        {
            return;
        }
        let record = Record {
            document_id: self.pr76_document_id(),
            project_sha256: saved.sha256.clone(),
            files: active.package().files().clone(),
            identity: active.package().identity().clone(),
        };
        let result = super::super::file_target::save_target_fingerprint(&saved.path)
            .map_err(|e| e.to_string())
            .and_then(|sha| {
                if sha.as_deref() != Some(&saved.sha256) {
                    return Err(tr(
                        self.locale,
                        "工程文件已在外部改变，请核对后重新保存。",
                        "Project file changed on disk. Review it before saving.",
                    )
                    .into());
                }
                Cache::new(&self.preferences_path).save(&saved.path, &record)
            });
        self.pr76_basis.cache_error = result.err();
    }

    pub(super) fn forget_pr76(&mut self) {
        let saved = self.pr76_basis.saved.take();
        let error = saved.as_ref().and_then(|project| {
            Cache::new(&self.preferences_path)
                .forget(&project.path)
                .err()
        });
        self.pr76_basis = Basis {
            saved,
            applied: self.pr76_basis.applied,
            cache_error: error,
            ..Default::default()
        };
    }

    fn offer_pr76(&mut self, package: Package) {
        self.pr76_basis.selected = self
            .platform_host
            .document()
            .flowsheet
            .components
            .keys()
            .cloned()
            .collect();
        self.pr76_basis.candidate = Some(package);
    }

    pub(super) fn finish_pr76(
        &mut self,
        purpose: Purpose,
        files: Files,
        result: Result<Package, LoadFailure>,
    ) {
        // Revoke an old confirmation even when a new validation of the same
        // files fails. An unrelated, unsuccessful selection leaves it intact.
        let old = self
            .pr76_basis
            .active
            .as_ref()
            .filter(|p| p.package().files() == &files);
        let replaced = old.is_some_and(
            |p| !matches!(&result, Ok(new) if new.identity() == p.package().identity() && !new.expired()),
        );
        let package = match result {
            Ok(p) if !p.expired() => p,
            other => {
                let failure = other.err().unwrap_or_else(|| {
                    LoadFailure::Invalid(PackageFailureKind::Expired.diagnostic_code().into())
                });
                if replaced
                    || (matches!(purpose, Purpose::Restore(_))
                        && !matches!(failure, LoadFailure::MissingFile(_)))
                {
                    self.pr76_basis
                        .reject_binding(load_failure_message(failure, self.locale));
                } else {
                    self.pr76_basis.discard_candidate_for(&files);
                    self.pr76_basis.notice = Some(load_failure_message(failure, self.locale));
                }
                return;
            }
        };
        let changed = tr(
            self.locale,
            "文件内容已变化，请核对新旧物性包并重新确认。",
            "Files changed. Review the new package before confirming again.",
        );
        if replaced {
            self.pr76_basis.reject_binding(format!(
                "{} · {changed}",
                PackageFailureKind::MetadataMismatch.diagnostic_code()
            ));
        }
        match purpose {
            Purpose::Restore(expected)
                if package.identity() == &expected
                    && package.matches_flow(&self.platform_host.document().flowsheet) =>
            {
                self.pr76_basis.confirm(package);
            }
            Purpose::Recheck if !replaced => {
                if self.pr76_basis.active.is_some() {
                    self.pr76_basis.notice = Some(
                        tr(
                            self.locale,
                            "已重新核对本机文件。",
                            "Local files rechecked.",
                        )
                        .into(),
                    );
                }
            }
            Purpose::Preview => {
                if replaced {
                    self.pr76_basis.notice = Some(changed.into());
                }
                self.offer_pr76(package);
            }
            Purpose::Restore(_) | Purpose::Recheck => {
                self.pr76_basis.notice = Some(changed.into());
                if self.pr76_basis.candidate.is_none()
                    || self
                        .pr76_basis
                        .candidate
                        .as_ref()
                        .is_some_and(|p| p.files() == &files)
                {
                    self.pr76_basis
                        .inputs
                        .set_paths(&files.manifest, &files.payload);
                    self.offer_pr76(package);
                }
            }
            Purpose::Apply(expected) => {
                if !self
                    .pr76_basis
                    .candidate
                    .as_ref()
                    .is_some_and(|c| c.files() == &files && c.identity() == package.identity())
                {
                    self.pr76_basis.notice = Some(changed.into());
                    self.offer_pr76(package);
                    return;
                }
                if *expected != self.project_departure_checkpoint()
                    || self.read_only_project.is_some()
                    || self.project_open.pending_confirmation.is_some()
                    || self.project_open.pending_blank_project_confirmation
                    || self
                        .project_open
                        .pending_close_window_confirmation
                        .is_some()
                    || self.pending_identity_initialization.is_some()
                    || self.pending_format_upgrade.is_some()
                {
                    self.pr76_basis.notice = Some(
                        tr(
                            self.locale,
                            "工作区已改变，请重新核对选择。",
                            "Workspace changed. Review the selection again.",
                        )
                        .into(),
                    );
                    return;
                }
                let selected = self.pr76_basis.selected.clone();
                if let Err(error) = components::apply(self, package.descriptor(), &selected) {
                    self.pr76_basis.notice = Some(error.to_string());
                    return;
                }
                self.pr76_basis.candidate = None;
                // Keep approved paths stable when Save As moves the base for new relative inputs.
                self.pr76_basis
                    .inputs
                    .set_paths(&package.files().manifest, &package.files().payload);
                self.pr76_basis.confirm(package);
                self.pr76_basis.applied = true;
                self.pr76_basis.notice = Some(
                    tr(
                        self.locale,
                        "已应用。保存工程后，本机将按文件内容复核绑定。",
                        "Applied. Saved projects use content verification on this computer.",
                    )
                    .into(),
                );
                self.remember_pr76();
            }
        }
    }
}
