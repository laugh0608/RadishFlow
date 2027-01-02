//! Only the native picker can supply a path. Guard against replacement between
//! operations, as for local saves. Other programs must not race the final rename.
use super::*;
use crate::pr76_workbench::DeliveryView;
use std::io::{ErrorKind, Read, Write};

const EXT: &str = ".rfcase.json";

pub(in crate::pr76_workbench) fn access() -> Diagnostic {
    Diagnostic::new(
        "studio.delivery.access",
        "无法访问交付文件。请选择案例库外的普通文件，检查链接、权限与可用空间。",
    )
}

fn changed_target() -> Diagnostic {
    Diagnostic::new(
        "studio.delivery.changed",
        "文件、目录或暂存内容已变化。请重新选择并核对。",
    )
}

// Only allow system aliases at the root of temporary paths on macOS.
fn parent(path: &Path) -> Result<PathBuf, Diagnostic> {
    let dir = path
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or_else(access)?;
    if path
        .components()
        .any(|p| matches!(p, std::path::Component::ParentDir))
    {
        return Err(access());
    }
    for p in dir.ancestors() {
        if cfg!(target_os = "macos") && (p == Path::new("/var") || p == Path::new("/tmp")) {
            continue;
        }
        identity(p, true).ok_or_else(access)?;
    }
    dir.canonicalize().map_err(|_| access())
}

fn read_file(path: &Path) -> Result<(FileId, Vec<u8>), Diagnostic> {
    let id = identity(path, false).ok_or_else(access)?;
    let file = fs::File::open(path).map_err(|_| access())?;
    if metadata_id(&file.metadata().map_err(|_| access())?, false) != Some(id) {
        return Err(changed_target());
    }
    let mut bytes = Vec::new();
    file.take(format::MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| access())?;
    if bytes.len() > format::MAX_FILE_BYTES {
        return Err(Diagnostic::new(
            "studio.delivery.size",
            "文件超过 8 MiB 限制，请选择其他文件。",
        ));
    }
    if identity(path, false) != Some(id) {
        return Err(changed_target());
    }
    Ok((id, bytes))
}

// Hold the original file open across the two reviews so an unlinked inode
// cannot be recycled into a different file with the same path and contents.
pub(in crate::pr76_workbench) struct Original {
    path: PathBuf,
    directory: FileId,
    file: fs::File,
    digest: String,
}

impl Original {
    pub(in crate::pr76_workbench) fn inspect(
        path: &Path,
        software: &str,
    ) -> Result<(Self, DeliveryReport), Diagnostic> {
        let directory = identity(&parent(path)?, true).ok_or_else(access)?;
        let (id, bytes) = read_file(path)?;
        let file = fs::File::open(path).map_err(|_| access())?;
        if metadata_id(&file.metadata().map_err(|_| access())?, false) != Some(id) {
            return Err(changed_target());
        }
        let report = format::inspect(&bytes, software)?;
        let original = Self {
            path: path.to_owned(),
            directory,
            file,
            digest: report.file_sha256.clone(),
        };
        original.read()?;
        Ok((original, report))
    }

    pub(super) fn read(&self) -> Result<Vec<u8>, Diagnostic> {
        if identity(&parent(&self.path)?, true) != Some(self.directory) {
            return Err(changed_target());
        }
        let (id, bytes) = read_file(&self.path)?;
        if metadata_id(&self.file.metadata().map_err(|_| access())?, false) != Some(id)
            || sha256_hex(&bytes) != self.digest
        {
            return Err(changed_target());
        }
        Ok(bytes)
    }
}

fn filename_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl Selection {
    pub(in crate::pr76_workbench) fn suggestion(&self, name: &str, disclose: bool) -> String {
        let direct = format!("{name}_V{}{EXT}", self.version.number);
        if disclose && filename_ok(&direct) {
            direct
        } else {
            format!("RadishFlow{EXT}")
        }
    }
}

struct Target {
    dir: PathBuf,
    id: FileId,
    name: String,
    prior: Option<(FileId, String)>,
}

impl Target {
    fn new(path: &Path, library: &Library, protected: &Path) -> Result<Self, Diagnostic> {
        let dir = parent(path)?;
        let base = library.root.path.parent().ok_or_else(access)?;
        for root in [base, protected] {
            let root = root.canonicalize().map_err(|_| access())?;
            let protected_id = identity(&root, true).ok_or_else(access)?;
            if dir.starts_with(&root)
                || dir
                    .ancestors()
                    .any(|p| identity(p, true) == Some(protected_id))
            {
                return Err(access());
            }
        }
        let mut name = path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| filename_ok(s))
            .ok_or_else(access)?
            .to_owned();
        if !name.to_ascii_lowercase().ends_with(EXT) {
            if name.to_ascii_lowercase().ends_with(".json") {
                name.truncate(name.len() - 5);
            }
            name.push_str(EXT);
        }
        if !filename_ok(&name) {
            return Err(access());
        }
        let id = identity(&dir, true).ok_or_else(access)?;
        let prior = Self::generation(&dir.join(&name))?;
        Ok(Self {
            dir,
            id,
            name,
            prior,
        })
    }

    fn generation(path: &Path) -> Result<Option<(FileId, String)>, Diagnostic> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Ok(m) if m.is_file() && !m.permissions().readonly() => {
                let (id, bytes) = read_file(path)?;
                Ok(Some((id, sha256_hex(&bytes))))
            }
            _ => Err(access()),
        }
    }

    fn same_dir(&self) -> bool {
        identity(&self.dir, true) == Some(self.id)
            && self.dir.canonicalize().is_ok_and(|p| p == self.dir)
    }

    fn check(&self) -> Result<PathBuf, Diagnostic> {
        let path = self.dir.join(&self.name);
        if !self.same_dir() || self.prior != Self::generation(&path)? {
            return Err(changed_target());
        }
        Ok(path)
    }
}

pub(in crate::pr76_workbench) struct Plan {
    pub(in crate::pr76_workbench) view: Box<DeliveryView>,
    library: Library,
    selection: Selection,
    target: Target,
    bytes: Vec<u8>,
}

impl Plan {
    pub(in crate::pr76_workbench) fn new(
        library: Library,
        selection: Selection,
        disclose: bool,
        path: &Path,
        protected: &Path,
    ) -> Result<Self, Diagnostic> {
        let (read, body) = selection.read(&library)?;
        let target = Target::new(path, &library, protected)?;
        let (bytes, report) = format::encode(
            &read.entry,
            &selection.version,
            read.record.template_requirements()?,
            &body,
            &library.software,
            disclose,
        )?;
        let view = Box::new(DeliveryView::Destination {
            number: selection.version.number,
            confirmation_id: token(),
            file_name: target.name.clone(),
            overwrite: target.prior.is_some(),
            report: Box::new(report),
        });
        Ok(Self {
            view,
            library,
            selection,
            target,
            bytes,
        })
    }

    pub(in crate::pr76_workbench) fn matches(&self, id: &str) -> bool {
        matches!(&*self.view, DeliveryView::Destination { confirmation_id, .. } if confirmation_id == id)
    }

    pub(in crate::pr76_workbench) fn stage(self: Box<Self>) -> Result<Box<Staged>, Diagnostic> {
        let source_lock = self.library.root.lock()?;
        self.selection.read(&self.library)?;
        let dir = DirectoryLock::acquire(&self.target.dir).map_err(|error| match error {
            fs::TryLockError::WouldBlock => {
                Diagnostic::new("studio.delivery.locked", "交付目录正在写入，请稍后重试。")
            }
            fs::TryLockError::Error(_) => access(),
        })?;
        self.target.check()?;
        let path = self
            .target
            .dir
            .join(format!(".rfcase-{}.tmp", record::new_id()?));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(|_| access())?;
        let id = metadata_id(&file.metadata().map_err(|_| access())?, false).ok_or_else(access)?;
        let staged = Box::new(Staged {
            plan: self,
            path,
            id,
            published: false,
            _source: source_lock,
            _dir: dir,
        });
        let (first, last) = staged.plan.bytes.split_at(staged.plan.bytes.len() / 2);
        file.write_all(first).map_err(|_| access())?;
        #[cfg(test)]
        storage::fault("export_partial")?;
        file.write_all(last)
            .and_then(|()| file.sync_all())
            .map_err(|_| access())?;
        drop(file);
        let bytes = staged.verify()?;
        let verified = format::inspect(&bytes, &staged.plan.library.software)?;
        if !matches!(&*staged.plan.view, DeliveryView::Destination { report, .. } if **report == verified)
        {
            return Err(changed_target());
        }
        Ok(staged)
    }
}

pub(in crate::pr76_workbench) struct Staged {
    plan: Box<Plan>,
    path: PathBuf,
    id: FileId,
    published: bool,
    _source: DirectoryLock,
    _dir: DirectoryLock,
}

impl Staged {
    fn verify(&self) -> Result<Vec<u8>, Diagnostic> {
        let (id, bytes) = read_file(&self.path)?;
        if id != self.id || bytes != self.plan.bytes {
            return Err(changed_target());
        }
        Ok(bytes)
    }

    pub(in crate::pr76_workbench) fn publish(mut self) -> Result<DeliveryView, Diagnostic> {
        self.plan.selection.read(&self.plan.library)?;
        self.verify()?;
        let target = &self.plan.target;
        let destination = target.check()?;
        #[cfg(test)]
        storage::fault("before_export")?;
        fs::rename(&self.path, destination).map_err(|_| access())?;
        self.published = true;
        let warning = storage::published(&target.dir, "after_export")
            .map(|_| "交付件已发布，但目录同步失败。请保留备份并核对导出文件。".to_owned());
        Ok(DeliveryView::Exported {
            file_name: target.name.clone(),
            warning,
        })
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.published
            && self.plan.target.same_dir()
            && identity(&self.path, false) == Some(self.id)
            && fs::remove_file(&self.path).is_err()
        {
            eprintln!("[radishflow-studio] could not remove unpublished export");
        }
    }
}
