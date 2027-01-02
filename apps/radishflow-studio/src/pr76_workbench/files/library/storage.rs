//! A single publisher per application library. On-disk changes are checked
//! between operations; this directory is not shared with hostile writers.
use super::*;
use std::io::Write;

pub(super) fn mkdir(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

pub(super) fn checked_read(path: &Path) -> Result<Vec<u8>, Diagnostic> {
    let id = identity(path, false).ok_or_else(invalid)?;
    let data = saved::read(path).map_err(|_| invalid())?;
    if identity(path, false) != Some(id) {
        return Err(conflict());
    }
    Ok(data)
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Diagnostic> {
    let original = bytes;
    let mut file = fs::File::create_new(path).map_err(|_| failure())?;
    #[cfg(test)]
    let bytes = {
        let (start, rest) = bytes.split_at(bytes.len() / 2);
        file.write_all(start).map_err(|_| failure())?;
        let name = path.file_name().unwrap().to_str().unwrap();
        let backup = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with(".backup-"));
        fault(match name {
            _ if backup => "backup_partial",
            V0 => "v0_partial",
            INDEX => "index_partial",
            n if n.starts_with(".body-") => "body_partial",
            n if n.starts_with(".layout-") => "layout_partial",
            _ => "next_partial",
        })?;
        rest
    };
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| failure())?;
    if checked_read(path)? != original {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn store_body(target: &Path, bytes: &[u8]) -> Result<(), Diagnostic> {
    // A dangling symlink is an existing entry too. Never replace it.
    if target
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        let scratch = target.with_file_name(format!(".body-{}", record::new_id()?));
        write_new(&scratch, bytes)?;
        fs::rename(scratch, target).map_err(|_| failure())?;
        #[cfg(test)]
        fault("body_ready")?;
    }
    if checked_read(target)? != bytes {
        return Err(conflict());
    }
    Ok(())
}

// A process exit here deliberately bypasses all Drop guards. The hook is
// compiled only into the unit test binary, never into the desktop host.
#[cfg(test)]
pub(super) fn fault(point: &str) -> Result<(), Diagnostic> {
    if let Ok(injection) = std::env::var("RF_CASE_FAULT") {
        if injection == format!("exit:{point}") {
            std::process::exit(86);
        }
        if injection == format!("fail:{point}") {
            return Err(failure());
        }
    }
    Ok(())
}

pub(super) fn sync_dir(path: &Path) -> Result<(), Diagnostic> {
    fs::File::open(path)
        .and_then(|dir| dir.sync_all())
        .map_err(|_| failure())
}

// After rename the new generation is already visible. A failed directory
// sync must never revert the session or invite a second publication.
pub(super) fn published(path: &Path, _point: &str) -> Option<&'static str> {
    #[cfg(test)]
    let result = fault(_point).and_then(|_| sync_dir(path));
    #[cfg(not(test))]
    let result = sync_dir(path);
    result
        .err()
        .map(|_| "案例已发布，但目录同步失败。请保留备份并检查磁盘，再核对案例版本。")
}

// A fork may keep a duplicate descriptor alive until exec. Closing our
// descriptor alone need not release the lock. Keep the guard in the owner
// through publication and its Drop cleanup, even on an early return.
#[must_use]
pub(super) struct DirectoryLock(fs::File);

impl DirectoryLock {
    pub(super) fn acquire(path: &Path) -> Result<Self, fs::TryLockError> {
        let file = fs::File::open(path).map_err(fs::TryLockError::Error)?;
        file.try_lock()?;
        Ok(Self(file))
    }
}

impl Drop for DirectoryLock {
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            // A rename may already be committed. Never invite a repeat write.
            eprintln!("[radishflow-studio] directory unlock failed: {error}");
        }
    }
}

fn lock_error(error: fs::TryLockError) -> Diagnostic {
    match error {
        fs::TryLockError::WouldBlock => {
            Diagnostic::new("studio.case.locked", "案例库正在写入，请稍后重试。")
        }
        fs::TryLockError::Error(_) => failure(),
    }
}

#[derive(Clone)]
pub(super) struct Root {
    pub(super) path: PathBuf,
    directory: FileId,
}

impl Root {
    pub(super) fn grant(base: &Path) -> Result<Self, Diagnostic> {
        let path = base.join("cases");
        if let Err(error) = mkdir(&path)
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(failure());
        }
        let root = Self {
            directory: identity(&path, true).ok_or_else(failure)?,
            path,
        };
        root.check()?;
        Ok(root)
    }

    pub(super) fn check(&self) -> Result<(), Diagnostic> {
        if identity(&self.path, true) != Some(self.directory)
            || self.path.canonicalize().map_err(|_| failure())? != self.path
        {
            return Err(failure());
        }
        Ok(())
    }

    pub(super) fn lock(&self) -> Result<DirectoryLock, Diagnostic> {
        self.check()?;
        let lock = DirectoryLock::acquire(&self.path).map_err(lock_error)?;
        self.check()?;
        Ok(lock)
    }

    pub(super) fn ids(&self) -> Result<Vec<String>, Diagnostic> {
        self.check()?;
        let mut ids = vec![];
        for item in fs::read_dir(&self.path).map_err(|_| failure())? {
            let name = item.map_err(|_| failure())?.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_prefix("case-"))
                .filter(|id| record::valid_id(id))
            {
                ids.push(id.into());
            }
        }
        Ok(ids)
    }

    pub(super) fn case(&self, id: &str) -> PathBuf {
        self.path.join(format!("case-{id}"))
    }
}

pub(super) struct Pending {
    pub(super) path: PathBuf,
    directory: FileId,
    _lock: DirectoryLock,
    published: bool,
}

impl Pending {
    pub(super) fn new(root: &Root, id: &str, lock: DirectoryLock) -> Result<Self, Diagnostic> {
        let path = root.path.join(format!(".pending-{id}"));
        mkdir(&path).map_err(|_| failure())?;
        let directory = identity(&path, true).ok_or_else(failure)?;
        Ok(Self {
            path,
            directory,
            _lock: lock,
            published: false,
        })
    }

    pub(super) fn publish(
        mut self,
        root: &Root,
        id: &str,
    ) -> Result<Option<&'static str>, Diagnostic> {
        root.check()?;
        let target = root.case(id);
        if identity(&self.path, true) != Some(self.directory)
            || !target
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(conflict());
        }
        if !super::recovery::pending_contents(&self.path) {
            return Err(conflict());
        }
        sync_dir(&self.path)?;
        #[cfg(test)]
        fault("before_case")?;
        fs::rename(&self.path, target).map_err(|_| failure())?;
        self.published = true;
        Ok(published(&root.path, "after_case"))
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.published || identity(&self.path, true) != Some(self.directory) {
            return;
        }
        if !super::recovery::pending_contents(&self.path) {
            eprintln!("pending case contents changed; cleanup deferred");
            return;
        }
        for file in [INDEX, V0] {
            if let Err(error) = fs::remove_file(self.path.join(file))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!("pending case file cleanup failed: {}", error.kind());
            }
        }
        if let Err(error) = fs::remove_dir(&self.path) {
            eprintln!("pending case directory cleanup failed: {}", error.kind());
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn release_is_independent_of_a_still_open_duplicate() {
        let temp = PropertyPackageCacheRoot::temporary("lock-duplicate").unwrap();
        let root = Root::grant(&temp.path().canonicalize().unwrap()).unwrap();
        let lock = root.lock().unwrap();
        // Deterministic equivalent of a descriptor inherited before exec.
        let inherited = lock.0.try_clone().unwrap();
        assert_eq!(root.lock().err().unwrap().code, "studio.case.locked");
        drop(lock);
        let next = root.lock().unwrap();
        assert!(matches!(
            inherited.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        drop(inherited);
        assert_eq!(root.lock().err().unwrap().code, "studio.case.locked");
        drop(next);
        drop(root.lock().unwrap());
        let missing = DirectoryLock::acquire(&root.path.join("missing"))
            .err()
            .unwrap();
        assert_eq!(lock_error(missing).code, "studio.case.storage");
    }

    #[test]
    fn list_and_create_while_unrelated_children_start() {
        let temp = PropertyPackageCacheRoot::temporary("lock-spawn").unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let library = Library::grant(&dir, "test").unwrap();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                for _ in 0..8 {
                    let child = std::process::Command::new(std::env::current_exe().unwrap())
                        .args(["--list", "--exact", "unrelated"])
                        .current_dir(&dir)
                        .env("TMPDIR", &dir)
                        .output()
                        .unwrap();
                    assert!(child.status.success());
                }
            });
            barrier.wait();
            for _ in 0..32 {
                let list = library.list().unwrap();
                assert!(list.entries.is_empty() && list.recovery.is_none());
                let pending = library.clone().create_blank("临时").unwrap();
                assert_eq!(
                    library.root.lock().err().unwrap().code,
                    "studio.case.locked"
                );
                drop(pending);
            }
            assert_eq!(fs::read_dir(&library.root.path).unwrap().count(), 0);
        });
    }
}
