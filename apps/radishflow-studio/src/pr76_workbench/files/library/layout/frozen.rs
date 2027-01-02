//! A snapshot never points at the mutable working layout. Missing or damaged
//! presentation cannot authorize different engineering inputs.
use super::*;

pub(in super::super) fn frozen_path(dir: &Path, digest: &str) -> PathBuf {
    dir.join(format!("frozen-{digest}.json"))
}

pub(in super::super) fn frozen_name(name: &str) -> bool {
    name.strip_prefix("frozen-")
        .and_then(|s| s.strip_suffix(".json"))
        .is_some_and(|s| s.len() == 64 && record::hex(s))
}

fn frozen(
    dir: &Path,
    record: &Record,
    digest: &str,
    project: &str,
    flow: &rf_model::Flowsheet,
) -> Result<Stored, VersionLayout> {
    let (stamp, body) = Stamp::inspect(&frozen_path(dir, digest));
    if stamp == Stamp::Missing {
        return Err(VersionLayout::Missing);
    }
    let raw = body
        .filter(|b| sha256_hex(b) == digest)
        .ok_or(VersionLayout::Damaged)?;
    Stored::decode(&raw, record)
        .ok()
        .filter(|v| {
            v.project_sha256 == project
                && v.generation <= record.working.generation
                && matches_units(&v.positions, flow)
        })
        .ok_or(VersionLayout::Damaged)
}

pub(in super::super) fn frozen_status(
    dir: &Path,
    record: &Record,
    digest: &str,
    project: &str,
    flow: &rf_model::Flowsheet,
) -> VersionLayout {
    match frozen(dir, record, digest, project, flow) {
        Ok(_) => VersionLayout::Available,
        Err(status) => status,
    }
}

pub(in super::super) fn orphan_frozen(
    dir: &Path,
    path: &Path,
    record: &Record,
) -> Result<(), Diagnostic> {
    let bytes = checked_read(path)?;
    let layout = Stored::decode(&bytes, record)?;
    if path != frozen_path(dir, &sha256_hex(&bytes))
        || layout.generation > record.working.generation + 1
    {
        return Err(invalid());
    }
    let body = checked_read(&record.body_path(dir, &layout.project_sha256))?;
    if sha256_hex(&body) != layout.project_sha256
        || !matches_units(
            &layout.positions,
            &authoring::checked_flow(&body, &layout.document_id, false)?,
        )
    {
        return Err(invalid());
    }
    Ok(())
}

impl Layout {
    /// A layout-only save may have replaced the working drawing long after
    /// its engineering inputs were frozen. Keep those saved bytes as well.
    pub(in super::super) fn saved_difference(
        &self,
        dir: &Path,
        record: &Record,
        frozen_digest: Option<&str>,
    ) -> Result<Option<Vec<u8>>, Diagnostic> {
        if self.warning.is_some() || !matches!(self.stamp, Stamp::File(..)) {
            return Ok(None);
        }
        let (positions, viewport) = &*self.baseline;
        if let Some(digest) = frozen_digest {
            let (_, bytes) = Stamp::inspect(&frozen_path(dir, digest));
            if let Some(data) = bytes.filter(|b| sha256_hex(b) == digest)
                && let Ok(drawing) = Stored::decode(&data, record)
                && drawing.positions == *positions
                && drawing.viewport == *viewport
            {
                return Ok(None);
            }
        } else if positions.is_empty() && viewport.is_none() {
            return Ok(None);
        }
        let (stamp, body) = Stamp::inspect(&path(dir, record));
        if stamp != self.stamp {
            return Err(changed_layout());
        }
        Ok(body)
    }

    pub(in super::super) fn snapshot_bytes(
        &self,
        record: &Record,
        project: String,
        saved: bool,
    ) -> Result<Vec<u8>, Diagnostic> {
        let (positions, viewport) = if saved {
            (&self.baseline.0, self.baseline.1)
        } else {
            (&self.positions, self.viewport)
        };
        let stored = Stored {
            kind: KIND.into(),
            schema_version: 1,
            case_id: record.case_id.clone(),
            document_id: record.document_id.clone().ok_or_else(invalid)?,
            generation: record.working.generation + 1,
            project_sha256: project,
            positions: positions.clone(),
            viewport,
        };
        let raw = serde_json::to_vec(&stored).map_err(|_| invalid())?;
        if raw.len() as u64 > saved::MAX_BYTES {
            return Err(invalid());
        }
        Stored::decode(&raw, record)?;
        Ok(raw)
    }

    pub(in super::super) fn restore(
        dir: &Path,
        record: &Record,
        digest: Option<&str>,
        project: &str,
        app: &AppState,
    ) -> Self {
        let flow = &app.workspace.document.flowsheet;
        let stored = digest.map(|digest| frozen(dir, record, digest, project, flow));
        let (mut positions, viewport, warning) = match stored {
            Some(Ok(data)) => (data.positions, data.viewport, None),
            None => (Positions::new(), None, None),
            Some(Err(_)) => (
                Positions::new(),
                None,
                Some("历史布局缺失或损坏，已按设备 ID 重新排列。".into()),
            ),
        };
        align_layout(&mut positions, app);
        Self {
            baseline: Arc::new((positions.clone(), viewport)),
            positions,
            viewport,
            dirty: false,
            warning,
            stamp: Stamp::Missing,
        }
    }
}
