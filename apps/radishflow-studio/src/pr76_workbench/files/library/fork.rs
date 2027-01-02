//! A preview grants one exact source manifest in this view. The copied V0
//! has no dependency on the source directory after publication.
use super::*;

pub(in crate::pr76_workbench) struct ForkGrant {
    pub(in crate::pr76_workbench) view: Box<ForkPreview>,
    directory: FileId,
    scope: compatibility::Scope,
}

pub(super) struct Source {
    case_id: String,
    preview_id: String,
    directory: FileId,
}

pub(in crate::pr76_workbench) struct Selection {
    source: Source,
    pub(super) version: CaseVersion,
}

impl ForkGrant {
    pub(in crate::pr76_workbench) fn select(
        &self,
        fork_id: &str,
        snapshot_id: &str,
    ) -> Result<Selection, Diagnostic> {
        let view = &self.view;
        if view.fork_id != fork_id {
            return Err(crate::pr76_workbench::stale());
        }
        let version = view
            .history
            .versions
            .iter()
            .find(|v| v.snapshot_id == snapshot_id)
            .ok_or_else(crate::pr76_workbench::stale)?;
        if matches!(self.scope, compatibility::Scope::DeliveryV1) && !version.can_export_v1 {
            return Err(Diagnostic::new(
                "studio.delivery.feed_outside_v1",
                "所选版本的进料规格超出单版交付 v1 范围。请选择兼容版本，或在本机复刻该版本。",
            ));
        }
        Ok(Selection {
            source: Source {
                case_id: view.case_id.clone(),
                preview_id: view.preview_id.clone(),
                directory: self.directory,
            },
            version: version.clone(),
        })
    }
}

impl Selection {
    pub(super) fn read(&self, library: &Library) -> Result<(Reviewed, Vec<u8>), Diagnostic> {
        let Self { source, version } = self;
        let read = source.verify(library)?;
        if read
            .history
            .as_ref()
            .and_then(|h| h.versions.get(version.number as usize))
            != Some(version)
        {
            return Err(conflict());
        }
        // Read the frozen body by verified digest, even when the source has
        // since saved different inputs on the same baseline.
        let dir = library.root.case(&source.case_id);
        let body = checked_read(&read.record.body_path(&dir, &version.sha256))?;
        if sha256_hex(&body) != version.sha256 {
            return Err(conflict());
        }
        Ok((read, body))
    }
}

impl Source {
    pub(super) fn verify(&self, library: &Library) -> Result<Reviewed, Diagnostic> {
        let read = library
            .review_preview(&self.case_id, &self.preview_id)
            .map_err(|_| conflict())?;
        if read.directory != self.directory {
            return Err(conflict());
        }
        Ok(read)
    }
}

impl Library {
    pub(in crate::pr76_workbench) fn preview_export(
        &self,
        id: &str,
        preview: &str,
        active: Option<&Managed>,
    ) -> Result<ForkGrant, Diagnostic> {
        let mut grant = self.preview_fork(id, preview)?;
        if active.is_some_and(|m| m.directory != grant.directory) {
            return Err(conflict());
        }
        grant.scope = compatibility::Scope::DeliveryV1;
        Ok(grant)
    }

    pub(in crate::pr76_workbench) fn preview_fork(
        &self,
        id: &str,
        preview: &str,
    ) -> Result<ForkGrant, Diagnostic> {
        let read = self.review_preview(id, preview)?;
        Ok(ForkGrant {
            directory: read.directory,
            scope: compatibility::Scope::Managed,
            view: Box::new(ForkPreview {
                fork_id: token(),
                case_id: id.into(),
                preview_id: preview.into(),
                history: read.history.ok_or_else(invalid)?,
            }),
        })
    }

    pub(in crate::pr76_workbench) fn fork(
        self,
        name: &str,
        selection: Selection,
    ) -> Result<Prepared, Diagnostic> {
        let name = name.trim();
        let lock = self.reserve_name(name)?;
        let (read, body) = selection.read(&self)?;
        let Selection { source, version } = selection;
        let origin = CaseOrigin {
            case_id: read.entry.case_id,
            case_name: read.entry.name,
            snapshot_id: version.snapshot_id,
            number: version.number,
            sha256: version.sha256,
            software_version: version.software_version,
            written_with_version: version.written_with_version,
        };
        let record = Record::from_source(name, &self.software, origin)?;
        self.stage_creation(record, lock, &body, CreationSource::Fork(source))
    }
}
