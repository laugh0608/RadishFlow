//! Private local library. Only case IDs issued by a completed list operation
//! can be opened. The project reader and the solver never parse this envelope.
pub(in crate::pr76_workbench) mod authoring;
mod compatibility;
pub(in crate::pr76_workbench) mod export;
mod fork;
mod format;
pub(in crate::pr76_workbench) mod import;
pub(in crate::pr76_workbench) use fork::{ForkGrant, Selection};
pub use format::{DeliveryReport, DeliverySource, ExternalOrigin};
mod layout;
mod model;
use crate::pr76_workbench::{
    ModelComparison, ModelHistory, ModelInputs, ModelSummary, ModelVersion, VersionLayout,
};
pub(in crate::pr76_workbench) use layout::Layout;
use model::ModelArchive;
mod publish;
mod record;
mod recovery;
mod storage;
#[cfg(all(test, unix))]
mod tests;
mod upgrade;

use super::*;
use crate::{
    PropertyPackageCacheRoot,
    pr76_workbench::{
        BranchChoice, CaseCheck, CaseEntry, CaseOrigin, CaseVersion, CheckStatus, ForkPreview,
        GraphView, HistoryView, VersionInputs, token,
    },
};
use record::Record;
use rf_store::sha256_hex;
use std::collections::BTreeSet;
use storage::{DirectoryLock, Pending, Root, checked_read, write_new};

const INDEX: &str = "case.json";
const V0: &str = "v0.rfproj.json";
pub(super) const PACKAGE_MANIFEST: &[u8] =
    include_bytes!("../../../../../examples/automation/pr76-v17-synthetic/full-manifest.json");
pub(super) const PACKAGE_PAYLOAD: &[u8] =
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

// Authoring stages only the project. A persisted dependency grants no
// authority to use the package, which must be checked again by the host.
#[derive(Clone)]
pub(in crate::pr76_workbench) struct Managed {
    pub(in crate::pr76_workbench) schema_version: u32,
    pub(in crate::pr76_workbench) review_streams: BTreeSet<String>,
    pub(in crate::pr76_workbench) saved_review_streams: BTreeSet<String>,
    pub(in crate::pr76_workbench) warning: Option<&'static str>,
    pub(in crate::pr76_workbench) entry: CaseEntry,
    pub(in crate::pr76_workbench) history: Option<HistoryView>,
    model: Option<Arc<ModelArchive>>,
    pub(in crate::pr76_workbench) version_id: String,
    pub(in crate::pr76_workbench) comparison: Option<ModelComparison>,
    pub(in crate::pr76_workbench) layout: Option<Layout>,
    library: Library,
    _lease: PropertyPackageCacheRoot,
    directory: FileId,
}

pub(in crate::pr76_workbench) struct Prepared {
    pub(in crate::pr76_workbench) managed: Managed,
    pub(in crate::pr76_workbench) app: Box<AppState>,
    pub(in crate::pr76_workbench) copy: ProjectFiles,
    pending: Option<Creation>,
}

struct Creation {
    pending: Pending,
    source: CreationSource,
}

enum CreationSource {
    Template,
    Blank,
    Fork(fork::Source),
    Import(Box<import::Source>),
}

pub(in crate::pr76_workbench) struct Listing {
    pub(in crate::pr76_workbench) entries: Vec<CaseEntry>,
    pub(in crate::pr76_workbench) recovery: Option<String>,
}

struct Reviewed {
    record: Record,
    history: Option<HistoryView>,
    model: Option<Arc<ModelArchive>>,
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

fn stage_authoring(
    bytes: &[u8],
    document_id: &str,
) -> Result<(PropertyPackageCacheRoot, ProjectFiles, AppState), Diagnostic> {
    let lease = PropertyPackageCacheRoot::temporary("pr76-model").map_err(|_| failure())?;
    let path = lease.path().join(PROJECT);
    fs::File::create_new(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, bytes))
        .map_err(|_| failure())?;
    let (opened, digest) = open_studio_project_for_editing(&path)
        .map_err(|error| file_error(&error, "无法读取本机建模工程。"))?;
    let StudioProjectOpen::Editable(app) = opened else {
        return Err(invalid());
    };
    if digest != Some(sha256_hex(bytes)) || !authoring::supports(&app, document_id) {
        return Err(invalid());
    }
    let copy = ProjectFiles::Authoring {
        document_id: document_id.to_owned(),
        session: app.workspace.flow_run_qualification(),
    };
    Ok((lease, copy, *app))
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
        let initial = record.initial(path)?;
        let bytes = if record.target(path) == path.join(V0) {
            initial.clone()
        } else {
            checked_read(&record.target(path))?
        };
        if sha256_hex(&bytes) != record.working.sha256 || identity(path, true) != Some(directory) {
            return Err(invalid());
        }
        let mut entry = record.entry(&bytes, &self.software, sha256_hex(&raw));
        if !record.writable(path) {
            entry.preview_id = None;
            entry.checks.push(CaseCheck {
                label: "编辑权限".into(),
                status: CheckStatus::Blocked,
                detail: "案例目录、清单或工作副本只读。请核对写入权限后刷新。".into(),
            });
        }
        let history = if entry.preview_id.is_some() && !entry.authoring {
            let history = record.history(path, &bytes, &initial, &self.software)?;
            entry.compare(&history);
            Some(history)
        } else {
            None
        };
        let model = record.model_archive(path, &initial, &bytes, &mut entry)?;
        Ok(Reviewed {
            model,
            record,
            history,
            entry,
            bytes,
            directory,
        })
    }

    pub(in crate::pr76_workbench) fn list(&self) -> Result<Listing, Diagnostic> {
        let mut entries = Vec::new();
        // Check actual embedded resources once per list. Opening stages and
        // checks the selected project's own files again before granting edits.
        let mut bundled = None;
        let mut scan = self.root.lock().map(|lock| recovery::Scan::new(self, lock));
        let ids = self.root.ids()?;
        for id in ids {
            let entry = match self.review(&self.root.case(&id), &id) {
                Ok(mut read) => {
                    if !read.entry.authoring {
                        read.entry.bundle_check(
                            *bundled.get_or_insert_with(|| stage(saved::INITIAL).is_ok()),
                        );
                    }
                    if read.entry.preview_id.is_some()
                        && let Ok(scan) = &mut scan
                    {
                        scan.case(&read);
                    }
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
        self.root.check()?;
        let recovery = match scan {
            Ok(scan) => scan.report(),
            Err(_) => Some("未能锁定案例库，已暂缓检查写入残留。请稍后刷新。".into()),
        };
        Ok(Listing { entries, recovery })
    }

    pub(in crate::pr76_workbench) fn create(self, name: &str) -> Result<Prepared, Diagnostic> {
        let name = name.trim();
        let lock = self.reserve_name(name)?;
        let record = Record::new(name, &self.software)?;
        self.stage_creation(record, lock, saved::INITIAL, CreationSource::Template)
    }

    pub(in crate::pr76_workbench) fn create_blank(
        self,
        name: &str,
    ) -> Result<Prepared, Diagnostic> {
        let name = name.trim();
        let lock = self.reserve_name(name)?;
        let document_id = record::new_id()?;
        let body = authoring::blank(&document_id, name)?;
        let record = Record::new_blank(name, &self.software, document_id, &body)?;
        self.stage_creation(record, lock, &body, CreationSource::Blank)
    }

    fn reserve_name(&self, name: &str) -> Result<DirectoryLock, Diagnostic> {
        let lock = self.root.lock()?;
        self.catalog(None)?.check_name(name)?;
        Ok(lock)
    }

    fn stage_creation(
        self,
        record: Record,
        lock: DirectoryLock,
        body: &[u8],
        source: CreationSource,
    ) -> Result<Prepared, Diagnostic> {
        let pending = Pending::new(&self.root, &record.case_id, lock)?;
        write_new(&pending.path.join(V0), body)?;
        write_new(&pending.path.join(INDEX), &record.encode()?)?;
        let read = self.review(&pending.path, &record.case_id)?;
        self.prepare(read, Some(Creation { pending, source }))
    }

    pub(in crate::pr76_workbench) fn open(
        self,
        id: &str,
        preview: &str,
    ) -> Result<Prepared, Diagnostic> {
        let read = self.review_preview(id, preview)?;
        self.prepare(read, None)
    }

    fn review_preview(&self, id: &str, preview: &str) -> Result<Reviewed, Diagnostic> {
        if !record::valid_id(id) {
            return Err(invalid());
        }
        let read = self.review(&self.root.case(id), id)?;
        if read.entry.preview_id.as_deref() != Some(preview) {
            return Err(conflict());
        }
        Ok(read)
    }

    fn prepare(
        self,
        mut read: Reviewed,
        pending: Option<Creation>,
    ) -> Result<Prepared, Diagnostic> {
        if read.entry.preview_id.is_none() {
            return Err(invalid());
        }
        let (lease, copy, mut app) = match (&read.record.document_id, &read.history) {
            (Some(id), None) => stage_authoring(&read.bytes, id)?,
            (None, Some(_)) => {
                let (lease, copy, app) = stage(&read.bytes)?;
                (lease, ProjectFiles::Sample(copy), app)
            }
            _ => return Err(invalid()),
        };
        read.entry.bundle_check(true);
        if let Some(model) = &read.model {
            model.reserve(&mut app);
        }
        let dir = self.root.case(&read.entry.case_id);
        app.workspace.document_path = Some(read.record.target(&dir));
        let layout = if read.entry.authoring {
            let path = pending.as_ref().map_or(&dir, |c| &c.pending.path);
            self.root.check()?;
            if identity(path, true) != Some(read.directory) {
                return Err(conflict());
            }
            Some(Layout::load(path, &read.record, &app))
        } else {
            None
        };
        let review_streams = read.record.reviews();
        Ok(Prepared {
            copy,
            app: Box::new(app),
            pending,
            managed: Managed {
                schema_version: read.record.schema_version,
                saved_review_streams: review_streams.clone(),
                review_streams,
                warning: None,
                entry: read.entry,
                history: read.history,
                model: read.model,
                version_id: token(),
                comparison: None,
                layout,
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
        if let Some(Creation { pending, source }) = self.pending.take() {
            self.managed.verify(&pending.path)?;
            let review = match source {
                CreationSource::Template | CreationSource::Blank => false,
                CreationSource::Fork(origin) => {
                    origin.verify(&self.managed.library)?;
                    true
                }
                CreationSource::Import(origin) => {
                    origin.verify(&self.managed.library, &self.managed.entry.name)?;
                    true
                }
            };
            self.managed.warning =
                pending.publish(&self.managed.library.root, &self.managed.entry.case_id)?;
            Ok(review)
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
        if let Some(layout) = &self.layout {
            layout.verify(directory, &read.record)?;
        }
        Ok(read)
    }
}
