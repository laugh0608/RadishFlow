//! A fresh generation gets its own layout before case.json becomes visible.
//! For layout-only changes, replacing the current layout is the commit point.
use super::*;

fn unavailable() -> Diagnostic {
    Diagnostic::new(
        "studio.case.layout_unavailable",
        "无法安全更新布局。请检查布局文件、目录和写入权限。",
    )
}

fn writable(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| !m.permissions().readonly())
}

impl Layout {
    fn encode(&self, record: &Record) -> Result<Vec<u8>, Diagnostic> {
        let stored = Stored {
            kind: KIND.into(),
            schema_version: 1,
            case_id: record.case_id.clone(),
            document_id: record.document_id.clone().ok_or_else(invalid)?,
            generation: record.working.generation,
            project_sha256: record.working.sha256.clone(),
            positions: self.positions.clone(),
            viewport: self.viewport,
        };
        let bytes = serde_json::to_vec(&stored).map_err(|_| invalid())?;
        if bytes.len() as u64 > saved::MAX_BYTES {
            return Err(unavailable());
        }
        Stored::decode(&bytes, record)?;
        Ok(bytes)
    }

    fn accept(&mut self, stamp: Stamp) {
        self.stamp = stamp;
        self.baseline = Arc::new((self.positions.clone(), self.viewport));
        self.dirty = false;
        self.warning = None;
    }

    // Never replace an unknown file, even one with a future generation name.
    // An identical layout left by a failed attempt is safe to reuse.
    pub(in super::super) fn stage(&self, dir: &Path, record: &Record) -> Result<Self, Diagnostic> {
        let bytes = self.encode(record)?;
        let target = path(dir, record);
        if Stamp::inspect(&target).0 == Stamp::Missing {
            let temp = dir.join(format!(".layout-{}", record::new_id()?));
            write_new(&temp, &bytes)?;
            if Stamp::inspect(&target).0 != Stamp::Missing {
                return Err(changed_layout());
            }
            fs::rename(temp, &target).map_err(|_| failure())?;
            #[cfg(test)]
            storage::fault("layout_ready")?;
        }
        let (stamp, read) = Stamp::inspect(&target);
        if read.as_deref() != Some(bytes.as_slice()) || !writable(&target) {
            return Err(changed_layout());
        }
        let mut next = self.clone();
        next.accept(stamp);
        Ok(next)
    }

    // Only retire a layout this session loaded intact. A damaged foreign file
    // must not be unlinked when the owner saves a new project generation.
    pub(in super::super) fn retire(&self, dir: &Path, record: &Record) -> Result<(), Diagnostic> {
        if self.warning.is_none() && matches!(self.stamp, Stamp::File(..)) {
            self.verify(dir, record)?;
            let file = path(dir, record);
            if !writable(&file) {
                return Err(unavailable());
            }
            fs::remove_file(file).map_err(|_| failure())?;
        }
        Ok(())
    }

    fn preserve_damaged(&self, dir: &Path, record: &Record) -> Result<(), Diagnostic> {
        let file = path(dir, record);
        match self.stamp {
            Stamp::Missing => return Ok(()),
            Stamp::Unavailable => return Err(unavailable()),
            Stamp::File(..) if !writable(&file) => return Err(unavailable()),
            Stamp::File(..) => {}
        }
        if self.warning.is_some() {
            let bytes = checked_read(&file)?;
            self.verify(dir, record)?;
            let backup = dir.join(format!("layout-backup-{}.json", record::new_id()?));
            write_new(&backup, &bytes)?;
        }
        Ok(())
    }
}

impl Managed {
    pub(in super::super) fn save_layout(&mut self, record: &Record) -> Result<(), Diagnostic> {
        let root = &self.library.root;
        let dir = root.case(&record.case_id);
        let layout = self
            .layout
            .as_ref()
            .filter(|l| l.dirty)
            .ok_or_else(invalid)?;
        let bytes = layout.encode(record)?;
        let _lock = root.lock()?;
        self.current()?;
        layout.preserve_damaged(&dir, record)?;
        let temp = dir.join(format!(".layout-{}", record::new_id()?));
        write_new(&temp, &bytes)?;
        storage::sync_dir(&dir)?;
        self.current()?;
        let (stamp, read) = Stamp::inspect(&temp);
        if read.as_deref() != Some(bytes.as_slice()) {
            return Err(changed_layout());
        }
        let target = path(&dir, record);
        if !matches!(layout.stamp, Stamp::Missing) && !writable(&target) {
            return Err(unavailable());
        }
        #[cfg(test)]
        storage::fault("before_layout")?;
        fs::rename(temp, target).map_err(|_| failure())?;
        self.warning = storage::published(&dir, "after_layout")
            .map(|_| "布局已保存，但目录同步失败。请核对布局并检查磁盘。");
        self.layout
            .as_mut()
            .expect("layout validated above")
            .accept(stamp);
        Ok(())
    }
}
