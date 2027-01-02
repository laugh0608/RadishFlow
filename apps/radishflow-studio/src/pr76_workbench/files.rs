//! Host-only authority for a sample copy or a managed authoring session.
//! The host owns this directory for the lifetime of all its workers. The
//! checks below catch changes between operations, not concurrent hostile I/O.
mod bundled;
pub(super) use bundled::Bundle;
pub(super) mod library;
mod saved;
pub(super) use saved::{SavedCopies, StagedCopy, copy_name};

use super::Diagnostic;
use crate::{
    StudioDocumentLifecycleCommand, StudioProjectOpen, dispatch_document_lifecycle,
    open_studio_project_for_editing,
    pr76_edit_session::binding::{Files, LoadFailure, Package},
};
use rf_ui::AppState;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub(super) const PACKAGE_ID: &str = "synthetic-quaternary-v17";
pub(super) const PACKAGE_VERSION: &str = "2026.12.1";
pub(super) const COMPONENT_IDS: [&str; 4] = ["comp-a", "comp-b", "comp-c", "comp-d"];
const PROJECT: &str = "acyclic.rfproj.json";
const MANIFEST: &str = "full-manifest.json";
const PAYLOAD: &str = "full-payload.json";
// Raw project bytes from execute-acyclic.json and canonical payload from full-manifest.json.
const PROJECT_SHA256: &str = "6dfb133fae0f4f132465ef6c897c64da4d083d01825f13e167bdd75c15585cde";
pub(super) const PAYLOAD_FINGERPRINT: &str =
    "sha256:6aa37f52f825cf8795b77131520070742031509e96eb3e9837ab37de35154850";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileId(u64, u64);

fn create_workbench_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    fs::create_dir(path)
}

fn identity(path: &Path, directory: bool) -> Option<FileId> {
    metadata_id(&fs::symlink_metadata(path).ok()?, directory)
}

fn metadata_id(meta: &fs::Metadata, directory: bool) -> Option<FileId> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let allowed = if directory {
            meta.is_dir()
        } else {
            meta.is_file() && meta.nlink() == 1
        };
        allowed.then(|| FileId(meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        // Do not grant access on platforms where we cannot check hard links.
        let _ = (meta, directory);
        None
    }
}

pub(super) fn denied() -> Diagnostic {
    Diagnostic::new("studio.pr76.sample_access", "请选择独立的四组分样例副本。")
}

fn changed() -> Diagnostic {
    Diagnostic::new(
        "store.project.save_target_changed",
        "工程副本已被移除、替换或修改。",
    )
}

fn package_changed() -> Diagnostic {
    Diagnostic::new(
        "property_package.resource_unavailable",
        "物性包副本已不可用，请重新检查样例。",
    )
}

fn file_error(error: &rf_types::RfError, message: &str) -> Diagnostic {
    Diagnostic::new(
        error
            .context()
            .diagnostic_code()
            .unwrap_or(error.code().as_str()),
        message,
    )
}

/// The authoring session cannot grant access to sample package paths.
#[derive(Clone)]
pub(super) enum ProjectFiles {
    Sample(SampleCopy),
    Authoring {
        document_id: String,
        session: rf_app::FlowRunQualification,
    },
}

impl ProjectFiles {
    pub(super) fn sample(&self) -> Result<&SampleCopy, Diagnostic> {
        match self {
            Self::Sample(copy) => Ok(copy),
            Self::Authoring { .. } => Err(super::stale()),
        }
    }
}

/// This object never crosses the view boundary. The only writable target is
/// the exact project opened here. Its inode changes on our own staged saves.
#[derive(Clone, Debug)]
pub struct SampleCopy {
    root: PathBuf,
    directory: FileId,
    project: Arc<Mutex<FileId>>,
    session: rf_app::FlowRunQualification,
    manifest: FileId,
    payload: FileId,
}

#[derive(Debug, PartialEq, Eq)]
struct DirectoryFiles {
    directory: FileId,
    project: FileId,
    manifest: FileId,
    payload: FileId,
}

impl DirectoryFiles {
    fn inspect(root: &Path) -> Result<Self, Diagnostic> {
        let directory = identity(root, true).ok_or_else(denied)?;
        let canonical = root.canonicalize().map_err(|_| denied())?;
        // macOS may supply /var/... for its /private/var/... system temp path.
        let temp = std::env::temp_dir();
        let in_system_temp = root.strip_prefix(&temp).is_ok_and(|relative| {
            temp.canonicalize()
                .is_ok_and(|dir| dir.join(relative) == canonical)
        });
        if !root.is_absolute()
            || (root != canonical && !in_system_temp)
            || canonical.ends_with("examples/automation/pr76-v17-synthetic")
        {
            return Err(denied());
        }
        for entry in fs::read_dir(root).map_err(|_| denied())? {
            let name = entry.map_err(|_| denied())?.file_name();
            if name != PROJECT && name != MANIFEST && name != PAYLOAD {
                return Err(denied());
            }
        }
        let path = root.join(PROJECT);
        let project = identity(&path, false).ok_or_else(denied)?;
        let manifest = identity(&root.join(MANIFEST), false).ok_or_else(package_changed)?;
        let payload = identity(&root.join(PAYLOAD), false).ok_or_else(package_changed)?;
        Ok(Self {
            directory,
            project,
            manifest,
            payload,
        })
    }
}

impl SampleCopy {
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub fn open(root: &Path) -> Result<(Self, AppState), Diagnostic> {
        Self::open_exact(root, PROJECT_SHA256)
    }

    fn open_exact(root: &Path, expected: &str) -> Result<(Self, AppState), Diagnostic> {
        let DirectoryFiles {
            directory,
            project,
            manifest,
            payload,
        } = DirectoryFiles::inspect(root)?;
        let path = root.join(PROJECT);
        let (opened, digest) = open_studio_project_for_editing(&path)
            .map_err(|error| file_error(&error, "无法读取样例工程。"))?;
        let StudioProjectOpen::Editable(app) = opened else {
            return Err(denied());
        };
        if digest.as_deref() != Some(expected) {
            return Err(Diagnostic::new(
                "studio.pr76.sample_mismatch",
                "工程与初始样例不符。",
            ));
        }
        let sample = Self {
            root: root.to_owned(),
            directory,
            project: Arc::new(Mutex::new(project)),
            session: app.workspace.flow_run_qualification(),
            manifest,
            payload,
        };
        Ok((sample, *app))
    }

    pub(super) fn check_package_files(&self) -> Result<(), Diagnostic> {
        if identity(&self.root, true) != Some(self.directory)
            || identity(&self.root.join(MANIFEST), false) != Some(self.manifest)
            || identity(&self.root.join(PAYLOAD), false) != Some(self.payload)
        {
            return Err(package_changed());
        }
        Ok(())
    }

    pub(super) fn package(&self, files: Files) -> Result<Package, Diagnostic> {
        if files.manifest != self.root.join(MANIFEST) || files.payload != self.root.join(PAYLOAD) {
            return Err(denied());
        }
        self.check_package_files()?;
        Self::checked_package(files)
    }

    fn checked_package(files: Files) -> Result<Package, Diagnostic> {
        let package = files.load().map_err(load_error)?;
        let id = package.identity();
        let components = &package.descriptor().components;
        if id.package_id() != PACKAGE_ID
            || id.version() != PACKAGE_VERSION
            || id.fingerprint() != PAYLOAD_FINGERPRINT
            || id.expires_at().is_some()
            || components.len() != COMPONENT_IDS.len()
            || !COMPONENT_IDS
                .iter()
                .all(|&id| components.iter().any(|c| c.id.as_str() == id))
        {
            return Err(Diagnostic::new(
                "property_package.metadata_mismatch",
                "请选择样例对应的四组分物性包。",
            ));
        }
        Ok(package)
    }

    pub(super) fn save(&self, app: &mut AppState) -> Result<String, Diagnostic> {
        let path = self.root.join(PROJECT);
        if app.workspace.document_path.as_ref() != Some(&path)
            || !self
                .session
                .same_session(&app.workspace.flow_run_qualification())
        {
            return Err(denied());
        }
        let mut target = self.project.lock().map_err(|_| changed())?;
        if identity(&self.root, true) != Some(self.directory)
            || identity(&path, false) != Some(*target)
        {
            return Err(changed());
        }
        // Also diagnose external edits to invalid JSON before the v4 format probe.
        let observed = fs::File::open(&path)
            .and_then(rf_store::sha256_reader_hex)
            .map_err(|_| changed())?;
        if app.workspace.last_saved_file_sha256.as_ref() != Some(&observed) {
            return Err(changed());
        }
        dispatch_document_lifecycle(app, StudioDocumentLifecycleCommand::Save)
            .map_err(|e| file_error(&e, "工程副本保存失败。"))?;
        *target = identity(&path, false).ok_or_else(changed)?;
        app.workspace
            .last_saved_file_sha256
            .clone()
            .ok_or_else(changed)
    }
}

#[cfg(all(test, unix))]
mod tests;

// A read-only fixture for descriptor and delivery tests. This never creates
// a Bundle, a SampleCopy or any other grant to the prototype's file store.
#[cfg(all(test, not(unix)))]
pub(super) fn fixture_package() -> Result<Package, Diagnostic> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic");
    let files = Files {
        manifest: dir.join(MANIFEST),
        payload: dir.join(PAYLOAD),
    };
    assert_eq!(
        fs::read(&files.manifest).unwrap(),
        library::PACKAGE_MANIFEST
    );
    assert_eq!(fs::read(&files.payload).unwrap(), library::PACKAGE_PAYLOAD);
    SampleCopy::checked_package(files)
}

pub(super) fn load_error(failure: LoadFailure) -> Diagnostic {
    let code = match failure {
        LoadFailure::Package(error) => error.kind.diagnostic_code(),
        LoadFailure::MissingFile(_) => "property_package.resource_unavailable",
        LoadFailure::Changed => "property_package.metadata_mismatch",
        LoadFailure::RelativePath | LoadFailure::MissingEnthalpy | LoadFailure::Invalid(_) => {
            "property_package.invalid_data"
        }
    };
    Diagnostic::new(code, "无法校验所选物性包。")
}
