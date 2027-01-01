//! Build the entire target in isolation. Both saved and subsequently applied
//! inputs can need protection, but there is still just one manifest rename.
use super::*;

#[derive(Default)]
pub(super) struct LayoutChanges {
    pub(super) frozen: Vec<Vec<u8>>,
    pub(super) target: Option<Layout>,
    pub(super) backups: Vec<Vec<u8>>,
}

impl LayoutChanges {
    pub(super) fn store(&self, dir: &Path) -> Result<(), Diagnostic> {
        for bytes in &self.frozen {
            storage::store_body(&layout::frozen_path(dir, &sha256_hex(bytes)), bytes)?;
            #[cfg(test)]
            storage::fault("frozen_ready")?;
        }
        for bytes in &self.backups {
            let backup = dir.join(format!("layout-backup-{}.json", sha256_hex(bytes)));
            storage::store_body(&backup, bytes)?;
        }
        Ok(())
    }

    pub(super) fn verify(&self, dir: &Path) -> Result<(), Diagnostic> {
        for bytes in &self.backups {
            let backup = dir.join(format!("layout-backup-{}.json", sha256_hex(bytes)));
            if checked_read(&backup)? != *bytes {
                return Err(conflict());
            }
        }
        for bytes in &self.frozen {
            if checked_read(&layout::frozen_path(dir, &sha256_hex(bytes)))? != *bytes {
                return Err(conflict());
            }
        }
        Ok(())
    }
}

fn upgrade(record: &Record, confirmed: bool) -> Result<(), Diagnostic> {
    if record.schema_version < 7 && !confirmed {
        return Err(Diagnostic::new(
            "studio.case.upgrade_required",
            "首次建版须确认保留原件并将本机建模清单升级到 v7。",
        ));
    }
    Ok(())
}

impl Managed {
    fn capture_layout(&mut self, app: &AppState) -> Result<(), Diagnostic> {
        let layout = self.layout.as_mut().ok_or_else(invalid)?;
        crate::pr76_workbench::canvas::align_layout(&mut layout.positions, app);
        layout.refresh_dirty();
        Ok(())
    }

    pub(in crate::pr76_workbench) fn freeze_model(
        &mut self,
        app: &mut AppState,
        copy: &ProjectFiles,
        name: &str,
        note: &str,
        confirmed: bool,
    ) -> Result<(), Diagnostic> {
        let Reviewed {
            mut record,
            bytes,
            model,
            ..
        } = self.source(app, copy)?;
        let history = model.ok_or_else(invalid)?;
        let inputs = ModelInputs::from_app(app, &self.review_streams);
        if let Some(number) = history.matching(&inputs) {
            return Err(Diagnostic::new(
                "studio.case.duplicate_version",
                format!("当前输入与 V{number} 相同，未重复建版。"),
            ));
        }
        upgrade(&record, confirmed)?;
        self.capture_layout(app)?;
        let software = &self.library.software;
        let (body, writer) = if dirty(app) {
            (render(app)?, Some(software.clone()))
        } else {
            (bytes, record.working.last_saved_with_version.clone())
        };
        if ModelInputs::read(&body, &self.review_streams)? != inputs {
            return Err(invalid());
        }
        let digest = sha256_hex(&body);
        let layout = self.layout.as_ref().ok_or_else(invalid)?.snapshot_bytes(
            &record,
            digest.clone(),
            false,
        )?;
        record.freeze_input(
            &body,
            writer.clone(),
            software,
            (name, note),
            &self.review_streams,
            sha256_hex(&layout),
        )?;
        record.update_basis(&app.workspace.document.flowsheet, &self.review_streams)?;
        record.advance(digest, writer)?;
        let target = record.target(&self.library.root.case(&self.entry.case_id));
        self.publish(
            record,
            &body,
            Some(&body),
            LayoutChanges {
                frozen: vec![layout],
                ..Default::default()
            },
        )?;
        app.workspace.document_path = Some(target);
        Ok(())
    }

    pub(in crate::pr76_workbench) fn branch_model(
        mut self,
        mut app: Box<AppState>,
        copy: &ProjectFiles,
        id: &str,
        choice: BranchChoice,
        confirmed: bool,
    ) -> Result<Box<Prepared>, Diagnostic> {
        let Reviewed {
            mut record,
            bytes: saved,
            model,
            ..
        } = self.source(&app, copy)?;
        let history = model.ok_or_else(invalid)?;
        let target = history.version(id)?;
        let required = &target.view.inputs;
        if !target.view.dependency_matches {
            return Err(Diagnostic::new(
                "studio.case.basis_mismatch",
                "历史版本要求的物性包版本或指纹与本机不同。可查阅差异，不能代换。",
            ));
        }
        self.capture_layout(&app)?;
        let layout = self.layout.as_ref().ok_or_else(invalid)?;
        let protect = dirty(&app)
            || self.entry.differs_from_base
            || layout.dirty
            || self.review_streams != self.saved_review_streams;
        if protect == (choice == BranchChoice::Continue) {
            return Err(Diagnostic::new(
                "studio.case.branch_choice",
                "请核对并选择保留或放弃当前差异。",
            ));
        }
        let dir = self.library.root.case(&self.entry.case_id);
        let path = record.body_path(&dir, &target.view.sha256);
        let bytes = checked_read(&path)?;
        if sha256_hex(&bytes) != target.view.sha256 {
            return Err(conflict());
        }
        let (lease, new_copy, mut next) =
            stage_authoring(&bytes, record.document_id.as_deref().ok_or_else(invalid)?)?;
        next.workspace.document_path = Some(path);
        let mut changes = LayoutChanges {
            target: Some(Layout::restore(
                &dir,
                &record,
                target.layout_digest.as_deref(),
                &target.view.sha256,
                &next,
            )),
            ..Default::default()
        };
        let mut extra = None;
        let existing = history.matching(&history.saved);
        if choice != BranchChoice::Discard
            && let Some(number) = existing
            && let Some(bytes) = layout.saved_difference(
                &dir,
                &record,
                history.versions[number as usize].layout_digest.as_deref(),
            )?
        {
            changes.backups.push(bytes);
        }
        if choice == BranchChoice::Keep {
            let current = ModelInputs::from_app(&app, &self.review_streams);
            let same = current == history.saved;
            let software = &self.library.software;
            let saved_new = existing.is_none();
            if saved_new {
                upgrade(&record, confirmed)?;
                let raw = layout.snapshot_bytes(&record, record.working.sha256.clone(), !same)?;
                record.freeze_input(
                    &saved,
                    record.working.last_saved_with_version.clone(),
                    software,
                    ("切换前的保存件", ""),
                    &self.saved_review_streams,
                    sha256_hex(&raw),
                )?;
                changes.frozen.push(raw);
            }
            if !same && history.matching(&current).is_none() {
                upgrade(&record, confirmed)?;
                let (body, writer) = if dirty(&app) {
                    (render(&mut app)?, Some(software.clone()))
                } else {
                    (saved, record.working.last_saved_with_version.clone())
                };
                if ModelInputs::read(&body, &self.review_streams)? != current {
                    return Err(invalid());
                }
                let raw = layout.snapshot_bytes(&record, sha256_hex(&body), false)?;
                record.freeze_input(
                    &body,
                    writer,
                    software,
                    ("切换前的编辑", ""),
                    &self.review_streams,
                    sha256_hex(&raw),
                )?;
                changes.frozen.push(raw);
                extra = Some(body);
            } else if layout.dirty && !(same && saved_new) {
                // A layout-only edit must not manufacture an engineering revision.
                let number = history.matching(&current).ok_or_else(invalid)?;
                let digest = history.versions[number as usize].view.sha256.clone();
                changes
                    .backups
                    .push(layout.snapshot_bytes(&record, digest, false)?);
            }
        }
        self.review_streams = required.review_streams.iter().cloned().collect();
        record.update_basis(&next.workspace.document.flowsheet, &self.review_streams)?;
        record.select_model(&target.view)?;
        self.publish(record, &bytes, extra.as_deref(), changes)?;
        self.model
            .as_ref()
            .expect("published model history")
            .reserve(&mut next);
        self.comparison = None;
        self.version_id = token();
        self._lease = lease;
        Ok(Box::new(Prepared {
            copy: new_copy,
            app: Box::new(next),
            managed: self,
            pending: None,
        }))
    }
}
