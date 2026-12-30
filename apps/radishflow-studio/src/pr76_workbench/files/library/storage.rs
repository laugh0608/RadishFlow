//! A single publisher per application library. On-disk changes are checked
//! between operations; this directory is not shared with hostile writers.
use super::*;
use std::io::Write;

fn mkdir(path: &Path) -> std::io::Result<()> {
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
    let mut file = fs::File::create_new(path).map_err(|_| failure())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| failure())?;
    if checked_read(path)? != bytes {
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
    }
    if checked_read(target)? != bytes {
        return Err(conflict());
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct Root {
    path: PathBuf,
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

    pub(super) fn lock(&self) -> Result<fs::File, Diagnostic> {
        self.check()?;
        let file = fs::File::open(&self.path).map_err(|_| failure())?;
        file.try_lock().map_err(|_| {
            Diagnostic::new(
                "studio.case.locked",
                "案例库正在写入或无法锁定，请稍后重试。",
            )
        })?;
        self.check()?;
        Ok(file)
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
    _lock: fs::File,
    published: bool,
}

impl Pending {
    pub(super) fn new(root: &Root, id: &str, lock: fs::File) -> Result<Self, Diagnostic> {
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

    pub(super) fn publish(mut self, root: &Root, id: &str) -> Result<(), Diagnostic> {
        root.check()?;
        let target = root.case(id);
        if identity(&self.path, true) != Some(self.directory)
            || !target
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(conflict());
        }
        fs::rename(&self.path, target).map_err(|_| failure())?;
        self.published = true;
        Ok(())
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.published || identity(&self.path, true) != Some(self.directory) {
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
