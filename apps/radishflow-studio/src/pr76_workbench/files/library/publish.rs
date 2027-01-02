//! The manifest rename is the single commit point for ordinary saves,
//! freezing and branching. Only the worker's isolated app can change before it.
use super::*;
mod model;
use model::LayoutChanges;

fn render(app: &mut AppState) -> Result<Vec<u8>, Diagnostic> {
    let output = PropertyPackageCacheRoot::temporary("pr76-save").map_err(|_| failure())?;
    let path = output.path().join(PROJECT);
    dispatch_document_lifecycle(
        app,
        StudioDocumentLifecycleCommand::SaveAs { path: path.clone() },
    )
    .map_err(|e| file_error(&e, "无法保存案例中的正式输入。"))?;
    let bytes = checked_read(&path)?;
    if app.workspace.last_saved_file_sha256.as_ref() != Some(&sha256_hex(&bytes)) {
        return Err(invalid());
    }
    Ok(bytes)
}

fn dirty(app: &AppState) -> bool {
    app.workspace.project_save_state().has_unsaved_changes()
}

impl Managed {
    fn source(&self, app: &AppState, copy: &ProjectFiles) -> Result<Reviewed, Diagnostic> {
        let read = self.current()?;
        let dir = self.library.root.case(&self.entry.case_id);
        let session = match (copy, &read.record.document_id) {
            (ProjectFiles::Sample(copy), None) => {
                copy.package(Files {
                    manifest: copy.root.join(MANIFEST),
                    payload: copy.root.join(PAYLOAD),
                })?;
                &copy.session
            }
            (
                ProjectFiles::Authoring {
                    document_id,
                    session,
                },
                Some(id),
            ) if id == document_id && authoring::supports(app, id) => session,
            _ => return Err(invalid()),
        };
        if !session.same_session(&app.workspace.flow_run_qualification())
            || app.workspace.document_path != Some(read.record.target(&dir))
            || app.workspace.last_saved_file_sha256.as_ref() != Some(&read.record.working.sha256)
        {
            return Err(conflict());
        }
        Ok(read)
    }

    pub(in crate::pr76_workbench) fn save(
        &mut self,
        app: &mut AppState,
        copy: &ProjectFiles,
        freeze: Option<(&str, &str)>,
    ) -> Result<(), Diagnostic> {
        let Reviewed {
            mut record,
            bytes: saved,
            ..
        } = self.source(app, copy)?;
        if record.document_id.is_some() {
            if freeze.is_some() {
                return Err(invalid());
            }
            let layout = self.layout.as_mut().ok_or_else(invalid)?;
            crate::pr76_workbench::canvas::align_layout(&mut layout.positions, app);
            layout.refresh_dirty();
            if !dirty(app) && self.review_streams == self.saved_review_streams {
                return self.save_layout(&record);
            }
            record.update_basis(&app.workspace.document.flowsheet, &self.review_streams)?;
        }
        let software = &self.library.software;
        // Sealing an unchanged on-disk file does not make this build its writer.
        // A same-value review only changes the working record. Keep the exact
        // project bytes, revision, and history even when the writer changed.
        let reuse = (freeze.is_some() || record.document_id.is_some()) && !dirty(app);
        let bytes = if reuse { saved } else { render(app)? };
        let digest = sha256_hex(&bytes);
        let writer = if reuse {
            record.working.last_saved_with_version.clone()
        } else {
            Some(software.clone())
        };
        if let Some((name, note)) = freeze {
            let inputs = VersionInputs::read(&bytes)?;
            if let Some(old) = self
                .history
                .as_ref()
                .ok_or_else(invalid)?
                .versions
                .iter()
                .find(|v| v.inputs == inputs)
            {
                return Err(Diagnostic::new(
                    "studio.case.duplicate_version",
                    format!("当前输入与 V{} 相同，未重复建版。", old.number),
                ));
            }
            record.freeze(digest.clone(), writer.clone(), software, name, note)?;
        }
        record.advance(digest, writer)?;
        let target = record.target(&self.library.root.case(&self.entry.case_id));
        self.publish(record, &bytes, Some(&bytes), LayoutChanges::default())?;
        app.workspace.document_path = Some(target);
        Ok(())
    }

    pub(in crate::pr76_workbench) fn branch(
        mut self,
        mut app: Box<AppState>,
        copy: &ProjectFiles,
        id: &str,
        choice: BranchChoice,
    ) -> Result<Box<Prepared>, Diagnostic> {
        let Reviewed { mut record, .. } = self.source(&app, copy)?;
        let needs_choice = dirty(&app) || self.entry.differs_from_base;
        if needs_choice == (choice == BranchChoice::Continue) {
            return Err(Diagnostic::new(
                "studio.case.branch_choice",
                "请重新核对当前工作副本，选择保留或放弃差异。",
            ));
        }
        let history = self.history.as_ref().ok_or_else(invalid)?;
        let target = history
            .versions
            .iter()
            .find(|v| v.snapshot_id == id)
            .ok_or_else(invalid)?;
        let dir = self.library.root.case(&self.entry.case_id);
        let path = record.body_path(&dir, &target.sha256);
        let bytes = checked_read(&path)?;
        if sha256_hex(&bytes) != target.sha256 {
            return Err(conflict());
        }
        let (lease, new_copy, mut next) = stage(&bytes)?;
        next.workspace.document_path = Some(path);

        // A saved, unpublished edit and a later, dirty edit can both be
        // valuable. Keep each distinct input once, in chronological order.
        let mut extra = None;
        if choice == BranchChoice::Keep {
            let software = &self.library.software;
            let known = |input: &VersionInputs| history.versions.iter().any(|v| v.inputs == *input);
            if !known(&history.saved) {
                record.freeze(
                    record.working.sha256.clone(),
                    record.working.last_saved_with_version.clone(),
                    software,
                    "切换前的保存件",
                    "",
                )?;
            }
            if dirty(&app) {
                let current = render(&mut app)?;
                record.check_inputs(&current, software)?;
                let inputs = VersionInputs::read(&current)?;
                if inputs != history.saved && !known(&inputs) {
                    record.freeze(
                        sha256_hex(&current),
                        Some(software.clone()),
                        software,
                        "切换前的编辑",
                        "",
                    )?;
                    extra = Some(current);
                }
            }
        }
        record.select(target)?;
        self.publish(record, &bytes, extra.as_deref(), LayoutChanges::default())?;
        self._lease = lease;
        Ok(Box::new(Prepared {
            copy: ProjectFiles::Sample(new_copy),
            app: Box::new(next),
            managed: self,
            pending: None,
        }))
    }

    fn publish(
        &mut self,
        record: Record,
        head: &[u8],
        new_body: Option<&[u8]>,
        changes: LayoutChanges,
    ) -> Result<(), Diagnostic> {
        let root = &self.library.root;
        let dir = root.case(&self.entry.case_id);
        let target = record.target(&dir);
        let raw = record.encode()?;
        let mut entry = record.entry(head, &self.library.software, sha256_hex(&raw));
        if entry.preview_id.is_none() || sha256_hex(head) != record.working.sha256 {
            return Err(invalid());
        }
        entry.bundle_check(true);
        let _lock = root.lock()?;
        let original = self.current()?.record;
        let old = original.target(&dir);
        if original.document_id.is_some() && original.schema_version < record.schema_version {
            self.preserve_model(&dir, &original)?;
        }
        if let Some(body) = new_body {
            storage::store_body(&record.body_path(&dir, &sha256_hex(body)), body)?;
        }
        changes.store(&dir)?;
        let initial = record.initial(&dir)?;
        let mut layout = changes
            .target
            .as_ref()
            .or(self.layout.as_ref())
            .map(|layout| layout.stage(&dir, &record))
            .transpose()?;
        let history = if entry.authoring {
            None
        } else {
            let history = record.history(&dir, head, &initial, &self.library.software)?;
            entry.compare(&history);
            Some(history)
        };
        let model = record.model_archive(&dir, &initial, head, &mut entry)?;
        let next = dir.join(format!(".next-{}", record::new_id()?));
        write_new(&next, &raw)?;
        storage::sync_dir(&dir)?;
        self.current()?;
        changes.verify(&dir)?;
        if let (Some(target), Some(next)) = (&changes.target, &mut layout) {
            next.warning.clone_from(&target.warning);
        }
        if let Some(layout) = &layout {
            layout.verify(&dir, &record)?;
        }
        // A previous snapshot may be readable but protected. Never publish
        // a new working path that would fail the next open's permission check.
        if !record.writable(&dir) || checked_read(&target)? != head || checked_read(&next)? != raw {
            return Err(conflict());
        }
        #[cfg(test)]
        storage::fault("before_manifest")?;
        fs::rename(next, dir.join(INDEX)).map_err(|_| failure())?;
        self.warning = storage::published(&dir, "after_manifest");
        self.entry = entry;
        self.schema_version = record.schema_version;
        self.saved_review_streams.clone_from(&self.review_streams);
        self.history = history;
        self.model = model;
        if self.warning.is_none()
            && let Some(previous) = &self.layout
            && previous.retire(&dir, &original).is_err()
        {
            self.warning = Some("案例已发布，旧布局未能清理。请返回案例库刷新检查。");
        }
        self.layout = layout;
        if self.warning.is_none()
            && !record.referenced_bodies(&dir).any(|path| path == old)
            && let Err(error) = fs::remove_file(old)
        {
            self.warning = Some("案例已发布，旧工作副本未能清理。请返回案例库刷新检查。");
            eprintln!("case working file cleanup failed: {}", error.kind());
        }
        Ok(())
    }
}
