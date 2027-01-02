//! The only recovery authority is a published case with a verified manifest.
//! Never complete a rename on behalf of an interrupted writer. Keep uncertain
//! bytes where they are, and quarantine known leftovers without overwriting.
use super::*;

fn writable(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| !m.permissions().readonly())
}

fn ordinary_file(path: &Path) -> bool {
    identity(path, false).is_some()
        && writable(path)
        && path
            .symlink_metadata()
            .is_ok_and(|m| m.len() <= saved::MAX_BYTES)
}

// A crash can leave the directory empty or either file only partly written.
// Never descend into subdirectories, follow links, or remove extra entries.
pub(super) fn pending_contents(path: &Path) -> bool {
    identity(path, true).is_some()
        && writable(path)
        && fs::read_dir(path).is_ok_and(|mut entries| {
            entries.all(|item| {
                item.is_ok_and(|entry| {
                    matches!(entry.file_name().to_str(), Some(INDEX | V0))
                        && ordinary_file(&entry.path())
                })
            })
        })
}

fn named(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(record::valid_id)
}

fn candidates(dir: &Path, pending: bool, authoring: bool) -> Result<Vec<PathBuf>, Diagnostic> {
    let mut paths = vec![];
    for item in fs::read_dir(dir).map_err(|_| failure())? {
        let item = item.map_err(|_| failure())?;
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        let matches = if pending {
            named(name, ".pending-")
        } else {
            named(name, ".body-")
                || named(name, ".next-")
                || (authoring
                    && (named(name, ".layout-")
                        || named(name, ".backup-")
                        || layout::frozen_name(name)
                        || layout::candidate(name)))
                || name
                    .strip_prefix("work-")
                    .and_then(|s| s.strip_suffix(".rfproj.json"))
                    .is_some_and(|s| s.len() == 64 && record::hex(s))
        };
        if matches {
            paths.push(item.path());
        }
    }
    // Verify orphaned layouts before isolating the bodies that prove ownership.
    if authoring {
        paths.sort();
    }
    Ok(paths)
}

pub(super) struct Scan<'a> {
    library: &'a Library,
    _lock: DirectoryLock,
    moved: usize,
    issues: usize,
}

impl<'a> Scan<'a> {
    pub(super) fn new(library: &'a Library, lock: DirectoryLock) -> Self {
        let mut scan = Self {
            library,
            _lock: lock,
            moved: 0,
            issues: 0,
        };
        scan.inspect(&library.root.path, None);
        scan
    }

    pub(super) fn case(&mut self, read: &Reviewed) {
        self.inspect(&self.library.root.case(&read.record.case_id), Some(read));
    }

    fn inspect(&mut self, dir: &Path, read: Option<&Reviewed>) {
        let authoring = read.is_some_and(|r| r.entry.authoring);
        let Ok(paths) = candidates(dir, read.is_none(), authoring) else {
            self.issues += 1;
            return;
        };
        let mut destination = None;
        let mut retained: std::collections::HashSet<_> = read
            .into_iter()
            .flat_map(|r| r.record.referenced_bodies(dir))
            .collect();
        if let Some(read) = read.filter(|r| r.entry.authoring) {
            retained.insert(layout::path(dir, &read.record));
            retained.extend(read.record.frozen_layouts(dir));
        }
        for path in paths {
            if retained.contains(&path) {
                continue;
            }
            if self.isolate(dir, &path, read, &mut destination).is_err() {
                self.issues += 1;
            }
        }
    }

    fn isolate(
        &mut self,
        dir: &Path,
        path: &Path,
        read: Option<&Reviewed>,
        destination: &mut Option<PathBuf>,
    ) -> Result<(), Diagnostic> {
        let root = &self.library.root;
        root.check()?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        let backup = read.is_some() && named(name, ".backup-");
        let directory = read.is_none() || backup;
        let source = identity(path, directory).ok_or_else(invalid)?;
        if let Some(read) = read {
            let known = if backup {
                writable(path)
                    && fs::read_dir(path).is_ok_and(|mut children| {
                        children.all(|item| {
                            item.is_ok_and(|item| {
                                upgrade::file_name(&item.path(), dir, &read.record)
                                    && ordinary_file(&item.path())
                            })
                        })
                    })
            } else {
                ordinary_file(path)
            };
            if identity(dir, true) != Some(read.directory) || !known {
                return Err(invalid());
            }
            if layout::frozen_name(name) {
                layout::orphan_frozen(dir, path, &read.record)?;
            }
            if name.starts_with("layout-") {
                layout::orphan(dir, path, &read.record)?;
            }
            if name.starts_with("work-") {
                let bytes = checked_read(path)?;
                if read.record.body_path(dir, &sha256_hex(&bytes)) != path {
                    return Err(invalid());
                }
                if let Some(id) = &read.record.document_id {
                    // The leftover may belong to either side of an interrupted
                    // v5 → v6 save, or to an earlier component selection.
                    authoring::check(&bytes, id, false)?;
                } else {
                    read.record.check_inputs(&bytes, &self.library.software)?;
                }
            }
            if !read.record.writable(dir)
                || Some(sha256_hex(&checked_read(&dir.join(INDEX))?)) != read.entry.preview_id
            {
                return Err(conflict());
            }
        } else if !pending_contents(path) {
            return Err(invalid());
        }
        self.move_entry(dir, path, source, directory, destination)
    }

    fn move_entry(
        &mut self,
        dir: &Path,
        path: &Path,
        source: FileId,
        directory: bool,
        destination: &mut Option<PathBuf>,
    ) -> Result<(), Diagnostic> {
        let root = &self.library.root;
        let archive = root.path.join(".recovery");
        if !writable(&root.path) {
            return Err(failure());
        }
        if destination.is_none() {
            if let Err(err) = create_workbench_dir(&archive)
                && err.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(failure());
            }
            if identity(&archive, true).is_none() || !writable(&archive) {
                return Err(failure());
            }
            let label = dir
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(invalid)?;
            let batch = archive.join(format!("{label}-{}", record::new_id()?));
            create_workbench_dir(&batch).map_err(|_| failure())?;
            *destination = Some(batch);
        }
        let batch = destination.as_ref().ok_or_else(failure)?;
        let target = batch.join(path.file_name().ok_or_else(invalid)?);
        if identity(&archive, true).is_none()
            || identity(batch, true).is_none()
            || identity(path, directory) != Some(source)
            || !target
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(conflict());
        }
        fs::rename(path, target).map_err(|_| failure())?;
        #[cfg(test)]
        storage::fault("after_isolate")?;
        self.moved += 1;
        storage::sync_dir(batch)?;
        storage::sync_dir(&archive)?;
        storage::sync_dir(dir)?;
        storage::sync_dir(&root.path)
    }

    pub(super) fn report(self) -> Option<String> {
        let mut message = String::new();
        if self.moved > 0 {
            message.push_str(&format!(
                "已将 {} 项写入残留隔离到案例库的 .recovery 目录，仅打开正式保存的内容。",
                self.moved
            ));
        }
        if self.issues > 0 {
            message.push_str("部分残留无法安全隔离或同步。请保留备份，检查磁盘与目录权限后刷新。");
        }
        (!message.is_empty()).then_some(message)
    }
}
