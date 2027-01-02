//! The first save that declares a package or a model version must leave a self-contained copy
//! of the previous inputs. The archive never acts as a publication record.
use super::*;

fn originals(dir: &Path, record: &Record) -> BTreeSet<PathBuf> {
    BTreeSet::from([
        dir.join(INDEX),
        dir.join(V0),
        record.target(dir),
        layout::path(dir, record),
    ])
}

pub(super) fn file_name(path: &Path, dir: &Path, record: &Record) -> bool {
    matches!(record.schema_version, 5 | 6)
        && path
            .file_name()
            .is_some_and(|name| originals(dir, record).contains(&dir.join(name)))
}

impl Managed {
    pub(super) fn preserve_model(&self, dir: &Path, original: &Record) -> Result<(), Diagnostic> {
        let position = layout::path(dir, original);
        let mut files = Vec::new();
        let mut key = String::new();
        for path in originals(dir, original) {
            if path == position
                && path
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                continue;
            }
            let bytes = checked_read(&path)?;
            let digest = sha256_hex(&bytes);
            if path == dir.join(INDEX) && self.entry.preview_id.as_ref() != Some(&digest)
                || path == original.target(dir) && digest != original.working.sha256
            {
                return Err(conflict());
            }
            key.push_str(&digest);
            files.push((path.file_name().ok_or_else(invalid)?.to_owned(), bytes));
        }
        let archive = dir.join(format!(
            "v{}-{}",
            original.schema_version,
            sha256_hex(key.as_bytes())
        ));
        if archive
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            let staging = dir.join(format!(".backup-{}", record::new_id()?));
            create_workbench_dir(&staging).map_err(|_| failure())?;
            for (name, bytes) in &files {
                write_new(&staging.join(name), bytes)?;
            }
            storage::sync_dir(&staging)?;
            self.current()?;
            if !archive
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err(conflict());
            }
            fs::rename(&staging, &archive).map_err(|_| failure())?;
            #[cfg(test)]
            storage::fault("backup_ready")?;
        }
        // A previous interrupted attempt can be reused only byte-for-byte.
        let stamp = identity(&archive, true).ok_or_else(conflict)?;
        for (name, bytes) in files {
            if checked_read(&archive.join(&name))? != bytes
                || checked_read(&dir.join(name))? != bytes
            {
                return Err(conflict());
            }
        }
        if identity(&archive, true) != Some(stamp) {
            return Err(conflict());
        }
        storage::sync_dir(dir)
    }
}
