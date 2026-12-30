//! Private local library. Only case IDs issued by a completed list operation
//! can be opened. The project reader and the solver never parse this envelope.
mod compatibility;
mod record;
mod storage;

use super::*;
use crate::{
    PropertyPackageCacheRoot,
    pr76_workbench::{CaseCheck, CaseEntry, CheckStatus, token},
};
use record::Record;
use rf_store::sha256_hex;
use storage::{Pending, Root, checked_read, write_new};

const INDEX: &str = "case.json";
const V0: &str = "v0.rfproj.json";
const PACKAGE_MANIFEST: &[u8] =
    include_bytes!("../../../../../examples/automation/pr76-v17-synthetic/full-manifest.json");
const PACKAGE_PAYLOAD: &[u8] =
    include_bytes!("../../../../../examples/automation/pr76-v17-synthetic/full-payload.json");

fn failure() -> Diagnostic {
    Diagnostic::new(
        "studio.case.storage",
        "无法读写本机案例库，请检查目录权限和可用空间。",
    )
}

fn conflict() -> Diagnostic {
    Diagnostic::new(
        "studio.case.changed",
        "案例已被移除、替换或修改。请刷新列表后重新核对。",
    )
}

fn invalid() -> Diagnostic {
    Diagnostic::new(
        "studio.case.invalid",
        "案例身份、格式或内容摘要不符，请从可信副本恢复。",
    )
}

fn valid_name(name: &str) -> bool {
    name.trim() == name
        && (1..=60).contains(&name.chars().count())
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

#[derive(Clone)]
pub(in crate::pr76_workbench) struct Library {
    root: Root,
    pub(in crate::pr76_workbench) software: String,
}

// Each opened project gets a private copy of the built-in resources. A
// confirmed package can keep using its paths across working-copy saves.
#[derive(Clone)]
pub(in crate::pr76_workbench) struct Managed {
    pub(in crate::pr76_workbench) entry: CaseEntry,
    library: Library,
    _lease: PropertyPackageCacheRoot,
    directory: FileId,
}

pub(in crate::pr76_workbench) struct Prepared {
    pub(in crate::pr76_workbench) managed: Managed,
    pub(in crate::pr76_workbench) app: Box<AppState>,
    pub(in crate::pr76_workbench) copy: SampleCopy,
    pending: Option<Pending>,
}

struct Reviewed {
    record: Record,
    entry: CaseEntry,
    bytes: Vec<u8>,
    directory: FileId,
}

fn stage(bytes: &[u8]) -> Result<(PropertyPackageCacheRoot, SampleCopy, AppState), Diagnostic> {
    let lease = PropertyPackageCacheRoot::temporary("pr76-case").map_err(|_| failure())?;
    let path = lease.path();
    for (name, data) in [
        (PROJECT, bytes),
        (MANIFEST, PACKAGE_MANIFEST),
        (PAYLOAD, PACKAGE_PAYLOAD),
    ] {
        fs::File::create_new(path.join(name))
            .and_then(|mut f| std::io::Write::write_all(&mut f, data))
            .map_err(|_| failure())?;
    }
    let (copy, app) = SampleCopy::open_exact(path, &sha256_hex(bytes))?;
    copy.package(Files {
        manifest: path.join(MANIFEST),
        payload: path.join(PAYLOAD),
    })?;
    Ok((lease, copy, app))
}

impl Library {
    pub(in crate::pr76_workbench) fn grant(
        base: &Path,
        software: &str,
    ) -> Result<Self, Diagnostic> {
        if !record::version_ok(software) {
            return Err(invalid());
        }
        Ok(Self {
            root: Root::grant(base)?,
            software: software.into(),
        })
    }

    fn review(&self, path: &Path, id: &str) -> Result<Reviewed, Diagnostic> {
        self.root.check()?;
        let directory = identity(path, true).ok_or_else(invalid)?;
        let raw = checked_read(&path.join(INDEX))?;
        let record = Record::decode(&raw, id)?;
        let initial = checked_read(&path.join(V0))?;
        if initial != saved::INITIAL || sha256_hex(&initial) != PROJECT_SHA256 {
            return Err(invalid());
        }
        let bytes = if record.working.sha256 == PROJECT_SHA256 {
            initial
        } else {
            checked_read(&record.target(path))?
        };
        if sha256_hex(&bytes) != record.working.sha256 || identity(path, true) != Some(directory) {
            return Err(invalid());
        }
        let mut entry = record.entry(&bytes, &self.software, sha256_hex(&raw));
        // rename(2) can replace a read-only file in a writable directory.
        // Preserve the explicit protection on both manifest and working file.
        let writable = |p: &Path| {
            p.symlink_metadata()
                .is_ok_and(|m| !m.permissions().readonly())
        };
        if !writable(path)
            || !writable(&path.join(INDEX))
            || (record.working.sha256 != PROJECT_SHA256 && !writable(&record.target(path)))
        {
            entry.preview_id = None;
            entry.checks.push(CaseCheck {
                label: "编辑权限".into(),
                status: CheckStatus::Blocked,
                detail: "案例目录、清单或工作副本只读。请核对写入权限后刷新。".into(),
            });
        }
        Ok(Reviewed {
            record,
            entry,
            bytes,
            directory,
        })
    }

    pub(in crate::pr76_workbench) fn list(&self) -> Result<Vec<CaseEntry>, Diagnostic> {
        let mut entries = Vec::new();
        // Check actual embedded resources once per list. Opening stages and
        // checks the selected project's own files again before granting edits.
        let bundled = stage(saved::INITIAL).is_ok();
        for id in self.root.ids()? {
            let entry = match self.review(&self.root.case(&id), &id) {
                Ok(mut read) => {
                    read.entry.bundle_check(bundled);
                    read.entry
                }
                Err(error) => CaseEntry::unreadable(id, error),
            };
            entries.push(entry);
        }
        entries.sort_by(|a, b| {
            b.saved_at_ms
                .cmp(&a.saved_at_ms)
                .then(a.case_id.cmp(&b.case_id))
        });
        Ok(entries)
    }

    pub(in crate::pr76_workbench) fn create(self, name: &str) -> Result<Prepared, Diagnostic> {
        let name = name.trim();
        if !valid_name(name) {
            return Err(Diagnostic::new(
                "studio.case.name",
                "请输入 1 至 60 个字符的名称，不能包含斜线或控制字符。",
            ));
        }
        let lock = self.root.lock()?;
        for id in self.root.ids()? {
            let path = self.root.case(&id);
            if identity(&path, true).is_some()
                && let Ok(raw) = checked_read(&path.join(INDEX))
                && let Ok(record) = Record::decode(&raw, &id)
                && record.name.to_lowercase() == name.to_lowercase()
            {
                return Err(Diagnostic::new(
                    "studio.case.duplicate",
                    "案例名称已存在，请换一个名称。",
                ));
            }
        }
        let record = Record::new(name, &self.software)?;
        let pending = Pending::new(&self.root, &record.case_id, lock)?;
        write_new(&pending.path.join(V0), saved::INITIAL)?;
        write_new(&pending.path.join(INDEX), &record.encode()?)?;
        let read = self.review(&pending.path, &record.case_id)?;
        self.prepare(read, Some(pending))
    }

    pub(in crate::pr76_workbench) fn open(
        self,
        id: &str,
        preview: &str,
    ) -> Result<Prepared, Diagnostic> {
        if !record::valid_id(id) {
            return Err(invalid());
        }
        let read = self.review(&self.root.case(id), id)?;
        if read.entry.preview_id.as_deref() != Some(preview) {
            return Err(conflict());
        }
        self.prepare(read, None)
    }

    fn prepare(self, mut read: Reviewed, pending: Option<Pending>) -> Result<Prepared, Diagnostic> {
        if read.entry.preview_id.is_none() {
            return Err(invalid());
        }
        let (lease, copy, mut app) = stage(&read.bytes)?;
        read.entry.bundle_check(true);
        app.workspace.document_path =
            Some(read.record.target(&self.root.case(&read.entry.case_id)));
        Ok(Prepared {
            copy,
            app: Box::new(app),
            pending,
            managed: Managed {
                entry: read.entry,
                library: self,
                _lease: lease,
                directory: read.directory,
            },
        })
    }
}

impl Prepared {
    // The host accepts the issuing page's consent before publishing a V0.
    pub(in crate::pr76_workbench) fn activate(&mut self) -> Result<bool, Diagnostic> {
        if let Some(pending) = self.pending.take() {
            self.managed.verify(&pending.path)?;
            pending.publish(&self.managed.library.root, &self.managed.entry.case_id)?;
            Ok(false)
        } else {
            self.managed.current()?;
            Ok(true)
        }
    }
}

impl Managed {
    fn current(&self) -> Result<Reviewed, Diagnostic> {
        self.verify(&self.library.root.case(&self.entry.case_id))
    }

    fn verify(&self, directory: &Path) -> Result<Reviewed, Diagnostic> {
        let read = self
            .library
            .review(directory, &self.entry.case_id)
            .map_err(|_| conflict())?;
        if self.directory != read.directory || read.entry.preview_id != self.entry.preview_id {
            return Err(conflict());
        }
        Ok(read)
    }

    // Mutate only the worker's frozen app. On any error the caller keeps
    // the live dirty state and the previous authoritative manifest.
    pub(in crate::pr76_workbench) fn save(
        &mut self,
        app: &mut AppState,
        copy: &SampleCopy,
    ) -> Result<(), Diagnostic> {
        let root = &self.library.root;
        let dir = root.case(&self.entry.case_id);
        let mut record = self.current()?.record;
        if !copy
            .session
            .same_session(&app.workspace.flow_run_qualification())
            || app.workspace.document_path != Some(record.target(&dir))
            || app.workspace.last_saved_file_sha256.as_ref() != Some(&record.working.sha256)
        {
            return Err(conflict());
        }
        let output = PropertyPackageCacheRoot::temporary("pr76-save").map_err(|_| failure())?;
        let path = output.path().join(PROJECT);
        dispatch_document_lifecycle(
            app,
            StudioDocumentLifecycleCommand::SaveAs { path: path.clone() },
        )
        .map_err(|e| file_error(&e, "无法保存案例中的正式输入。"))?;
        let bytes = checked_read(&path)?;
        let digest = sha256_hex(&bytes);
        if app.workspace.last_saved_file_sha256.as_ref() != Some(&digest) {
            return Err(invalid());
        }
        let old = record.target(&dir);
        record.advance(digest, &self.library.software)?;
        let raw = record.encode()?;
        let mut entry = record.entry(&bytes, &self.library.software, sha256_hex(&raw));
        if entry.preview_id.is_none() {
            return Err(invalid());
        }
        copy.package(Files {
            manifest: copy.root.join(MANIFEST),
            payload: copy.root.join(PAYLOAD),
        })?;
        entry.bundle_check(true);

        let _lock = root.lock()?;
        self.current()?;
        let target = record.target(&dir);
        storage::store_body(&target, &bytes)?;
        let next = dir.join(format!(".next-{}", record::new_id()?));
        write_new(&next, &raw)?;
        self.current()?;
        fs::rename(next, dir.join(INDEX)).map_err(|_| failure())?;
        self.entry = entry;
        app.workspace.document_path = Some(target.clone());
        if old != target
            && old != dir.join(V0)
            && let Err(error) = fs::remove_file(old)
        {
            eprintln!("case working file cleanup failed: {}", error.kind());
        }
        Ok(())
    }
}
